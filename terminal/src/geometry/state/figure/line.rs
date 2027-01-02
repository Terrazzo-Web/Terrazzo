use std::rc::Rc;

use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo_css::import_style;

use super::super::points::Points;
use super::super::viewport::Viewport;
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

import_style!(style, "line.scss");

pub struct Line {
    id: FigureID,
    diagram: Rc<Diagram>,
    pub label: FigureLabel,
    pub appearance: XSignal<XSignal<FigureStyle>>,
    pub(super) a: Point,
    pub(super) b: Point,
}

impl Line {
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

impl Figure for Line {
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
        FigureKind::Line
    }

    fn diagram(&self) -> &Diagram {
        &self.diagram
    }

    fn points(&self) -> Vec<PointID> {
        vec![self.a.id, self.b.id]
    }

    fn render(&self) -> XElement {
        render(
            self.a.position.clone(),
            self.b.position.clone(),
            self.diagram.viewport(),
        )
    }

    fn intersection_positions(&self, points: &Points, other: &dyn Figure) -> Vec<Option<Position>> {
        let intersection_positions = Dispatch::default()
            .circle(|other_circle| intersection::circle_line(other_circle, self))
            .line(|other_line| intersection::line_line(self, other_line))
            .segment(|other_segment| intersection::line_segment(self, other_segment))
            .apply(other);
        intersection::exclude_shared_defining_points(points, [self, other], intersection_positions)
    }
}

#[template(tag = line)]
#[html]
fn render(
    #[signal] defining_start: Option<Position>,
    #[signal] defining_end: Option<Position>,
    #[signal] viewport: Viewport,
) -> XElement {
    let endpoints = defining_start
        .zip(defining_end)
        .and_then(|(start, end)| viewport.clip_line(start, end));
    let Some([visible_start, visible_end]) = endpoints else {
        return tag(xmlns = XMLNS_SVG, class = style::HIDDEN_LINE);
    };
    tag(
        xmlns = XMLNS_SVG,
        class = style::LINE,
        x1 = visible_start.x.to_string(),
        y1 = visible_start.y.to_string(),
        x2 = visible_end.x.to_string(),
        y2 = visible_end.y.to_string(),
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
