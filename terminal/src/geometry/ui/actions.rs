use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use terrazzo::autoclone;
use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo_css::import_style;

use crate::assets::icons;
use crate::geometry::state::diagram::Diagram;
use crate::geometry::state::figure::Figure;
use crate::geometry::state::figure::FigureKind;
use crate::geometry::state::figure::FigureStyle;
use crate::geometry::state::figure::circle::Circle;
use crate::geometry::state::figure::line::Line;
use crate::geometry::state::figure::segment::Segment;
use crate::geometry::state::figures::Figures;
use crate::geometry::state::point::Point;
use crate::geometry::state::point::PointID;

import_style!(style, "actions.scss");

mod figure_name;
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
        selected_points
            .is_empty()
            .then(|| styles_overview(diagram.clone(), diagram.figures.clone()))..,
        figure_controls(
            diagram.clone(),
            diagram.selection().selected_points.clone(),
            diagram.figures.clone(),
        ),
    )
}

#[html]
fn selected_point_row(diagram: Rc<Diagram>, point: Point) -> XElement {
    let point_id = point.id;
    let can_delete = point.intersection.is_none();
    let creating_figures = point.intersection;
    let selection = diagram.selection();
    let panel_hovered_point = selection.panel_hovered_point.clone();
    let clear_panel_hovered_point = panel_hovered_point.clone();
    li(
        key = point_id.to_string(),
        class = style::POINT_ROW,
        data_selected_point_id = point_id.to_string(),
        mouseenter = move |_| panel_hovered_point.set(Some(point_id)),
        mouseleave = move |_| {
            clear_panel_hovered_point
                .update(|hovered| (*hovered == Some(point_id)).then_some(None));
        },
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

#[template(tag = div)]
#[html]
fn figure_controls(
    diagram: Rc<Diagram>,
    #[signal] selected_points: Vec<PointID>,
    #[signal] figures: Rc<RefCell<Figures>>,
) -> XElement {
    if selected_points.len() < 2
        || selected_points
            .iter()
            .any(|point| diagram.point(*point).is_none())
    {
        return tag();
    }
    tag(
        h2("Figures"),
        [FigureKind::Line, FigureKind::Segment, FigureKind::Circle]
            .into_iter()
            .map(|kind| figure_group(diagram.clone(), &figures.borrow(), &selected_points, kind))
            .collect::<Vec<_>>()..,
    )
}

#[html]
fn figure_group(
    diagram: Rc<Diagram>,
    figures: &Figures,
    selected_points: &[PointID],
    kind: FigureKind,
) -> XElement {
    let existing = figures
        .values()
        .map(XSignal::get_value_untracked)
        .filter(|figure| {
            figure.kind() == kind
                && figure
                    .points()
                    .iter()
                    .all(|id| selected_points.contains(id))
        })
        .map(|figure| figure_row(diagram.clone(), figure))
        .collect::<Vec<_>>();
    section(
        class = style::FIGURE_GROUP,
        h3("{kind:?}s"),
        ul(class = style::POINT_LIST, existing..),
        match selected_points {
            [first, second] => {
                let defining_points = [*first, *second];
                let mut buttons = vec![create_figure_button(
                    diagram.clone(),
                    defining_points,
                    kind,
                    false,
                )];
                if kind == FigureKind::Circle {
                    buttons.push(create_figure_button(diagram, defining_points, kind, true));
                }
                buttons
            }
            _ => vec![],
        }..,
    )
}

#[autoclone]
#[html]
fn figure_row(diagram: Rc<Diagram>, figure: Rc<dyn Figure>) -> XElement {
    let kind = figure.kind();
    let id = figure.id();
    let hovered = diagram.hovered_figure.clone();
    li(
        key = id.to_string(),
        class = style::POINT_ROW,
        mouseenter = move |_| {
            autoclone!(hovered);
            hovered.set(Some(id));
        },
        mouseleave = move |_| {
            autoclone!(hovered);
            hovered.set(None);
        },
        span(
            class = style::POINT_DETAILS,
            figure_name::figure_name(diagram.clone(), figure),
        ),
        button(
            class = style::DELETE_POINT,
            r#type = "button",
            aria_label = format!("Delete {kind:?}:{}", id.number()),
            img(class = style::ACTION_ICON, src = icons::trash(), alt = ""),
            click = move |_| {
                autoclone!(diagram);
                diagram.hovered_figure.set(None);
                diagram.remove_figure(id);
            },
        ),
    )
}

#[template(tag = div)]
#[html]
fn styles_overview(diagram: Rc<Diagram>, #[signal] figures: Rc<RefCell<Figures>>) -> XElement {
    let styles = figures.borrow().styles.clone();
    tag(named_styles(diagram, figures, styles))
}

#[template(tag = div)]
#[html]
fn named_styles(
    diagram: Rc<Diagram>,
    figures: Rc<RefCell<Figures>>,
    #[signal] styles: BTreeMap<String, XSignal<FigureStyle>>,
) -> XElement {
    tag(
        h2("Styles"),
        styles.is_empty().then(|| {
            p(
                class = style::HINT,
                "Name a figure's style to save it here.",
            )
        })..,
        styles
            .iter()
            .map(|(name, appearance)| {
                let members = figures
                    .borrow()
                    .values()
                    .map(XSignal::get_value_untracked)
                    .filter(|figure| {
                        figure
                            .appearance()
                            .get_value_untracked()
                            .get_value_untracked()
                            .name
                            == *name
                    })
                    .map(|figure| figure_row(diagram.clone(), figure))
                    .collect::<Vec<_>>();
                section(
                    key = name.clone(),
                    class = style::FIGURE_GROUP,
                    aria_label = format!("Style {name}"),
                    data_named_style = name.clone(),
                    h3(figure_name::named_style(
                        diagram.clone(),
                        appearance.clone(),
                    )),
                    ul(
                        class = style::POINT_LIST,
                        aria_label = format!("Figures using {name}"),
                        members..,
                    ),
                )
            })
            .collect::<Vec<_>>()..,
    )
}

#[html]
fn create_figure_button(
    diagram: Rc<Diagram>,
    mut defining_points: [PointID; 2],
    kind: FigureKind,
    reverse: bool,
) -> XElement {
    if reverse {
        defining_points.reverse();
    }
    let label = if kind == FigureKind::Circle {
        let center = diagram.point(defining_points[0]).unwrap();
        let name = center.name.get_value_untracked();
        let name = if name.is_empty() {
            center.id.to_string()
        } else {
            name
        };
        format!("Create circle (center {name})")
    } else {
        format!("Create {kind:?}")
    };
    button(
        class = style::CREATE_FIGURE,
        r#type = "button",
        "{label}",
        click = move |_| {
            let (Some(first), Some(second)) = (
                diagram.point(defining_points[0]),
                diagram.point(defining_points[1]),
            ) else {
                return;
            };
            match kind {
                FigureKind::Line => {
                    diagram.add_figure(|id| Line::new(id, diagram.clone(), first, second));
                }
                FigureKind::Segment => {
                    diagram.add_figure(|id| Segment::new(id, diagram.clone(), first, second));
                }
                FigureKind::Circle => {
                    diagram.add_figure(|id| Circle::new(id, diagram.clone(), first, second));
                }
            }
        },
    )
}
