use std::rc::Rc;

use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo_css::import_style;

use crate::geometry::state::diagram::Diagram;
use crate::geometry::state::point::Point;
use crate::geometry::state::point::PointID;
use crate::geometry::ui::XMLNS_SVG;

use super::FigureID;

import_style!(style, "segment.scss");

pub struct Segment {
    id: FigureID,
    diagram: Rc<Diagram>,
    a: XSignal<Point>,
    b: XSignal<Point>,
}

impl super::Figure for Segment {
    fn id(&self) -> FigureID {
        self.id
    }

    fn kind(&self) -> &'static str {
        "Segment"
    }

    fn diagram(&self) -> &Diagram {
        &self.diagram
    }

    fn points(&self) -> &[PointID] {
        &[self.a, self.b].map(|point| point.get_value_untracked().id)
    }

    fn render(&self) -> XElement {
        render(self.a, self.b)
    }
}

#[template(tag = g)]
#[html]
fn render(#[signal] a: Point, #[signal] b: Point) -> XElement {
    tag(
        xmlns = XMLNS_SVG,
        line(
            xmlns = XMLNS_SVG,
            class = style::SEGMENT,
            x1 = a.position.x.to_string(),
            y1 = a.position.y.to_string(),
            x2 = b.position.x.to_string(),
            y2 = b.position.y.to_string(),
        ),
    )
}

impl std::fmt::Debug for Segment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Segment")
            .field("id", &self.id)
            .field("a", &self.a)
            .field("b", &self.b)
            .finish()
    }
}
