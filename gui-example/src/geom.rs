//! Generic 2-D geometry primitives — the point/segment math shared by
//! the modules that do it: the line routing ([`crate::routing`], whose
//! crossing-minimizing and bend-staggering passes build on
//! [`segments_intersect`] and [`segment_distance`]) and the tool hit
//! tests ([`crate::image_view::tools`], via
//! [`point_segment_distance`]).
//!
//! This module knows nothing about the domain — no `Rectangle`, no
//! `Line`: it operates on bare `egui` points and segments only. The
//! routing rules built on these primitives (which edge a line meets,
//! how several lines on one edge are spaced, the bend staggering) live
//! in [`crate::routing`].

use eframe::egui;

/// The distance (screen-space px) from the point `p` to the line
/// segment `a`–`b`: the perpendicular distance to the segment when the
/// foot of the perpendicular falls between `a` and `b`, otherwise the
/// distance to the nearer endpoint (a degenerate segment — `a == b` — is
/// the distance to that point). Used by the Delete/Color tool's line hit
/// test (per segment of the line's shape, tolerance
/// [`crate::model::LINE_HIT_PX`]) and by [`segment_distance`].
pub(crate) fn point_segment_distance(p: egui::Pos2, a: egui::Pos2, b: egui::Pos2) -> f32 {
    let ab = egui::vec2(b.x - a.x, b.y - a.y);
    let len_sq = (ab.x * ab.x + ab.y * ab.y).max(f32::EPSILON);
    let t = (((p.x - a.x) * ab.x + (p.y - a.y) * ab.y) / len_sq).clamp(0.0_f32, 1.0_f32);
    let foot = egui::pos2(a.x + t * ab.x, a.y + t * ab.y);
    p.distance(foot)
}

/// The orientation of the triple `a`, `b`, `c` — the sign of the cross
/// product of `b − a` and `c − a` (the segment-intersection test's
/// primitive):
fn orient(a: egui::Pos2, b: egui::Pos2, c: egui::Pos2) -> i32 {
    let cross = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    if cross > 0.0_f32 {
        1
    } else if cross < 0.0_f32 {
        -1
    } else {
        0
    }
}

/// `true` when the collinear point `p` lies on the segment `a`–`b`
/// (inside its bounding box):
fn on_segment(a: egui::Pos2, b: egui::Pos2, p: egui::Pos2) -> bool {
    orient(a, b, p) == 0
        && p.x >= a.x.min(b.x)
        && p.x <= a.x.max(b.x)
        && p.y >= a.y.min(b.y)
        && p.y <= a.y.max(b.y)
}

/// `true` when the segments `a`–`b` and `c`–`d` share any point — a
/// proper crossing, an endpoint touch or a collinear overlap (the
/// inclusive test is deliberate — [`crate::routing`]'s crossing
/// minimization counts touches and overlaps, too):
pub(crate) fn segments_intersect(
    a: egui::Pos2,
    b: egui::Pos2,
    c: egui::Pos2,
    d: egui::Pos2,
) -> bool {
    let (o1, o2) = (orient(a, b, c), orient(a, b, d));
    let (o3, o4) = (orient(c, d, a), orient(c, d, b));
    if o1 != o2 && o3 != o4 {
        return true;
    }
    on_segment(a, b, c) || on_segment(a, b, d) || on_segment(c, d, a) || on_segment(c, d, b)
}

/// The shortest distance between the two segments `a`–`b` and `c`–`d`
/// — `0` when the two segments share a point (a crossing, an endpoint
/// touch or a collinear overlap — the same inclusive test as
/// [`segments_intersect`]), otherwise the minimum of the four
/// endpoint-to-segment distances (each endpoint of one segment to the
/// other segment, via [`point_segment_distance`] — when the segments do
/// not share a point the closest pair always includes an endpoint of one
/// of them, so the four-endpoint minimum is the true distance).
pub(crate) fn segment_distance(
    a: egui::Pos2,
    b: egui::Pos2,
    c: egui::Pos2,
    d: egui::Pos2,
) -> f32 {
    if segments_intersect(a, b, c, d) {
        return 0.0;
    }
    point_segment_distance(a, c, d)
        .min(point_segment_distance(b, c, d))
        .min(point_segment_distance(c, a, b))
        .min(point_segment_distance(d, a, b))
}

#[cfg(test)]
#[path = "../test/geom_tests.rs"]
mod tests;
