#![cfg(feature = "terminal")]

pub(crate) mod api;
#[cfg(feature = "terminal-client")]
mod attach;
#[cfg(feature = "terminal-client")]
pub(crate) mod client;
#[cfg(feature = "terminal-client")]
mod javascript;
#[cfg(feature = "terminal-server")]
mod service;
pub mod streams;
#[cfg(feature = "terminal-client")]
mod terminal_tab;
#[cfg(feature = "terminal-client")]
mod terminal_tabs;
#[cfg(feature = "terminal-client")]
pub mod ui;
