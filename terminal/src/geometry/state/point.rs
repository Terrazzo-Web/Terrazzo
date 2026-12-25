use std::collections::BTreeMap;

use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo_css::import_style;

use crate::geometry::ui::XMLNS_SVG;

import_style!(style, "point.scss");

pub type PointID = super::id::ID<Point>;

pub struct Points {
    points: BTreeMap<PointID, XSignal<Point>>,
    next_id: PointID,
}

impl Points {
    pub const fn new() -> Self {
        Self {
            points: BTreeMap::new(),
            next_id: PointID::new(),
        }
    }
}

impl Default for Points {
    fn default() -> Self {
        Self::new()
    }
}

impl std::ops::Deref for Points {
    type Target = BTreeMap<PointID, XSignal<Point>>;

    fn deref(&self) -> &Self::Target {
        &self.points
    }
}

impl std::ops::DerefMut for Points {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.points
    }
}

impl Points {
    pub fn add(&mut self, position: Position) -> XSignal<Point> {
        let id = self.next_id.next();
        let point = XSignal::new(format!("Point:{id}"), Point { id, position });
        self.points.insert(id, point.clone());
        return point;
    }

    pub fn remove(&mut self, id: PointID) -> Option<XSignal<Point>> {
        self.points.remove(&id)
    }
}

pub struct Point {
    pub id: PointID,
    pub position: Position,
}

impl std::ops::Deref for Point {
    type Target = Position;

    fn deref(&self) -> &Self::Target {
        &self.position
    }
}

impl std::ops::DerefMut for Point {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.position
    }
}

impl super::id::IdKind for Point {
    fn kind() -> &'static str {
        "Point"
    }
}

impl Point {
    #[template(tag = g, key = format!("point-{}", point.id))]
    #[html]
    pub fn render(#[signal] point: Point) -> XElement {
        tag(
            xmlns = XMLNS_SVG,
            class = style::POINT,
            circle(
                xmlns = XMLNS_SVG,
                class = style::DOT,
                cx = point.x.to_string(),
                cy = point.y.to_string(),
                r = "1",
            ),
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Position {
    pub x: f64,
    pub y: f64,
}
