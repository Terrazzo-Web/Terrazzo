use std::collections::BTreeMap;
use std::ops::Deref;
use std::sync::Arc;

use serde::Deserialize;
use serde::Serialize;
use trz_gateway_common::dynamic_config::DynamicConfig;
use trz_gateway_common::p2p::credential::Credential;
use trz_gateway_server::server::acme::AcmeConfig;
use trz_gateway_server::server::gateway_config::mtls::MtlsClient;
use trz_gateway_server::server::gateway_config::mtls::MtlsConfigPtr;

use super::types::ConfigTypes;
use super::types::Password;
use super::types::RuntimeTypes;
use crate::backend::config::p2p::IceServerConfig;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerConfig<T: ConfigTypes = RuntimeTypes> {
    /// The TCP host to listen to.
    pub host: T::String,

    /// The TCP ports to listen to.
    pub ports: T::Ports,

    /// The file to store the pid of the daemon while it is running,
    pub pidfile: T::Path,

    pub nanny: NannyConfig<T>,

    pub terminal: TerminalConfig<T>,

    pub auth: AuthenticationConfig<T>,

    pub tls: TlsConfig<T>,

    pub editor: EditorConfig<T>,

    pub tiles: TilesConfig<T>,

    pub reload: ConfigReloadConfig<T>,

    /// Optional outbound WebRTC registration for serving this gateway behind NAT.
    pub p2p_registration: Option<P2pRegistrationConfig<T>>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct NannyConfig<T: ConfigTypes = RuntimeTypes> {
    /// Time between nanny update checks; defaults to 1h. Read at nanny startup.
    pub interval: T::Duration,

    /// Delay before restarting an exited terminal; defaults to 5s. Read at nanny startup.
    pub restart_delay: T::Duration,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TerminalConfig<T: ConfigTypes = RuntimeTypes> {
    /// The shell command to run for new terminals.
    pub shell: Option<String>,

    /// Command template for a text editor terminal. `{path}` is POSIX-shell quoted.
    #[serde(default, deserialize_with = "deserialize_terminal_cd")]
    pub cd_command: Option<String>,

    /// How long detached terminals survive without their parent (default 60s).
    #[serde(default)]
    pub disconnect_timeout: T::Duration,

    /// Directory for terminal sockets and state, read at startup.
    /// Defaults to terminals beside the config file.
    #[serde(default)]
    pub state_directory: T::MaybePath,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthenticationConfig<T: ConfigTypes = RuntimeTypes> {
    /// The password to login to the UI.
    pub password: Option<Password>,

    /// Client CN, SHA-256, and optional source IP allowlists by DNS hostname. Supports live updates.
    /// An empty map disables mTLS; an empty client list rejects all clients on that host.
    #[serde(default)]
    pub mtls: BTreeMap<String, Vec<MtlsClient>>,

    pub tokens: TokenConfig<T>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TokenConfig<T: ConfigTypes = RuntimeTypes> {
    pub lifetime: T::Duration,

    /// Refresh is allowed when the remaining token lifetime falls below this value.
    pub refresh_threshold: T::Duration,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TlsConfig<T: ConfigTypes = RuntimeTypes> {
    /// The file to the store private Root CA.
    pub private_root_ca: T::Path,

    /// Certificates renewal strategy
    pub renewal_threshold: T::Duration,

    pub letsencrypt: Option<Arc<AcmeConfig<T::Path>>>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct EditorConfig<T: ConfigTypes = RuntimeTypes> {
    /// The folder where deleted text-editor files are moved.
    pub trash: T::Path,

    /// The folder, relative to a Git repository root, where deleted Git files are moved.
    pub git_trash: T::MaybePath,

    /// Maximum entries returned by folder and Git file listings; defaults to 2,000.
    #[serde(default)]
    pub max_entries: T::Usize,

    pub search: SearchConfig<T>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchConfig<T: ConfigTypes = RuntimeTypes> {
    /// The folder, relative to a Git repository root, where Tantivy indexes are stored.
    pub cache_directory: T::Path,

    /// How often to fully reconcile cached search indexes.
    pub refresh_interval: T::Duration,

    /// How old a full reconciliation may be when a search finishes.
    pub stale_after: T::Duration,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TilesConfig<T: ConfigTypes = RuntimeTypes> {
    /// The JSON file storing the tile layout, loaded at startup.
    /// Defaults to tiles.json beside the CLI config file; None disables persistence.
    pub file: T::MaybePath,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ConfigReloadConfig<T: ConfigTypes = RuntimeTypes> {
    /// Whether to watch the config file for live updates.
    pub watch: T::MaybeBool,

    /// Polling strategy for the config file
    pub poll_strategy: T::MaybeRetryStrategy,
}

impl ServerConfig {
    pub(crate) fn mtls(&self) -> Option<MtlsConfigPtr> {
        MtlsConfigPtr::from_hosts(&self.auth.mtls)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct P2pRegistrationConfig<T: ConfigTypes = RuntimeTypes> {
    pub signaling_url: T::String,
    pub server_name: T::String,

    #[serde(default)]
    pub ice_servers: Vec<IceServerConfig>,

    pub retry_strategy: T::RetryStrategy,
    pub handshake_timeout: T::Duration,
    pub authorization_bearer_token: Option<Credential>,
    pub max_sessions: Option<usize>,
}

#[derive(Clone)]
pub struct DynamicServerConfig(pub(super) DynamicConfig<Arc<ServerConfig>>);

impl Deref for DynamicServerConfig {
    type Target = DynamicConfig<Arc<ServerConfig>>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl From<DynamicConfig<Arc<ServerConfig>>> for DynamicServerConfig {
    fn from(value: DynamicConfig<Arc<ServerConfig>>) -> Self {
        Self(value)
    }
}

fn deserialize_terminal_cd<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    let template = Option::<String>::deserialize(deserializer)?;
    if template
        .as_ref()
        .is_some_and(|template| !template.contains("{path}"))
    {
        return Err(serde::de::Error::custom(
            "terminal.cd_command must contain {path}",
        ));
    }
    Ok(template)
}

#[cfg(test)]
mod tests {
    use super::TerminalConfig;
    use crate::backend::config::types::ConfigFileTypes;

    #[test]
    fn cd_command_requires_path_placeholder() {
        let parse = |text| toml::from_str::<TerminalConfig<ConfigFileTypes>>(text);
        assert!(parse("").unwrap().cd_command.is_none());
        assert_eq!(
            parse("cd_command = 'builtin cd -- {path}'")
                .unwrap()
                .cd_command
                .as_deref(),
            Some("builtin cd -- {path}")
        );
        assert!(
            parse("cd_command = 'cd /tmp'")
                .unwrap_err()
                .to_string()
                .contains("must contain {path}")
        );
    }
}
