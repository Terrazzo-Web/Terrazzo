//! Isolated intersections at the figures' current point positions.
//!
//! Segment endpoints are included. Missing/non-finite positions and undefined
//! lines (identical defining positions) produce no intersections. A zero-length
//! segment or zero-radius circle is a point. Coincident curves and segments
//! overlapping over a positive length have no isolated intersections.

use super::Figure;
use super::circle::Circle;
use super::line::Line;
use super::segment::Segment;
use crate::geometry::state::point::Point;
use crate::geometry::state::point::Position;
use crate::geometry::state::points::Points;

// Relative roundoff allowance, applied to lengths or normalized directions.
const TOLERANCE: f64 = 64.0 * f64::EPSILON;

pub fn circle_line(circle: &Circle, line: &Line) -> Vec<Option<Position>> {
    intersect_circle_and_path(circle_geometry(circle), line_geometry(line))
}

pub fn circle_segment(circle: &Circle, segment: &Segment) -> Vec<Option<Position>> {
    intersect_circle_and_path(circle_geometry(circle), segment_geometry(segment))
}

pub fn line_segment(line: &Line, segment: &Segment) -> Vec<Option<Position>> {
    intersect_paths(line_geometry(line), segment_geometry(segment))
}

pub fn line_line(first_line: &Line, second_line: &Line) -> Vec<Option<Position>> {
    intersect_paths(line_geometry(first_line), line_geometry(second_line))
}

pub fn segment_segment(first_segment: &Segment, second_segment: &Segment) -> Vec<Option<Position>> {
    intersect_paths(
        segment_geometry(first_segment),
        segment_geometry(second_segment),
    )
}

pub fn circle_circle(first_circle: &Circle, second_circle: &Circle) -> Vec<Option<Position>> {
    let (Some(first), Some(second)) = (
        circle_geometry(first_circle),
        circle_geometry(second_circle),
    ) else {
        return vec![];
    };
    let center_offset = difference(second.center, first.center);
    let center_distance = length(center_offset);
    if !center_distance.is_finite() {
        return vec![];
    }
    if first.radius == 0.0 {
        return if second.contains_point(first.center) {
            finite_positions(vec![first.center])
        } else {
            vec![]
        };
    }
    if second.radius == 0.0 {
        return if first.contains_point(second.center) {
            finite_positions(vec![second.center])
        } else {
            vec![]
        };
    }
    if center_distance == 0.0 {
        return vec![];
    }

    // Normalize lengths before squaring to avoid overflow for large circles.
    let scale = f64::max(f64::max(first.radius, second.radius), center_distance);
    let first_radius = first.radius / scale;
    let second_radius = second.radius / scale;
    let distance = center_distance / scale;
    if distance > first_radius + second_radius + TOLERANCE
        || distance < (first_radius - second_radius).abs() - TOLERANCE
    {
        return vec![];
    }
    let distance_to_chord = (distance * distance
        + (first_radius - second_radius) * (first_radius + second_radius))
        / (2.0 * distance);
    // Heron's factored area formula avoids subtracting nearly equal squares
    // when a small circle intersects a much larger circle.
    let radius_sum = first_radius + second_radius;
    let radius_difference = first_radius - second_radius;
    let outer_factor = (radius_sum + distance).sqrt() * f64::max(radius_sum - distance, 0.0).sqrt();
    let inner_factor = f64::max(distance + radius_difference, 0.0).sqrt()
        * f64::max(distance - radius_difference, 0.0).sqrt();
    let half_chord = outer_factor * (inner_factor / (2.0 * distance)) * scale;
    let direction = Position {
        x: center_offset.x / center_distance,
        y: center_offset.y / center_distance,
    };
    let chord_center = translated(first.center, direction, distance_to_chord * scale);
    if half_chord == 0.0 {
        finite_positions(vec![chord_center])
    } else {
        let perpendicular = Position {
            x: -direction.y,
            y: direction.x,
        };
        finite_positions(vec![
            translated(chord_center, perpendicular, half_chord),
            translated(chord_center, perpendicular, -half_chord),
        ])
    }
}

pub(super) fn exclude_shared_defining_points(
    points: &Points,
    creating_figures: [&dyn Figure; 2],
    intersection_positions: Vec<Option<Position>>,
) -> Vec<Option<Position>> {
    let [first, second] = creating_figures;
    let first_defining_points = first.points();
    let second_defining_points = second.points();
    let geometry_scale = first_defining_points
        .iter()
        .chain(&second_defining_points)
        .filter_map(|id| points.get(id)?.position.get_value_untracked())
        .map(|position| f64::max(position.x.abs(), position.y.abs()))
        .fold(f64::MIN_POSITIVE, f64::max);
    let shared_positions: Vec<_> = first_defining_points
        .into_iter()
        .filter(|id| second_defining_points.contains(id))
        .filter_map(|id| points.get(&id)?.position.get_value_untracked())
        .collect();
    intersection_positions
        .into_iter()
        .map(|position| {
            position.filter(|position| {
                !shared_positions.iter().any(|shared| {
                    // Allow the same roundoff as the intersection calculations. Only
                    // shared point IDs are excluded, never merely coincident points.
                    let scale = position.x.abs();
                    let scale = f64::max(position.y.abs(), scale);
                    let scale = f64::max(shared.x.abs(), scale);
                    let scale = f64::max(shared.y.abs(), scale);
                    let scale = f64::max(geometry_scale, scale);
                    f64::hypot(position.x - shared.x, position.y - shared.y) <= TOLERANCE * scale
                })
            })
        })
        .collect()
}

struct CircleGeometry {
    center: Position,
    radius: f64,
}

impl CircleGeometry {
    fn contains_point(&self, position: Position) -> bool {
        let distance_to_center = length(difference(position, self.center));
        distance_to_center.is_finite()
            && (distance_to_center - self.radius).abs()
                <= TOLERANCE * f64::max(distance_to_center, self.radius)
    }
}

struct LinearPath {
    start: Position,
    direction: Position,
    length: f64,
    bounded: bool,
}

impl LinearPath {
    fn contains_distance(&self, distance_from_start: f64) -> bool {
        let tolerance = TOLERANCE * f64::max(self.length, distance_from_start.abs());
        distance_from_start.is_finite()
            && (!self.bounded
                || (-tolerance..=self.length + tolerance).contains(&distance_from_start))
    }

    fn contains_point(&self, position: Position) -> bool {
        let offset = difference(position, self.start);
        if !is_finite(offset) {
            return false;
        }
        if self.length == 0.0 {
            return length(offset) == 0.0;
        }
        cross(offset, self.direction).abs() <= TOLERANCE * length(offset)
            && self.contains_distance(dot(offset, self.direction))
    }
}

fn circle_geometry(circle: &Circle) -> Option<CircleGeometry> {
    let center = position(&circle.center)?;
    let radius_point = position(&circle.radius_point)?;
    let radius = length(difference(radius_point, center));
    radius
        .is_finite()
        .then_some(CircleGeometry { center, radius })
}

fn line_geometry(line: &Line) -> Option<LinearPath> {
    linear_path(&line.a, &line.b, false)
}

fn segment_geometry(segment: &Segment) -> Option<LinearPath> {
    linear_path(&segment.a, &segment.b, true)
}

fn linear_path(start: &Point, end: &Point, bounded: bool) -> Option<LinearPath> {
    let start = position(start)?;
    let end = position(end)?;
    let offset = difference(end, start);
    let length = length(offset);
    if !length.is_finite() || (length == 0.0 && !bounded) {
        return None;
    }
    let direction = if length == 0.0 {
        Position::default()
    } else {
        Position {
            x: offset.x / length,
            y: offset.y / length,
        }
    };
    Some(LinearPath {
        start,
        direction,
        length,
        bounded,
    })
}

fn intersect_circle_and_path(
    circle: Option<CircleGeometry>,
    path: Option<LinearPath>,
) -> Vec<Option<Position>> {
    let (Some(circle), Some(path)) = (circle, path) else {
        return vec![];
    };
    if path.length == 0.0 {
        return if circle.contains_point(path.start) {
            finite_positions(vec![path.start])
        } else {
            vec![]
        };
    }
    let center_offset = difference(circle.center, path.start);
    if !is_finite(center_offset) {
        return vec![];
    }
    let distance_to_projection = dot(center_offset, path.direction);
    let distance_to_line = cross(center_offset, path.direction).abs();
    let tolerance = TOLERANCE * f64::max(circle.radius, distance_to_line);
    if !distance_to_line.is_finite() || distance_to_line > circle.radius + tolerance {
        return vec![];
    }
    let projection = translated(path.start, path.direction, distance_to_projection);
    if (distance_to_line - circle.radius).abs() <= tolerance {
        return if path.contains_distance(distance_to_projection) {
            finite_positions(vec![projection])
        } else {
            vec![]
        };
    }
    let distance_ratio = distance_to_line / circle.radius;
    let half_chord_length =
        circle.radius * ((1.0 - distance_ratio) * (1.0 + distance_ratio)).sqrt();
    let intersection_distances = [
        distance_to_projection - half_chord_length,
        distance_to_projection + half_chord_length,
    ];
    intersection_distances
        .into_iter()
        .map(|distance| {
            path.contains_distance(distance)
                .then(|| translated(path.start, path.direction, distance))
                .filter(|position| is_finite(*position))
        })
        .collect()
}

fn intersect_paths(
    first_path: Option<LinearPath>,
    second_path: Option<LinearPath>,
) -> Vec<Option<Position>> {
    let (Some(first), Some(second)) = (first_path, second_path) else {
        return vec![];
    };
    if first.length == 0.0 {
        return if second.contains_point(first.start) {
            finite_positions(vec![first.start])
        } else {
            vec![]
        };
    }
    if second.length == 0.0 {
        return if first.contains_point(second.start) {
            finite_positions(vec![second.start])
        } else {
            vec![]
        };
    }
    let start_offset = difference(second.start, first.start);
    if !is_finite(start_offset) {
        return vec![];
    }
    let direction_cross = cross(first.direction, second.direction);
    if direction_cross.abs() <= TOLERANCE {
        if !first.bounded
            || !second.bounded
            || cross(start_offset, first.direction).abs() > TOLERANCE * length(start_offset)
        {
            return vec![];
        }
        // Collinear segments have an isolated intersection only when they touch.
        let second_start_distance = dot(start_offset, first.direction);
        let second_end_distance =
            second_start_distance + second.length * dot(second.direction, first.direction);
        let overlap_start = f64::max(0.0, f64::min(second_start_distance, second_end_distance));
        let overlap_end = f64::min(
            first.length,
            f64::max(second_start_distance, second_end_distance),
        );
        let tolerance = TOLERANCE * f64::max(first.length, second.length);
        return if (overlap_end - overlap_start).abs() <= tolerance {
            finite_positions(vec![translated(
                first.start,
                first.direction,
                overlap_start,
            )])
        } else {
            vec![]
        };
    }
    let first_distance = cross(start_offset, second.direction) / direction_cross;
    let second_distance = cross(start_offset, first.direction) / direction_cross;
    if !first.contains_distance(first_distance) || !second.contains_distance(second_distance) {
        return vec![];
    }
    finite_positions(vec![translated(
        first.start,
        first.direction,
        first_distance,
    )])
}

fn position(point: &Point) -> Option<Position> {
    point
        .position
        .get_value_untracked()
        .filter(|position| is_finite(*position))
}

fn is_finite(position: Position) -> bool {
    position.x.is_finite() && position.y.is_finite()
}
fn finite_positions(positions: Vec<Position>) -> Vec<Option<Position>> {
    positions
        .into_iter()
        .map(|position| is_finite(position).then_some(position))
        .collect()
}
fn difference(end: Position, start: Position) -> Position {
    Position {
        x: end.x - start.x,
        y: end.y - start.y,
    }
}
fn translated(start: Position, direction: Position, distance: f64) -> Position {
    Position {
        x: start.x + direction.x * distance,
        y: start.y + direction.y * distance,
    }
}
fn dot(first: Position, second: Position) -> f64 {
    first.x * second.x + first.y * second.y
}
fn cross(first: Position, second: Position) -> f64 {
    first.x * second.y - first.y * second.x
}
fn length(vector: Position) -> f64 {
    f64::hypot(vector.x, vector.y)
}

#[cfg(test)]
#[path = "intersection/tests.rs"]
mod tests;
