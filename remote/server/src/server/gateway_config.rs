//! Configuration for the Terrazzo Gateway.

use std::path::PathBuf;

use tokio::sync::watch;
use trz_gateway_common::is_global::IsGlobal;
use trz_gateway_common::security_configuration::HasDynamicSecurityConfig;
use trz_gateway_common::security_configuration::HasSecurityConfig;
use trz_gateway_common::security_configuration::certificate::CertificateConfig;

use crate::server::http_or_https::HttpOrHttpsHooks;

use self::app_config::AppConfig;
use self::mtls::MtlsConfigPtr;
use self::p2p::P2pRegistrationConfig;

pub mod app_config;
mod arc;
pub mod mtls;
pub mod p2p;

pub trait Ports: std::ops::Deref<Target = [u16]> + Clone + std::fmt::Debug {}
impl<T: std::ops::Deref<Target = [u16]> + Clone + std::fmt::Debug> Ports for T {}

/// Configuration for the Terrazzo Gateway.
pub trait GatewayConfig: IsGlobal + std::fmt::Debug {
    /// Whether to enable tracing.
    fn enable_tracing(&self) -> bool {
        true
    }

    /// Host to listen to.
    fn host(&self) -> String {
        "127.0.0.1".into()
    }

    /// Port to listen to.
    fn ports(&self) -> impl Ports + 'static {
        vec![if cfg!(debug_assertions) { 3000 } else { 3001 }]
    }

    fn set_current_endpoint(&self) -> Option<PathBuf> {
        None
    }

    /// Optional outbound WebRTC registration for serving this gateway behind NAT.
    fn p2p_registration(&self) -> Option<P2pRegistrationConfig> {
        None
    }

    /// Live hostname-specific mTLS policy.
    fn mtls(&self) -> watch::Receiver<Option<MtlsConfigPtr>> {
        watch::channel(None).1
    }

    /// The root CA is used to issue the client certificates.
    ///
    /// This asset is never rotated, even if the private key leaks.
    /// Security is based on the signed extension of client certificates.
    type RootCaConfig: HasSecurityConfig + Clone + std::fmt::Debug;

    /// See [GatewayConfig::RootCaConfig]
    fn root_ca(&self) -> Self::RootCaConfig;

    /// The TLS certificate used to listen to HTTPS connections.
    ///
    /// This certificate must share the same PKI as the [client certificate issuer](GatewayConfig::client_certificate_issuer).
    type TlsConfig: CertificateConfig + std::fmt::Debug;

    /// See [GatewayConfig::TlsConfig]
    fn tls(&self) -> Self::TlsConfig;

    /// The certificate used to sign and validate the custom extension
    /// of client X509 certificates.
    ///
    /// This certificate must share the same PKI as the [TLS server certificate](GatewayConfig::tls).
    type ClientCertificateIssuerConfig: HasDynamicSecurityConfig + std::fmt::Debug;

    /// See [GatewayConfig::ClientCertificateIssuerConfig]
    fn client_certificate_issuer(&self) -> Self::ClientCertificateIssuerConfig;

    /// Configures the routes served by Terrazzo Gateway HTTP server.
    fn app_config(&self) -> impl AppConfig {
        |_server, router| router
    }

    type ConnectionHooks: HttpOrHttpsHooks;
}
