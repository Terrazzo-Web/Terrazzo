//! Terrazzo Gateway server implementation.

use std::net::SocketAddr;
use std::net::ToSocketAddrs;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use autoclone::autoclone;
use axum_server::Handle;
use axum_server::accept::DefaultAcceptor;
use axum_server::tls_rustls::RustlsConfig;
use futures::FutureExt as _;
use futures::future::Shared;
use gateway_config::app_config::AppConfig;
use http_or_https::HttpOrHttps;
use hyper_util::rt::TokioTimer;
use nameth::NamedEnumValues as _;
use nameth::nameth;
use rustls::ClientConfig;
use tokio::sync::oneshot;
use tokio::sync::watch;
use tokio_rustls::TlsConnector;
use tracing::Instrument as _;
use tracing::debug;
use tracing::error;
use tracing::info;
use tracing::info_span;
use trz_gateway_common::certificate_info::X509CertificateInfo;
use trz_gateway_common::dynamic_config::DynamicConfigView as _;
use trz_gateway_common::handle::ServerHandle;
use trz_gateway_common::is_global::IsGlobalError;
use trz_gateway_common::security_configuration::HasDynamicSecurityConfig;
use trz_gateway_common::security_configuration::certificate::CertificateConfig;
use trz_gateway_common::security_configuration::certificate::tls_server::ToTlsServer;
use trz_gateway_common::security_configuration::certificate::tls_server::ToTlsServerError;
use trz_gateway_common::security_configuration::custom_server_certificate_verifier::SignedExtensionCertificateVerifier;
use trz_gateway_common::security_configuration::trusted_store::TrustedStoreConfig;
use trz_gateway_common::security_configuration::trusted_store::cache::CachedTrustedStoreConfig;
use trz_gateway_common::security_configuration::trusted_store::tls_client::ToTlsClient;
use trz_gateway_common::security_configuration::trusted_store::tls_client::ToTlsClientError;
use trz_gateway_common::tracing::EnableTracingError;

use self::gateway_config::GatewayConfig;
use self::issuer_config::IssuerConfig;
use self::issuer_config::IssuerConfigError;
use crate::connection::Connections;
use crate::server::gateway_config::mtls::MtlsConfigPtr;

pub mod acme;
mod app;
mod certificate;
pub mod gateway_config;
mod http_or_https;
mod issuer_config;
mod mtls;
mod p2p;
pub mod root_ca_configuration;
mod tunnel;

pub use http_or_https::HttpConnectionInfo;
pub use http_or_https::HttpOrHttpsHooks;

#[cfg(test)]
mod tests;

const HTTP_TIMEOUT: Duration = if cfg!(test) {
    Duration::from_secs(3)
} else {
    Duration::from_secs(60 * 5)
};

/// The Terrazzo Gateway server.
pub struct Server {
    shutdown: Shared<Pin<Box<dyn Future<Output = ()> + Send + Sync>>>,
    root_ca: Arc<X509CertificateInfo>,
    tls_server: RustlsConfig,
    mtls: watch::Receiver<Option<MtlsConfigPtr>>,
    p2p_tls_server: tokio_rustls::TlsAcceptor,
    tls_client: watch::Receiver<Result<TlsConnector, Arc<dyn IsGlobalError>>>,
    connections: Arc<Connections>,
    p2p_signaling: Arc<p2p::signaling::Signaling>,
    issuer_config: watch::Receiver<Result<Arc<IssuerConfig>, Arc<dyn IsGlobalError>>>,
    app_config: Box<dyn AppConfig>,
    set_current_endpoint: Option<PathBuf>,
}

impl Server {
    /// Runs the server with the given configuration.
    ///
    /// The server runs in the background, the method returns
    /// a [ServerHandle] to stop the server.
    ///
    /// It also returns future [RunGatewayError] in case the server fails to start-up.
    pub async fn run<C: GatewayConfig>(
        config: C,
    ) -> Result<
        (
            Arc<Self>,
            ServerHandle<()>,
            oneshot::Receiver<RunGatewayError>,
        ),
        GatewayError<C>,
    > {
        if config.enable_tracing() {
            trz_gateway_common::tracing::enable_tracing()?;
        }

        let _span = info_span!("Server").entered();

        let (shutdown_rx, terminated_tx, handle) = ServerHandle::new("Server");
        let shutdown_rx: Pin<Box<dyn Future<Output = ()> + Send + Sync>> = Box::pin(shutdown_rx);

        let root_ca_config = config.root_ca();
        let root_ca = root_ca_config
            .certificate()
            .map_err(|error| GatewayError::RootCa(Box::new(error)))?;
        info!("Root CA: {:?}", root_ca.certificate.subject_name());
        debug!("Root CA details: {}", root_ca.display());

        let mtls = config.mtls();
        let tls_server = config.tls().to_tls_server()?;
        debug!("Got TLS server config");

        let dynamic_client_config_view =
            config
                .client_certificate_issuer()
                .get()
                .view(move |client_certificate_issuer| {
                    Arc::new(
                        make_client_config_view(&root_ca_config, client_certificate_issuer)
                            .map_err(Arc::<GatewayError<C>>::new),
                    )
                });

        let p2p_signaling = Arc::new(p2p::signaling::Signaling::default());
        let server = Arc::new(Self {
            shutdown: shutdown_rx.shared(),
            root_ca,
            mtls,
            tls_server: RustlsConfig::from_config(tls_server.clone()),
            p2p_tls_server: tokio_rustls::TlsAcceptor::from(tls_server.clone()),
            tls_client: dynamic_client_config_view.view(|tls_client| {
                (*(tls_client.as_ref()))
                    .as_ref()
                    .map(|view| TlsConnector::from(view.tls_client.clone()))
                    .map_err(|x| x.clone() as Arc<dyn IsGlobalError>)
            }),
            connections: Arc::new(Connections::default()),
            p2p_signaling: p2p_signaling.clone(),
            issuer_config: dynamic_client_config_view.view(|tls_client| {
                (*(tls_client.as_ref()))
                    .as_ref()
                    .map(|view| view.issuer_config.clone())
                    .map_err(|x| x.clone() as Arc<dyn IsGlobalError>)
            }),
            app_config: Box::new(config.app_config()),
            set_current_endpoint: config.set_current_endpoint(),
        });

        tokio::spawn({
            let shutdown = server.shutdown.clone();
            async move {
                shutdown.await;
                p2p_signaling.shutdown();
            }
        });

        let p2p_registration = config.p2p_registration();
        let (host, ports) = (config.host(), config.ports());
        let socket_addrs = (host.as_str(), *ports.first().unwrap())
            .to_socket_addrs()
            .map_err(|error| GatewayError::ToSocketAddrs { host, error })?
            .flat_map(|socket_addr| {
                ports
                    .iter()
                    .map(move |port| SocketAddr::new(socket_addr.ip(), *port))
            });
        drop(config);

        if let Some(p2p_registration) = p2p_registration {
            server.start_p2p_registration(p2p_registration);
        }

        let mut terminated = vec![];
        let mut handles = vec![];

        let (server_crash_tx, server_crash_rx) = oneshot::channel();
        let server_crash_tx = Arc::new(Mutex::new(Some(server_crash_tx)));
        for socket_addr in socket_addrs {
            let _span = info_span!("Listen", %socket_addr).entered();
            info!("Setup server");
            let (handle, serving) = server.clone().run_endpoint::<C>(socket_addr);
            handles.push(handle);
            let (terminated_tx, terminated_rx) = oneshot::channel();
            terminated.push(terminated_rx);
            let server_crash_tx = server_crash_tx.clone();
            tokio::spawn(
                async move {
                    match serving.await {
                        Ok(()) => (),
                        Err(error) => {
                            error!("Failed {error}");
                            if let Some(server_crash_tx) =
                                server_crash_tx.lock().expect("server_crash_tx").take()
                            {
                                let _ = server_crash_tx.send(error);
                            }
                        }
                    }
                    let _: Result<(), ()> = terminated_tx.send(());
                }
                .in_current_span(),
            );
        }

        if let Some(set_current_endpoint) = server.set_current_endpoint.clone() {
            use futures::future::join_all;
            let current_endpoints = join_all(handles.into_iter().map(|handle| async move {
                handle
                    .listening()
                    .await
                    .filter(SocketAddr::is_ipv4)
                    .map(|local_addr| format!("{}:{}", local_addr.ip(), local_addr.port()))
            }))
            .await
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
            info!("Reporting current endpoints as: {current_endpoints:?}");
            std::fs::write(set_current_endpoint, current_endpoints.join(";"))
                .expect("write endpoint to file");
        }

        {
            use futures::future::join_all;
            let all_terminated = join_all(terminated);
            tokio::spawn(
                async move {
                    let _: Vec<Result<(), oneshot::error::RecvError>> = all_terminated.await;
                    let _: Result<(), ()> = terminated_tx.send(());
                }
                .in_current_span(),
            );
        }
        Ok((server, handle, server_crash_rx))
    }

    #[autoclone]
    fn run_endpoint<C: GatewayConfig>(
        self: Arc<Self>,
        socket_addr: SocketAddr,
    ) -> (
        Handle<SocketAddr>,
        impl Future<Output = Result<(), RunGatewayError>>,
    ) {
        let app = self.make_app();

        let handle = Handle::new();
        let mut axum_server = axum_server::bind(socket_addr)
            .acceptor(HttpOrHttps::<C::ConnectionHooks, _, _>::new(
                mtls::HostnameTlsAcceptor {
                    tls: self.tls_server.clone(),
                    mtls: self.mtls.clone(),
                },
                DefaultAcceptor,
            ))
            .handle(handle.clone());
        axum_server
            .http_builder()
            .http1()
            .timer(TokioTimer::new())
            .header_read_timeout(HTTP_TIMEOUT)
            .http2()
            .timer(TokioTimer::new())
            .keep_alive_timeout(HTTP_TIMEOUT);

        let shutdown = self.shutdown.clone();
        tokio::spawn(
            async move {
                autoclone!(handle);
                let () = shutdown.await;
                handle.shutdown();
            }
            .in_current_span(),
        );

        let serving = async move {
            info!("Serving...");
            let () = axum_server
                .serve(app.into_make_service_with_connect_info::<SocketAddr>())
                .await
                .map_err(RunGatewayError::Serve)?;
            info!("Serving: done");
            Ok(())
        };
        (handle, serving)
    }

    /// Returns the list of client connections.
    pub fn connections(&self) -> &Connections {
        &self.connections
    }
}

fn make_client_config_view<C: GatewayConfig>(
    root_ca: &C::RootCaConfig,
    client_certificate_issuer: &<C::ClientCertificateIssuerConfig as HasDynamicSecurityConfig>::HasSecurityConfig,
) -> Result<ClientConfigView, GatewayError<C>> {
    let issuer_config = IssuerConfig::new(client_certificate_issuer)?;
    info!("Signer certificate: {:?}", issuer_config.signer_name);
    debug!(
        "Signer certificate details: {}",
        issuer_config.signer.display()
    );

    // The TLS client uses:
    // - the Root CA for the client certificate validation,
    // - the same PKI as the client certificate issuer for extension validation.
    let tls_client = root_ca.to_tls_client(SignedExtensionCertificateVerifier {
        store: CachedTrustedStoreConfig::new(client_certificate_issuer.clone())
            .map_err(GatewayError::CachedTrustedStoreConfig)?,
        signer_name: issuer_config.signer_name.clone(),
    })?;
    debug!("Got TLS client config");
    Ok(ClientConfigView {
        issuer_config: Arc::new(issuer_config),
        tls_client: Arc::new(tls_client),
    })
}

struct ClientConfigView {
    issuer_config: Arc<IssuerConfig>,
    tls_client: Arc<ClientConfig>,
}

#[nameth]
#[derive(thiserror::Error, Debug)]
pub enum GatewayError<C: GatewayConfig> {
    #[error("[{n}] {0}", n = self.name())]
    EnableTracing(#[from] EnableTracingError),

    #[error("[{n}] Failed to get Root CA: {0}", n = self.name())]
    RootCa(Box<dyn IsGlobalError>),

    #[error("[{n}] Failed to get the client certificate issuer configuration: {0}", n = self.name())]
    IssuerConfig(#[from] IssuerConfigError<<C::ClientCertificateIssuerConfig as HasDynamicSecurityConfig>::HasSecurityConfig>),

    #[error("[{n}] Failed to get socket address for host={host}: {error}", n = self.name())]
    ToSocketAddrs {
        host: String,
        error: std::io::Error,
    },

    #[error("[{n}] {0}", n = self.name())]
    ToTlsServerConfig(#[from] ToTlsServerError<<C::TlsConfig as CertificateConfig>::Error>),

    #[error("[{n}] {0}", n = self.name())]
    ToTlsClientConfig(#[from] ToTlsClientError<<C::RootCaConfig as TrustedStoreConfig>::Error>),

    #[error("[{n}] {0}", n = self.name())]
    CachedTrustedStoreConfig(<<C::ClientCertificateIssuerConfig as HasDynamicSecurityConfig>::HasSecurityConfig as TrustedStoreConfig>::Error),

    #[error("[{n}] {0}", n = self.name())]
    RunGatewayError(#[from] RunGatewayError),
}

#[nameth]
#[derive(thiserror::Error, Debug)]
pub enum RunGatewayError {
    #[error("[{n}] {0}", n = self.name())]
    Serve(std::io::Error),
}
