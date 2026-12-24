use super::figure_id::FigureID;
use crate::geometry::point_id::PointID;

/// The bounded segment between two endpoints.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    pub id: FigureID,
    pub endpoints: [PointID; 2],
}
