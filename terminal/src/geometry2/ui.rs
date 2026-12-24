use std::cell::RefCell;
use std::rc::Rc;

use terrazzo::autoclone;
use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo_css::import_style;
use wasm_bindgen::JsCast as _;
use web_sys::Element;
use web_sys::KeyboardEvent;
use web_sys::MouseEvent;
use web_sys::PointerEvent;
use web_sys::SvgElement;

use self::actions::actions_panel;
use self::canvas_state::CanvasState;
use self::figure_view::FigureSignal;
use self::intersections::intersection_nodes;
use self::point_signal::PointSignals;
use self::point_view::PointView;
use self::selection_rectangle::selection_rectangle;
use self::viewport::Viewport;
use super::computed_point::PointAvailability;
use super::computed_point::PointSource;
use super::figure::figure_id::FigureID;
use super::model::Model;
use super::model::Position;
use super::point_id::PointID;

mod actions;
mod canvas_state;
mod figure_view;
mod intersection_signal;
mod intersections;
mod point_signal;
mod point_view;
mod selection_rectangle;
mod viewport;

use crate::frontend::menu::menu;
use crate::frontend::mousemove::MousemoveManager;
use crate::frontend::mousemove::Position as ResizePosition;
use crate::frontend::remotes::Remote;
use crate::frontend::remotes_ui::show_remote;
use crate::frontend::resize_bar::ResizeBarProperties;
use crate::frontend::resize_bar::resize_bar_horz;
use crate::tiles::signals::TilePtr;

import_style!(pub(super) style, "geometry.scss");

#[html]
pub fn geometry(tile: TilePtr) -> XElement {
    div(
        class = style::GEOMETRY,
        div(
            class = style::HEADER,
            menu(tile.clone()),
            show_remote(tile.remote.clone()),
        ),
        geometry_workspace(tile.remote.clone()),
    )
}

#[template(tag = div)]
#[html]
fn geometry_workspace(#[signal] remote: Remote) -> XElement {
    wasm_bindgen_futures::spawn_local(async move {
        if let Err(error) = geometry2::api::get_geometry(remote).await {
            diagnostics::warn!(%error, "Failed to load geometry");
        }
    });
    let state = Rc::new(CanvasState::new());
    let resize = MousemoveManager::new();
    tag(
        class = style::WORKSPACE,
        div(
            class = style::CANVAS_CONTAINER,
            geometry_canvas(state.clone()),
        ),
        div(
            class = style::DIVIDER,
            role = "separator",
            aria_label = "Resize actions pane",
            aria_orientation = "vertical",
            resize_bar_horz(resize.clone(), ResizeBarProperties::default()),
        ),
        aside(
            class = style::ACTIONS,
            aria_label = "Geometry actions",
            style::width %= pane_width(resize.delta.clone()),
            actions_panel(state.clone(), state.selection.clone()),
        ),
    )
}

#[template(wrap = true)]
fn pane_width(#[signal] delta: Option<ResizePosition>) -> XAttributeValue {
    format!("{}px", (280 - delta.unwrap_or_default().x).max(100))
}

#[autoclone]
#[html]
fn geometry_canvas(state: Rc<CanvasState>) -> XElement {
    let viewport = Rc::new(RefCell::new(None::<Viewport>));
    svg(
        xmlns = "http://www.w3.org/2000/svg",
        class = style::CANVAS,
        role = "application",
        aria_label = "Geometry canvas",
        tabindex = "0",
        figure_nodes(state.clone(), state.figure_nodes.clone()),
        selection_rectangle(state.rectangle.clone()),
        intersection_nodes(state.intersection_previews.clone()),
        point_nodes(state.points.clone()),
        after_render = move |element| {
            autoclone!(viewport, state);
            if viewport.borrow().is_none() {
                let observer = Viewport::watch(element, state.clone());
                *viewport.borrow_mut() = observer;
            }
        },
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
                if let Some(canvas) = element.dyn_ref::<SvgElement>() {
                    let _ = canvas.focus();
                }
                let mut capture = false;
                state.update(|model| {
                    capture = model.pointer_down(cursor, event.pointer_id(), event.shift_key())
                });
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
        keydown = move |event: KeyboardEvent| {
            autoclone!(state);
            if !event.is_composing()
                && !event.ctrl_key()
                && !event.meta_key()
                && !event.alt_key()
                && matches!(event.key().as_str(), "Delete" | "Backspace")
            {
                event.prevent_default();
                event.stop_propagation();
                state.update(Model::delete_selected);
            }
        },
        click = move |event: MouseEvent| {
            autoclone!(state);
            event.stop_propagation();
            if let Some((_, cursor)) = coordinates(&event) {
                state.click(cursor, event.shift_key());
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
        .map(|point| point_node(point.id, point.view.clone()))
        .collect::<Vec<_>>();
    tag(xmlns = "http://www.w3.org/2000/svg", nodes..)
}

#[template(tag = g, key = format!("point-{id}"))]
#[html]
fn point_node(id: PointID, #[signal] view: PointView) -> XElement {
    let _ = id;
    tag(
        xmlns = "http://www.w3.org/2000/svg",
        class = style::POINT,
        class = matches!(view.source, PointSource::Intersection(_)).then_some(style::DERIVED),
        class = (view.availability == PointAvailability::Missing).then_some(style::MISSING),
        class = view.selected.then_some(style::SELECTED),
        class = view.active.then_some(style::ACTIVE),
        if view.active {
            Some(circle(
                xmlns = "http://www.w3.org/2000/svg",
                class = style::ACTIVE_RING,
                cx = view.position.x.to_string(),
                cy = view.position.y.to_string(),
                r = "4",
            ))
        } else {
            None
        }..,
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
        if view.selected || view.active {
            view.name.as_ref().map(|name| {
                text(
                    xmlns = "http://www.w3.org/2000/svg",
                    key = "point-label",
                    class = style::POINT_LABEL,
                    x = view.position.x.to_string(),
                    y = (view.position.y + 10.0).to_string(),
                    text_anchor = "middle",
                    dominant_baseline = "hanging",
                    "{name}",
                )
            })
        } else {
            None
        }..,
    )
}

#[template(tag = g)]
#[html]
fn figure_nodes(state: Rc<CanvasState>, #[signal] figures: Vec<FigureSignal>) -> XElement {
    let nodes = figures
        .iter()
        .map(|figure| figure_node(state.clone(), figure.id, figure.revision.clone()))
        .collect::<Vec<_>>();
    tag(xmlns = "http://www.w3.org/2000/svg", nodes..)
}

#[template(tag = g, key = format!("figure-{id}"))]
#[html]
fn figure_node(state: Rc<CanvasState>, id: FigureID, #[signal] revision: u64) -> XElement {
    let _ = revision;
    tag(
        xmlns = "http://www.w3.org/2000/svg",
        data_figure_id = id.to_string(),
        state.draw_figure(id)..,
    )
}
