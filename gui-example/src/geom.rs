//! Generic 2-D geometry primitives — the point/segment math shared by
//! the modules that do it: the tool hit tests
//! ([`crate::image_view::tools`], via [`point_segment_distance`]).
//!
//! This module knows nothing about the domain — no `Rectangle`, no
//! `Line`: it operates on bare `egui` points and segments only. The
//! routing rules built on top of the geometry (which edge a line meets,
//! how several lines on one edge are spaced, the grid path) live in
//! [`crate::routing`].

use eframe::egui;

/// The distance (screen-space px) from the point `p` to the line
/// segment `a`–`b`: the perpendicular distance to the segment when the
/// foot of the perpendicular falls between `a` and `b`, otherwise the
/// distance to the nearer endpoint (a degenerate segment — `a == b` — is
/// the distance to that point). Used by the Delete/Color tool's line hit
/// test (per segment of the line's shape, tolerance
/// [`crate::model::LINE_HIT_PX`]).
pub(crate) fn point_segment_distance(p: egui::Pos2, a: egui::Pos2, b: egui::Pos2) -> f32 {
    let ab = egui::vec2(b.x - a.x, b.y - a.y);
    let len_sq = (ab.x * ab.x + ab.y * ab.y).max(f32::EPSILON);
    let t = (((p.x - a.x) * ab.x + (p.y - a.y) * ab.y) / len_sq).clamp(0.0_f32, 1.0_f32);
    let foot = egui::pos2(a.x + t * ab.x, a.y + t * ab.y);
    p.distance(foot)
}

#[cfg(test)]
#[path = "../test/geom_tests.rs"]
mod tests;