use terrazzo::prelude::*;

use super::super::intersection::IntersectionResult;
use super::super::intersection::PointCoordinates;

/// Owns the derived inputs/result and source subscriptions for one canonical pair.
pub(super) struct IntersectionSignals {
    pub(super) slot_count: usize,
    // Keep the main signal alive for its weak derived binding.
    pub(super) _inputs: XSignal<PointCoordinates>,
    pub(super) result: XSignal<IntersectionResult>,
    pub(super) _subscriptions: Vec<Consumers>,
}
