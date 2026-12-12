use std::ops::Deref;
use std::sync::Arc;

use serde::Deserialize;
use serde::Serialize;
use trz_gateway_common::dynamic_config::DynamicConfig;
use trz_gateway_common::p2p::credential::Credential;
use trz_gateway_server::server::gateway_config::mtls::MtlsConfigPtr;

use super::types::ConfigTypes;
use super::types::Password;
use super::types::RuntimeTypes;
use crate::backend::config::p2p::IceServerConfig;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ServerConfig<T: ConfigTypes = RuntimeTypes> {
    /// Time between nanny update checks; defaults to 1h. Read at nanny startup.
    pub nanny_check_interval: T::Duration,

    /// Delay before restarting an exited terminal; defaults to 5s. Read at nanny startup.
    pub nanny_restart_delay: T::Duration,

    /// The TCP host to listen to.
    pub host: T::String,

    /// The TCP ports to listen to.
    pub ports: T::Ports,

    /// DNS hostname requiring mTLS; absent or empty disables it. Supports live updates.
    #[serde(default)]
    pub mtls_host: T::MaybeString,

    /// Required subject CN of the accepted client certificate when mtls_host is set.
    #[serde(default)]
    pub mtls_client_cn: T::MaybeString,

    /// Required SHA-256 of the full DER client certificate (64 hex digits).
    #[serde(default)]
    pub mtls_client_sha256: T::MaybeString,

    /// The shell command to run for new terminals.
    #[serde(rename = "terminal-shell", alias = "terminal_shell")]
    pub terminal_shell: Option<String>,

    /// How long detached terminals survive without their parent (default 60s).
    #[serde(default)]
    pub terminal_disconnect_timeout: T::Duration,

    /// Directory for terminal sockets and state, read at startup.
    /// Defaults to terminals beside the config file.
    #[serde(default)]
    pub terminals_directory: T::MaybePath,

    /// Command template for a text editor terminal. `{path}` is POSIX-shell quoted.
    #[serde(
        default,
        rename = "terminal-cd",
        alias = "terminal_cd",
        deserialize_with = "deserialize_terminal_cd"
    )]
    pub terminal_cd: Option<String>,

    /// The JSON file storing the tile layout, loaded at startup.
    /// Defaults to tiles.json beside the CLI config file; None disables persistence.
    pub tiles_file: T::MaybePath,

    /// The folder where deleted text-editor files are moved.
    pub trash: T::Path,

    /// The folder, relative to a Git repository root, where deleted Git files are moved.
    pub git_trash: T::MaybePath,

    /// The folder, relative to a Git repository root, where Tantivy indexes are stored.
    pub tantivy_cache: T::Path,

    /// Maximum entries returned by folder and Git file listings; defaults to 2,000.
    #[serde(default)]
    pub max_files_list: T::Usize,

    /// How often to fully reconcile cached search indexes.
    pub search_index_refresh: T::Duration,

    /// How old a full reconciliation may be when a search finishes.
    pub search_index_stale_after: T::Duration,

    pub set_current_endpoint: T::MaybePath,

    /// The file to store the pid of the daemon while it is running,
    pub pidfile: T::Path,

    /// The file to the store private Root CA.
    pub private_root_ca: T::Path,

    /// The password to login to the UI.
    pub password: Option<Password>,
    pub token_lifetime: T::Duration,
    pub token_refresh: T::Duration,

    /// Whether to watch the config file for live updates.
    pub config_file_watcher: T::MaybeBool,

    /// Polling strategy for the config file
    pub config_file_poll_strategy: T::MaybeRetryStrategy,

    /// Certificates renewal strategy
    pub certificate_renewal_threshold: T::Duration,

    /// Optional outbound WebRTC registration for serving this gateway behind NAT.
    pub p2p_registration: Option<P2pRegistrationConfig<T>>,
}

impl ServerConfig {
    pub(crate) fn mtls(&self) -> Option<MtlsConfigPtr> {
        MtlsConfigPtr::from_settings(
            self.mtls_host.as_deref(),
            self.mtls_client_cn.as_deref().unwrap_or_default(),
            self.mtls_client_sha256.as_deref().unwrap_or_default(),
        )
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
        return Err(serde::de::Error::custom("terminal-cd must contain {path}"));
    }
    Ok(template)
}

#[cfg(test)]
mod tests {
    use super::ServerConfig;
    use crate::backend::config::types::ConfigFileTypes;

    #[test]
    fn terminal_cd_default_alias_and_validation() {
        let defaults = toml::to_string(&ServerConfig::<ConfigFileTypes>::default()).unwrap();
        let parse = |prefix: &str| {
            toml::from_str::<ServerConfig<ConfigFileTypes>>(&format!("{prefix}\n{defaults}"))
        };
        assert!(parse("").unwrap().terminal_cd.is_none());
        for key in ["terminal-cd", "terminal_cd"] {
            assert_eq!(
                parse(&format!("{key} = 'builtin cd -- {{path}}'"))
                    .unwrap()
                    .terminal_cd
                    .as_deref(),
                Some("builtin cd -- {path}")
            );
        }
        assert!(
            parse("terminal-cd = 'cd /tmp'")
                .unwrap_err()
                .to_string()
                .contains("must contain {path}")
        );
    }
}
