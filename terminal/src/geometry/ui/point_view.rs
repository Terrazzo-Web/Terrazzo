use super::super::model::Position;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PointView {
    pub(super) position: Position,
    pub(super) selected: bool,
    pub(super) active: bool,
    pub(super) radius: f64,
}
