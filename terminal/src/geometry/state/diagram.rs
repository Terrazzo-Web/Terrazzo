use std::cell::RefCell;
use std::rc::Rc;

use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo_css::import_style;

use crate::geometry::state::point::Point;
use crate::geometry::ui::XMLNS_SVG;

use super::figure::Figures;
use super::point::Points;

import_style!(style, "diagram.scss");

pub struct Diagram {
    points: XSignal<Rc<RefCell<Points>>>,
    figures: XSignal<Rc<RefCell<Figures>>>,
}

impl Diagram {
    pub fn render(&self) -> XElement {
        render(self.points, self.figures)
    }
}

#[template(tag = g)]
#[html]
fn render(
    #[signal] points: Rc<RefCell<Points>>,
    #[signal] figures: Rc<RefCell<Figures>>,
) -> XElement {
    svg(
        xmlns = XMLNS_SVG,
        class = style::DIAGRAM,
        role = "application",
        aria_label = "Geometry canvas",
        tabindex = "0",
        g(
            xmlns = XMLNS_SVG,
            points
                .borrow()
                .values()
                .map(|point| Point::render(point.clone()))
                .collect::<Vec<_>>()..,
        ),
    )
}
