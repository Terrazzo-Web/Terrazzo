use std::cell::Cell;
use std::ops::Deref;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use futures::channel::oneshot;
use nameth::NamedType as _;
use nameth::nameth;
use terrazzo::autoclone;
use terrazzo::html;
use terrazzo::prelude::with_generation_id::WithGenerationId;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo::widgets::debounce::DoDebounce;
use terrazzo::widgets::editable::editable;
use terrazzo::widgets::sleep::sleep;
use terrazzo::widgets::tabs::TabDescriptor;
use wasm_bindgen_futures::spawn_local;

use self::diagnostics::Instrument as _;
use self::diagnostics::Level;
use self::diagnostics::debug;
use self::diagnostics::enabled;
use self::diagnostics::warn;
use super::attach::attach;
use super::javascript::TerminalJsRc;
use super::ui::TerminalsState;
use crate::api::shared::terminal_schema::TabTitle;
use crate::api::shared::terminal_schema::TerminalAddress;
use crate::api::shared::terminal_schema::TerminalDef;
use crate::assets::icons;
use crate::frontend::input_overlay::InputOverlay;
use crate::terminal::client as terminal_api;
use crate::terminal::client::LiveTerminalDef;
use crate::terminal::ui::style;
use crate::terminal_id::TerminalId;
use crate::utils::watch;

#[nameth]
#[derive(Clone, PartialEq, Eq)]
pub struct TerminalTab(Rc<TerminalTabInner>);

pub struct TerminalTabInner {
    def: LiveTerminalDef,
    pub selected: XSignal<bool>,
    pub generation: XSignal<usize>,
    pub xtermjs: Mutex<Option<WithGenerationId<TerminalJsRc>>>,
    pub attachment_cancel: Mutex<Option<oneshot::Sender<()>>>,
    pub is_connected: Cell<bool>,
    pub activity: watch::WatchTx,
    #[expect(unused)]
    registrations: Consumers,
}

impl TerminalTab {
    pub fn new(terminal_def: TerminalDef, selected: &XSignal<TerminalId>) -> Self {
        Self::of(terminal_def, selected)
    }

    #[autoclone]
    pub fn of(terminal_definition: TerminalDef, selected: &XSignal<TerminalId>) -> Self {
        let TerminalDef {
            address,
            title,
            order,
            tile,
            base_path,
        } = terminal_definition;
        let terminal_id = &address.id;
        let selected = {
            let name: XString = if enabled!(Level::DEBUG) {
                format!("is_selected_tab:{terminal_id}").into()
            } else {
                "is_selected_tab".into()
            };
            selected.derive(
                name,
                move |selected_tab| {
                    autoclone!(terminal_id);
                    return selected_tab == &terminal_id;
                },
                if_change(move |_, is_selected: &bool| {
                    autoclone!(terminal_id);
                    is_selected.then(|| terminal_id.clone())
                }),
            )
        };
        let title = {
            let signal_name: XString = if enabled!(Level::DEBUG) {
                format!("terminal_title:{terminal_id}").into()
            } else {
                "terminal_title".into()
            };
            XSignal::new(signal_name, title.map(XString::from))
        };

        let set_title = Duration::from_secs(1).async_debounce(
            |(address, title): (TerminalAddress, TabTitle<XString>)| async move {
                let result = terminal_api::set_title(&address, title.map(|t| t.to_string()));
                if let Err(error) = result.await {
                    warn!("Failed to update title: {error}")
                }
            },
        );
        let set_title = Arc::new(set_title);

        let registrations = title.add_subscriber(move |title: TabTitle<XString>| {
            autoclone!(address);
            let set_title_task = async move {
                autoclone!(address, set_title);
                set_title((address, title)).await
            };
            spawn_local(set_title_task.in_current_span());
        });
        Self(Ptr::new(TerminalTabInner {
            def: LiveTerminalDef {
                address,
                title,
                order,
                tile,
                base_path,
            },
            selected,
            generation: XSignal::new("terminal-generation", 0),
            xtermjs: Mutex::new(None),
            attachment_cancel: Mutex::new(None),
            is_connected: Cell::new(true),
            activity: watch::WatchTx::new(),
            registrations,
        }))
    }
}

impl TabDescriptor for TerminalTab {
    type State = TerminalsState;

    fn key(&self) -> XString {
        self.address.id.clone().into()
    }

    #[autoclone]
    #[html]
    fn title(&self, state: &TerminalsState) -> impl Into<XNode> {
        let terminal = &self.address;
        let id = &terminal.id;
        let title = self.title.derive(
            "resolve_title",
            |t| t.override_title.as_ref().unwrap_or(&t.shell_title).clone(),
            if_change(|old: &TabTitle<XString>, new: &XString| {
                Some(TabTitle {
                    shell_title: old.shell_title.clone(),
                    override_title: if new.is_empty() {
                        // Override to empty means fallback to shell title.
                        None
                    } else if *new == old.shell_title && old.override_title.is_none() {
                        // Can't override to shell title.
                        None
                    } else {
                        // Set the override.
                        Some(new.clone())
                    },
                })
            }),
        );
        let selected_tab = state.selected_tab.clone();
        let title_link = span(move |template| {
            autoclone!(id, title, selected_tab);
            print_editable_title(template, id.clone(), title.clone(), selected_tab.clone())
        });
        let close_button = img(
            key = "close-icon",
            class = style::CLOSE_ICON,
            #[cfg(not(feature = "client-prod"))]
            class = "close-icon",
            src = icons::close_tab(),
            click = move |ev: web_sys::MouseEvent| {
                autoclone!(terminal);
                ev.stop_propagation();
                let close_task = async move {
                    autoclone!(terminal);
                    terminal_api::close(&terminal, None).await;
                };
                spawn_local(close_task.in_current_span());
            },
        );

        let node_label = (!terminal.via.is_empty()).then(|| terminal.via.to_string());
        div(title = node_label, [title_link, close_button]..)
    }

    #[html]
    fn item(&self, state: &TerminalsState) -> impl Into<XNode> {
        terminal_item(self.clone(), state.clone(), self.generation.clone())
    }

    fn selected(&self, _state: &TerminalsState) -> XSignal<bool> {
        self.selected.clone()
    }
}

#[html]
#[template(tag = div)]
fn terminal_item(
    this: TerminalTab,
    state: TerminalsState,
    #[signal] generation: usize,
) -> XElement {
    tag(terminal_item2(this, state, generation))
}

#[autoclone]
#[html]
#[template(tag = div, key = generation.to_string())]
fn terminal_item2(this: TerminalTab, state: TerminalsState, generation: usize) -> XElement {
    let _ = generation;
    let send_to_terminal: Ptr<dyn Fn(String)> = Ptr::new(move |data| {
        autoclone!(this);
        let terminal = this.address.clone();
        spawn_local(async move {
            if let Err(error) = terminal_api::write(&terminal, data).await {
                warn!("Failed to write input overlay text to the terminal: {error}");
            }
            let _ = sleep(Duration::from_millis(50)).await;
            if let Err(error) = terminal_api::write(&terminal, "\n".into()).await {
                warn!("Failed to write input overlay text to the terminal: {error}");
            }
        });
    });
    let focus_terminal: Ptr<dyn Fn()> = Ptr::new(move || {
        autoclone!(this);
        if let Some(xtermjs) = &*this.xtermjs.lock().or_throw("xtermjs") {
            xtermjs.focus();
        }
    });
    let InputOverlay {
        is_open: is_input_overlay_open,
        html: input_overlay_html,
        textarea: input_overlay_textarea,
    } = InputOverlay::new(send_to_terminal, focus_terminal);
    let notify_mouse_rx = this.activity.subscribe();
    let node_label = if this.address.via.is_empty() {
        XString::from("Local")
    } else {
        XString::from(this.address.via.to_string())
    };
    let node_label_appearance = XSignal::new("terminal-node-label-appearance", 0);
    tag(
        class = style::TERMINAL,
        mouseenter = move |_| {
            autoclone!(this, node_label_appearance);
            this.recover();
            node_label_appearance.update(|node_label_appearance| Some(node_label_appearance + 1));
            if is_input_overlay_open.get_value_untracked() {
                input_overlay_textarea.try_with(|textarea| {
                    let () = textarea.focus().unwrap_or_else(|error| {
                        warn!("Failed to focus: {error:?}");
                    });
                });
            } else if let Some(xtermjs) = &*this.xtermjs.lock().or_throw("xtermjs") {
                xtermjs.focus();
            }
        },
        div(move |template| {
            autoclone!(this);
            attach(
                template,
                state.clone(),
                this.clone(),
                notify_mouse_rx.clone(),
            )
        }),
        terminal_node_label(node_label, node_label_appearance.clone()),
        input_overlay_html,
    )
}

#[html]
#[template(tag = span)]
fn terminal_node_label(node_label: XString, #[signal] node_label_appearance: usize) -> XElement {
    tag(span(
        key = node_label_appearance.to_string(),
        class = style::TERMINAL_NODE_LABEL,
        class = (node_label_appearance > 0).then_some(style::TERMINAL_NODE_LABEL_FADE),
        "{node_label}",
    ))
}

impl Deref for TerminalTab {
    type Target = TerminalTabInner;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Deref for TerminalTabInner {
    type Target = LiveTerminalDef;

    fn deref(&self) -> &Self::Target {
        &self.def
    }
}

impl TerminalTabInner {
    pub fn recover(&self) {
        if !self.is_connected.replace(true) {
            self.generation.update(|generation| Some(generation + 1));
            return;
        }
        // Activity should wake the stream without resizing a healthy terminal.
        // The attachment's resize subscription already handles sizing.
        let _ = self.activity.notify(());
    }

    pub fn to_terminal_def(&self) -> TerminalDef {
        TerminalDef {
            address: self.address.clone(),
            title: self.title.get_value_untracked().map(|t| t.to_string()),
            order: self.order,
            tile: self.tile,
            base_path: self.base_path.clone(),
        }
    }
}

#[autoclone]
#[html]
#[template]
fn print_editable_title(
    terminal_id: TerminalId,
    title: XSignal<XString>,
    selected_tab: XSignal<TerminalId>,
) -> XElement {
    let editing = XSignal::new("Editing", false);
    let is_editable = selected_tab.view("is_editable", move |selected_tab| {
        autoclone!(terminal_id);
        *selected_tab == terminal_id
    });
    span(move |t| {
        editable(
            t,
            title.clone(),
            is_editable.clone(),
            editing.clone(),
            move || {
                autoclone!(terminal_id, title);
                [terrazzo::widgets::link::link(
                    move |_ev| {
                        autoclone!(terminal_id);
                        debug!("Clicks selected on terminal_id:{terminal_id}");
                    },
                    move || {
                        autoclone!(title);
                        [span(move |t| print_title(t, title.clone()))]
                    },
                )]
            },
        )
    })
}

#[html]
#[template]
fn print_title(#[signal] title: XString) -> XElement {
    span("{title}", class = style::TITLE_SPAN)
}

impl std::fmt::Debug for TerminalTab {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple(TerminalTab::type_name())
            .field(&self.address.id.as_str())
            .finish()
    }
}

impl PartialEq for TerminalTabInner {
    fn eq(&self, other: &Self) -> bool {
        self.address.id == other.address.id && self.tile == other.tile
    }
}

impl Eq for TerminalTabInner {}
