use std::collections::BTreeMap;
use std::collections::BTreeSet;

use super::figure::figure_id::FigureID;
use super::intersection::FigurePair;
use super::point_id::PointID;

/// Reverse dependency indexes for the acyclic point -> figure -> derived-point
/// graph. These indexes cover the whole document, independently of selection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DependencyGraph {
    /// Moving/deleting a point invalidates every figure that uses it.
    pub figures_by_point: BTreeMap<PointID, BTreeSet<FigureID>>,
    /// Deleting a figure invalidates every materialized point computed from it.
    pub derived_points_by_figure: BTreeMap<FigureID, BTreeSet<PointID>>,
    /// Pair computations, including previews, that subscribe to a figure.
    pub intersections_by_figure: BTreeMap<FigureID, BTreeSet<FigurePair>>,
}
