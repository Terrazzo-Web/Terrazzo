use std::rc::Rc;

use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo_css::import_style;

use super::figure::FigureID;
use super::selection::HoveredPoint;
use super::selection::POINT_DIAMETER;
use super::selection::PointSelection;
use super::selection::SelectionDrag;
use crate::geometry::ui::XMLNS_SVG;

import_style!(style, "point.scss");

pub type PointID = super::id::ID<Point>;

#[derive(Clone, Debug)]
pub struct Point {
    pub id: PointID,
    pub position: XSignal<Option<Position>>,
    pub name: XSignal<String>,
    pub intersection: Option<[FigureID; 2]>,
}

impl super::id::IdKind for Point {
    fn kind() -> &'static str {
        "Point"
    }
}

impl std::fmt::Display for Point {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use super::id::IdKind as _;
        if let Some(position) = self.position.get_value_untracked() {
            write!(
                f,
                "{}(id={}, x={}, y={})",
                Self::kind(),
                self.id,
                position.x,
                position.y
            )
        } else {
            write!(f, "{}(id={})", Self::kind(), self.id,)
        }
    }
}

impl Point {
    /// A blank name restores the point's ID in the panel and hides its SVG label.
    pub fn set_name(&self, name: &str) {
        self.name.set(name.trim().to_owned());
    }

    pub fn render(&self, selection: Rc<PointSelection>) -> XElement {
        render(
            self.id,
            self.position.clone(),
            self.intersection.is_some(),
            selection.selected_points(),
            selection.hovered_point(),
            selection.drag(),
            self.name.clone(),
        )
    }
}

#[template(tag = g, key = id.to_string())]
#[html]
fn render(
    id: PointID,
    #[signal] position: Option<Position>,
    is_intersection: bool,
    #[signal] selected_points: Vec<PointID>,
    #[signal] hovered_point: Option<HoveredPoint>,
    #[signal] drag: Option<SelectionDrag>,
    #[signal] name: String,
) -> XElement {
    let Some(position) =
        position.filter(|position| position.x.is_finite() && position.y.is_finite())
    else {
        return tag(xmlns = XMLNS_SVG, class = style::HIDDEN_POINT);
    };
    let selected = selected_points.contains(&id);
    let highlighted = selected
        || hovered_point.is_some_and(|point| point.id == id)
        || drag.is_some_and(|drag| drag.active && drag.contains(position));
    let diameter = if selected {
        POINT_DIAMETER * 2.0
    } else {
        POINT_DIAMETER
    };
    tag(
        xmlns = XMLNS_SVG,
        circle(
            xmlns = XMLNS_SVG,
            class = style::POINT,
            class = is_intersection.then_some(style::INTERSECTION),
            data_point_id = id.to_string(),
            data_point_kind = if is_intersection {
                "intersection"
            } else {
                "native"
            },
            cx = position.x.to_string(),
            cy = position.y.to_string(),
            r = (diameter / 2.0).to_string(),
        ),
        (!name.is_empty()).then(|| {
            foreignObject(
                xmlns = XMLNS_SVG,
                class = style::POINT_LABEL,
                x = position.x.to_string(),
                y = (position.y + 10.0).to_string(),
                width = "1",
                height = "1",
                span(
                    xmlns = "http://www.w3.org/1999/xhtml",
                    class = style::POINT_NAME,
                    class = is_intersection.then_some(style::INTERSECTION),
                    class = highlighted.then_some(style::HIGHLIGHTED),
                    "{name}",
                ),
            )
        })..,
    )
}

#[template(tag = circle)]
#[html]
pub(super) fn hover_ring(#[signal] hovered_point: Option<HoveredPoint>) -> XElement {
    let Some(hovered_point) = hovered_point else {
        return tag(xmlns = XMLNS_SVG, class = style::HIDDEN_HOVER_RING);
    };
    hover_ring_element(hovered_point)
}

#[html]
pub(super) fn hover_ring_element(hovered_point: HoveredPoint) -> XElement {
    circle(
        xmlns = XMLNS_SVG,
        class = style::HOVER_RING,
        class = hovered_point.is_intersection.then_some(style::INTERSECTION),
        data_hover_point_id = hovered_point.id.to_string(),
        aria_hidden = "true",
        cx = hovered_point.position.x.to_string(),
        cy = hovered_point.position.y.to_string(),
        r = (hovered_point.diameter() / 2.0).to_string(),
    )
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Position {
    pub x: f64,
    pub y: f64,
}
