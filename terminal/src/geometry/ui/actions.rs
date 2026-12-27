use std::rc::Rc;

use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo_css::import_style;

use super::XMLNS_SVG;
use crate::geometry::state::point::PointID;
use crate::geometry::state::selection::PointSelection;

import_style!(style, "actions.scss");

#[template(tag = div)]
#[html]
pub(super) fn actions_panel(
    selection: Rc<PointSelection>,
    #[signal] selected_points: Vec<PointID>,
) -> XElement {
    tag(
        class = style::ACTIONS_CONTENT,
        h2("Selected points"),
        if selected_points.is_empty() {
            Some(p(class = style::HINT, "Click a point to select it."))
        } else {
            None
        }..,
        ul(
            class = style::POINT_LIST,
            aria_label = "Selected points",
            selected_points
                .iter()
                .map(|point_id| selected_point_row(selection.clone(), *point_id))
                .collect::<Vec<_>>()..,
        ),
    )
}

#[html]
fn selected_point_row(selection: Rc<PointSelection>, point_id: PointID) -> XElement {
    li(
        key = point_id.to_string(),
        class = style::POINT_ROW,
        data_selected_point_id = point_id.to_string(),
        span("{point_id}"),
        button(
            class = style::DESELECT_POINT,
            r#type = "button",
            aria_label = format!("Deselect {point_id}"),
            title = "Remove from selection",
            svg(
                xmlns = XMLNS_SVG,
                class = style::CROSS_ICON,
                width = "12",
                height = "12",
                aria_hidden = "true",
                line(xmlns = XMLNS_SVG, x1 = "2", y1 = "2", x2 = "10", y2 = "10"),
                line(xmlns = XMLNS_SVG, x1 = "10", y1 = "2", x2 = "2", y2 = "10"),
            ),
            click = move |_| selection.deselect(point_id),
        ),
    )
}
