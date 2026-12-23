pub mod api;
pub mod app;
#[cfg(feature = "client")]
mod default;
pub mod id;
#[cfg(feature = "client")]
pub(crate) mod maximize;
pub mod signals;
pub mod state;
#[cfg(feature = "client")]
mod tab_preview;
#[cfg(feature = "client")]
mod tabs;
pub mod ui;
mod visitor;

#[cfg(feature = "client")]
#[allow(unused_imports)]
pub use self::tabs::APP_COLLAPSIBLE_CONTENT;

#[cfg(feature = "client")]
mod browser;
