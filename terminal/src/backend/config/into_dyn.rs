use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::SystemTime;

use notify::RecommendedWatcher;
use notify::Watcher as _;
use terrazzo::autoclone;
use tracing::Instrument as _;
use tracing::debug;
use tracing::info;
use tracing::info_span;
use tracing::trace;
use tracing::warn;
use trz_gateway_common::dynamic_config::DynamicConfig;
use trz_gateway_common::dynamic_config::DynamicConfigView as _;
use trz_gateway_common::dynamic_config::HasDiff as _;
use trz_gateway_server::server::acme::AcmeConfig;
use trz_gateway_server::server::acme::DynamicAcmeConfig;

use super::Config;
use super::ConfigFile;
use super::DynConfig;
use super::mesh::DynamicMeshConfig;
use super::server::DynamicServerConfig;
use crate::backend::cli::Cli;
use crate::backend::config::ConfigImpl;
use crate::backend::config::server::ServerConfig;

impl Config {
    #[autoclone]
    pub fn into_dyn(self, cli: Arc<Cli>) -> Arc<DynConfig> {
        let config = DynamicConfig::from(Arc::from(self));

        let server = DynamicServerConfig::from(config.derive(
            |config| config.server.clone(),
            |config, server_config| {
                if config.server.is_same(server_config) {
                    return None;
                }
                debug!("Updated server config");
                Some(Arc::from(Config::from(ConfigImpl {
                    server: server_config.clone(),
                    ..(**config).clone()
                })))
            },
        ));
        let mesh = DynamicMeshConfig::from(config.derive(
            |config| config.mesh.clone(),
            |config, mesh_config| {
                if config.mesh.is_same(mesh_config) {
                    return None;
                }
                debug!("Updated mesh config");
                Some(Arc::from(Config::from(ConfigImpl {
                    mesh: mesh_config.clone(),
                    ..(**config).clone()
                })))
            },
        ));
        let letsencrypt = DynamicAcmeConfig::from(config.derive(
            |config| config.letsencrypt.clone(),
            |config, letsencrypt| {
                if config.letsencrypt.is_same(letsencrypt) {
                    return None;
                }
                debug!("Updated letsencrypt config");
                Some(Arc::from(Config::from(ConfigImpl {
                    letsencrypt: letsencrypt.clone(),
                    ..(**config).clone()
                })))
            },
        ));

        let config_file_path = cli.config_file.to_owned();
        let write_config_file_on_change = config.view(move |config| {
            autoclone!(config_file_path);
            if let Some(config_file_path) = config_file_path.as_deref() {
                let () = config
                    .to_config_file()
                    .save(config_file_path)
                    .inspect(|()| info!("Saved config file {config_file_path:?}"))
                    .unwrap_or_else(|error| warn!("Failed to save {config_file_path:?}: {error}"));
            }
        });
        let config = Arc::from(DynConfig {
            server,
            mesh,
            letsencrypt,
            config,
            write_config_file_on_change,
        });
        if cli.action != crate::backend::cli::Action::SetPassword
            && let Some(config_file_path) = &config_file_path
        {
            tokio::spawn(run_config_reload_tasks(
                config_file_path.to_owned(),
                cli,
                config.clone(),
            ));
        }
        return config;
    }
}

#[derive(Default)]
struct ReloadState {
    last_modified: Mutex<Option<SystemTime>>,
}

async fn run_config_reload_tasks(config_file_path: PathBuf, cli: Arc<Cli>, config: Arc<DynConfig>) {
    let span = info_span!("Config file live reload", ?config_file_path);
    async move {
        let state = Arc::new(ReloadState {
            last_modified: Mutex::new(config_file_last_modified(Path::new(&config_file_path))),
        });
        let watcher_enabled = config.borrow().server.config_file_watcher;
        let polling_enabled = config.borrow().server.config_file_poll_strategy.is_some();

        if watcher_enabled {
            match spawn_config_file_watcher(
                PathBuf::from(&config_file_path),
                cli.clone(),
                config.clone(),
                state.clone(),
            ) {
                Ok(()) => info!("Started config file watcher"),
                Err(error) => warn!("Failed to start config file watcher: {error}"),
            }
        } else {
            info!("Config file watcher is disabled");
        }

        if polling_enabled {
            tokio::spawn(poll_config_file(
                config_file_path.clone(),
                cli.clone(),
                config.clone(),
                state.clone(),
            ));
            info!("Started config file polling");
        } else {
            info!("Config file polling is disabled");
        }

        if !watcher_enabled && !polling_enabled {
            warn!("Config file live reload is disabled");
        }
    }
    .instrument(span)
    .await
}

fn spawn_config_file_watcher(
    config_file_path: PathBuf,
    cli: Arc<Cli>,
    config: Arc<DynConfig>,
    state: Arc<ReloadState>,
) -> notify::Result<()> {
    let watch_path = config_file_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .to_owned();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let mut watcher: RecommendedWatcher = notify::recommended_watcher(move |event| {
        let _ = tx.send(event);
    })?;
    watcher.watch(&watch_path, notify::RecursiveMode::NonRecursive)?;

    tokio::spawn(async move {
        let _watcher = watcher;
        while let Some(event) = rx.recv().await {
            let event = match event {
                Ok(event) => event,
                Err(error) => {
                    warn!("Config file watcher failed: {error}");
                    continue;
                }
            };

            if !is_relevant_config_event(&event, &config_file_path) {
                trace!(?event, "Ignoring unrelated config watcher event");
                continue;
            }

            reload_config_file("watcher", &config_file_path, &cli, &config, &state).await;
        }
    });

    Ok(())
}

fn is_relevant_config_event(event: &notify::Event, config_file_path: &Path) -> bool {
    match event.kind {
        notify::EventKind::Create(_) | notify::EventKind::Modify(_) => {}
        _ => return false,
    }

    event.paths.iter().any(|path| path == config_file_path)
}

async fn poll_config_file(
    config_file_path: PathBuf,
    cli: Arc<Cli>,
    config: Arc<DynConfig>,
    state: Arc<ReloadState>,
) {
    let span = info_span!("Polling config file", ?config_file_path);
    async move {
        loop {
            let Some(mut retry_strategy) = config.borrow().server.config_file_poll_strategy.clone()
            else {
                info!("Config file polling has been disabled");
                return;
            };
            retry_strategy.wait().await;
            debug!("Polling config file");
            reload_config_file("poll", &config_file_path, &cli, &config, &state).await;
        }
    }
    .instrument(span)
    .await
}

async fn reload_config_file(
    trigger: &'static str,
    config_file_path: &Path,
    cli: &Arc<Cli>,
    config: &Arc<DynConfig>,
    state: &ReloadState,
) {
    let Some(modified) = config_file_last_modified(config_file_path) else {
        debug!(trigger, "Config file is missing or has no timestamp");
        return;
    };

    {
        let mut last_modified = state.last_modified.lock().unwrap();
        if last_modified.as_ref() == Some(&modified) {
            trace!(
                trigger,
                "Config file reload skipped because timestamp is unchanged"
            );
            return;
        }
        *last_modified = Some(modified);
    }

    info!(trigger, "Config file timestamp has changed");

    let new_config_file = match ConfigFile::load(config_file_path) {
        Ok(new_config_file) => new_config_file,
        Err(error) => {
            warn!("Failed to load config file: {error}");
            return;
        }
    };
    let new = new_config_file.merge(cli);
    apply_server_config(config, &new.server);
    apply_letsencrypt_config(config, &new.letsencrypt);
}

fn config_file_last_modified(config_file_path: &Path) -> Option<SystemTime> {
    let metadata = std::fs::metadata(config_file_path).ok()?;
    metadata.modified().ok()
}

fn apply_server_config(config: &Arc<DynConfig>, new: &ServerConfig) {
    let is_server_changed = config.server.send_if_modified(|value| {
        struct Modified<'t> {
            original: &'t Arc<ServerConfig>,
            modified: Option<ServerConfig>,
        }
        impl Modified<'_> {
            fn get(&mut self) -> &mut ServerConfig {
                self.modified
                    .get_or_insert_with(|| self.original.as_ref().clone())
            }
        }

        let mut modified = Modified {
            original: value,
            modified: None,
        };

        if new.password != value.password {
            info!("Changed: password");
            modified.get().password = new.password.clone();
        }
        if new.token_lifetime != value.token_lifetime {
            info!("Changed: token_lifetime");
            modified.get().token_lifetime = new.token_lifetime;
        }
        if new.token_refresh != value.token_refresh {
            info!("Changed: token_refresh");
            modified.get().token_refresh = new.token_refresh;
        }
        if new.config_file_watcher != value.config_file_watcher {
            info!("Changed: config_file_watcher");
            modified.get().config_file_watcher = new.config_file_watcher;
        }
        if new.config_file_poll_strategy != value.config_file_poll_strategy {
            info!("Changed: config_file_poll_strategy");
            modified.get().config_file_poll_strategy = new.config_file_poll_strategy.clone();
        }
        if new.terminal_shell != value.terminal_shell {
            info!("Changed: terminal_shell");
            modified.get().terminal_shell = new.terminal_shell.clone();
        }
        if new.terminal_cd != value.terminal_cd {
            info!("Changed: terminal_cd");
            modified.get().terminal_cd = new.terminal_cd.clone();
        }
        if new.trash != value.trash {
            info!("Changed: trash");
            modified.get().trash = new.trash.clone();
        }
        if new.git_trash != value.git_trash {
            info!("Changed: git_trash");
            modified.get().git_trash = new.git_trash.clone();
        }
        if new.tantivy_cache != value.tantivy_cache {
            info!("Changed: tantivy_cache");
            modified.get().tantivy_cache = new.tantivy_cache.clone();
        }
        if new.max_files_list != value.max_files_list {
            info!("Changed: max_files_list");
            modified.get().max_files_list = new.max_files_list;
        }
        if new.search_index_refresh != value.search_index_refresh {
            info!("Changed: search_index_refresh");
            modified.get().search_index_refresh = new.search_index_refresh;
        }
        if new.search_index_stale_after != value.search_index_stale_after {
            info!("Changed: search_index_stale_after");
            modified.get().search_index_stale_after = new.search_index_stale_after;
        }
        if new.mtls_host != value.mtls_host {
            info!("Changed: mtls_host");
            modified.get().mtls_host = new.mtls_host.clone();
        }
        if new.mtls_client_cn != value.mtls_client_cn {
            info!("Changed: mtls_client_cn");
            modified.get().mtls_client_cn = new.mtls_client_cn.clone();
        }
        if new.mtls_client_sha256 != value.mtls_client_sha256 {
            info!("Changed: mtls_client_sha256");
            modified.get().mtls_client_sha256 = new.mtls_client_sha256.clone();
        }

        modified
            .modified
            .inspect(|modified| *value = modified.clone().into())
            .is_some()
    });
    if is_server_changed {
        info!("ServerConfig has changed")
    } else {
        debug!("ServerConfig hasn't changed")
    }
}

fn apply_letsencrypt_config(config: &Arc<DynConfig>, new: &Option<Arc<AcmeConfig<Arc<Path>>>>) {
    let is_letsencrypt_changed = config.letsencrypt.send_if_modified(|old| {
        if old.is_same(new) {
            return false;
        }
        *old = new.clone();
        return true;
    });
    if is_letsencrypt_changed {
        info!("Let's Encrypt config has changed")
    } else {
        debug!("Let's Encrypt config hasn't changed")
    }
}
