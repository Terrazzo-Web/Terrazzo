use std::collections::HashSet;
use std::ops::ControlFlow;
use std::sync::LazyLock;

use futures::TryFutureExt as _;
use terrazzo::autoclone;
use terrazzo::envelope;
use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo::widgets::resize_event::ResizeEvent;
use terrazzo::widgets::tabs::TabsDescriptor as _;
use terrazzo::widgets::tabs::TabsOptions;
use terrazzo::widgets::tabs::TabsState as _;
use terrazzo::widgets::tabs::tabs;
use wasm_bindgen::JsCast as _;
use wasm_bindgen_futures::spawn_local;
use web_sys::js_sys::JsString;

use self::diagnostics::Instrument as _;
use self::diagnostics::debug;
use self::diagnostics::info;
use self::diagnostics::warn;
use super::terminal_tab::TerminalTab;
pub(crate) use super::terminal_tabs::TerminalTabs;
use crate::api::client_address::ClientAddress;
use crate::api::shared::terminal_schema::TerminalDef;
use crate::assets::icons;
use crate::terminal::api::selected_tab;
use crate::terminal::client as terminal_api;
use crate::terminal_id::TerminalId;
use crate::tiles::APP_COLLAPSIBLE_CONTENT;
use crate::tiles::app::App;
use crate::tiles::id::TileId;
use crate::tiles::signals::TilePtr;
use crate::tiles::ui::RootTree;

terrazzo_css::import_style!(pub(super) style, "terminal.scss");

#[envelope]
pub struct TerminalsStateImpl {
    pub tile: TilePtr,
    pub selected_tab: XSignal<TerminalId>,
    pub terminal_tabs: XSignal<TerminalTabs>,
}

pub type TerminalsState = TerminalsStateImplPtr;

#[derive(Clone)]
pub struct TerminalUiState {
    selected_tab: XSignal<TerminalId>,
    pub(crate) terminal_tabs: XSignal<TerminalTabs>,
}

impl Default for TerminalUiState {
    fn default() -> Self {
        Self {
            selected_tab: XSignal::new("selected-tab", TerminalId::from("Terminal")),
            terminal_tabs: XSignal::new("terminal-tabs", TerminalTabs::from(Ptr::new(vec![]))),
        }
    }
}

static REFRESH: LazyLock<XSignal<()>> = LazyLock::new(|| XSignal::new("refresh-terminal-tabs", ()));

#[autoclone]
pub fn terminals(template: XTemplate, tile: TilePtr) -> Consumers {
    let tile_id = tile.id;
    let state = TerminalsState::new(tile);
    refresh_terminal_tabs(state.clone());

    render_terminals(template, state.clone(), state.terminal_tabs.clone())
        .append(state.selected_tab.add_subscriber(move |terminal_id| {
            autoclone!(state);
            let terminal_tabs = state.terminal_tabs.get_value_untracked();
            let Some(current) = terminal_tabs.lookup_tab(&terminal_id) else {
                return;
            };
            current.recover();
            if state.tile.app.get_value_untracked() != App::Terminal {
                return;
            }
            let client_address = &current.address.via;
            state.tile.remote.set(client_address.clone())
        }))
        .append(ResizeEvent::signal().add_subscriber(move |_| {
            autoclone!(state);
            state.recover_selected_terminal();
        }))
        .append(REFRESH.add_subscriber(move |()| {
            autoclone!(state);
            refresh_terminal_tabs(state.clone())
        }))
        .append(state.selected_tab.add_subscriber(move |selected_tab| {
            spawn_local(
                selected_tab::set(tile_id.into(), Default::default(), selected_tab.into())
                    .unwrap_or_else(|error| {
                        warn!("Unable to record selected terminal tab: {error}")
                    }),
            );
        }))
}

#[autoclone]
#[html]
#[template]
pub fn render_terminals(state: TerminalsState, #[signal] terminal_tabs: TerminalTabs) -> XElement {
    info!("Render terminals: {terminal_tabs:?}");
    div(
        style = "height: 100%;",
        div(
            key = "terminals",
            class = style::TERMINALS,
            class = (!terminal_tabs.tab_descriptors().is_empty()).then_some(style::HAS_TERMINALS),
            #[cfg(not(feature = "client-prod"))]
            class = "terminals",
            mouseenter = move |_| {
                autoclone!(state);
                state.recover_selected_terminal();
            },
            tabs(
                terminal_tabs.clone(),
                state.clone(),
                Ptr::new(TabsOptions {
                    tabs_class: Some(get_class_name("tabs", style::TABS)),
                    titles_class: Some(get_class_name("titles", style::TITLES)),
                    title_class: Some(get_class_name("title", style::TITLE)),
                    items_class: Some(get_class_name(
                        "items",
                        format!("{} {}", style::ITEMS, APP_COLLAPSIBLE_CONTENT),
                    )),
                    item_class: Some(get_class_name("item", style::ITEM)),
                    selected_class: Some(get_class_name("selected", style::SELECTED)),
                    ..TabsOptions::default()
                }),
            ),
            if terminal_tabs.tab_descriptors().is_empty()
                && state.tile.app.get_value_untracked() == App::Terminal
            {
                Some(div(
                    class = style::EMPTY_TERMINAL,
                    button(
                        r#type = "button",
                        class = style::OPEN_TERMINAL,
                        title = "Open a terminal",
                        aria_label = "Open a terminal",
                        img(src = icons::terminal(), alt = "Open a terminal"),
                        click = move |_| {
                            autoclone!(state);
                            super::terminal_tabs::add_tab::create_terminal(
                                state.clone(),
                                ClientAddress::default(),
                            );
                        },
                    ),
                ))
            } else {
                None
            }..,
            dragover = move |ev: web_sys::DragEvent| {
                autoclone!(state);
                let is_from_other_tile = || {
                    let zone_id = state.zone_id()?;
                    let dt = ev.data_transfer()?;
                    let types = dt.types();
                    let mut is_terminal = false;
                    let mut is_current_tile = false;
                    for i in 0..types.length() {
                        let ty = types.get(i);
                        let Some(ty) = ty.dyn_ref::<JsString>() else {
                            continue;
                        };
                        is_terminal |= ty == TerminalsState::drag_key();
                        is_current_tile |= *ty == zone_id;
                    }
                    (is_terminal && !is_current_tile).then_some(())
                };

                if is_from_other_tile().is_some() {
                    ev.prevent_default();
                    ev.stop_propagation();
                }
            },
            drop = move |ev: web_sys::DragEvent| {
                ev.prevent_default();
                ev.stop_propagation();
                let Some(data_transfer) = ev.data_transfer() else {
                    return;
                };
                let Ok(terminal_id) = data_transfer.get_data(TerminalsState::drag_key()) else {
                    return;
                };
                let terminal_id = TerminalId::from(terminal_id);
                spawn_local(async move {
                    autoclone!(state);
                    let terminal_defs = match terminal_api::list().await {
                        Ok(terminal_defs) => terminal_defs,
                        Err(error) => {
                            warn!("Failed to load terminal definitions: {error}");
                            return;
                        }
                    };
                    let Some(terminal_def) = terminal_defs
                        .into_iter()
                        .find(|def| def.address.id == terminal_id)
                    else {
                        warn!("Terminal '{terminal_id}' not found");
                        return;
                    };
                    if let Err(error) = super::api::set_tile_id(
                        terminal_def.address.via,
                        terminal_id.clone(),
                        state.tile.id,
                    )
                    .await
                    {
                        warn!("Failed to set terminal tile: {error}");
                        return;
                    }
                    state.selected_tab.set(terminal_id);
                    REFRESH.force(());
                });
            },
        ),
    )
}

fn get_class_name(name: &'static str, class: impl std::fmt::Display) -> XString {
    #[cfg(feature = "client-prod")]
    {
        let _ = name;
        return class.to_string().into();
    }

    #[cfg(not(feature = "client-prod"))]
    return format!("{name} {class}").into();
}

fn refresh_terminal_tabs(state: TerminalsState) {
    let terminal_tabs = state.terminal_tabs.get_value_untracked();
    let refresh_terminal_tabs_task = async move {
        let terminal_defs = match terminal_api::list().await {
            Ok(terminal_defs) => terminal_defs,
            Err(error) => {
                warn!("Failed to load terminal definitions: {error}");
                return;
            }
        };
        if state.terminal_tabs.get_value_untracked() != terminal_tabs {
            // This prevents an older server snapshot from overwriting newer UI state.
            debug!("Ignoring stale terminal list after tabs changed");
            return;
        }
        let mut owners = HashSet::new();
        let mut first_terminal = None;
        let _: ControlFlow<()> = RootTree::foreach(|tile| {
            match tile.app.get_value_untracked() {
                App::Terminal => {
                    first_terminal.get_or_insert(tile.id);
                    owners.insert(tile.id);
                }
                #[cfg(feature = "text-editor")]
                App::TextEditor => {
                    owners.insert(tile.id);
                }
                _ => (),
            }
            ControlFlow::Continue(())
        });
        let all_tile_ids = (first_terminal == Some(state.tile.id)).then_some(owners);

        set_terminal_defs(&state, terminal_defs, all_tile_ids);
        load_selected_terminal_tab(state).await;
    };
    spawn_local(refresh_terminal_tabs_task.in_current_span());
}

fn set_terminal_defs(
    state: &TerminalsState,
    terminal_defs: Vec<TerminalDef>,
    all_tile_ids: Option<HashSet<TileId>>,
) {
    let terminal_defs = terminal_defs
        .into_iter()
        .filter(|def| {
            (def.tile == state.tile.id
                && (state.tile.app.get_value_untracked() == App::Terminal
                    || def.address.via == state.tile.remote.get_value_untracked()))
                || if let Some(all_tile_ids) = &all_tile_ids {
                    !all_tile_ids.contains(&def.tile)
                } else {
                    false
                }
        })
        .collect::<Vec<_>>();
    let batch = Batch::use_batch("refresh_terminal_tabs");
    if let Some(first_terminal) = terminal_defs.first() {
        let selected_tab_value = state.selected_tab.get_value_untracked();
        if !terminal_defs
            .iter()
            .any(|def| def.address.id == selected_tab_value)
        {
            state.selected_tab.set(first_terminal.address.id.clone());
        }
    }
    state.terminal_tabs.set(TerminalTabs::from(Ptr::new(
        terminal_defs
            .into_iter()
            .map(|def| TerminalTab::of(def, &state.selected_tab))
            .collect::<Vec<_>>(),
    )));
    drop(batch);
}

async fn load_selected_terminal_tab(state: TerminalsState) {
    let current = state.selected_tab.get_value_untracked();
    let Ok(selected_tab) = selected_tab::get(state.tile.id.into(), Default::default()).await else {
        warn!("Failed to load selected terminal tab");
        return;
    };
    let Some(selected_tab) = selected_tab else {
        return;
    };
    if state.selected_tab.get_value_untracked() != current
        || state
            .terminal_tabs
            .get_value_untracked()
            .lookup_tab(&selected_tab)
            .is_none()
    {
        return;
    }
    state.selected_tab.set(selected_tab);
}

impl TerminalsState {
    fn recover_selected_terminal(&self) {
        let selected = self.selected_tab.get_value_untracked();
        if let Some(terminal) = self
            .terminal_tabs
            .get_value_untracked()
            .lookup_tab(&selected)
        {
            terminal.recover();
        }
    }

    pub(crate) fn new(tile: TilePtr) -> Self {
        Self::from(TerminalsStateImpl {
            selected_tab: tile.terminal_ui.selected_tab.clone(),
            terminal_tabs: tile.terminal_ui.terminal_tabs.clone(),
            tile,
        })
    }

    pub(crate) fn add_terminal(&self, terminal_def: TerminalDef) {
        let new_tab = TerminalTab::new(terminal_def, &self.selected_tab);
        let _batch = Batch::use_batch("add-tab");
        self.selected_tab.set(new_tab.address.id.clone());
        self.terminal_tabs
            .update(|tabs| Some(tabs.clone().add_tab(new_tab)));
    }

    /// Callback on end-of-stream to drop the terminal tab from the UI after the process is closed in the backend.
    pub fn on_eos(&self, terminal_id: &TerminalId) {
        debug!("Closing the terminal tab");
        let _batch = Batch::use_batch("close-tab");
        let TerminalsStateImpl {
            tile: _,
            selected_tab,
            terminal_tabs,
        } = &**self;
        if selected_tab.get_value_untracked() == *terminal_id
            && let Some(next_selected_tab) = next_selected_tab(terminal_tabs, terminal_id)
        {
            selected_tab.set(next_selected_tab);
        }
        terminal_tabs
            .update_ne(|terminal_tabs| Some(terminal_tabs.clone().remove_tab(terminal_id)));
    }
}

fn next_selected_tab(
    terminal_tabs: &XSignal<TerminalTabs>,
    closed_terminal_id: &TerminalId,
) -> Option<TerminalId> {
    let terminal_tabs = terminal_tabs.get_value_untracked();
    let mut terminal_tabs = terminal_tabs.tab_descriptors().iter();
    let mut prev = None;
    while let Some(next) = terminal_tabs.next() {
        if next.address.id == *closed_terminal_id {
            if let Some(tab) = terminal_tabs.next() {
                return Some(tab.address.id.clone());
            } else {
                return prev;
            }
        }
        prev = Some(next.address.id.clone());
    }
    return prev;
}
