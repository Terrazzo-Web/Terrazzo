#![cfg(feature = "logs-panel")]

mod client;
pub(crate) mod event;
pub(crate) mod state;
mod stream;
mod subscription;
mod tests;
mod tracing;

#[cfg(feature = "logs-panel-client")]
pub use self::client::panel::panel;
#[cfg(feature = "logs-panel-server")]
pub use self::tracing::EnableTracingError;
#[cfg(feature = "logs-panel-server")]
pub use self::tracing::init_tracing;
