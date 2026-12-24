use std::cell::Cell;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use terrazzo::autoclone;
use terrazzo::drop_list::DropListPtr;
use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo::widgets::cancellable::Cancellable;
use terrazzo::widgets::debounce::DoDebounce as _;
use web_sys::MouseEvent;

use crate::assets::icons;
use crate::tiles::app::App;
use crate::tiles::signals::TilePtr;

terrazzo_css::import_style!(style, "menu.scss");

pub type MouseEventHandle = Rc<dyn Fn(MouseEvent)>;

pub struct MenuState {
    pub show: XSignal<bool>,
    pub before: DropListPtr,
    pub drag_handle: RefCell<Option<MouseEventHandle>>,
    pub dblclick_handle: RefCell<Option<MouseEventHandle>>,
    pointer_down: Cell<Option<(i32, i32)>>,
}

impl Default for MenuState {
    fn default() -> Self {
        Self {
            show: XSignal::new("show-menu", false),
            before: Default::default(),
            drag_handle: Default::default(),
            dblclick_handle: Default::default(),
            pointer_down: Default::default(),
        }
    }
}

#[autoclone]
#[html]
#[template(tag = div)]
pub fn menu(tile: TilePtr) -> XElement {
    let hide_menu = Duration::from_millis(500).cancellable();
    let choose_app = Duration::from_millis(300).cancellable();
    div(
        class = style::MENU,
        div(
            class = style::MENU_INNER,
            #[cfg(not(feature = "client-prod"))]
            class = "app-menu-trigger",
            img(
                class = style::MENU_ICON,
                src = icons::menu(),
                title = "Choose an app",
                // Let a double-click maximize the tile without replacing its app.
                click = choose_app.clone().wrap(move |ev: MouseEvent| {
                    autoclone!(tile, hide_menu);
                    // A drag can finish with a click on the moving launcher.
                    if let Some((x, y)) = tile.menu.pointer_down.take()
                        && ((ev.client_x() - x).abs() > 4 || (ev.client_y() - y).abs() > 4)
                    {
                        return;
                    }
                    let batch = Batch::use_batch("show-app-picker");
                    hide_menu.cancel();
                    tile.menu.show.set(false);
                    tile.app.set(App::Default);
                    drop(batch);
                }),
                mousedown = move |ev: MouseEvent| {
                    autoclone!(tile);
                    tile.menu
                        .pointer_down
                        .set(Some((ev.client_x(), ev.client_y())));
                    if let Some(drag_handle) = tile.menu.drag_handle.borrow().clone() {
                        ev.prevent_default();
                        drag_handle(ev);
                    }
                },
                dblclick = move |ev: MouseEvent| {
                    autoclone!(tile);
                    choose_app.cancel();
                    if let Some(dblclick_handle) = tile.menu.dblclick_handle.borrow().clone() {
                        ev.prevent_default();
                        dblclick_handle(ev);
                    }
                },
            ),
            mouseover = move |_: MouseEvent| {
                autoclone!(tile, hide_menu);
                tile.menu.before.reset();
                hide_menu.cancel();
                tile.menu.show.set(true);
            },
        ),
        mouseout = hide_menu.clone().wrap(move |_: MouseEvent| {
            autoclone!(tile);
            tile.menu.show.set(false)
        }),
        menu_items(tile.clone(), tile.menu.show.clone(), hide_menu.clone()),
    )
}

#[autoclone]
#[html]
#[template(tag = ul)]
fn menu_items(
    tile: TilePtr,
    #[signal] mut show_menu: bool,
    hide_menu: Cancellable<Duration>,
) -> XElement {
    if show_menu {
        let items: Vec<XElement> = App::APPS
            .iter()
            .copied()
            .map(|app| {
                menu_item(
                    app,
                    tile.app.clone(),
                    show_menu_mut.clone(),
                    hide_menu.clone(),
                )
            })
            .collect();
        tag(
            class = style::MENU_ITEMS,
            mouseover = move |_: MouseEvent| {
                autoclone!(hide_menu, show_menu_mut);
                hide_menu.cancel();
                show_menu_mut.set(true);
            },
            li(
                class = style::SPLITS,
                tile_controls(tile.clone(), show_menu_mut.clone(), Some(hide_menu.clone())),
            ),
            items..,
        )
    } else {
        tag(style::visibility = "hidden", style::display = "none")
    }
}

#[html]
pub fn tile_controls(
    tile: TilePtr,
    show_menu: MutableSignal<bool>,
    hide_menu: Option<Cancellable<Duration>>,
) -> XElement {
    div(
        class = style::TILE_CONTROLS,
        favorite_control(tile.clone(), tile.favorite.clone(), tile.app.clone()),
        div(img(
            class = style::SPLIT_ICON,
            #[cfg(not(feature = "client-prod"))]
            class = "split-horizontal",
            src = icons::split_horz(),
            title = "Split into side-by-side tiles",
            click = tile.split_horz(show_menu.clone(), hide_menu.clone()),
        )),
        div(img(
            class = style::SPLIT_ICON,
            #[cfg(not(feature = "client-prod"))]
            class = "split-vertical",
            src = icons::split_vert(),
            title = "Split into top and bottom tiles",
            click = tile.split_vert(show_menu.clone(), hide_menu.clone()),
        )),
        div(img(
            class = style::SPLIT_ICON,
            #[cfg(not(feature = "client-prod"))]
            class = "split-tabbed",
            title = "Add a new tab to this tile",
            src = icons::collection(),
            click = tile.tabify(show_menu.clone(), hide_menu.clone()),
        )),
        div(img(
            class = style::SPLIT_ICON,
            #[cfg(not(feature = "client-prod"))]
            class = "float-tile",
            title = "Detach this tile as a floating panel",
            src = icons::window_stack(),
            click = tile.float(show_menu.clone(), hide_menu.clone()),
        )),
        div(img(
            class = style::SPLIT_ICON,
            #[cfg(not(feature = "client-prod"))]
            class = "tile-close",
            src = icons::close_app(),
            title = "Close this tile",
            click = tile.close(),
        )),
    )
}

#[autoclone]
#[html]
#[template(tag = li)]
fn menu_item(
    app: App,
    #[signal] mut selected_app: App,
    show_menu_mut: MutableSignal<bool>,
    hide_menu: Cancellable<Duration>,
) -> XElement {
    tag(
        img(class = style::APP_ICON, src = app.icon()),
        "{app}",
        class = (selected_app == app).then_some(style::ACTIVE),
        click = move |_| {
            autoclone!(selected_app_mut);
            let batch = Batch::use_batch("select-app");
            hide_menu.cancel();
            show_menu_mut.set(false);
            selected_app_mut.set(app);
            drop(batch);
        },
    )
}

impl App {
    pub fn icon(&self) -> icons::Icon {
        match self {
            App::Default => icons::menu(),
            App::Favorites => icons::favorites(),
            #[cfg(feature = "terminal-client")]
            App::Terminal => icons::terminal(),
            #[cfg(feature = "text-editor-client")]
            App::TextEditor => icons::text_editor(),
            #[cfg(feature = "converter-client")]
            App::Converter => icons::converter(),
            #[cfg(feature = "port-forward-client")]
            App::PortForward => icons::hub(),
            #[cfg(feature = "metrics-client")]
            App::Metrics => icons::bar_chart(),
            #[cfg(feature = "rdp-client")]
            App::Rdp => icons::rdp(),
            #[cfg(feature = "geometry-client")]
            App::Geometry => icons::geometry(),
        }
    }
}

#[html]
#[template(tag = div)]
fn favorite_control(tile: TilePtr, #[signal] favorite: bool, #[signal] app: App) -> XElement {
    if app == App::Favorites {
        return tag();
    }
    tag(button(
        class = style::FAVORITE_TOGGLE,
        #[cfg(not(feature = "client-prod"))]
        class = "favorite-toggle",
        r#type = "button",
        title = if favorite {
            "Remove from Favorites"
        } else {
            "Add to Favorites"
        },
        aria_pressed = if favorite { "true" } else { "false" },
        img(
            class = style::SPLIT_ICON,
            src = if favorite {
                icons::favorite_on()
            } else {
                icons::favorite_off()
            },
            alt = "Favorite",
        ),
        click = move |_| {
            let id = tile.id;
            wasm_bindgen_futures::spawn_local(async move {
                crate::tiles::ui::RootTree::update(
                    crate::tiles::api::set_favorite(id, !favorite).await,
                );
            });
        },
    ))
}
