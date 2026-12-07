#![cfg(feature = "client")]

use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;

use crate::frontend::menu::menu;
use crate::frontend::remotes_ui::show_remote;
use crate::tiles::APP_COLLAPSIBLE_CONTENT;
use crate::tiles::signals::TilePtr;

terrazzo_css::import_style!(style, "metrics.scss");

#[html]
#[template(tag = div)]
pub fn metrics(tile: TilePtr) -> XElement {
    tag(
        class = style::OUTER,
        div(
            class = style::INNER,
            key = "metrics",
            div(
                class = style::HEADER,
                menu(tile.clone()),
                show_remote(tile.remote.clone()),
            ),
            div(
                class = style::BODY,
                class = APP_COLLAPSIBLE_CONTENT,
                h2("Metrics"),
            ),
        ),
    )
}
