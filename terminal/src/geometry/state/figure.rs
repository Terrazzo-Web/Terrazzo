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

pub use appearance::FigureStyle;
pub use dispatch::Dispatch;
mod appearance;

import_style!(style, "figure.scss");

pub type FigureID = super::id::ID<dyn Figure>;

pub trait Figure: Any + std::fmt::Debug {
    fn label(&self) -> &FigureLabel;

    fn appearance(&self) -> &XSignal<XSignal<FigureStyle>>;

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
            .enumerate()
            .filter_map(|(index, position)| {
                Some(points.add_intersection(position?, [self.id(), other.id()], index))
            })
            .collect()
    }

    /// Evaluates geometry without creating points.
    /// Keep solutions in solver order, including empty slots for filtered or invalid
    /// solutions, so moving a defining point cannot change intersection identities.
    fn intersection_positions(&self, points: &Points, other: &dyn Figure) -> Vec<Option<Position>>;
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
        class = style::FIGURE,
        data_figure_id = id.to_string(),
        render_bound_shape(
            figure.clone(),
            figure.appearance().clone(),
            hovered == Some(id),
        ),
        render_name(figure.clone()),
    )
}

#[template(tag = g)]
#[html]
fn render_bound_shape(
    figure: Rc<dyn Figure>,
    #[signal] binding: XSignal<FigureStyle>,
    highlighted: bool,
) -> XElement {
    tag(
        xmlns = XMLNS_SVG,
        render_shape(figure, binding, highlighted),
    )
}

#[template(tag = g)]
#[html]
fn render_shape(
    figure: Rc<dyn Figure>,
    #[signal] appearance: FigureStyle,
    highlighted: bool,
) -> XElement {
    tag(
        xmlns = XMLNS_SVG,
        data_figure_shape_id = figure.id().to_string(),
        stroke = appearance.line_color,
        fill = appearance.fill_color,
        stroke_width =
            FigureStyle::stroke_width(&appearance.thickness, if highlighted { 2 } else { 0 }),
        stroke_dasharray = FigureStyle::dash_array(&appearance.line_pattern).to_owned(),
        opacity = appearance.opacity,
        // A solid, transparent stroke extends 3 CSS pixels on each side.
        // Keep its width independent of hover to avoid an expanding hit area.
        g(
            xmlns = XMLNS_SVG,
            data_figure_hit_id = figure.id().to_string(),
            stroke = "transparent",
            fill = "none",
            stroke_width = FigureStyle::stroke_width(&appearance.thickness, 6),
            stroke_dasharray = "none",
            stroke_linecap = "round",
            pointer_events = "stroke",
            figure.render(),
        ),
        figure.render(),
    )
}

#[derive(Debug)]
pub struct FigureLabel {
    pub name: XSignal<String>,
    pub offset: XSignal<Position>,
}

impl FigureLabel {
    pub fn new(id: FigureID) -> Self {
        Self {
            name: XSignal::new(format!("figure-name:{id}"), String::new()),
            offset: XSignal::new(format!("figure-name-offset:{id}"), Position::default()),
        }
    }

    pub fn set_name(&self, name: &str) {
        self.name.set(name.trim().to_owned());
    }
}

fn render_name(figure: Rc<dyn Figure>) -> XElement {
    let positions = Dispatch::default()
        .circle(|circle| {
            (
                circle.center.position.clone(),
                circle.center.position.clone(),
            )
        })
        .line(|line| (line.a.position.clone(), line.b.position.clone()))
        .segment(|segment| (segment.a.position.clone(), segment.b.position.clone()))
        .apply(figure.as_ref());
    render_label(
        figure.id(),
        positions.0,
        positions.1,
        figure.label().name.clone(),
        figure.label().offset.clone(),
    )
}

#[template(tag = text)]
#[html]
fn render_label(
    id: FigureID,
    #[signal] start: Option<Position>,
    #[signal] end: Option<Position>,
    #[signal] name: String,
    #[signal] offset: Position,
) -> XElement {
    let position = start
        .zip(end)
        .map(|(a, b)| Position {
            x: a.x / 2.0 + b.x / 2.0 + offset.x,
            y: a.y / 2.0 + b.y / 2.0 + offset.y,
        })
        .filter(|p| p.x.is_finite() && p.y.is_finite());
    let Some(position) = position.filter(|_| !name.is_empty()) else {
        return tag(xmlns = XMLNS_SVG, display = "none");
    };
    tag(
        xmlns = XMLNS_SVG,
        class = style::FIGURE_NAME,
        data_figure_label_id = id.to_string(),
        x = position.x.to_string(),
        y = position.y.to_string(),
        text_anchor = "middle",
        dominant_baseline = "central",
        "{name}",
    )
}
