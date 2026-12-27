use std::rc::Rc;

use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo_css::import_style;

use super::XMLNS_SVG;
use crate::geometry::state::diagram::Diagram;
use crate::geometry::state::point::Point;
use crate::geometry::state::point::PointID;

import_style!(style, "actions.scss");

mod point_name;

#[template(tag = div)]
#[html]
pub(super) fn actions_panel(
    diagram: Rc<Diagram>,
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
                .filter_map(|point_id| diagram.point(*point_id))
                .map(|point| selected_point_row(diagram.clone(), point))
                .collect::<Vec<_>>()..,
        ),
    )
}

#[html]
fn selected_point_row(diagram: Rc<Diagram>, point: Point) -> XElement {
    let point_id = point.id;
    let selection = diagram.selection();
    li(
        key = point_id.to_string(),
        class = style::POINT_ROW,
        data_selected_point_id = point_id.to_string(),
        point_name::point_name(point),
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
        button(
            class = style::DELETE_POINT,
            r#type = "button",
            aria_label = format!("Delete {point_id}"),
            title = "Delete point",
            svg(
                xmlns = XMLNS_SVG,
                class = style::CROSS_ICON,
                width = "12",
                height = "12",
                aria_hidden = "true",
                line(xmlns = XMLNS_SVG, x1 = "1", y1 = "3", x2 = "11", y2 = "3"),
                line(xmlns = XMLNS_SVG, x1 = "4", y1 = "1", x2 = "8", y2 = "1"),
                line(xmlns = XMLNS_SVG, x1 = "3", y1 = "3", x2 = "3", y2 = "11"),
                line(xmlns = XMLNS_SVG, x1 = "9", y1 = "3", x2 = "9", y2 = "11"),
                line(xmlns = XMLNS_SVG, x1 = "3", y1 = "11", x2 = "9", y2 = "11"),
                line(xmlns = XMLNS_SVG, x1 = "6", y1 = "5", x2 = "6", y2 = "9"),
            ),
            click = move |_| diagram.remove_point(point_id),
        ),
    )
}
