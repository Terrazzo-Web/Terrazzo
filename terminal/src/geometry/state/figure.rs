use std::any::Any;
use std::rc::Rc;

use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo_css::import_style;

use super::diagram::Diagram;
use super::id::IdKind;
use super::point::Point;
use super::point::PointID;
use super::point::Position;
use super::points::Points;
use crate::geometry::ui::XMLNS_SVG;

pub mod circle;
mod dispatch;
pub mod intersection;
pub mod line;
pub mod segment;

pub use dispatch::Dispatch;

import_style!(style, "figure.scss");

pub type FigureID = super::id::ID<dyn Figure>;

pub trait Figure: Any + std::fmt::Debug {
    /// Unique ID for the Figure
    fn id(&self) -> FigureID;

    /// Display/grouping label, for example "Line", "Segment", "Circle", or "Rectangle".
    fn kind(&self) -> FigureKind;

    /// The diagram owning the Figure.
    #[expect(unused)]
    fn diagram(&self) -> &Diagram;

    /// List of points that define the Figure
    fn points(&self) -> Vec<PointID>;

    /// Render from current point positions, clipping to the current viewport.
    fn render(&self) -> XElement;

    /// Adds the isolated intersections at the figures' current positions to `points`.
    /// Shared defining points are excluded. Overlapping curves have no isolated intersections.
    fn intersection(&self, points: &mut Points, other: &dyn Figure) -> Vec<Point> {
        self.intersection_positions(points, other)
            .into_iter()
            .map(|position| points.add(position, Some([self.id(), other.id()])))
            .collect()
    }

    /// Evaluates geometry without creating point identities.
    fn intersection_positions(&self, points: &Points, other: &dyn Figure) -> Vec<Position>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FigureKind {
    Circle,
    Line,
    Segment,
}

impl IdKind for dyn Figure {
    fn kind() -> &'static str {
        "Figure"
    }
}

#[template(tag = g, key = id.to_string())]
#[html]
pub fn render_figure(
    id: FigureID,
    #[signal] figure: Rc<dyn Figure>,
    #[signal] hovered: Option<FigureID>,
) -> XElement {
    tag(
        xmlns = XMLNS_SVG,
        class = if hovered == Some(id) {
            format!("{} {}", style::FIGURE, style::HIGHLIGHTED)
        } else {
            style::FIGURE.to_string()
        },
        figure.render(),
    )
}
