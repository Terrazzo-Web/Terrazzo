use std::collections::HashSet;

use terrazzo::prelude::*;

use super::point::PointID;
use super::point::Position;
use super::points::Points;

pub const POINT_DIAMETER: f64 = 3.0;
pub const HOVER_DISTANCE: f64 = 30.0;
const MAX_HOVER_DIAMETER: f64 = 10.0;

/// Shared interaction state for a diagram's canvas and action panel.
#[derive(Debug)]
pub struct PointSelection {
    selected_points: XSignal<Vec<PointID>>,
    hovered_point: XSignal<Option<HoveredPoint>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct HoveredPoint {
    pub id: PointID,
    pub position: Position,
    pub is_intersection: bool,
    pub distance_from_cursor: f64,
}

impl HoveredPoint {
    pub fn diameter(self) -> f64 {
        let proximity = 1.0 - (self.distance_from_cursor / HOVER_DISTANCE).clamp(0.0, 1.0);
        POINT_DIAMETER + proximity * (MAX_HOVER_DIAMETER - POINT_DIAMETER)
    }
}

impl PointSelection {
    pub fn new() -> Self {
        Self {
            selected_points: XSignal::new("selected-points", vec![]),
            hovered_point: XSignal::new("hovered-point", None),
        }
    }

    pub fn selected_points(&self) -> XSignal<Vec<PointID>> {
        self.selected_points.clone()
    }

    pub(super) fn hovered_point(&self) -> XSignal<Option<HoveredPoint>> {
        self.hovered_point.clone()
    }

    pub fn deselect(&self, point_to_deselect: PointID) {
        self.selected_points.update(|selected| {
            if !selected.contains(&point_to_deselect) {
                return None;
            }
            Some(
                selected
                    .iter()
                    .copied()
                    .filter(|id| *id != point_to_deselect)
                    .collect(),
            )
        });
    }

    pub(super) fn toggle_nearest(&self, points: &Points, cursor: Position) {
        let nearest_point = nearest_point(points, cursor);
        self.set_hover(nearest_point);
        let Some(nearest_point) = nearest_point else {
            return;
        };
        self.selected_points.update(|selected| {
            let mut selected = selected.clone();
            if let Some(index) = selected.iter().position(|id| *id == nearest_point.id) {
                selected.remove(index);
            } else {
                selected.push(nearest_point.id);
            }
            Some(selected)
        });
    }

    pub(super) fn update_hover(&self, points: &Points, cursor: Position) {
        self.set_hover(nearest_point(points, cursor));
    }

    pub(super) fn clear_hover(&self) {
        self.set_hover(None);
    }

    fn set_hover(&self, hovered_point: Option<HoveredPoint>) {
        self.hovered_point
            .update(|current| (*current != hovered_point).then_some(hovered_point));
    }

    pub(super) fn retain_existing(&self, existing_point_ids: &HashSet<PointID>) {
        self.selected_points.update(|selected| {
            let retained: Vec<_> = selected
                .iter()
                .copied()
                .filter(|id| existing_point_ids.contains(id))
                .collect();
            (retained != *selected).then_some(retained)
        });
        if self
            .hovered_point
            .get_value_untracked()
            .is_some_and(|point| !existing_point_ids.contains(&point.id))
        {
            self.clear_hover();
        }
    }
}

/// The invisible hit disks are evaluated together so overlapping disks cannot
/// intercept one another's events. Only the nearest point can be hovered/clicked.
pub(super) fn nearest_point(points: &Points, cursor: Position) -> Option<HoveredPoint> {
    if !cursor.x.is_finite() || !cursor.y.is_finite() {
        return None;
    }
    let candidates: Vec<_> = points
        .values()
        .filter_map(|point| {
            let position = point.position.get_value_untracked()?;
            let distance_from_cursor = (position.x - cursor.x).hypot(position.y - cursor.y);
            (distance_from_cursor <= HOVER_DISTANCE).then_some(HoveredPoint {
                id: point.id,
                position,
                is_intersection: point.intersection.is_some(),
                distance_from_cursor,
            })
        })
        .collect();
    let nearest = candidates
        .iter()
        .min_by(|first, second| {
            first
                .distance_from_cursor
                .total_cmp(&second.distance_from_cursor)
                .then(first.id.cmp(&second.id))
        })
        .copied()?;
    // Intersections can coincide with native defining points (with tiny roundoff
    // differences). Prefer the native dot that is painted above them.
    candidates
        .into_iter()
        .filter(|point| {
            !point.is_intersection
                && (point.position.x - nearest.position.x)
                    .hypot(point.position.y - nearest.position.y)
                    <= 1e-6
        })
        .min_by_key(|point| point.id)
        .or(Some(nearest))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::state::figure::FigureID;

    #[test]
    fn hover_radius_and_linear_ring_growth() {
        let mut points = Points::new();
        let point = points.add(Position::default(), None);
        let selection = PointSelection::new();
        for (distance, expected_diameter) in [(30.0, 3.0), (15.0, 6.5), (0.0, 10.0)] {
            selection.update_hover(
                &points,
                Position {
                    x: distance,
                    y: 0.0,
                },
            );
            let hovered = selection.hovered_point.get_value_untracked().unwrap();
            assert_eq!(hovered.id, point.id);
            assert_eq!(hovered.diameter(), expected_diameter);
        }
        selection.update_hover(&points, Position { x: 30.01, y: 0.0 });
        assert!(selection.hovered_point.get_value_untracked().is_none());
    }

    #[test]
    fn only_nearest_point_hovers_or_toggles() {
        let mut points = Points::new();
        let left_point = points.add(Position { x: 0.0, y: 0.0 }, None);
        let right_point = points.add(Position { x: 20.0, y: 0.0 }, None);
        let selection = PointSelection::new();
        selection.update_hover(&points, Position { x: 12.0, y: 0.0 });
        assert_eq!(
            selection.hovered_point.get_value_untracked().unwrap().id,
            right_point.id
        );
        selection.toggle_nearest(&points, Position { x: 12.0, y: 0.0 });
        assert_eq!(
            selection.selected_points.get_value_untracked(),
            vec![right_point.id]
        );
        selection.update_hover(&points, Position { x: 8.0, y: 0.0 });
        assert_eq!(
            selection.hovered_point.get_value_untracked().unwrap().id,
            left_point.id
        );
        selection.toggle_nearest(&points, Position { x: 8.0, y: 0.0 });
        assert_eq!(
            selection.selected_points.get_value_untracked(),
            vec![right_point.id, left_point.id]
        );
        selection.toggle_nearest(&points, Position { x: 20.0, y: 0.0 });
        assert_eq!(
            selection.selected_points.get_value_untracked(),
            vec![left_point.id]
        );
        selection.deselect(left_point.id);
        selection.deselect(left_point.id);
        assert!(selection.selected_points.get_value_untracked().is_empty());
        selection.clear_hover();
        assert!(selection.hovered_point.get_value_untracked().is_none());
    }

    #[test]
    fn coincident_points_prefer_the_visible_native_point() {
        let mut points = Points::new();
        points.add(Position { x: 10.0, y: 10.0 }, Some([FigureID::new(); 2]));
        let native_point = points.add(
            Position {
                x: 10.0 + 1e-12,
                y: 10.0,
            },
            None,
        );
        assert_eq!(
            nearest_point(&points, Position { x: 10.0, y: 10.0 })
                .unwrap()
                .id,
            native_point.id
        );
    }

    #[test]
    fn missing_positions_and_empty_canvas_do_not_select() {
        let mut points = Points::new();
        points.add(None, None);
        points.add(
            Position {
                x: f64::NAN,
                y: 0.0,
            },
            None,
        );
        let selection = PointSelection::new();
        selection.toggle_nearest(&points, Position::default());
        assert!(selection.selected_points.get_value_untracked().is_empty());
        assert!(
            nearest_point(
                &points,
                Position {
                    x: f64::NAN,
                    y: 0.0
                }
            )
            .is_none()
        );
    }
}
