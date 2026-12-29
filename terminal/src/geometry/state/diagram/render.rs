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
use crate::geometry::state::figure::FigureID;
use crate::geometry::state::figure::render_figure;
use crate::geometry::state::point::PointID;
use crate::geometry::state::point::hover_ring;
use crate::geometry::state::point::hover_ring_element;
use crate::geometry::state::selection::PointSelection;
use crate::geometry::state::selection::SelectionDrag;
use crate::geometry::state::selection::nearest_point;
use crate::geometry::ui::XMLNS_SVG;

#[autoclone]
#[html]
pub(super) fn render(diagram: Rc<Diagram>) -> XElement {
    let viewport_observer = Rc::new(RefCell::new(None::<ViewportObserver>));
    let viewport = diagram.viewport();
    let selection = diagram.selection();
    let suppress_click = Rc::new(Cell::new(false));
    let point_drag = Rc::new(RefCell::new(None::<PointDrag>));
    svg(
        xmlns = XMLNS_SVG,
        class = style::DIAGRAM,
        role = "application",
        aria_label = "Geometry canvas",
        tabindex = "0",
        render_figures(diagram.figures.clone(), diagram.hovered_figure.clone()),
        render_points(diagram.points.clone(), selection.clone()),
        hover_ring(selection.hovered_point()),
        selection_overlay(selection.drag(), diagram.points.clone()),
        after_render = move |canvas: &Element| {
            if viewport_observer.borrow().is_none() {
                *viewport_observer.borrow_mut() = ViewportObserver::watch(canvas, viewport.clone());
            }
        },
        pointerdown = move |event: PointerEvent| {
            autoclone!(diagram, selection, suppress_click, point_drag);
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
                let nearest = nearest_point(&diagram.points.get_value_untracked().borrow(), cursor);
                *point_drag.borrow_mut() =
                    nearest
                        .filter(|point| !point.is_intersection)
                        .map(|point| PointDrag {
                            point_id: point.id,
                            pointer_start: cursor,
                            point_start: point.position,
                            active: false,
                        });
                selection.cancel_drag();
                if point_drag.borrow().is_none() {
                    selection.begin_drag(cursor, event.shift_key());
                }
            }
        },
        pointermove = move |event: PointerEvent| {
            autoclone!(diagram, selection, point_drag);
            if !event.is_primary() {
                return;
            }
            if let Some(cursor) = canvas_position(&event) {
                if point_drag.borrow().is_some() {
                    let movement = point_drag
                        .borrow_mut()
                        .as_mut()
                        .and_then(|drag| drag.update(cursor));
                    if let Some((point_id, position)) = movement {
                        diagram.move_point(point_id, position);
                    }
                    selection.update_hover(&diagram.points.get_value_untracked().borrow(), cursor);
                } else if selection.drag().get_value_untracked().is_some() {
                    selection.update_drag(cursor);
                } else {
                    selection.update_hover(&diagram.points.get_value_untracked().borrow(), cursor);
                }
            }
        },
        pointerup = move |event: PointerEvent| {
            autoclone!(diagram, selection, suppress_click, point_drag);
            if event.button() != 0 || !event.is_primary() {
                return;
            }
            if let Some(cursor) = canvas_position(&event) {
                let finished_point_drag = point_drag.borrow_mut().take();
                if let Some(mut drag) = finished_point_drag {
                    if let Some((point_id, position)) = drag.update(cursor) {
                        diagram.move_point(point_id, position);
                    }
                    suppress_click.set(drag.active);
                } else {
                    suppress_click.set(
                        selection
                            .finish_drag(&diagram.points.get_value_untracked().borrow(), cursor),
                    );
                }
                selection.update_hover(&diagram.points.get_value_untracked().borrow(), cursor);
            }
        },
        pointercancel = move |_| {
            autoclone!(selection, suppress_click, point_drag);
            point_drag.borrow_mut().take();
            selection.cancel_drag();
            selection.clear_hover();
            suppress_click.set(true);
        },
        lostpointercapture = move |_| {
            autoclone!(selection, point_drag);
            point_drag.borrow_mut().take();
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

/// Keep the initial cursor offset so grabbing a point's hit disk does not snap
/// its center to the cursor. An ordinary click must not move the point at all.
struct PointDrag {
    point_id: PointID,
    pointer_start: Position,
    point_start: Position,
    active: bool,
}

impl PointDrag {
    fn update(&mut self, cursor: Position) -> Option<(PointID, Position)> {
        let delta = Position {
            x: cursor.x - self.pointer_start.x,
            y: cursor.y - self.pointer_start.y,
        };
        self.active |= f64::hypot(delta.x, delta.y) >= 3.0;
        self.active.then_some((
            self.point_id,
            Position {
                x: self.point_start.x + delta.x,
                y: self.point_start.y + delta.y,
            },
        ))
    }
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
fn render_figures(
    #[signal] figures: Rc<RefCell<Figures>>,
    hovered: XSignal<Option<FigureID>>,
) -> XElement {
    tag(
        xmlns = XMLNS_SVG,
        figures
            .borrow()
            .iter()
            .map(|(id, figure)| render_figure(*id, figure.clone(), hovered.clone()))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn point_drag_preserves_cursor_offset_and_ignores_click_jitter() {
        let point_id = PointID::new();
        let mut drag = PointDrag {
            point_id,
            pointer_start: Position { x: 20.0, y: 30.0 },
            point_start: Position { x: 10.0, y: 10.0 },
            active: false,
        };
        assert!(drag.update(Position { x: 21.0, y: 31.0 }).is_none());
        assert!(!drag.active);
        assert_eq!(
            drag.update(Position { x: 25.0, y: 35.0 }),
            Some((point_id, Position { x: 15.0, y: 15.0 }))
        );
        assert!(drag.active);
        assert_eq!(
            drag.update(Position { x: 20.0, y: 30.0 }),
            Some((point_id, Position { x: 10.0, y: 10.0 }))
        );
    }
}
