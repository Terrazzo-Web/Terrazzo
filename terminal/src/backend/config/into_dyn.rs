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
use super::types::ArcPath;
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
            |config| config.server.tls.letsencrypt.clone(),
            |config, letsencrypt| {
                if config.server.tls.letsencrypt.is_same(letsencrypt) {
                    return None;
                }
                debug!("Updated letsencrypt config");
                let mut server = (*config.server).clone();
                server.tls.letsencrypt = letsencrypt.clone();
                Some(Arc::from(Config::from(ConfigImpl {
                    server: Arc::new(server),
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
        let watcher_enabled = config.borrow().server.reload.watch;
        let polling_enabled = config.borrow().server.reload.poll_strategy.is_some();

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
            let Some(mut retry_strategy) = config.borrow().server.reload.poll_strategy.clone()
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
    apply_letsencrypt_config(config, &new.server.tls.letsencrypt);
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

        if new.auth.password != value.auth.password {
            info!("Changed: auth.password");
            modified.get().auth.password = new.auth.password.clone();
        }
        if new.auth.tokens.lifetime != value.auth.tokens.lifetime {
            info!("Changed: auth.tokens.lifetime");
            modified.get().auth.tokens.lifetime = new.auth.tokens.lifetime;
        }
        if new.auth.tokens.refresh_threshold != value.auth.tokens.refresh_threshold {
            info!("Changed: auth.tokens.refresh_threshold");
            modified.get().auth.tokens.refresh_threshold = new.auth.tokens.refresh_threshold;
        }
        if new.reload.watch != value.reload.watch {
            info!("Changed: reload.watch");
            modified.get().reload.watch = new.reload.watch;
        }
        if new.reload.poll_strategy != value.reload.poll_strategy {
            info!("Changed: reload.poll_strategy");
            modified.get().reload.poll_strategy = new.reload.poll_strategy.clone();
        }
        if new.terminal.shell != value.terminal.shell {
            info!("Changed: terminal.shell");
            modified.get().terminal.shell = new.terminal.shell.clone();
        }
        if new.terminal.cd_command != value.terminal.cd_command {
            info!("Changed: terminal.cd_command");
            modified.get().terminal.cd_command = new.terminal.cd_command.clone();
        }
        if new.editor.trash != value.editor.trash {
            info!("Changed: editor.trash");
            modified.get().editor.trash = new.editor.trash.clone();
        }
        if new.editor.git_trash != value.editor.git_trash {
            info!("Changed: editor.git_trash");
            modified.get().editor.git_trash = new.editor.git_trash.clone();
        }
        if new.editor.search.cache_directory != value.editor.search.cache_directory {
            info!("Changed: editor.search.cache_directory");
            modified.get().editor.search.cache_directory =
                new.editor.search.cache_directory.clone();
        }
        if new.editor.max_entries != value.editor.max_entries {
            info!("Changed: editor.max_entries");
            modified.get().editor.max_entries = new.editor.max_entries;
        }
        if new.editor.search.refresh_interval != value.editor.search.refresh_interval {
            info!("Changed: editor.search.refresh_interval");
            modified.get().editor.search.refresh_interval = new.editor.search.refresh_interval;
        }
        if new.editor.search.stale_after != value.editor.search.stale_after {
            info!("Changed: editor.search.stale_after");
            modified.get().editor.search.stale_after = new.editor.search.stale_after;
        }
        if new.auth.mtls != value.auth.mtls {
            info!("Changed: auth.mtls");
            modified.get().auth.mtls = new.auth.mtls.clone();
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

fn apply_letsencrypt_config(config: &Arc<DynConfig>, new: &Option<Arc<AcmeConfig<ArcPath>>>) {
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
