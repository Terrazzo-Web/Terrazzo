use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo_css::import_style;

use super::figure::FigureID;
use crate::geometry::ui::XMLNS_SVG;

import_style!(style, "point.scss");

pub type PointID = super::id::ID<Point>;

#[derive(Clone, Debug)]
pub struct Point {
    pub id: PointID,
    pub position: XSignal<Option<Position>>,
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
    pub fn render(&self) -> XElement {
        render(self.id, self.position.clone())
    }
}

#[template(tag = g, key = id.to_string())]
#[html]
fn render(id: PointID, #[signal] position: Option<Position>) -> XElement {
    let _ = id;
    let Some(position) = position else {
        return tag(xmlns = XMLNS_SVG, class = style::HIDDEN_POINT);
    };
    tag(
        xmlns = XMLNS_SVG,
        class = style::POINT,
        circle(
            xmlns = XMLNS_SVG,
            class = style::DOT,
            cx = position.x.to_string(),
            cy = position.y.to_string(),
            r = "1",
        ),
    )
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Position {
    pub x: f64,
    pub y: f64,
}
