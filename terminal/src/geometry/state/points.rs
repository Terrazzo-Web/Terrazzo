use std::collections::BTreeMap;

use terrazzo::prelude::*;

use super::figure::FigureID;
use super::point::Point;
use super::point::PointID;
use super::point::Position;

pub struct Points {
    points: BTreeMap<PointID, Point>,
    next_id: PointID,
}

impl Points {
    pub const fn new() -> Self {
        Self {
            points: BTreeMap::new(),
            next_id: PointID::new(),
        }
    }
}

impl Default for Points {
    fn default() -> Self {
        Self::new()
    }
}

impl std::ops::Deref for Points {
    type Target = BTreeMap<PointID, Point>;

    fn deref(&self) -> &Self::Target {
        &self.points
    }
}

impl std::ops::DerefMut for Points {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.points
    }
}

impl Points {
    pub fn add(
        &mut self,
        position: impl Into<Option<Position>>,
        intersection: Option<[FigureID; 2]>,
    ) -> Point {
        let id = self.next_id.next();
        let position = XSignal::new(id.to_string(), position.into());
        let point = Point {
            id,
            position,
            intersection,
        };
        self.points.insert(id, point.clone());
        return point;
    }

    pub fn remove(&mut self, id: PointID) -> Option<Point> {
        self.points.remove(&id)
    }
}

impl std::fmt::Debug for Points {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Points")
            .field("count", &self.points.len())
            .finish()
    }
}
