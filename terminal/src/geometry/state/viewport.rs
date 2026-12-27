use super::point::Position;

/// The visible SVG rectangle, in CSS pixels. There is no scaled viewBox.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Viewport {
    pub width: f64,
    pub height: f64,
}

impl Viewport {
    /// Clips an infinite line to the canvas, including vertical/horizontal lines.
    pub fn clip_line(self, start: Position, end: Position) -> Option<[Position; 2]> {
        let direction = Position {
            x: end.x - start.x,
            y: end.y - start.y,
        };
        if self.width <= 0.0
            || self.height <= 0.0
            || ![
                self.width,
                self.height,
                start.x,
                start.y,
                direction.x,
                direction.y,
            ]
            .into_iter()
            .all(f64::is_finite)
            || (direction.x == 0.0 && direction.y == 0.0)
        {
            return None;
        }
        let mut entering = f64::NEG_INFINITY;
        let mut leaving = f64::INFINITY;
        for (origin, direction, limit) in [
            (start.x, direction.x, self.width),
            (start.y, direction.y, self.height),
        ] {
            if direction == 0.0 {
                if !(0.0..=limit).contains(&origin) {
                    return None;
                }
                continue;
            }
            let first_edge = -origin / direction;
            let second_edge = (limit - origin) / direction;
            entering = f64::max(entering, f64::min(first_edge, second_edge));
            leaving = f64::min(leaving, f64::max(first_edge, second_edge));
            if entering > leaving {
                return None;
            }
        }
        Some([entering, leaving].map(|distance| Position {
            x: (start.x + distance * direction.x).clamp(0.0, self.width),
            y: (start.y + distance * direction.y).clamp(0.0, self.height),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infinite_lines_reach_canvas_edges_in_both_directions() {
        let viewport = Viewport {
            width: 400.0,
            height: 300.0,
        };
        for (start, end, expected) in [
            ((100.0, 100.0), (200.0, 200.0), [(0.0, 0.0), (300.0, 300.0)]),
            (
                (100.0, 100.0),
                (200.0, 100.0),
                [(0.0, 100.0), (400.0, 100.0)],
            ),
            (
                (100.0, 100.0),
                (100.0, 200.0),
                [(100.0, 0.0), (100.0, 300.0)],
            ),
            ((200.0, 200.0), (100.0, 100.0), [(300.0, 300.0), (0.0, 0.0)]),
        ] {
            assert_eq!(
                viewport.clip_line(
                    Position {
                        x: start.0,
                        y: start.1
                    },
                    Position { x: end.0, y: end.1 }
                ),
                Some(expected.map(|(x, y)| Position { x, y }))
            );
        }
    }

    #[test]
    fn invisible_or_undefined_lines_are_not_rendered() {
        let viewport = Viewport {
            width: 400.0,
            height: 300.0,
        };
        for (start, end) in [
            ((-10.0, 0.0), (-10.0, 100.0)),
            ((0.0, -10.0), (100.0, -10.0)),
            ((100.0, 100.0), (100.0, 100.0)),
            ((f64::NAN, 0.0), (100.0, 100.0)),
        ] {
            assert!(
                viewport
                    .clip_line(
                        Position {
                            x: start.0,
                            y: start.1
                        },
                        Position { x: end.0, y: end.1 }
                    )
                    .is_none()
            );
        }
        assert!(
            Viewport::default()
                .clip_line(Position::default(), Position { x: 1.0, y: 1.0 })
                .is_none()
        );
    }
}
