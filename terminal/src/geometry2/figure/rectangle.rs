use terrazzo::html;
use terrazzo::prelude::*;

use super::CanvasBounds;
use super::Figure;
use super::PointLookup;
use super::figure_id::FigureID;
use crate::geometry2::intersection::PointCoordinates;
use crate::geometry2::intersection::geometry::IntersectionPart;
use crate::geometry2::intersection::geometry::rectangle_parts;
use crate::geometry2::model::Position;
use crate::geometry2::point_id::PointID;
use crate::geometry2::ui::style;

/// An axis-aligned rectangle whose defining points are opposite corners.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rectangle {
    pub id: FigureID,
    pub points: [PointID; 2],
}

impl Rectangle {
    fn corners(&self, points: &PointLookup) -> Option<[Position; 4]> {
        let a = points.get(&self.points[0])?.position;
        let b = points.get(&self.points[1])?.position;
        Some([
            a,
            Position { x: a.x, y: b.y },
            b,
            Position { x: b.x, y: a.y },
        ])
    }
}

impl Figure for Rectangle {
    fn id(&self) -> FigureID {
        self.id
    }
    fn point_ids(&self) -> &[PointID] {
        &self.points
    }
    fn kind(&self) -> &'static str {
        "Rectangle"
    }

    fn intersection_parts(&self, points: &PointCoordinates) -> Vec<IntersectionPart> {
        rectangle_parts(self.points, points)
    }

    #[html]
    fn render(&self, points: &PointLookup, _bounds: CanvasBounds) -> XElement {
        g(
            xmlns = "http://www.w3.org/2000/svg",
            self.corners(points).map(|[a, _, b, _]| {
                rect(
                    xmlns = "http://www.w3.org/2000/svg",
                    class = style::FIGURE,
                    x = a.x.min(b.x).to_string(),
                    y = a.y.min(b.y).to_string(),
                    width = (b.x - a.x).abs().to_string(),
                    height = (b.y - a.y).abs().to_string(),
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
    fn corners_follow_both_points_in_either_direction() {
        let a = PointID::new(1);
        let b = PointID::new(2);
        let rectangle = Rectangle {
            id: FigureID::default().next(),
            points: [a, b],
        };
        let p = |x, y| Position { x, y };
        let mut points = PointLookup::from([
            (
                a,
                Point {
                    id: a,
                    position: p(10.0, 20.0),
                    name: None,
                    source: Default::default(),
                    availability: Default::default(),
                },
            ),
            (
                b,
                Point {
                    id: b,
                    position: p(40.0, 60.0),
                    name: None,
                    source: Default::default(),
                    availability: Default::default(),
                },
            ),
        ]);
        assert_eq!(
            rectangle.corners(&points),
            Some([p(10.0, 20.0), p(10.0, 60.0), p(40.0, 60.0), p(40.0, 20.0)])
        );
        points.get_mut(&a).unwrap().position = p(80.0, 90.0);
        assert_eq!(
            rectangle.corners(&points),
            Some([p(80.0, 90.0), p(80.0, 60.0), p(40.0, 60.0), p(40.0, 90.0)])
        );
        points.get_mut(&b).unwrap().position = p(100.0, 90.0);
        assert_eq!(
            rectangle.corners(&points),
            Some([p(80.0, 90.0), p(80.0, 90.0), p(100.0, 90.0), p(100.0, 90.0)])
        );
        points.remove(&a);
        assert!(rectangle.corners(&points).is_none());
    }
}
