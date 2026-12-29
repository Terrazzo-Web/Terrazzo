use std::rc::Rc;

use terrazzo::autoclone;
use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use wasm_bindgen::JsCast as _;
use web_sys::Event;
use web_sys::FocusEvent;
use web_sys::HtmlInputElement;
use web_sys::KeyboardEvent;

use super::style;
use crate::geometry::state::figure::Figure;

pub(super) fn figure_name(figure: Rc<dyn Figure>) -> XElement {
    let editing = XSignal::new(format!("edit-figure-name:{}", figure.id()), false);
    render(figure.clone(), figure.label().name.clone(), editing)
}

#[autoclone]
#[html]
#[template(tag = span)]
fn render(figure: Rc<dyn Figure>, #[signal] name: String, #[signal] mut editing: bool) -> XElement {
    let content = if editing {
        input(
            class = style::POINT_NAME_INPUT,
            r#type = "text",
            aria_label = format!("Name for {}", figure.id()),
            placeholder = format!("{:?}:{}", figure.kind(), figure.id().number()),
            value = name,
            autocomplete = "off",
            after_render = |element: &Element| {
                if let Some(input) = element.dyn_ref::<HtmlInputElement>() {
                    let _ = input.focus();
                    input.select();
                }
            },
            blur = move |event: FocusEvent| {
                autoclone!(figure, editing_mut);
                commit_name(&figure, &editing_mut, event.as_ref());
            },
            keydown = move |event: KeyboardEvent| {
                autoclone!(figure, editing_mut);
                if event.key() == "Enter" && !event.is_composing() {
                    event.prevent_default();
                    event.stop_propagation();
                    commit_name(&figure, &editing_mut, event.as_ref());
                }
            },
        )
    } else {
        let label = if name.is_empty() {
            format!("{:?}:{}", figure.kind(), figure.id().number())
        } else {
            name
        };
        span(
            class = style::POINT_NAME_LABEL,
            role = "button",
            tabindex = "0",
            title = "Click to rename figure",
            "{label}",
            click = move |_| {
                autoclone!(editing_mut);
                editing_mut.set(true);
            },
            keydown = move |event: KeyboardEvent| {
                autoclone!(editing_mut);
                if matches!(event.key().as_str(), "Enter" | " ") {
                    event.prevent_default();
                    editing_mut.set(true);
                }
            },
        )
    };
    tag(class = style::POINT_NAME_EDITOR, content)
}

fn commit_name(figure: &Rc<dyn Figure>, editing: &MutableSignal<bool>, event: &Event) {
    let Some(input) = event
        .current_target()
        .and_then(|target| target.dyn_into::<HtmlInputElement>().ok())
    else {
        return;
    };
    // Commit the name and leave edit mode in one refresh. A subsequent blur
    // after Enter repeats the same values and therefore has no further effect.
    let _batch = Batch::use_batch("Rename figure");
    figure.label().set_name(&input.value());
    editing.set(false);
}
