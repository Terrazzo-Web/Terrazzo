//! Independently identified figures, defined by references to shared points.
use std::collections::BTreeMap;
use std::fmt::Debug;

use terrazzo::prelude::XElement;

use self::figure_id::FigureID;
use super::model::Point;
use super::point_id::PointID;

pub mod circle;
pub mod figure_id;
pub mod line;
pub mod rectangle;
pub mod segment;

/// Current point data supplied to rendering; figures only store point identities.
pub type PointLookup = BTreeMap<PointID, Point>;

/// Visible SVG viewport dimensions in CSS pixels, with origin (0, 0).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CanvasBounds {
    pub width: f64,
    pub height: f64,
}

/// Object-safe contract for the heterogeneous, creation-ordered figure collection.
/// No type enumeration is required when adding another kind of figure.
pub trait Figure: Debug {
    fn id(&self) -> FigureID;

    /// Dependencies for pair filtering, redraw, and cascading point deletion.
    fn point_ids(&self) -> &[PointID];

    /// Display/grouping label, for example "Line", "Segment", "Circle", or "Rectangle".
    fn kind(&self) -> &'static str;

    /// Optional role information shown in the figure's pane row.
    fn details(&self, _points: &PointLookup) -> Option<String> {
        None
    }

    /// Render from current point positions, clipping to the current viewport.
    fn render(&self, points: &PointLookup, bounds: CanvasBounds) -> XElement;
}

pub fn point_label(points: &PointLookup, id: PointID) -> String {
    points
        .get(&id)
        .and_then(|point| point.name.clone())
        .unwrap_or_else(|| format!("Point {id}"))
}
