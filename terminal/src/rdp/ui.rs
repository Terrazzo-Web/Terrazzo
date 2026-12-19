use std::cell::RefCell;
use std::rc::Rc;

use connection_control::connect_overlay;
use desktop::desktop;
use settings::settings;
use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo::widgets::element_capture::ElementCapture;
use web_sys::HtmlCanvasElement;

use super::client::RdpClientPtr;
use crate::tiles::APP_COLLAPSIBLE_CONTENT;
use crate::tiles::signals::TilePtr;

mod connection_control;
mod desktop;
mod settings;

terrazzo_css::import_style!(style, "rdp.scss");

/// The latest settings-bound connect/disconnect action shared by both buttons.
type ConnectionAction = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

/// Renders the settings header, certificate prompt, and remote desktop canvas.
#[html]
#[template(tag = div)]
pub fn rdp(tile: TilePtr) -> XElement {
    let status = XSignal::new("rdp-save-status", XString::from(""));
    let saving = XSignal::new("rdp-saving", false);
    let client = RdpClientPtr::new();
    let canvas = ElementCapture::<HtmlCanvasElement>::default();
    let connect = ConnectionAction::default();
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
            clipboard_prompt(
                client.clone(),
                client.clipboard_error.clone(),
                client.clipboard_text.clone(),
            ),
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

#[html]
#[template(tag = div)]
fn clipboard_prompt(
    client: RdpClientPtr,
    #[signal] error: Option<XString>,
    #[signal] text: Option<String>,
) -> XElement {
    let Some(error) = error else {
        return tag();
    };
    let copy = text.map(|_| {
        button(
            r#type = "button",
            "Copy remote text",
            click = move |_| client.copy_remote_text(),
        )
    });
    tag(
        class = style::CERTIFICATE,
        role = "status",
        span("{error}"),
        copy..,
    )
}
