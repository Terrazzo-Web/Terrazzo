use std::cell::RefCell;
use std::rc::Rc;

use terrazzo::prelude::*;
use terrazzo_css::import_style;

use super::figure::Figure;
use super::figure::FigureID;
use super::figures::Figures;
use super::point::Point;
use super::point::PointID;
use super::point::Position;
use super::points::Points;
use super::selection::PointSelection;
use super::viewport::Viewport;

mod render;

import_style!(style, "diagram.scss");

pub struct Diagram {
    points: XSignal<Rc<RefCell<Points>>>,
    pub figures: XSignal<Rc<RefCell<Figures>>>,
    viewport: XSignal<Viewport>,
    pub(crate) hovered_figure: XSignal<Option<FigureID>>,
    selection: Rc<PointSelection>,
}

impl Diagram {
    pub fn new() -> Self {
        Self {
            points: XSignal::new("points", Default::default()),
            figures: XSignal::new("figures", Default::default()),
            hovered_figure: XSignal::new("hovered-figure", None),
            viewport: XSignal::new("geometry-viewport", Viewport::default()),
            selection: Rc::new(PointSelection::new()),
        }
    }
}

impl Diagram {
    pub fn render(self: &Rc<Self>) -> XElement {
        render::render(self.clone())
    }

    pub fn point(&self, point_id: PointID) -> Option<Point> {
        self.points
            .get_value_untracked()
            .borrow()
            .get(&point_id)
            .cloned()
    }

    pub fn figure_label(&self, figure_id: FigureID) -> Option<String> {
        let figures = self.figures.get_value_untracked();
        let figures = figures.borrow();
        let figure = figures.get(&figure_id)?.get_value_untracked();
        Some(format!("{:?}:{}", figure.kind(), figure_id.number()))
    }

    pub fn selection(&self) -> Rc<PointSelection> {
        self.selection.clone()
    }

    pub(super) fn viewport(&self) -> XSignal<Viewport> {
        self.viewport.clone()
    }
}

impl Diagram {
    /// Double-clicking an existing hit disk removes its nearest point; empty
    /// canvas creates a free point. Intersection deletion remains a no-op.
    pub(super) fn double_click_point(&self, cursor: Position) {
        let nearest_point =
            super::selection::nearest_point(&self.points.get_value_untracked().borrow(), cursor);
        if let Some(point_to_remove) = nearest_point {
            self.remove_point(point_to_remove.id);
        } else {
            self.add_point(cursor, None);
        }
    }

    pub fn add_point(
        &self,
        position: Position,
        intersecting_figure_ids: Option<[FigureID; 2]>,
    ) -> Point {
        self.points.update(|points| {
            let added_point = points.borrow_mut().add(position, intersecting_figure_ids);
            Some(points.clone()).and_return(added_point)
        })
    }

    /// Updates the construction in one notification batch. Figures already
    /// subscribe to their defining point positions, so no redraw is needed here.
    pub fn move_point(&self, point_to_move: PointID, position: Position) {
        if !position.x.is_finite() || !position.y.is_finite() {
            return;
        }
        let Some(point) = self.point(point_to_move) else {
            return;
        };
        if point.intersection.is_some() || point.position.get_value_untracked() == Some(position) {
            return;
        }
        let _batch = Batch::use_batch("Move geometry point");
        point.set_position(Some(position));
        let points = self.points.get_value_untracked();
        let figures: Vec<_> = self
            .figures
            .get_value_untracked()
            .borrow()
            .values()
            .map(XSignal::get_value_untracked)
            .collect();
        let mut points_added = false;
        {
            let mut points = points.borrow_mut();
            // A figure can only use points that already exist when it is added.
            // Thus its creating intersections precede it in figure ID order.
            for (index, figure) in figures.iter().enumerate() {
                for other in &figures[..index] {
                    let positions = figure.intersection_positions(&points, &**other);
                    points_added |= Self::update_intersections(
                        &mut points,
                        [figure.id(), other.id()],
                        positions,
                    );
                }
            }
        }
        if points_added {
            self.points.force(points);
        }
    }

    fn update_intersections(
        points: &mut Points,
        creating_figures: [FigureID; 2],
        positions: Vec<Position>,
    ) -> bool {
        let mut existing: Vec<_> = points
            .values()
            .filter(|point| {
                point.intersection.is_some_and(|parents| {
                    parents == creating_figures
                        || parents == [creating_figures[1], creating_figures[0]]
                })
            })
            .cloned()
            .collect();
        let mut points_added = false;
        let mut positions: Vec<_> = positions.into_iter().map(Some).collect();
        // Match visible branches first. Otherwise a previously missing branch
        // could steal the identity of the still-visible root when it reappears.
        loop {
            let closest = existing
                .iter()
                .enumerate()
                .flat_map(|(point_index, point)| {
                    let old = point.position.get_value_untracked();
                    positions
                        .iter()
                        .enumerate()
                        .filter_map(move |(position_index, position)| {
                            let old = old?;
                            let position = (*position)?;
                            Some((
                                point_index,
                                position_index,
                                f64::hypot(old.x - position.x, old.y - position.y),
                                point.id,
                            ))
                        })
                })
                .min_by(|first, second| first.2.total_cmp(&second.2).then(first.3.cmp(&second.3)));
            let Some((point_index, position_index, _, _)) = closest else {
                break;
            };
            existing
                .remove(point_index)
                .set_position(positions[position_index].take());
        }
        for position in positions.into_iter().flatten() {
            if existing.is_empty() {
                points.add(position, Some(creating_figures));
                points_added = true;
            } else {
                existing.remove(0).set_position(Some(position));
            }
        }
        for missing_intersection in existing {
            missing_intersection.set_position(None);
        }
        points_added
    }

    /// Removes a free point and all figures defined by it, recursively removing
    /// intersections of deleted figures. Other defining points are preserved.
    /// Directly removing an intersection point is a no-op.
    pub fn remove_point(&self, point_to_remove: PointID) {
        let points = self.points.get_value_untracked();
        if points
            .borrow()
            .get(&point_to_remove)
            .is_some_and(|point| point.intersection.is_some())
        {
            return;
        }
        self.remove_with_dependents(vec![point_to_remove], vec![]);
    }

    /// Removes a figure and its intersections, including figures defined by
    /// those intersections. The figure's defining points are preserved.
    pub fn remove_figure(&self, figure_to_remove: FigureID) {
        self.remove_with_dependents(vec![], vec![figure_to_remove]);
    }

    fn remove_with_dependents(
        &self,
        mut points_to_remove: Vec<PointID>,
        mut figures_to_remove: Vec<FigureID>,
    ) {
        let points = self.points.get_value_untracked();
        let figures = self.figures.get_value_untracked();
        let mut points_changed = false;
        let mut figures_changed = false;
        {
            let mut points = points.borrow_mut();
            let mut figures = figures.borrow_mut();
            while !points_to_remove.is_empty() || !figures_to_remove.is_empty() {
                while let Some(removed_point_id) = points_to_remove.pop() {
                    if points.remove(removed_point_id).is_none() {
                        continue;
                    }
                    points_changed = true;
                    figures_to_remove
                        .extend(Self::figures_defined_by_point(&figures, removed_point_id));
                }
                while let Some(removed_figure_id) = figures_to_remove.pop() {
                    if figures.remove(&removed_figure_id).is_none() {
                        continue;
                    }
                    figures_changed = true;
                    points_to_remove.extend(Self::intersections_created_by_figure(
                        &points,
                        removed_figure_id,
                    ));
                }
            }
        }
        // Both collections must be consistent and unborrowed before notifying observers.
        if points_changed {
            let existing_point_ids = points.borrow().keys().copied().collect();
            self.selection.retain_existing(&existing_point_ids);
            self.points.force(points);
        }
        if figures_changed {
            self.figures.force(figures);
        }
    }

    fn figures_defined_by_point(figures: &Figures, defining_point_id: PointID) -> Vec<FigureID> {
        figures
            .iter()
            .filter_map(|(dependent_figure_id, dependent_figure)| {
                dependent_figure
                    .get_value_untracked()
                    .points()
                    .contains(&defining_point_id)
                    .then_some(*dependent_figure_id)
            })
            .collect()
    }

    fn intersections_created_by_figure(
        points: &Points,
        creating_figure_id: FigureID,
    ) -> Vec<PointID> {
        points
            .values()
            .filter_map(|intersection_point| {
                intersection_point
                    .intersection
                    .is_some_and(|creating_figure_ids| {
                        creating_figure_ids.contains(&creating_figure_id)
                    })
                    .then_some(intersection_point.id)
            })
            .collect()
    }

    pub fn add_figure<F: Figure>(
        &self,
        create_figure: impl FnOnce(FigureID) -> F,
    ) -> XSignal<Rc<dyn Figure + 'static>> {
        let points = self.points.get_value_untracked();
        let figures = self.figures.get_value_untracked();
        let (added_figure, intersections_added) = {
            let mut points = points.borrow_mut();
            let mut figures = figures.borrow_mut();
            let added_figure = figures.add(create_figure);
            let intersections_added = Self::add_intersections_with_existing_figures(
                &mut points,
                &figures,
                &*added_figure.get_value_untracked(),
            );
            (added_figure, intersections_added)
        };
        self.figures.force(figures);
        if intersections_added {
            self.points.force(points);
        }
        added_figure
    }

    fn add_intersections_with_existing_figures(
        points: &mut Points,
        figures: &Figures,
        added_figure: &dyn Figure,
    ) -> bool {
        let mut intersections_added = false;
        for (existing_figure_id, existing_figure) in figures.iter() {
            if *existing_figure_id == added_figure.id() {
                continue;
            }
            let intersection_points =
                added_figure.intersection(points, &*existing_figure.get_value_untracked());
            for mut intersection_point in intersection_points {
                intersection_point.intersection = Some([added_figure.id(), *existing_figure_id]);
                points.insert(intersection_point.id, intersection_point);
                intersections_added = true;
            }
        }
        intersections_added
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::state::figure::FigureKind;

    // Controlled intersections isolate diagram bookkeeping from geometry calculations.
    #[derive(Debug)]
    struct TestFigure {
        id: FigureID,
        defining_point_ids: Vec<PointID>,
        intersection_with_figure: Option<(FigureID, usize)>,
    }

    impl Figure for TestFigure {
        fn id(&self) -> FigureID {
            self.id
        }
        fn kind(&self) -> FigureKind {
            FigureKind::Segment
        }
        fn diagram(&self) -> &Diagram {
            panic!("not used by state operations")
        }
        fn points(&self) -> Vec<PointID> {
            self.defining_point_ids.clone()
        }
        fn render(&self) -> XElement {
            panic!("not used by state operations")
        }
        fn intersection_positions(&self, _points: &Points, other: &dyn Figure) -> Vec<Position> {
            let Some((intersecting_figure_id, intersection_count)) = self.intersection_with_figure
            else {
                return vec![];
            };
            if intersecting_figure_id != other.id() {
                return vec![];
            }
            vec![Position::default(); intersection_count]
        }
    }

    fn add_defining_point(diagram: &Diagram) -> Point {
        diagram.add_point(Position { x: 1.0, y: 2.0 }, None)
    }

    fn add_test_figure(
        diagram: &Diagram,
        defining_point_ids: &[PointID],
        intersection_with_figure: Option<(FigureID, usize)>,
    ) -> FigureID {
        diagram
            .add_figure(|id| TestFigure {
                id,
                defining_point_ids: defining_point_ids.to_vec(),
                intersection_with_figure,
            })
            .get_value_untracked()
            .id()
    }

    fn point_ids(diagram: &Diagram) -> Vec<PointID> {
        diagram
            .points
            .get_value_untracked()
            .borrow()
            .keys()
            .copied()
            .collect()
    }

    fn figure_ids(diagram: &Diagram) -> Vec<FigureID> {
        diagram
            .figures
            .get_value_untracked()
            .borrow()
            .keys()
            .copied()
            .collect()
    }

    fn intersection_ids_created_by(
        diagram: &Diagram,
        creating_figure_id: FigureID,
    ) -> Vec<PointID> {
        Diagram::intersections_created_by_figure(
            &diagram.points.get_value_untracked().borrow(),
            creating_figure_id,
        )
    }

    fn intersection_between(diagram: &Diagram, first: FigureID, second: FigureID) -> Point {
        diagram
            .points
            .get_value_untracked()
            .borrow()
            .values()
            .find(|point| {
                point
                    .intersection
                    .is_some_and(|parents| parents.contains(&first) && parents.contains(&second))
            })
            .unwrap()
            .clone()
    }

    fn assert_position(point: &Point, x: f64, y: f64) {
        let position = point.position.get_value_untracked().unwrap();
        assert!(
            f64::hypot(position.x - x, position.y - y) < 1e-9,
            "{position:?} != ({x}, {y})"
        );
    }

    #[test]
    fn moving_a_native_point_propagates_through_multiple_intersection_generations() {
        use crate::geometry::state::figure::line::Line;
        use crate::geometry::state::figure::segment::Segment;
        let diagram = Rc::new(Diagram::new());
        let point = |x, y| diagram.add_point(Position { x, y }, None);
        let line = |start: Point, end: Point| {
            diagram
                .add_figure(|id| Line::new(id, diagram.clone(), start, end))
                .get_value_untracked()
        };
        let baseline = line(point(0.0, 0.0), point(10.0, 0.0));
        let moved_native = point(2.0, -5.0);
        let crossing = line(moved_native.clone(), point(2.0, 5.0));
        let first_intersection = intersection_between(&diagram, baseline.id(), crossing.id());
        let first_dependent = line(first_intersection.clone(), point(4.0, 2.0));
        let horizontal = line(point(-10.0, 1.0), point(10.0, 1.0));
        let second_intersection =
            intersection_between(&diagram, first_dependent.id(), horizontal.id());
        let second_dependent = line(second_intersection.clone(), point(5.0, 4.0));
        let vertical = line(point(6.0, 0.0), point(6.0, 10.0));
        let third_intersection =
            intersection_between(&diagram, second_dependent.id(), vertical.id());
        let tail = point(7.0, 8.0);
        let final_dependent = diagram
            .add_figure(|id| {
                Segment::new(
                    id,
                    diagram.clone(),
                    third_intersection.clone(),
                    tail.clone(),
                )
            })
            .get_value_untracked();
        third_intersection.set_name("Deep intersection");
        let original_ids = [
            first_intersection.id,
            second_intersection.id,
            third_intersection.id,
        ];
        assert_position(&third_intersection, 6.0, 5.5);

        diagram.move_point(moved_native.id, Position { x: 3.0, y: -5.0 });

        assert_position(&first_intersection, 2.5, 0.0);
        assert_position(&second_intersection, 3.25, 1.0);
        assert_position(&third_intersection, 6.0, 40.0 / 7.0);
        assert_eq!(
            third_intersection.name.get_value_untracked(),
            "Deep intersection"
        );
        for id in original_ids {
            assert!(diagram.point(id).is_some());
        }
        assert!(final_dependent.points().contains(&third_intersection.id));
        // Figure math reads the updated signals shared with its defining point.
        let final_intersections = final_dependent
            .intersection_positions(&diagram.points.get_value_untracked().borrow(), &*vertical);
        assert_eq!(final_intersections.len(), 1);
        assert!(
            f64::hypot(
                final_intersections[0].x - 6.0,
                final_intersections[0].y - 40.0 / 7.0
            ) < 1e-9
        );
    }

    #[test]
    fn vanished_intersections_and_their_dependents_reappear_with_the_same_signals() {
        use crate::geometry::state::figure::circle::Circle;
        use crate::geometry::state::figure::line::Line;
        let diagram = Rc::new(Diagram::new());
        let point = |x, y| diagram.add_point(Position { x, y }, None);
        let center = point(0.0, 0.0);
        let radius = point(5.0, 0.0);
        let circle = diagram
            .add_figure(|id| Circle::new(id, diagram.clone(), center.clone(), radius.clone()))
            .get_value_untracked();
        let start = point(-10.0, 0.0);
        let end = point(10.0, 0.0);
        let moving_line = diagram
            .add_figure(|id| Line::new(id, diagram.clone(), start.clone(), end.clone()))
            .get_value_untracked();
        let root = intersection_between(&diagram, circle.id(), moving_line.id());
        root.set_name("Retained root");
        let anchor = point(0.0, 2.0);
        let dependent = diagram
            .add_figure(|id| Line::new(id, diagram.clone(), root.clone(), anchor.clone()))
            .get_value_untracked();
        let horizontal_start = point(-10.0, 1.0);
        let horizontal_end = point(10.0, 1.0);
        let horizontal = diagram
            .add_figure(|id| {
                Line::new(
                    id,
                    diagram.clone(),
                    horizontal_start.clone(),
                    horizontal_end.clone(),
                )
            })
            .get_value_untracked();
        let child = intersection_between(&diagram, dependent.id(), horizontal.id());
        let root_before = root.position.get_value_untracked();
        let child_before = child.position.get_value_untracked();
        diagram.move_point(start.id, Position { x: -10.0, y: 10.0 });
        diagram.move_point(end.id, Position { x: 10.0, y: 10.0 });
        assert!(root.position.get_value_untracked().is_none());
        assert!(child.position.get_value_untracked().is_none());
        assert!(diagram.point(root.id).is_some());
        assert!(diagram.point(child.id).is_some());
        diagram.move_point(start.id, Position { x: -10.0, y: 0.0 });
        diagram.move_point(end.id, Position { x: 10.0, y: 0.0 });
        assert_eq!(root.position.get_value_untracked(), root_before);
        assert_eq!(child.position.get_value_untracked(), child_before);
        assert_eq!(root.name.get_value_untracked(), "Retained root");
    }

    #[test]
    fn a_reappearing_segment_intersection_does_not_replace_the_visible_branch() {
        use crate::geometry::state::figure::circle::Circle;
        use crate::geometry::state::figure::segment::Segment;
        let diagram = Rc::new(Diagram::new());
        let point = |x, y| diagram.add_point(Position { x, y }, None);
        let center = point(0.0, 0.0);
        let radius = point(5.0, 0.0);
        let circle = diagram
            .add_figure(|id| Circle::new(id, diagram.clone(), center.clone(), radius.clone()))
            .get_value_untracked();
        let start = point(-10.0, 0.0);
        let end = point(10.0, 0.0);
        let segment = diagram
            .add_figure(|id| Segment::new(id, diagram.clone(), start.clone(), end.clone()))
            .get_value_untracked();
        let roots: Vec<_> = diagram
            .points
            .get_value_untracked()
            .borrow()
            .values()
            .filter(|point| {
                point.intersection.is_some_and(|parents| {
                    parents.contains(&circle.id()) && parents.contains(&segment.id())
                })
            })
            .cloned()
            .collect();
        assert_eq!(roots.len(), 2);
        let left = roots
            .iter()
            .find(|point| point.position.get_value_untracked().unwrap().x < 0.0)
            .unwrap();
        let right = roots
            .iter()
            .find(|point| point.position.get_value_untracked().unwrap().x > 0.0)
            .unwrap();
        diagram.move_point(start.id, Position { x: 0.0, y: 0.0 });
        assert!(left.position.get_value_untracked().is_none());
        assert_position(right, 5.0, 0.0);
        diagram.move_point(start.id, Position { x: -10.0, y: 0.0 });
        assert_position(left, -5.0, 0.0);
        assert_position(right, 5.0, 0.0);
    }

    #[test]
    fn movement_creates_new_intersections_and_rejects_moving_derived_points() {
        use crate::geometry::state::figure::line::Line;
        let diagram = Rc::new(Diagram::new());
        let point = |x, y| diagram.add_point(Position { x, y }, None);
        let lower_start = point(0.0, 0.0);
        let lower_end = point(10.0, 0.0);
        let upper_start = point(0.0, 5.0);
        let upper_end = point(10.0, 5.0);
        let lower = diagram
            .add_figure(|id| Line::new(id, diagram.clone(), lower_start.clone(), lower_end.clone()))
            .get_value_untracked();
        let upper = diagram
            .add_figure(|id| Line::new(id, diagram.clone(), upper_start.clone(), upper_end.clone()))
            .get_value_untracked();
        assert_eq!(point_ids(&diagram).len(), 4);
        diagram.move_point(upper_start.id, Position { x: 0.0, y: -5.0 });
        let intersection = intersection_between(&diagram, lower.id(), upper.id());
        assert_eq!(point_ids(&diagram).len(), 5);
        assert_position(&intersection, 5.0, 0.0);
        diagram.move_point(intersection.id, Position { x: 99.0, y: 99.0 });
        assert_position(&intersection, 5.0, 0.0);
        diagram.move_point(upper_start.id, Position { x: 0.0, y: -10.0 });
        assert_position(&intersection, 20.0 / 3.0, 0.0);
        assert_eq!(point_ids(&diagram).len(), 5);
        diagram.move_point(
            upper_start.id,
            Position {
                x: f64::NAN,
                y: 1.0,
            },
        );
        assert_position(&upper_start, 0.0, -10.0);
    }

    #[test]
    fn shared_defining_points_are_excluded_but_distinct_figure_pairs_remain() {
        use crate::geometry::state::figure::circle::Circle;
        use crate::geometry::state::figure::line::Line;
        use crate::geometry::state::figure::segment::Segment;

        let diagram = Rc::new(Diagram::new());
        let a = diagram.add_point(Position { x: 220.0, y: 240.0 }, None);
        let b = diagram.add_point(Position { x: 380.0, y: 180.0 }, None);
        let c = diagram.add_point(Position { x: 430.0, y: 360.0 }, None);
        diagram.add_figure(|id| Segment::new(id, diagram.clone(), a.clone(), b.clone()));
        let segment = diagram
            .add_figure(|id| Segment::new(id, diagram.clone(), b.clone(), c.clone()))
            .get_value_untracked();
        let line = diagram
            .add_figure(|id| Line::new(id, diagram.clone(), c.clone(), b.clone()))
            .get_value_untracked();
        assert_eq!(point_ids(&diagram), vec![a.id, b.id, c.id]);
        let circle = diagram
            .add_figure(|id| Circle::new(id, diagram.clone(), a.clone(), b.clone()))
            .get_value_untracked();
        let intersections: Vec<_> = diagram
            .points
            .get_value_untracked()
            .borrow()
            .values()
            .filter(|point| point.intersection.is_some())
            .cloned()
            .collect();
        assert_eq!(intersections.len(), 2);
        assert_eq!(point_ids(&diagram).len(), 5);
        let segment_intersection = intersections
            .iter()
            .find(|point| point.intersection == Some([circle.id(), segment.id()]))
            .unwrap();
        let line_intersection = intersections
            .iter()
            .find(|point| point.intersection == Some([circle.id(), line.id()]))
            .unwrap();
        let segment_position = segment_intersection.position.get_value_untracked().unwrap();
        let line_position = line_intersection.position.get_value_untracked().unwrap();
        assert!(
            f64::hypot(
                segment_position.x - line_position.x,
                segment_position.y - line_position.y
            ) < 1e-10
        );
        assert_ne!(segment_intersection.id, line_intersection.id);
        assert!(f64::hypot(segment_position.x - 380.0, segment_position.y - 180.0) > 1.0);
        diagram.remove_figure(segment.id());
        assert!(diagram.point(segment_intersection.id).is_none());
        assert!(diagram.point(line_intersection.id).is_some());
    }

    #[test]
    fn an_existing_point_is_still_an_intersection_when_only_one_figure_uses_it() {
        use crate::geometry::state::figure::line::Line;
        use crate::geometry::state::figure::segment::Segment;
        let diagram = Rc::new(Diagram::new());
        let endpoint = diagram.add_point(Position::default(), None);
        let segment_start = diagram.add_point(Position { x: -1.0, y: 0.0 }, None);
        let line_start = diagram.add_point(Position { x: 0.0, y: -1.0 }, None);
        let line_end = diagram.add_point(Position { x: 0.0, y: 1.0 }, None);
        diagram.add_figure(|id| {
            Segment::new(id, diagram.clone(), segment_start.clone(), endpoint.clone())
        });
        diagram
            .add_figure(|id| Line::new(id, diagram.clone(), line_start.clone(), line_end.clone()));
        let intersections: Vec<_> = diagram
            .points
            .get_value_untracked()
            .borrow()
            .values()
            .filter(|point| point.intersection.is_some())
            .cloned()
            .collect();
        assert_eq!(intersections.len(), 1);
        assert_ne!(intersections[0].id, endpoint.id);
        assert_eq!(
            intersections[0].position.get_value_untracked(),
            Some(Position::default())
        );
    }

    #[test]
    fn double_click_creates_on_empty_canvas_and_deletes_only_the_nearest_point() {
        let diagram = Diagram::new();
        let cursor = Position { x: 100.0, y: 100.0 };
        diagram.double_click_point(cursor);
        let created_point = point_ids(&diagram)[0];
        let retained_point = diagram.add_point(Position { x: 120.0, y: 100.0 }, None);
        diagram.double_click_point(Position { x: 101.0, y: 100.0 });
        assert!(diagram.point(created_point).is_none());
        assert_eq!(point_ids(&diagram), vec![retained_point.id]);
    }

    #[test]
    fn double_clicking_an_intersection_neither_deletes_it_nor_adds_a_point() {
        let diagram = Diagram::new();
        let first_creator = add_test_figure(&diagram, &[], None);
        let second_creator = add_test_figure(&diagram, &[], None);
        let intersection =
            diagram.add_point(Position::default(), Some([first_creator, second_creator]));
        diagram.double_click_point(Position::default());
        assert_eq!(point_ids(&diagram), vec![intersection.id]);
        assert_eq!(figure_ids(&diagram).len(), 2);
    }

    #[test]
    fn add_and_remove_points() {
        let diagram = Diagram::new();
        let removed_point = add_defining_point(&diagram);
        let retained_point = add_defining_point(&diagram);
        assert_ne!(removed_point.id, retained_point.id);
        assert_eq!(
            removed_point.position.get_value_untracked(),
            Some(Position { x: 1.0, y: 2.0 })
        );
        diagram.remove_point(removed_point.id);
        diagram.remove_point(removed_point.id);
        assert_eq!(point_ids(&diagram), vec![retained_point.id]);
        let added_point = add_defining_point(&diagram);
        assert_ne!(added_point.id, removed_point.id);
        assert_eq!(point_ids(&diagram), vec![retained_point.id, added_point.id]);
    }

    #[test]
    fn remove_figure_preserves_defining_points_and_other_figures() {
        let diagram = Diagram::new();
        let exclusive_defining_point = add_defining_point(&diagram);
        let shared_defining_point = add_defining_point(&diagram);
        let removed_figure = add_test_figure(
            &diagram,
            &[exclusive_defining_point.id, shared_defining_point.id],
            None,
        );
        let retained_figure = add_test_figure(&diagram, &[shared_defining_point.id], None);
        diagram.remove_figure(removed_figure);
        diagram.remove_figure(removed_figure);
        assert_eq!(figure_ids(&diagram), vec![retained_figure]);
        assert_eq!(
            point_ids(&diagram),
            vec![exclusive_defining_point.id, shared_defining_point.id]
        );
        let added_figure = add_test_figure(&diagram, &[exclusive_defining_point.id], None);
        assert_ne!(added_figure, removed_figure);
        assert_eq!(figure_ids(&diagram), vec![retained_figure, added_figure]);
    }

    #[test]
    fn remove_point_removes_all_dependent_figures_only() {
        let diagram = Diagram::new();
        let removed_defining_point = add_defining_point(&diagram);
        let retained_defining_point = add_defining_point(&diagram);
        add_test_figure(
            &diagram,
            &[removed_defining_point.id, retained_defining_point.id],
            None,
        );
        add_test_figure(&diagram, &[removed_defining_point.id], None);
        let independent_figure = add_test_figure(&diagram, &[retained_defining_point.id], None);
        diagram.remove_point(removed_defining_point.id);
        assert_eq!(point_ids(&diagram), vec![retained_defining_point.id]);
        assert_eq!(figure_ids(&diagram), vec![independent_figure]);
    }

    #[test]
    fn remove_figure_cascades_through_multiple_intersections() {
        let diagram = Diagram::new();
        let retained_defining_point = add_defining_point(&diagram);
        let removed_intersection_creator =
            add_test_figure(&diagram, &[retained_defining_point.id], None);
        let retained_intersection_creator =
            add_test_figure(&diagram, &[], Some((removed_intersection_creator, 2)));
        let removed_intersection_ids =
            intersection_ids_created_by(&diagram, removed_intersection_creator);
        assert_eq!(removed_intersection_ids.len(), 2);
        for intersection_point_id in &removed_intersection_ids {
            assert_eq!(
                diagram.points.get_value_untracked().borrow()[intersection_point_id].intersection,
                Some([retained_intersection_creator, removed_intersection_creator])
            );
        }
        let figure_defined_by_removed_intersections = add_test_figure(
            &diagram,
            &removed_intersection_ids,
            Some((retained_intersection_creator, 1)),
        );
        assert_eq!(point_ids(&diagram).len(), 4);
        diagram.remove_figure(removed_intersection_creator);
        assert_eq!(point_ids(&diagram), vec![retained_defining_point.id]);
        assert_eq!(figure_ids(&diagram), vec![retained_intersection_creator]);
        diagram.remove_figure(figure_defined_by_removed_intersections);
        diagram.remove_figure(retained_intersection_creator);
        assert!(figure_ids(&diagram).is_empty());
    }

    #[test]
    fn directly_removing_intersection_is_noop_including_its_dependents() {
        let diagram = Diagram::new();
        let first_intersection_creator = add_test_figure(&diagram, &[], None);
        let second_intersection_creator =
            add_test_figure(&diagram, &[], Some((first_intersection_creator, 1)));
        let retained_intersection_id =
            intersection_ids_created_by(&diagram, first_intersection_creator)[0];
        add_test_figure(
            &diagram,
            &[retained_intersection_id],
            Some((second_intersection_creator, 1)),
        );
        let original_point_ids = point_ids(&diagram);
        let original_figure_ids = figure_ids(&diagram);
        diagram.remove_point(retained_intersection_id);
        diagram.remove_point(retained_intersection_id);
        assert_eq!(point_ids(&diagram), original_point_ids);
        assert_eq!(figure_ids(&diagram), original_figure_ids);

        diagram.remove_figure(first_intersection_creator);
        assert!(point_ids(&diagram).is_empty());
        assert_eq!(figure_ids(&diagram), vec![second_intersection_creator]);
    }

    #[test]
    fn deleting_defining_point_cascades_and_preserves_unrelated_intersections() {
        let diagram = Diagram::new();
        let removed_defining_point = add_defining_point(&diagram);
        let retained_defining_point = add_defining_point(&diagram);
        let figure_defined_by_removed_point = add_test_figure(
            &diagram,
            &[removed_defining_point.id, retained_defining_point.id],
            None,
        );
        let retained_intersection_creator = add_test_figure(
            &diagram,
            &[retained_defining_point.id],
            Some((figure_defined_by_removed_point, 1)),
        );
        let removed_intersection_id =
            intersection_ids_created_by(&diagram, figure_defined_by_removed_point)[0];
        let figure_defined_by_removed_intersection = add_test_figure(
            &diagram,
            &[removed_intersection_id],
            Some((retained_intersection_creator, 1)),
        );
        let unrelated_figure = add_test_figure(
            &diagram,
            &[retained_defining_point.id],
            Some((retained_intersection_creator, 1)),
        );
        let retained_intersection_id = intersection_ids_created_by(&diagram, unrelated_figure)[0];
        diagram.remove_point(removed_defining_point.id);
        assert_eq!(
            figure_ids(&diagram),
            vec![retained_intersection_creator, unrelated_figure]
        );
        assert_eq!(
            point_ids(&diagram),
            vec![retained_defining_point.id, retained_intersection_id]
        );
        diagram.remove_figure(figure_defined_by_removed_intersection);
        diagram.remove_point(PointID::new());
        diagram.remove_figure(FigureID::new());
        assert_eq!(
            figure_ids(&diagram),
            vec![retained_intersection_creator, unrelated_figure]
        );
        assert_eq!(
            point_ids(&diagram),
            vec![retained_defining_point.id, retained_intersection_id]
        );
    }

    #[test]
    fn manually_added_intersections_are_removed_with_their_parent() {
        let diagram = Diagram::new();
        let retained_intersection_creator = add_test_figure(&diagram, &[], None);
        let removed_intersection_creator = add_test_figure(&diagram, &[], None);
        let added_intersection_point = diagram.add_point(
            Position::default(),
            Some([retained_intersection_creator, removed_intersection_creator]),
        );
        add_test_figure(&diagram, &[added_intersection_point.id], None);
        let original_figure_ids = figure_ids(&diagram);
        diagram.remove_point(added_intersection_point.id);
        assert_eq!(point_ids(&diagram), vec![added_intersection_point.id]);
        assert_eq!(figure_ids(&diagram), original_figure_ids);
        diagram.remove_figure(removed_intersection_creator);
        assert!(point_ids(&diagram).is_empty());
        assert_eq!(figure_ids(&diagram), vec![retained_intersection_creator]);
    }

    #[test]
    fn real_intersections_and_figures_defined_by_them_are_removed_with_their_creator() {
        use crate::geometry::state::figure::circle::Circle;
        use crate::geometry::state::figure::line::Line;
        use crate::geometry::state::figure::segment::Segment;

        for remove_creating_point in [false, true] {
            let diagram = Rc::new(Diagram::new());
            let circle_center = diagram.add_point(Position { x: 0.0, y: 0.0 }, None);
            let circle_radius_point = diagram.add_point(Position { x: 5.0, y: 0.0 }, None);
            let line_start = diagram.add_point(Position { x: -10.0, y: 0.0 }, None);
            let line_end = diagram.add_point(Position { x: 10.0, y: 0.0 }, None);
            let segment_end = diagram.add_point(Position { x: 0.0, y: 2.0 }, None);
            let creating_circle = diagram
                .add_figure(|id| {
                    Circle::new(
                        id,
                        diagram.clone(),
                        circle_center.clone(),
                        circle_radius_point.clone(),
                    )
                })
                .get_value_untracked();
            let retained_line = diagram
                .add_figure(|id| {
                    Line::new(id, diagram.clone(), line_start.clone(), line_end.clone())
                })
                .get_value_untracked();
            let created_intersection_ids =
                intersection_ids_created_by(&diagram, creating_circle.id());
            assert_eq!(created_intersection_ids.len(), 2);
            let intersection_start =
                diagram.points.get_value_untracked().borrow()[&created_intersection_ids[0]].clone();
            assert_eq!(
                intersection_start.position.get_value_untracked(),
                Some(Position { x: -5.0, y: 0.0 })
            );
            let figure_defined_by_intersection = diagram
                .add_figure(|id| {
                    Segment::new(id, diagram.clone(), intersection_start, segment_end.clone())
                })
                .get_value_untracked();
            assert_eq!(figure_ids(&diagram).len(), 3);
            assert!(
                !intersection_ids_created_by(&diagram, figure_defined_by_intersection.id())
                    .is_empty()
            );

            let mut retained_point_ids = vec![
                circle_center.id,
                circle_radius_point.id,
                line_start.id,
                line_end.id,
                segment_end.id,
            ];
            if remove_creating_point {
                diagram.remove_point(circle_center.id);
                retained_point_ids.remove(0);
            } else {
                diagram.remove_figure(creating_circle.id());
            }
            assert_eq!(figure_ids(&diagram), vec![retained_line.id()]);
            assert_eq!(point_ids(&diagram), retained_point_ids);
        }
    }

    #[test]
    fn cascading_deletion_clears_removed_points_from_selection_and_hover() {
        let diagram = Diagram::new();
        let removed_defining_point = diagram.add_point(Position { x: 100.0, y: 0.0 }, None);
        let retained_point = diagram.add_point(Position { x: 200.0, y: 0.0 }, None);
        let removed_intersection_creator =
            add_test_figure(&diagram, &[removed_defining_point.id], None);
        add_test_figure(&diagram, &[], Some((removed_intersection_creator, 1)));
        let removed_intersection_id =
            intersection_ids_created_by(&diagram, removed_intersection_creator)[0];
        let selection = diagram.selection();
        {
            let points = diagram.points.get_value_untracked();
            let points = points.borrow();
            selection.click_nearest(&points, Position::default(), true);
            selection.click_nearest(&points, Position { x: 100.0, y: 0.0 }, true);
            selection.click_nearest(&points, Position { x: 200.0, y: 0.0 }, true);
            selection.update_hover(&points, Position::default());
        }
        assert_eq!(
            selection.selected_points().get_value_untracked(),
            vec![
                removed_intersection_id,
                removed_defining_point.id,
                retained_point.id
            ]
        );
        diagram.remove_point(removed_intersection_id);
        assert_eq!(selection.selected_points().get_value_untracked().len(), 3);
        diagram.remove_point(removed_defining_point.id);
        assert_eq!(
            selection.selected_points().get_value_untracked(),
            vec![retained_point.id]
        );
        assert!(selection.hovered_point().get_value_untracked().is_none());
    }
}
