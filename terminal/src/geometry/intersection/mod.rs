//! Stable identities and fixed-slot outputs for figure-pair intersections.
use std::collections::BTreeMap;
use std::sync::Arc;

use super::figure::figure_id::FigureID;
use super::model::Position;
use super::point_id::PointID;

/// Canonical pair of distinct figures: `first < second` by FigureID.
/// The future constructor must sort the IDs and reject a self-pair. Keeping the
/// fields private prevents callers from constructing a reversed pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FigurePair {
    first: FigureID,
    second: FigureID,
}

/// An algorithm's stable output slot, not the ordinal of currently visible hits.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IntersectionIndex(usize);

/// Logical identity of both a preview and its materialized derived point.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IntersectionID {
    pub figures: FigurePair,
    pub index: IntersectionIndex,
}

/// The slot count is fixed for the lifetime of an ordered figure pair, independent
/// of coordinates, selection, and viewport. Missing solutions remain None;
/// implementations must never compact or reorder surviving solutions.
///
/// The immutable slice shares cheaply between derived signal consumers. Different
/// pairs/types may have different capacities; there is no global maximum tied to
/// today's figure types.
#[derive(Clone, Debug, PartialEq)]
pub struct IntersectionResult {
    pub slots: Arc<[Option<Position>]>,
}

/// Resolved inputs for geometry calculations. A missing derived point is None,
/// even while its cached position remains on screen during a drag. Calculations
/// must not accidentally use that cached position as an available dependency.
pub type PointCoordinates = BTreeMap<PointID, Option<Position>>;
