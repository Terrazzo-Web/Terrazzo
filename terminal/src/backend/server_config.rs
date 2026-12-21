use std::iter::once;
use std::path::Path as FsPath;
use std::path::PathBuf;
use std::sync::Arc;

use nameth::nameth;
use terrazzo::axum::Router;
use terrazzo::axum::extract::Path;
use terrazzo::axum::extract::Request;
use terrazzo::axum::middleware;
use terrazzo::axum::middleware::Next;
use terrazzo::axum::response::IntoResponse;
use terrazzo::axum::response::Response;
use terrazzo::axum::routing::get;
use terrazzo::http::HeaderMap;
use terrazzo::http::StatusCode;
use terrazzo::http::header::AUTHORIZATION;
use terrazzo::http::header::IF_NONE_MATCH;
use terrazzo::http::uri::Scheme;
use terrazzo::static_assets;
use tokio::sync::watch;
use tower_http::sensitive_headers::SetSensitiveRequestHeadersLayer;
use tower_http::trace::TraceLayer;
use tracing::Level;
use tracing::enabled;
use trz_gateway_common::dynamic_config::DynamicConfigView;
use trz_gateway_common::security_configuration::SecurityConfig;
use trz_gateway_common::security_configuration::certificate::cache::CachedCertificate;
use trz_gateway_common::security_configuration::certificate::dynamic::DynamicCertificate;
use trz_gateway_common::security_configuration::either::EitherConfig;
use trz_gateway_common::security_configuration::trusted_store::native::NativeTrustedStoreConfig;
use trz_gateway_server::server::HttpConnectionInfo;
use trz_gateway_server::server::HttpOrHttpsHooks;
use trz_gateway_server::server::Server as GatewayServer;
use trz_gateway_server::server::acme::active_challenges::ActiveChallenges;
use trz_gateway_server::server::acme::certificate_config::AcmeCertificateConfig;
use trz_gateway_server::server::gateway_config::GatewayConfig;
use trz_gateway_server::server::gateway_config::Ports;
use trz_gateway_server::server::gateway_config::app_config::AppConfig;
use trz_gateway_server::server::gateway_config::mtls::MtlsConfigPtr;
use trz_gateway_server::server::gateway_config::p2p::P2pRegistrationAuthorization;
use trz_gateway_server::server::gateway_config::p2p::P2pRegistrationConfig;

use super::Server;
use super::auth::AuthConfig;
use super::auth::layer::AuthLayer;
use super::config::DynConfig;
use super::root_ca_config::PrivateRootCa;
use crate::api;
use crate::metrics::backend::gauge_t;

#[nameth]
pub struct TerminalBackendServer {
    pub config: Arc<DynConfig>,

    /// The private Root CA is used to issue client certificates.
    /// But security relies on the signed extension.
    pub root_ca: PrivateRootCa,

    /// The TLS config is the external PKI:
    /// - A certificate used to
    ///     1. listen to HTTPS connection
    ///     2. sign the client certificate extension
    /// - A trusted store to validate the client certificate extension
    ///
    /// Terrazzo can run:
    /// - in air-gapped mode wiht a private Root CA, or
    /// - in public mode using the public PKI and Let's Encrypt certificates.
    ///
    /// Either way the certificate used by the Terrazzo Gateway to [sign](GatewayConfig::client_certificate_issuer)
    /// the extension uses the same PKI as the [TLS server](GatewayConfig::tls) certificate.
    pub tls_config: watch::Receiver<TlsConfig>,

    /// Configuration for authentication
    pub auth_config: watch::Receiver<Arc<AuthConfig>>,

    pub active_challenges: ActiveChallenges,
}

pub(super) type TlsConfig = EitherConfig<
    SecurityConfig<PrivateRootCa, CachedCertificate>,
    SecurityConfig<NativeTrustedStoreConfig, AcmeCertificateConfig<Arc<FsPath>>>,
>;

impl GatewayConfig for TerminalBackendServer {
    type RootCaConfig = PrivateRootCa;
    fn root_ca(&self) -> Self::RootCaConfig {
        self.root_ca.clone()
    }

    type TlsConfig = DynamicCertificate<TlsConfig>;
    fn tls(&self) -> Self::TlsConfig {
        DynamicCertificate::from(self.tls_config.clone())
    }

    type ClientCertificateIssuerConfig = watch::Receiver<TlsConfig>;
    fn client_certificate_issuer(&self) -> Self::ClientCertificateIssuerConfig {
        self.tls_config.clone()
    }

    fn enable_tracing(&self) -> bool {
        !cfg!(feature = "logs-panel-server")
    }

    fn host(&self) -> String {
        self.config.server.borrow().host.to_owned()
    }

    fn ports(&self) -> impl Ports + 'static {
        self.config.server.borrow().ports.clone()
    }

    fn set_current_endpoint(&self) -> Option<PathBuf> {
        self.config
            .server
            .borrow()
            .set_current_endpoint
            .as_ref()
            .map(|path| path.to_path_buf())
    }

    fn p2p_registration(&self) -> Option<P2pRegistrationConfig> {
        let server = self.config.server.borrow();
        let config = server.p2p_registration.as_ref()?;
        let mut p2p = P2pRegistrationConfig::new(
            config.signaling_url.clone(),
            config.server_name.clone().into(),
        );
        p2p.ice_servers = config
            .ice_servers
            .clone()
            .into_iter()
            .map(Into::into)
            .collect();
        p2p.retry_strategy = config.retry_strategy.clone();
        p2p.handshake_timeout = config.handshake_timeout;
        p2p.authorization = config
            .authorization_bearer_token
            .as_ref()
            .map(|token| P2pRegistrationAuthorization::BearerToken(token.clone()));
        p2p.max_sessions = config.max_sessions.unwrap_or(64);
        Some(p2p)
    }

    fn mtls(&self) -> watch::Receiver<Option<MtlsConfigPtr>> {
        self.config.server.view(|server| server.mtls())
    }

    fn app_config(&self) -> impl AppConfig {
        let config = self.config.clone();
        let auth_config = self.auth_config.clone();
        let active_challenges = self.active_challenges.clone();
        move |server: Arc<GatewayServer>, router: Router| {
            let server = Arc::new(Server::new(server, config.clone()));
            let protected_routes = Router::new()
                .route(
                    "/static/{*file}",
                    get(|Path(path): Path<String>, headers: HeaderMap| {
                        static_assets::get_with_cache_control(
                            &path,
                            "no-cache",
                            headers.get(IF_NONE_MATCH),
                        )
                    }),
                )
                .nest_service(
                    "/api",
                    api::server::api_routes(&config, &auth_config, &server),
                )
                .merge(
                    Router::new()
                        .route(
                            "/api/fn/{path}",
                            get(server_fn::axum::handle_server_fn)
                                .post(server_fn::axum::handle_server_fn)
                                .patch(server_fn::axum::handle_server_fn)
                                .put(server_fn::axum::handle_server_fn),
                        )
                        .route_layer(AuthLayer {
                            auth_config: auth_config.clone(),
                        }),
                )
                .route_layer(middleware::from_fn(require_secure_connection));
            let router = router
                .route(
                    "/",
                    get(|headers: HeaderMap| {
                        static_assets::get_with_cache_control(
                            "index.html",
                            "no-cache",
                            headers.get(IF_NONE_MATCH),
                        )
                    }),
                )
                .merge(protected_routes)
                .merge(active_challenges.route());
            let router = router.layer(SetSensitiveRequestHeadersLayer::new(once(AUTHORIZATION)));
            let router = if enabled!(Level::TRACE) {
                router.layer(TraceLayer::new_for_http())
            } else {
                router
            };
            return router;
        }
    }

    type ConnectionHooks = ConnectionHooks;
}

pub struct ConnectionHooks;

impl HttpOrHttpsHooks for ConnectionHooks {
    type OnPending = gauge_t!(PendingConnections);
    type OnHttp = gauge_t!(HttpConnections);
    type OnHttps = gauge_t!(HttpsConnections);
}

async fn require_secure_connection(request: Request, next: Next) -> Response {
    let allowed = request
        .extensions()
        .get::<HttpConnectionInfo>()
        .is_some_and(|connection_info| {
            connection_info.scheme == Scheme::HTTPS || connection_info.is_localhost
        });
    if !allowed {
        return (
            StatusCode::FORBIDDEN,
            "This route is only available over HTTPS or from localhost",
        )
            .into_response();
    }
    next.run(request).await
}

#[cfg(test)]
mod tests {
    use terrazzo::axum::Extension;
    use terrazzo::axum::body::Body;
    use terrazzo::http::Request;
    use tower::ServiceExt as _;

    use super::*;

    #[tokio::test]
    async fn https_is_allowed_from_non_localhost() {
        assert_eq!(
            StatusCode::OK,
            protected_status(Some(HttpConnectionInfo {
                scheme: Scheme::HTTPS,
                is_localhost: false,
            }))
            .await,
        );
    }

    #[tokio::test]
    async fn http_is_allowed_from_localhost() {
        assert_eq!(
            StatusCode::OK,
            protected_status(Some(HttpConnectionInfo {
                scheme: Scheme::HTTP,
                is_localhost: true,
            }))
            .await,
        );
    }

    #[tokio::test]
    async fn http_is_rejected_from_non_localhost() {
        assert_eq!(
            StatusCode::FORBIDDEN,
            protected_status(Some(HttpConnectionInfo {
                scheme: Scheme::HTTP,
                is_localhost: false,
            }))
            .await,
        );
    }

    #[tokio::test]
    async fn missing_connection_info_is_rejected() {
        assert_eq!(StatusCode::FORBIDDEN, protected_status(None).await);
    }

    #[tokio::test]
    async fn routes_outside_the_layer_allow_http_from_non_localhost() {
        let router = test_router(Some(HttpConnectionInfo {
            scheme: Scheme::HTTP,
            is_localhost: false,
        }));
        assert_eq!(StatusCode::OK, status(router, "/unprotected").await);
    }

    async fn protected_status(connection_info: Option<HttpConnectionInfo>) -> StatusCode {
        status(test_router(connection_info), "/protected").await
    }

    fn test_router(connection_info: Option<HttpConnectionInfo>) -> Router {
        let protected = Router::new()
            .route("/protected", get(|| async {}))
            .route_layer(middleware::from_fn(require_secure_connection));
        let router = Router::new()
            .route("/unprotected", get(|| async {}))
            .merge(protected);
        if let Some(connection_info) = connection_info {
            router.layer(Extension(connection_info))
        } else {
            router
        }
    }

    async fn status(router: Router, path: &str) -> StatusCode {
        router
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap()
            .status()
    }
}

mod debug {
    use std::fmt::Debug;
    use std::fmt::Formatter;
    use std::fmt::Result;

    use nameth::NamedType as _;
    use trz_gateway_server::server::gateway_config::GatewayConfig as _;

    use super::TerminalBackendServer;

    impl Debug for TerminalBackendServer {
        fn fmt(&self, f: &mut Formatter<'_>) -> Result {
            f.debug_struct(TerminalBackendServer::type_name())
                .field("host", &self.host())
                .field("ports", &self.ports())
                .finish()
        }
    }
}
