//! Stable identities and fixed-slot outputs for figure-pair intersections.
pub mod geometry;
use std::collections::BTreeMap;
use std::sync::Arc;

use super::figure::figure_id::FigureID;
use super::model::Position;
use super::point_id::PointID;

/// Canonical pair of distinct figures: `first < second` by FigureID.
/// Construction sorts the IDs and rejects a self-pair.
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

impl FigurePair {
    pub fn new(a: FigureID, b: FigureID) -> Option<Self> {
        (a != b).then_some(Self {
            first: a.min(b),
            second: a.max(b),
        })
    }

    pub fn first(self) -> FigureID {
        self.first
    }
    pub fn second(self) -> FigureID {
        self.second
    }
    pub fn contains(self, id: FigureID) -> bool {
        self.first == id || self.second == id
    }
}

impl IntersectionIndex {
    pub const fn new(index: usize) -> Self {
        Self(index)
    }
    pub const fn get(self) -> usize {
        self.0
    }
}

impl std::fmt::Display for IntersectionID {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}-{}-{}",
            self.figures.first, self.figures.second, self.index.0
        )
    }
}

impl IntersectionResult {
    pub fn at(&self, index: IntersectionIndex) -> Option<Position> {
        self.slots.get(index.get()).copied().flatten()
    }
}
