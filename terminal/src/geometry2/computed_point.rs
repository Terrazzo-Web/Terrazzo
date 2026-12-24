use super::intersection::IntersectionID;
use super::model::Position;

/// Free points can be dragged. Intersection points are driven only by their
/// source figures and output slot; their coordinates cannot be edited directly.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointSource {
    #[default]
    Free,
    Intersection(IntersectionID),
}

/// Availability of the current computation, separate from the last valid position.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointAvailability {
    #[default]
    Available,
    Missing,
}

/// A currently available intersection shown as active before it is clicked.
/// This is not yet a document point and has no allocated PointID. Clicking it
/// materializes the single document point indexed by this IntersectionID.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IntersectionPreview {
    pub id: IntersectionID,
    pub position: Position,
}

/// Drag release must finish reactive propagation before pruning missing points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ComputationPhase {
    #[default]
    Stable,
    Dragging,
    Settling,
}
