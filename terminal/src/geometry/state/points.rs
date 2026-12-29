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
        self.add_with_index(position.into(), intersection, 0)
    }

    pub(super) fn add_intersection(
        &mut self,
        position: Position,
        intersection: [FigureID; 2],
        index: usize,
    ) -> Point {
        self.add_with_index(Some(position), Some(intersection), index)
    }

    fn add_with_index(
        &mut self,
        position: Option<Position>,
        intersection: Option<[FigureID; 2]>,
        intersection_index: usize,
    ) -> Point {
        let id = self.next_id.next();
        let position = XSignal::new(id.to_string(), position);
        let point = Point {
            id,
            position,
            name: XSignal::new(format!("{id}:name"), String::new()),
            intersection,
            intersection_index,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renaming_is_shared_by_the_stored_point_and_its_clones() {
        let mut points = Points::new();
        let point = points.add(Position::default(), None);
        let same_point = point.clone();
        assert_eq!(point.name.get_value_untracked(), "");
        point.set_name("  Origin α  ");
        assert_eq!(same_point.name.get_value_untracked(), "Origin α");
        assert_eq!(points[&point.id].name.get_value_untracked(), "Origin α");
        same_point.set_name("Other name");
        assert_eq!(point.name.get_value_untracked(), "Other name");
        same_point.set_name(" \t\n ");
        assert_eq!(point.name.get_value_untracked(), "");
        assert_eq!(points.len(), 1);
    }
}
