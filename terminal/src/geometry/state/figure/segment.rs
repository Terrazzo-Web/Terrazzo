use std::rc::Rc;

use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo_css::import_style;

use super::super::points::Points;
use super::Dispatch;
use super::Figure;
use super::FigureID;
use super::FigureLabel;
use super::FigureStyle;
use super::intersection;
use crate::geometry::state::diagram::Diagram;
use crate::geometry::state::figure::FigureKind;
use crate::geometry::state::point::Point;
use crate::geometry::state::point::PointID;
use crate::geometry::state::point::Position;
use crate::geometry::ui::XMLNS_SVG;

import_style!(style, "segment.scss");

pub struct Segment {
    pub id: FigureID,
    #[expect(unused)]
    pub diagram: Rc<Diagram>,
    pub label: FigureLabel,
    pub appearance: XSignal<XSignal<FigureStyle>>,
    pub a: Point,
    pub b: Point,
}

impl Segment {
    pub fn new(id: FigureID, diagram: Rc<Diagram>, start: Point, end: Point) -> Self {
        Self {
            label: FigureLabel::new(id),
            appearance: XSignal::new(
                format!("figure-style-binding:{id}"),
                XSignal::new(format!("figure-style:{id}"), FigureStyle::default()),
            ),
            id,
            diagram,
            a: start,
            b: end,
        }
    }
}

impl Figure for Segment {
    fn appearance(&self) -> &XSignal<XSignal<FigureStyle>> {
        &self.appearance
    }

    fn label(&self) -> &FigureLabel {
        &self.label
    }

    fn id(&self) -> FigureID {
        self.id
    }

    fn kind(&self) -> FigureKind {
        FigureKind::Segment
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

    fn intersection_positions(&self, points: &Points, other: &dyn Figure) -> Vec<Option<Position>> {
        let intersection_positions = Dispatch::default()
            .circle(|other_circle| intersection::circle_segment(other_circle, self))
            .line(|other_line| intersection::line_segment(other_line, self))
            .segment(|other_segment| intersection::segment_segment(self, other_segment))
            .apply(other);
        intersection::exclude_shared_defining_points(points, [self, other], intersection_positions)
    }
}

#[template(tag = line)]
#[html]
fn render(#[signal] start: Option<Position>, #[signal] end: Option<Position>) -> XElement {
    let (Some(start), Some(end)) = (start, end) else {
        return tag(xmlns = XMLNS_SVG, class = style::HIDDEN_SEGMENT);
    };
    if ![start.x, start.y, end.x, end.y]
        .into_iter()
        .all(f64::is_finite)
    {
        return tag(xmlns = XMLNS_SVG, class = style::HIDDEN_SEGMENT);
    }
    tag(
        xmlns = XMLNS_SVG,
        class = style::SEGMENT,
        x1 = start.x.to_string(),
        y1 = start.y.to_string(),
        x2 = end.x.to_string(),
        y2 = end.y.to_string(),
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
