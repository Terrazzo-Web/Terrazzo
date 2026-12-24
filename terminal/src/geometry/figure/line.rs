use super::figure_id::FigureID;
use crate::geometry::point_id::PointID;

/// The infinite supporting line through two points.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub id: FigureID,
    pub points: [PointID; 2],
}
