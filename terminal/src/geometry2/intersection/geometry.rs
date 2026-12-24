//! Intersection primitives, not a registry of figure kinds. New figures can
//! contribute ordered linear/circular boundary pieces without changing dispatch.
use super::IntersectionResult;
use crate::geometry2::model::Position;

const EPS: f64 = 1e-9;

#[derive(Clone, Copy, Debug)]
pub struct LinearCurve {
    pub a: Position,
    pub b: Position,
    pub bounded: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct CircularCurve {
    pub center: Position,
    pub radius: f64,
}

/// The variant is retained even when coordinates are missing, preserving arity.
#[derive(Clone, Copy, Debug)]
pub enum IntersectionPart {
    Linear(Option<LinearCurve>),
    Circular(Option<CircularCurve>),
}

impl IntersectionPart {
    fn slots(self, other: Self) -> usize {
        if matches!((self, other), (Self::Linear(_), Self::Linear(_))) {
            1
        } else {
            2
        }
    }
}

pub fn slot_count(a: &[IntersectionPart], b: &[IntersectionPart]) -> usize {
    a.iter()
        .flat_map(|a| b.iter().map(move |b| a.slots(*b)))
        .sum()
}

pub fn intersections(a: &[IntersectionPart], b: &[IntersectionPart]) -> IntersectionResult {
    let mut slots = Vec::with_capacity(slot_count(a, b));
    for first in a {
        for second in b {
            match (*first, *second) {
                (IntersectionPart::Linear(a), IntersectionPart::Linear(b)) => {
                    slots.push(a.zip(b).and_then(|(a, b)| linear_linear(a, b)))
                }
                (IntersectionPart::Linear(a), IntersectionPart::Circular(b))
                | (IntersectionPart::Circular(b), IntersectionPart::Linear(a)) => {
                    slots.extend(a.zip(b).map_or([None; 2], |(a, b)| linear_circle(a, b)))
                }
                (IntersectionPart::Circular(a), IntersectionPart::Circular(b)) => {
                    slots.extend(a.zip(b).map_or([None; 2], |(a, b)| circle_circle(a, b)))
                }
            }
        }
    }
    // A tangent or rectangle corner is one isolated solution. Keep the lowest
    // owning slot and leave later duplicates vacant; never compact the slice.
    for index in 0..slots.len() {
        if let Some(point) = slots[index]
            && (!point.x.is_finite()
                || !point.y.is_finite()
                || lies_on_overlap(point, a, b)
                || slots[..index]
                    .iter()
                    .flatten()
                    .any(|other| distance(point, *other) <= EPS))
        {
            slots[index] = None;
        }
    }
    IntersectionResult {
        slots: slots.into(),
    }
}

// A corner on a coincident boundary is part of an interval, not an isolated
// intersection. Other edge pairs must not accidentally resurrect its endpoints.
fn lies_on_overlap(point: Position, a: &[IntersectionPart], b: &[IntersectionPart]) -> bool {
    a.iter().any(|a| {
        b.iter().any(|b| {
            let (IntersectionPart::Linear(Some(a)), IntersectionPart::Linear(Some(b))) = (*a, *b)
            else {
                return false;
            };
            let r = sub(a.b, a.a);
            let s = sub(b.b, b.a);
            let length2 = dot(r, r);
            if length2 <= EPS * EPS
                || dot(s, s) <= EPS * EPS
                || cross(r, s).abs() > EPS * length2.sqrt() * dot(s, s).sqrt()
                || cross(sub(b.a, a.a), r).abs() > EPS * length2.sqrt().max(1.0)
                || !on_linear(point, a)
                || !on_linear(point, b)
            {
                return false;
            }
            if !a.bounded || !b.bounded {
                return true;
            }
            let t0 = dot(sub(b.a, a.a), r) / length2;
            let t1 = dot(sub(b.b, a.a), r) / length2;
            1.0_f64.min(t0.max(t1)) - 0.0_f64.max(t0.min(t1)) > EPS
        })
    })
}

fn sub(a: Position, b: Position) -> Position {
    Position {
        x: a.x - b.x,
        y: a.y - b.y,
    }
}
fn cross(a: Position, b: Position) -> f64 {
    a.x * b.y - a.y * b.x
}
fn dot(a: Position, b: Position) -> f64 {
    a.x * b.x + a.y * b.y
}
fn distance(a: Position, b: Position) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}
fn along(line: LinearCurve, t: f64) -> Position {
    let t = if line.bounded { t.clamp(0.0, 1.0) } else { t };
    Position {
        x: line.a.x + t * (line.b.x - line.a.x),
        y: line.a.y + t * (line.b.y - line.a.y),
    }
}
fn accepts(line: LinearCurve, t: f64) -> bool {
    !line.bounded || (-EPS..=1.0 + EPS).contains(&t)
}

fn on_linear(point: Position, line: LinearCurve) -> bool {
    let direction = sub(line.b, line.a);
    let length2 = dot(direction, direction);
    if length2 <= EPS * EPS {
        return line.bounded && distance(point, line.a) <= EPS;
    }
    let offset = sub(point, line.a);
    cross(offset, direction).abs() <= EPS * length2.sqrt().max(1.0)
        && accepts(line, dot(offset, direction) / length2)
}

fn linear_linear(a: LinearCurve, b: LinearCurve) -> Option<Position> {
    let r = sub(a.b, a.a);
    let s = sub(b.b, b.a);
    if dot(r, r) <= EPS * EPS {
        return (a.bounded && on_linear(a.a, b)).then_some(a.a);
    }
    if dot(s, s) <= EPS * EPS {
        return (b.bounded && on_linear(b.a, a)).then_some(b.a);
    }
    let denominator = cross(r, s);
    let offset = sub(b.a, a.a);
    if denominator.abs() <= EPS * dot(r, r).sqrt() * dot(s, s).sqrt() {
        if !a.bounded || !b.bounded || cross(offset, r).abs() > EPS * dot(r, r).sqrt().max(1.0) {
            return None;
        }
        let t0 = dot(offset, r) / dot(r, r);
        let t1 = dot(sub(b.b, a.a), r) / dot(r, r);
        let start = 0.0_f64.max(t0.min(t1));
        let end = 1.0_f64.min(t0.max(t1));
        // Collinear overlap has infinitely many solutions; a shared endpoint is
        // an isolated solution and is allowed.
        return ((end - start).abs() <= EPS).then(|| along(a, (start + end) / 2.0));
    }
    let t = cross(offset, s) / denominator;
    let u = cross(offset, r) / denominator;
    (accepts(a, t) && accepts(b, u)).then(|| along(a, t))
}

fn linear_circle(line: LinearCurve, circle: CircularCurve) -> [Option<Position>; 2] {
    let direction = sub(line.b, line.a);
    let length2 = dot(direction, direction);
    if length2 <= EPS * EPS {
        return [
            ((distance(line.a, circle.center) - circle.radius).abs() <= EPS && line.bounded)
                .then_some(line.a),
            None,
        ];
    }
    let offset = sub(line.a, circle.center);
    let projection = -dot(offset, direction) / length2;
    let closest = Position {
        x: offset.x + projection * direction.x,
        y: offset.y + projection * direction.y,
    };
    let height2 = circle.radius * circle.radius - dot(closest, closest);
    let tolerance = EPS * (circle.radius * circle.radius).max(1.0);
    if height2 < -tolerance {
        return [None; 2];
    }
    if height2.abs() <= tolerance {
        return [
            accepts(line, projection).then(|| along(line, projection)),
            None,
        ];
    }
    let delta = (height2 / length2).sqrt();
    // The two roots keep their parameter-order slots even when only one lies on
    // a segment; a missing first root never shifts the second into slot zero.
    [projection - delta, projection + delta].map(|t| accepts(line, t).then(|| along(line, t)))
}

fn circle_circle(a: CircularCurve, b: CircularCurve) -> [Option<Position>; 2] {
    let delta = sub(b.center, a.center);
    let distance = delta.x.hypot(delta.y);
    if distance <= EPS {
        return [
            ((a.radius <= EPS) && (b.radius <= EPS)).then_some(a.center),
            None,
        ];
    }
    let tolerance = EPS * (a.radius + b.radius).max(1.0);
    if distance > a.radius + b.radius + tolerance
        || distance < (a.radius - b.radius).abs() - tolerance
    {
        return [None; 2];
    }
    let along =
        ((a.radius - b.radius) * (a.radius + b.radius) + distance * distance) / (2.0 * distance);
    let height2 = a.radius * a.radius - along * along;
    if height2 < -EPS * (a.radius * a.radius).max(1.0) {
        return [None; 2];
    }
    let base = Position {
        x: a.center.x + along * delta.x / distance,
        y: a.center.y + along * delta.y / distance,
    };
    if height2.abs() <= EPS * (a.radius * a.radius).max(1.0) {
        return [Some(base), None];
    }
    let scale = height2.max(0.0).sqrt() / distance;
    // Signed side of the canonical first-to-second center axis, not coordinate
    // sorting, determines the two circle/circle branch identities.
    [
        Some(Position {
            x: base.x - delta.y * scale,
            y: base.y + delta.x * scale,
        }),
        Some(Position {
            x: base.x + delta.y * scale,
            y: base.y - delta.x * scale,
        }),
    ]
}

pub fn linear_part(
    ids: [crate::geometry2::point_id::PointID; 2],
    points: &super::PointCoordinates,
    bounded: bool,
) -> IntersectionPart {
    let curve = points
        .get(&ids[0])
        .copied()
        .flatten()
        .zip(points.get(&ids[1]).copied().flatten())
        .filter(|(a, b)| bounded || a != b)
        .map(|(a, b)| LinearCurve { a, b, bounded });
    IntersectionPart::Linear(curve)
}

pub fn circle_part(
    ids: [crate::geometry2::point_id::PointID; 2],
    points: &super::PointCoordinates,
) -> IntersectionPart {
    let curve = points
        .get(&ids[0])
        .copied()
        .flatten()
        .zip(points.get(&ids[1]).copied().flatten())
        .map(|(center, through)| CircularCurve {
            center,
            radius: distance(center, through),
        })
        .filter(|circle| circle.radius.is_finite());
    IntersectionPart::Circular(curve)
}

pub fn rectangle_parts(
    ids: [crate::geometry2::point_id::PointID; 2],
    points: &super::PointCoordinates,
) -> Vec<IntersectionPart> {
    let corners = points
        .get(&ids[0])
        .copied()
        .flatten()
        .zip(points.get(&ids[1]).copied().flatten())
        .filter(|(a, b)| a.x != b.x && a.y != b.y)
        .map(|(a, b)| {
            [
                a,
                Position { x: a.x, y: b.y },
                b,
                Position { x: b.x, y: a.y },
            ]
        });
    (0..4)
        .map(|edge| {
            IntersectionPart::Linear(corners.map(|corners| LinearCurve {
                a: corners[edge],
                b: corners[(edge + 1) % 4],
                bounded: true,
            }))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry2::figure::Figure;
    use crate::geometry2::figure::circle::Circle;
    use crate::geometry2::figure::figure_id::FigureID;
    use crate::geometry2::figure::line::Line;
    use crate::geometry2::figure::rectangle::Rectangle;
    use crate::geometry2::figure::segment::Segment;
    use crate::geometry2::intersection::PointCoordinates;
    use crate::geometry2::point_id::PointID;

    type Factory = fn(FigureID, [PointID; 2]) -> Box<dyn Figure>;
    fn p(x: f64, y: f64) -> Position {
        Position { x, y }
    }
    fn line(id: FigureID, points: [PointID; 2]) -> Box<dyn Figure> {
        Box::new(Line { id, points })
    }
    fn segment(id: FigureID, endpoints: [PointID; 2]) -> Box<dyn Figure> {
        Box::new(Segment { id, endpoints })
    }
    fn circle(id: FigureID, points: [PointID; 2]) -> Box<dyn Figure> {
        Box::new(Circle { id, points })
    }
    fn rectangle(id: FigureID, points: [PointID; 2]) -> Box<dyn Figure> {
        Box::new(Rectangle { id, points })
    }

    #[test]
    fn every_supported_pair_and_both_type_orders_have_fixed_correct_results() {
        let cases: Vec<(Factory, Factory, [Position; 4], usize, Vec<Position>)> = vec![
            (
                line,
                line,
                [p(0.0, 0.0), p(10.0, 0.0), p(5.0, -5.0), p(5.0, 5.0)],
                1,
                vec![p(5.0, 0.0)],
            ),
            (
                line,
                segment,
                [p(0.0, 0.0), p(10.0, 0.0), p(5.0, -5.0), p(5.0, 5.0)],
                1,
                vec![p(5.0, 0.0)],
            ),
            (
                line,
                circle,
                [p(0.0, 0.0), p(10.0, 0.0), p(5.0, 0.0), p(7.0, 0.0)],
                2,
                vec![p(3.0, 0.0), p(7.0, 0.0)],
            ),
            (
                line,
                rectangle,
                [p(0.0, 0.0), p(10.0, 0.0), p(2.0, -2.0), p(8.0, 2.0)],
                4,
                vec![p(2.0, 0.0), p(8.0, 0.0)],
            ),
            (
                segment,
                segment,
                [p(0.0, 0.0), p(10.0, 0.0), p(5.0, -5.0), p(5.0, 5.0)],
                1,
                vec![p(5.0, 0.0)],
            ),
            (
                segment,
                circle,
                [p(5.0, 0.0), p(10.0, 0.0), p(5.0, 0.0), p(7.0, 0.0)],
                2,
                vec![p(7.0, 0.0)],
            ),
            (
                segment,
                rectangle,
                [p(0.0, 0.0), p(10.0, 0.0), p(2.0, -2.0), p(8.0, 2.0)],
                4,
                vec![p(2.0, 0.0), p(8.0, 0.0)],
            ),
            (
                circle,
                circle,
                [p(5.0, 0.0), p(10.0, 0.0), p(11.0, 0.0), p(16.0, 0.0)],
                2,
                vec![p(8.0, 4.0), p(8.0, -4.0)],
            ),
            (
                circle,
                rectangle,
                [p(0.0, 0.0), p(5.0, 0.0), p(-4.0, -4.0), p(4.0, 4.0)],
                8,
                vec![
                    p(-4.0, -3.0),
                    p(-4.0, 3.0),
                    p(4.0, -3.0),
                    p(4.0, 3.0),
                    p(-3.0, -4.0),
                    p(3.0, -4.0),
                    p(-3.0, 4.0),
                    p(3.0, 4.0),
                ],
            ),
            (
                rectangle,
                rectangle,
                [p(-4.0, -4.0), p(4.0, 4.0), p(0.0, -6.0), p(6.0, 2.0)],
                16,
                vec![p(0.0, -4.0), p(4.0, 2.0)],
            ),
        ];
        for (factory_a, factory_b, positions, capacity, expected) in cases {
            for swap in [false, true] {
                let low = FigureID::default().next();
                let high = low.next();
                let ids = [1, 2, 3, 4].map(PointID::new);
                let a = factory_a(if swap { high } else { low }, [ids[0], ids[1]]);
                let b = factory_b(if swap { low } else { high }, [ids[2], ids[3]]);
                let mut coordinates = ids
                    .into_iter()
                    .zip(positions.map(Some))
                    .collect::<PointCoordinates>();
                let result = a.intersection(b.as_ref(), &coordinates);
                assert_eq!(a.intersection_slot_count(b.as_ref()), capacity);
                assert_eq!(result.slots.len(), capacity);
                assert_eq!(
                    result,
                    b.intersection(a.as_ref(), &coordinates),
                    "Canonical order differs: {} / {}",
                    a.kind(),
                    b.kind()
                );
                let hits = result.slots.iter().flatten().collect::<Vec<_>>();
                assert_eq!(
                    hits.len(),
                    expected.len(),
                    "Wrong count: {} / {}",
                    a.kind(),
                    b.kind()
                );
                for expected in expected.iter() {
                    assert!(
                        hits.iter().any(|hit| distance(**hit, *expected) < 1e-6),
                        "Missing {expected:?}: {hits:?}"
                    );
                }
                coordinates.insert(ids[0], None);
                let missing = a.intersection(b.as_ref(), &coordinates);
                assert_eq!(missing.slots.len(), capacity);
                assert!(missing.slots.iter().all(Option::is_none));
            }
        }
    }

    #[test]
    fn segment_circle_keeps_missing_first_root_and_tangent_slots() {
        let circle = CircularCurve {
            center: p(5.0, 0.0),
            radius: 2.0,
        };
        let segment = LinearCurve {
            a: p(5.0, 0.0),
            b: p(10.0, 0.0),
            bounded: true,
        };
        assert_eq!(linear_circle(segment, circle), [None, Some(p(7.0, 0.0))]);
        let tangent = LinearCurve {
            a: p(0.0, 2.0),
            b: p(10.0, 2.0),
            bounded: false,
        };
        assert_eq!(linear_circle(tangent, circle), [Some(p(5.0, 2.0)), None]);
        assert_eq!(
            linear_circle(
                LinearCurve {
                    a: p(0.0, 3.0),
                    b: p(10.0, 3.0),
                    ..tangent
                },
                circle
            ),
            [None; 2]
        );
    }

    #[test]
    fn overlaps_parallel_lines_and_circle_degeneracies_are_not_invented_points() {
        let a = LinearCurve {
            a: p(0.0, 0.0),
            b: p(1.0, 0.0),
            bounded: true,
        };
        assert_eq!(
            linear_linear(
                a,
                LinearCurve {
                    a: p(1.0, 0.0),
                    b: p(2.0, 0.0),
                    ..a
                }
            ),
            Some(p(1.0, 0.0))
        );
        assert!(
            linear_linear(
                a,
                LinearCurve {
                    a: p(0.5, 0.0),
                    b: p(2.0, 0.0),
                    ..a
                }
            )
            .is_none()
        );
        assert!(
            linear_linear(
                a,
                LinearCurve {
                    a: p(0.0, 1.0),
                    b: p(1.0, 1.0),
                    ..a
                }
            )
            .is_none()
        );
        let circle = CircularCurve {
            center: p(0.0, 0.0),
            radius: 1.0,
        };
        assert_eq!(circle_circle(circle, circle), [None; 2]);
        assert_eq!(
            circle_circle(
                circle,
                CircularCurve {
                    radius: 2.0,
                    ..circle
                }
            ),
            [None; 2]
        );
        assert_eq!(
            circle_circle(
                circle,
                CircularCurve {
                    center: p(4.0, 0.0),
                    ..circle
                }
            ),
            [None; 2]
        );
        assert_eq!(
            circle_circle(
                circle,
                CircularCurve {
                    center: p(2.0, 0.0),
                    ..circle
                }
            ),
            [Some(p(1.0, 0.0)), None]
        );
    }

    #[test]
    fn rectangle_corner_duplicates_leave_empty_slots_instead_of_compacting() {
        let ids = [1, 2, 3, 4].map(PointID::new);
        let points = ids
            .into_iter()
            .zip([p(-10.0, -10.0), p(10.0, 10.0), p(-4.0, -4.0), p(4.0, 4.0)].map(Some))
            .collect();
        let a = line(FigureID::default().next(), [ids[0], ids[1]]);
        let b = rectangle(FigureID::default().next().next(), [ids[2], ids[3]]);
        let result = a.intersection(b.as_ref(), &points);
        assert_eq!(result.slots.len(), 4);
        assert_eq!(result.slots.iter().flatten().count(), 2);
    }
    #[test]
    fn coincident_rectangle_boundaries_have_no_isolated_corners() {
        let ids = [1, 2].map(PointID::new);
        let points = ids
            .into_iter()
            .zip([Some(p(0., 0.)), Some(p(100., 100.))])
            .collect();
        let a = rectangle(FigureID::default().next(), ids);
        let b = rectangle(FigureID::default().next().next(), ids);
        let result = a.intersection(b.as_ref(), &points);
        assert_eq!(result.slots.len(), 16);
        assert!(result.slots.iter().all(Option::is_none));
    }
}
