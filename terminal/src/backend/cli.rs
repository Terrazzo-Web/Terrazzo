use std::path::PathBuf;

use clap::Parser;
use clap::ValueEnum;

#[derive(Parser, Debug, Default)]
#[command(version, about, long_about = None)]
pub struct Cli {
    #[arg(long, default_value_t = 60)]
    pub disconnect_timeout: u64,

    #[arg(long)]
    pub terminal_socket: Option<PathBuf>,

    #[arg(long)]
    pub terminal_shell: Option<String>,

    /// Whether to start or stop the terrazzo-terminal daemon.
    #[arg(long, short, value_enum, default_value_t = Action::Run)]
    pub action: Action,

    /// Read the password for `set-password` from stdin instead of prompting.
    #[arg(long)]
    pub password_stdin: bool,

    /// The TCP host to listen to.
    #[arg(long)]
    pub host: Option<String>,

    /// The file to store the config.
    #[arg(long)]
    pub config_file: Option<PathBuf>,

    /// The TCP port to listen to.
    #[arg(long)]
    pub port: Option<u16>,

    /// Additional TCP ports to listen to.
    #[arg(long)]
    pub ports: Vec<u16>,

    /// A temp file to write the port allocated dynamically.
    #[arg(long)]
    pub set_current_endpoint: Option<PathBuf>,

    /// The file to store the pid of the daemon while it is running.
    #[arg(long)]
    pub pidfile: Option<PathBuf>,

    /// If using mesh: the AuthCode to get a client certificate
    #[arg(long, default_value_t = String::default())]
    pub auth_code: String,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, ValueEnum)]
pub enum Action {
    /// Own a detached PTY, served over a Unix socket.
    BackgroundTerminal,
    /// Run the server in the foreground
    #[default]
    Run,

    /// Supervise the foreground server and automatically install platform-matching release updates
    Nanny,

    /// Run the server in the background as a daemon
    Start,

    /// Stop the daemon
    Stop,

    /// Restart the daemon
    Restart,

    /// Sets the password
    SetPassword,

    /// Lists all installed asset source paths
    #[cfg(feature = "debug")]
    ListAssets,
}
