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
    panel_hovered_point: XSignal<Option<PointID>>,
    drag: XSignal<Option<SelectionDrag>>,
}

/// A rectangle gesture keeps its original selection until release.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct SelectionDrag {
    pub start: Position,
    pub current: Position,
    pub active: bool,
    toggle: bool,
    original_selection: Vec<PointID>,
}

impl SelectionDrag {
    pub fn contains(&self, position: Position) -> bool {
        position.x.is_finite()
            && position.y.is_finite()
            && position.x >= f64::min(self.start.x, self.current.x)
            && position.x <= f64::max(self.start.x, self.current.x)
            && position.y >= f64::min(self.start.y, self.current.y)
            && position.y <= f64::max(self.start.y, self.current.y)
    }

    pub fn enclosed_points(&self, points: &Points) -> Vec<HoveredPoint> {
        points
            .values()
            .filter_map(|point| {
                let position = point.position.get_value_untracked()?;
                self.contains(position).then_some(HoveredPoint {
                    id: point.id,
                    position,
                    is_intersection: point.intersection.is_some(),
                    distance_from_cursor: 0.0,
                })
            })
            .collect()
    }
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
            panel_hovered_point: XSignal::new("panel-hovered-point", None),
            drag: XSignal::new("selection-drag", None),
        }
    }

    pub fn selected_points(&self) -> XSignal<Vec<PointID>> {
        self.selected_points.clone()
    }

    pub fn panel_hovered_point(&self) -> XSignal<Option<PointID>> {
        self.panel_hovered_point.clone()
    }

    pub(super) fn hovered_point(&self) -> XSignal<Option<HoveredPoint>> {
        self.hovered_point.clone()
    }

    pub(super) fn select_figure(&self, points: Vec<PointID>, shift: bool) {
        if !shift {
            self.selected_points.set(points);
            return;
        }
        self.selected_points.update(|selected| {
            let mut selected = selected.clone();
            for id in points {
                if let Some(index) = selected.iter().position(|point| *point == id) {
                    selected.remove(index);
                } else {
                    selected.push(id);
                }
            }
            Some(selected)
        });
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

    pub(super) fn click_nearest(&self, points: &Points, cursor: Position, shift: bool) {
        let nearest_point = nearest_point(points, cursor);
        self.set_hover(nearest_point);
        let Some(nearest_point) = nearest_point else {
            self.selected_points.set(vec![]);
            return;
        };
        if !shift {
            let selected = self.selected_points.get_value_untracked();
            self.selected_points.set(if selected == [nearest_point.id] {
                vec![]
            } else {
                vec![nearest_point.id]
            });
            return;
        }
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

    pub(super) fn drag(&self) -> XSignal<Option<SelectionDrag>> {
        self.drag.clone()
    }

    pub(super) fn begin_drag(&self, cursor: Position, shift: bool) {
        self.drag.update(|_| {
            Some(Some(SelectionDrag {
                start: cursor,
                current: cursor,
                active: false,
                toggle: shift,
                original_selection: self.selected_points.get_value_untracked(),
            }))
        });
    }

    pub(super) fn update_drag(&self, cursor: Position) {
        let active = self.drag.update(|drag| {
            let Some(mut drag) = drag.clone() else {
                return None.and_return(false);
            };
            drag.current = cursor;
            // Small pointer jitter is still a click, not a rectangle gesture.
            drag.active |= f64::hypot(cursor.x - drag.start.x, cursor.y - drag.start.y) >= 3.0;
            let active = drag.active;
            Some(Some(drag)).and_return(active)
        });
        // Hover observers also read the drag signal. Notify them only after
        // releasing the drag signal's lock.
        if active {
            self.clear_hover();
        }
    }

    /// Returns whether a rectangle was committed, so its trailing click is ignored.
    pub(super) fn finish_drag(&self, points: &Points, cursor: Position) -> bool {
        self.update_drag(cursor);
        let drag = self.drag.get_value_untracked();
        self.cancel_drag();
        let Some(drag) = drag.filter(|drag| drag.active) else {
            return false;
        };
        let enclosed = drag.enclosed_points(points);
        let mut selected = if drag.toggle {
            drag.original_selection
        } else {
            vec![]
        };
        for point in enclosed {
            if let Some(index) = selected.iter().position(|id| *id == point.id) {
                selected.remove(index);
            } else {
                selected.push(point.id);
            }
        }
        selected.retain(|id| points.get(id).is_some());
        self.selected_points.set(selected);
        true
    }

    pub(super) fn cancel_drag(&self) {
        self.drag.update(|drag| drag.as_ref().map(|_| None));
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
            let distance_from_cursor = f64::hypot(position.x - cursor.x, position.y - cursor.y);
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
                && f64::hypot(
                    point.position.x - nearest.position.x,
                    point.position.y - nearest.position.y,
                ) <= 1e-6
        })
        .min_by_key(|point| point.id)
        .or(Some(nearest))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::state::figure::FigureID;

    #[test]
    fn figure_selection_replaces_or_toggles_defining_points() {
        let mut points = Points::new();
        let a = points.add(Position::default(), None).id;
        let b = points.add(Position::default(), None).id;
        let c = points.add(Position::default(), None).id;
        let selection = PointSelection::new();
        selection.select_figure(vec![a, b], false);
        assert_eq!(selection.selected_points.get_value_untracked(), vec![a, b]);
        selection.select_figure(vec![b, c], true);
        assert_eq!(selection.selected_points.get_value_untracked(), vec![a, c]);
        selection.select_figure(vec![b, c], false);
        assert_eq!(selection.selected_points.get_value_untracked(), vec![b, c]);
    }

    #[test]
    fn plain_click_replaces_selection_and_toggles_only_a_sole_selected_point() {
        let mut points = Points::new();
        let first = points.add(Position::default(), None);
        let second = points.add(Position { x: 20.0, y: 0.0 }, None);
        let selection = PointSelection::new();
        selection.click_nearest(&points, Position::default(), false);
        assert_eq!(
            selection.selected_points.get_value_untracked(),
            vec![first.id]
        );
        selection.click_nearest(&points, Position { x: 19.0, y: 0.0 }, true);
        assert_eq!(
            selection.selected_points.get_value_untracked(),
            vec![first.id, second.id]
        );
        selection.click_nearest(&points, Position::default(), false);
        assert_eq!(
            selection.selected_points.get_value_untracked(),
            vec![first.id]
        );
        selection.click_nearest(&points, Position::default(), false);
        assert!(selection.selected_points.get_value_untracked().is_empty());
        selection.click_nearest(&points, Position::default(), true);
        selection.click_nearest(&points, Position { x: 100.0, y: 100.0 }, false);
        assert!(selection.selected_points.get_value_untracked().is_empty());
    }

    #[test]
    fn rectangle_contains_centers_inclusively_in_either_drag_direction() {
        let mut points = Points::new();
        let corner = points.add(Position::default(), None);
        let opposite_corner = points.add(Position { x: 10.0, y: 10.0 }, None);
        let edge_intersection =
            points.add(Position { x: 5.0, y: 10.0 }, Some([FigureID::new(); 2]));
        let outside = points.add(Position { x: 10.01, y: 5.0 }, None);
        points.add(None, None);
        points.add(
            Position {
                x: f64::INFINITY,
                y: 0.0,
            },
            None,
        );
        let selection = PointSelection::new();
        for (start, end) in [
            (Position::default(), Position { x: 10.0, y: 10.0 }),
            (Position { x: 10.0, y: 10.0 }, Position::default()),
        ] {
            selection.click_nearest(&points, Position { x: 10.01, y: 5.0 }, false);
            selection.begin_drag(start, false);
            selection.update_drag(end);
            let preview = selection.drag.get_value_untracked().unwrap();
            assert_eq!(
                preview
                    .enclosed_points(&points)
                    .iter()
                    .map(|point| point.id)
                    .collect::<Vec<_>>(),
                vec![corner.id, opposite_corner.id, edge_intersection.id]
            );
            // Preview does not commit selection until release.
            assert_eq!(
                selection.selected_points.get_value_untracked(),
                vec![outside.id]
            );
            assert!(selection.finish_drag(&points, end));
            assert_eq!(
                selection.selected_points.get_value_untracked(),
                vec![corner.id, opposite_corner.id, edge_intersection.id]
            );
            assert!(selection.drag.get_value_untracked().is_none());
        }
    }

    #[test]
    fn shift_rectangle_toggles_once_against_original_selection() {
        let mut points = Points::new();
        let selected_inside = points.add(Position::default(), None);
        let added_inside = points.add(Position { x: 10.0, y: 10.0 }, None);
        let retained_outside = points.add(Position { x: 100.0, y: 100.0 }, None);
        let selection = PointSelection::new();
        selection.click_nearest(&points, Position::default(), true);
        selection.click_nearest(&points, Position { x: 100.0, y: 100.0 }, true);
        selection.begin_drag(Position { x: -1.0, y: -1.0 }, true);
        for end in [
            Position { x: 11.0, y: 11.0 },
            Position { x: 12.0, y: 12.0 },
            Position { x: 11.0, y: 11.0 },
        ] {
            selection.update_drag(end);
        }
        assert_eq!(
            selection.selected_points.get_value_untracked(),
            vec![selected_inside.id, retained_outside.id]
        );
        assert!(selection.finish_drag(&points, Position { x: 11.0, y: 11.0 }));
        assert_eq!(
            selection.selected_points.get_value_untracked(),
            vec![retained_outside.id, added_inside.id]
        );
    }

    #[test]
    fn starting_rectangle_from_hovered_intersection_allows_observers_to_read_drag() {
        let mut points = Points::new();
        let intersection = points.add(Position::default(), Some([FigureID::new(); 2]));
        let selection = PointSelection::new();
        selection.update_hover(&points, Position::default());
        assert_eq!(
            selection.hovered_point.get_value_untracked().unwrap().id,
            intersection.id
        );

        // Point rendering subscribes to both signals and reads the drag state
        // synchronously when hover is cleared.
        let drag = selection.drag();
        let _subscription = selection.hovered_point().add_subscriber(move |hovered| {
            if hovered.is_none() {
                assert!(drag.get_value_untracked().unwrap().active);
            }
        });
        selection.begin_drag(Position::default(), false);
        selection.update_drag(Position { x: 10.0, y: 10.0 });
        assert!(selection.hovered_point.get_value_untracked().is_none());
        assert!(selection.finish_drag(&points, Position { x: 10.0, y: 10.0 }));
        assert_eq!(
            selection.selected_points.get_value_untracked(),
            vec![intersection.id]
        );
        // The next click must still work after the rectangle gesture.
        selection.click_nearest(&points, Position::default(), false);
        assert!(selection.selected_points.get_value_untracked().is_empty());
    }

    #[test]
    fn empty_rectangles_clear_or_preserve_selection_and_cancel_is_a_noop() {
        let mut points = Points::new();
        let point = points.add(Position::default(), None);
        let selection = PointSelection::new();
        selection.click_nearest(&points, Position::default(), false);
        selection.begin_drag(Position { x: 100.0, y: 100.0 }, true);
        assert!(selection.finish_drag(&points, Position { x: 110.0, y: 110.0 }));
        assert_eq!(
            selection.selected_points.get_value_untracked(),
            vec![point.id]
        );
        selection.begin_drag(Position::default(), false);
        selection.update_drag(Position { x: 20.0, y: 20.0 });
        selection.cancel_drag();
        assert_eq!(
            selection.selected_points.get_value_untracked(),
            vec![point.id]
        );
        selection.begin_drag(Position { x: 100.0, y: 100.0 }, false);
        assert!(!selection.finish_drag(&points, Position { x: 101.0, y: 100.0 }));
        assert_eq!(
            selection.selected_points.get_value_untracked(),
            vec![point.id]
        );
        selection.begin_drag(Position { x: 100.0, y: 100.0 }, false);
        assert!(selection.finish_drag(&points, Position { x: 110.0, y: 110.0 }));
        assert!(selection.selected_points.get_value_untracked().is_empty());
    }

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
        selection.click_nearest(&points, Position { x: 12.0, y: 0.0 }, true);
        assert_eq!(
            selection.selected_points.get_value_untracked(),
            vec![right_point.id]
        );
        selection.update_hover(&points, Position { x: 8.0, y: 0.0 });
        assert_eq!(
            selection.hovered_point.get_value_untracked().unwrap().id,
            left_point.id
        );
        selection.click_nearest(&points, Position { x: 8.0, y: 0.0 }, true);
        assert_eq!(
            selection.selected_points.get_value_untracked(),
            vec![right_point.id, left_point.id]
        );
        selection.click_nearest(&points, Position { x: 20.0, y: 0.0 }, true);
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
        selection.click_nearest(&points, Position::default(), true);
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
