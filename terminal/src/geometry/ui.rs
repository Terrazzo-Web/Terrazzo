use std::rc::Rc;

use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo_css::import_style;

use crate::frontend::menu::menu;
use crate::frontend::mousemove::MousemoveManager;
use crate::frontend::mousemove::Position as ResizePosition;
use crate::frontend::remotes::Remote;
use crate::frontend::remotes_ui::show_remote;
use crate::frontend::resize_bar::ResizeBarProperties;
use crate::frontend::resize_bar::resize_bar_horz;
use crate::tiles::signals::TilePtr;

import_style!(pub(super) style, "geometry.scss");

mod actions;
mod canvas;

pub const XMLNS_SVG: &str = "http://www.w3.org/2000/svg";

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
        if let Err(error) = super::api::get_geometry(remote).await {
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

// fn coordinates(event: &MouseEvent) -> Option<(Element, Position)> {
//     let element = event.current_target()?.dyn_into::<Element>().ok()?;
//     // No viewBox or transform: SVG user units are screen CSS pixels.
//     let rect = element.get_bounding_client_rect();
//     let cursor = Position {
//         x: f64::from(event.client_x()) - rect.left(),
//         y: f64::from(event.client_y()) - rect.top(),
//     };
//     Some((element, cursor))
// }

// #[template(tag = g)]
// #[html]
// fn point_nodes(#[signal] points: PointSignals) -> XElement {
//     let nodes = points
//         .iter()
//         .map(|point| point_node(point.id, point.view.clone()))
//         .collect::<Vec<_>>();
//     tag(xmlns = XMLNS_SVG, nodes..)
// }

// #[template(tag = g, key = format!("point-{id}"))]
// #[html]
// fn point_node(id: PointID, #[signal] view: PointView) -> XElement {
//     let _ = id;
//     tag(
//         xmlns = XMLNS_SVG,
//         class = style::POINT,
//         class = matches!(view.source, PointSource::Intersection(_)).then_some(style::DERIVED),
//         class = (view.availability == PointAvailability::Missing).then_some(style::MISSING),
//         class = view.selected.then_some(style::SELECTED),
//         class = view.active.then_some(style::ACTIVE),
//         if view.active {
//             Some(circle(
//                 xmlns = XMLNS_SVG,
//                 class = style::ACTIVE_RING,
//                 cx = view.position.x.to_string(),
//                 cy = view.position.y.to_string(),
//                 r = "4",
//             ))
//         } else {
//             None
//         }..,
//         if view.selected {
//             Some(circle(
//                 xmlns = XMLNS_SVG,
//                 class = style::SELECTION_RING,
//                 cx = view.position.x.to_string(),
//                 cy = view.position.y.to_string(),
//                 r = "6",
//             ))
//         } else {
//             None
//         }..,
//         circle(
//             xmlns = XMLNS_SVG,
//             class = style::POINT_DOT,
//             cx = view.position.x.to_string(),
//             cy = view.position.y.to_string(),
//             r = view.radius.to_string(),
//         ),
//         if view.selected || view.active {
//             view.name.as_ref().map(|name| {
//                 text(
//                     xmlns = XMLNS_SVG,
//                     key = "point-label",
//                     class = style::POINT_LABEL,
//                     x = view.position.x.to_string(),
//                     y = (view.position.y + 10.0).to_string(),
//                     text_anchor = "middle",
//                     dominant_baseline = "hanging",
//                     "{name}",
//                 )
//             })
//         } else {
//             None
//         }..,
//     )
// }

// #[template(tag = g)]
// #[html]
// fn figure_nodes(state: Rc<CanvasState>, #[signal] figures: Vec<FigureSignal>) -> XElement {
//     let nodes = figures
//         .iter()
//         .map(|figure| figure_node(state.clone(), figure.id, figure.revision.clone()))
//         .collect::<Vec<_>>();
//     tag(xmlns = XMLNS_SVG, nodes..)
// }

// #[template(tag = g, key = format!("figure-{id}"))]
// #[html]
// fn figure_node(state: Rc<CanvasState>, id: FigureID, #[signal] revision: u64) -> XElement {
//     let _ = revision;
//     tag(
//         xmlns = XMLNS_SVG,
//         data_figure_id = id.to_string(),
//         state.draw_figure(id)..,
//     )
// }
