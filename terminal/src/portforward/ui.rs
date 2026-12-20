#![cfg(feature = "port-forward-client")]

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use terrazzo::autoclone;
use terrazzo::declare_trait_aliias;
use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::HtmlInputElement;
use web_sys::HtmlOptionElement;
use web_sys::HtmlSelectElement;

use super::manager::Manager;
use super::schema::HostPortDefinition;
use super::schema::HostPortDefinitionImpl;
use super::schema::PortForward;
use super::schema::PortForwardStatus;
use super::sync_state::Fields;
use super::sync_state::SyncState;
use crate::api::client_address::ClientAddress;
use crate::assets::icons;
use crate::frontend::menu::menu;
use crate::frontend::remotes::Remote;
use crate::frontend::remotes_ui::show_remote;
use crate::portforward::schema::PortForwardState;
use crate::tiles::APP_COLLAPSIBLE_CONTENT;
use crate::tiles::signals::TilePtr;

terrazzo_css::import_style!(style, "port_forward.scss");
pub use style::TAG;

/// The UI for the port forward app.
#[html]
#[template(tag = div)]
pub fn port_forward(tile: TilePtr) -> XElement {
    let manager = Manager::new(tile);
    tag(class = style::OUTER, port_forward_impl(manager))
}

#[html]
fn port_forward_impl(manager: Manager) -> XElement {
    let tile = manager.tile();
    let port_forwards = manager.port_forwards().clone();
    div(
        class = style::INNER,
        key = "port-forward",
        div(
            class = style::HEADER,
            menu(tile.clone()),
            show_remote(tile.remote.clone()),
        ),
        show_port_forwards(manager, tile.remote.clone(), port_forwards),
    )
}

#[html]
#[template(tag = div)]
fn show_port_forwards(
    manager: Manager,
    #[signal] remote: Remote,
    #[signal] port_forwards: Arc<Vec<PortForward>>,
) -> XElement {
    manager.load_port_forwards(remote.clone());
    let port_forward_tags = port_forwards
        .iter()
        .map(|port_forward| show_port_forward(&manager, &remote, port_forward));
    let new_sync_state = XSignal::new("new sync-state", Default::default());
    tag(
        class = style::PORT_FORWARDS,
        class = APP_COLLAPSIBLE_CONTENT,
        port_forward_tags..,
        div(
            show_add_port_forward(new_sync_state.clone()),
            click = click_add_port_forward(manager, remote, new_sync_state),
        ),
    )
}

fn click_add_port_forward(
    manager: Manager,
    remote: Remote,
    new_sync_state: XSignal<SyncState>,
) -> impl Fn(web_sys::MouseEvent) {
    move |_| {
        manager.update(
            &remote,
            new_sync_state.clone(),
            Fields::all() - Fields::DELETE,
            |port_forwards| {
                let next_id = {
                    let ids = port_forwards.iter().map(|port_forward| port_forward.id);
                    ids.max().unwrap_or(0) + 1
                };
                let port_forwards = port_forwards.iter().cloned();
                let next = PortForward {
                    id: next_id,
                    ..PortForward::default()
                };
                port_forwards.chain(Some(next)).collect::<Vec<_>>().into()
            },
        );
    }
}

#[html]
#[template(tag = div)]
fn show_add_port_forward(#[signal] new_sync_state: SyncState) -> XElement {
    tag(
        class = style::ADD,
        div(img(src = new_sync_state.add_src())),
        "Add port forward",
    )
}

#[html]
fn show_port_forward(manager: &Manager, remote: &Remote, port_forward: &PortForward) -> XElement {
    let PortForward {
        id,
        from,
        to,
        state,
        checked: _,
    } = port_forward;
    let sync_state = XSignal::new("sync-state", SyncState::default());
    let params = ShowHostPortDefinition {
        manager,
        remote,
        sync_state: &sync_state,
        id: *id,
    };

    div(
        class = style::PORT_FORWARD,
        div(
            class = style::TITLE,
            show_status(sync_state.clone()),
            "Listen to traffic from\u{00A0}",
            port_forward.from.show(),
            "\u{00A0}and forward it to\u{00A0}",
            port_forward.to.show(),
            show_delete(
                manager.clone(),
                remote.clone(),
                *id,
                sync_state.clone(),
                sync_state.clone(),
            ),
        ),
        div(
            class = style::PORT_FORWARD_BODY,
            div(
                class = style::FROM,
                show_host_port_definition(params, "From", from, |old, new| {
                    Some(PortForward {
                        from: new,
                        ..old.clone()
                    })
                }),
            ),
            div(
                class = style::TO,
                show_host_port_definition(params, "To", to, |old, new| {
                    Some(PortForward {
                        to: new,
                        ..old.clone()
                    })
                }),
            ),
        ),
        show_active_checkbox(params, port_forward),
        show_state(state),
    )
}

#[html]
#[autoclone]
fn show_active_checkbox(params: ShowHostPortDefinition, port_forward: &PortForward) -> XElement {
    let ShowHostPortDefinition {
        manager,
        remote,
        sync_state,
        id,
    } = params;
    let checked = port_forward.checked;

    let toggle_status = move |event: web_sys::Event| {
        autoclone!(manager, remote);
        autoclone!(sync_state);
        let target = event.target().or_throw("targtet for toggle_status");
        let target: HtmlInputElement = target.dyn_into().or_throw("input for toggle_status");
        let checked = target.checked();
        manager.set(
            &remote,
            sync_state.clone(),
            id,
            Fields::ACTIVE,
            |port_forward| {
                Some(PortForward {
                    checked,
                    ..port_forward.clone()
                })
            },
        )
    };

    div(
        class = style::ACTIVE_CHECKBOX,
        label(r#for = format!("active-{id}"), "Active "),
        input(
            r#type = "checkbox",
            id = format!("active-{id}"),
            change = toggle_status,
            checked = checked.then(|| "checked".to_owned()),
        ),
    )
}

#[html]
fn show_state(state: &PortForwardState) -> XElement {
    let state = state.lock();
    let count = state.count;
    match &state.status {
        PortForwardStatus::Pending => div(class = style::PORT_FORWARD_STATUS, "Pending..."),
        PortForwardStatus::Up => div(class = style::PORT_FORWARD_STATUS, "Up: {count}"),
        PortForwardStatus::Offline => {
            if count == 0 {
                div(class = style::PORT_FORWARD_STATUS, "Offline")
            } else {
                div(
                    class = style::PORT_FORWARD_STATUS,
                    "Pending shutdown: {count}",
                )
            }
        }
        PortForwardStatus::Failed(error) => div(
            class = style::PORT_FORWARD_STATUS,
            span(style::color = "red", style::font_weight = "bold", "Error: "),
            "{error}",
        ),
    }
}

#[html]
#[template(tag = img)]
fn show_status(#[signal] sync_state: SyncState) -> XElement {
    tag(class = style::STATUS, src = sync_state.status_src())
}

#[autoclone]
#[html]
#[template(tag = img)]
fn show_delete(
    manager: Manager,
    remote: Remote,
    id: i32,
    sync_state_signal: XSignal<SyncState>,
    #[signal] sync_state: SyncState,
) -> XElement {
    tag(
        class = style::DELETE,
        style::visibility = sync_state.is_deleting().then_some("hidden"),
        src = icons::trash(),
        click = move |_| {
            autoclone!(remote);
            manager.update(
                &remote,
                sync_state_signal.clone(),
                Fields::DELETE,
                |port_forwards| {
                    port_forwards
                        .iter()
                        .filter(|&port_forward| port_forward.id != id)
                        .cloned()
                        .collect::<Vec<_>>()
                        .into()
                },
            );
        },
    )
}

#[derive(Clone, Copy)]
struct ShowHostPortDefinition<'t> {
    manager: &'t Manager,
    remote: &'t Remote,
    sync_state: &'t XSignal<SyncState>,
    id: i32,
}

declare_trait_aliias! {
    EditHostPortDefinition,
    FnOnce(&PortForward, HostPortDefinition) -> Option<PortForward> + Clone + 'static
}

#[autoclone]
#[html]
fn show_host_port_definition(
    params: ShowHostPortDefinition,
    endpoint: &'static str,
    host_port_definition: &HostPortDefinition,
    set: impl EditHostPortDefinition,
) -> XElement {
    let ShowHostPortDefinition {
        manager,
        remote,
        sync_state,
        id,
    } = params;
    let HostPortDefinitionImpl {
        forwarded_remote,
        host,
        port,
    } = &**host_port_definition;
    let port = *port;

    let set_remote = move |forwarded_remote| {
        autoclone!(manager, remote);
        autoclone!(host, set, sync_state);
        manager.set(
            &remote,
            sync_state.clone(),
            id,
            Fields::REMOTE,
            move |port_forward| {
                autoclone!(host, set);
                let new = HostPortDefinition::new(forwarded_remote, host.clone(), port);
                set(port_forward, new)
            },
        );
    };

    let set_host = move |event: web_sys::Event| {
        autoclone!(manager, remote);
        autoclone!(forwarded_remote, set, sync_state);
        let target = event.target().or_throw("targtet for set_host");
        let target: HtmlInputElement = target.dyn_into().or_throw("input for set_host");
        manager.set(
            &remote,
            sync_state.clone(),
            id,
            Fields::HOST,
            |port_forward| {
                autoclone!(forwarded_remote, set);
                let new = HostPortDefinition::new(
                    forwarded_remote,
                    target.value().trim().to_owned(),
                    port,
                );
                set(port_forward, new)
            },
        )
    };

    let set_port_value = move |port: u16| {
        autoclone!(manager, remote);
        autoclone!(forwarded_remote, host, set, sync_state);
        manager.set(
            &remote,
            sync_state.clone(),
            id,
            Fields::PORT,
            |port_forward| {
                autoclone!(forwarded_remote, host, set);
                let new = HostPortDefinition::new(forwarded_remote, host, port);
                set(port_forward, new)
            },
        )
    };
    let set_port = move |event: web_sys::Event| {
        autoclone!(set_port_value);
        let target = event.target().or_throw("target for set_port");
        let target: HtmlInputElement = target.dyn_into().or_throw("input for set_port");
        if let Ok(port) = target.value().trim().parse() {
            set_port_value(port);
        }
    };
    let show_listeners = endpoint == "To" && super::listeners::is_localhost(host);
    let port_input = (!show_listeners).then(|| {
        editable_port_input(
            format!("port-{endpoint}-{id}"),
            port,
            set_port.clone(),
            sync_state.clone(),
        )
    });
    let listener_picker = show_listeners.then(|| {
        listening_port_picker(
            format!("listeners-{endpoint}-{id}"),
            port,
            remote.clone(),
            forwarded_remote.clone(),
            host.clone(),
            set_port_value.clone(),
        )
    });

    div(
        class = style::HOST_PORT_DEFINITION,
        div(class = style::ENDPOINT, "{endpoint}"),
        div(
            class = style::REMOTE,
            label(r#for = format!("remote-{endpoint}-{id}"), "Remote: "),
            show_remote_select(
                format!("remote-{endpoint}-{id}"),
                manager.remotes(),
                forwarded_remote.clone(),
                set_remote,
            ),
        ),
        div(
            class = style::HOST,
            label(r#for = format!("host-{endpoint}-{id}"), "Host: "),
            input(
                r#type = "text",
                id = format!("host-{endpoint}-{id}"),
                value = host.to_owned(),
                change = set_host,
                keydown = move |_event| {
                    autoclone!(sync_state);
                    SyncState::incr_pending(sync_state.clone(), Fields::HOST)
                },
                blur = move |_event| {
                    autoclone!(sync_state);
                    SyncState::decr_pending(sync_state.clone(), Fields::HOST)
                },
                autocomplete = "off",
            ),
        ),
        port_input..,
        listener_picker..,
    )
}

#[autoclone]
#[html]
#[template(tag = div)]
fn editable_port_input(
    tag_id: String,
    port: u16,
    set: impl Fn(web_sys::Event) + Clone + 'static,
    sync_state: XSignal<SyncState>,
) -> XElement {
    tag(
        class = style::PORT,
        label(r#for = tag_id.clone(), "Port: "),
        input(
            r#type = "number",
            min = "1",
            max = "65535",
            id = tag_id,
            value = port.to_string(),
            change = set,
            keydown = move |_event| {
                autoclone!(sync_state);
                SyncState::incr_pending(sync_state.clone(), Fields::PORT)
            },
            blur = move |_event| {
                autoclone!(sync_state);
                SyncState::decr_pending(sync_state.clone(), Fields::PORT)
            },
            autocomplete = "off",
        ),
    )
}

#[autoclone]
#[html]
#[template(tag = div)]
fn listening_port_picker(
    tag_id: String,
    selected_port: u16,
    remote: ClientAddress,
    destination: ClientAddress,
    host: String,
    set: impl Fn(u16) + Clone + 'static,
) -> XElement {
    let ports = XSignal::new("listening-ports", Err("Loading listeners…"));
    let pending = Rc::new(Cell::new(false));
    let refresh: Rc<dyn Fn()> = Rc::new(move || {
        autoclone!(ports, pending, remote, destination, host);
        if pending.replace(true) {
            return;
        }
        spawn_local(async move {
            autoclone!(ports, pending, remote, destination, host);
            let result = super::listeners::listening_ports(remote, destination, host).await;
            ports.set(result.map_err(|_| "Listener discovery unavailable"));
            pending.set(false);
        });
    });
    refresh();
    tag(
        class = style::LISTENING_PORTS,
        label(r#for = tag_id.clone(), "Port:"),
        listening_port_select(tag_id, selected_port, ports.clone(), refresh, set),
    )
}

#[autoclone]
#[html]
#[template(tag = select)]
fn listening_port_select(
    tag_id: String,
    selected_port: u16,
    #[signal] ports: Result<Vec<super::listeners::ListeningPort>, &'static str>,
    refresh: Rc<dyn Fn()>,
    set: impl Fn(u16) + Clone + 'static,
) -> XElement {
    let placeholder = match &ports {
        Ok(ports) if ports.is_empty() => "No listening ports found",
        Ok(_) => "Choose a listening port…",
        Err(message) => *message,
    };
    let selected_port_is_listening = ports
        .as_ref()
        .is_ok_and(|ports| ports.iter().any(|listener| listener.port == selected_port));
    let selected_port_option = (!selected_port_is_listening).then(|| {
        option(
            value = selected_port.to_string(),
            "{selected_port} (not listening)",
        )
    });
    let selected_port_value = selected_port.to_string();
    let options = ports.unwrap_or_default().into_iter().map(|listener| {
        let label = listener
            .process_name
            .map(|process_name| format!("{} ({process_name})", listener.port))
            .unwrap_or_else(|| listener.port.to_string());
        option(value = listener.port.to_string(), "{label}")
    });
    tag(
        id = tag_id,
        aria_label = "Listening destination ports",
        after_render = move |select| {
            let select: &HtmlSelectElement = select.dyn_ref().or_throw("listener select");
            select.set_value(&selected_port_value);
        },
        focus = move |_| {
            autoclone!(refresh);
            refresh();
        },
        mousedown = move |_| {
            autoclone!(refresh);
            refresh();
        },
        change = move |event: web_sys::Event| {
            let select: HtmlSelectElement = event
                .target()
                .or_throw("listener target")
                .dyn_into()
                .or_throw("listener select");
            if let Ok(port) = select.value().parse() {
                set(port);
            }
        },
        option(
            value = "",
            selected = "selected",
            disabled = "disabled",
            "{placeholder}",
        ),
        selected_port_option..,
        options..,
    )
}

#[html]
#[template(tag = select)]
fn show_remote_select(
    tag_id: String,
    #[signal] remotes: Vec<ClientAddress>,
    selected: ClientAddress,
    set: impl Fn(ClientAddress) + Clone + 'static,
) -> XElement {
    let mut options = vec![];
    static LOCAL: &str = "Local";
    let mut selected_index = 0;
    options.push(option(value = "", "{LOCAL}"));
    for (i, remote) in remotes.iter().enumerate() {
        if *remote == selected {
            selected_index = options.len(); // Local is index 0
        }
        options.push(option(value = i.to_string(), "{remote}"))
    }
    if !selected.is_empty() && selected_index == 0 {
        // selected_index is "Local" but non-Local remote is selected
        selected_index = options.len();
        options.push(option(
            value = format!("{selected} (offline)"),
            "{selected} (offline)",
            after_render = |option| {
                let option: &HtmlOptionElement = option.dyn_ref().or_throw("option");
                option.set_disabled(true);
            },
        ));
    }
    tag(
        id = tag_id,
        change = move |ev: web_sys::Event| {
            let select = ev.target().or_throw("remote target");
            let select: web_sys::HtmlSelectElement = select.dyn_into().or_throw("remote select");
            let value = select.value();
            if value.is_empty() {
                set(ClientAddress::default());
            } else {
                let value: usize = value.parse().or_throw("remote index");
                set(remotes[value].clone());
            }
        },
        after_render = move |select| {
            let select: &HtmlSelectElement = select.dyn_ref().or_throw("select");
            select.set_selected_index(selected_index as i32);
        },
        options..,
    )
}
