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

import_style!(style, "circle.scss");

pub struct Circle {
    id: FigureID,
    diagram: Rc<Diagram>,
    center: Point,
    p: Point,
}

impl Figure for Circle {
    fn id(&self) -> FigureID {
        self.id
    }

    fn kind(&self) -> FigureKind {
        FigureKind::Circle
    }

    fn diagram(&self) -> &Diagram {
        &self.diagram
    }

    fn points(&self) -> Vec<PointID> {
        vec![self.center.id, self.p.id]
    }

    fn render(&self) -> XElement {
        render(self.center.position.clone(), self.p.position.clone())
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
fn render(#[signal] center: Option<Position>, #[signal] p: Option<Position>) -> XElement {
    let (Some(a), Some(b)) = (center, p) else {
        return tag(xmlns = XMLNS_SVG, class = style::HIDDEN_CIRCLE);
    };
    tag(
        xmlns = XMLNS_SVG,
        class = style::CIRCLE,
        line(
            xmlns = XMLNS_SVG,
            x1 = a.x.to_string(),
            y1 = a.y.to_string(),
            x2 = b.x.to_string(),
            y2 = b.y.to_string(),
        ),
    )
}

impl std::fmt::Debug for Circle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Circle")
            .field("id", &self.id)
            .field("a", &self.center)
            .field("b", &self.p)
            .finish()
    }
}
