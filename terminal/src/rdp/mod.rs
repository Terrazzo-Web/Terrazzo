mod api;
#[cfg(feature = "client")]
mod client;
#[cfg(feature = "client")]
mod connector_config;
#[cfg(feature = "server")]
mod service;
#[cfg(feature = "client")]
pub mod ui;

/// RDP connection settings persisted in tiles.json.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub certificate_sha256: Option<String>,
}

impl Default for Config {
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
