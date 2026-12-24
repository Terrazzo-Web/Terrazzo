//! Independently identified figures, defined by references to shared points.
use std::any::Any;
use std::collections::BTreeMap;
use std::fmt::Debug;

use terrazzo::prelude::XElement;

use self::figure_id::FigureID;
use super::intersection::IntersectionResult;
use super::intersection::PointCoordinates;
use super::intersection::geometry;
use super::intersection::geometry::IntersectionPart;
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
pub trait Figure: Any + Debug + FigureClone {
    fn id(&self) -> FigureID;

    /// Dependencies for pair filtering, redraw, and cascading point deletion.
    fn point_ids(&self) -> &[PointID];

    /// Display/grouping label, for example "Line", "Segment", "Circle", or "Rectangle".
    fn kind(&self) -> &'static str;

    /// Fixed output capacity for this ordered pair of figure types. This must not
    /// depend on point positions or on how many intersections currently exist.
    fn intersection_slot_count(&self, other: &dyn Figure) -> usize {
        geometry::slot_count(
            &self.intersection_parts(&PointCoordinates::new()),
            &other.intersection_parts(&PointCoordinates::new()),
        )
    }

    /// Fixed ordered boundary pieces. Missing coordinates preserve empty pieces.
    fn intersection_parts(&self, points: &PointCoordinates) -> Vec<IntersectionPart>;

    /// Always called on the lower-ID figure, with the higher-ID figure as other.
    /// The output has intersection_slot_count(other) entries. Missing solutions
    /// occupy None slots; each slot denotes the same branch throughout a drag.
    /// Missing input coordinates propagate to unavailable output slots.
    /// Any enables concrete-type dispatch without a central figure-kind enum.
    fn intersection(&self, other: &dyn Figure, points: &PointCoordinates) -> IntersectionResult {
        let first = self.intersection_parts(points);
        let second = other.intersection_parts(points);
        if self.id() < other.id() {
            geometry::intersections(&first, &second)
        } else {
            geometry::intersections(&second, &first)
        }
    }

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

/// Small immutable figure definitions can be captured by derived calculations;
/// the document's canonical storage remains Vec<Box<dyn Figure>>.
pub trait FigureClone {
    fn clone_box(&self) -> Box<dyn Figure>;
}

impl<T: Figure + Clone + 'static> FigureClone for T {
    fn clone_box(&self) -> Box<dyn Figure> {
        Box::new(self.clone())
    }
}
