use super::super::computed_point::PointAvailability;
use super::super::computed_point::PointSource;
use super::super::model::Position;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct PointView {
    pub(super) position: Position,
    /// Determines draggability: only free points can be moved directly.
    pub(super) source: PointSource,
    pub(super) availability: PointAvailability,
    pub(super) name: Option<String>,
    pub(super) selected: bool,
    pub(super) active: bool,
    pub(super) radius: f64,
}
