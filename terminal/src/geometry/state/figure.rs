use std::any::Any;
use std::rc::Rc;

use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo_css::import_style;

use crate::geometry::state::diagram::Diagram;
use crate::geometry::ui::XMLNS_SVG;

use super::id::IdKind;
use super::point::PointID;

pub mod circle;
pub mod line;
pub mod segment;

import_style!(style, "figure.scss");

pub type FigureID = super::id::ID<dyn Figure>;

pub trait Figure: Any + std::fmt::Debug {
    /// Unique ID for the Figure
    fn id(&self) -> FigureID;

    /// Display/grouping label, for example "Line", "Segment", "Circle", or "Rectangle".
    fn kind(&self) -> &'static str;

    /// The diagram owning the Figure.
    fn diagram(&self) -> &Diagram;

    /// List of points that define the Figure
    fn points(&self) -> Vec<PointID>;

    /// Render from current point positions, clipping to the current viewport.
    fn render(&self) -> XElement;
}

impl IdKind for dyn Figure {
    fn kind() -> &'static str {
        "Figure"
    }
}

#[template(tag = g, key = id.to_string())]
#[html]
pub fn render_figure(id: FigureID, #[signal] figure: Rc<dyn Figure>) -> XElement {
    let _ = id;
    tag(xmlns = XMLNS_SVG, class = style::FIGURE, figure.render())
}
