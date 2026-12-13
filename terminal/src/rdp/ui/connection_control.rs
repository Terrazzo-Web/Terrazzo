use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;

use super::ConnectionAction;
use super::style;
use crate::assets::icons;
use crate::rdp::client::RdpConnectionStatus;

#[html]
#[template(tag = button)]
pub(super) fn connection_control(
    #[signal] connected: bool,
    #[signal] busy: bool,
    #[signal] status: RdpConnectionStatus,
    connect: ConnectionAction,
) -> XElement {
    let status = XString::from(status);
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
        click = move |_| invoke_connection_action(&connect),
    )
}

#[html]
#[template(tag = div)]
pub(super) fn connect_overlay(
    #[signal] connected: bool,
    #[signal] busy: bool,
    #[signal] certificate: Option<String>,
    #[signal] status: RdpConnectionStatus,
    connect: ConnectionAction,
) -> XElement {
    let status = XString::from(status);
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
            click = move |_| invoke_connection_action(&connect),
        ),
    )
}

fn invoke_connection_action(connect: &ConnectionAction) {
    let action = connect.borrow().as_ref().cloned();
    if let Some(action) = action {
        action();
    }
}
