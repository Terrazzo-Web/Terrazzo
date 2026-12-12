use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::time::Duration;

use terrazzo_pty::OpenProcessError;
use terrazzo_pty::ProcessIO;
use terrazzo_pty::lease::ProcessIoEntry;

use crate::api::shared::terminal_schema::STREAMING_WINDOW_SIZE;
use crate::api::shared::terminal_schema::TerminalDef;
use crate::backend::cli::Cli;
use crate::backend::config::Config;
use crate::terminal_id::TerminalId;

struct TerminalPersistenceSettings {
    terminals_directory: PathBuf,
    state_file: PathBuf,
    disconnect_timeout: Duration,
}

static TERMINAL_PERSISTENCE_SETTINGS: OnceLock<TerminalPersistenceSettings> = OnceLock::new();
static STATE_FILE_WRITE_LOCK: Mutex<()> = Mutex::new(());

pub async fn initialize(cli: &Cli, config: &Config) {
    let terminals_directory = config
        .server
        .terminals_directory
        .as_deref()
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            cli.config_file
                .as_deref()
                .map(|path| path.with_file_name("terminals"))
                .unwrap_or_else(|| {
                    std::env::temp_dir().join(format!("terrazzo-terminals-{}", std::process::id()))
                })
        });
    if let Err(error) = std::fs::create_dir_all(&terminals_directory) {
        tracing::warn!(%error, "Cannot create terminal directory");
        return;
    }
    let name = config.mesh.as_ref().map(|mesh| mesh.client_name.as_str());
    let state_file = terminals_directory.join(name.map_or_else(
        || "state.json".into(),
        |name| format!("state-{}.json", name.replace(['/', '\\'], "_")),
    ));
    let settings = TERMINAL_PERSISTENCE_SETTINGS.get_or_init(|| TerminalPersistenceSettings {
        terminals_directory,
        state_file,
        disconnect_timeout: config.server.terminal_disconnect_timeout,
    });
    let terminals: Vec<TerminalDef> = std::fs::read(&settings.state_file)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    for terminal in terminals {
        let id = terminal.address.id.clone();
        match ProcessIO::connect(&socket_path(&id), STREAMING_WINDOW_SIZE).await {
            Ok(process) => {
                super::get_processes().insert(
                    id,
                    super::LiveProcess::new(terminal, ProcessIoEntry::new(process)),
                );
            }
            Err(error) => tracing::warn!(%id, %error, "Discarding disconnected terminal"),
        }
    }
    save();
}

fn socket_path(terminal_id: &TerminalId) -> PathBuf {
    TERMINAL_PERSISTENCE_SETTINGS
        .get()
        .expect("terminal settings")
        .terminals_directory
        .join(format!("{terminal_id}.sock"))
}

pub async fn open(
    terminal_id: &TerminalId,
    terminal_shell: Option<String>,
) -> Result<ProcessIO, OpenProcessError> {
    let Some(settings) = TERMINAL_PERSISTENCE_SETTINGS.get() else {
        return Err(std::io::Error::other("Terminal persistence was not initialized").into());
    };
    let socket_path = socket_path(terminal_id);
    // Terminal identifiers come from the browser; never allow them to escape the terminals directory.
    if socket_path.parent() != Some(settings.terminals_directory.as_path()) {
        return Err(std::io::Error::other("Invalid terminal identifier").into());
    }
    let mut background_terminal = tokio::process::Command::new(std::env::current_exe()?);
    background_terminal.process_group(0);
    background_terminal
        .args([
            "--action",
            "background-terminal",
            "--disconnect-timeout",
            &settings.disconnect_timeout.as_secs().to_string(),
            "--terminal-socket",
        ])
        .arg(&socket_path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    if let Some(terminal_shell) = terminal_shell {
        background_terminal
            .arg("--terminal-shell")
            .arg(terminal_shell);
    }
    let mut background_terminal = background_terminal.spawn()?;
    // Spawning returns before the child initializes its runtime and binds the
    // socket. Allow roughly two seconds for startup, polling every 20 ms, while
    // stopping early if the child exits. This bounds a failed terminal creation.
    const SOCKET_CONNECT_ATTEMPTS: usize = 100;
    const SOCKET_CONNECT_RETRY_INTERVAL: Duration = Duration::from_millis(20);
    for _ in 0..SOCKET_CONNECT_ATTEMPTS {
        if let Ok(process) = ProcessIO::connect(&socket_path, STREAMING_WINDOW_SIZE).await {
            tokio::spawn(async move {
                let _ = background_terminal.wait().await;
            });
            return Ok(process);
        }
        if background_terminal.try_wait()?.is_some() {
            break;
        }
        tokio::time::sleep(SOCKET_CONNECT_RETRY_INTERVAL).await;
    }
    let _ = background_terminal.kill().await;
    Err(std::io::Error::other("Background terminal did not start").into())
}

pub fn save() {
    let Some(settings) = TERMINAL_PERSISTENCE_SETTINGS.get() else {
        return;
    };
    let _lock = STATE_FILE_WRITE_LOCK.lock().unwrap();
    let terminals: Vec<_> = super::get_processes()
        .iter()
        .map(|entry| entry.value().def.clone())
        .collect();
    let result = (|| {
        let bytes = serde_json::to_vec(&terminals)?;
        let temporary = settings.state_file.with_extension("json.tmp");
        std::fs::write(&temporary, bytes)?;
        std::fs::rename(temporary, &settings.state_file)
    })();
    if let Err(error) = result {
        tracing::warn!(%error, "Failed to persist terminals");
    }
}
