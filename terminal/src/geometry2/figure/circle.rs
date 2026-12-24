use terrazzo::html;
use terrazzo::prelude::*;

use super::CanvasBounds;
use super::Figure;
use super::PointLookup;
use super::figure_id::FigureID;
use super::point_label;
use crate::geometry2::intersection::PointCoordinates;
use crate::geometry2::intersection::geometry::IntersectionPart;
use crate::geometry2::intersection::geometry::circle_part;
use crate::geometry2::model::Position;
use crate::geometry2::point_id::PointID;
use crate::geometry2::ui::style;

/// A circle whose radius is derived from its defining points' positions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Circle {
    pub id: FigureID,
    /// Index 0 is the center; index 1 lies on the circumference.
    /// The order is stored with the figure, independently of current selection.
    pub points: [PointID; 2],
}

impl Circle {
    fn geometry(&self, points: &PointLookup) -> Option<(Position, f64)> {
        let center = points.get(&self.points[0])?.position;
        let through = points.get(&self.points[1])?.position;
        Some((center, (through.x - center.x).hypot(through.y - center.y)))
    }
}

impl Figure for Circle {
    fn id(&self) -> FigureID {
        self.id
    }
    fn point_ids(&self) -> &[PointID] {
        &self.points
    }
    fn kind(&self) -> &'static str {
        "Circle"
    }
    fn details(&self, points: &PointLookup) -> Option<String> {
        Some(format!(
            "Center: {}; through: {}",
            point_label(points, self.points[0]),
            point_label(points, self.points[1])
        ))
    }

    fn intersection_parts(&self, points: &PointCoordinates) -> Vec<IntersectionPart> {
        vec![circle_part(self.points, points)]
    }

    #[html]
    fn render(&self, points: &PointLookup, _bounds: CanvasBounds) -> XElement {
        g(
            xmlns = "http://www.w3.org/2000/svg",
            self.geometry(points).map(|(center, radius)| {
                circle(
                    xmlns = "http://www.w3.org/2000/svg",
                    class = style::FIGURE,
                    cx = center.x.to_string(),
                    cy = center.y.to_string(),
                    r = radius.to_string(),
                )
            })..,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry2::model::Point;

    #[test]
    fn circle_uses_current_center_and_radius_point() {
        let a = PointID::new(1);
        let b = PointID::new(2);
        let circle = Circle {
            id: FigureID::default().next(),
            points: [a, b],
        };
        let mut points = PointLookup::from([
            (
                a,
                Point {
                    id: a,
                    position: Position { x: 10.0, y: 20.0 },
                    name: None,
                    source: Default::default(),
                    availability: Default::default(),
                },
            ),
            (
                b,
                Point {
                    id: b,
                    position: Position { x: 13.0, y: 24.0 },
                    name: None,
                    source: Default::default(),
                    availability: Default::default(),
                },
            ),
        ]);
        assert_eq!(
            circle.geometry(&points),
            Some((Position { x: 10.0, y: 20.0 }, 5.0))
        );
        points.get_mut(&a).unwrap().position = Position { x: 13.0, y: 20.0 };
        assert_eq!(
            circle.geometry(&points),
            Some((Position { x: 13.0, y: 20.0 }, 4.0))
        );
        points.remove(&b);
        assert!(circle.geometry(&points).is_none());
    }
}
