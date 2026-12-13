use terrazzo::autoclone;
use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo::widgets::element_capture::ElementCapture;
use wasm_bindgen_futures::spawn_local;
use web_sys::HtmlInputElement;

use super::Config;
use crate::assets::icons;
use crate::frontend::menu::menu;
use crate::frontend::remotes::Remote;
use crate::frontend::remotes_ui::show_remote;
use crate::tiles::APP_COLLAPSIBLE_CONTENT;
use crate::tiles::app::AppConfig;
use crate::tiles::signals::TilePtr;
use crate::tiles::ui::RootTree;

terrazzo_css::import_style!(style, "rdp.scss");

#[html]
#[template(tag = div)]
pub fn rdp(tile: TilePtr) -> XElement {
    let status = XSignal::new("rdp-save-status", XString::from(""));
    let saving = XSignal::new("rdp-saving", false);
    let connected = XSignal::new("rdp-connected", false);
    tag(
        class = style::OUTER,
        settings(
            tile.clone(),
            tile.remote.clone(),
            tile.app_config.clone(),
            status,
            saving,
            connected,
        ),
        div(
            class = style::BODY,
            class = APP_COLLAPSIBLE_CONTENT,
            "Remote desktop connection is not implemented yet.",
        ),
    )
}

#[autoclone]
#[html]
#[template(tag = div)]
fn settings(
    tile: TilePtr,
    #[signal] remote: Remote,
    #[signal] config: AppConfig,
    status: XSignal<XString>,
    saving: XSignal<bool>,
    connected: XSignal<bool>,
) -> XElement {
    let config = config.rdp.unwrap_or_default();
    let host = ElementCapture::<HtmlInputElement>::default();
    let port = ElementCapture::<HtmlInputElement>::default();
    let username = ElementCapture::<HtmlInputElement>::default();
    let password = ElementCapture::<HtmlInputElement>::default();

    tag(
        class = style::HEADER,
        menu(tile.clone()),
        div(
            class = style::CONTROLS,
            label(
                "Host ",
                input(
                    r#type = "text",
                    value = config.host,
                    before_render = host.capture(),
                ),
            ),
            label(
                "Port ",
                input(
                    r#type = "number",
                    min = "1",
                    max = "65535",
                    value = config.port.to_string(),
                    before_render = port.capture(),
                ),
            ),
            label(
                "Username ",
                input(
                    r#type = "text",
                    value = config.username,
                    autocomplete = "username",
                    before_render = username.capture(),
                ),
            ),
            label(
                "Password ",
                input(
                    r#type = "password",
                    autocomplete = "new-password",
                    value = config.password,
                    before_render = password.capture(),
                ),
            ),
        ),
        div(
            class = style::ACTIONS,
            button(
                r#type = "button",
                class = style::ICON_BUTTON,
                aria_label = "Save settings",
                title %= save_title(status.clone()),
                disabled %= is_saving(saving.clone()),
                img(src = icons::rdp_save(), alt = ""),
                click = move |_| {
                    autoclone!(tile, status);
                    let host = host.with(|e| e.value());
                    let port = port.with(|e| e.value().parse::<u16>());
                    let username = username.with(|e| e.value());
                    let value = password.with(|e| e.value());
                    let Ok(port) = port else {
                        status.set("Enter a port between 1 and 65535");
                        return;
                    };
                    if host.trim().is_empty() || port == 0 {
                        status.set("Enter a host and a port between 1 and 65535");
                        return;
                    }
                    let config = Config {
                        host: host.trim().to_owned(),
                        port,
                        username,
                        password: value,
                    };
                    let id = tile.id;
                    saving.set(true);
                    status.set("Saving…");
                    spawn_local(async move {
                        autoclone!(remote, status, saving);
                        match crate::tiles::api::set_rdp_config(id, remote, config).await {
                            Ok(tree) => {
                                status.set("Saved");
                                RootTree::update(Ok::<_, server_fn::ServerFnError>(tree));
                            }
                            Err(error) => status.set(format!("Save failed: {error}")),
                        }
                        saving.set(false);
                    });
                },
            ),
            connection_control(connected, status.clone()),
            show_remote(tile.remote.clone()),
        ),
        save_status(status),
    )
}

#[template(wrap = true)]
fn is_saving(#[signal] saving: bool) -> XAttributeValue {
    saving.then_some("disabled")
}

#[html]
#[template(tag = span)]
fn save_status(#[signal] status: XString) -> XElement {
    tag(class = style::STATUS, role = "status", "{status}")
}

#[template(wrap = true)]
fn save_title(#[signal] status: XString) -> XAttributeValue {
    if status.is_empty() {
        "Save settings".into()
    } else {
        status
    }
}

#[html]
#[template(tag = button)]
fn connection_control(#[signal] mut connected: bool, status: XSignal<XString>) -> XElement {
    let (icon, action) = if connected {
        (icons::rdp_connected(), "Disconnect")
    } else {
        (icons::rdp_disconnected(), "Connect")
    };
    tag(
        r#type = "button",
        class = style::ICON_BUTTON,
        title = action,
        aria_label = action,
        img(src = icon, alt = ""),
        click = move |_| {
            if connected {
                connected_mut.set(false);
            } else {
                status.set("RDP connection is not implemented yet.");
            }
        },
    )
}
