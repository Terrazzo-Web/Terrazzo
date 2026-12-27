use std::rc::Rc;

use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo_css::import_style;

use crate::assets::icons;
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
    let can_delete = point.intersection.is_none();
    let creating_figures = point.intersection;
    let selection = diagram.selection();
    li(
        key = point_id.to_string(),
        class = style::POINT_ROW,
        data_selected_point_id = point_id.to_string(),
        div(
            class = style::POINT_DETAILS,
            point_name::point_name(point),
            creating_figures.and_then(|[first, second]| {
                let first = diagram.figure_label(first)?;
                let second = diagram.figure_label(second)?;
                Some(span(
                    class = style::INTERSECTION_FIGURES,
                    title = "Figures defining this intersection",
                    "{first} ∩ {second}",
                ))
            })..,
        ),
        button(
            class = style::DESELECT_POINT,
            r#type = "button",
            aria_label = format!("Deselect {point_id}"),
            title = "Remove from selection",
            img(
                class = style::ACTION_ICON,
                src = icons::close_tab(),
                alt = "",
                aria_hidden = "true",
            ),
            click = move |_| selection.deselect(point_id),
        ),
        can_delete.then(|| {
            button(
                class = style::DELETE_POINT,
                r#type = "button",
                aria_label = format!("Delete {point_id}"),
                title = "Delete point",
                img(
                    class = style::ACTION_ICON,
                    src = icons::trash(),
                    alt = "",
                    aria_hidden = "true",
                ),
                click = move |_| diagram.remove_point(point_id),
            )
        })..,
    )
}
