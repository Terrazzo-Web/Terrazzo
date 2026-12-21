use std::ops::Deref;
use std::path::PathBuf;
use std::sync::Arc;

use serde::Deserialize;
use serde::Serialize;
use trz_gateway_common::certificate_info::CertificateInfo;
use trz_gateway_common::dynamic_config::DynamicConfig;

use super::types::ConfigTypes;
use super::types::RuntimeTypes;
use crate::backend::config::p2p::IceServerConfig;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MeshConfig<T: ConfigTypes = RuntimeTypes> {
    /// The Client name.
    pub client_name: T::String,

    pub gateway: GatewayConfig<T>,

    pub identity: ClientIdentityConfig<T>,

    /// The strategy to retry connecting.
    pub retry_strategy: T::RetryStrategy,

    /// Optional WebRTC transport. When absent, connect directly to `gateway_url`.
    pub web_rtc: Option<MeshWebRtcConfig<T>>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GatewayConfig<T: ConfigTypes = RuntimeTypes> {
    /// The Gateway endpoint.
    pub url: T::String,

    /// The TLS server name to validate when connecting to the Gateway endpoint.
    pub sni_override: T::MaybeString,

    /// The Gateway CA.
    ///
    /// This is the Root CA of the Gateway server certificate.
    pub root_ca: T::MaybePath,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ClientIdentityConfig<T: ConfigTypes = RuntimeTypes> {
    /// The file to store the client certificate.
    pub certificate: T::Path,

    pub renewal_threshold: T::Duration,
}


#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MeshWebRtcConfig<T: ConfigTypes = RuntimeTypes> {
    /// Public signaling node URL.
    pub signaling_url: T::String,

    /// Routing name registered by the target gateway.
    pub server_name: T::String,

    /// STUN/TURN servers. An empty list defaults to GOOGLE_STUN during merge.
    #[serde(default)]
    pub ice_servers: Vec<IceServerConfig>,

    pub signaling_timeout: T::Duration,
    pub handshake_timeout: T::Duration,
    pub connect_timeout: T::Duration,
}

#[derive(Clone)]
pub struct DynamicMeshConfig(DynamicConfig<Option<Arc<MeshConfig>>>);

impl Deref for DynamicMeshConfig {
    type Target = DynamicConfig<Option<Arc<MeshConfig>>>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl From<DynamicConfig<Option<Arc<MeshConfig>>>> for DynamicMeshConfig {
    fn from(value: DynamicConfig<Option<Arc<MeshConfig>>>) -> Self {
        Self(value)
    }
}

impl MeshConfig {
    pub fn client_certificate_paths(&self) -> CertificateInfo<PathBuf> {
        const CLIENT_CERTIFICATE_FILE_SUFFIX: CertificateInfo<&str> = CertificateInfo {
            certificate: "cert",
            private_key: "key",
        };

        CLIENT_CERTIFICATE_FILE_SUFFIX
            .map(|suffix| self.identity.certificate.with_added_extension(suffix))
    }
}
