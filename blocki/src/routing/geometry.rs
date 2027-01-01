//! The geometry helpers: the point/segment primitives and the obstacle
//! tests they feed — the rectangle clearances read as Euclidean distances
//! (rules 6/14), the segment-distance and crossing tests (rule 5), and the
//! rule-16 simplicity reads (`path_self_clear`, `hop_simple`).
//! The canonical pipeline description lives in [`super`]'s header.

use eframe::egui;

use super::consts::{EPS, RECT_CLEARANCE};

/// True when the closed segment `p`–`q` violates the rectangle clearance
/// of the **solid** rect `r`: it crosses the rect itself, or comes within
/// [`super::RECT_CLEARANCE`] of it — rule 6's clearance read as the true
/// Euclidean distance. The obstacle is the rect plus its clearance zone
/// (the rect Minkowski-summed with the clearance disc), **not** the
/// rect's inflated box: a segment turning in a corner quadrant at
/// Euclidean ≥ `RECT_CLEARANCE` from the rect stays clear even when its
/// AABB sits inside the inflated box. The test is
/// `hypot(gap_x, gap_y) < RECT_CLEARANCE − EPS`, `gap_x`/`gap_y` the
/// per-axis gaps between the segment's AABB and the solid rect (0 where
/// an axis overlaps): for an **axis-aligned** segment outside the solid
/// rect this *is* the Euclidean distance from the segment to the rect
/// (and to its edges); a diagonal segment's AABB gaps understate that
/// distance, so the test can only over-report violations for it (never
/// under-report — and the router only feeds it axis-aligned segments).
/// The grazing convention holds: a segment exactly `RECT_CLEARANCE` away
/// counts as clear (the [`super::EPS`] sits on the violation side).
pub(crate) fn seg_near_rect(p: egui::Pos2, q: egui::Pos2, r: egui::Rect) -> bool {
    // Crossing the solid rect itself is always a violation.
    if seg_hits_aabb(p, q, r.min.to_vec2(), r.max.to_vec2()) {
        return true;
    }
    let gap_x = (r.min.x - p.x.max(q.x)).max(p.x.min(q.x) - r.max.x).max(0.0);
    let gap_y = (r.min.y - p.y.max(q.y)).max(p.y.min(q.y) - r.max.y).max(0.0);
    gap_x.hypot(gap_y) < RECT_CLEARANCE - EPS
}

/// True when the point `p` violates the rectangle clearance of the
/// **solid** rect `r` as a grid node (a bend the path may stand on): it
/// lies strictly inside the rect itself, or within [`super::RECT_CLEARANCE`] of
/// one of its edges ([`point_near_rect_edge`] — rule 14's distance
/// read). The inside clause keeps the nodes deep inside a large rect
/// illegal — [`point_near_rect_edge`] alone would pass a point ≥
/// `RECT_CLEARANCE` from every edge that still sits **inside** the rect.
///
/// The test reads the clearance as the **Euclidean distance to the solid
/// rect** via the clamp: the nearest point of the solid rect to `p` is `p`
/// clamped onto it — an inside point clamps to itself (distance 0, the
/// inside clause for free), an outside point clamps to the nearest boundary
/// point, whose distance to `p` is the Euclidean distance to the rect **and**
/// to its nearest edge segment alike (the axis-aligned rect's boundary is the
/// union of its four edge segments, so the min over the four
/// `point_segment_distance`s equals the clamp distance). One clamp + one
/// sqrt replaces the inside test + the four per-edge segment distances —
/// the grid's passability loop runs this per node per rect.
pub(crate) fn point_near_rect(p: egui::Pos2, r: egui::Rect) -> bool {
    let qx = p.x.clamp(r.min.x, r.max.x);
    let qy = p.y.clamp(r.min.y, r.max.y);
    let dx = p.x - qx;
    let dy = p.y - qy;
    (dx * dx + dy * dy).sqrt() < RECT_CLEARANCE - EPS
}

/// The slab test: true when the closed segment `p`–`q` intersects the
/// axis-aligned box `[min, max]` (touching the boundary counts).
fn seg_hits_aabb(p: egui::Pos2, q: egui::Pos2, min: egui::Vec2, max: egui::Vec2) -> bool {
    let d = egui::vec2(q.x - p.x, q.y - p.y);
    let mut tmin = 0.0_f32;
    let mut tmax = 1.0_f32;
    for i in 0..2 {
        let (p_i, d_i, lo, hi) = if i == 0 {
            (p.x, d.x, min.x, max.x)
        } else {
            (p.y, d.y, min.y, max.y)
        };
        if d_i.abs() < f32::EPSILON {
            if p_i < lo || p_i > hi {
                return false;
            }
        } else {
            let t1 = (lo - p_i) / d_i;
            let t2 = (hi - p_i) / d_i;
            tmin = tmin.max(t1.min(t2));
            tmax = tmax.min(t1.max(t2));
            if tmin > tmax {
                return false;
            }
        }
    }
    true
}

/// The Euclidean distance between the two segments `p1`–`q1` and
/// `p2`–`q2`: 0 when they intersect (or touch), otherwise the minimum of
/// the four endpoint-to-segment distances (the exact segment distance in
/// 2D for non-intersecting segments).
pub(crate) fn seg_seg_distance(p1: egui::Pos2, q1: egui::Pos2, p2: egui::Pos2, q2: egui::Pos2) -> f32 {
    if segs_cross(p1, q1, p2, q2) {
        return 0.0_f32;
    }
    crate::model::point_segment_distance(p1, p2, q2)
        .min(crate::model::point_segment_distance(q1, p2, q2))
        .min(crate::model::point_segment_distance(p2, p1, q1))
        .min(crate::model::point_segment_distance(q2, p1, q1))
}

/// True when the segments `p1`–`q1` and `p2`–`q2` cross or touch (the
/// straddle orientation test plus the on-segment touching cases).
pub(crate) fn segs_cross(p1: egui::Pos2, q1: egui::Pos2, p2: egui::Pos2, q2: egui::Pos2) -> bool {
    let d1 = cross(p2, q2, p1);
    let d2 = cross(p2, q2, q1);
    let d3 = cross(p1, q1, p2);
    let d4 = cross(p1, q1, q2);
    if ((d1 > 0.0) != (d2 > 0.0)) && ((d3 > 0.0) != (d4 > 0.0)) {
        return true;
    }
    // Touching cases (an endpoint of one segment lying on the other):
    (d1.abs() < EPS && on_segment(p1, p2, q2))
        || (d2.abs() < EPS && on_segment(q1, p2, q2))
        || (d3.abs() < EPS && on_segment(p2, p1, q1))
        || (d4.abs() < EPS && on_segment(q2, p1, q1))
}

/// True when the point `p` lies on the segment `a`–`b` (within [`super::EPS`]).
pub(crate) fn on_segment(p: egui::Pos2, a: egui::Pos2, b: egui::Pos2) -> bool {
    p.x >= a.x.min(b.x) - EPS
        && p.x <= a.x.max(b.x) + EPS
        && p.y >= a.y.min(b.y) - EPS
        && p.y <= a.y.max(b.y) + EPS
}

/// The 2D cross product of `b - a` and `c - a` (the orientation test).
pub(crate) fn cross(a: egui::Pos2, b: egui::Pos2, c: egui::Pos2) -> f32 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// True when the two axis-aligned closed segments `p`–`q` and `r`–`s`
/// intersect or touch anywhere (the interval-overlap read: parallel
/// segments on one line whose spans overlap, a crossing pair whose
/// coordinates meet — touching counts, the distance-0 reads rule 16's
/// T-touch ban).
fn seg_touches(p: egui::Pos2, q: egui::Pos2, r: egui::Pos2, s: egui::Pos2) -> bool {
    let p_vert = (p.x - q.x).abs() < EPS;
    let r_vert = (r.x - s.x).abs() < EPS;
    if p_vert && r_vert {
        // Both vertical: one line, overlapping spans.
        (p.x - r.x).abs() < EPS
            && p.y.min(q.y) <= r.y.max(s.y) + EPS
            && r.y.min(s.y) <= p.y.max(q.y) + EPS
    } else if !p_vert && !r_vert {
        // Both horizontal: one line, overlapping spans.
        (p.y - r.y).abs() < EPS
            && p.x.min(q.x) <= r.x.max(s.x) + EPS
            && r.x.min(s.x) <= p.x.max(q.x) + EPS
    } else {
        // One vertical, one horizontal: the crossing point must lie on
        // both segments.
        let (vx, vy0, vy1) = if p_vert {
            (p.x, p.y.min(q.y), p.y.max(q.y))
        } else {
            (r.x, r.y.min(s.y), r.y.max(s.y))
        };
        let (hy, hx0, hx1) = if p_vert {
            (r.y, r.x.min(s.x), r.x.max(s.x))
        } else {
            (p.y, p.x.min(q.x), p.x.max(q.x))
        };
        vx >= hx0 - EPS && vx <= hx1 + EPS && hy >= vy0 - EPS && hy <= vy1 + EPS
    }
}

/// Rule 16: true when the polyline `path` is a **simple** path — it
/// never crosses or touches itself, its own stubs (the first and last
/// segments, the rectangle connections) included. Every pair of
/// segments is scanned: adjacent segments may share only their common
/// endpoint (a collinear overlap — the walk retracing itself — is not
/// that), every other pair must neither intersect nor touch (a T-touch,
/// an endpoint of one run landing inside another run, is illegal — the
/// distance between a line and itself is 0, and rules 4/5/6 never read
/// a line against its own runs). The segments are axis-aligned (the
/// router's invariant), so the test is the interval-overlap read
/// [`seg_touches`].
pub(crate) fn path_self_clear(path: &[egui::Pos2]) -> bool {
    let n = path.len();
    if n < 2 {
        return true;
    }
    for i in 0..n - 1 {
        let (p, q) = (path[i], path[i + 1]);
        for j in (i + 1)..(n - 1) {
            let (r, s) = (path[j], path[j + 1]);
            if j == i + 1 {
                // Adjacent: the shared endpoint is legal; only a
                // collinear overlap over a positive length is not (the
                // spike-back the search's U-turn skip never places —
                // the test keeps the helper honest on any path).
                let both_vert = (p.x - q.x).abs() < EPS && (r.x - s.x).abs() < EPS;
                let both_horiz = (p.y - q.y).abs() < EPS && (r.y - s.y).abs() < EPS;
                if both_vert && (p.x - r.x).abs() < EPS {
                    let lo = p.y.min(q.y).max(r.y.min(s.y));
                    let hi = p.y.max(q.y).min(r.y.max(s.y));
                    if hi > lo + EPS {
                        return false;
                    }
                } else if both_horiz && (p.y - r.y).abs() < EPS {
                    let lo = p.x.min(q.x).max(r.x.min(s.x));
                    let hi = p.x.max(q.x).min(r.x.max(s.x));
                    if hi > lo + EPS {
                        return false;
                    }
                }
                continue;
            }
            if seg_touches(p, q, r, s) {
                return false;
            }
        }
    }
    true
}

/// The walk-segment half of [`hop_simple`]: the hop must not cross or
/// touch the walk so far (`walk_segs`, in walk order — the expanding
/// state's cached segments), the walk's **last** segment excluded (it
/// ends at the hop's start point `p` — the adjacency exemption
/// mirroring [`path_self_clear`]: the hop continues it, legal).
/// Everything is the [`seg_touches`] read: a crossing **or a touch**
/// (the distance-0 T-touch) rules the hop out.
pub(crate) fn hop_simple_walk(
    walk_segs: &[(egui::Pos2, egui::Pos2)],
    p: egui::Pos2,
    q: egui::Pos2,
) -> bool {
    let n = walk_segs.len();
    for (i, &(a, b)) in walk_segs.iter().enumerate() {
        if i + 1 == n {
            break; // the last segment ends at `p` — adjacent, legal
        }
        if seg_touches(p, q, a, b) {
            return false;
        }
    }
    true
}

/// The stub half of [`hop_simple`]: the hop must not cross or touch
/// either stub (`stub_a_seg` the port→tip start stub, `stub_b_seg` the
/// tip→port goal stub). The adjacency exemptions mirror
/// [`path_self_clear`]: the **first** hop starts at the first stub's tip
/// (skipping the start stub — it can touch only there: the retrace
/// direction is ruled out by the U-turn skip and the outward
/// continuation shares only the tip); the hop **into the goal** ends at
/// the last stub's tip (skipping the goal stub — the arrival connection;
/// a hop that would overlap it comes from the port side, arrives in the
/// ruled-out arrival direction, and its escapes touch the stub and die
/// here).
pub(crate) fn hop_stubs_clear(
    p: egui::Pos2,
    q: egui::Pos2,
    stub_a_seg: [egui::Pos2; 2],
    stub_b_seg: [egui::Pos2; 2],
    first: bool,
    into_goal: bool,
) -> bool {
    if !first && seg_touches(p, q, stub_a_seg[0], stub_a_seg[1]) {
        return false;
    }
    if !into_goal && seg_touches(p, q, stub_b_seg[0], stub_b_seg[1]) {
        return false;
    }
    true
}

/// The search-side rule-16 test of one candidate hop `p`→`q` (the A\*
/// hop placement): the hop must not cross or touch the walk so far
/// (`walk_segs`, in walk order — the expanding state's cached segments)
/// or either stub (`stub_a_seg` the port→tip start stub,
/// `stub_b_seg` the tip→port goal stub). The adjacency exemptions
/// mirror [`path_self_clear`]: the walk's **last** segment ends at the
/// hop's start point `p` (the hop continues it — skipped); the **first**
/// hop starts at the first stub's tip (skipping the start stub — it can
/// touch only there: the retrace direction is ruled out by the U-turn
/// skip and the outward continuation shares only the tip); the hop
/// **into the goal** ends at the last stub's tip (skipping the goal
/// stub — the arrival connection; a hop that would overlap it comes
/// from the port side, arrives in the ruled-out arrival direction, and
/// its escapes touch the stub and die here). Everything else is the
/// [`seg_touches`] read: a crossing **or a touch** (the distance-0
/// T-touch) rules the hop out.
///
/// Kept as the reference composition of the two halves; the A\* hop test
/// runs them through its walk-bbox prefilter ([`hop_simple_walk`] is
/// skipped for a provably clear prefix, [`hop_stubs_clear`] always
/// runs), so this entry point has no caller left in the crate.
#[allow(dead_code)]
pub(crate) fn hop_simple(
    walk_segs: &[(egui::Pos2, egui::Pos2)],
    stub_a_seg: [egui::Pos2; 2],
    stub_b_seg: [egui::Pos2; 2],
    p: egui::Pos2,
    q: egui::Pos2,
    first: bool,
    into_goal: bool,
) -> bool {
    hop_simple_walk(walk_segs, p, q)
        && hop_stubs_clear(p, q, stub_a_seg, stub_b_seg, first, into_goal)
}

/// The conservative separating test of two axis-aligned boxes
/// `[x0, y0, x1, y1]` (the walk-bbox prefilter of the A\* hop test):
/// true when the two boxes are **strictly disjoint** on either axis —
/// no epsilon: touching or overlapping boxes fall through to the exact
/// test. Sound because a segment touching the hop implies the segment's
/// bounding box overlaps the hop's bounding box, so a strictly disjoint
/// box pair rules out a touch without any segment test.
pub(crate) fn box_separated(a: [f32; 4], b: [f32; 4]) -> bool {
    a[2] < b[0] || b[2] < a[0] || a[3] < b[1] || b[3] < a[1]
}

/// True when the point `p` sits within [`super::RECT_CLEARANCE`] of any of the
/// rect `r`'s four edges (rule 14: no bend within the rectangle
/// clearance of a rectangle edge — the distance to the nearest edge
/// segment).
pub(crate) fn point_near_rect_edge(p: egui::Pos2, r: egui::Rect) -> bool {
    let corners = [
        egui::pos2(r.min.x, r.min.y),
        egui::pos2(r.max.x, r.min.y),
        egui::pos2(r.max.x, r.max.y),
        egui::pos2(r.min.x, r.max.y),
    ];
    corners
        .iter()
        .enumerate()
        .any(|(i, &a)| {
            let b = corners[(i + 1) % 4];
            crate::model::point_segment_distance(p, a, b) < RECT_CLEARANCE - EPS
        })
}

/// The L1 (Manhattan) distance between the two points — the grid's
/// edge-weight metric (every grid segment is axis-aligned, so the L1
/// distance *is* the segment length).
pub(crate) fn l1(a: egui::Pos2, b: egui::Pos2) -> f32 {
    (a.x - b.x).abs() + (a.y - b.y).abs()
}

/// The four axis directions by index (the opposite of `d` is `d ^ 1`):
/// 0 = −x, 1 = +x, 2 = −y, 3 = +y.
pub(crate) const DIRS: [(f32, f32); 4] = [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)];

/// The direction index of an axis-aligned unit vector.
pub(crate) fn dir_of(v: (f32, f32)) -> usize {
    DIRS.iter()
        .position(|&(dx, dy)| (dx - v.0).abs() < EPS && (dy - v.1).abs() < EPS)
        .expect("an axis-aligned unit vector")
}

/// The length of the polyline `path` (the sum of its segment lengths —
/// every segment is axis-aligned, so the L1 distance is the length).
pub(crate) fn path_length(path: &[egui::Pos2]) -> f32 {
    path.windows(2).map(|w| l1(w[0], w[1])).sum()
}

/// The unit axis vector from `a` to `b` (±1 on the dominant axis) — the
/// slide direction of the centering pass. `None` for a zero-length
/// segment (cannot happen on a valid path).
pub(crate) fn unit_axis(a: egui::Pos2, b: egui::Pos2) -> Option<(f32, f32)> {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    if dx.abs() >= dy.abs() {
        if dx.abs() < EPS {
            None
        } else {
            Some((dx.signum(), 0.0))
        }
    } else if dy.abs() < EPS {
        None
    } else {
        Some((0.0, dy.signum()))
    }
}
