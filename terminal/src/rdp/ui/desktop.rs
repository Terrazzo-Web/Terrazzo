use terrazzo::autoclone;
use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo::widgets::element_capture::ElementCapture;
use web_sys::HtmlCanvasElement;
use web_sys::KeyboardEvent;
use web_sys::PointerEvent;
use web_sys::WheelEvent;

use super::style;
use crate::rdp::client::Input;
use crate::rdp::client::RdpClientPtr;

#[autoclone]
#[html]
#[template(tag = canvas)]
pub(super) fn desktop(canvas: ElementCapture<HtmlCanvasElement>, client: RdpClientPtr) -> XElement {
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
