//! The shapes of a playfield: walls, ramps and rubbers as simple lines.
use crate::model::{Outline, OutlineKind};
use vpin::vpx::gameitem::GameItemEnum;
use vpin::vpx::gameitem::dragpoint::DragPoint;

/// How far a simplified line may be off, in playfield widths: half a
/// millimeter on a real machine.
const TOLERANCE: f32 = 0.001;
/// Lines drawn between two points of a curve.
const STEPS: u8 = 8;
/// Above this height, a wall is over the playfield and not on it.
const ON_PLAYFIELD: f32 = 50.0;

type Point = (f32, f32);

pub struct Field {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl Field {
    pub fn place(&self, (x, y): Point) -> [f64; 2] {
        let round = |v: f32| (f64::from(v) * 1e4).round() / 1e4;
        [
            round((x - self.left) / self.width),
            round((y - self.top) / self.height),
        ]
    }

    /// Covers that lie over all of the playfield, and what is next to it.
    fn is_no_part(&self, points: &[Point]) -> bool {
        let range = |values: &mut dyn Iterator<Item = f32>| {
            values.fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)))
        };
        let (left, right) = range(&mut points.iter().map(|p| (p.0 - self.left) / self.width));
        let (top, bottom) = range(&mut points.iter().map(|p| (p.1 - self.top) / self.height));
        (right - left > 0.8 && bottom - top > 0.8)
            || left < -0.1
            || right > 1.1
            || top < -0.1
            || bottom > 1.1
    }
}

pub fn outline(item: &GameItemEnum, field: &Field) -> Option<Outline> {
    let (kind, points) = match item {
        GameItemEnum::Wall(w)
            if (w.is_collidable || w.is_top_bottom_visible)
                && w.height_bottom < ON_PLAYFIELD
                && w.height_top > 0.0 =>
        {
            (OutlineKind::Wall, curve(&w.drag_points, true))
        }
        GameItemEnum::Rubber(r) if r.is_visible || r.is_collidable => {
            (OutlineKind::Rubber, curve(&r.drag_points, true))
        }
        GameItemEnum::Ramp(r) if r.is_visible || r.is_collidable => {
            let middle = curve(&r.drag_points, false);
            (
                OutlineKind::Ramp,
                widen(&middle, r.width_bottom, r.width_top),
            )
        }
        _ => return None,
    };
    if points.len() < 3 || field.is_no_part(&points) {
        return None;
    }
    let points = simplify(&points, TOLERANCE * field.width);
    (points.len() > 2).then(|| Outline {
        kind,
        points: points.into_iter().map(|p| field.place(p)).collect(),
    })
}

/// The line through the points: a Catmull-Rom curve where they are smooth.
fn curve(points: &[DragPoint], closed: bool) -> Vec<Point> {
    let n = points.len();
    let at = |i: usize| (points[i % n].x, points[i % n].y);
    let mut line = Vec::new();
    if n < 2 {
        return line;
    }
    for i in 0..if closed { n } else { n - 1 } {
        let (p1, p2) = (at(i), at(i + 1));
        let (smooth1, smooth2) = (points[i].smooth, points[(i + 1) % n].smooth);
        line.push(p1);
        if !smooth1 && !smooth2 {
            continue;
        }
        let first = !closed && i == 0;
        let last = !closed && i + 2 == n;
        let p0 = if smooth1 && !first { at(i + n - 1) } else { p1 };
        let p3 = if smooth2 && !last { at(i + 2) } else { p2 };
        for step in 1..STEPS {
            let t = f32::from(step) / f32::from(STEPS);
            let mix = |a: f32, b: f32, c: f32, d: f32| {
                0.5 * (2.0 * b
                    + (c - a) * t
                    + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t
                    + (3.0 * b - a - 3.0 * c + d) * t * t * t)
            };
            line.push((mix(p0.0, p1.0, p2.0, p3.0), mix(p0.1, p1.1, p2.1, p3.1)));
        }
    }
    if !closed {
        line.push(at(n - 1));
    }
    line
}

/// Both sides of a ramp, from the line in its middle.
fn widen(middle: &[Point], from: f32, to: f32) -> Vec<Point> {
    let n = middle.len();
    if n < 2 {
        return Vec::new();
    }
    let side = |i: usize, sign: f32| {
        let (a, b) = (middle[i.saturating_sub(1)], middle[(i + 1).min(n - 1)]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length = dx.hypot(dy).max(f32::EPSILON);
        #[allow(clippy::cast_precision_loss)]
        let half = (from + (to - from) * i as f32 / (n - 1) as f32) / 2.0 * sign;
        (
            middle[i].0 - dy / length * half,
            middle[i].1 + dx / length * half,
        )
    };
    (0..n)
        .map(|i| side(i, 1.0))
        .chain((0..n).rev().map(|i| side(i, -1.0)))
        .collect()
}

/// Leaves out points that are close to the line without them (Douglas-Peucker).
fn simplify(points: &[Point], tolerance: f32) -> Vec<Point> {
    let (Some(&a), Some(&b)) = (points.first(), points.last()) else {
        return Vec::new();
    };
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let squared = dx * dx + dy * dy;
    let distance = |p: &Point| {
        let t = if squared > 0.0 {
            (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / squared).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
    };
    let far = (1..points.len().saturating_sub(1))
        .map(|i| (i, distance(&points[i])))
        .max_by(|a, b| a.1.total_cmp(&b.1));
    match far {
        Some((i, d)) if d > tolerance => {
            let mut line = simplify(&points[..=i], tolerance);
            line.pop();
            line.extend(simplify(&points[i..], tolerance));
            line
        }
        _ if points.len() == 1 => vec![a],
        _ => vec![a, b],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn straight_lines_need_two_points() {
        let line = [(0.0, 0.0), (1.0, 0.001), (2.0, 0.0), (2.0, 5.0)];
        assert_eq!(simplify(&line, 0.01), [(0.0, 0.0), (2.0, 0.0), (2.0, 5.0)]);
    }

    #[test]
    fn ramp_gets_its_width() {
        let ramp = widen(&[(0.0, 0.0), (0.0, 10.0)], 4.0, 2.0);
        assert_eq!(ramp, [(-2.0, 0.0), (-1.0, 10.0), (1.0, 10.0), (2.0, 0.0)]);
    }
}
