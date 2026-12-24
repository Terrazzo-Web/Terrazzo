use super::model::Position;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SelectionRectangle {
    pub start: Position,
    pub end: Position,
    pub invert: bool,
}

impl SelectionRectangle {
    pub fn x(self) -> f64 {
        self.start.x.min(self.end.x)
    }

    pub fn y(self) -> f64 {
        self.start.y.min(self.end.y)
    }

    pub fn width(self) -> f64 {
        (self.end.x - self.start.x).abs()
    }

    pub fn height(self) -> f64 {
        (self.end.y - self.start.y).abs()
    }

    pub fn contains(self, point: Position) -> bool {
        point.x >= self.start.x.min(self.end.x)
            && point.x <= self.start.x.max(self.end.x)
            && point.y >= self.start.y.min(self.end.y)
            && point.y <= self.start.y.max(self.end.y)
    }
}
