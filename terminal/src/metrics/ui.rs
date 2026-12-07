#![cfg(feature = "client")]

use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;

use crate::frontend::menu::menu;
use crate::tiles::signals::TilePtr;

#[html]
#[template(tag = div)]
pub fn metrics(tile: TilePtr) -> XElement {
    div(menu(tile.clone()), h2("Metrics"))
}
