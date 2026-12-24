#![cfg(feature = "geometry")]

mod api;
#[cfg(feature = "geometry-client")]
mod computed_point;
#[cfg(feature = "geometry-client")]
mod dependency_graph;
#[cfg(feature = "geometry-client")]
mod figure;
#[cfg(feature = "geometry-client")]
mod intersection;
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
