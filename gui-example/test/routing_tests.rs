//! Unit tests for the `routing` module — the code under test is
//! [src/routing.rs](../../src/routing.rs).
//!
//! This file is not compiled on its own: it is pulled into the crate as
//! `crate::routing::tests` by the `#[path]` declaration at the end of
//! `src/routing.rs`, so `use super::*;` below still reaches the
//! module's private items.
//!
//! The grid router's contract under test:
//! - a line's connection points sit on the edge each endpoint's facing
//!   rule assigns to it — the edge facing the other endpoint's center
//!   along the dominant center-to-center axis (a tie goes to the
//!   left/right pair);
//! - lines sharing one rectangle's edge are spaced evenly along it:
//!   the `i / (n + 1)` fractions of the edge length, ordered by the
//!   other endpoint's center coordinate along the edge (ties by line
//!   id);
//! - the travel between the connection points follows the routing grid
//!   (built from the connection points — every bend shares a coordinate
//!   with a connection point), and no two lines ever share a location,
//!   cross, or meet on a grid crossing (the exclusive-occupancy model;
//!   at most one line per grid crossing);
//! - the travel from each connection point to the line's first 90° bend
//!   is at least `MIN_STUB` (the minimum-stub rule — no bend right at a
//!   rectangle's edge); a rect pair whose facing edges leave a gap
//!   narrower than `2 * MIN_STUB` falls back to the straight dashed
//!   segment (the dashed fallback — `LineShape::dashed`, exempt from
//!   the grid invariants).

use super::*;

/// The tolerance with which coordinates are compared (f32 noise):
const TOL: f32 = 1e-3;

/// A rectangle of the given id, center and (width, height):
fn rect_at(id: u32, x: f32, y: f32, w: f32, h: f32) -> Rectangle {
    Rectangle {
        id,
        center: egui::pos2(x, y),
        size: egui::vec2(w, h),
        color: egui::Color32::from_rgb(255, 122, 89),
    }
}

/// A line of the given id connecting the rectangles `from` and `to`:
fn line(id: u32, from: u32, to: u32) -> Line {
    Line {
        id,
        from,
        to,
        color: egui::Color32::from_rgb(214, 214, 214),
    }
}

/// The resolved polyline of the line with id `target_id` in the document
/// `squares` / `lines`:
fn points_of(squares: &[Rectangle], lines: &[Line], target_id: u32) -> Vec<egui::Pos2> {
    let router = LineRouter::new(squares, lines);
    let line = lines
        .iter()
        .find(|l| l.id == target_id)
        .expect("the target line is in the document");
    router
        .shape_of(line)
        .expect("both endpoint rectangles exist")
        .points
}

/// Whether `p` lies on a routing grid line seeded by a connection
/// point: its x or its y equals the x or y of one of the polyline's two
/// connection points (first / last). The routing grid is built from the
/// connection points (see the module docs of `src/routing.rs`): every
/// travel segment of a line runs along a grid line, and the grid lines
/// are the connection-point coordinates (plus the turn lines the
/// refinement adds) — so every bend shares a coordinate with a
/// connection point:
fn on_connection_line(p: egui::Pos2, first: egui::Pos2, last: egui::Pos2) -> bool {
    (p.x - first.x).abs() < TOL
        || (p.x - last.x).abs() < TOL
        || (p.y - first.y).abs() < TOL
        || (p.y - last.y).abs() < TOL
}

/// Asserts that every segment of the polyline is axis-aligned (each
/// consecutive pair of points shares an x or a y):
fn assert_axis_aligned(points: &[egui::Pos2]) {
    for pair in points.windows(2) {
        let aligned = (pair[0].x - pair[1].x).abs() < TOL || (pair[0].y - pair[1].y).abs() < TOL;
        assert!(aligned, "segment {:?}–{:?} is not axis-aligned", pair[0], pair[1]);
    }
}

/// Asserts that every point of the polyline except the two connection
/// points shares a coordinate (x or y) with a connection point — the
/// travel follows the routing grid (see [`on_connection_line`]):
fn assert_follows_grid(points: &[egui::Pos2]) {
    assert!(points.len() >= 2);
    let first = points[0];
    let last = *points.last().expect("the polyline has a last point");
    for p in &points[1..points.len() - 1] {
        assert!(
            on_connection_line(*p, first, last),
            "point {p:?} is not on a grid line through a connection point"
        );
    }
}

/// `true` when the two axis-aligned segments `a`–`b` and `c`–`d` share
/// a stretch of positive length (a visible overlap — a single-point
/// touch does not count):
fn segments_overlap(a: egui::Pos2, b: egui::Pos2, c: egui::Pos2, d: egui::Pos2) -> bool {
    let a_horiz = (a.y - b.y).abs() < TOL;
    let c_horiz = (c.y - d.y).abs() < TOL;
    if a_horiz && c_horiz {
        // Both horizontal — only collinear ones can overlap:
        if (a.y - c.y).abs() >= TOL {
            return false; // different rows
        }
        let (a0, a1) = (a.x.min(b.x), a.x.max(b.x));
        let (c0, c1) = (c.x.min(d.x), c.x.max(d.x));
        a0 < c1 && c0 < a1
    } else if !a_horiz && !c_horiz {
        // Both vertical — only collinear ones can overlap:
        if (a.x - c.x).abs() >= TOL {
            return false; // different columns
        }
        let (a0, a1) = (a.y.min(b.y), a.y.max(b.y));
        let (c0, c1) = (c.y.min(d.y), c.y.max(d.y));
        a0 < c1 && c0 < a1
    } else {
        // Perpendicular — at most a point touch, no positive-length
        // overlap:
        false
    }
}

/// `true` when the two axis-aligned segments `a`–`b` and `c`–`d`
/// properly cross (each cuts strictly through the other's interior — a
/// touch at an endpoint does not count):
fn segments_properly_cross(a: egui::Pos2, b: egui::Pos2, c: egui::Pos2, d: egui::Pos2) -> bool {
    // One of the two must be horizontal and the other vertical:
    let (h, v) = if (a.y - b.y).abs() < TOL {
        (Some((a, b)), Some((c, d)))
    } else if (c.y - d.y).abs() < TOL {
        (Some((c, d)), Some((a, b)))
    } else {
        return false; // both vertical (or degenerate) — no proper crossing
    };
    let (h0, h1) = h.unwrap();
    let (v0, v1) = v.unwrap();
    let hy = h0.y;
    let vx = v0.x;
    let (hx0, hx1) = (h0.x.min(h1.x), h0.x.max(h1.x));
    let (vy0, vy1) = (v0.y.min(v1.y), v0.y.max(v1.y));
    hx0 < vx && vx < hx1 && vy0 < hy && hy < vy1
}

/// Asserts that no two lines of the document `squares` / `lines` share a
/// location (a stretch of positive length), properly cross, or meet on a
/// grid crossing — the routing invariants (no overlap, no crossing, at
/// most one line per grid crossing):
fn assert_no_overlap_or_crossing(squares: &[Rectangle], lines: &[Line]) {
    let all_points: Vec<Vec<egui::Pos2>> =
        lines.iter().map(|l| points_of(squares, lines, l.id)).collect();
    for (i, pts_a) in all_points.iter().enumerate() {
        for (j, pts_b) in all_points.iter().enumerate().skip(i + 1) {
            for seg_a in pts_a.windows(2) {
                for seg_b in pts_b.windows(2) {
                    assert!(
                        !segments_overlap(seg_a[0], seg_a[1], seg_b[0], seg_b[1]),
                        "lines {} and {} overlap: {:?}–{:?} / {:?}–{:?}",
                        lines[i].id,
                        lines[j].id,
                        seg_a[0],
                        seg_a[1],
                        seg_b[0],
                        seg_b[1]
                    );
                    assert!(
                        !segments_properly_cross(seg_a[0], seg_a[1], seg_b[0], seg_b[1]),
                        "lines {} and {} cross: {:?}–{:?} / {:?}–{:?}",
                        lines[i].id,
                        lines[j].id,
                        seg_a[0],
                        seg_a[1],
                        seg_b[0],
                        seg_b[1]
                    );
                }
            }
        }
    }
    // At most one line touches any grid crossing (the user requirement:
    // lines must not meet on the crossing of a vertical and a horizontal
    // grid line — see the module docs of src/routing.rs). The routing
    // grid is derived from the routes themselves, the way the router
    // builds it: the V→V lines contribute their turn columns (the
    // vertical grid lines) and their connection points' y (the
    // horizontal grid lines), the H→H lines their turn rows and their
    // connection points' x:
    let mut xs: Vec<f32> = Vec::new();
    let mut ys: Vec<f32> = Vec::new();
    for pts in &all_points {
        if pts.len() != 4 {
            continue; // a direct segment — no turn to contribute
        }
        if (pts[0].y - pts[1].y).abs() < TOL {
            // V→V: the first segment runs along the row through the
            // connection points — pts[1] is the turn bend:
            xs.push(pts[1].x);
            ys.push(pts[0].y);
            ys.push(pts[3].y);
        } else {
            // H→H (the mirror image): pts[1] is the turn bend:
            ys.push(pts[1].y);
            xs.push(pts[0].x);
            xs.push(pts[3].x);
        }
    }
    let dedup = |coords: &mut Vec<f32>| {
        coords.sort_by(|a, b| a.total_cmp(b));
        coords.dedup_by(|a, b| (*a - *b).abs() < TOL);
    };
    dedup(&mut xs);
    dedup(&mut ys);
    // The grid crossings each line touches — (vertical, horizontal grid
    // line index) pairs; a line touches a crossing when the point lies
    // on one of its segments (endpoints included):
    let touched: Vec<std::collections::HashSet<(usize, usize)>> = all_points
        .iter()
        .map(|pts| {
            let mut set = std::collections::HashSet::new();
            for seg in pts.windows(2) {
                if (seg[0].y - seg[1].y).abs() < TOL {
                    // Horizontal segment at row seg[0].y, x span:
                    let (x0, x1) = (seg[0].x.min(seg[1].x), seg[0].x.max(seg[1].x));
                    let Ok(yi) = ys.binary_search_by(|g| g.total_cmp(&seg[0].y)) else {
                        continue; // the row is not a grid line — no crossing on it
                    };
                    for (xi, &x) in xs.iter().enumerate() {
                        if x0 <= x && x <= x1 {
                            set.insert((xi, yi));
                        }
                    }
                } else if (seg[0].x - seg[1].x).abs() < TOL {
                    // Vertical segment at column seg[0].x, y span:
                    let (y0, y1) = (seg[0].y.min(seg[1].y), seg[0].y.max(seg[1].y));
                    let Ok(xi) = xs.binary_search_by(|g| g.total_cmp(&seg[0].x)) else {
                        continue;
                    };
                    for (yi, &y) in ys.iter().enumerate() {
                        if y0 <= y && y <= y1 {
                            set.insert((xi, yi));
                        }
                    }
                }
            }
            set
        })
        .collect();
    for i in 0..touched.len() {
        for j in (i + 1)..touched.len() {
            assert!(
                touched[i].is_disjoint(&touched[j]),
                "lines {} and {} meet on a grid crossing: {} shared crossing(s)",
                lines[i].id,
                lines[j].id,
                touched[i].intersection(&touched[j]).count()
            );
        }
    }
}

#[test]
fn connection_points_land_on_the_facing_edges() {
    // b to the right of a (dominant x) → a's right-edge midpoint to
    // b's left-edge midpoint (at each rect's center y); the connection
    // points share a row, so the route is the direct segment:
    let a = rect_at(1, 60.0, 60.0, 20.0, 20.0); // x 50..70
    let b = rect_at(2, 100.0, 60.0, 20.0, 20.0); // x 90..110
    assert_eq!(
        points_of(&[a, b], &[line(1, 1, 2)], 1),
        vec![egui::pos2(70.0, 60.0), egui::pos2(90.0, 60.0)]
    );
    // reversed — the connection points stay on the two rectangles'
    // facing edges (a's left / b's right):
    assert_eq!(
        points_of(&[b, a], &[line(1, 2, 1)], 1),
        vec![egui::pos2(90.0, 60.0), egui::pos2(70.0, 60.0)]
    );
    // b below a (dominant y) → a's bottom-edge midpoint to b's
    // top-edge midpoint (at each rect's center x):
    let a = rect_at(1, 80.0, 60.0, 20.0, 20.0); // y 50..70
    let b = rect_at(2, 80.0, 100.0, 20.0, 20.0); // y 90..110
    assert_eq!(
        points_of(&[a, b], &[line(1, 1, 2)], 1),
        vec![egui::pos2(80.0, 70.0), egui::pos2(80.0, 90.0)]
    );
    // reversed (b's bottom / a's top):
    assert_eq!(
        points_of(&[b, a], &[line(1, 2, 1)], 1),
        vec![egui::pos2(80.0, 90.0), egui::pos2(80.0, 70.0)]
    );
    // a tie (|dx| == |dy|) goes to the left/right pair — the connection
    // points sit at the rects' center y / center x respectively:
    let a = rect_at(1, 80.0, 80.0, 20.0, 20.0);
    let b = rect_at(2, 120.0, 120.0, 20.0, 20.0);
    let pts = points_of(&[a, b], &[line(1, 1, 2)], 1);
    assert!((pts[0].x - 90.0).abs() < TOL && (pts[0].y - 80.0).abs() < TOL);
    assert!((pts[pts.len() - 1].x - 110.0).abs() < TOL && (pts[pts.len() - 1].y - 120.0).abs() < TOL);
    // the dominant axis wins over a small offset on the other one — the
    // facing edges are still the left/right pair:
    let a = rect_at(1, 80.0, 80.0, 20.0, 20.0); // y 70..90
    let b = rect_at(2, 120.0, 90.0, 20.0, 20.0); // y 80..100
    let pts = points_of(&[a, b], &[line(1, 1, 2)], 1);
    assert!((pts[0].x - 90.0).abs() < TOL && (pts[0].y - 80.0).abs() < TOL);
    assert!((pts[pts.len() - 1].x - 110.0).abs() < TOL && (pts[pts.len() - 1].y - 90.0).abs() < TOL);
    // a wide rectangle — the connection point sits on its right edge's
    // midpoint (center y), not on its center:
    let a = rect_at(1, 40.0, 80.0, 30.0, 20.0); // x 25..55
    let b = rect_at(2, 100.0, 80.0, 20.0, 20.0);
    assert_eq!(
        points_of(&[a, b], &[line(1, 1, 2)], 1),
        vec![egui::pos2(55.0, 80.0), egui::pos2(90.0, 80.0)]
    );
}

#[test]
fn lines_sharing_an_edge_are_spaced_evenly() {
    // b and c to the right of a (dominant x) — both lines land on a's
    // right edge (x = 70, y 45..75, length 30): with two lines on the
    // edge the slots are 1/3 and 2/3 of the way along it, ordered by
    // the other endpoint's center coordinate along the edge (b, the
    // higher one, first) — so a's connection points are 10 units
    // (30 / (2 + 1)) apart:
    let a = rect_at(1, 60.0, 60.0, 20.0, 30.0); // x 50..70, y 45..75
    let b = rect_at(2, 100.0, 50.0, 20.0, 20.0);
    let c = rect_at(3, 100.0, 70.0, 20.0, 20.0);
    let pts_ab = points_of(&[a, b, c], &[line(1, 1, 2), line(2, 1, 3)], 1);
    let pts_ac = points_of(&[a, b, c], &[line(1, 1, 2), line(2, 1, 3)], 2);
    assert!((pts_ab[0].y - 55.0).abs() < TOL); // 45 + 30 / 3
    assert!((pts_ac[0].y - 65.0).abs() < TOL); // 45 + 2 * 30 / 3
    assert!((pts_ab[0].x - 70.0).abs() < TOL && (pts_ac[0].x - 70.0).abs() < TOL);

    // three lines on the edge → 1/4, 2/4 and 3/4 of the way along it,
    // still ordered by the other endpoint's center coordinate:
    let d = rect_at(4, 100.0, 90.0, 20.0, 20.0);
    let lines = [line(1, 1, 2), line(2, 1, 3), line(3, 1, 4)];
    assert!((points_of(&[a, b, c, d], &lines, 1)[0].y - 52.5).abs() < TOL);
    assert!((points_of(&[a, b, c, d], &lines, 2)[0].y - 60.0).abs() < TOL);
    assert!((points_of(&[a, b, c, d], &lines, 3)[0].y - 67.5).abs() < TOL);

    // a tie in the ordering key (both other endpoints at the same center
    // coordinate along the edge) breaks on the line id — the line with
    // the *smaller* id gets the slot nearer the edge's start, no matter
    // the order the lines sit in:
    let e = rect_at(5, 100.0, 50.0, 20.0, 20.0); // same center y as b
    let lines = [line(5, 1, 2), line(2, 1, 5)];
    assert!((points_of(&[a, b, e], &lines, 2)[0].y - 55.0).abs() < TOL); // id 2 → 1/3
    assert!((points_of(&[a, b, e], &lines, 5)[0].y - 65.0).abs() < TOL); // id 5 → 2/3

    // lines on *different* edges of the same rectangle are spaced
    // independently — each edge's lines see only their own:
    let f = rect_at(6, 60.0, 20.0, 20.0, 20.0); // above a
    let lines = [line(1, 1, 2), line(2, 1, 3), line(4, 1, 6)];
    // a's right edge carries lines 1 and 2 (1/3, 2/3 → y 55, 65), a's
    // top edge carries line 4 alone (1/2 — the edge's midpoint):
    assert!((points_of(&[a, b, c, f], &lines, 1)[0].y - 55.0).abs() < TOL);
    assert!((points_of(&[a, b, c, f], &lines, 2)[0].y - 65.0).abs() < TOL);
    let top = points_of(&[a, b, c, f], &lines, 4);
    assert!((top[0].x - 60.0).abs() < TOL && (top[0].y - 45.0).abs() < TOL);
}

#[test]
fn the_direct_case_is_the_plain_two_point_segment() {
    // The connection points share a row (b right of a, same center y)
    // → the route is exactly the segment between them:
    let a = rect_at(1, 60.0, 60.0, 20.0, 20.0);
    let b = rect_at(2, 100.0, 60.0, 20.0, 20.0);
    assert_eq!(
        points_of(&[a, b], &[line(1, 1, 2)], 1),
        vec![egui::pos2(70.0, 60.0), egui::pos2(90.0, 60.0)]
    );
    // …and share a column (b below a, same center x):
    let a = rect_at(1, 80.0, 60.0, 20.0, 20.0);
    let b = rect_at(2, 80.0, 100.0, 20.0, 20.0);
    assert_eq!(
        points_of(&[a, b], &[line(1, 1, 2)], 1),
        vec![egui::pos2(80.0, 70.0), egui::pos2(80.0, 90.0)]
    );
}

#[test]
fn the_route_follows_the_grid() {
    // b is right of a but offset downward (tie → x dominant): the
    // connection points (93, 82) and (115, 124) do not share a row or
    // column, so the route must bend — every bend shares a coordinate
    // with a connection point, and the travel leaves / approaches the
    // edges perpendicularly:
    let a = rect_at(1, 83.0, 82.0, 20.0, 20.0); // x 73..93, y 72..92
    let b = rect_at(2, 125.0, 124.0, 20.0, 20.0); // x 115..135
    let pts = points_of(&[a, b], &[line(1, 1, 2)], 1);
    assert!((pts[0].x - 93.0).abs() < TOL && (pts[0].y - 82.0).abs() < TOL);
    assert!((pts[pts.len() - 1].x - 115.0).abs() < TOL && (pts[pts.len() - 1].y - 124.0).abs() < TOL);
    assert_follows_grid(&pts);
    assert_axis_aligned(&pts);
    // the turn line sits at the midpoint of the gap between the facing
    // edges (x = (93 + 115) / 2 = 104) — the travel leaves a's right
    // edge perpendicular to it, along the row through the connection
    // point:
    assert!((pts[1].x - 104.0).abs() < TOL && (pts[1].y - 82.0).abs() < TOL);
    // the arrival stub approaches b's left edge from outside (x < 115),
    // perpendicular to it:
    let last = pts[pts.len() - 1];
    let stub = pts[pts.len() - 2];
    assert!((stub.y - last.y).abs() < TOL);
    assert!(stub.x < last.x - TOL);

    // the same for a line arriving at a *bottom* edge: the arrival stub
    // approaches from below (y greater than the edge's):
    let a = rect_at(1, 60.0, 60.0, 20.0, 20.0);
    let b = rect_at(2, 100.0, 100.0, 20.0, 20.0); // b right of a, offset down
    let pts = points_of(&[a, b], &[line(1, 1, 2)], 1);
    assert_follows_grid(&pts);
    assert_axis_aligned(&pts);
    // a's right edge (x = 70) → the departure stub is horizontal at
    // y = 60; b's left edge (x = 90) → the arrival stub is horizontal
    // at y = 100 — but the connection points do not share a row here
    // (a's center y = 60, b's center y = 100), so the route bends:
    assert!((pts[0].y - 60.0).abs() < TOL);
    assert!((pts[pts.len() - 1].y - 100.0).abs() < TOL);

    // a tie case where the departure and arrival grid lines coincide
    // (both connection points sit on grid lines): the route still
    // follows the grid and the stubs stay perpendicular:
    let a = rect_at(1, 80.0, 80.0, 20.0, 20.0); // x 70..90, y 70..90
    let b = rect_at(2, 120.0, 120.0, 20.0, 20.0); // x 110..130
    let pts = points_of(&[a, b], &[line(1, 1, 2)], 1);
    assert!((pts[0].x - 90.0).abs() < TOL && (pts[0].y - 80.0).abs() < TOL);
    assert!((pts[pts.len() - 1].x - 110.0).abs() < TOL && (pts[pts.len() - 1].y - 120.0).abs() < TOL);
    assert_follows_grid(&pts);
    assert_axis_aligned(&pts);
    // the departure stub leaves a's right edge (x = 90) toward +x, the
    // arrival stub approaches b's left edge (x = 110) from outside:
    assert!((pts[1].y - 80.0).abs() < TOL && pts[1].x > 90.0 + TOL);
    let last = pts[pts.len() - 1];
    let stub = pts[pts.len() - 2];
    assert!((stub.y - last.y).abs() < TOL && stub.x < last.x - TOL);
}

#[test]
fn the_squares_svg_repro_routes_without_overlap_or_crossing() {
    // The geometry of the user's `squares.svg` repro: three ~16-unit
    // rectangles and five lines (2→4, 3→2, 2→3, 3→4, 4→2) — with two
    // lines on rectangle 2's right edge, two on its top edge, two on
    // rectangle 3's left edge and three on rectangle 4's bottom edge.
    // The router must resolve the connection points and route every
    // line on the grid without any two lines sharing a location or
    // crossing:
    let r2 = rect_at(2, 53.785, 97.245, 16.03, 16.03); // x 45.77..61.80, y 89.23..105.26
    let r3 = rect_at(3, 118.21, 96.01, 16.08, 16.08); // x 110.17..126.25, y 87.97..104.05
    let r4 = rect_at(4, 106.985, 32.125, 16.09, 16.09); // x 98.94..115.03, y 24.08..40.17
    let lines = [
        line(1, 2, 4),
        line(2, 3, 2),
        line(3, 2, 3),
        line(4, 3, 4),
        line(5, 4, 2),
    ];
    let squares = [r2, r3, r4];

    // The connection points — the edge occupant lists order the lines by
    // (the other endpoint's center coordinate along the edge, line id):
    // - r2's top edge: lines 1 and 5 (tie on the key → by id), 1/3, 2/3;
    // - r2's right edge: lines 2 and 3, 1/3, 2/3;
    // - r3's left edge: lines 2 and 3, 1/3, 2/3;
    // - r3's top edge: line 4 alone, 1/2;
    // - r4's bottom edge: lines 1, 5 and 4 (1 and 5 tie on the key →
    //   by id), 1/4, 2/4, 3/4.
    let expect = [
        // (line id, from point, to point):
        (1u32, egui::pos2(45.77 + 16.03 / 3.0, 89.23), egui::pos2(98.94 + 16.09 / 4.0, 40.17)),
        (2, egui::pos2(110.17, 87.97 + 16.08 / 3.0), egui::pos2(61.80, 89.23 + 16.03 / 3.0)),
        (3, egui::pos2(61.80, 89.23 + 2.0 * 16.03 / 3.0), egui::pos2(110.17, 87.97 + 2.0 * 16.08 / 3.0)),
        (4, egui::pos2(118.21, 87.97), egui::pos2(98.94 + 3.0 * 16.09 / 4.0, 40.17)),
        (5, egui::pos2(98.94 + 16.09 / 2.0, 40.17), egui::pos2(45.77 + 2.0 * 16.03 / 3.0, 89.23)),
    ];
    for (id, from, to) in expect {
        let pts = points_of(&squares, &lines, id);
        assert!(
            (pts[0].x - from.x).abs() < TOL && (pts[0].y - from.y).abs() < TOL,
            "line {id}: from point {:?}, expected {from:?}",
            pts[0]
        );
        let last = *pts.last().expect("the route has a last point");
        assert!(
            (last.x - to.x).abs() < TOL && (last.y - to.y).abs() < TOL,
            "line {id}: to point {last:?}, expected {to:?}"
        );
        assert_follows_grid(&pts);
        assert_axis_aligned(&pts);
    }

    assert_no_overlap_or_crossing(&squares, &lines);
}

#[test]
fn the_two_rect_squares_svg_repro_routes_without_overlap_or_crossing() {
    // The geometry of the user's `squares.svg` repro (the two-rectangle
    // version): two lines between two rectangles — both lines land on
    // the facing edges (each edge carries both lines; the key ties → the
    // lines order by id: 1 at the 1/3 slot, 2 at the 2/3 slot). The
    // lines' spans overlap partially (the connection points order 1, 2
    // along *both* facing edges), so the turn lines must come out in the
    // orientation's crossing-free order (the router's per-pair ordering
    // rule — see the module docs of `src/routing.rs`): the line whose connection
    // point sits at the smaller departure coordinate turns at the
    // coordinate closer to the arrival edge — with the departure edge at
    // coordinate D and the arrival edge at R, D < R (the travel runs
    // toward the larger coordinates) makes the turns descend along the
    // routing order, D > R makes them ascend. The user's file was saved
    // in both orientations, so the test covers both:
    //
    // - rectangle 1 *above* rectangle 2 (D < R — turns descend);
    // - rectangle 1 *below* rectangle 2 (D > R — turns ascend).
    let lines = [line(1, 1, 2), line(2, 1, 2)];
    for (squares, turns_descend) in [
        // Rectangle 1 above rectangle 2 — the user's current geometry
        // (D = 34.43 < R = 57.84):
        (
            [rect_at(1, 70.545, 26.415, 16.03, 16.03), rect_at(2, 87.095, 65.865, 16.05, 16.05)],
            true,
        ),
        // Rectangle 1 below rectangle 2 — the mirrored geometry
        // (D = 88.05 > R = 73.89):
        (
            [rect_at(1, 62.195, 96.065, 16.03, 16.03), rect_at(2, 87.095, 65.865, 16.05, 16.05)],
            false,
        ),
    ] {
        // The connection points: the facing edges carry lines 1 and 2
        // (tie on the key → by id) at 1/3 and 2/3. The lines route in id
        // order, so the turn rows must come out ordered like the
        // connection points *in the travel direction* — descending when
        // D < R, ascending when D > R:
        let (r1, r2) = (squares[0], squares[1]);
        let (ra, rb) = (r1.rect(), r2.rect());
        let from_y = if r2.center.y > r1.center.y { ra.max.y } else { ra.min.y };
        let to_y = if r1.center.y < r2.center.y { rb.min.y } else { rb.max.y };
        let expect = [
            // (line id, from point, to point):
            (
                1u32,
                egui::pos2(ra.min.x + ra.width() / 3.0, from_y),
                egui::pos2(rb.min.x + rb.width() / 3.0, to_y),
            ),
            (
                2,
                egui::pos2(ra.min.x + 2.0 * ra.width() / 3.0, from_y),
                egui::pos2(rb.min.x + 2.0 * rb.width() / 3.0, to_y),
            ),
        ];
        let mut turn_ys = Vec::new();
        for (id, from, to) in expect {
            let pts = points_of(&squares, &lines, id);
            assert!(
                (pts[0].x - from.x).abs() < TOL && (pts[0].y - from.y).abs() < TOL,
                "line {id}: from point {:?}, expected {from:?}",
                pts[0]
            );
            let last = *pts.last().expect("the route has a last point");
            assert!(
                (last.x - to.x).abs() < TOL && (last.y - to.y).abs() < TOL,
                "line {id}: to point {last:?}, expected {to:?}",
            );
            assert_follows_grid(&pts);
            assert_axis_aligned(&pts);
            // The route bends twice (H→H): its turn row is the y of the
            // middle points:
            assert_eq!(pts.len(), 4, "line {id}: the route bends twice");
            assert!((pts[1].y - pts[2].y).abs() < TOL, "line {id}: the turn row is flat");
            turn_ys.push(pts[1].y);
        }
        if turns_descend {
            assert!(
                turn_ys[0] > turn_ys[1],
                "D < R: the turns must descend along the routing order: {:?}",
                turn_ys
            );
        } else {
            assert!(
                turn_ys[0] < turn_ys[1],
                "D > R: the turns must ascend along the routing order: {:?}",
                turn_ys
            );
        }

        // No two lines share a location (a stretch of positive length)
        // and no two lines properly cross:
        assert_no_overlap_or_crossing(&squares, &lines);
    }
}

#[test]
fn the_user_squares_svg_repro_routes_without_overlap_or_crossing() {
    // The geometry of the user's `squares.svg` repro file as saved by
    // the current app: three ~16-unit rectangles — 1 top-left, 2 bottom-
    // right, 3 bottom-left — and four lines: two 1→2 lines and an
    // antiparallel 2→3 / 3→2 pair. The two 1→2 lines are the ddaa
    // arrangement of their pair (the turns must descend along the
    // routing order: the lower-id line's turn row is the larger one);
    // the antiparallel pair is aadd (its turns descend too — the
    // per-pair ordering rule). The {1,2} pair is H→H (the facing edges
    // are horizontal — rect 1's bottom edge to rect 2's top edge), the
    // {2,3} pair V→V (rect 2's left edge to rect 3's right edge). The
    // lines of the two pairs travel through the same corridor: the
    // router must keep every pair's turns ordered and place them so no
    // two lines cross, overlap, or meet on a grid crossing — the user's
    // report was that two lines met on the grid crossing (77.25,
    // 71.96): at most one line may touch a grid crossing (the module
    // docs of src/routing.rs, *One line per grid crossing*):
    let r1 = rect_at(1, 79.925, 51.235, 16.01, 16.01); // x 71.92..87.93, y 43.23..59.24
    let r2 = rect_at(2, 107.37, 94.54, 16.02, 16.02); // x 99.36..115.38, y 86.53..102.55
    let r3 = rect_at(3, 36.33, 74.64, 16.06, 16.06); // x 28.30..44.36, y 66.61..82.67
    let lines = [line(1, 1, 2), line(2, 1, 2), line(3, 2, 3), line(4, 3, 2)];
    let squares = [r1, r2, r3];

    // The connection points — the edge occupant lists order the lines by
    // (the other endpoint's center coordinate along the edge, line id);
    // every edge here carries two lines with tied keys, so the ids break
    // the tie — lines 1 / 2 (or 3 / 4) at 1/3, 2/3:
    // - r1's bottom edge: lines 1 and 2 (the other endpoint is r2);
    // - r2's top edge: lines 1 and 2 (the other endpoint is r1);
    // - r2's left edge: lines 3 and 4 (the other endpoint is r3);
    // - r3's right edge: lines 3 and 4 (the other endpoint is r2).
    let expect = [
        // (line id, from point, to point):
        (
            1u32,
            egui::pos2(71.92 + 16.01 / 3.0, 59.24),
            egui::pos2(99.36 + 16.02 / 3.0, 86.53),
        ),
        (
            2,
            egui::pos2(71.92 + 2.0 * 16.01 / 3.0, 59.24),
            egui::pos2(99.36 + 2.0 * 16.02 / 3.0, 86.53),
        ),
        (
            3,
            egui::pos2(99.36, 86.53 + 16.02 / 3.0),
            egui::pos2(44.36, 66.61 + 16.06 / 3.0),
        ),
        (
            4,
            egui::pos2(44.36, 66.61 + 2.0 * 16.06 / 3.0),
            egui::pos2(99.36, 86.53 + 2.0 * 16.02 / 3.0),
        ),
    ];
    let mut turn_coords = Vec::new();
    for (id, from, to) in expect {
        let pts = points_of(&squares, &lines, id);
        assert!(
            (pts[0].x - from.x).abs() < TOL && (pts[0].y - from.y).abs() < TOL,
            "line {id}: from point {:?}, expected {from:?}",
            pts[0]
        );
        let last = *pts.last().expect("the route has a last point");
        assert!(
            (last.x - to.x).abs() < TOL && (last.y - to.y).abs() < TOL,
            "line {id}: to point {last:?}, expected {to:?}"
        );
        assert_follows_grid(&pts);
        assert_axis_aligned(&pts);
        // Every line bends twice; the {1,2} pair is H→H (its turn is a
        // row — pts[1] / pts[2] share its y), the {2,3} pair V→V (its
        // turn is a column — pts[1] / pts[2] share its x):
        assert_eq!(pts.len(), 4, "line {id}: the route bends twice");
        let turn = if id <= 2 {
            assert!(
                (pts[1].y - pts[2].y).abs() < TOL,
                "line {id}: the turn row is straight"
            );
            pts[1].y
        } else {
            assert!(
                (pts[1].x - pts[2].x).abs() < TOL,
                "line {id}: the turn column is straight"
            );
            pts[1].x
        };
        turn_coords.push((id, turn));
    }

    // The per-pair ordering rule: within a pair the turns come out
    // ordered — the lower-id line's turn coordinate is the larger one
    // (both pairs' rule: sign(T_i - T_j) = orient * s_ij = +1 for
    // i < j):
    let t = |id: u32| turn_coords.iter().find(|&&(i, _)| i == id).map(|&(_, t)| t).expect("the line routed");
    assert!(
        t(1) > t(2),
        "the pair {{1,2}}'s turns must order T1 > T2 along the routing order: {:?}",
        turn_coords
    );
    assert!(
        t(3) > t(4),
        "the pair {{2,3}}'s turns must order T3 > T4 along the routing order: {:?}",
        turn_coords
    );

    // No two lines share a location (a stretch of positive length),
    // properly cross, or meet on a grid crossing:
    assert_no_overlap_or_crossing(&squares, &lines);
}

#[test]
fn the_minimum_stub_rule_keeps_the_first_bend_5_away_from_the_edges() {
    // The minimum-stub rule (the module docs of `src/routing.rs`): the
    // travel from each connection point to the line's first 90° bend is
    // at least `MIN_STUB` (5) — the turn coordinate stays in the stub
    // band `[lo + 5, hi - 5]` (the facing edges' coordinates along the
    // turn axis). Both edge families, two lines per pair:
    //
    // - V→V: rectangle 1 at (60, 60), rectangle 2 at (120, 90) — the
    //   facing edges (x 70 / 110) leave a gap of 40, the band is
    //   [75, 105];
    // - H→H: rectangle 1 at (80, 40), rectangle 2 at (60, 100) — the
    //   facing edges (y 50 / 90) leave a gap of 40, the band is
    //   [55, 85].
    let lines = [line(1, 1, 2), line(2, 1, 2)];
    // V→V family (the facing edges are vertical — the turns are columns):
    let squares = [rect_at(1, 60.0, 60.0, 20.0, 20.0), rect_at(2, 120.0, 90.0, 20.0, 20.0)];
    let t1 = turn_coord_of(&squares, &lines, 1, true);
    let t2 = turn_coord_of(&squares, &lines, 2, true);
    for t in [t1, t2] {
        assert!(
            t - 70.0 >= 5.0 - TOL,
            "the departure stub must be >= 5: turn {t}"
        );
        assert!(
            110.0 - t >= 5.0 - TOL,
            "the arrival stub must be >= 5: turn {t}"
        );
    }
    assert_no_overlap_or_crossing(&squares, &lines);
    // H→H family (the mirror image — the turns are rows):
    let squares = [rect_at(1, 80.0, 40.0, 20.0, 20.0), rect_at(2, 60.0, 100.0, 20.0, 20.0)];
    let t1 = turn_coord_of(&squares, &lines, 1, false);
    let t2 = turn_coord_of(&squares, &lines, 2, false);
    for t in [t1, t2] {
        assert!(
            t - 50.0 >= 5.0 - TOL,
            "the departure stub must be >= 5: turn {t}"
        );
        assert!(
            90.0 - t >= 5.0 - TOL,
            "the arrival stub must be >= 5: turn {t}"
        );
    }
    assert_no_overlap_or_crossing(&squares, &lines);
}

#[test]
fn a_pair_with_a_gap_narrower_than_the_stub_falls_back_to_the_dashed_line() {
    // The dashed fallback (the module docs of `src/routing.rs`, *Minimum
    // stub, dashed fallback*): when the gap between the facing edges is
    // narrower than `2 * MIN_STUB` (10), no turn position can keep both
    // ends' stubs at least `MIN_STUB` — grid routing is impossible, and
    // the line is the straight segment between its two connection points
    // (`LineShape::dashed`, no bends). The gap is a property of the rect
    // pair (every line between the same two facing edges sees the same
    // gap), so all of the pair's lines fall back together. Both edge
    // families:
    //
    // - V→V: rectangle 1 at (60, 60), rectangle 2 at (88, 88) — the
    //   facing edges (x 70 / 78) leave a gap of 8 < 10;
    // - H→H: rectangle 1 at (60, 60), rectangle 2 at (70, 86) — the
    //   facing edges (y 70 / 76) leave a gap of 6 < 10.
    let lines = [line(1, 1, 2), line(2, 1, 2)];
    // V→V family:
    let squares = [rect_at(1, 60.0, 60.0, 20.0, 20.0), rect_at(2, 88.0, 88.0, 20.0, 20.0)];
    let router = LineRouter::new(&squares, &lines);
    for l in &lines {
        let shape = router.shape_of(l).expect("both endpoint rectangles exist");
        assert!(shape.dashed, "line {}: the narrow-gap pair must fall back", l.id);
        // The straight segment between the two connection points — no
        // bends (the connection points sit on the facing edges: rect 1's
        // right edge x = 70, rect 2's left edge x = 78; the two lines
        // share each edge at the 1/3 and 2/3 slots):
        assert_eq!(shape.points.len(), 2, "line {}: the fallback is straight", l.id);
        let pts = &shape.points;
        assert!((pts[0].x - 70.0).abs() < TOL, "line {}: dep on rect 1's edge", l.id);
        assert!((pts[1].x - 78.0).abs() < TOL, "line {}: arr on rect 2's edge", l.id);
    }
    // H→H family (the mirror image):
    let squares = [rect_at(1, 60.0, 60.0, 20.0, 20.0), rect_at(2, 70.0, 86.0, 20.0, 20.0)];
    let router = LineRouter::new(&squares, &lines);
    for l in &lines {
        let shape = router.shape_of(l).expect("both endpoint rectangles exist");
        assert!(shape.dashed, "line {}: the narrow-gap pair must fall back", l.id);
        assert_eq!(shape.points.len(), 2, "line {}: the fallback is straight", l.id);
        let pts = &shape.points;
        assert!((pts[0].y - 70.0).abs() < TOL, "line {}: dep on rect 1's edge", l.id);
        assert!((pts[1].y - 76.0).abs() < TOL, "line {}: arr on rect 2's edge", l.id);
    }
    // A pair with a wide enough gap still routes on the grid (solid):
    let squares = [rect_at(1, 60.0, 60.0, 20.0, 20.0), rect_at(2, 120.0, 90.0, 20.0, 20.0)];
    let router = LineRouter::new(&squares, &lines);
    for l in &lines {
        let shape = router.shape_of(l).expect("both endpoint rectangles exist");
        assert!(!shape.dashed, "line {}: the wide-gap pair routes on the grid", l.id);
        assert_eq!(shape.points.len(), 4, "line {}: the grid route bends twice", l.id);
    }
}

#[test]
fn the_insert_path_places_no_line_when_the_key_excludes_every_sub_gap() {
    // `insert_turn_coord` restricts the new grid line to the sub-gaps
    // whose midpoint sits on the side of the pair key *opposite* its
    // travel direction (the module docs' *No overlap, no crossing*):
    // when the key excludes every sub-gap midpoint, no placement
    // qualifies and the call returns `None` — the caller falls back to
    // the dashed segment (the module docs' *Minimum stub, dashed
    // fallback*). Driven at the `Grid` level, the state the full
    // routing builds up to that point is hand-seeded here:
    let mut grid = Grid::new();
    // A vertical grid line at 58 inside the stub band [55, 65] — the
    // sub-gaps [55, 58] (mid 56.5) and [58, 65] (mid 61.5):
    Grid::insert_sorted(&mut grid.xs, 58.0);
    // The key 56 with travel direction +1 demands midpoints <= 56 —
    // both sub-gaps' midpoints are above it → no placement:
    assert!(grid
        .insert_turn_coord(0, 55.0, 65.0, (0.0, 10.0), Some((56.0, 1.0)))
        .is_none());
    // Without the key the widest sub-gap carries the placement —
    // [58, 65], midpoint 61.5 — inserted as a fresh grid line:
    let placed = grid.insert_turn_coord(0, 55.0, 65.0, (0.0, 10.0), None);
    assert_eq!(placed, Some(61.5));
    assert!(grid.xs.contains(&61.5));
}

#[test]
fn occupancy_and_touches_key_at_the_cluster_representative() {
    // The occupancy and the touched-crossing sets key at the grid-line
    // cluster representative (`grid_coord`): a stretch recorded at a
    // connection-point coordinate that deduped into a cluster (within
    // `EPS` of an existing grid line, but not exactly it) must be
    // visible to the lookups at the cluster's grid line — or the two
    // near-duplicate coordinates would hide each other's bookkeeping.
    let mut grid = Grid::new();
    // Two horizontal grid lines within `EPS` of each other: they
    // cluster into the one at 100.0 (`insert_sorted` keeps the first):
    Grid::insert_sorted(&mut grid.ys, 100.0);
    Grid::insert_sorted(&mut grid.ys, 100.0 + EPS / 2.0);
    assert_eq!(grid.ys.len(), 1, "the two coordinates must cluster");
    // A vertical grid line for the crossing bookkeeping:
    Grid::insert_sorted(&mut grid.xs, 30.0);

    // A stretch recorded at the clustered coordinate (100.0 + EPS/2)
    // is keyed at the representative (100.0)…
    grid.occupy_stretch(1, 100.0 + EPS / 2.0, 0.0, 50.0);
    // …so a lookup at the grid line sees it:
    assert!(!grid.stretch_free(1, 100.0, 10.0, 20.0));
    // …and a perpendicular travel crossing the grid line at the
    // representative is rejected too:
    assert!(grid.crosses_occupied(0, 30.0, (90.0, 110.0)));

    // The same canonicalization applies to the touched crossings: a
    // segment at the clustered row records its crossing with the
    // vertical grid line at the *representative* row:
    grid.record_touches(&[
        egui::pos2(0.0, 100.0 + EPS / 2.0),
        egui::pos2(40.0, 100.0 + EPS / 2.0),
    ]);
    assert!(grid
        .touched_crossings
        .contains(&(30.0_f32.to_bits(), 100.0_f32.to_bits())));
    // …so a later line's travel whose connection point sits at the
    // clustered coordinate finds the owned crossing:
    assert!(grid.travel_touches_owned(
        0,
        60.0,
        egui::pos2(20.0, 100.0 + EPS / 2.0),
        egui::pos2(80.0, 150.0),
    ));
}

#[test]
fn a_line_with_a_missing_endpoint_is_skipped() {
    // A line whose `to` rectangle is missing from the snapshot has no
    // route — `shape_of` returns `None`:
    let a = rect_at(1, 60.0, 60.0, 20.0, 20.0);
    let b = rect_at(2, 100.0, 60.0, 20.0, 20.0);
    let squares = [a];
    let lines = [line(1, 1, 2)]; // the `to` rectangle (id 2) is missing
    assert!(LineRouter::new(&squares, &lines).shape_of(&lines[0]).is_none());
    // …and a line whose `from` rectangle is missing is skipped too:
    let lines = [line(1, 2, 1)]; // the `from` rectangle (id 2) is missing
    assert!(LineRouter::new(&squares, &lines).shape_of(&lines[0]).is_none());
    // A valid line between two present rectangles still routes:
    let squares = [a, b];
    assert!(LineRouter::new(&squares, &lines).shape_of(&lines[0]).is_some());
}

#[test]
fn the_preview_candidate_counts_itself_in_the_edge_spacing() {
    // The Line tool's preview appends its candidate (id `u32::MAX`) to
    // a copy of the placed lines before building — the candidate counts
    // itself in the edge spacing and shows the slot the line will have
    // once placed:
    let a = rect_at(1, 60.0, 60.0, 20.0, 30.0); // x 50..70, y 45..75
    let b = rect_at(2, 100.0, 50.0, 20.0, 20.0);
    let c = rect_at(3, 100.0, 70.0, 20.0, 20.0);
    let d = rect_at(4, 100.0, 60.0, 20.0, 20.0); // the candidate's target
    let placed = [line(1, 1, 2), line(2, 1, 3)];
    let candidate = line(u32::MAX, 1, 4);

    // Without the candidate, a's right edge carries two lines (1/3, 2/3
    // → y 55, 65); with it, three lines share the edge (1/4, 2/4, 3/4
    // → y 52.5, 60, 67.5), ordered by the other endpoint's center y
    // (b 50, d 60, c 70):
    let mut lines = placed.to_vec();
    lines.push(candidate);
    assert!((points_of(&[a, b, c, d], &lines, 1)[0].y - 52.5).abs() < TOL);
    assert!((points_of(&[a, b, c, d], &lines, u32::MAX)[0].y - 60.0).abs() < TOL);
    assert!((points_of(&[a, b, c, d], &lines, 2)[0].y - 67.5).abs() < TOL);

    // The candidate's own route resolves like any placed line — its
    // connection points sit on the facing edges (a's right edge at the
    // 2/4 slot, d's left edge at its midpoint):
    let pts = points_of(&[a, b, c, d], &lines, u32::MAX);
    assert!((pts[0].x - 70.0).abs() < TOL && (pts[0].y - 60.0).abs() < TOL);
    assert!((pts[pts.len() - 1].x - 90.0).abs() < TOL && (pts[pts.len() - 1].y - 60.0).abs() < TOL);
    assert_follows_grid(&pts);
    assert_axis_aligned(&pts);
}

/// The turn coordinate of a line's route — the bend coordinate along
/// the turn axis (the x of a V→V line's two middle points, the y of an
/// H→H one's): the lines of one rect pair turn on grid lines ordered by
/// the pair's rule (see the module docs of `src/routing.rs`):
fn turn_coord_of(squares: &[Rectangle], lines: &[Line], target_id: u32, vertical_family: bool) -> f32 {
    let pts = points_of(squares, lines, target_id);
    assert_eq!(pts.len(), 4, "line {target_id}: the route bends twice");
    if vertical_family {
        pts[1].x
    } else {
        pts[1].y
    }
}

#[test]
fn the_aadd_arrangement_orders_the_turns_crossing_free() {
    // The arrangement the old per-axis turn key got backwards ("aadd" —
    // the arrival block first): the higher-id rectangle's facing edge
    // sits *before* the lower-id one's along the turn axis, so the
    // pair's connection points order pB_2 < pA_1 — the rule
    // `sign(T_i - T_j) = orient * s_ij` with `s = -1` asks the turns to
    // *ascend* along the routing order (T_1 < T_2), the opposite of what
    // ordering by the travel direction produced. Both edge families:
    //
    // - V→V: rectangle 1 at (60, 100), rectangle 2 at (140, 60) — the
    //   facing edges (x 70 / 130) carry the two lines' connection
    //   points at y 96.7/103.3 (rectangle 1) and 56.7/63.3 (rectangle
    //   2): pB_2 = 63.3 < pA_1 = 96.7 → aadd; the turns ascend;
    // - H→H: rectangle 1 at (80, 40), rectangle 2 at (60, 100) — the
    //   facing edges (y 50 / 90) carry the connection points at
    //   x 76.7/83.3 and 56.7/63.3: pB_2 = 63.3 < pA_1 = 76.7 → aadd;
    //   the turns ascend.
    let lines = [line(1, 1, 2), line(2, 1, 2)];
    // V→V family:
    let squares = [rect_at(1, 60.0, 100.0, 20.0, 20.0), rect_at(2, 140.0, 60.0, 20.0, 20.0)];
    let t1 = turn_coord_of(&squares, &lines, 1, true);
    let t2 = turn_coord_of(&squares, &lines, 2, true);
    assert!(
        t1 < t2,
        "aadd (V→V): the turns must ascend along the routing order: {t1}, {t2}"
    );
    assert_no_overlap_or_crossing(&squares, &lines);
    // H→H family (the mirror image):
    let squares = [rect_at(1, 80.0, 40.0, 20.0, 20.0), rect_at(2, 60.0, 100.0, 20.0, 20.0)];
    let t1 = turn_coord_of(&squares, &lines, 1, false);
    let t2 = turn_coord_of(&squares, &lines, 2, false);
    assert!(
        t1 < t2,
        "aadd (H→H): the turns must ascend along the routing order: {t1}, {t2}"
    );
    assert_no_overlap_or_crossing(&squares, &lines);
}

#[test]
fn antiparallel_lines_of_one_pair_never_cross() {
    // Two lines of one rect pair running in *opposite* directions (1→2
    // and 2→1): the pair's rule orders their turns by the connection
    // points' arrangement, not by the lines' travel directions — the
    // old per-axis key (which ordered by the travel direction) crossed
    // them whenever the arrangement was "aadd". Both arrangements:
    //
    // - "ddaa" (rectangle 2 below rectangle 1): pA_2 < pB_1 → the
    //   turns descend along the routing order (T_1 > T_2);
    // - "aadd" (rectangle 2 above rectangle 1): pB_2 < pA_1 → the
    //   turns ascend (T_1 < T_2).
    //
    // The connection points order by id on both facing edges in either
    // case (the occupant keys tie within a pair → id order):
    let ddaa = [rect_at(1, 60.0, 60.0, 20.0, 20.0), rect_at(2, 140.0, 100.0, 20.0, 20.0)];
    let lines = [line(1, 1, 2), line(2, 2, 1)];
    let t1 = turn_coord_of(&ddaa, &lines, 1, true);
    let t2 = turn_coord_of(&ddaa, &lines, 2, true);
    assert!(
        t1 > t2,
        "ddaa antiparallel: the turns must descend along the routing order: {t1}, {t2}"
    );
    assert_no_overlap_or_crossing(&ddaa, &lines);
    let aadd = [rect_at(1, 60.0, 100.0, 20.0, 20.0), rect_at(2, 140.0, 60.0, 20.0, 20.0)];
    let t1 = turn_coord_of(&aadd, &lines, 1, true);
    let t2 = turn_coord_of(&aadd, &lines, 2, true);
    assert!(
        t1 < t2,
        "aadd antiparallel: the turns must ascend along the routing order: {t1}, {t2}"
    );
    assert_no_overlap_or_crossing(&aadd, &lines);
}

#[test]
fn interleaved_connection_points_leave_the_order_free() {
    // The two rectangles' facing-edge y ranges overlap so the pair's
    // connection points interleave (pA_1 < pB_1 < pA_2 < pB_2 is
    // *not* the case here — rather neither pA_2 < pB_1 nor pB_2 <
    // pA_1 holds): the arrangement sign `s` is 0, the turn order is
    // free, and no two lines cross however the turns come out. The two
    // lines still turn on *distinct* grid lines — the turn coordinates
    // are exclusive even when the order is free (a shared turn coordinate
    // would collapse the pair's ordering room):
    let squares = [rect_at(1, 60.0, 15.0, 20.0, 30.0), rect_at(2, 140.0, 20.0, 20.0, 30.0)];
    let lines = [line(1, 1, 2), line(2, 1, 2)];
    let t1 = turn_coord_of(&squares, &lines, 1, true);
    let t2 = turn_coord_of(&squares, &lines, 2, true);
    assert!(
        (t1 - t2).abs() > TOL,
        "the turn coordinates must be exclusive: {t1}, {t2}"
    );
    assert_no_overlap_or_crossing(&squares, &lines);
    // …and the same with three lines (the middle line's connection
    // points interleave the outer ones'):
    let lines = [line(1, 1, 2), line(2, 1, 2), line(3, 1, 2)];
    assert_no_overlap_or_crossing(&squares, &lines);
}

#[test]
fn a_mixed_group_of_one_rect_pair_stays_ordered() {
    // Three lines of one rect pair in mixed directions (1→2, 1→2, 2→1)
    // with the "aadd" arrangement: the pair's rule orders *every* pair
    // of the group's lines (sign(T_i - T_j) = orient * s_ij for all
    // i < j) — the adjacent-rule enforcement chains transitively, so
    // the turns come out strictly ascending along the routing order and
    // no two lines cross:
    let squares = [rect_at(1, 60.0, 100.0, 20.0, 20.0), rect_at(2, 140.0, 60.0, 20.0, 20.0)];
    let lines = [line(1, 1, 2), line(2, 1, 2), line(3, 2, 1)];
    let t1 = turn_coord_of(&squares, &lines, 1, true);
    let t2 = turn_coord_of(&squares, &lines, 2, true);
    let t3 = turn_coord_of(&squares, &lines, 3, true);
    assert!(
        t1 < t2 && t2 < t3,
        "aadd group: the turns must ascend strictly along the routing order: {t1}, {t2}, {t3}"
    );
    assert_no_overlap_or_crossing(&squares, &lines);
    // The H→H mirror image (the facing edges are horizontal — the turns
    // are rows, ordered the same way):
    let squares = [rect_at(1, 80.0, 40.0, 20.0, 20.0), rect_at(2, 60.0, 100.0, 20.0, 20.0)];
    let t1 = turn_coord_of(&squares, &lines, 1, false);
    let t2 = turn_coord_of(&squares, &lines, 2, false);
    let t3 = turn_coord_of(&squares, &lines, 3, false);
    assert!(
        t1 < t2 && t2 < t3,
        "aadd group (H→H): the turns must ascend strictly along the routing order: {t1}, {t2}, {t3}"
    );
    assert_no_overlap_or_crossing(&squares, &lines);
}

/// A tiny deterministic RNG for the sweep test (xorshift64*, the same
/// family the app's `AddState` uses — no dependency):
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn next_f32(&mut self) -> f32 {
        // 24 random bits → uniform in [0, 1):
        (self.next_u64() >> 40) as f32 / (1u32 << 24) as f32
    }
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }
}

#[test]
fn random_documents_have_no_same_pair_crossings() {
    // The invariant the per-pair ordering rule guarantees (the bug it
    // fixes): over many random documents, no two lines of the *same*
    // rect pair properly cross. (Lines of *different* pairs may cross —
    // some crossings between different pairs are topologically forced —
    // but a rect pair's own lines never do.) The configuration shapes
    // mirror the sweep that found the bug: 2–4 rectangles at random
    // centers/sizes, 1–6 lines between random pairs:
    let mut rng = Rng(0x05DE_F491_4F6C_DD1D);
    let mut configs = 0u32;
    let mut crossings = 0u32;
    for seed in [0x1234_5678, 0x9E37_79B9, 0xC0FF_EE00] {
        rng.0 = seed;
        for _ in 0..2000 {
            let n_rects = 2 + (rng.next_u64() % 3);
            let n_lines = 1 + (rng.next_u64() % 6);
            let mut squares: Vec<Rectangle> = Vec::new();
            for id in 1..=n_rects {
                let cx = rng.range(20.0, 140.0);
                let cy = rng.range(20.0, 140.0);
                let w = rng.range(8.0, 24.0);
                let h = rng.range(8.0, 24.0);
                squares.push(rect_at(id as u32, cx, cy, w, h));
            }
            let mut lines: Vec<Line> = Vec::new();
            for lid in 1..=n_lines {
                let from = 1 + (rng.next_u64() % n_rects);
                let mut to = 1 + (rng.next_u64() % n_rects);
                while to == from {
                    to = 1 + (rng.next_u64() % n_rects);
                }
                lines.push(line(lid as u32, from as u32, to as u32));
            }
            configs += 1;
            // Count the properly-crossing line pairs of the same rect
            // pair:
            let routes: Vec<Vec<egui::Pos2>> =
                lines.iter().map(|l| points_of(&squares, &lines, l.id)).collect();
            for i in 0..routes.len() {
                for j in (i + 1)..routes.len() {
                    if lines[i].from.min(lines[i].to) != lines[j].from.min(lines[j].to)
                        || lines[i].from.max(lines[i].to) != lines[j].from.max(lines[j].to)
                    {
                        continue; // a different rect pair — not the invariant
                    }
                    let (a, b) = (&routes[i], &routes[j]);
                    let cross = a.windows(2).any(|seg_a| {
                        b.windows(2).any(|seg_b| {
                            segments_properly_cross(seg_a[0], seg_a[1], seg_b[0], seg_b[1])
                        })
                    });
                    if cross {
                        crossings += 1;
                    }
                }
            }
        }
    }
    assert_eq!(
        crossings, 0,
        "{crossings} same-rect-pair crossings in {configs} random documents"
    );
}

