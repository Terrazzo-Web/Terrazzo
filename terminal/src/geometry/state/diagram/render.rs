use std::cell::RefCell;
use std::rc::Rc;

use terrazzo::autoclone;
use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use wasm_bindgen::JsCast as _;
use web_sys::MouseEvent;
use web_sys::ResizeObserver;

use super::Diagram;
use super::Figures;
use super::Points;
use super::Position;
use super::Viewport;
use super::style;
use crate::geometry::state::figure::render_figure;
use crate::geometry::state::point::PointID;
use crate::geometry::state::point::hover_ring;
use crate::geometry::ui::XMLNS_SVG;

#[autoclone]
#[html]
pub(super) fn render(diagram: Rc<Diagram>) -> XElement {
    let viewport_observer = Rc::new(RefCell::new(None::<ViewportObserver>));
    let viewport = diagram.viewport();
    let selection = diagram.selection();
    svg(
        xmlns = XMLNS_SVG,
        class = style::DIAGRAM,
        role = "application",
        aria_label = "Geometry canvas",
        tabindex = "0",
        render_figures(diagram.figures.clone()),
        render_points(diagram.points.clone(), selection.selected_points()),
        hover_ring(selection.hovered_point()),
        after_render = move |canvas: &Element| {
            if viewport_observer.borrow().is_none() {
                *viewport_observer.borrow_mut() = ViewportObserver::watch(canvas, viewport.clone());
            }
        },
        mousemove = move |event: MouseEvent| {
            autoclone!(diagram, selection);
            if let Some(cursor) = canvas_position(&event) {
                selection.update_hover(&diagram.points.get_value_untracked().borrow(), cursor);
            }
        },
        mouseleave = move |_| {
            autoclone!(selection);
            selection.clear_hover();
        },
        click = move |event: MouseEvent| {
            autoclone!(diagram, selection);
            if event.button() != 0 || event.detail() > 1 {
                return;
            }
            event.stop_propagation();
            if let Some(cursor) = canvas_position(&event) {
                selection.toggle_nearest(&diagram.points.get_value_untracked().borrow(), cursor);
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
fn render_points(
    #[signal] points: Rc<RefCell<Points>>,
    selected_points: XSignal<Vec<PointID>>,
) -> XElement {
    let points = points.borrow();
    // Native points stay visible when an intersection shares their coordinates.
    let intersection_points = points.values().filter(|point| point.intersection.is_some());
    let native_points = points.values().filter(|point| point.intersection.is_none());
    tag(
        xmlns = XMLNS_SVG,
        intersection_points
            .chain(native_points)
            .map(|point| point.render(selected_points.clone()))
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
