use std::cell::RefCell;
use std::rc::Rc;

use terrazzo::autoclone;
use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo::widgets::element_capture::ElementCapture;
use wasm_bindgen_futures::spawn_local;
use web_sys::HtmlCanvasElement;
use web_sys::HtmlInputElement;
use web_sys::KeyboardEvent;
use web_sys::PointerEvent;
use web_sys::WheelEvent;

use super::RdpConfig;
use super::RdpConfigPtr;
use super::client::Input;
use super::client::RdpClientPtr;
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
    let client = RdpClientPtr::new();
    let canvas = ElementCapture::<HtmlCanvasElement>::default();
    let connect = Connect::default();
    let lifetime = scopeguard::guard(client.clone(), |client| client.stop());
    tag(
        class = style::OUTER,
        settings(
            tile.clone(),
            tile.remote.clone(),
            tile.app_config.clone(),
            status,
            saving,
            client.clone(),
            canvas.clone(),
            connect.clone(),
        ),
        div(
            class = style::BODY,
            class = APP_COLLAPSIBLE_CONTENT,
            certificate_prompt(tile, client.clone(), client.certificate.clone()),
            div(
                class = style::VIEWPORT,
                desktop(canvas, client.clone()),
                connect_overlay(
                    client.connected.clone(),
                    client.busy.clone(),
                    client.certificate.clone(),
                    client.status.clone(),
                    connect,
                ),
            ),
        ),
        after_render = move |_| {
            let _keep = &lifetime;
        },
    )
}

// TODO: use intentio revealing names
type Connect = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

// TODO: use intentio revealing names, 'Field' is too generic. The fields in the Fields struct are good, e.g. it is clear that the host is the hostname to connect the RDP client to.
#[derive(Clone)]
struct Fields {
    host: ElementCapture<HtmlInputElement>,
    port: ElementCapture<HtmlInputElement>,
    username: ElementCapture<HtmlInputElement>,
    password: ElementCapture<HtmlInputElement>,
    original: RdpConfigPtr,
}

impl Fields {
    fn read(&self) -> Result<RdpConfigPtr, &'static str> {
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

// TODO: move to ui/settings.rs
#[autoclone]
#[html]
#[template(tag = div)]
fn settings(
    tile: TilePtr,
    #[signal] remote: Remote,
    #[signal] config: AppConfig,
    status: XSignal<XString>,
    saving: XSignal<bool>,
    client: RdpClientPtr,
    canvas: ElementCapture<HtmlCanvasElement>,
    connect: Connect,
) -> XElement {
    let config = config.rdp.unwrap_or_default();
    let fields = Fields {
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
                match fields.read() {
                    Ok(config) => client.start(remote.clone(), config, canvas.get()),
                    Err(error) => client.status.set(error),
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
                    let config = match fields.read() {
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

// TODO: move to ui/connection_control.rs
#[html]
#[template(tag = button)]
fn connection_control(
    #[signal] connected: bool,
    #[signal] busy: bool,
    #[signal] status: XString,
    connect: Connect,
) -> XElement {
    let (icon, action) = if connected {
        (icons::rdp_connected(), "Disconnect")
    } else if busy {
        (icons::rdp_disconnected(), "Cancel connection")
    } else {
        (icons::rdp_disconnected(), "Connect")
    };
    tag(
        r#type = "button",
        class = style::ICON_BUTTON,
        title = format!("{action}: {status}"),
        aria_label = action,
        img(src = icon, alt = ""),
        click = move |_| invoke_connect(&connect),
    )
}

#[html]
#[template(tag = div)]
fn connect_overlay(
    #[signal] connected: bool,
    #[signal] busy: bool,
    #[signal] certificate: Option<String>,
    #[signal] status: XString,
    connect: Connect,
) -> XElement {
    if connected || busy || certificate.is_some() {
        return tag();
    }
    tag(
        class = style::CONNECT_OVERLAY,
        button(
            class = style::CONNECT_BUTTON,
            r#type = "button",
            aria_label = "Connect to remote desktop",
            title = format!("Connect: {status}"),
            img(src = icons::rdp_connected(), alt = ""),
            click = move |_| invoke_connect(&connect),
        ),
    )
}

fn invoke_connect(connect: &Connect) {
    let action = connect.borrow().as_ref().cloned();
    if let Some(action) = action {
        action();
    }
}

#[html]
#[template(tag = div)]
fn certificate_prompt(
    tile: TilePtr,
    client: RdpClientPtr,
    #[signal] fingerprint: Option<String>,
) -> XElement {
    let Some(fingerprint) = fingerprint else {
        return tag();
    };
    let target = client.certificate_target();
    tag(
        class = style::CERTIFICATE,
        p(
            "The certificate for {target} is not trusted. Verify this SHA-256 fingerprint before trusting it:",
        ),
        code("{fingerprint}"),
        button(
            r#type = "button",
            "Trust certificate and connect",
            click = move |_| client.trust(tile.id),
        ),
    )
}

// TODO: move to ui/desktop.rs
#[autoclone]
#[html]
#[template(tag = canvas)]
fn desktop(canvas: ElementCapture<HtmlCanvasElement>, client: RdpClientPtr) -> XElement {
    tag(
        class = style::CANVAS,
        tabindex = "0",
        width = "1280",
        height = "720",
        aria_label = "Remote desktop",
        before_render = canvas.capture(),
        pointerdown = move |event: PointerEvent| {
            autoclone!(canvas, client);
            event.prevent_default();
            event.stop_propagation();
            canvas.with(|canvas| {
                let _ = canvas.focus();
                let _ = canvas.set_pointer_capture(event.pointer_id());
            });
            let (x, y) = coordinates(&canvas, event.client_x(), event.client_y());
            client.input(Input::Mouse {
                x,
                y,
                button: Some((event.button(), true)),
            });
        },
        pointermove = move |event: PointerEvent| {
            autoclone!(canvas, client);
            let (x, y) = coordinates(&canvas, event.client_x(), event.client_y());
            client.input(Input::Mouse { x, y, button: None });
        },
        pointerup = move |event: PointerEvent| {
            autoclone!(canvas, client);
            event.prevent_default();
            event.stop_propagation();
            let (x, y) = coordinates(&canvas, event.client_x(), event.client_y());
            client.input(Input::Mouse {
                x,
                y,
                button: Some((event.button(), false)),
            });
            canvas.with(|canvas| {
                let _ = canvas.release_pointer_capture(event.pointer_id());
            });
        },
        contextmenu = move |event: web_sys::MouseEvent| event.prevent_default(),
        keydown = move |event: KeyboardEvent| {
            autoclone!(client);
            event.prevent_default();
            event.stop_propagation();
            client.input(Input::Key {
                code: event.code(),
                key: event.key(),
                pressed: true,
            });
        },
        keyup = move |event: KeyboardEvent| {
            autoclone!(client);
            event.prevent_default();
            event.stop_propagation();
            client.input(Input::Key {
                code: event.code(),
                key: event.key(),
                pressed: false,
            });
        },
        blur = move |_| {
            autoclone!(client);
            client.input(Input::Release);
        },
        wheel = move |event: WheelEvent| {
            autoclone!(canvas, client);
            event.prevent_default();
            event.stop_propagation();
            let (x, y) = coordinates(&canvas, event.client_x(), event.client_y());
            client.input(Input::Wheel {
                x,
                y,
                delta: if event.delta_y() > 0.0 { -120 } else { 120 },
            });
        },
    )
}

fn coordinates(canvas: &ElementCapture<HtmlCanvasElement>, x: i32, y: i32) -> (u16, u16) {
    canvas.with(|canvas| {
        let rect = canvas.get_bounding_client_rect();
        let x = ((f64::from(x) - rect.left()) / rect.width() * f64::from(canvas.width()))
            .clamp(0.0, f64::from(canvas.width().saturating_sub(1)));
        let y = ((f64::from(y) - rect.top()) / rect.height() * f64::from(canvas.height()))
            .clamp(0.0, f64::from(canvas.height().saturating_sub(1)));
        (x as u16, y as u16)
    })
}
