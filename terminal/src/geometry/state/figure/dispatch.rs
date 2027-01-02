use std::any::Any;
use std::marker::PhantomData;

use super::Figure;
use super::FigureKind;
use super::circle::Circle;
use super::line::Line;
use super::segment::Segment;

pub struct Dispatch<R, C: FnOnce(&Circle) -> R, L: FnOnce(&Line) -> R, S: FnOnce(&Segment) -> R> {
    result: PhantomData<R>,
    circle: C,
    line: L,
    segment: S,
}

impl<R> Default
    for Dispatch<
        R,
        Box<dyn FnOnce(&Circle) -> R>,
        Box<dyn FnOnce(&Line) -> R>,
        Box<dyn FnOnce(&Segment) -> R>,
    >
{
    fn default() -> Self {
        Self {
            result: PhantomData,
            circle: Box::new(|_| panic!()),
            line: Box::new(|_| panic!()),
            segment: Box::new(|_| panic!()),
        }
    }
}

impl<R, C: FnOnce(&Circle) -> R, L: FnOnce(&Line) -> R, S: FnOnce(&Segment) -> R>
    Dispatch<R, C, L, S>
{
    pub fn apply(self, figure: &dyn Figure) -> R {
        match figure.kind() {
            FigureKind::Circle => (self.circle)((figure as &dyn Any).downcast_ref().unwrap()),
            FigureKind::Line => (self.line)((figure as &dyn Any).downcast_ref().unwrap()),
            FigureKind::Segment => (self.segment)((figure as &dyn Any).downcast_ref().unwrap()),
        }
    }

    pub fn circle<C2: FnOnce(&Circle) -> R>(self, circle: C2) -> Dispatch<R, C2, L, S> {
        Dispatch {
            result: PhantomData,
            circle,
            line: self.line,
            segment: self.segment,
        }
    }

    pub fn line<L2: FnOnce(&Line) -> R>(self, line: L2) -> Dispatch<R, C, L2, S> {
        Dispatch {
            result: PhantomData,
            circle: self.circle,
            line,
            segment: self.segment,
        }
    }

    pub fn segment<S2: FnOnce(&Segment) -> R>(self, segment: S2) -> Dispatch<R, C, L, S2> {
        Dispatch {
            result: PhantomData,
            circle: self.circle,
            line: self.line,
            segment,
        }
    }
}

#[cfg(test)]
mod tests {
    use terrazzo::prelude::XSignal;

    use super::*;
    use crate::geometry::state::diagram::Diagram;
    use crate::geometry::state::figure::FigureID;
    use crate::geometry::state::point::Point;
    use crate::geometry::state::point::PointID;

    #[test]
    fn dispatch() {
        let mut called_segment = false;
        let mut called_circle = false;
        let segment = Segment {
            appearance: XSignal::new(
                "style-binding",
                XSignal::new("style", super::super::FigureStyle::default()),
            ),
            label: super::super::FigureLabel::new(FigureID::new()),
            id: FigureID::new(),
            diagram: Diagram::new().into(),
            a: make_point("a"),
            b: make_point("b"),
        };
        let figure: &dyn Figure = &segment;
        let dispatch = Dispatch::default()
            .segment(|_: &Segment| {
                called_segment = true;
                return "segment";
            })
            .circle(|_: &Circle| {
                called_circle = true;
                return "circle";
            });
        let result = dispatch.apply(figure);
        assert!(called_segment);
        assert!(!called_circle);
        assert_eq!("segment", result);
    }

    fn make_point(name: &str) -> Point {
        Point {
            id: PointID::new(),
            position: XSignal::new(name.to_owned(), None),
            name: XSignal::new(format!("{name}:name"), String::new()),
            intersection: None,
            intersection_index: 0,
        }
    }
}
