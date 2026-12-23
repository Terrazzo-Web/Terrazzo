#![cfg(feature = "geometry")]

mod api;
#[cfg(feature = "geometry-server")]
mod service;
#[cfg(feature = "geometry-client")]
pub mod ui;
