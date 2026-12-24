use terrazzo::prelude::XSignal;

use super::super::point_id::PointID;
use super::point_view::PointView;

#[derive(Clone, Debug)]
pub(super) struct PointSignal {
    pub(super) id: PointID,
    pub(super) view: XSignal<PointView>,
}

pub(super) type PointSignals = Vec<PointSignal>;
