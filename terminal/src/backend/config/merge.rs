use std::ops::Deref;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tracing::warn;
use trz_gateway_server::server::acme::AcmeConfig;

use super::Config;
use super::ConfigFile;
use super::ConfigImpl;
use super::mesh::ClientIdentityConfig;
use super::mesh::GatewayConfig;
use super::mesh::MeshConfig;
use super::mesh::MeshWebRtcConfig;
use super::p2p::IceServerConfig;
use super::server::AuthenticationConfig;
use super::server::ConfigReloadConfig;
use super::server::EditorConfig;
use super::server::NannyConfig;
use super::server::P2pRegistrationConfig;
use super::server::SearchConfig;
use super::server::ServerConfig;
use super::server::TerminalConfig;
use super::server::TilesConfig;
use super::server::TlsConfig;
use super::server::TokenConfig;
use super::types::ArcPath;
use super::types::ConfigFileTypes;
use super::types::RuntimeTypes;
use crate::backend::HOST;
use crate::backend::PORT;
use crate::backend::auth::DEFAULT_TOKEN_LIFETIME;
use crate::backend::auth::DEFAULT_TOKEN_REFRESH;
use crate::backend::cli::Cli;
use crate::backend::home;
use crate::backend::terrazzo_home;

impl ConfigFile {
    pub fn merge(self, cli: &Cli) -> Config {
        Config(ConfigImpl {
            server: merge_server_config(&self.server, cli).into(),
            mesh: merge_mesh_config(self.mesh.as_deref()),
            set_current_endpoint: cli.set_current_endpoint.as_deref().map(Arc::from),
        })
    }
}

impl Config {
    pub fn to_config_file(&self) -> ConfigFile {
        let ConfigImpl { server, mesh, .. } = self.deref();
        let letsencrypt = &server.tls.letsencrypt;
        ConfigFile(ConfigImpl {
            set_current_endpoint: None,
            server: Arc::from(ServerConfig {
                nanny: NannyConfig {
                    interval: Some(humantime::format_duration(server.nanny.interval).to_string()),
                    restart_delay: Some(
                        humantime::format_duration(server.nanny.restart_delay).to_string(),
                    ),
                },
                host: Some(server.host.clone()),
                ports: server.ports.clone(),
                auth: AuthenticationConfig {
                    mtls: server.auth.mtls.clone(),
                    password: server.auth.password.clone(),
                    tokens: TokenConfig {
                        lifetime: Some(
                            humantime::format_duration(server.auth.tokens.lifetime).to_string(),
                        ),
                        refresh_threshold: Some(
                            humantime::format_duration(server.auth.tokens.refresh_threshold)
                                .to_string(),
                        ),
                    },
                },
                terminal: TerminalConfig {
                    shell: server.terminal.shell.clone(),
                    cd_command: server.terminal.cd_command.clone(),
                    disconnect_timeout: Some(
                        humantime::format_duration(server.terminal.disconnect_timeout).to_string(),
                    ),
                    state_directory: server.terminal.state_directory.as_ref().map(collapse_tilde),
                },
                tiles: TilesConfig {
                    file: server.tiles.file.as_ref().map(collapse_tilde),
                },
                editor: EditorConfig {
                    trash: Some(collapse_tilde(&server.editor.trash)),
                    git_trash: server.editor.git_trash.as_ref().map(collapse_tilde),
                    search: SearchConfig {
                        cache_directory: Some(server.editor.search.cache_directory.clone()),
                        refresh_interval: Some(
                            humantime::format_duration(server.editor.search.refresh_interval)
                                .to_string(),
                        ),
                        stale_after: Some(
                            humantime::format_duration(server.editor.search.stale_after)
                                .to_string(),
                        ),
                    },
                    max_entries: Some(server.editor.max_entries),
                },
                pidfile: Some(collapse_tilde(&server.pidfile)),
                tls: TlsConfig {
                    private_root_ca: Some(collapse_tilde(&server.tls.private_root_ca)),
                    renewal_threshold: Some(
                        humantime::format_duration(server.tls.renewal_threshold).to_string(),
                    ),
                    letsencrypt: letsencrypt.as_deref().map(|letsencrypt| {
                        Arc::from(AcmeConfig {
                            environment: letsencrypt.environment,
                            credentials: letsencrypt.credentials.clone(),
                            contact: letsencrypt.contact.clone(),
                            domains: letsencrypt.domains.clone(),
                            certificate: letsencrypt.certificate.clone(),
                            private_key: Some(collapse_tilde(&letsencrypt.private_key)),
                        })
                    }),
                },
                reload: ConfigReloadConfig {
                    watch: Some(server.reload.watch),
                    poll_strategy: server.reload.poll_strategy.clone(),
                },
                p2p_registration: server.p2p_registration.as_ref().map(|p2p| {
                    P2pRegistrationConfig {
                        signaling_url: Some(p2p.signaling_url.clone()),
                        server_name: Some(p2p.server_name.clone()),
                        ice_servers: p2p.ice_servers.clone(),
                        retry_strategy: Some(p2p.retry_strategy.clone()),
                        handshake_timeout: Some(
                            humantime::format_duration(p2p.handshake_timeout).to_string(),
                        ),
                        authorization_bearer_token: p2p.authorization_bearer_token.clone(),
                        max_sessions: p2p.max_sessions,
                    }
                }),
            }),
            mesh: mesh.as_ref().map(|mesh| {
                Arc::from(MeshConfig {
                    client_name: Some(mesh.client_name.clone()),
                    gateway: GatewayConfig {
                        url: Some(mesh.gateway.url.clone()),
                        sni_override: mesh.gateway.sni_override.clone(),
                        root_ca: mesh.gateway.root_ca.as_ref().map(collapse_tilde),
                    },
                    identity: ClientIdentityConfig {
                        certificate: Some(collapse_tilde(&mesh.identity.certificate)),
                        renewal_threshold: Some(
                            humantime::format_duration(mesh.identity.renewal_threshold).to_string(),
                        ),
                    },
                    retry_strategy: Some(mesh.retry_strategy.clone()),
                    web_rtc: mesh.web_rtc.as_ref().map(|web_rtc| MeshWebRtcConfig {
                        signaling_url: Some(web_rtc.signaling_url.clone()),
                        server_name: Some(web_rtc.server_name.clone()),
                        ice_servers: web_rtc.ice_servers.clone(),
                        signaling_timeout: Some(
                            humantime::format_duration(web_rtc.signaling_timeout).to_string(),
                        ),
                        handshake_timeout: Some(
                            humantime::format_duration(web_rtc.handshake_timeout).to_string(),
                        ),
                        connect_timeout: Some(
                            humantime::format_duration(web_rtc.connect_timeout).to_string(),
                        ),
                    }),
                })
            }),
        })
    }
}

fn merge_letsencrypt_config(
    letsencrypt: Option<&AcmeConfig<ConfigFileTypesPath>>,
) -> Option<Arc<AcmeConfig<ArcPath>>> {
    letsencrypt.map(|letsencrypt| {
        Arc::from(AcmeConfig {
            environment: letsencrypt.environment,
            credentials: letsencrypt.credentials.clone(),
            contact: letsencrypt.contact.clone(),
            domains: letsencrypt.domains.clone(),
            certificate: letsencrypt.certificate.clone(),
            private_key: letsencrypt
                .private_key
                .as_deref()
                .map(expand_tilde)
                .unwrap_or_else(|| terrazzo_home().join("letsencrypt.key"))
                .into(),
        })
    })
}

type ConfigFileTypesPath = <ConfigFileTypes as super::types::ConfigTypes>::Path;

fn merge_server_config(
    server: &ServerConfig<ConfigFileTypes>,
    cli: &Cli,
) -> ServerConfig<RuntimeTypes> {
    let port = cli.port.or(server.ports.first().cloned()).unwrap_or(PORT);
    let ports = if !cli.ports.is_empty() {
        std::iter::once(port).chain(cli.ports.clone()).collect()
    } else if !server.ports.is_empty() {
        server.ports.clone()
    } else {
        vec![PORT]
    };
    ServerConfig {
        nanny: NannyConfig {
            interval: parse_duration(server.nanny.interval.as_deref())
                .filter(|duration| !duration.is_zero())
                .unwrap_or(Duration::from_secs(3600)),
            restart_delay: parse_duration(server.nanny.restart_delay.as_deref())
                .unwrap_or(Duration::from_secs(5)),
        },
        host: {
            let host = cli.host.as_deref();
            let host = host.or(server.host.as_deref());
            host.unwrap_or(HOST).to_owned()
        },
        ports,
        auth: AuthenticationConfig {
            mtls: server.auth.mtls.clone(),
            password: server.auth.password.clone(),
            tokens: TokenConfig {
                lifetime: parse_duration(server.auth.tokens.lifetime.as_deref())
                    .unwrap_or(DEFAULT_TOKEN_LIFETIME),
                refresh_threshold: parse_duration(server.auth.tokens.refresh_threshold.as_deref())
                    .unwrap_or(DEFAULT_TOKEN_REFRESH),
            },
        },
        terminal: TerminalConfig {
            shell: server.terminal.shell.clone(),
            cd_command: server.terminal.cd_command.clone(),
            disconnect_timeout: parse_duration(server.terminal.disconnect_timeout.as_deref())
                .unwrap_or(Duration::from_secs(60)),
            state_directory: server
                .terminal
                .state_directory
                .as_deref()
                .map(expand_tilde)
                .map(Arc::from),
        },
        tiles: TilesConfig {
            file: server
                .tiles
                .file
                .as_deref()
                .map(expand_tilde)
                .or_else(|| {
                    cli.config_file
                        .as_deref()
                        .map(|path| path.with_file_name("tiles.json"))
                })
                .map(Arc::from),
        },
        editor: EditorConfig {
            trash: server
                .editor
                .trash
                .as_deref()
                .map(expand_tilde)
                .unwrap_or_else(|| terrazzo_home().join("trash"))
                .into(),
            git_trash: server
                .editor
                .git_trash
                .as_deref()
                .map(expand_tilde)
                .map(Arc::from),
            search: SearchConfig {
                cache_directory: server
                    .editor
                    .search
                    .cache_directory
                    .clone()
                    .unwrap_or_else(|| Path::new(".tantivy-cache").into()),
                refresh_interval: parse_duration(server.editor.search.refresh_interval.as_deref())
                    .unwrap_or(Duration::from_secs(60 * 60)),
                stale_after: parse_duration(server.editor.search.stale_after.as_deref())
                    .unwrap_or(Duration::from_secs(5 * 60)),
            },
            max_entries: server.editor.max_entries.unwrap_or(2000),
        },
        pidfile: {
            let pidfile = cli.pidfile.as_deref();
            let pidfile = pidfile.or(server.pidfile.as_deref()).map(expand_tilde);
            pidfile.unwrap_or_else(|| terrazzo_home().join(format!("terminal-{port}.pid")))
        }
        .into(),
        tls: TlsConfig {
            private_root_ca: server
                .tls
                .private_root_ca
                .as_deref()
                .map(expand_tilde)
                .unwrap_or_else(|| terrazzo_home().join("root_ca"))
                .into(),
            renewal_threshold: parse_duration(server.tls.renewal_threshold.as_deref())
                .unwrap_or(Duration::from_secs(1) * 3600 * 24 * 30),
            letsencrypt: merge_letsencrypt_config(server.tls.letsencrypt.as_deref()),
        },
        reload: ConfigReloadConfig {
            watch: server.reload.watch.unwrap_or(true),
            poll_strategy: server.reload.poll_strategy.clone(),
        },
        p2p_registration: merge_p2p_registration(server.p2p_registration.as_ref()),
    }
}

fn merge_p2p_registration(
    p2p: Option<&P2pRegistrationConfig<ConfigFileTypes>>,
) -> Option<P2pRegistrationConfig<RuntimeTypes>> {
    let p2p = p2p?;
    Some(P2pRegistrationConfig {
        signaling_url: p2p.signaling_url.clone()?,
        server_name: p2p.server_name.clone()?,
        ice_servers: default_ice_servers(&p2p.ice_servers),
        retry_strategy: p2p.retry_strategy.clone().unwrap_or_default(),
        handshake_timeout: parse_duration(p2p.handshake_timeout.as_deref())
            .unwrap_or(Duration::from_secs(30)),
        authorization_bearer_token: p2p.authorization_bearer_token.clone(),
        max_sessions: Some(p2p.max_sessions.unwrap_or(64)),
    })
}

fn parse_duration(duration: Option<&str>) -> Option<Duration> {
    duration.and_then(|duration| {
        humantime::parse_duration(duration)
            .inspect_err(|error| warn!("Failed to parse '{duration}': {error}"))
            .ok()
    })
}

fn merge_mesh_config(
    mesh: Option<&MeshConfig<ConfigFileTypes>>,
) -> Option<Arc<MeshConfig<RuntimeTypes>>> {
    Some(Arc::from(MeshConfig {
        client_name: mesh.and_then(|m| m.client_name.to_owned())?,
        gateway: GatewayConfig {
            url: mesh.and_then(|m| m.gateway.url.to_owned())?,
            sni_override: mesh.and_then(|m| m.gateway.sni_override.to_owned()),
            root_ca: mesh
                .and_then(|m| m.gateway.root_ca.as_deref().map(expand_tilde))
                .map(Arc::from),
        },
        identity: ClientIdentityConfig {
            certificate: mesh
                .and_then(|m| m.identity.certificate.as_deref().map(expand_tilde))
                .unwrap_or_else(|| terrazzo_home().join("client_certificate"))
                .into(),
            renewal_threshold: mesh
                .and_then(|mesh| parse_duration(mesh.identity.renewal_threshold.as_deref()))
                .unwrap_or(Duration::from_secs(3600 * 24 * 30)),
        },
        retry_strategy: mesh
            .and_then(|mesh| mesh.retry_strategy.clone())
            .unwrap_or_default(),
        web_rtc: merge_mesh_web_rtc(mesh.and_then(|mesh| mesh.web_rtc.as_ref())),
    }))
}

fn merge_mesh_web_rtc(
    web_rtc: Option<&MeshWebRtcConfig<ConfigFileTypes>>,
) -> Option<MeshWebRtcConfig<RuntimeTypes>> {
    let web_rtc = web_rtc?;
    Some(MeshWebRtcConfig {
        signaling_url: web_rtc.signaling_url.clone()?,
        server_name: web_rtc.server_name.clone()?,
        ice_servers: default_ice_servers(&web_rtc.ice_servers),
        signaling_timeout: parse_duration(web_rtc.signaling_timeout.as_deref())
            .unwrap_or(Duration::from_secs(10)),
        handshake_timeout: parse_duration(web_rtc.handshake_timeout.as_deref())
            .unwrap_or(Duration::from_secs(30)),
        connect_timeout: parse_duration(web_rtc.connect_timeout.as_deref())
            .unwrap_or(Duration::from_secs(45)),
    })
}

fn default_ice_servers(ice_servers: &[IceServerConfig]) -> Vec<IceServerConfig> {
    match ice_servers.is_empty() {
        true => vec![IceServerConfig::google_stun()],
        false => ice_servers.to_vec(),
    }
}

fn expand_tilde(path: impl AsRef<Path>) -> PathBuf {
    let path = path.as_ref();
    if let Ok(stripped) = path.strip_prefix("~") {
        return Path::new(&home()).join(stripped);
    }
    path.to_owned()
}

fn collapse_tilde<P: From<PathBuf>>(path: impl AsRef<Path>) -> P {
    let path = path.as_ref();
    path.strip_prefix(home())
        .map(|p| [Path::new("~"), p].into_iter().collect())
        .unwrap_or_else(|_error: std::path::StripPrefixError| path.to_owned())
        .into()
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;
    use std::time::Duration;

    use trz_gateway_common::p2p::GOOGLE_STUN;
    use trz_gateway_common::retry_strategy::RetryStrategy;

    use super::AuthenticationConfig;
    use super::Config;
    use super::ConfigFile;
    use super::ConfigImpl;
    use super::ConfigReloadConfig;
    use super::EditorConfig;
    use super::NannyConfig;
    use super::SearchConfig;
    use super::ServerConfig;
    use super::TerminalConfig;
    use super::TilesConfig;
    use super::TlsConfig;
    use super::TokenConfig;
    use super::parse_duration;
    use crate::backend::config::types::RuntimeTypes;
    use crate::backend::home;
    use crate::backend::terrazzo_home;

    #[test]
    fn mtls_hosts_and_client_lists_round_trip() {
        let config = toml::from_str::<ConfigFile>(&format!(
            "[server]\nports = []\n[server.auth.mtls]\n'secure.example' = [{{ cn = 'client', sha256 = '{}' }}, {{ cn = 'other', sha256 = '{}' }}]\n'locked.example' = []",
            "ab".repeat(32), "cd".repeat(32),
        )).unwrap().merge(&Default::default());
        let mtls = config.server.mtls().unwrap();
        assert_eq!(mtls.hosts["secure.example"].len(), 2);
        assert!(mtls.hosts["locked.example"].is_empty());
        let serialized = toml::to_string(&config.to_config_file()).unwrap();
        let round_trip = toml::from_str::<ConfigFile>(&serialized)
            .unwrap()
            .merge(&Default::default());
        assert_eq!(round_trip.server.auth.mtls, config.server.auth.mtls);
        let disabled = toml::from_str::<ConfigFile>("[server]\nports = []")
            .unwrap()
            .merge(&Default::default());
        assert!(disabled.server.mtls().is_none());
    }

    #[test]
    fn expand_tilde() {
        assert!(!home().ends_with("/"));
        assert_eq!(
            home().join("home/path"),
            super::expand_tilde("~//home/path")
        );
        assert_eq!(Path::new("~home/path"), super::expand_tilde("~home/path"));
        assert_eq!(
            Path::new("/~/home/path"),
            super::expand_tilde("/~/home/path")
        );
    }

    #[test]
    fn collapse_tilde() {
        assert_eq!(
            "~/home/path",
            super::collapse_tilde::<super::ArcPath>(format!("{}/home/path", home().display()))
                .display()
                .to_string()
        );
        assert_eq!(
            format!(
                "~/{}/home/path",
                home().display().to_string().trim_matches('/')
            ),
            super::collapse_tilde::<super::ArcPath>(format!(
                "{home}{home}/home/path",
                home = home().display()
            ))
            .display()
            .to_string()
        );
    }

    #[test]
    fn merge_defaults_to_watcher_enabled_without_polling() {
        let config = ConfigFile::default().merge(&Default::default());

        assert_eq!(config.server.editor.max_entries, 2000);
        assert!(config.server.reload.watch);
        assert_eq!(config.server.reload.poll_strategy, None);
    }

    #[test]
    fn letsencrypt_private_key_defaults_and_round_trips_as_a_path() {
        let config_file: ConfigFile = toml::from_str(
            r#"
[server.tls.letsencrypt]
environment = "Staging"
contact = "mailto:test@example.com"
domains = ["example.com"]
certificate = "PUBLIC CERTIFICATE"
"#,
        )
        .unwrap();

        let config = config_file.merge(&Default::default());
        let letsencrypt = config.server.tls.letsencrypt.as_ref().unwrap();
        assert_eq!(
            letsencrypt.private_key.as_ref(),
            terrazzo_home().join("letsencrypt.key")
        );

        let serialized = toml::to_string(&config.to_config_file()).unwrap();
        assert!(serialized.contains("private_key = \"~/.terrazzo/letsencrypt.key\""));
        assert!(serialized.contains("certificate = \"PUBLIC CERTIFICATE\""));
        assert!(!serialized.contains("PRIVATE KEY"));
    }

    #[test]
    fn config_file_round_trip_preserves_watcher_and_polling() {
        let config = Config::from(ConfigImpl {
            server: Arc::from(ServerConfig::<RuntimeTypes> {
                nanny: NannyConfig {
                    interval: Duration::from_secs(3600),
                    restart_delay: Duration::from_secs(5),
                },
                terminal: TerminalConfig {
                    disconnect_timeout: Duration::from_secs(60),
                    state_directory: Some(Path::new("test-terminals").into()),
                    shell: Some("echo test; exec /bin/bash -i".into()),
                    cd_command: Some("cd -- {path}".into()),
                },
                tiles: TilesConfig { file: None },
                host: "localhost".into(),
                ports: vec![3000],
                auth: AuthenticationConfig {
                    mtls: Default::default(),
                    password: None,
                    tokens: TokenConfig {
                        lifetime: parse_duration(Some("5m")).unwrap(),
                        refresh_threshold: parse_duration(Some("4m 50s")).unwrap(),
                    },
                },
                editor: EditorConfig {
                    trash: terrazzo_home().join("trash").into(),
                    git_trash: Some(Path::new(".trash").into()),
                    search: SearchConfig {
                        cache_directory: Path::new(".search-cache").into(),
                        refresh_interval: Duration::from_secs(7200),
                        stale_after: Duration::from_secs(600),
                    },
                    max_entries: 123,
                },
                pidfile: terrazzo_home().join("test.pid").into(),
                tls: TlsConfig {
                    private_root_ca: terrazzo_home().join("root_ca").into(),
                    renewal_threshold: parse_duration(Some("30days")).unwrap(),
                    letsencrypt: None,
                },
                reload: ConfigReloadConfig {
                    watch: false,
                    poll_strategy: Some(RetryStrategy::fixed(Duration::from_secs(60))),
                },
                p2p_registration: None,
            }),
            mesh: Default::default(),
            set_current_endpoint: None,
        });

        let round_trip = config.to_config_file().merge(&Default::default());
        assert_eq!(
            round_trip.server.terminal.state_directory,
            config.server.terminal.state_directory
        );
        assert_eq!(round_trip.server.auth.mtls, config.server.auth.mtls);

        assert_eq!(
            round_trip.server.terminal.shell.as_deref(),
            Some("echo test; exec /bin/bash -i")
        );
        assert_eq!(
            round_trip.server.terminal.cd_command.as_deref(),
            Some("cd -- {path}")
        );
        assert_eq!(
            &*round_trip.server.editor.trash,
            terrazzo_home().join("trash")
        );
        assert_eq!(
            round_trip.server.editor.git_trash.as_deref(),
            Some(Path::new(".trash"))
        );
        assert_eq!(
            &*round_trip.server.editor.search.cache_directory,
            Path::new(".search-cache")
        );
        assert_eq!(round_trip.server.editor.max_entries, 123);
        assert_eq!(
            round_trip.server.editor.search.refresh_interval,
            Duration::from_secs(7200)
        );
        assert_eq!(
            round_trip.server.editor.search.stale_after,
            Duration::from_secs(600)
        );
        assert!(!round_trip.server.reload.watch);
        assert_eq!(
            round_trip.server.reload.poll_strategy,
            Some(RetryStrategy::fixed(Duration::from_secs(60)))
        );
    }

    #[test]
    fn p2p_config_defaults_and_round_trips() {
        let config_file: ConfigFile = toml::from_str(
            r#"
[server]
ports = []

[server.p2p_registration]
signaling_url = "http://signal.example:3000"
server_name = "gateway-node"
authorization_bearer_token = "secret"

[mesh]
client_name = "client-node"
[mesh.gateway]
url = "https://gateway.internal"

[mesh.web_rtc]
signaling_url = "http://signal.example:3000"
server_name = "gateway-node"
"#,
        )
        .unwrap();

        let config = config_file.merge(&Default::default());
        let web_rtc = config.mesh.as_ref().unwrap().web_rtc.as_ref().unwrap();
        assert_eq!(web_rtc.signaling_url, "http://signal.example:3000");
        assert_eq!(web_rtc.server_name, "gateway-node");
        assert_eq!(web_rtc.ice_servers[0].urls, vec![GOOGLE_STUN]);
        assert_eq!(web_rtc.signaling_timeout, Duration::from_secs(10));
        assert_eq!(web_rtc.handshake_timeout, Duration::from_secs(30));
        assert_eq!(web_rtc.connect_timeout, Duration::from_secs(45));

        let registration = config.server.p2p_registration.as_ref().unwrap();
        assert_eq!(registration.server_name, "gateway-node");
        assert_eq!(registration.ice_servers[0].urls, vec![GOOGLE_STUN]);
        assert_eq!(registration.max_sessions, Some(64));
        assert!(!format!("{registration:?}").contains("secret"));

        let round_trip = config.to_config_file().merge(&Default::default());
        let round_trip_web_rtc = round_trip.mesh.as_ref().unwrap().web_rtc.as_ref().unwrap();
        assert_eq!(round_trip_web_rtc.signaling_url, web_rtc.signaling_url);
        assert_eq!(round_trip_web_rtc.server_name, web_rtc.server_name);
        assert_eq!(round_trip_web_rtc.ice_servers, web_rtc.ice_servers);
        assert_eq!(
            round_trip
                .server
                .p2p_registration
                .as_ref()
                .unwrap()
                .server_name,
            registration.server_name
        );
    }
}
