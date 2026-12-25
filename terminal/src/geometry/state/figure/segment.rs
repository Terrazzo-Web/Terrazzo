use std::rc::Rc;

use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo_css::import_style;

use crate::geometry::state::diagram::Diagram;
use crate::geometry::state::point::Point;
use crate::geometry::state::point::PointID;
use crate::geometry::state::point::Position;
use crate::geometry::ui::XMLNS_SVG;

use super::FigureID;

import_style!(style, "segment.scss");

pub struct Segment {
    id: FigureID,
    diagram: Rc<Diagram>,
    a: Point,
    b: Point,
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

    fn points(&self) -> Vec<PointID> {
        vec![self.a.id, self.b.id]
    }

    fn render(&self) -> XElement {
        render(self.a.position.clone(), self.b.position.clone())
    }
}

#[template(tag = g)]
#[html]
fn render(#[signal] a: Option<Position>, #[signal] b: Option<Position>) -> XElement {
    let (Some(a), Some(b)) = (a, b) else {
        return tag(xmlns = XMLNS_SVG, class = style::HIDDEN_SEGMENT);
    };
    tag(
        xmlns = XMLNS_SVG,
        class = style::SEGMENT,
        line(
            xmlns = XMLNS_SVG,
            x1 = a.x.to_string(),
            y1 = a.y.to_string(),
            x2 = b.x.to_string(),
            y2 = b.y.to_string(),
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
