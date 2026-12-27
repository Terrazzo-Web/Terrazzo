use std::cell::Cell;
use std::cell::RefCell;
use std::rc::Rc;

use terrazzo::autoclone;
use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use wasm_bindgen::JsCast as _;
use web_sys::MouseEvent;
use web_sys::PointerEvent;
use web_sys::ResizeObserver;

use super::Diagram;
use super::Figures;
use super::Points;
use super::Position;
use super::Viewport;
use super::style;
use crate::geometry::state::figure::render_figure;
use crate::geometry::state::point::hover_ring;
use crate::geometry::state::point::hover_ring_element;
use crate::geometry::state::selection::PointSelection;
use crate::geometry::state::selection::SelectionDrag;
use crate::geometry::ui::XMLNS_SVG;

#[autoclone]
#[html]
pub(super) fn render(diagram: Rc<Diagram>) -> XElement {
    let viewport_observer = Rc::new(RefCell::new(None::<ViewportObserver>));
    let viewport = diagram.viewport();
    let selection = diagram.selection();
    let suppress_click = Rc::new(Cell::new(false));
    svg(
        xmlns = XMLNS_SVG,
        class = style::DIAGRAM,
        role = "application",
        aria_label = "Geometry canvas",
        tabindex = "0",
        render_figures(diagram.figures.clone()),
        render_points(diagram.points.clone(), selection.clone()),
        hover_ring(selection.hovered_point()),
        selection_overlay(selection.drag(), diagram.points.clone()),
        after_render = move |canvas: &Element| {
            if viewport_observer.borrow().is_none() {
                *viewport_observer.borrow_mut() = ViewportObserver::watch(canvas, viewport.clone());
            }
        },
        pointerdown = move |event: PointerEvent| {
            autoclone!(selection, suppress_click);
            if event.button() != 0 || !event.is_primary() {
                return;
            }
            suppress_click.set(false);
            if let Some(cursor) = canvas_position(&event) {
                if let Some(canvas) = event
                    .current_target()
                    .and_then(|target| target.dyn_into::<Element>().ok())
                {
                    let _ = canvas.set_pointer_capture(event.pointer_id());
                }
                selection.begin_drag(cursor, event.shift_key());
            }
        },
        pointermove = move |event: PointerEvent| {
            autoclone!(diagram, selection);
            if !event.is_primary() {
                return;
            }
            if let Some(cursor) = canvas_position(&event) {
                if selection.drag().get_value_untracked().is_some() {
                    selection.update_drag(cursor);
                } else {
                    selection.update_hover(&diagram.points.get_value_untracked().borrow(), cursor);
                }
            }
        },
        pointerup = move |event: PointerEvent| {
            autoclone!(diagram, selection, suppress_click);
            if event.button() != 0 || !event.is_primary() {
                return;
            }
            if let Some(cursor) = canvas_position(&event) {
                suppress_click.set(
                    selection.finish_drag(&diagram.points.get_value_untracked().borrow(), cursor),
                );
                selection.update_hover(&diagram.points.get_value_untracked().borrow(), cursor);
            }
        },
        pointercancel = move |_| {
            autoclone!(selection, suppress_click);
            selection.cancel_drag();
            selection.clear_hover();
            suppress_click.set(true);
        },
        lostpointercapture = move |_| {
            autoclone!(selection);
            selection.cancel_drag();
        },
        mouseleave = move |_| {
            autoclone!(selection);
            selection.clear_hover();
        },
        click = move |event: MouseEvent| {
            autoclone!(diagram, selection, suppress_click);
            if suppress_click.replace(false) || event.button() != 0 || event.detail() > 1 {
                return;
            }
            event.stop_propagation();
            if let Some(cursor) = canvas_position(&event) {
                selection.click_nearest(
                    &diagram.points.get_value_untracked().borrow(),
                    cursor,
                    event.shift_key(),
                );
            }
        },
        dblclick = move |event: MouseEvent| {
            autoclone!(diagram, selection);
            event.prevent_default();
            event.stop_propagation();
            if let Some(cursor) = canvas_position(&event) {
                diagram.double_click_point(cursor);
                selection.update_hover(&diagram.points.get_value_untracked().borrow(), cursor);
            }
        },
    )
}

/// No viewBox or transform: SVG user units are CSS pixels.
fn canvas_position(event: &MouseEvent) -> Option<Position> {
    let canvas = event.current_target()?.dyn_into::<Element>().ok()?;
    let bounds = canvas.get_bounding_client_rect();
    Some(Position {
        x: f64::from(event.client_x()) - bounds.left(),
        y: f64::from(event.client_y()) - bounds.top(),
    })
}

#[template(tag = g)]
#[html]
fn render_figures(#[signal] figures: Rc<RefCell<Figures>>) -> XElement {
    tag(
        xmlns = XMLNS_SVG,
        figures
            .borrow()
            .iter()
            .map(|(id, figure)| render_figure(*id, figure.clone()))
            .collect::<Vec<_>>()..,
    )
}

#[template(tag = g)]
#[html]
fn render_points(#[signal] points: Rc<RefCell<Points>>, selection: Rc<PointSelection>) -> XElement {
    let points = points.borrow();
    // Native points stay visible when an intersection shares their coordinates.
    let intersection_points = points.values().filter(|point| point.intersection.is_some());
    let native_points = points.values().filter(|point| point.intersection.is_none());
    tag(
        xmlns = XMLNS_SVG,
        intersection_points
            .chain(native_points)
            .map(|point| point.render(selection.clone()))
            .collect::<Vec<_>>()..,
    )
}

#[template(tag = g)]
#[html]
fn selection_overlay(
    #[signal] drag: Option<SelectionDrag>,
    #[signal] points: Rc<RefCell<Points>>,
) -> XElement {
    let Some(drag) = drag.filter(|drag| drag.active) else {
        return tag(xmlns = XMLNS_SVG);
    };
    tag(
        xmlns = XMLNS_SVG,
        class = style::SELECTION_OVERLAY,
        rect(
            xmlns = XMLNS_SVG,
            class = style::SELECTION_RECTANGLE,
            x = f64::min(drag.start.x, drag.current.x).to_string(),
            y = f64::min(drag.start.y, drag.current.y).to_string(),
            width = (drag.current.x - drag.start.x).abs().to_string(),
            height = (drag.current.y - drag.start.y).abs().to_string(),
        ),
        drag.enclosed_points(&points.borrow())
            .into_iter()
            .map(hover_ring_element)
            .collect::<Vec<_>>()..,
    )
}

/// Disconnects on unmount, keeping its callback alive while the SVG is mounted.
struct ViewportObserver {
    observer: ResizeObserver,
    _callback: Closure<dyn FnMut()>,
}

impl ViewportObserver {
    fn watch(canvas: &Element, viewport: XSignal<Viewport>) -> Option<Self> {
        let canvas_to_measure = canvas.clone();
        let measure = move || {
            let bounds = canvas_to_measure.get_bounding_client_rect();
            let measured = Viewport {
                width: bounds.width(),
                height: bounds.height(),
            };
            viewport.update(|current| (*current != measured).then_some(measured));
        };
        measure();
        let callback = Closure::<dyn FnMut()>::new(measure);
        let observer = ResizeObserver::new(callback.as_ref().unchecked_ref()).ok()?;
        observer.observe(canvas);
        Some(Self {
            observer,
            _callback: callback,
        })
    }
}

impl Drop for ViewportObserver {
    fn drop(&mut self) {
        self.observer.disconnect();
    }
}
