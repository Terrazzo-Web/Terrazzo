//! Positions the hover preview; live content moves through the sticky-node renderer.
use std::cell::RefCell;

use terrazzo::autoclone;
use terrazzo::prelude::*;
use terrazzo::widgets::resize_event::ResizeEvent;
use terrazzo::widgets::sticky_node::StickyScope;
use wasm_bindgen::JsCast as _;
use web_sys::Element;
use web_sys::Event;
use web_sys::EventTarget;
use web_sys::HtmlElement;
use web_sys::Node;

thread_local! {
    static ACTIVE: RefCell<Option<Preview>> = const { RefCell::new(None) };
}

pub(super) fn hide() {
    // Restoring sticky content can update signals, so release the borrow first.
    let preview = ACTIVE.with_borrow_mut(Option::take);
    drop(preview);
}

#[autoclone]
pub(super) fn show(title: &Element, id: &str, previewing: XSignal<bool>) {
    hide();
    let mut preview = Preview {
        host: None,
        previewing,
        listeners: Vec::new(),
    };
    {
        let _scope = StickyScope::new();
        preview.previewing.set(true);
    }

    let window = web_sys::window().or_throw("preview window");
    let document = window.document().or_throw("preview document");
    let Some(host) = document
        .get_element_by_id(id)
        .and_then(|host| host.dyn_into::<HtmlElement>().ok())
    else {
        return;
    };
    if !title.is_connected() || !title.matches(":hover").unwrap_or(false) {
        return;
    }
    let Some(heading) = title.closest("li").ok().flatten() else {
        return;
    };
    let Some(pages) = heading
        .parent_element()
        .and_then(|titles| titles.parent_element())
        .and_then(|titles| titles.parent_element())
        .and_then(|tabs| tabs.last_element_child())
    else {
        return;
    };
    let area = pages.get_bounding_client_rect();
    let anchor = heading.get_bounding_client_rect();
    let width = window
        .inner_width()
        .or_throw("viewport width")
        .as_f64()
        .or_throw("numeric viewport width");
    let height = window
        .inner_height()
        .or_throw("viewport height")
        .as_f64()
        .or_throw("numeric viewport height");
    let left = anchor.left().min(width - area.width() / 2.0 - 4.0).max(4.0);
    let top = (anchor.bottom() + 6.0)
        .min(height - area.height() / 2.0 - 4.0)
        .max(4.0);
    for (name, value) in [
        ("width", area.width()),
        ("height", area.height()),
        ("left", left),
        ("top", top),
    ] {
        host.style()
            .set_property(name, &format!("{value}px"))
            .or_throw("position tab preview");
    }
    preview.host = Some(host.clone());
    if host.show_popover().is_err() {
        return;
    }

    for (event_type, capture) in [
        ("resize", false),
        ("scroll", true),
        ("dragstart", true),
        ("keydown", false),
    ] {
        let listener = Closure::new(move |event: Event| {
            autoclone!(host);
            // Scrolling inside the preview must not dismiss its own container.
            if event_type == "scroll"
                && event
                    .target()
                    .and_then(|target| target.dyn_into::<Node>().ok())
                    .is_some_and(|target| host.contains(Some(&target)))
            {
                return;
            }
            hide();
        });
        let target: EventTarget = window.clone().into();
        target
            .add_event_listener_with_callback_and_bool(
                event_type,
                listener.as_ref().unchecked_ref(),
                capture,
            )
            .or_throw("listen for preview dismissal");
        preview.listeners.push(Listener {
            target,
            event_type,
            capture,
            listener,
        });
    }
    ACTIVE.with_borrow_mut(|active| *active = Some(preview));
    ResizeEvent::signal().force(());
}

struct Preview {
    host: Option<HtmlElement>,
    previewing: XSignal<bool>,
    listeners: Vec<Listener>,
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.listeners.clear();
        if let Some(host) = &self.host
            && host.matches(":popover-open").unwrap_or(false)
        {
            let _ = host.hide_popover();
        }
        let _scope = StickyScope::new();
        self.previewing.set(false);
    }
}

struct Listener {
    target: EventTarget,
    event_type: &'static str,
    capture: bool,
    listener: Closure<dyn FnMut(Event)>,
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self.target.remove_event_listener_with_callback_and_bool(
            self.event_type,
            self.listener.as_ref().unchecked_ref(),
            self.capture,
        );
    }
}
