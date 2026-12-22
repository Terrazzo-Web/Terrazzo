use std::ops::Deref;
use std::sync::Arc;
use std::sync::Mutex;

use nameth::NamedEnumValues as _;
use nameth::nameth;
use tracing::Instrument as _;
use tracing::info;
use tracing::info_span;
use trz_gateway_client::client::AuthCode;
use trz_gateway_client::client::config::ClientConfig;
use trz_gateway_client::client::config::ClientTransport;
use trz_gateway_client::client::config::P2pClientConfig;
use trz_gateway_client::client::service::ClientService;
use trz_gateway_client::load_client_certificate::LoadClientCertificateError;
use trz_gateway_client::load_client_certificate::load_client_certificate;
use trz_gateway_client::tunnel_config::TunnelConfig;
use trz_gateway_common::id::ClientName;
use trz_gateway_common::retry_strategy::RetryStrategy;
use trz_gateway_common::security_configuration::certificate::cache::CachedCertificate;
use trz_gateway_common::security_configuration::trusted_store::cache::CachedTrustedStoreConfig;
use trz_gateway_common::security_configuration::trusted_store::load::LoadTrustedStore;
use trz_gateway_common::security_configuration::trusted_store::load::LoadTrustedStoreError;
use url::Url;

use super::config::mesh::MeshConfig;
use crate::backend::Server;
use crate::backend::client_service::ClientServiceImpl;
use crate::backend::protos::terrazzo::shared::shared_service_server::SharedServiceServer;

/// Complete configuration for running the agent tunnel.
///
/// This extends [`AgentClientConfig`] with the client certificate and runtime
/// dependencies needed by [`TunnelConfig`]. The smaller client configuration is
/// kept separate because it is needed to load the certificate before this
/// complete configuration can be constructed.
#[nameth]
pub struct AgentTunnelConfig {
    client_config: AgentClientConfig,
    client_certificate: CachedCertificate,
    retry_strategy: RetryStrategy,
    server: Arc<Server>,
    current_auth_code: Arc<Mutex<AuthCode>>,
}

#[nameth]
/// Gateway connection settings that do not depend on a client certificate.
///
/// These settings implement [`ClientConfig`] and are sufficient to obtain or
/// load the certificate used to construct [`AgentTunnelConfig`].
pub struct AgentClientConfig {
    client_name: ClientName,
    gateway_url: Url,
    gateway_sni_override: Option<String>,
    gateway_pki: CachedTrustedStoreConfig,
    transport: ClientTransport,
}

#[nameth]
#[derive(thiserror::Error, Debug)]
pub enum AgentTunnelConfigError {
    #[error("[{n}] Failed to parse gateway URL: {0}", n = self.name())]
    ParseGatewayUrl(#[from] url::ParseError),

    #[error("[{n}] Failed to load Gateway PKI: {0}", n = self.name())]
    LoadGatewayPki(#[from] LoadTrustedStoreError),

    #[error("[{n}] Failed to load Client Certificate: {0}", n = self.name())]
    LoadClientCertificate(#[from] LoadClientCertificateError<AgentClientConfig>),
}

impl AgentTunnelConfigError {
    pub fn is_retryable(&self) -> bool {
        match self {
            Self::ParseGatewayUrl { .. } | Self::LoadGatewayPki { .. } => false,
            Self::LoadClientCertificate { .. } => true,
        }
    }
}

impl AgentTunnelConfig {
    pub async fn new(
        current_auth_code: Arc<Mutex<AuthCode>>,
        mesh: &MeshConfig,
        server: &Arc<Server>,
    ) -> Result<Self, AgentTunnelConfigError> {
        async move {
            let client_name = mesh.client_name.as_str().into();
            let gateway_url = Url::parse(&mesh.gateway.url)?;
            let gateway_sni_override = mesh.gateway.sni_override.clone();

            let gateway_pki = mesh
                .gateway
                .root_ca
                .as_deref()
                .map(LoadTrustedStore::File)
                .unwrap_or(LoadTrustedStore::Native);

            let client_config = AgentClientConfig {
                gateway_url,
                gateway_sni_override,
                gateway_pki: gateway_pki.load()?,
                client_name,
                transport: mesh
                    .web_rtc
                    .as_ref()
                    .map(|web_rtc| {
                        let mut config = P2pClientConfig::new(
                            web_rtc.signaling_url.clone(),
                            web_rtc.server_name.clone().into(),
                        );
                        config.ice_servers = web_rtc
                            .ice_servers
                            .clone()
                            .into_iter()
                            .map(Into::into)
                            .collect();
                        config.signaling_timeout = web_rtc.signaling_timeout;
                        config.handshake_timeout = web_rtc.handshake_timeout;
                        config.connect_timeout = web_rtc.connect_timeout;
                        ClientTransport::WebRtc(config)
                    })
                    .unwrap_or_default(),
            };

            let auth_code = current_auth_code.lock().unwrap().clone();
            let client_certificate =
                load_client_certificate(&client_config, auth_code, mesh.client_certificate_paths())
                    .await?;

            Ok(Self {
                client_config,
                client_certificate,
                retry_strategy: mesh.retry_strategy.clone(),
                server: server.clone(),
                current_auth_code,
            })
        }
        .instrument(info_span!("Agent tunnel config"))
        .await
    }
}

impl ClientConfig for AgentTunnelConfig {
    type GatewayPki = CachedTrustedStoreConfig;
    fn gateway_pki(&self) -> Self::GatewayPki {
        self.client_config.gateway_pki()
    }

    fn base_url(&self) -> Result<Url, url::ParseError> {
        self.client_config.base_url()
    }

    fn client_name(&self) -> ClientName {
        self.client_config.client_name()
    }

    fn gateway_sni_override(&self) -> Option<&str> {
        self.client_config.gateway_sni_override()
    }

    fn transport(&self) -> ClientTransport {
        self.client_config.transport()
    }
}

impl TunnelConfig for AgentTunnelConfig {
    type ClientCertificate = CachedCertificate;
    fn client_certificate(&self) -> Self::ClientCertificate {
        self.client_certificate.clone()
    }

    fn client_service(&self) -> impl ClientService {
        let client_name = self.client_name();
        let gateway_server = self.server.clone();
        move |mut server: tonic::transport::Server| {
            info!("Configuring Client gRPC service");
            let client_service =
                ClientServiceImpl::new(client_name.clone(), gateway_server.clone());
            let server = server.add_service(SharedServiceServer::new(client_service.clone()));
            #[cfg(feature = "remote-fn-unary")]
            let server = {
                use crate::backend::protos::terrazzo::remotefn::remote_fn_service_server::RemoteFnServiceServer;
                server.add_service(RemoteFnServiceServer::new(client_service.clone()))
            };
            #[cfg(feature = "remote-fn-streaming")]
            let server = {
                use crate::backend::protos::terrazzo::remotefn::remote_streaming_fn_service_server::RemoteStreamingFnServiceServer;
                server.add_service(RemoteStreamingFnServiceServer::new(client_service.clone()))
            };
            #[cfg(feature = "text-editor-server")]
            let server = {
                use crate::backend::protos::terrazzo::notify::notify_service_server::NotifyServiceServer;
                server.add_service(NotifyServiceServer::new(client_service.clone()))
            };
            #[cfg(feature = "text-editor-server")]
            let server = {
                use crate::backend::protos::terrazzo::texteditor::text_editor_service_server::TextEditorServiceServer;
                server.add_service(TextEditorServiceServer::new(client_service.clone()))
            };
            #[cfg(feature = "port-forward-server")]
            let server = {
                use crate::backend::protos::terrazzo::portforward::port_forward_service_server::PortForwardServiceServer;
                server.add_service(PortForwardServiceServer::new(client_service.clone()))
            };
            return server;
        }
    }

    fn retry_strategy(&self) -> RetryStrategy {
        self.retry_strategy.clone()
    }

    fn current_auth_code(&self) -> Arc<Mutex<AuthCode>> {
        self.current_auth_code.clone()
    }
}

impl Deref for AgentTunnelConfig {
    type Target = AgentClientConfig;

    fn deref(&self) -> &Self::Target {
        &self.client_config
    }
}

impl ClientConfig for AgentClientConfig {
    type GatewayPki = CachedTrustedStoreConfig;
    fn gateway_pki(&self) -> Self::GatewayPki {
        self.gateway_pki.clone()
    }

    fn base_url(&self) -> Result<Url, url::ParseError> {
        Ok(self.gateway_url.clone())
    }

    fn client_name(&self) -> ClientName {
        self.client_name.clone()
    }

    fn gateway_sni_override(&self) -> Option<&str> {
        self.gateway_sni_override.as_deref()
    }

    fn transport(&self) -> ClientTransport {
        self.transport.clone()
    }
}

mod debug {
    use std::fmt::Debug;

    use nameth::NamedType as _;

    use super::AgentClientConfig;
    use super::AgentTunnelConfig;

    impl Debug for AgentClientConfig {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct(AgentClientConfig::type_name())
                .field("gateway_url", &self.gateway_url)
                .field("gateway_sni_override", &self.gateway_sni_override)
                .field("client_name", &self.client_name)
                .finish()
        }
    }

    impl Debug for AgentTunnelConfig {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct(AgentTunnelConfig::type_name())
                .field("gateway_url", &self.gateway_url)
                .field("gateway_sni_override", &self.gateway_sni_override)
                .field("client_name", &self.client_name)
                .field("client_certificate", &self.client_certificate)
                .field("retry_strategy", &self.retry_strategy)
                .finish()
        }
    }
}
