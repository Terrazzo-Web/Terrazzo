//! In-memory point interactions. Coordinates and distances are CSS pixels.
use std::collections::BTreeSet;

use super::point_id::PointID;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Position {
    pub x: f64,
    pub y: f64,
}

impl Position {
    fn distance(self, other: Self) -> f64 {
        (self.x - other.x).hypot(self.y - other.y)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub id: PointID,
    pub position: Position,
}

#[derive(Clone, Debug, PartialEq)]
struct Drag {
    id: PointID,
    pointer: i32,
    start: Position,
    offset: Position,
    moved: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    pub points: Vec<Point>,
    pub selected: BTreeSet<PointID>,
    pub cursor: Option<Position>,
    next_id: PointID,
    drag: Option<Drag>,
    suppress_click: bool,
}

impl Model {
    pub fn nearest(&self, cursor: Position) -> Option<&Point> {
        // Reverse creation order makes equal-distance ties favor the newest point.
        self.points
            .iter()
            .rev()
            .filter(|point| point.position.distance(cursor) <= 15.0)
            .min_by(|a, b| {
                a.position
                    .distance(cursor)
                    .total_cmp(&b.position.distance(cursor))
            })
    }

    pub fn radius(&self, point: &Point) -> f64 {
        let Some(cursor) = self.cursor else {
            return 0.5;
        };
        if self.nearest(cursor).map(|point| point.id) != Some(point.id) {
            return 0.5;
        }
        (2.5 - (point.position.distance(cursor) - 3.0).max(0.0) / 6.0).max(0.5)
    }

    pub fn double_click(&mut self, cursor: Position) {
        if self.suppress_click {
            return;
        }
        if let Some(id) = self.nearest(cursor).map(|point| point.id) {
            self.points.retain(|point| point.id != id);
            self.selected.remove(&id);
        } else {
            self.next_id = self.next_id.next();
            self.points.push(Point {
                id: self.next_id,
                position: cursor,
            });
        }
        self.cursor = Some(cursor);
    }

    pub fn click(&mut self, cursor: Position, shift: bool) {
        if std::mem::take(&mut self.suppress_click) {
            return;
        }
        let Some(id) = self.nearest(cursor).map(|point| point.id) else {
            self.selected.clear();
            return;
        };
        if shift {
            if !self.selected.insert(id) {
                self.selected.remove(&id);
            }
        } else if self.selected.len() == 1 && self.selected.contains(&id) {
            self.selected.clear();
        } else {
            self.selected.clear();
            self.selected.insert(id);
        }
    }

    pub fn pointer_down(&mut self, cursor: Position, pointer: i32) -> bool {
        self.suppress_click = false;
        if self.drag.is_some() {
            return false;
        }
        self.drag = self.nearest(cursor).map(|point| Drag {
            id: point.id,
            pointer,
            start: cursor,
            offset: Position {
                x: point.position.x - cursor.x,
                y: point.position.y - cursor.y,
            },
            moved: false,
        });
        self.cursor = Some(cursor);
        self.drag.is_some()
    }

    pub fn pointer_move(&mut self, cursor: Position, pointer: i32) {
        if let Some(drag) = &mut self.drag {
            if drag.pointer != pointer {
                return;
            }
            drag.moved |= drag.start.distance(cursor) >= 3.0;
            if drag.moved
                && let Some(point) = self.points.iter_mut().find(|point| point.id == drag.id)
            {
                point.position = Position {
                    x: cursor.x + drag.offset.x,
                    y: cursor.y + drag.offset.y,
                };
            }
        }
        self.cursor = Some(cursor);
    }

    pub fn pointer_up(&mut self, cursor: Position, pointer: i32) {
        self.pointer_move(cursor, pointer);
        if self
            .drag
            .as_ref()
            .is_some_and(|drag| drag.pointer == pointer)
        {
            self.suppress_click = self.drag.take().is_some_and(|drag| drag.moved);
        }
    }

    pub fn pointer_cancel(&mut self, pointer: i32) {
        if self
            .drag
            .as_ref()
            .is_some_and(|drag| drag.pointer == pointer)
        {
            self.drag = None;
            self.suppress_click = true;
            self.cursor = None;
        }
    }

    pub fn pointer_leave(&mut self) {
        if self.drag.is_none() {
            self.cursor = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Position {
        Position { x, y }
    }

    fn pair() -> Model {
        let mut model = Model::default();
        model.double_click(p(20.0, 20.0));
        model.double_click(p(40.0, 20.0));
        model
    }

    #[test]
    fn nearest_and_hover_use_newest_tie_and_inclusive_boundary() {
        let mut model = pair();
        assert_eq!(model.nearest(p(30.0, 20.0)).unwrap().id, PointID::new(2));
        assert_eq!(model.nearest(p(29.0, 20.0)).unwrap().id, PointID::new(1));
        assert!(model.nearest(p(4.99, 20.0)).is_none());
        assert_eq!(model.nearest(p(5.0, 20.0)).unwrap().id, PointID::new(1));
        model.cursor = Some(p(30.0, 20.0));
        assert_eq!(model.radius(&model.points[0]), 0.5);
        assert!(model.radius(&model.points[1]) > 0.5);
        for (distance, expected) in [(0.0, 2.5), (3.0, 2.5), (9.0, 1.5), (15.0, 0.5), (16.0, 0.5)] {
            model.cursor = Some(p(20.0 - distance, 20.0));
            assert_eq!(model.radius(&model.points[0]), expected);
        }
    }

    #[test]
    fn selection_toggles_replaces_and_clears() {
        let mut model = pair();
        model.click(p(20.0, 20.0), false);
        assert_eq!(model.selected, BTreeSet::from([PointID::new(1)]));
        model.click(p(20.0, 20.0), false);
        assert!(model.selected.is_empty());
        model.click(p(20.0, 20.0), true);
        model.click(p(40.0, 20.0), true);
        assert_eq!(
            model.selected,
            BTreeSet::from([PointID::new(1), PointID::new(2)])
        );
        model.click(p(20.0, 20.0), false);
        assert_eq!(model.selected, BTreeSet::from([PointID::new(1)]));
        model.click(p(40.0, 20.0), false);
        assert_eq!(model.selected, BTreeSet::from([PointID::new(2)]));
        model.click(p(40.0, 20.0), true);
        assert!(model.selected.is_empty());
        model.click(p(20.0, 20.0), false);
        model.click(p(100.0, 100.0), false);
        assert!(model.selected.is_empty());
    }

    #[test]
    fn drag_preserves_offset_suppresses_click_and_cleans_up() {
        let mut model = pair();
        model.click(p(20.0, 20.0), false);
        assert!(model.pointer_down(p(25.0, 20.0), 1));
        model.pointer_move(p(80.0, 80.0), 2);
        assert_eq!(model.points[0].position, p(20.0, 20.0));
        model.pointer_up(p(80.0, 80.0), 1);
        assert_eq!(model.points[0].position, p(75.0, 80.0));
        model.click(p(80.0, 80.0), false);
        assert_eq!(model.selected, BTreeSet::from([PointID::new(1)]));
        model.pointer_down(p(75.0, 80.0), 1);
        model.pointer_cancel(1);
        model.pointer_move(p(120.0, 120.0), 1);
        assert_eq!(model.points[0].position, p(75.0, 80.0));
        model.pointer_leave();
        assert!(model.cursor.is_none());
    }

    #[test]
    fn double_click_deletes_only_nearest_and_cleans_selection() {
        let mut model = pair();
        model.click(p(40.0, 20.0), false);
        model.double_click(p(30.0, 20.0));
        assert_eq!(model.points.len(), 1);
        assert_eq!(model.points[0].id, PointID::new(1));
        assert!(model.selected.is_empty());
        model.double_click(p(100.0, 100.0));
        assert_eq!(model.points[1].id, PointID::new(3));
    }
}
