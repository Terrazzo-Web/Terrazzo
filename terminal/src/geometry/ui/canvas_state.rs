use std::cell::Cell;
use std::cell::RefCell;
use std::collections::BTreeMap;

use terrazzo::prelude::*;

use super::super::figure::Figure;
use super::super::figure::figure_id::FigureID;
use super::super::model::Model;
use super::super::point_id::PointID;
use super::super::selection_rectangle::SelectionRectangle;
use super::point_signal::PointSignal;
use super::point_signal::PointSignals;
use super::point_view::PointView;

pub(super) struct CanvasState {
    model: RefCell<Model>,
    /// All figure instances, in creation/drawing order, independent of selection.
    /// Multiple instances may reference the same points and completely overlap.
    figures: RefCell<Vec<Box<dyn Figure>>>,
    /// Last allocated figure identity; allocation behavior is deferred.
    next_figure_id: Cell<FigureID>,
    views: RefCell<BTreeMap<PointID, XSignal<PointView>>>,
    pub(super) points: XSignal<PointSignals>,
    pub(super) rectangle: XSignal<Option<SelectionRectangle>>,
}

impl CanvasState {
    pub(super) fn new() -> Self {
        Self {
            model: RefCell::new(Model::default()),
            figures: RefCell::new(Vec::new()),
            next_figure_id: Cell::new(FigureID::default()),
            views: RefCell::new(BTreeMap::new()),
            points: XSignal::new("geometry-points", Vec::new()),
            rectangle: XSignal::new("geometry-selection-rectangle", None),
        }
    }

    pub(super) fn update(&self, action: impl FnOnce(&mut Model)) {
        let _batch = Batch::use_batch("geometry-points");
        let mut model = self.model.borrow_mut();
        action(&mut model);
        let mut views = self.views.borrow_mut();
        // Creation and deletion are the only operations that change membership.
        let membership_changed = model.points.len() != views.len();
        if membership_changed {
            views.retain(|id, _| {
                model
                    .points
                    .binary_search_by_key(id, |point| point.id)
                    .is_ok()
            });
        }
        let rectangle = model.selection_rectangle();
        self.rectangle
            .update(|old| (*old != rectangle).then_some(rectangle));
        // Rectangle previews use active rings instead of cursor hover.
        let hovered = model
            .cursor
            .filter(|_| rectangle.is_none())
            .and_then(|cursor| model.nearest(cursor))
            .map(|point| (point.id, model.radius(point)));
        for point in &model.points {
            let view = PointView {
                position: point.position,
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
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::super::super::model::Position;

    use super::*;

    #[test]
    fn membership_and_individual_point_notifications_are_independent() {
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
}
