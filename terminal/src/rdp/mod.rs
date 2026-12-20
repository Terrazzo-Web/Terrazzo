use terrazzo::envelope;

mod api;
#[cfg(feature = "rdp-client")]
mod client;
#[cfg(feature = "rdp-client")]
mod connector_config;
#[cfg(feature = "rdp-server")]
pub(crate) mod password;
#[cfg(feature = "rdp-server")]
mod service;
#[cfg(feature = "rdp-client")]
pub mod ui;

pub(crate) const OBFUSCATED_PREFIX: &str = "OBFUSCATED:";

/// RDP connection settings persisted in tiles.json.
#[envelope]
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct RdpConfig {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub certificate_sha256: Option<String>,
}

impl Default for RdpConfigPtr {
    fn default() -> Self {
        RdpConfig::default().into()
    }
}

// Keep the persisted settings flat, independent of the shared envelope.
impl serde::Serialize for RdpConfigPtr {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.as_ref().serialize(serializer)
    }
}

impl<'de> serde::Deserialize<'de> for RdpConfigPtr {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        RdpConfig::deserialize(deserializer).map(Into::into)
    }
}

impl Default for RdpConfig {
    fn default() -> Self {
        Self {
            host: "localhost".into(),
            port: 3389,
            username: String::new(),
            password: String::new(),
            certificate_sha256: None,
        }
    }
}
