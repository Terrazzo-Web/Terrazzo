use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use terrazzo::autoclone;
use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo_css::import_style;
use wasm_bindgen::JsCast as _;
use web_sys::Element;
use web_sys::MouseEvent;
use web_sys::PointerEvent;

use super::model::Model;
use super::model::Position;

use crate::frontend::menu::menu;
use crate::frontend::remotes::Remote;
use crate::frontend::remotes_ui::show_remote;
use crate::tiles::signals::TilePtr;

import_style!(style, "geometry.scss");

#[html]
pub fn geometry(tile: TilePtr) -> XElement {
    div(
        class = style::GEOMETRY,
        div(
            class = style::HEADER,
            menu(tile.clone()),
            show_remote(tile.remote.clone()),
        ),
        geometry_canvas(tile.remote.clone()),
    )
}

#[autoclone]
#[template(tag = svg)]
#[html]
fn geometry_canvas(#[signal] remote: Remote) -> XElement {
    wasm_bindgen_futures::spawn_local(async move {
        if let Err(error) = super::api::get_geometry(remote).await {
            diagnostics::warn!(%error, "Failed to load geometry");
        }
    });
    let state = Rc::new(CanvasState::new());
    tag(
        xmlns = "http://www.w3.org/2000/svg",
        class = style::CANVAS,
        role = "application",
        aria_label = "Geometry canvas",
        point_nodes(state.points.clone()),
        pointermove = move |event: PointerEvent| {
            autoclone!(state);
            if let Some((_, cursor)) = coordinates(&event) {
                state.update(|model| model.pointer_move(cursor, event.pointer_id()));
            }
        },
        pointerdown = move |event: PointerEvent| {
            autoclone!(state);
            if event.button() != 0 || !event.is_primary() {
                return;
            }
            if let Some((element, cursor)) = coordinates(&event) {
                let mut capture = false;
                state.update(|model| capture = model.pointer_down(cursor, event.pointer_id()));
                if capture {
                    let _ = element.set_pointer_capture(event.pointer_id());
                }
            }
        },
        pointerup = move |event: PointerEvent| {
            autoclone!(state);
            if event.button() != 0 {
                return;
            }
            if let Some((element, cursor)) = coordinates(&event) {
                state.update(|model| model.pointer_up(cursor, event.pointer_id()));
                let _ = element.release_pointer_capture(event.pointer_id());
            }
        },
        pointercancel = move |event: PointerEvent| {
            autoclone!(state);
            state.update(|model| model.pointer_cancel(event.pointer_id()));
        },
        lostpointercapture = move |event: PointerEvent| {
            autoclone!(state);
            state.update(|model| model.pointer_cancel(event.pointer_id()));
        },
        pointerleave = move |_event: PointerEvent| {
            autoclone!(state);
            state.update(Model::pointer_leave);
        },
        click = move |event: MouseEvent| {
            autoclone!(state);
            event.stop_propagation();
            if let Some((_, cursor)) = coordinates(&event) {
                state.update(|model| model.click(cursor, event.shift_key()));
            }
        },
        dblclick = move |event: MouseEvent| {
            autoclone!(state);
            event.prevent_default();
            event.stop_propagation();
            if let Some((_, cursor)) = coordinates(&event) {
                state.update(|model| model.double_click(cursor));
            }
        },
    )
}

// TODO: move PointView, PointSignals, CanvasState to their own terminal/src/geometry/ui/point_view.rs terminal/src/geometry/ui/point_signal.rs terminal/src/geometry/ui/canvas_state.rs. Create a type for the PointSignal that has named fields for the u64 and the XSignal<PointView> and a dedicated type for the struct PointID(u64); Do not make the PointID.0 field pub, implement methods on PointID as a zero-cost abstraction.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PointView {
    position: Position,
    selected: bool,
    radius: f64,
}

type PointSignals = Vec<(u64, XSignal<PointView>)>;

struct CanvasState {
    model: RefCell<Model>,
    views: RefCell<BTreeMap<u64, XSignal<PointView>>>,
    points: XSignal<PointSignals>,
}

impl CanvasState {
    fn new() -> Self {
        Self {
            model: RefCell::new(Model::default()),
            views: RefCell::new(BTreeMap::new()),
            points: XSignal::new("geometry-points", Vec::new()),
        }
    }

    fn update(&self, action: impl FnOnce(&mut Model)) {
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
        // Compute the hover radius only for the winning point.
        let hovered = model
            .cursor
            .and_then(|cursor| model.nearest(cursor))
            .map(|point| (point.id, model.radius(point)));
        for point in &model.points {
            let view = PointView {
                position: point.position,
                selected: model.selected.contains(&point.id),
                radius: hovered
                    .filter(|(id, _)| *id == point.id)
                    .map_or(0.5, |(_, radius)| radius),
            };
            let signal = views
                .entry(point.id)
                .or_insert_with(|| XSignal::new("geometry-point", view));
            signal.update(|old| (*old != view).then_some(view));
        }
        if membership_changed {
            self.points.force(
                views
                    .iter()
                    .map(|(id, view)| (*id, view.clone()))
                    .collect::<Vec<_>>(),
            );
        }
    }
}

fn coordinates(event: &MouseEvent) -> Option<(Element, Position)> {
    let element = event.current_target()?.dyn_into::<Element>().ok()?;
    // No viewBox or transform: SVG user units are screen CSS pixels.
    let rect = element.get_bounding_client_rect();
    let cursor = Position {
        x: f64::from(event.client_x()) - rect.left(),
        y: f64::from(event.client_y()) - rect.top(),
    };
    Some((element, cursor))
}

#[template(tag = g)]
#[html]
fn point_nodes(#[signal] points: PointSignals) -> XElement {
    let nodes = points
        .iter()
        .map(|(id, view)| point_node(*id, view.clone()))
        .collect::<Vec<_>>();
    tag(xmlns = "http://www.w3.org/2000/svg", nodes..)
}

#[template(tag = g, key = format!("point-{id}"))]
#[html]
fn point_node(id: u64, #[signal] view: PointView) -> XElement {
    let _ = id;
    tag(
        xmlns = "http://www.w3.org/2000/svg",
        class = style::POINT,
        class = view.selected.then_some(style::SELECTED),
        if view.selected {
            Some(circle(
                xmlns = "http://www.w3.org/2000/svg",
                class = style::SELECTION_RING,
                cx = view.position.x.to_string(),
                cy = view.position.y.to_string(),
                r = "6",
            ))
        } else {
            None
        }..,
        circle(
            xmlns = "http://www.w3.org/2000/svg",
            class = style::POINT_DOT,
            cx = view.position.x.to_string(),
            cy = view.position.y.to_string(),
            r = view.radius.to_string(),
        ),
    )
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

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
            .1
            .add_subscriber(move |_| count.set(count.get() + 1));
        let count = second_updates.clone();
        let _second = points[1]
            .1
            .add_subscriber(move |_| count.set(count.get() + 1));

        state.update(|model| model.pointer_move(Position { x: 24.0, y: 20.0 }, 1));
        assert_eq!((first_updates.get(), second_updates.get()), (1, 1));
        state.update(|model| model.pointer_move(Position { x: 25.0, y: 20.0 }, 1));
        assert_eq!((first_updates.get(), second_updates.get()), (2, 1));
        state.update(|model| {
            model.pointer_down(Position { x: 25.0, y: 20.0 }, 1);
        });
        state.update(|model| model.pointer_up(Position { x: 45.0, y: 40.0 }, 1));
        assert_eq!(
            points[0].1.get_value_untracked().position,
            Position { x: 40.0, y: 40.0 }
        );
        assert_eq!(second_updates.get(), 1);
        assert_eq!(membership_updates.get(), 2);

        // The first click after a drag is suppressed, then selection updates only its point.
        state.update(|model| model.click(Position { x: 60.0, y: 20.0 }, false));
        state.update(|model| model.click(Position { x: 60.0, y: 20.0 }, false));
        assert!(points[1].1.get_value_untracked().selected);
        assert_eq!(second_updates.get(), 2);
        assert_eq!(membership_updates.get(), 2);

        state.update(|model| model.double_click(Position { x: 60.0, y: 20.0 }));
        assert_eq!(membership_updates.get(), 3);
        assert_eq!(state.points.get_value_untracked().len(), 1);
    }
}
