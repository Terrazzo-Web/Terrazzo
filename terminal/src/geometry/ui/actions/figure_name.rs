use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::time::Duration;

use terrazzo::autoclone;
use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo::widgets::cancellable::Cancellable;
use terrazzo::widgets::debounce::DoDebounce as _;
use wasm_bindgen::JsCast as _;
use web_sys::Event;
use web_sys::FocusEvent;
use web_sys::HtmlInputElement;
use web_sys::HtmlSelectElement;
use web_sys::InputEvent;
use web_sys::KeyboardEvent;
use web_sys::MouseEvent;

use super::style;
use crate::geometry::state::diagram::Diagram;
use crate::geometry::state::figure::Figure;
use crate::geometry::state::figure::FigureID;
use crate::geometry::state::figure::FigureKind;
use crate::geometry::state::figure::FigureStyle;
use crate::geometry::ui::XMLNS_SVG;

static NEXT_EDITOR: AtomicUsize = AtomicUsize::new(0);

struct Editor {
    diagram: Rc<Diagram>,
    figure: Option<Rc<dyn Figure>>,
    binding: XSignal<XSignal<FigureStyle>>,
}

pub(super) fn figure_name(diagram: Rc<Diagram>, figure: Rc<dyn Figure>) -> XElement {
    editor(Rc::new(Editor {
        diagram,
        binding: figure.appearance().clone(),
        figure: Some(figure),
    }))
}

pub(super) fn named_style(diagram: Rc<Diagram>, appearance: XSignal<FigureStyle>) -> XElement {
    editor(Rc::new(Editor {
        diagram,
        figure: None,
        binding: XSignal::new("saved-style-editor", appearance),
    }))
}

#[html]
fn editor(editor: Rc<Editor>) -> XElement {
    let id = format!(
        "figure-editor-{}",
        NEXT_EDITOR.fetch_add(1, Ordering::Relaxed)
    );
    span(
        class = style::POINT_NAME_EDITOR,
        if let Some(figure) = &editor.figure {
            name_button(
                figure.id(),
                figure.kind(),
                figure.label().name.clone(),
                id.clone(),
            )
        } else {
            style_button(editor.binding.get_value_untracked(), id.clone())
        },
        editor_popup(editor.clone(), id, editor.binding.clone()),
    )
}

#[template(tag = button)]
#[html]
fn style_button(#[signal] appearance: FigureStyle, editor_id: String) -> XElement {
    let name = appearance.name;
    tag(
        r#type = "button",
        class = style::POINT_NAME_LABEL,
        class = style::FIGURE_EDITOR_TRIGGER,
        popovertarget = editor_id,
        aria_haspopup = "dialog",
        title = "Edit named figure style",
        "{name}",
        click = position_editor,
    )
}

#[template(tag = div)]
#[html]
fn editor_popup(
    editor: Rc<Editor>,
    id: String,
    #[signal] binding: XSignal<FigureStyle>,
) -> XElement {
    let label = if editor.figure.is_some() {
        "Figure name and style"
    } else {
        "Named figure style"
    };
    tag(
        id = id,
        popover = "auto",
        role = "dialog",
        aria_label = label,
        class = style::FIGURE_EDITOR,
        editor_fields(editor, binding),
    )
}

#[template(tag = div)]
#[html]
fn editor_fields(editor: Rc<Editor>, #[signal] appearance: FigureStyle) -> XElement {
    tag(
        editor.figure.as_ref().map(|figure| {
            value_input(
                editor.clone(),
                Field::Name,
                figure.label().name.get_value_untracked(),
            )
        })..,
        style_field(editor.clone(), Field::StyleName, &appearance),
        [
            Field::LineColor,
            Field::FillColor,
            Field::Thickness,
            Field::LinePattern,
            Field::Opacity,
        ]
        .into_iter()
        .map(|field| style_field(editor.clone(), field, &appearance))
        .collect::<Vec<_>>()..,
    )
}

#[template(tag = button)]
#[html]
fn name_button(
    id: FigureID,
    kind: FigureKind,
    #[signal] name: String,
    editor_id: String,
) -> XElement {
    let label = if name.is_empty() {
        format!("{kind:?}:{}", id.number())
    } else {
        name
    };
    tag(
        r#type = "button",
        class = style::POINT_NAME_LABEL,
        class = style::FIGURE_EDITOR_TRIGGER,
        popovertarget = editor_id,
        aria_haspopup = "dialog",
        title = "Edit figure name and style",
        "{label}",
        click = position_editor,
    )
}

/// The native popover escapes the scrolling action panel's clipping and
/// handles outside clicks, Escape, and opening another figure's editor.
fn position_editor(event: MouseEvent) {
    let Some(button) = event
        .current_target()
        .and_then(|target| target.dyn_into::<Element>().ok())
    else {
        return;
    };
    let Some(editor) = button.next_element_sibling() else {
        return;
    };
    let Some(window) = web_sys::window() else {
        return;
    };
    let bounds = button.get_bounding_client_rect();
    let width = window
        .inner_width()
        .ok()
        .and_then(|value| value.as_f64())
        .unwrap_or(800.0);
    let height = window
        .inner_height()
        .ok()
        .and_then(|value| value.as_f64())
        .unwrap_or(600.0);
    // Prefer the canvas side of the panel so the popover does not cover
    // other figure names when switching between their editors.
    let left = if bounds.left() >= 256.0 {
        bounds.left() - 248.0
    } else if bounds.right() + 248.0 <= width {
        bounds.right() + 8.0
    } else {
        bounds.left().min(width - 248.0).max(8.0)
    };
    let top = bounds.top().min(height - 310.0).max(8.0);
    let _ = editor.set_attribute("style", &format!("left: {left}px; top: {top}px;"));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Name,
    StyleName,
    LineColor,
    FillColor,
    Thickness,
    LinePattern,
    Opacity,
}

impl Field {
    fn label(self) -> &'static str {
        match self {
            Self::Name => "Figure name",
            Self::StyleName => "Style name",
            Self::LineColor => "Line color",
            Self::FillColor => "Fill color",
            Self::Thickness => "Thickness",
            Self::LinePattern => "Line pattern",
            Self::Opacity => "Opacity",
        }
    }

    fn presets(self) -> &'static [&'static str] {
        match self {
            Self::Name | Self::StyleName => &[],
            Self::LineColor | Self::FillColor => &[
                "none",
                "black",
                "white",
                "red",
                "orange",
                "gold",
                "green",
                "teal",
                "blue",
                "navy",
                "purple",
                "pink",
                "gray",
                "transparent",
                "#2563eb",
                "rgb(37 99 235)",
                "hsl(220 83% 53%)",
                "oklch(0.55 0.2 260)",
            ],
            Self::Thickness => &["0.5", "1", "1.5", "2", "3", "4", "6", "8", "12"],
            Self::LinePattern => &[
                "solid", "dashed", "dotted", "dash-dot", "4 2", "8 4", "10 3 2 3", "5% 2%",
            ],
            Self::Opacity => &["1", "0.9", "0.75", "0.5", "0.25", "0.1", "0", "50%"],
        }
    }

    fn value(self, appearance: &FigureStyle) -> &str {
        match self {
            Self::Name => "",
            Self::StyleName => &appearance.name,
            Self::LineColor => &appearance.line_color,
            Self::FillColor => &appearance.fill_color,
            Self::Thickness => &appearance.thickness,
            Self::LinePattern => &appearance.line_pattern,
            Self::Opacity => &appearance.opacity,
        }
    }

    fn set(self, appearance: &mut FigureStyle, value: String) {
        let destination = match self {
            Self::Name | Self::StyleName => return,
            Self::LineColor => &mut appearance.line_color,
            Self::FillColor => &mut appearance.fill_color,
            Self::Thickness => &mut appearance.thickness,
            Self::LinePattern => &mut appearance.line_pattern,
            Self::Opacity => &mut appearance.opacity,
        };
        *destination = value;
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Name => "",
            Self::StyleName => "M3 4h12l6 8-8 9L3 11V4Zm5 4h.01",
            Self::LineColor => "M4 17 16 5l3 3L7 20H4v-3ZM3 23h18",
            Self::FillColor => "m4 12 8-8 8 8-8 8-8-8ZM8 2l10 10M4 12h16M21 16v4",
            Self::Thickness => "M3 5h18M3 10h18M3 14h18M3 15h18M3 19h18M3 20h18M3 21h18",
            Self::LinePattern => "M2 5h20M2 12h5m5 0h5m4 0h1M2 19h1m4 0h1m4 0h1m4 0h1m4 0h1",
            Self::Opacity => "M3 3h18v18H3V3Zm0 0 18 18M3 9l12 12M3 15l6 6M9 3l12 12M15 3l6 6",
        }
    }
}

#[html]
fn style_field(editor: Rc<Editor>, field: Field, appearance: &FigureStyle) -> XElement {
    div(
        class = style::FIGURE_STYLE_FIELD,
        title = field.label(),
        svg(
            xmlns = XMLNS_SVG,
            class = style::FIGURE_STYLE_ICON,
            viewBox = "0 0 24 24",
            aria_hidden = "true",
            icon_path(field.icon()),
        ),
        value_input(editor, field, field.value(appearance).to_owned()),
    )
}

#[template(tag = path)]
#[html]
fn icon_path(data: &'static str) -> XElement {
    tag(xmlns = XMLNS_SVG, d = data)
}

fn input_value(event: &Event) -> Option<String> {
    let input = event
        .current_target()?
        .dyn_into::<HtmlInputElement>()
        .ok()?;
    Some(input.value())
}

fn commit_value(editor: &Editor, field: Field, value: &str) {
    let value = value.trim();
    if field == Field::Name {
        if let Some(figure) = &editor.figure {
            figure.label().set_name(value);
        }
        return;
    }
    let appearance = editor.binding.get_value_untracked();
    if field == Field::StyleName {
        if let Some(figure) = &editor.figure {
            editor.diagram.set_figure_style(figure.as_ref(), value);
        } else {
            editor.diagram.rename_style(&appearance, value);
        }
        return;
    }
    let value = if value.is_empty() {
        field.value(&FigureStyle::default()).to_owned()
    } else {
        value.to_owned()
    };
    appearance.update(|current| {
        let mut next = current.clone();
        field.set(&mut next, value);
        (next != *current).then_some(next)
    });
}

#[autoclone]
#[html]
fn value_input(editor: Rc<Editor>, field: Field, value: String) -> XElement {
    let delay = Duration::from_millis(100).cancellable();
    let preview = delay.wrap({
        let editor = editor.clone();
        move |value: String| commit_value(&editor, field, &value)
    });
    let autofocus = field == Field::Name || (field == Field::StyleName && editor.figure.is_none());
    let placeholder = editor
        .figure
        .as_ref()
        .filter(|_| field == Field::Name)
        .map(|figure| figure.id().to_string());
    let styles = editor
        .diagram
        .figures
        .get_value_untracked()
        .borrow()
        .styles
        .clone();
    span(
        class = style::FIGURE_STYLE_VALUE,
        input(
            class = style::POINT_NAME_INPUT,
            r#type = "text",
            aria_label = field.label(),
            autofocus = autofocus.then_some("autofocus"),
            autocomplete = "off",
            value = value.clone(),
            placeholder = placeholder,
            after_render = move |element: &Element| {
                // Shared style edits and selection update unfocused controls;
                // leave partially typed input and its caret alone.
                let active = element
                    .owner_document()
                    .and_then(|document| document.active_element());
                if active.as_ref() != Some(element)
                    && let Some(input) = element.dyn_ref::<HtmlInputElement>()
                    && input.value() != value
                {
                    input.set_value(&value);
                }
            },
            input = move |event: InputEvent| {
                autoclone!(delay);
                delay.cancel();
                if field != Field::StyleName
                    && !event.is_composing()
                    && let Some(value) = input_value(event.as_ref())
                {
                    preview(value);
                }
            },
            blur = move |event: FocusEvent| {
                autoclone!(editor, delay);
                delay.cancel();
                if let Some(value) = input_value(event.as_ref()) {
                    commit_value(&editor, field, &value);
                }
            },
            keydown = move |event: KeyboardEvent| {
                autoclone!(editor, delay);
                if event.key() == "Enter" && !event.is_composing() {
                    event.stop_propagation();
                    delay.cancel();
                    if let Some(value) = input_value(event.as_ref()) {
                        commit_value(&editor, field, &value);
                    }
                }
            },
        ),
        (field != Field::Name).then(|| preset_select(editor, field, styles, delay))..,
    )
}

#[template(tag = select)]
#[html]
fn preset_select(
    editor: Rc<Editor>,
    field: Field,
    #[signal] styles: BTreeMap<String, XSignal<FigureStyle>>,
    delay: Cancellable<Duration>,
) -> XElement {
    let presets: Vec<String> = if field == Field::StyleName {
        styles.keys().cloned().collect()
    } else {
        field
            .presets()
            .iter()
            .map(|value| (*value).to_owned())
            .collect()
    };
    tag(
        class = style::FIGURE_PRESETS,
        aria_label = format!("{} presets", field.label()),
        title = "Choose a preset",
        option(value = "", disabled = "disabled", selected = "selected", ""),
        presets
            .iter()
            .map(|value| option(value = value.clone(), "{value}"))
            .collect::<Vec<_>>()..,
        change = move |event: Event| {
            let Some(select) = event
                .current_target()
                .and_then(|target| target.dyn_into::<HtmlSelectElement>().ok())
            else {
                return;
            };
            let value = select.value();
            if let Some(input) = select
                .previous_element_sibling()
                .and_then(|element| element.dyn_into::<HtmlInputElement>().ok())
            {
                input.set_value(&value);
                let _ = input.focus();
            }
            delay.cancel();
            commit_value(&editor, field, &value);
            select.set_value("");
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::state::diagram::Diagram;
    use crate::geometry::state::figure::segment::Segment;
    use crate::geometry::state::point::Position;

    #[test]
    fn custom_values_commit_independently_and_empty_values_restore_defaults() {
        let diagram = Rc::new(Diagram::new());
        let a = diagram.add_point(Position::default(), None);
        let b = diagram.add_point(Position { x: 100.0, y: 0.0 }, None);
        let figure: Rc<dyn Figure> = Rc::new(Segment::new(FigureID::new(), diagram.clone(), a, b));
        let editor = Editor {
            diagram,
            binding: figure.appearance().clone(),
            figure: Some(figure.clone()),
        };
        for (field, value) in [
            (Field::LineColor, "oklch(0.55 0.2 260)"),
            (Field::FillColor, "rgb(20 30 40 / 25%)"),
            (Field::Thickness, "2.5px"),
            (Field::LinePattern, "10, 3, 2, 3"),
            (Field::Opacity, "75%"),
        ] {
            commit_value(&editor, field, &format!(" {value} "));
            assert_eq!(
                field.value(
                    &figure
                        .appearance()
                        .get_value_untracked()
                        .get_value_untracked()
                ),
                value
            );
        }
        let current = figure
            .appearance()
            .get_value_untracked()
            .get_value_untracked();
        assert_eq!(current.line_color, "oklch(0.55 0.2 260)");
        assert_eq!(current.fill_color, "rgb(20 30 40 / 25%)");
        assert_eq!(current.thickness, "2.5px");
        assert_eq!(current.line_pattern, "10, 3, 2, 3");
        assert_eq!(current.opacity, "75%");
        commit_value(&editor, Field::Opacity, "0.5");
        assert_eq!(
            figure
                .appearance()
                .get_value_untracked()
                .get_value_untracked()
                .opacity,
            "0.5"
        );
        commit_value(&editor, Field::Thickness, "");
        assert_eq!(
            figure
                .appearance()
                .get_value_untracked()
                .get_value_untracked()
                .thickness,
            "1"
        );
    }
}
