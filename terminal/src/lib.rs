// The allocator is installed by the server binary.
#[cfg(feature = "server")]
use mimalloc as _;
// The server enables this dependency even when no streaming app is selected.
#[cfg(feature = "server")]
use pin_project as _;

mod api;
mod assets;
mod backend;
mod converter;
#[cfg(feature = "client")]
mod favorites;
mod frontend;
#[cfg(feature = "geometry")]
mod geometry;
mod logs;
mod metrics;
mod portforward;
mod processes;
#[cfg(feature = "rdp")]
mod rdp;
mod terminal;
mod terminal_id;
mod text_editor;
mod tiles;
mod utils;

#[cfg(test)]
use fluent_asserter as _;
#[cfg(test)]
use tempfile as _;
#[cfg(test)]
use tokio as _;

#[cfg(feature = "server")]
pub use self::backend::RunServerError;
#[cfg(feature = "server")]
pub use self::backend::run_server;
