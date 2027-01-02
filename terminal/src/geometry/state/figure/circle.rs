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

import_style!(style, "circle.scss");

pub struct Circle {
    id: FigureID,
    #[expect(unused)]
    diagram: Rc<Diagram>,
    pub label: FigureLabel,
    pub appearance: XSignal<XSignal<FigureStyle>>,
    pub(super) center: Point,
    pub(super) radius_point: Point,
}

impl Circle {
    pub fn new(id: FigureID, diagram: Rc<Diagram>, center: Point, radius_point: Point) -> Self {
        Self {
            label: FigureLabel::new(id),
            appearance: XSignal::new(
                format!("figure-style-binding:{id}"),
                XSignal::new(format!("figure-style:{id}"), FigureStyle::default()),
            ),
            id,
            diagram,
            center,
            radius_point,
        }
    }
}

impl Figure for Circle {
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
        FigureKind::Circle
    }

    fn diagram(&self) -> &Diagram {
        &self.diagram
    }

    fn points(&self) -> Vec<PointID> {
        vec![self.center.id, self.radius_point.id]
    }

    fn render(&self) -> XElement {
        render(
            self.center.position.clone(),
            self.radius_point.position.clone(),
        )
    }

    fn intersection_positions(&self, points: &Points, other: &dyn Figure) -> Vec<Option<Position>> {
        let intersection_positions = Dispatch::default()
            .circle(|other_circle| intersection::circle_circle(self, other_circle))
            .line(|other_line| intersection::circle_line(self, other_line))
            .segment(|other_segment| intersection::circle_segment(self, other_segment))
            .apply(other);
        intersection::exclude_shared_defining_points(points, [self, other], intersection_positions)
    }
}

#[template(tag = circle)]
#[html]
fn render(
    #[signal] center: Option<Position>,
    #[signal] radius_point: Option<Position>,
) -> XElement {
    let (Some(center), Some(radius_point)) = (center, radius_point) else {
        return tag(xmlns = XMLNS_SVG, class = style::HIDDEN_CIRCLE);
    };
    let radius = f64::hypot(radius_point.x - center.x, radius_point.y - center.y);
    if !center.x.is_finite() || !center.y.is_finite() || !radius.is_finite() {
        return tag(xmlns = XMLNS_SVG, class = style::HIDDEN_CIRCLE);
    }
    tag(
        xmlns = XMLNS_SVG,
        class = style::CIRCLE,
        cx = center.x.to_string(),
        cy = center.y.to_string(),
        r = radius.to_string(),
    )
}

impl std::fmt::Debug for Circle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Circle")
            .field("id", &self.id)
            .field("center", &self.center)
            .field("radius_point", &self.radius_point)
            .finish()
    }
}
