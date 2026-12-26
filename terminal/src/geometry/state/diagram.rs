use std::cell::RefCell;
use std::rc::Rc;

use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo_css::import_style;

use super::figure::Figure;
use super::figure::FigureID;
use super::figure::render_figure;
use super::figures::Figures;
use super::points::Points;
use crate::geometry::ui::XMLNS_SVG;

import_style!(style, "diagram.scss");

pub struct Diagram {
    points: XSignal<Rc<RefCell<Points>>>,
    figures: XSignal<Rc<RefCell<Figures>>>,
}

impl Diagram {
    pub fn new() -> Self {
        Self {
            points: XSignal::new("points", Default::default()),
            figures: XSignal::new("figures", Default::default()),
        }
    }
}

impl Diagram {
    pub fn render(&self) -> XElement {
        render(self.points.clone(), self.figures.clone())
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
                .map(|point| point.render())
                .collect::<Vec<_>>()..,
        ),
        g(
            xmlns = XMLNS_SVG,
            figures
                .borrow()
                .iter()
                .map(|(id, figure)| render_figure(*id, figure.clone()))
                .collect::<Vec<_>>()..,
        ),
    )
}

impl Diagram {
    pub fn add_figure<F: Figure>(&self, figure: impl FnOnce(FigureID) -> F) {
        self.figures.update(|figures| {
            figures.borrow_mut().add(figure);
            Some(figures.clone())
        })
    }
}
