//! A single owner for each live favorite: its home, a preview, or the center.
use std::cell::RefCell;
use std::ops::ControlFlow;

use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo::widgets::resize_event::ResizeEvent;
use terrazzo::widgets::sticky_node::StickyScope;

use crate::assets::icons;
use crate::tiles::api::Direction;
use crate::tiles::app::App;
use crate::tiles::id::TileId;
use crate::tiles::signals::TilePtr;
use crate::tiles::signals::Tiles;
use crate::tiles::ui::ROOT_TREE;
use crate::tiles::ui::RootTree;

terrazzo_css::import_style!(style, "favorites.scss");

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct View {
    pub host: Option<TileId>,
    pub selected: Option<TileId>,
    revision: usize,
}

thread_local! {
    static VIEW: RefCell<XSignal<View>> = RefCell::new(XSignal::new("favorites-view", View::default()));
}

pub(crate) fn signal() -> XSignal<View> {
    VIEW.with_borrow(Clone::clone)
}

fn tiles() -> Vec<TilePtr> {
    let mut tiles = Vec::new();
    let _ = RootTree::foreach(|tile| {
        tiles.push(tile.clone());
        ControlFlow::Continue(())
    });
    tiles
}

/// Called inside the root tree's StickyScope after all tile signals are updated.
pub(crate) fn refresh() {
    let tiles = tiles();
    let signal = signal();
    let mut view = signal.get_value_untracked();
    let mut hosts = Vec::new();
    visible_hosts(ROOT_TREE.get_value_untracked().as_ref(), &mut hosts);
    if !view.host.is_some_and(|id| hosts.contains(&id)) {
        view.host = hosts.first().copied();
    }
    let favorites: Vec<_> = tiles.iter().filter(|t| eligible(t)).map(|t| t.id).collect();
    if !view.selected.is_some_and(|id| favorites.contains(&id)) {
        view.selected = favorites.first().copied();
    }
    view.revision += 1;
    signal.set(view);
}

// Cached tab contents remain mounted. Only visible Favorites hosts may borrow apps.
fn visible_hosts(tree: &Tiles, hosts: &mut Vec<TileId>) {
    match tree {
        Tiles::Tile(tile) => {
            if tile.app.get_value_untracked() == App::Favorites {
                hosts.push(tile.id);
            }
        }
        Tiles::Array {
            direction,
            selected,
            nodes,
            floating_nodes,
            ..
        } => {
            let selected = selected
                .get_value_untracked()
                .or_else(|| nodes.first().map(|n| n.id()));
            for node in nodes {
                if direction.get_value_untracked() != Direction::Tabbed
                    || Some(node.id()) == selected
                {
                    visible_hosts(node, hosts);
                }
            }
            for floating in floating_nodes {
                if !floating.collapsed.get_value_untracked() {
                    visible_hosts(&floating.tile, hosts);
                }
            }
        }
    }
}

fn eligible(tile: &TilePtr) -> bool {
    tile.favorite.get_value_untracked() && tile.app.get_value_untracked() != App::Favorites
}

pub(crate) fn borrowed(tile: &TilePtr, view: &View) -> bool {
    view.host.is_some() && eligible(tile)
}

fn select(host: TileId, selected: Option<TileId>) {
    let _scope = StickyScope::new();
    crate::tiles::maximize::restore_all();
    let signal = signal();
    let mut view = signal.get_value_untracked();
    view.host = Some(host);
    view.selected = selected.or_else(|| tiles().iter().find(|t| eligible(t)).map(|t| t.id));
    signal.set(view);
    // Run after the scope flushes and browser layout can observe the new owner.
    wasm_bindgen_futures::spawn_local(async {
        ResizeEvent::signal().force(());
    });
}

#[html]
pub(crate) fn home_placeholder(tile: TilePtr, host: TileId) -> XElement {
    div(
        class = style::HOME,
        crate::frontend::menu::menu(tile),
        img(src = icons::favorites(), alt = ""),
        p("Open in Favorites"),
        button(
            "Show Favorites",
            click = move |_| {
                if let Some(element) = web_sys::window()
                    .and_then(|window| window.document())
                    .and_then(|document| {
                        document.get_element_by_id(&format!("favorites-host-{host}"))
                    })
                {
                    element.scroll_into_view();
                    if let Some(element) =
                        wasm_bindgen::JsCast::dyn_ref::<web_sys::HtmlElement>(&element)
                    {
                        let _ = element.focus();
                    }
                }
            },
        ),
    )
}

#[html]
#[template(tag = div)]
pub(crate) fn ui(tile: TilePtr, #[signal] view: View) -> XElement {
    let host = tile.id;
    let favorites: Vec<_> = tiles().into_iter().filter(eligible).collect();
    let owns = view.host == Some(host);
    let entries: Vec<_> = if owns {
        favorites
            .iter()
            .map(|favorite| {
                let selected = view.selected == Some(favorite.id);
                let id = favorite.id;
                let content = (!selected).then(|| preview(favorite.clone()));
                div(
                    key = format!("favorite-entry-{id}"),
                    class = style::ENTRY,
                    #[cfg(not(feature = "client-prod"))]
                    class = "favorite-entry",
                    class = selected.then_some(style::SELECTED),
                    title_label(favorite.title.clone()),
                    content..,
                    selected.then(|| p(class = style::OPEN, "Open in center"))..,
                    button(
                        class = style::SELECT,
                        r#type = "button",
                        aria_label =
                            format!("Open favorite {}", favorite.title.get_value_untracked()),
                        aria_pressed = if selected { "true" } else { "false" },
                        click = move |_| select(host, Some(id)),
                    ),
                )
            })
            .collect()
    } else {
        Vec::new()
    };
    let center = owns
        .then(|| {
            favorites
                .iter()
                .find(|t| Some(t.id) == view.selected)
                .map(|tile| {
                    crate::tiles::ui::app_node(tile.clone(), tile.app.get_value_untracked())
                })
        })
        .flatten();
    tag(
        class = style::FAVORITES,
        #[cfg(not(feature = "client-prod"))]
        class = "favorites-app",
        id = format!("favorites-host-{host}"),
        tabindex = "-1",
        div(
            class = style::HEADER,
            crate::frontend::menu::menu(tile.clone()),
            h3("Favorites"),
        ),
        if owns && !favorites.is_empty() {
            div(
                class = style::BODY,
                div(
                    class = style::SIDEBAR,
                    #[cfg(not(feature = "client-prod"))]
                    class = "favorite-sidebar",
                    entries..,
                ),
                div(
                    class = style::CENTER,
                    #[cfg(not(feature = "client-prod"))]
                    class = "favorite-center",
                    center..,
                ),
            )
        } else if favorites.is_empty() {
            div(
                class = style::EMPTY,
                p("No favorites yet"),
                p("Use the star beside a tile's split controls to add it here."),
            )
        } else {
            div(
                class = style::EMPTY,
                p("Favorites are displayed in another view or their original tiles."),
                button("View here", click = move |_| select(host, None)),
            )
        },
        after_render = move |_| ResizeEvent::signal().force(()),
    )
}

#[html]
#[template(tag = div)]
fn title_label(#[signal] title: XString) -> XElement {
    tag(class = style::TITLE, "{title}")
}

#[html]
fn preview(tile: TilePtr) -> XElement {
    div(
        class = style::PREVIEW,
        #[cfg(not(feature = "client-prod"))]
        class = "favorite-preview",
        div(
            class = style::SCALED,
            inert = "",
            crate::tiles::ui::app_node(tile.clone(), tile.app.get_value_untracked()),
        ),
    )
}
