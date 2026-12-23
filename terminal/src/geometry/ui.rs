use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo_css::import_style;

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
            crate::frontend::menu::tile_controls(tile.clone(), tile.menu.show.clone().into(), None),
        ),
        geometry_canvas(tile.remote.clone()),
    )
}

#[template(tag = svg)]
#[html]
fn geometry_canvas(#[signal] remote: Remote) -> XElement {
    wasm_bindgen_futures::spawn_local(async move {
        if let Err(error) = super::api::get_geometry(remote).await {
            diagnostics::warn!(%error, "Failed to load geometry");
        }
    });
    tag(
        xmlns = "http://www.w3.org/2000/svg",
        class = style::CANVAS,
        role = "img",
        aria_label = "Geometry canvas",
    )
}
