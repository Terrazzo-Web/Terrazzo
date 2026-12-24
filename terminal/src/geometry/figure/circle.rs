use super::figure_id::FigureID;
use crate::geometry::point_id::PointID;

/// A circle whose radius is derived from its defining points' positions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Circle {
    pub id: FigureID,
    /// Index 0 is the center; index 1 lies on the circumference.
    /// The order is stored with the figure, independently of current selection.
    pub points: [PointID; 2],
}
