use std::rc::Rc;

use super::*;
use crate::geometry::state::diagram::Diagram;
use crate::geometry::state::figure::Figure;
use crate::geometry::state::figure::FigureID;
use crate::geometry::state::point::Point;

struct TestFigures {
    diagram: Rc<Diagram>,
    points: Points,
    next_figure_id: FigureID,
}

impl TestFigures {
    fn new() -> Self {
        Self {
            diagram: Rc::new(Diagram::new()),
            points: Points::new(),
            next_figure_id: FigureID::new(),
        }
    }

    fn point(&mut self, coordinates: (f64, f64)) -> Point {
        self.points.add(
            Position {
                x: coordinates.0,
                y: coordinates.1,
            },
            None,
        )
    }

    fn circle(&mut self, center: (f64, f64), radius_point: (f64, f64)) -> Circle {
        Circle::new(
            self.next_figure_id.next(),
            self.diagram.clone(),
            self.point(center),
            self.point(radius_point),
        )
    }

    fn line(&mut self, start: (f64, f64), end: (f64, f64)) -> Line {
        Line::new(
            self.next_figure_id.next(),
            self.diagram.clone(),
            self.point(start),
            self.point(end),
        )
    }

    fn segment(&mut self, start: (f64, f64), end: (f64, f64)) -> Segment {
        Segment::new(
            self.next_figure_id.next(),
            self.diagram.clone(),
            self.point(start),
            self.point(end),
        )
    }
}

fn assert_positions(actual: Vec<Option<Position>>, expected: &[(f64, f64)]) {
    let mut actual: Vec<_> = actual.into_iter().flatten().collect();
    let mut expected: Vec<_> = expected
        .iter()
        .map(|(x, y)| Position { x: *x, y: *y })
        .collect();
    let order = |first: &Position, second: &Position| {
        first
            .x
            .total_cmp(&second.x)
            .then(first.y.total_cmp(&second.y))
    };
    actual.sort_by(order);
    expected.sort_by(order);
    assert_eq!(
        actual.len(),
        expected.len(),
        "actual={actual:?}, expected={expected:?}"
    );
    for (actual, expected) in actual.into_iter().zip(expected) {
        let scale = f64::max(length(expected), 1e-300);
        assert!(
            length(difference(actual, expected)) <= 1e-10 * scale,
            "actual={actual:?}, expected={expected:?}"
        );
    }
}

#[test]
fn circle_line_returns_secants_tangencies_and_no_intersection() {
    let mut figures = TestFigures::new();
    let circle = figures.circle((0.0, 0.0), (5.0, 0.0));
    for (line_start, line_end, expected) in [
        ((3.0, -10.0), (3.0, 10.0), vec![(3.0, -4.0), (3.0, 4.0)]),
        ((-10.0, 0.0), (10.0, 0.0), vec![(-5.0, 0.0), (5.0, 0.0)]),
        ((5.0, -10.0), (5.0, 10.0), vec![(5.0, 0.0)]),
        ((6.0, -10.0), (6.0, 10.0), vec![]),
    ] {
        let line = figures.line(line_start, line_end);
        assert_positions(circle_line(&circle, &line), &expected);
    }
}

#[test]
fn circle_segment_clips_to_endpoints_and_handles_point_segments() {
    let mut figures = TestFigures::new();
    let circle = figures.circle((0.0, 0.0), (5.0, 0.0));
    for (segment_start, segment_end, expected) in [
        ((-5.0, 0.0), (5.0, 0.0), vec![(-5.0, 0.0), (5.0, 0.0)]),
        ((-1.0, 0.0), (1.0, 0.0), vec![]),
        ((-6.0, 0.0), (0.0, 0.0), vec![(-5.0, 0.0)]),
        ((5.0, 0.0), (6.0, 0.0), vec![(5.0, 0.0)]),
        ((0.0, 5.0), (1.0, 5.0), vec![(0.0, 5.0)]),
        ((1.0, 5.0), (2.0, 5.0), vec![]),
        ((5.0, 0.0), (5.0, 0.0), vec![(5.0, 0.0)]),
        ((0.0, 0.0), (0.0, 0.0), vec![]),
    ] {
        let segment = figures.segment(segment_start, segment_end);
        assert_positions(circle_segment(&circle, &segment), &expected);
    }
}

#[test]
fn line_segment_includes_endpoints_and_excludes_extensions_and_overlaps() {
    let mut figures = TestFigures::new();
    let line = figures.line((-10.0, 0.0), (10.0, 0.0));
    for (segment_start, segment_end, expected) in [
        ((2.0, -1.0), (2.0, 1.0), vec![(2.0, 0.0)]),
        ((2.0, 0.0), (2.0, 1.0), vec![(2.0, 0.0)]),
        ((2.0, 1.0), (2.0, 2.0), vec![]),
        ((-1.0, 1.0), (1.0, 1.0), vec![]),
        ((-1.0, 0.0), (1.0, 0.0), vec![]),
        ((2.0, 0.0), (2.0, 0.0), vec![(2.0, 0.0)]),
        ((2.0, 1.0), (2.0, 1.0), vec![]),
    ] {
        let segment = figures.segment(segment_start, segment_end);
        assert_positions(line_segment(&line, &segment), &expected);
    }
}

#[test]
fn line_line_handles_oblique_parallel_coincident_and_undefined_lines() {
    let mut figures = TestFigures::new();
    let line = figures.line((0.0, 0.0), (1.0, 1.0));
    for (other_start, other_end, expected) in [
        ((0.0, 2.0), (2.0, 0.0), vec![(1.0, 1.0)]),
        ((1.0, 0.0), (1.0, 3.0), vec![(1.0, 1.0)]),
        ((0.0, 1.0), (1.0, 2.0), vec![]),
        ((-1.0, -1.0), (2.0, 2.0), vec![]),
        ((1.0, 1.0), (1.0, 1.0), vec![]),
    ] {
        let other_line = figures.line(other_start, other_end);
        assert_positions(line_line(&line, &other_line), &expected);
    }
}

#[test]
fn segment_segment_handles_crossing_touching_disjoint_and_overlapping_segments() {
    let mut figures = TestFigures::new();
    let segment = figures.segment((0.0, 0.0), (2.0, 0.0));
    for (other_start, other_end, expected) in [
        ((1.0, -1.0), (1.0, 1.0), vec![(1.0, 0.0)]),
        ((3.0, -1.0), (3.0, 1.0), vec![]),
        ((2.0, 0.0), (3.0, 0.0), vec![(2.0, 0.0)]),
        ((3.0, 0.0), (2.0, 0.0), vec![(2.0, 0.0)]),
        ((3.0, 0.0), (4.0, 0.0), vec![]),
        ((1.0, 0.0), (3.0, 0.0), vec![]),
        ((2.0, 0.0), (0.0, 0.0), vec![]),
        ((1.0, 0.0), (1.0, 0.0), vec![(1.0, 0.0)]),
        ((1.0, 1.0), (1.0, 1.0), vec![]),
    ] {
        let other_segment = figures.segment(other_start, other_end);
        assert_positions(segment_segment(&segment, &other_segment), &expected);
    }
    let point_segment = figures.segment((1.0, 1.0), (1.0, 1.0));
    assert_positions(
        segment_segment(&point_segment, &point_segment),
        &[(1.0, 1.0)],
    );
}

#[test]
fn circle_circle_handles_tangencies_containment_and_coincident_circles() {
    let mut figures = TestFigures::new();
    let circle = figures.circle((0.0, 0.0), (5.0, 0.0));
    for (other_center, other_radius_point, expected) in [
        ((8.0, 0.0), (13.0, 0.0), vec![(4.0, -3.0), (4.0, 3.0)]),
        ((10.0, 0.0), (15.0, 0.0), vec![(5.0, 0.0)]),
        ((3.0, 0.0), (5.0, 0.0), vec![(5.0, 0.0)]),
        ((11.0, 0.0), (16.0, 0.0), vec![]),
        ((1.0, 0.0), (2.0, 0.0), vec![]),
        ((0.0, 0.0), (5.0, 0.0), vec![]),
        ((0.0, 0.0), (2.0, 0.0), vec![]),
        ((5.0, 0.0), (5.0, 0.0), vec![(5.0, 0.0)]),
    ] {
        let other_circle = figures.circle(other_center, other_radius_point);
        assert_positions(circle_circle(&circle, &other_circle), &expected);
        assert_positions(circle_circle(&other_circle, &circle), &expected);
    }
    let point_circle = figures.circle((1.0, 1.0), (1.0, 1.0));
    assert_positions(circle_circle(&point_circle, &point_circle), &[(1.0, 1.0)]);
}

#[test]
fn undefined_and_non_finite_positions_do_not_create_points() {
    let mut figures = TestFigures::new();
    let circle = figures.circle((0.0, 0.0), (5.0, 0.0));
    let line = figures.line((-10.0, 0.0), (10.0, 0.0));
    let segment = figures.segment((0.0, -10.0), (0.0, 10.0));
    for undefined in [
        None,
        Some(Position {
            x: f64::NAN,
            y: 0.0,
        }),
        Some(Position {
            x: f64::INFINITY,
            y: 0.0,
        }),
    ] {
        circle.center.position.force(undefined);
        assert_positions(circle_line(&circle, &line), &[]);
        assert_positions(circle_segment(&circle, &segment), &[]);
        assert_positions(circle_circle(&circle, &circle), &[]);
        line.a.position.force(undefined);
        assert_positions(line_segment(&line, &segment), &[]);
        assert_positions(line_line(&line, &line), &[]);
        segment.a.position.force(undefined);
        assert_positions(segment_segment(&segment, &segment), &[]);
    }
}

#[test]
fn intersections_use_current_positions_and_support_different_scales() {
    let mut figures = TestFigures::new();
    for scale in [1e-150, 1.0, 1e150] {
        let circle = figures.circle((0.0, 0.0), (5.0 * scale, 0.0));
        let line = figures.line((3.0 * scale, -10.0 * scale), (3.0 * scale, 10.0 * scale));
        assert_positions(
            circle_line(&circle, &line),
            &[(3.0 * scale, -4.0 * scale), (3.0 * scale, 4.0 * scale)],
        );
        let other_circle = figures.circle((8.0 * scale, 0.0), (13.0 * scale, 0.0));
        assert_positions(
            circle_circle(&circle, &other_circle),
            &[(4.0 * scale, -3.0 * scale), (4.0 * scale, 3.0 * scale)],
        );
        line.a.position.force(Some(Position {
            x: 5.0 * scale,
            y: -10.0 * scale,
        }));
        line.b.position.force(Some(Position {
            x: 5.0 * scale,
            y: 10.0 * scale,
        }));
        assert_positions(circle_line(&circle, &line), &[(5.0 * scale, 0.0)]);
    }
}

#[test]
fn dyn_dispatch_covers_every_pair_in_both_orders_and_registers_creating_figures() {
    let mut figures = TestFigures::new();
    let first_figures: [Box<dyn Figure>; 3] = [
        Box::new(figures.circle((0.0, 0.0), (5.0, 0.0))),
        Box::new(figures.line((-10.0, 0.0), (10.0, 0.0))),
        Box::new(figures.segment((0.0, -10.0), (0.0, 10.0))),
    ];
    let second_figures: [Box<dyn Figure>; 3] = [
        Box::new(figures.circle((8.0, 0.0), (13.0, 0.0))),
        Box::new(figures.line((4.0, -10.0), (4.0, 10.0))),
        Box::new(figures.segment((-10.0, 3.0), (10.0, 3.0))),
    ];
    let expected = [
        [
            vec![(4.0, -3.0), (4.0, 3.0)],
            vec![(4.0, -3.0), (4.0, 3.0)],
            vec![(-4.0, 3.0), (4.0, 3.0)],
        ],
        [vec![(3.0, 0.0), (13.0, 0.0)], vec![(4.0, 0.0)], vec![]],
        [vec![], vec![], vec![(0.0, 3.0)]],
    ];
    for (first_index, first) in first_figures.iter().enumerate() {
        for (second_index, second) in second_figures.iter().enumerate() {
            for (creating_figure, other_figure) in [
                (first.as_ref(), second.as_ref()),
                (second.as_ref(), first.as_ref()),
            ] {
                let points_before = figures.points.len();
                let intersection_points =
                    creating_figure.intersection(&mut figures.points, other_figure);
                assert_eq!(
                    figures.points.len(),
                    points_before + intersection_points.len()
                );
                for intersection_point in &intersection_points {
                    assert_eq!(
                        intersection_point.intersection,
                        Some([creating_figure.id(), other_figure.id()])
                    );
                    assert!(figures.points.contains_key(&intersection_point.id));
                }
                assert_positions(
                    intersection_points
                        .iter()
                        .map(|point| point.position.get_value_untracked())
                        .collect(),
                    &expected[first_index][second_index],
                );
            }
        }
    }
}

#[test]
fn overflowing_distances_do_not_create_spurious_intersections() {
    let mut figures = TestFigures::new();
    let circle = figures.circle((-1e308, 0.0), (-1e308, 1.0));
    let distant_point_segment = figures.segment((1e308, 0.0), (1e308, 0.0));
    assert_positions(circle_segment(&circle, &distant_point_segment), &[]);
    let distant_line = figures.line((1e308, 0.0), (1e308, 1.0));
    assert_positions(circle_line(&circle, &distant_line), &[]);
}

#[test]
fn circles_with_very_different_radii_still_have_two_intersections() {
    let mut figures = TestFigures::new();
    let large_circle = figures.circle((0.0, 0.0), (1e9, 0.0));
    let small_circle = figures.circle((1e9, 0.0), (1e9, 1.0));
    for intersection_positions in [
        circle_circle(&large_circle, &small_circle),
        circle_circle(&small_circle, &large_circle),
    ] {
        assert_positions(intersection_positions.clone(), &[(1e9, -1.0), (1e9, 1.0)]);
        for position in intersection_positions.into_iter().flatten() {
            assert!((position.y.abs() - 1.0).abs() < 1e-6, "{position:?}");
        }
    }
}
