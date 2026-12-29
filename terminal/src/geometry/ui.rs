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
use crate::geometry::state::diagram::Diagram;
use crate::geometry::state::figure::circle::Circle;
use crate::geometry::state::figure::line::Line;
use crate::geometry::state::figure::segment::Segment;
use crate::geometry::state::point::Position;
use crate::tiles::signals::TilePtr;

import_style!(pub(super) style, "geometry.scss");

mod actions;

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
    let diagram = example_diagram();
    let resize = MousemoveManager::new();
    tag(
        class = style::WORKSPACE,
        div(class = style::CANVAS_CONTAINER, diagram.render()),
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
            actions::actions_panel(diagram.clone(), diagram.selection().selected_points.clone()),
        ),
    )
}

#[template(wrap = true)]
fn pane_width(#[signal] delta: Option<ResizePosition>) -> XAttributeValue {
    format!("{}px", i32::max(280 - delta.unwrap_or_default().x, 100))
}

/// A, B and C define the initial construction shown when opening the canvas.
fn example_diagram() -> Rc<Diagram> {
    let diagram = Rc::new(Diagram::new());
    let point_a = diagram.add_point(Position { x: 220.0, y: 240.0 }, None);
    let point_b = diagram.add_point(Position { x: 380.0, y: 180.0 }, None);
    let point_c = diagram.add_point(Position { x: 430.0, y: 360.0 }, None);
    point_a.set_name("A");
    point_b.set_name("B");
    point_c.set_name("C");
    diagram.add_figure(|id| Segment::new(id, diagram.clone(), point_a.clone(), point_b.clone()));
    diagram.add_figure(|id| Segment::new(id, diagram.clone(), point_b.clone(), point_c.clone()));
    diagram.add_figure(|id| Line::new(id, diagram.clone(), point_c.clone(), point_b.clone()));
    diagram.add_figure(|id| Circle::new(id, diagram.clone(), point_a.clone(), point_b.clone()));
    diagram
}
