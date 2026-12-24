use terrazzo::prelude::XSignal;

use super::super::intersection::IntersectionResult;
use super::super::intersection::PointCoordinates;

/// One computation, keyed by its canonical FigurePair in CanvasState.
/// Signal bindings are deferred: no intersection algorithm is run by this schema.
pub(super) struct IntersectionSignals {
    /// Immutable slot count declared by the two figure types. Every emitted
    /// IntersectionResult must have exactly this length, including all-None results.
    pub(super) slot_count: usize,
    /// Derived from the union of both figures' direct coordinate dependencies.
    pub(super) inputs: XSignal<PointCoordinates>,
    /// Derived from inputs, invoking the lower-ID figure's intersection method.
    pub(super) result: XSignal<IntersectionResult>,
}
