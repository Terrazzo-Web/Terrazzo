#![cfg(feature = "client")]

use std::ops::ControlFlow;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::LazyLock;

use terrazzo::html;
use terrazzo::prelude::diagnostics::warn;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo::widgets::resize_event::ResizeEvent;
use terrazzo::widgets::sticky_node::StickyScope;
use terrazzo::widgets::sticky_node::sticky_node;
use wasm_bindgen::JsCast as _;
use wasm_bindgen_futures::spawn_local;

use super::api::Direction;
use super::api::Tiles as TilesDto;
use super::api::set_app;
use super::api::set_remote;
use super::api::set_title;
use super::app::App;
use super::maximize;
use super::signals::TilePtr;
use super::signals::Tiles;
use super::signals::TilesCmp;
use crate::frontend::menu::MouseEventHandle;
use crate::frontend::mousemove::MousemoveManager;
use crate::frontend::mousemove::Position;
use crate::frontend::resize_bar::ResizeBarProperties;
use crate::frontend::resize_bar::resize_bar_horz;
use crate::frontend::resize_bar::resize_bar_vert;
use crate::tiles::tabs::show_tabbed_tiles;

terrazzo_css::import_style!(pub(super) style, "ui.scss");

pub struct RootTree(XSignal<TilesCmp<Rc<Tiles>>>);

pub static ROOT_TREE: LazyLock<RootTree> = LazyLock::new(|| {
    RootTree(XSignal::new(
        "tiles",
        TilesCmp::new(Rc::new(Tiles::default())),
    ))
});

unsafe impl Sync for RootTree {}
unsafe impl Send for RootTree {}

impl RootTree {
    pub fn update(new: Result<Arc<TilesDto>, impl std::fmt::Display + std::fmt::Debug + 'static>) {
        match new {
            Ok(new) => {
                super::tab_preview::hide();
                let _sticky_scope = StickyScope::new();
                let _batch = Batch::use_batch("Update tiles");
                ROOT_TREE.update_ne(|old| Some(TilesCmp::new(Rc::new(old.update(&new)))));
                crate::favorites::refresh();
            }
            Err(error) => warn!("Failed to update tiles: {error}"),
        }
    }

    pub fn foreach(mut f: impl FnMut(&TilePtr) -> ControlFlow<()>) -> ControlFlow<()> {
        fn aux(tiles: &Tiles, f: &mut impl FnMut(&TilePtr) -> ControlFlow<()>) -> ControlFlow<()> {
            match tiles {
                Tiles::Tile(tile) => f(tile),
                Tiles::Array {
                    nodes,
                    floating_nodes,
                    ..
                } => {
                    for node in nodes {
                        match aux(node, f) {
                            ControlFlow::Continue(()) => (),
                            ControlFlow::Break(()) => return ControlFlow::Break(()),
                        }
                    }
                    for floating in floating_nodes {
                        match aux(&floating.tile, f) {
                            ControlFlow::Continue(()) => (),
                            ControlFlow::Break(()) => return ControlFlow::Break(()),
                        }
                    }
                    ControlFlow::Continue(())
                }
            }
        }

        aux(&ROOT_TREE.get_value_untracked(), &mut f)
    }
}

impl std::ops::Deref for RootTree {
    type Target = XSignal<TilesCmp<Rc<Tiles>>>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

pub fn show_tiles() -> XElement {
    spawn_local(async move { RootTree::update(super::api::get().await) });
    show_tiles_tree(ROOT_TREE.clone(), Rc::new(maximize::Session))
}

#[template(tag = div)]
#[html]
fn show_tiles_tree(
    #[signal] tiles: TilesCmp<Rc<Tiles>>,
    session: Rc<maximize::Session>,
) -> XElement {
    let browser_metadata = super::browser::watch(tiles.clone());
    let tile_tab_dragging = XSignal::new("tile-tab-dragging", false);
    tag(
        before_render = move |_| {
            let _ = &session;
            let _ = &browser_metadata;
            maximize::before_render();
        },
        after_render = move |_| maximize::after_render(),
        show_tiles_rec(
            &tiles,
            1,
            MousemoveManager::new(),
            XSignal::new("direction0", Direction::Horizontal),
            RcSlice::new(Rc::default(), 0..0),
            None,
            tile_tab_dragging,
            None,
        ),
    )
}

#[html]
pub(crate) fn show_tiles_rec(
    tiles: &Tiles,
    siblings: usize,
    parent_resize_manager: MousemoveManager,
    parent_direction: XSignal<Direction>,
    previous_resize_managers: RcSlice<MousemoveManager>,
    drag_handle: Option<MouseEventHandle>,
    tile_tab_dragging: XSignal<bool>,
    dblclick_handle: Option<MouseEventHandle>,
) -> XElement {
    match tiles {
        Tiles::Tile(tile) => {
            let floating = drag_handle.is_some();
            *tile.menu.drag_handle.borrow_mut() = drag_handle;
            *tile.menu.dblclick_handle.borrow_mut() = Some(dblclick_handle.unwrap_or_else(|| {
                Rc::new(move |ev| {
                    let element = ev
                        .target()
                        .and_then(|target| target.dyn_into::<web_sys::Element>().ok());
                    if let Some(element) = element.and_then(|element| {
                        element
                            .closest(&format!(".{}", style::APP_TILE))
                            .ok()
                            .flatten()
                    }) {
                        maximize::toggle(element);
                    }
                })
            }));
            let tile_id = tile.id;
            let update_app = tile.app.add_subscriber(move |app| {
                spawn_local(async move { RootTree::update(set_app(tile_id, app).await) })
            });
            let update_remote = tile.remote.add_subscriber(move |remote| {
                spawn_local(async move { RootTree::update(set_remote(tile_id, remote).await) })
            });
            let update_title = tile.title.add_subscriber(move |title: XString| {
                spawn_local(async move { RootTree::update(set_title(tile_id, title.into()).await) })
            });
            div(
                key = tile.id.to_string(),
                pointerdown = move |_| super::browser::activate(tile_id),
                focusin = move |_| super::browser::activate(tile_id),
                before_render = move |_| {
                    let _ = &update_app;
                    let _ = &update_remote;
                    let _ = &update_title;
                },
                after_render = move |element| {
                    if floating {
                        maximize::release(element);
                    }
                },
                class = style::APP_TILE,
                #[cfg(not(feature = "client-prod"))]
                class = "app-tile",
                style::flex %= size(
                    parent_resize_manager.delta.clone(),
                    siblings,
                    parent_direction,
                    previous_resize_managers,
                ),
                show_app(tile.clone(), tile.app.clone(), crate::favorites::signal()),
                #[cfg(feature = "logs-panel")]
                crate::logs::panel(tile.clone()),
            )
        }
        Tiles::Array {
            id,
            direction,
            title: _,
            selected,
            nodes,
            floating_nodes,
        } if direction.get_value_untracked() == Direction::Tabbed => show_tabbed_tiles(
            *id,
            selected.clone(),
            nodes,
            floating_nodes,
            drag_handle,
            tile_tab_dragging,
            dblclick_handle,
            parent_resize_manager,
            siblings,
            parent_direction,
            previous_resize_managers,
        ),
        Tiles::Array {
            id: _,
            direction,
            title: _,
            selected: _,
            nodes,
            floating_nodes: _,
        } => {
            let count = nodes.len();
            let resize_managers: Rc<[MousemoveManager]> = (0..count)
                .map(|_| MousemoveManager::new2(|| ResizeEvent::signal().force(())))
                .collect();
            let nodes = nodes.iter().enumerate().flat_map(|(i, node)| {
                let resize_manager = &resize_managers[i];
                let node = show_tiles_rec(
                    node.as_ref(),
                    nodes.len(),
                    resize_manager.clone(),
                    direction.clone(),
                    RcSlice::new(resize_managers.clone(), 0..i),
                    drag_handle.clone(),
                    tile_tab_dragging.clone(),
                    dblclick_handle.clone(),
                );
                if i == count - 1 {
                    return vec![node];
                }
                let sep = resize_bar(resize_manager.clone(), direction.clone());
                vec![node, sep]
            });
            div(
                class %= direction_class(direction.clone()),
                #[cfg(not(feature = "client-prod"))]
                class = "tile-array",
                style::flex %= size(
                    parent_resize_manager.delta.clone(),
                    siblings,
                    parent_direction,
                    previous_resize_managers,
                ),
                nodes..,
            )
        }
    }
}

#[derive(Clone)]
pub(crate) struct RcSlice<T> {
    data: Rc<[T]>,
    range: Range<usize>,
}

impl<T> RcSlice<T> {
    pub(crate) fn new(data: Rc<[T]>, range: Range<usize>) -> Self {
        assert!(range.end <= data.len());
        Self { data, range }
    }

    fn as_slice(&self) -> &[T] {
        &self.data[self.range.clone()]
    }
}

#[template(wrap = true)]
pub fn direction_class(#[signal] direction: Direction) -> XAttributeValue {
    match direction {
        Direction::Horizontal => Some(style::HORIZONTAL_TILE),
        Direction::Vertical => Some(style::VERTICAL_TILE),
        Direction::Tabbed => None,
    }
}

#[html]
#[template(tag = div)]
fn show_app(tile: TilePtr, #[signal] app: App, #[signal] view: crate::favorites::View) -> XElement {
    let content = if crate::favorites::borrowed(&tile, &view) {
        crate::favorites::home_placeholder(tile, view.host.or_throw("Favorites owner"))
    } else {
        app_node(tile, app)
    };
    tag(
        class = style::APP_CONTENT,
        #[cfg(not(feature = "client-prod"))]
        class = "app-content",
        content,
    )
}

#[html]
pub(crate) fn app_node(tile: TilePtr, app: App) -> XElement {
    let key = format!("tile-app-{}-{app}", tile.id);
    let mut node = match app {
        App::Default => super::default::default_app(tile),
        App::Favorites => crate::favorites::ui(tile, crate::favorites::signal()),

        #[cfg(feature = "terminal")]
        App::Terminal => div(move |t| crate::terminal::ui::terminals(t, tile.clone())),

        #[cfg(feature = "text-editor")]
        App::TextEditor => crate::text_editor::ui::text_editor(tile),

        #[cfg(feature = "converter")]
        App::Converter => crate::converter::ui::converter(tile),

        #[cfg(feature = "port-forward")]
        App::PortForward => crate::portforward::ui::port_forward(tile),

        #[cfg(feature = "metrics")]
        App::Metrics => crate::metrics::ui::metrics(tile),

        #[cfg(feature = "rdp")]
        App::Rdp => crate::rdp::ui::rdp(tile),
        #[cfg(feature = "geometry")]
        App::Geometry => crate::geometry::ui::geometry(tile),
    };
    node.key = XKey::Named(key.into());
    sticky_node(node)
}

#[template(wrap = true)]
pub(crate) fn size(
    #[signal] mut position: Option<Position>,
    siblings: usize,
    #[signal] direction: Direction,
    previous_resize_managers: RcSlice<MousemoveManager>,
) -> XAttributeValue {
    if position.is_some() {
        for previous_resize_manager in previous_resize_managers.as_slice() {
            previous_resize_manager.delta.update(|old| {
                if old.is_some() {
                    return None;
                }
                return Some(Some(Position::default()));
            })
        }
    }
    let base = 100 / siblings;
    position
        .map(|p| p.get(direction))
        .map(|px| format!("0 0 calc({base}% + {px}px)"))
}

#[html]
#[template(tag = div)]
pub fn resize_bar(resize_manager: MousemoveManager, #[signal] direction: Direction) -> XElement {
    match direction {
        Direction::Horizontal => resize_bar_horz(
            resize_manager,
            ResizeBarProperties {
                dblclick: Rc::new(|| ResizeEvent::signal().force(())),
                class: Some(style::RESIZE_BAR_HORIZONTAL),
            },
        ),
        Direction::Vertical => resize_bar_vert(
            resize_manager,
            ResizeBarProperties {
                dblclick: Rc::new(|| ResizeEvent::signal().force(())),
                class: Some(style::RESIZE_BAR_VERTICAL),
            },
        ),
        Direction::Tabbed => div(),
    }
}
