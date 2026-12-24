use std::cell::Cell;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

use terrazzo::prelude::*;

use super::super::computed_point::ComputationPhase;
use super::super::computed_point::IntersectionPreview;
use super::super::computed_point::PointAvailability;
use super::super::dependency_graph::DependencyGraph;
use super::super::figure::CanvasBounds;
use super::super::figure::Figure;
use super::super::figure::PointLookup;
use super::super::figure::figure_id::FigureID;
use super::super::figure::point_label;
use super::super::intersection::FigurePair;
use super::super::intersection::IntersectionID;
use super::super::model::Model;
use super::super::model::Position;
use super::super::point_id::PointID;
use super::super::selection_rectangle::SelectionRectangle;
use super::figure_view::FigureRow;
use super::figure_view::FigureSignal;
use super::intersection_signal::IntersectionSignals;
use super::point_signal::PointSignal;
use super::point_signal::PointSignals;
use super::point_view::PointView;

mod computations;

pub(super) struct CanvasState {
    model: RefCell<Model>,
    /// All instances in drawing order, independent of selection and pane lifetime.
    figures: RefCell<Vec<Box<dyn Figure>>>,
    next_figure_id: Cell<FigureID>,
    /// Free positions are sources; derived positions come from a pair result's
    /// fixed slot. None propagates missing dependencies instead of stale geometry.
    coordinate_signals: RefCell<BTreeMap<PointID, XSignal<Option<Position>>>>,
    /// A pair remains subscribed while it is previewed OR has materialized points,
    /// even if its figures are no longer associated with the current selection.
    intersections: RefCell<BTreeMap<FigurePair, IntersectionSignals>>,
    /// Enforces one materialized point per (lower figure, higher figure, slot).
    derived_points: RefCell<BTreeMap<IntersectionID, PointID>>,
    dependencies: RefCell<DependencyGraph>,
    /// Currently missing materialized points, not all points ever missing during
    /// this drag. Recovery removes an entry before the drag-end deletion pass.
    pending_invalid_points: RefCell<BTreeSet<PointID>>,
    pub(super) computation_phase: XSignal<ComputationPhase>,
    /// Ascending IDs of figures whose EVERY direct defining point is selected.
    /// This differs from the existing two-point pane's exact-pair filter.
    pub(super) associated_figures: XSignal<Vec<FigureID>>,
    /// All available slots for unordered pairs of associated figures. Previews
    /// render as active, but become document points only when clicked.
    pub(super) intersection_previews: XSignal<Vec<IntersectionPreview>>,
    lookup: RefCell<PointLookup>,
    bounds: Cell<CanvasBounds>,
    views: RefCell<BTreeMap<PointID, XSignal<PointView>>>,
    figure_revisions: RefCell<BTreeMap<FigureID, XSignal<u64>>>,
    pub(super) points: XSignal<PointSignals>,
    pub(super) rectangle: XSignal<Option<SelectionRectangle>>,
    pub(super) selection: XSignal<Vec<PointID>>,
    pub(super) can_create: XSignal<bool>,
    pub(super) figure_nodes: XSignal<Vec<FigureSignal>>,
    pub(super) figure_rows: XSignal<Vec<FigureRow>>,
}

impl CanvasState {
    pub(super) fn new() -> Self {
        Self {
            model: RefCell::new(Model::default()),
            figures: RefCell::new(Vec::new()),
            next_figure_id: Cell::new(FigureID::default()),
            coordinate_signals: RefCell::new(BTreeMap::new()),
            intersections: RefCell::new(BTreeMap::new()),
            derived_points: RefCell::new(BTreeMap::new()),
            dependencies: RefCell::new(DependencyGraph::default()),
            pending_invalid_points: RefCell::new(BTreeSet::new()),
            computation_phase: XSignal::new("geometry-computation-phase", ComputationPhase::Stable),
            associated_figures: XSignal::new("geometry-associated-figures", Vec::new()),
            intersection_previews: XSignal::new("geometry-intersection-previews", Vec::new()),
            lookup: RefCell::new(BTreeMap::new()),
            bounds: Cell::new(CanvasBounds::default()),
            views: RefCell::new(BTreeMap::new()),
            figure_revisions: RefCell::new(BTreeMap::new()),
            points: XSignal::new("geometry-points", Vec::new()),
            rectangle: XSignal::new("geometry-selection-rectangle", None),
            selection: XSignal::new("geometry-selection", Vec::new()),
            can_create: XSignal::new("geometry-can-create", false),
            figure_nodes: XSignal::new("geometry-figures", Vec::new()),
            figure_rows: XSignal::new("geometry-figure-rows", Vec::new()),
        }
    }

    pub(super) fn update(&self, action: impl FnOnce(&mut Model)) {
        {
            action(&mut self.model.borrow_mut());
        }
        // Propagate the coordinate DAG before committing render snapshots. No
        // model borrow or render batch may span the reactive calculations.
        self.refresh_computations();
        let _batch = Batch::use_batch("geometry-points");
        let model = self.model.borrow();
        self.sync(&model, false);
    }

    pub(super) fn rename_point(&self, id: PointID, name: String) {
        self.update(|model| {
            if let Some(point) = model.points.iter_mut().find(|point| point.id == id) {
                point.name = (!name.is_empty()).then_some(name);
            }
        });
    }

    pub(super) fn name(&self, id: PointID) -> String {
        self.lookup
            .borrow()
            .get(&id)
            .and_then(|point| point.name.clone())
            .unwrap_or_default()
    }

    pub(super) fn label(&self, id: PointID) -> String {
        point_label(&self.lookup.borrow(), id)
    }

    pub(super) fn create_figure(
        &self,
        factory: fn(FigureID, [PointID; 2]) -> Box<dyn Figure>,
    ) -> bool {
        if !self.can_create.get_value_untracked() {
            return false;
        }
        let selected = self.selection.get_value_untracked();
        let [a, b] = selected.as_slice() else {
            return false;
        };
        let id = self.next_figure_id.get().next();
        self.next_figure_id.set(id);
        self.figures.borrow_mut().push(factory(id, [*a, *b]));
        self.update(|_| {});
        true
    }

    pub(super) fn delete_figure(&self, id: FigureID) {
        self.figures.borrow_mut().retain(|figure| figure.id() != id);
        self.update(|_| {});
    }

    pub(super) fn set_bounds(&self, bounds: CanvasBounds) {
        if self.bounds.replace(bounds) != bounds {
            let _batch = Batch::use_batch("geometry-canvas-resize");
            self.sync(&self.model.borrow(), true);
        }
    }

    pub(super) fn draw_figure(&self, id: FigureID) -> Option<XElement> {
        self.figures
            .borrow()
            .iter()
            .find(|figure| figure.id() == id)
            .map(|figure| figure.render(&self.lookup.borrow(), self.bounds.get()))
    }

    fn sync(&self, model: &Model, viewport_changed: bool) {
        let mut views = self.views.borrow_mut();
        let mut lookup = self.lookup.borrow_mut();
        let membership_changed = model.points.len() != views.len();
        if membership_changed {
            views.retain(|id, _| {
                model
                    .points
                    .binary_search_by_key(id, |point| point.id)
                    .is_ok()
            });
            lookup.retain(|id, _| {
                model
                    .points
                    .binary_search_by_key(id, |point| point.id)
                    .is_ok()
            });
        }
        let mut changed_points = BTreeSet::new();
        let mut names_changed = false;
        let rectangle = model.selection_rectangle();
        self.rectangle
            .update(|old| (*old != rectangle).then_some(rectangle));
        let hovered = model
            .cursor
            .filter(|_| rectangle.is_none())
            .and_then(|cursor| model.nearest(cursor))
            .map(|point| (point.id, model.radius(point)));
        for point in &model.points {
            let old = lookup.get(&point.id);
            if old.is_none_or(|old| old.position != point.position) {
                changed_points.insert(point.id);
            }
            names_changed |= old.is_none_or(|old| old.name != point.name);
            if old != Some(point) {
                lookup.insert(point.id, point.clone());
            }
            let view = PointView {
                position: point.position,
                source: point.source,
                availability: point.availability,
                name: point.name.clone(),
                selected: model.selected.contains(&point.id),
                active: rectangle.is_some_and(|rectangle| rectangle.contains(point.position)),
                radius: hovered
                    .filter(|(id, _)| *id == point.id)
                    .map_or(0.5, |(_, radius)| radius),
            };
            let signal = views
                .entry(point.id)
                .or_insert_with(|| XSignal::new("geometry-point", view.clone()));
            signal.update(|old| (*old != view).then_some(view));
        }
        if membership_changed {
            self.points.force(
                views
                    .iter()
                    .map(|(id, view)| PointSignal {
                        id: *id,
                        view: view.clone(),
                    })
                    .collect::<Vec<_>>(),
            );
        }
        let selected = model.selected.iter().copied().collect::<Vec<_>>();
        let selection_changed = self.selection.get_value_untracked() != selected;
        let can_create = match selected.as_slice() {
            [a, b] => lookup.get(a).zip(lookup.get(b)).is_some_and(|(a, b)| {
                a.position != b.position
                    && a.availability == PointAvailability::Available
                    && b.availability == PointAvailability::Available
            }),
            _ => false,
        };
        self.can_create.set(can_create);
        self.selection.set(selected.clone());

        let mut figures = self.figures.borrow_mut();
        if membership_changed {
            figures.retain(|figure| figure.point_ids().iter().all(|id| lookup.contains_key(id)));
        }
        let mut revisions = self.figure_revisions.borrow_mut();
        let figures_changed = figures.len() != revisions.len();
        if figures_changed {
            revisions.retain(|id, _| figures.iter().any(|figure| figure.id() == *id));
        }
        for figure in figures.iter() {
            match revisions.entry(figure.id()) {
                std::collections::btree_map::Entry::Vacant(entry) => {
                    entry.insert(XSignal::new("geometry-figure", 0));
                }
                std::collections::btree_map::Entry::Occupied(entry) => {
                    if viewport_changed
                        || figure
                            .point_ids()
                            .iter()
                            .any(|id| changed_points.contains(id))
                    {
                        entry.get().update(|old| Some(old.wrapping_add(1)));
                    }
                }
            }
        }
        if figures_changed {
            self.figure_nodes.force(
                figures
                    .iter()
                    .map(|figure| FigureSignal {
                        id: figure.id(),
                        revision: revisions[&figure.id()].clone(),
                    })
                    .collect::<Vec<_>>(),
            );
        }
        if selection_changed || figures_changed || names_changed || membership_changed {
            let rows = match selected.as_slice() {
                [a, b] => figures
                    .iter()
                    .filter(|figure| {
                        let points = figure.point_ids();
                        points.len() == 2 && points.contains(a) && points.contains(b)
                    })
                    .map(|figure| FigureRow {
                        id: figure.id(),
                        kind: figure.kind(),
                        details: figure.details(&lookup),
                    })
                    .collect(),
                _ => Vec::new(),
            };
            self.figure_rows.set(rows);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::sync::Mutex;

    use super::*;

    // Signal batches model the single browser UI thread and share global state.
    static SIGNAL_TESTS: Mutex<()> = Mutex::new(());

    #[test]
    fn membership_and_individual_point_notifications_are_independent() {
        let _lock = SIGNAL_TESTS.lock().unwrap();
        let state = CanvasState::new();
        let membership_updates = Rc::new(Cell::new(0));
        let count = membership_updates.clone();
        let _membership = state
            .points
            .add_subscriber(move |_| count.set(count.get() + 1));
        state.update(|model| model.double_click(Position { x: 20.0, y: 20.0 }));
        state.update(|model| model.double_click(Position { x: 60.0, y: 20.0 }));
        assert_eq!(membership_updates.get(), 2);

        let points = state.points.get_value_untracked();
        let first_updates = Rc::new(Cell::new(0));
        let second_updates = Rc::new(Cell::new(0));
        let count = first_updates.clone();
        let _first = points[0]
            .view
            .add_subscriber(move |_| count.set(count.get() + 1));
        let count = second_updates.clone();
        let _second = points[1]
            .view
            .add_subscriber(move |_| count.set(count.get() + 1));

        state.update(|model| model.pointer_move(Position { x: 24.0, y: 20.0 }, 1));
        assert_eq!((first_updates.get(), second_updates.get()), (1, 1));
        state.update(|model| model.pointer_move(Position { x: 25.0, y: 20.0 }, 1));
        assert_eq!((first_updates.get(), second_updates.get()), (2, 1));
        state.update(|model| {
            model.pointer_down(Position { x: 25.0, y: 20.0 }, 1, false);
        });
        state.update(|model| model.pointer_up(Position { x: 45.0, y: 40.0 }, 1));
        assert_eq!(
            points[0].view.get_value_untracked().position,
            Position { x: 40.0, y: 40.0 }
        );
        assert_eq!(second_updates.get(), 1);
        assert_eq!(membership_updates.get(), 2);

        // The first click after a drag is suppressed, then selection updates only its point.
        state.update(|model| model.click(Position { x: 60.0, y: 20.0 }, false));
        state.update(|model| model.click(Position { x: 60.0, y: 20.0 }, false));
        assert!(points[1].view.get_value_untracked().selected);
        assert_eq!(second_updates.get(), 2);
        assert_eq!(membership_updates.get(), 2);

        state.update(|model| model.double_click(Position { x: 60.0, y: 20.0 }));
        assert_eq!(membership_updates.get(), 3);
        assert_eq!(state.points.get_value_untracked().len(), 1);
    }
    #[test]
    fn rectangle_preview_updates_points_without_rebuilding_membership() {
        let _lock = SIGNAL_TESTS.lock().unwrap();
        let state = CanvasState::new();
        state.update(|model| model.double_click(Position { x: 20.0, y: 20.0 }));
        state.update(|model| model.double_click(Position { x: 60.0, y: 20.0 }));
        let points = state.points.get_value_untracked();
        let membership_updates = Rc::new(Cell::new(0));
        let count = membership_updates.clone();
        let _membership = state
            .points
            .add_subscriber(move |_| count.set(count.get() + 1));
        state.update(|model| {
            model.pointer_down(Position { x: 0.0, y: 0.0 }, 1, false);
        });
        state.update(|model| model.pointer_move(Position { x: 80.0, y: 40.0 }, 1));
        assert!(
            points
                .iter()
                .all(|point| point.view.get_value_untracked().active)
        );
        assert!(
            points
                .iter()
                .all(|point| !point.view.get_value_untracked().selected)
        );
        assert!(state.rectangle.get_value_untracked().is_some());
        state.update(|model| model.pointer_move(Position { x: 40.0, y: 40.0 }, 1));
        assert!(points[0].view.get_value_untracked().active);
        assert!(!points[1].view.get_value_untracked().active);
        state.update(|model| model.pointer_up(Position { x: 40.0, y: 40.0 }, 1));
        assert!(points[0].view.get_value_untracked().selected);
        assert!(!points[1].view.get_value_untracked().selected);
        assert!(
            points
                .iter()
                .all(|point| !point.view.get_value_untracked().active)
        );
        assert!(state.rectangle.get_value_untracked().is_none());
        assert_eq!(membership_updates.get(), 0);
    }
    fn three_points() -> CanvasState {
        let state = CanvasState::new();
        for (x, y) in [(20.0, 20.0), (60.0, 20.0), (60.0, 60.0)] {
            state.update(|model| model.double_click(Position { x, y }));
        }
        state
    }

    fn select(state: &CanvasState, ids: &[u64]) {
        state.update(|model| model.selected = ids.iter().map(|id| PointID::new(*id)).collect());
    }

    fn segment(id: FigureID, endpoints: [PointID; 2]) -> Box<dyn Figure> {
        Box::new(crate::geometry2::figure::segment::Segment { id, endpoints })
    }

    #[test]
    fn names_update_point_views_without_rebuilding_the_editor_selection() {
        let _lock = SIGNAL_TESTS.lock().unwrap();
        let state = three_points();
        select(&state, &[1]);
        let selection_updates = Rc::new(Cell::new(0));
        let count = selection_updates.clone();
        let _selection = state
            .selection
            .add_subscriber(move |_| count.set(count.get() + 1));
        state.rename_point(PointID::new(1), "Alpha".into());
        assert_eq!(state.name(PointID::new(1)), "Alpha");
        assert_eq!(
            state.points.get_value_untracked()[0]
                .view
                .get_value_untracked()
                .name
                .as_deref(),
            Some("Alpha")
        );
        state.rename_point(PointID::new(1), String::new());
        assert!(state.model.borrow().points[0].name.is_none());
        assert_eq!(state.label(PointID::new(1)), "Point 1");
        assert_eq!(selection_updates.get(), 0);
    }

    #[test]
    fn duplicate_figures_keep_identities_and_pair_rows_survive_reselection() {
        let _lock = SIGNAL_TESTS.lock().unwrap();
        let state = three_points();
        select(&state, &[1, 2]);
        assert!(state.create_figure(segment));
        assert!(state.create_figure(segment));
        assert!(
            state.create_figure(|id, points| Box::new(crate::geometry::figure::line::Line {
                id,
                points
            }))
        );
        assert!(state.create_figure(|id, points| Box::new(
            crate::geometry::figure::circle::Circle {
                id,
                points: [points[1], points[0]]
            }
        )));
        let rows = state.figure_rows.get_value_untracked();
        assert_eq!(rows.len(), 4);
        assert_ne!(rows[0].id, rows[1].id);
        assert_eq!(
            rows[3].details.as_deref(),
            Some("Center: Point 2; through: Point 1")
        );
        select(&state, &[]);
        assert!(state.figure_rows.get_value_untracked().is_empty());
        assert_eq!(state.figures.borrow().len(), 4);
        select(&state, &[1]);
        state.rename_point(PointID::new(2), "B".into());
        select(&state, &[2, 1]);
        let restored = state.figure_rows.get_value_untracked();
        assert_eq!(
            restored.iter().map(|row| row.id).collect::<Vec<_>>(),
            rows.iter().map(|row| row.id).collect::<Vec<_>>()
        );
        assert_eq!(
            restored[3].details.as_deref(),
            Some("Center: B; through: Point 1")
        );
        state.delete_figure(rows[0].id);
        assert_eq!(state.figures.borrow().len(), 3);
        assert!(
            state
                .figures
                .borrow()
                .iter()
                .any(|figure| figure.id() == rows[1].id)
        );
        assert_eq!(state.model.borrow().points.len(), 3);
        assert_eq!(
            state.selection.get_value_untracked(),
            vec![PointID::new(1), PointID::new(2)]
        );
        state.create_figure(segment);
        assert!(state.figures.borrow().last().unwrap().id() > rows[3].id);
    }

    #[test]
    fn moving_shared_point_refreshes_every_dependent_figure_even_when_another_pair_is_shown() {
        let _lock = SIGNAL_TESTS.lock().unwrap();
        let state = three_points();
        for pair in [[1, 2], [2, 3], [1, 3]] {
            select(&state, &pair);
            state.create_figure(segment);
        }
        select(&state, &[1, 2]);
        state.create_figure(|id, points| {
            Box::new(crate::geometry2::figure::line::Line { id, points })
        });
        state.create_figure(|id, points| {
            Box::new(crate::geometry2::figure::circle::Circle { id, points })
        });
        state.create_figure(segment);
        state.set_bounds(CanvasBounds {
            width: 100.0,
            height: 100.0,
        });
        select(&state, &[2, 3]);
        let updates = (0..6).map(|_| Rc::new(Cell::new(0))).collect::<Vec<_>>();
        let consumers = state
            .figure_nodes
            .get_value_untracked()
            .iter()
            .zip(&updates)
            .map(|(figure, count)| {
                let count = count.clone();
                figure
                    .revision
                    .add_subscriber(move |_| count.set(count.get() + 1))
            })
            .collect::<Vec<_>>();
        state.update(|model| {
            model.pointer_down(Position { x: 20.0, y: 20.0 }, 1, false);
        });
        state.update(|model| model.pointer_up(Position { x: 10.0, y: 30.0 }, 1));
        assert_eq!(
            updates.iter().map(|count| count.get()).collect::<Vec<_>>(),
            vec![1, 0, 1, 1, 1, 1]
        );
        assert_eq!(state.figure_rows.get_value_untracked().len(), 1);
        state.set_bounds(CanvasBounds {
            width: 200.0,
            height: 100.0,
        });
        assert_eq!(
            updates.iter().map(|count| count.get()).collect::<Vec<_>>(),
            vec![2, 1, 2, 2, 2, 2]
        );
        drop(consumers);
    }

    #[test]
    fn point_deletion_cascades_through_duplicates_and_keeps_unrelated_figures() {
        let _lock = SIGNAL_TESTS.lock().unwrap();
        let state = three_points();
        select(&state, &[1, 2]);
        state.create_figure(segment);
        state.create_figure(segment);
        state.create_figure(|id, points| {
            Box::new(crate::geometry2::figure::line::Line { id, points })
        });
        state.create_figure(|id, points| {
            Box::new(crate::geometry2::figure::circle::Circle { id, points })
        });
        select(&state, &[1, 3]);
        state.create_figure(segment);
        select(&state, &[2, 3]);
        state.create_figure(segment);
        let survivor = state.figures.borrow().last().unwrap().id();
        select(&state, &[1]);
        state.update(Model::delete_selected);
        assert_eq!(state.figures.borrow().len(), 1);
        assert_eq!(state.figures.borrow()[0].id(), survivor);
        select(&state, &[2, 3]);
        assert_eq!(state.figure_rows.get_value_untracked()[0].id, survivor);
        state.update(|model| model.double_click(Position { x: 60.0, y: 20.0 }));
        assert!(state.figures.borrow().is_empty());
        assert!(state.figure_nodes.get_value_untracked().is_empty());
    }

    #[test]
    fn creating_figures_requires_two_distinct_point_positions() {
        let _lock = SIGNAL_TESTS.lock().unwrap();
        let state = three_points();
        assert!(!state.create_figure(segment));
        select(&state, &[1]);
        assert!(!state.create_figure(segment));
        select(&state, &[1, 2]);
        state.update(|model| model.points[1].position = model.points[0].position);
        assert!(!state.can_create.get_value_untracked());
        assert!(!state.create_figure(segment));
        state.update(|model| model.points[1].position.x += 1.0);
        assert!(state.create_figure(segment));
        select(&state, &[1, 2, 3]);
        assert!(!state.create_figure(segment));
    }
    #[test]
    fn rectangles_share_figure_lifecycle_and_both_point_dependencies() {
        let _lock = SIGNAL_TESTS.lock().unwrap();
        let state = three_points();
        select(&state, &[1, 2]);
        for _ in 0..2 {
            assert!(state.create_figure(|id, points| Box::new(
                crate::geometry::figure::rectangle::Rectangle { id, points }
            )));
        }
        let figures = state.figure_nodes.get_value_untracked();
        assert_ne!(figures[0].id, figures[1].id);
        let before = figures
            .iter()
            .map(|figure| figure.revision.get_value_untracked())
            .collect::<Vec<_>>();
        for id in [PointID::new(1), PointID::new(2)] {
            state.update(|model| {
                model
                    .points
                    .iter_mut()
                    .find(|point| point.id == id)
                    .unwrap()
                    .position
                    .x += 5.0
            });
        }
        for (figure, revision) in figures.iter().zip(before) {
            assert_eq!(figure.revision.get_value_untracked(), revision + 2);
        }
        select(&state, &[]);
        assert!(state.figure_rows.get_value_untracked().is_empty());
        select(&state, &[2, 1]);
        assert_eq!(state.figure_rows.get_value_untracked().len(), 2);
        assert!(
            state
                .figure_rows
                .get_value_untracked()
                .iter()
                .all(|row| row.kind == "Rectangle")
        );
        state.delete_figure(figures[0].id);
        assert_eq!(state.figures.borrow().len(), 1);
        assert_eq!(state.figures.borrow()[0].id(), figures[1].id);
        select(&state, &[1]);
        state.update(Model::delete_selected);
        assert!(state.figures.borrow().is_empty());
    }
    #[test]
    fn derived_generations_recover_during_drag_and_cascade_on_release() {
        use crate::geometry2::computed_point::PointAvailability;
        let _lock = SIGNAL_TESTS.lock().unwrap();
        let state = CanvasState::new();
        for (x, y) in [
            (0., 100.),
            (400., 100.),
            (200., 100.),
            (200., 200.),
            (350., 300.),
            (50., 400.),
        ] {
            state.update(|model| model.double_click(Position { x, y }));
        }
        select(&state, &[1, 2]);
        state.create_figure(|id, points| {
            Box::new(crate::geometry2::figure::line::Line { id, points })
        });
        select(&state, &[3, 4]);
        state.create_figure(|id, points| {
            Box::new(crate::geometry2::figure::circle::Circle { id, points })
        });
        select(&state, &[1, 2, 3]);
        assert_eq!(state.associated_figures.get_value_untracked().len(), 1);
        assert!(state.intersection_previews.get_value_untracked().is_empty());
        select(&state, &[1, 2, 3, 4]);
        let preview = state
            .intersection_previews
            .get_value_untracked()
            .into_iter()
            .find(|p| p.position.x == 100.)
            .unwrap();
        let p = state.materialize(preview.id, false).unwrap();
        assert_eq!(p, PointID::new(7));
        assert_eq!(state.materialize(preview.id, false), Some(p));
        select(&state, &[7, 5]);
        state.create_figure(|id, points| {
            Box::new(crate::geometry2::figure::line::Line { id, points })
        });
        select(&state, &[3, 4]);
        state.create_figure(|id, points| {
            Box::new(crate::geometry2::figure::line::Line { id, points })
        });
        select(&state, &[1, 2, 3, 4, 5, 6, 7]);
        let preview = state
            .intersection_previews
            .get_value_untracked()
            .into_iter()
            .find(|p| {
                p.id.figures.first() == FigureID::default().next().next().next()
                    && p.id.figures.second() == FigureID::default().next().next().next().next()
            })
            .unwrap();
        let q = state.materialize(preview.id, false).unwrap();
        assert_eq!(q, PointID::new(8));
        select(&state, &[8, 6]);
        assert!(state.create_figure(segment));
        // Derived points refuse dragging.
        let position = state
            .model
            .borrow()
            .points
            .iter()
            .find(|v| v.id == p)
            .unwrap()
            .position;
        state.update(|m| {
            m.pointer_down(position, 1, false);
        });
        state.update(|m| m.pointer_up(Position { x: 150., y: 150. }, 1));
        assert_eq!(
            state
                .model
                .borrow()
                .points
                .iter()
                .find(|v| v.id == p)
                .unwrap()
                .position,
            position
        );
        state.update(|m| {
            m.pointer_down(Position { x: 0., y: 100. }, 2, false);
        });
        state.update(|m| m.pointer_move(Position { x: 0., y: 400. }, 2));
        for id in [p, q] {
            assert_eq!(
                state
                    .model
                    .borrow()
                    .points
                    .iter()
                    .find(|v| v.id == id)
                    .unwrap()
                    .availability,
                PointAvailability::Missing
            );
            assert_eq!(
                state.coordinate_signals.borrow()[&id].get_value_untracked(),
                None
            );
        }
        assert_eq!(state.figures.borrow().len(), 5);
        state.update(|m| m.pointer_move(Position { x: 0., y: 100. }, 2));
        assert!(state.pending_invalid_points.borrow().is_empty());
        assert_eq!(state.model.borrow().points.len(), 8);
        state.update(|m| m.pointer_move(Position { x: 0., y: 400. }, 2));
        state.update(|m| m.pointer_up(Position { x: 0., y: 400. }, 2));
        assert_eq!(state.model.borrow().points.len(), 6);
        assert_eq!(
            state
                .figures
                .borrow()
                .iter()
                .map(|f| f.id())
                .collect::<Vec<_>>(),
            vec![
                FigureID::default().next(),
                FigureID::default().next().next(),
                FigureID::default().next().next().next().next()
            ]
        );
        assert!(state.derived_points.borrow().is_empty());
    }
    #[test]
    fn figures_accept_derived_pairs_and_hidden_sources_stay_reactive() {
        let _lock = SIGNAL_TESTS.lock().unwrap();
        let state = CanvasState::new();
        for (x, y) in [(0., 100.), (400., 100.), (200., 100.), (200., 200.)] {
            state.update(|m| m.double_click(Position { x, y }));
        }
        select(&state, &[1, 2]);
        state.create_figure(|id, points| {
            Box::new(crate::geometry2::figure::line::Line { id, points })
        });
        select(&state, &[3, 4]);
        state.create_figure(|id, points| {
            Box::new(crate::geometry2::figure::circle::Circle { id, points })
        });
        let circle = state.figures.borrow()[1].id();
        select(&state, &[1, 2, 3, 4]);
        let previews = state.intersection_previews.get_value_untracked();
        assert_eq!(previews.len(), 2);
        state.click(previews[0].position, false);
        state.materialize(previews[1].id, true).unwrap();
        assert_eq!(state.model.borrow().points.len(), 6);
        for factory in [
            segment as fn(FigureID, [PointID; 2]) -> Box<dyn Figure>,
            |id, points| Box::new(crate::geometry2::figure::line::Line { id, points }),
            |id, points| Box::new(crate::geometry2::figure::circle::Circle { id, points }),
            |id, points| Box::new(crate::geometry2::figure::rectangle::Rectangle { id, points }),
        ] {
            assert!(state.create_figure(factory));
        }
        select(&state, &[]);
        let source = state.coordinate_signals.borrow()[&PointID::new(4)].clone();
        let derived = state.coordinate_signals.borrow()[&PointID::new(5)].clone();
        let before = derived.get_value_untracked().unwrap();
        source.force(Some(Position { x: 200., y: 250. }));
        assert_ne!(derived.get_value_untracked().unwrap(), before);
        // Normal model updates publish sources and refresh every rendered figure.
        state.update(|m| m.points[3].position.y = 250.);
        assert_ne!(state.model.borrow().points[4].position, before);
        assert_eq!(state.figures.borrow().len(), 6);
        state.delete_figure(circle);
        assert_eq!(state.model.borrow().points.len(), 4);
        assert_eq!(state.figures.borrow().len(), 1);
        assert!(
            state
                .coordinate_signals
                .borrow()
                .keys()
                .all(|id| *id < PointID::new(5))
        );
    }
}
