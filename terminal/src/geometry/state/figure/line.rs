use std::rc::Rc;

use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo_css::import_style;

use super::Figure;
use super::FigureID;
use crate::geometry::state::diagram::Diagram;
use crate::geometry::state::figure::FigureKind;
use crate::geometry::state::point::Point;
use crate::geometry::state::point::PointID;
use crate::geometry::state::point::Position;
use crate::geometry::ui::XMLNS_SVG;

import_style!(style, "line.scss");

pub struct Line {
    id: FigureID,
    diagram: Rc<Diagram>,
    a: Point,
    b: Point,
}

impl Figure for Line {
    fn id(&self) -> FigureID {
        self.id
    }

    fn kind(&self) -> FigureKind {
        FigureKind::Line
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

    fn intersection(
        &self,
        _points: &mut super::super::points::Points,
        _other: &dyn Figure,
    ) -> Vec<Point> {
        todo!()
    }
}

#[template(tag = g)]
#[html]
fn render(#[signal] a: Option<Position>, #[signal] b: Option<Position>) -> XElement {
    let (Some(a), Some(b)) = (a, b) else {
        return tag(xmlns = XMLNS_SVG, class = style::HIDDEN_LINE);
    };
    tag(
        xmlns = XMLNS_SVG,
        class = style::LINE,
        line(
            xmlns = XMLNS_SVG,
            x1 = a.x.to_string(),
            y1 = a.y.to_string(),
            x2 = b.x.to_string(),
            y2 = b.y.to_string(),
        ),
    )
}

impl std::fmt::Debug for Line {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Line")
            .field("id", &self.id)
            .field("a", &self.a)
            .field("b", &self.b)
            .finish()
    }
}
