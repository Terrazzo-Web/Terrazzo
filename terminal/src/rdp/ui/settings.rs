use std::rc::Rc;

use terrazzo::autoclone;
use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo::widgets::element_capture::ElementCapture;
use wasm_bindgen_futures::spawn_local;
use web_sys::HtmlCanvasElement;
use web_sys::HtmlInputElement;

use super::ConnectionAction;
use super::connection_control::connection_control;
use super::style;
use crate::assets::icons;
use crate::frontend::menu::menu;
use crate::frontend::remotes::Remote;
use crate::frontend::remotes_ui::show_remote;
use crate::rdp::RdpConfig;
use crate::rdp::RdpConfigPtr;
use crate::rdp::client::RdpClientPtr;
use crate::rdp::client::RdpConnectionStatus;
use crate::tiles::app::AppConfig;
use crate::tiles::signals::TilePtr;
use crate::tiles::ui::RootTree;

#[derive(Clone)]
struct RdpSettingsFields {
    host: ElementCapture<HtmlInputElement>,
    port: ElementCapture<HtmlInputElement>,
    username: ElementCapture<HtmlInputElement>,
    password: ElementCapture<HtmlInputElement>,
    original: RdpConfigPtr,
}

#[autoclone]
#[html]
#[template(tag = div)]
pub(super) fn settings(
    tile: TilePtr,
    #[signal] remote: Remote,
    #[signal] config: AppConfig,
    status: XSignal<XString>,
    saving: XSignal<bool>,
    client: RdpClientPtr,
    canvas: ElementCapture<HtmlCanvasElement>,
    connect: ConnectionAction,
) -> XElement {
    let config = config.rdp.unwrap_or_default();
    let fields = RdpSettingsFields {
        host: Default::default(),
        port: Default::default(),
        username: Default::default(),
        password: Default::default(),
        original: config.clone(),
    };
    *connect.borrow_mut() = Some(Rc::new({
        let fields = fields.clone();
        let client = client.clone();
        let canvas = canvas.clone();
        let remote = remote.clone();
        move || {
            if client.connected.get_value_untracked() || client.busy.get_value_untracked() {
                client.stop();
            } else {
                match fields.read_config() {
                    Ok(config) => client.start(remote.clone(), config, canvas.get()),
                    Err(error) => client.status.set(RdpConnectionStatus::Failed(error.into())),
                }
            }
        }
    }));
    tag(
        class = style::HEADER,
        menu(tile.clone()),
        div(
            class = style::CONTROLS,
            label(
                "Host ",
                input(
                    r#type = "text",
                    value = config.host.clone(),
                    before_render = fields.host.capture(),
                ),
            ),
            label(
                "Port ",
                input(
                    r#type = "number",
                    min = "1",
                    max = "65535",
                    value = config.port.to_string(),
                    before_render = fields.port.capture(),
                ),
            ),
            label(
                "Username ",
                input(
                    r#type = "text",
                    value = config.username.clone(),
                    autocomplete = "username",
                    before_render = fields.username.capture(),
                ),
            ),
            label(
                "Password ",
                input(
                    r#type = "password",
                    autocomplete = "new-password",
                    value = config.password.clone(),
                    before_render = fields.password.capture(),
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
                    autoclone!(tile, status, fields);
                    let config = match fields.read_config() {
                        Ok(config) => config,
                        Err(error) => {
                            status.set(error);
                            return;
                        }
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
            connection_control(
                client.connected.clone(),
                client.busy.clone(),
                client.status.clone(),
                connect,
            ),
            show_remote(tile.remote.clone()),
        ),
        save_status(status),
    )
}

impl RdpSettingsFields {
    fn read_config(&self) -> Result<RdpConfigPtr, &'static str> {
        let host = self.host.with(|e| e.value().trim().to_owned());
        let port = self
            .port
            .with(|e| e.value().parse::<u16>())
            .map_err(|_| "Enter a port between 1 and 65535")?;
        if host.is_empty() || port == 0 {
            return Err("Enter a host and a port between 1 and 65535");
        }
        let certificate_sha256 = if host == self.original.host && port == self.original.port {
            self.original.certificate_sha256.clone()
        } else {
            None
        };
        Ok(RdpConfig {
            host,
            port,
            username: self.username.with(|e| e.value()),
            password: self.password.with(|e| e.value()),
            certificate_sha256,
        }
        .into())
    }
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
