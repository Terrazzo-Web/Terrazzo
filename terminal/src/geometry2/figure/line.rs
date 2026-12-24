use terrazzo::html;
use terrazzo::prelude::*;

use super::CanvasBounds;
use super::Figure;
use super::PointLookup;
use super::figure_id::FigureID;
use crate::geometry2::intersection::PointCoordinates;
use crate::geometry2::intersection::geometry::IntersectionPart;
use crate::geometry2::intersection::geometry::linear_part;
use crate::geometry2::model::Position;
use crate::geometry2::point_id::PointID;
use crate::geometry2::ui::style;

/// The infinite supporting line through two points.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub id: FigureID,
    pub points: [PointID; 2],
}

impl Figure for Line {
    fn id(&self) -> FigureID {
        self.id
    }
    fn point_ids(&self) -> &[PointID] {
        &self.points
    }
    fn kind(&self) -> &'static str {
        "Line"
    }

    fn intersection_parts(&self, points: &PointCoordinates) -> Vec<IntersectionPart> {
        vec![linear_part(self.points, points, false)]
    }

    #[html]
    fn render(&self, points: &PointLookup, bounds: CanvasBounds) -> XElement {
        let span = points
            .get(&self.points[0])
            .zip(points.get(&self.points[1]))
            .and_then(|(a, b)| clip_line(a.position, b.position, bounds));
        g(
            xmlns = "http://www.w3.org/2000/svg",
            span.map(|[a, b]| {
                line(
                    xmlns = "http://www.w3.org/2000/svg",
                    class = style::FIGURE,
                    x1 = a.x.to_string(),
                    y1 = a.y.to_string(),
                    x2 = b.x.to_string(),
                    y2 = b.y.to_string(),
                )
            })..,
        )
    }
}

/// Intersect the supporting line with the viewport using a parametric slab test.
fn clip_line(a: Position, b: Position, bounds: CanvasBounds) -> Option<[Position; 2]> {
    if bounds.width <= 0.0 || bounds.height <= 0.0 || a == b {
        return None;
    }
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let mut enter = f64::NEG_INFINITY;
    let mut leave = f64::INFINITY;
    for (origin, direction, limit) in [(a.x, dx, bounds.width), (a.y, dy, bounds.height)] {
        if direction == 0.0 {
            if origin < 0.0 || origin > limit {
                return None;
            }
        } else {
            let first = -origin / direction;
            let last = (limit - origin) / direction;
            enter = enter.max(first.min(last));
            leave = leave.min(first.max(last));
        }
    }
    if enter > leave {
        return None;
    }
    Some([
        Position {
            x: (a.x + enter * dx).clamp(0.0, bounds.width),
            y: (a.y + enter * dy).clamp(0.0, bounds.height),
        },
        Position {
            x: (a.x + leave * dx).clamp(0.0, bounds.width),
            y: (a.y + leave * dy).clamp(0.0, bounds.height),
        },
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clips_horizontal_vertical_diagonal_and_offscreen_defining_points() {
        let bounds = CanvasBounds {
            width: 100.0,
            height: 80.0,
        };
        let p = |x, y| Position { x, y };
        for (a, b, expected) in [
            (p(20.0, 30.0), p(40.0, 30.0), [p(0.0, 30.0), p(100.0, 30.0)]),
            (p(20.0, 20.0), p(20.0, 30.0), [p(20.0, 0.0), p(20.0, 80.0)]),
            (
                p(-20.0, -20.0),
                p(-10.0, -10.0),
                [p(0.0, 0.0), p(80.0, 80.0)],
            ),
            (p(40.0, 30.0), p(20.0, 30.0), [p(100.0, 30.0), p(0.0, 30.0)]),
        ] {
            assert_eq!(clip_line(a, b, bounds), Some(expected));
        }
        assert!(clip_line(p(-20.0, -10.0), p(-10.0, -10.0), bounds).is_none());
        assert!(clip_line(p(20.0, 20.0), p(20.0, 20.0), bounds).is_none());
        assert!(clip_line(p(0.0, 0.0), p(1.0, 1.0), CanvasBounds::default()).is_none());
    }
}
