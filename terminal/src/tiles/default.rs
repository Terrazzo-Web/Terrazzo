use terrazzo::html;
use terrazzo::prelude::*;

use super::app::App;
use super::signals::TilePtr;

terrazzo_css::import_style!(style, "default.scss");

#[html]
pub(super) fn default_app(tile: TilePtr) -> XElement {
    div(
        class = style::DEFAULT_APP,
        div(
            class = style::DEFAULT_HEADER,
            crate::frontend::menu::menu(tile.clone()),
            crate::frontend::menu::tile_controls(tile.clone(), tile.menu.show.clone().into(), None),
        ),
        div(
            class = style::APP_PICKER,
            h2(class = style::APP_PICKER_TITLE, "Choose an app"),
            div(
                class = style::APP_CHOICES,
                App::APPS
                    .iter()
                    .copied()
                    .map(|app| app_choice(tile.clone(), app))
                    .collect::<Vec<_>>()..,
            ),
        ),
    )
}

#[html]
fn app_choice(tile: TilePtr, app: App) -> XElement {
    button(
        class = style::APP_CHOICE,
        r#type = "button",
        img(class = style::APP_CHOICE_ICON, src = app.icon(), alt = ""),
        span("{app}"),
        click = move |_| tile.app.set(app),
    )
}
