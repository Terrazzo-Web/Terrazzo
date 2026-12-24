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

use crate::frontend::remotes::Remote;
use crate::tiles::signals::TilePtr;

import_style!(style, "geometry.scss");

#[html]
pub fn geometry(tile: TilePtr) -> XElement {
    div(
        class = style::GEOMETRY,
        div(
            class = style::HEADER,
            crate::frontend::menu::menu(tile.clone()),
            crate::frontend::remotes_ui::show_remote(tile.remote.clone()),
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
    let model = XSignal::new("geometry-points", Model::default());
    tag(
        xmlns = "http://www.w3.org/2000/svg",
        class = style::CANVAS,
        role = "application",
        aria_label = "Geometry canvas",
        point_nodes(model.clone()),
        pointermove = move |event: PointerEvent| {
            autoclone!(model);
            if let Some((_, cursor)) = coordinates(&event) {
                update(&model, |model| {
                    model.pointer_move(cursor, event.pointer_id())
                });
            }
        },
        pointerdown = move |event: PointerEvent| {
            autoclone!(model);
            if event.button() != 0 || !event.is_primary() {
                return;
            }
            if let Some((element, cursor)) = coordinates(&event) {
                let mut capture = false;
                update(&model, |model| {
                    capture = model.pointer_down(cursor, event.pointer_id())
                });
                if capture {
                    let _ = element.set_pointer_capture(event.pointer_id());
                }
            }
        },
        pointerup = move |event: PointerEvent| {
            autoclone!(model);
            if event.button() != 0 {
                return;
            }
            if let Some((element, cursor)) = coordinates(&event) {
                update(&model, |model| model.pointer_up(cursor, event.pointer_id()));
                let _ = element.release_pointer_capture(event.pointer_id());
            }
        },
        pointercancel = move |event: PointerEvent| {
            autoclone!(model);
            update(&model, |model| model.pointer_cancel(event.pointer_id()));
        },
        lostpointercapture = move |event: PointerEvent| {
            autoclone!(model);
            update(&model, |model| model.pointer_cancel(event.pointer_id()));
        },
        pointerleave = move |_event: PointerEvent| {
            autoclone!(model);
            update(&model, Model::pointer_leave);
        },
        click = move |event: MouseEvent| {
            autoclone!(model);
            event.stop_propagation();
            if let Some((_, cursor)) = coordinates(&event) {
                update(&model, |model| model.click(cursor, event.shift_key()));
            }
        },
        dblclick = move |event: MouseEvent| {
            autoclone!(model);
            event.prevent_default();
            event.stop_propagation();
            if let Some((_, cursor)) = coordinates(&event) {
                update(&model, |model| model.double_click(cursor));
            }
        },
    )
}

fn update(model: &XSignal<Model>, action: impl FnOnce(&mut Model)) {
    model.update(|old| {
        let mut model = old.clone();
        action(&mut model);
        (model != *old).then_some(model)
    });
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
fn point_nodes(#[signal] model: Model) -> XElement {
    let nodes = model
        .points
        .iter()
        .map(|point| {
            let selected = model.selected.contains(&point.id);
            let color = if selected { "#2563eb" } else { "currentColor" };
            g(
                xmlns = "http://www.w3.org/2000/svg",
                key = format!("point-{}", point.id),
                class = if selected {
                    "geometry-point selected"
                } else {
                    "geometry-point"
                },
                if selected {
                    Some(circle(
                        xmlns = "http://www.w3.org/2000/svg",
                        class = "selection-ring",
                        cx = point.position.x.to_string(),
                        cy = point.position.y.to_string(),
                        r = "6",
                        fill = "none",
                        stroke = color,
                        stroke_width = "1.5",
                    ))
                } else {
                    None
                }..,
                circle(
                    xmlns = "http://www.w3.org/2000/svg",
                    class = "point-dot",
                    cx = point.position.x.to_string(),
                    cy = point.position.y.to_string(),
                    r = model.radius(point).to_string(),
                    fill = color,
                ),
            )
        })
        .collect::<Vec<_>>();
    tag(xmlns = "http://www.w3.org/2000/svg", nodes..)
}
