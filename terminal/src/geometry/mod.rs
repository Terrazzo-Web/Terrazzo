#![cfg(feature = "geometry")]

mod api;
#[cfg(feature = "geometry-client")]
mod figure;
#[cfg(feature = "geometry-client")]
mod model;
#[cfg(feature = "geometry-client")]
mod point_id;
#[cfg(feature = "geometry-client")]
mod selection_rectangle;
#[cfg(feature = "geometry-server")]
mod service;
#[cfg(feature = "geometry-client")]
pub mod ui;
