use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;

use super::super::selection_rectangle::SelectionRectangle;
use super::style;

#[template(tag = rect)]
#[html]
pub(super) fn selection_rectangle(#[signal] rectangle: Option<SelectionRectangle>) -> XElement {
    let visible = rectangle.is_some();
    let rectangle = rectangle.unwrap_or_default();
    tag(
        xmlns = "http://www.w3.org/2000/svg",
        class = style::SELECTION_RECTANGLE,
        class = (!visible).then_some(style::HIDDEN),
        class = rectangle.invert.then_some(style::INVERTED),
        x = rectangle.x().to_string(),
        y = rectangle.y().to_string(),
        width = rectangle.width().to_string(),
        height = rectangle.height().to_string(),
    )
}
