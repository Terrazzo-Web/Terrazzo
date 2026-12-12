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

struct Settings {
    // TODO: use intention-revealing names
    directory: PathBuf,
    state: PathBuf,
    ttl: Duration,
}

static SETTINGS: OnceLock<Settings> = OnceLock::new();
static SAVE: Mutex<()> = Mutex::new(());

pub async fn initialize(cli: &Cli, config: &Config) {
    let directory = cli
        .config_file
        .as_deref()
        .map(|path| path.with_file_name("terminals"))
        .unwrap_or_else(|| {
            std::env::temp_dir().join(format!("terrazzo-terminals-{}", std::process::id()))
        });
    if let Err(error) = std::fs::create_dir_all(&directory) {
        tracing::warn!(%error, "Cannot create terminal directory");
        return;
    }
    let name = config.mesh.as_ref().map(|mesh| mesh.client_name.as_str());
    let state = directory.join(name.map_or_else(
        || "state.json".into(),
        |name| format!("state-{}.json", name.replace(['/', '\\'], "_")),
    ));
    let settings = SETTINGS.get_or_init(|| Settings {
        directory,
        state,
        ttl: config.server.terminal_ttl,
    });
    let terminals: Vec<TerminalDef> = std::fs::read(&settings.state)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    for terminal in terminals {
        let id = terminal.address.id.clone();
        match ProcessIO::connect(&socket(&id), STREAMING_WINDOW_SIZE).await {
            Ok(process) => {
                super::get_processes().insert(id, (terminal, ProcessIoEntry::new(process)));
            }
            Err(error) => tracing::warn!(%id, %error, "Discarding disconnected terminal"),
        }
    }
    save();
}

fn socket(id: &TerminalId) -> PathBuf {
    SETTINGS
        .get()
        .expect("terminal settings")
        .directory
        .join(format!("{id}.sock"))
}

pub async fn open(id: &TerminalId, shell: Option<String>) -> Result<ProcessIO, OpenProcessError> {
    let Some(settings) = SETTINGS.get() else {
        return Err(std::io::Error::other("Terminal persistence was not initialized").into());
    };
    let path = socket(id);
    // Terminal identifiers come from the browser; never allow them to escape the directory.
    if path.parent() != Some(settings.directory.as_path()) {
        return Err(std::io::Error::other("Invalid terminal identifier").into());
    }
    let mut command = tokio::process::Command::new(std::env::current_exe()?);
    command.process_group(0);
    command
        .args([
            "--action",
            "background-terminal",
            "--ttl",
            &settings.ttl.as_secs().to_string(),
            "--terminal-socket",
        ])
        .arg(&path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    if let Some(shell) = shell {
        command.arg("--terminal-shell").arg(shell);
    }
    let mut child = command.spawn()?;
    for _ in 0..100 {
        // Why retry 100 times, explain
        if let Ok(process) = ProcessIO::connect(&path, STREAMING_WINDOW_SIZE).await {
            tokio::spawn(async move {
                let _ = child.wait().await;
            });
            return Ok(process);
        }
        if child.try_wait()?.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let _ = child.kill().await;
    Err(std::io::Error::other("Background terminal did not start").into())
}

pub fn save() {
    let Some(settings) = SETTINGS.get() else {
        return;
    };
    let _lock = SAVE.lock().unwrap();
    let terminals: Vec<_> = super::get_processes()
        .iter()
        .map(|entry| entry.value().0.clone())
        .collect();
    let result = (|| {
        let bytes = serde_json::to_vec(&terminals)?;
        let temporary = settings.state.with_extension("json.tmp");
        std::fs::write(&temporary, bytes)?;
        std::fs::rename(temporary, &settings.state)
    })();
    if let Err(error) = result {
        tracing::warn!(%error, "Failed to persist terminals");
    }
}
