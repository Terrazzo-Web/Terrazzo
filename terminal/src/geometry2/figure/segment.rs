use terrazzo::html;
use terrazzo::prelude::*;

use super::CanvasBounds;
use super::Figure;
use super::PointLookup;
use super::figure_id::FigureID;
use crate::geometry2::intersection::PointCoordinates;
use crate::geometry2::intersection::geometry::IntersectionPart;
use crate::geometry2::intersection::geometry::linear_part;
use crate::geometry2::point_id::PointID;
use crate::geometry2::ui::style;

/// The bounded segment between two endpoints.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    pub id: FigureID,
    pub endpoints: [PointID; 2],
}

impl Figure for Segment {
    fn id(&self) -> FigureID {
        self.id
    }
    fn point_ids(&self) -> &[PointID] {
        &self.endpoints
    }
    fn kind(&self) -> &'static str {
        "Segment"
    }

    fn intersection_parts(&self, points: &PointCoordinates) -> Vec<IntersectionPart> {
        vec![linear_part(self.endpoints, points, true)]
    }

    #[html]
    fn render(&self, points: &PointLookup, _bounds: CanvasBounds) -> XElement {
        g(
            xmlns = "http://www.w3.org/2000/svg",
            points
                .get(&self.endpoints[0])
                .zip(points.get(&self.endpoints[1]))
                .map(|(a, b)| {
                    line(
                        xmlns = "http://www.w3.org/2000/svg",
                        class = style::FIGURE,
                        x1 = a.position.x.to_string(),
                        y1 = a.position.y.to_string(),
                        x2 = b.position.x.to_string(),
                        y2 = b.position.y.to_string(),
                    )
                })..,
        )
    }
}
