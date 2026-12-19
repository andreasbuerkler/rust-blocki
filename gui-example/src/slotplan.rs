//! The **slot planning** phase of the virtual-line routing approach
//! (see [doc/CONCEPT_VIRTUAL_LINE_ROUTING.md](../../doc/CONCEPT_VIRTUAL_LINE_ROUTING.md)
//! and [doc/PLAN_VIRTUAL_LINE_ROUTING.md](../../doc/PLAN_VIRTUAL_LINE_ROUTING.md)):
//! the pure continuous geometry that fixes each line endpoint's
//! **edge** and **slot order** before the router's grid placement.
//!
//! # The idea
//!
//! 1. **Rails** — every line endpoint gets a *slot rail*: the line
//!    through its rectangle's **center**, perpendicular to the
//!    center-to-center segment, clipped to the rectangle (the green
//!    lines of the design sketches). Planning geometry only — the
//!    rails, the slots and the temporary lines may be diagonal and
//!    off-grid; the grid and the clearance govern the final routing
//!    ([`crate::router`]) alone.
//! 2. **Slots and the clamp** — one slot per endpoint on its rail,
//!    clamped so that no two temporary connection lines (slot ↔ slot)
//!    cross: a slot on the *edge side* of a foreign line's rail
//!    crossing is forced to cross it and moves to the center side.
//!    (The crossing predicate is a real segment–segment crossing — a
//!    mere rail touch is only the detector; see the plan's §3.4.)
//! 3. **Derivation** — where each endpoint's temporary line crosses
//!    its rectangle's boundary fixes the **edge** and the **order** of
//!    the slots on that edge — the router's `(assign, order)` input,
//!    which the equally spaced placement and the A* consume unchanged.
//!
//! The planarity decision stays in [`crate::topology`] and runs first:
//! a contradiction cycle between two rectangles' clamps is the
//! non-planar case, and the planning's safety net is today's
//! exit-edge assignment + boundary order (a planning failure falls
//! back for the whole document — a regression is impossible by
//! construction).
//!
//! # Determinism
//!
//! Everything is a pure, deterministic function of the geometry: the
//! rails and the crossings from the centers, the clamp sweeps in a
//! fixed order (rectangle index, endpoint, line id), the derivation
//! ties by the line id.

use std::collections::HashMap;

use eframe::egui;

use crate::model::{Line, Rectangle};
use crate::topology;

/// One endpoint's **slot rail**: the segment through the rectangle's
/// center, perpendicular to the center-to-center segment, clipped to
/// the rectangle's base rect. Parameterized by `t ∈ [-1, 1]` along the
/// rail — `t = 0` is the center, `±1` the two ends on the boundary.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rail {
    /// The rectangle's center — the rail's `t = 0`.
    center: egui::Pos2,
    /// The unit direction along the rail.
    dir: egui::Vec2,
    /// The distance from the center to each end (the clip).
    half: f32,
}

impl Rail {
    /// The rail's point at the parameter `t` (`t = 0` the center,
    /// `t = ±1` the ends).
    pub(crate) fn point(&self, t: f32) -> egui::Pos2 {
        self.center + self.dir * (t * self.half)
    }
}

/// The slot rail of `r`'s endpoint of the line toward `other_center`:
/// the line through `r`'s center perpendicular to the center-to-center
/// segment, clipped to `r`'s **base** rect (stable against the router's
/// extension, like the topology's geometry). `None` for a degenerate
/// pair (the two centers coincide — a self-loop or a missing endpoint,
/// both filtered upstream).
pub(crate) fn rail(r: &Rectangle, other_center: egui::Pos2) -> Option<Rail> {
    let d = other_center - r.center;
    let len = d.length();
    if len < f32::EPSILON {
        return None;
    }
    let d = d / len;
    // The perpendicular direction (the rail's axis):
    let dir = egui::vec2(-d.y, d.x);
    // The clip: the largest t with center + t·dir inside the base rect.
    // The center is inside, so every candidate is ≥ 0.
    let rect = r.base_rect();
    let mut half = f32::MAX;
    if dir.x.abs() > f32::EPSILON {
        let tx = if dir.x > 0.0 {
            (rect.max.x - r.center.x) / dir.x
        } else {
            (rect.min.x - r.center.x) / dir.x
        };
        half = half.min(tx);
    }
    if dir.y.abs() > f32::EPSILON {
        let ty = if dir.y > 0.0 {
            (rect.max.y - r.center.y) / dir.y
        } else {
            (rect.min.y - r.center.y) / dir.y
        };
        half = half.min(ty);
    }
    Some(Rail {
        center: r.center,
        dir,
        half,
    })
}

/// Where the segment `p → q` crosses `rail`'s line — the rail
/// parameter `t` of the crossing — or `None` when there is no crossing
/// (parallel, collinear, or the crossing outside the segment or the
/// rail). Touching a rail end counts as a crossing (`t = ±1`).
pub(crate) fn rail_crossing(p: egui::Pos2, q: egui::Pos2, rail: &Rail) -> Option<f32> {
    let a = rail.point(-1.0);
    let b = rail.point(1.0);
    let r = q - p;
    let s = b - a;
    let denom = r.x * s.y - r.y * s.x;
    if denom.abs() < f32::EPSILON {
        return None; // parallel (or collinear) — no transversal crossing
    }
    let qp = a - p;
    // The crossing's parameter along p → q and along a → b:
    let t_pq = (qp.x * s.y - qp.y * s.x) / denom;
    let u = (qp.x * r.y - qp.y * r.x) / denom;
    if !(0.0..=1.0).contains(&t_pq) || !(0.0..=1.0).contains(&u) {
        return None;
    }
    Some(2.0 * u - 1.0) // the rail parameter (u = 0 → t = −1, u = 1 → t = 1)
}

/// `true` when the segments `p1 → p2` and `p3 → p4` **touch** —
/// cross, or touch at an endpoint or along a collinear overlap (the
/// inclusive predicate: two planning lines touching is a conflict too).
pub(crate) fn segments_touch(p1: egui::Pos2, p2: egui::Pos2, p3: egui::Pos2, p4: egui::Pos2) -> bool {
    let cross = |o: egui::Pos2, a: egui::Pos2, b: egui::Pos2| (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
    let d1 = cross(p3, p4, p1);
    let d2 = cross(p3, p4, p2);
    let d3 = cross(p1, p2, p3);
    let d4 = cross(p1, p2, p4);
    let eps = 1e-6;
    if ((d1 > eps && d2 < -eps) || (d1 < -eps && d2 > eps))
        && ((d3 > eps && d4 < -eps) || (d3 < -eps && d4 > eps))
    {
        return true; // proper crossing
    }
    // The touching cases (a direction value ~0 and the point on the segment):
    let on = |a: egui::Pos2, b: egui::Pos2, c: egui::Pos2| {
        a.min(c).x - eps <= b.x && b.x <= a.max(c).x + eps && a.min(c).y - eps <= b.y && b.y <= a.max(c).y + eps
    };
    if d1.abs() <= eps && on(p3, p1, p4) {
        return true;
    }
    if d2.abs() <= eps && on(p3, p2, p4) {
        return true;
    }
    if d3.abs() <= eps && on(p1, p3, p2) {
        return true;
    }
    d4.abs() <= eps && on(p1, p4, p2)
}

// — The clamp pass (plan step 2.1) —

/// The sweep cap: the clamp resolves its conflicts within this many
/// passes or the planning fails (the caller falls back — the safety
/// net). A pathological document must not spin forever.
const MAX_SWEEPS: usize = 64;

/// One line endpoint's **clamped slot**: the fan group's canonical
/// rail and the slot's parameter on it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Slot {
    /// The rail (the fan group's canonical one — see [`clamp_slots`]).
    pub(crate) rail: Rail,
    /// The slot's rail parameter.
    pub(crate) t: f32,
}

impl Slot {
    /// The slot's point.
    pub(crate) fn point(&self) -> egui::Pos2 {
        self.rail.point(self.t)
    }
}

/// One line endpoint's planning input: its rectangle and the other
/// endpoint's center.
#[derive(Clone, Copy)]
struct End {
    rect: usize,
    other: egui::Pos2,
}

/// The fan group's member key: the rotation order at the rectangle —
/// the angle of the direction to the neighbor's center (`slot_angle`),
/// then the boundary coordinate the center line crosses
/// (`exit_edge` + `slot_projection`), then the line id and the side —
/// fully deterministic, geometry-first.
type FanKey = (f32, f32, i64, usize);

fn fan_key(r: &Rectangle, e: &End, line_id: u32, side: usize) -> FanKey {
    (
        topology::slot_angle(r.center, e.other),
        topology::slot_projection(r, topology::exit_edge(r, e.other), e.other),
        line_id as i64,
        side,
    )
}

// — The derivation (plan step 2.2) —

/// The derived plan: the router's `(assign, order)` input — per line
/// the `(from_edge, to_edge)` pair, and per endpoint the coordinate
/// along its assigned edge at which the endpoint's **temporary line**
/// crosses the rectangle's boundary (the order key; ties by the line
/// id in the router).
#[derive(Clone)]
pub(crate) struct Derived {
    /// Per line: `(from_edge, to_edge)` (the router's edge indices:
    /// 0 = left, 1 = right, 2 = top, 3 = bottom), or `None` for a line
    /// the planning does not place (a missing endpoint rectangle, a
    /// self-loop, a topologically dashed line — those keep the
    /// topology's exit-edge assignment in the router).
    pub(crate) assign: Vec<Option<[usize; 2]>>,
    /// Per line, per endpoint side: the crossing coordinate along the
    /// assigned edge — `None` where [`Derived::assign`] is.
    pub(crate) pos: Vec<[Option<f32>; 2]>,
}

/// The edge and the coordinate at which the segment `a → b` leaves
/// `r`'s base rect through `a` (strictly inside — a slot always is):
/// the first boundary crossing; a corner tie goes to the vertical edge
/// (the [`crate::topology`] exit convention). `None` when the segment
/// never leaves the rect (the other endpoint inside it — overlapping
/// rectangles) or does not run (coincident points).
fn exit_through(r: &Rectangle, a: egui::Pos2, b: egui::Pos2) -> Option<(usize, f32)> {
    let rect = r.base_rect();
    let d = b - a;
    let tx = if d.x.abs() > f32::EPSILON {
        if d.x > 0.0 {
            (rect.max.x - a.x) / d.x
        } else {
            (rect.min.x - a.x) / d.x
        }
    } else {
        f32::INFINITY
    };
    let ty = if d.y.abs() > f32::EPSILON {
        if d.y > 0.0 {
            (rect.max.y - a.y) / d.y
        } else {
            (rect.min.y - a.y) / d.y
        }
    } else {
        f32::INFINITY
    };
    if tx.is_infinite() && ty.is_infinite() {
        return None;
    }
    if tx <= ty {
        // A vertical edge (the corner tie goes to it):
        let edge = if d.x >= 0.0 { 1 } else { 0 };
        Some((edge, a.y + tx * d.y))
    } else {
        let edge = if d.y >= 0.0 { 3 } else { 2 };
        Some((edge, a.x + ty * d.x))
    }
}

/// The member's **stable window**: the rail parameters `[t_lo, t_hi]`
/// around the rail's center where the segment from the slot to the
/// partner leaves the rectangle through `edge` (boundary bisection —
/// the exit edge flips monotonically in practice; the searches
/// converge on the first stable t toward the center). The window is a
/// **placement constraint**, not an edge invariant: the edge an
/// endpoint ends up on is defined solely by where its clamped temporary
/// line crosses the boundary (the derivation) — the window keeps the
/// slot from sliding into a corner exit or an unintended edge while
/// the sweep resolves touches.
fn stable_window(r: &Rectangle, rail: &Rail, edge: usize, partner: egui::Pos2) -> (f32, f32) {
    let stable = |t: f32| matches!(exit_through(r, rail.point(t), partner), Some((e, _)) if e == edge);
    let mut t_lo = -1.0;
    if !stable(-1.0) {
        let (mut lo, mut hi) = (-1.0, 0.0);
        for _ in 0..32 {
            let mid = (lo + hi) / 2.0;
            if stable(mid) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        t_lo = hi;
    }
    let mut t_hi = 1.0;
    if !stable(1.0) {
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..32 {
            let mid = (lo + hi) / 2.0;
            if stable(mid) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        t_hi = lo;
    }
    (t_lo, t_hi)
}

/// The derivation: where each endpoint's **temporary line** (the clamped
/// slot-to-slot segment) crosses its rectangle's boundary fixes the
/// **edge** and the **order** (the crossing coordinate) — for the
/// **active** lines only; the inactive ones (topologically dashed,
/// missing endpoints) keep `None`, and the router places them with the
/// topology's exit edges and the `slot_projection` order. The whole
/// document fails (`None` — the router's safety net) when an active
/// line's temporary line never leaves its rectangle (overlapping
/// rectangles) or the two slots coincide.
pub(crate) fn derive(squares: &[Rectangle], lines: &[Line], slots: &[[Slot; 2]], active: &[bool]) -> Option<Derived> {
    let pos_of: HashMap<u32, usize> = squares.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
    let mut assign: Vec<Option<[usize; 2]>> = vec![None; lines.len()];
    let mut pos: Vec<[Option<f32>; 2]> = vec![[None, None]; lines.len()];
    for (li, line) in lines.iter().enumerate() {
        if !active[li] || line.from == line.to {
            continue;
        }
        let (Some(&ui), Some(&vi)) = (pos_of.get(&line.from), pos_of.get(&line.to)) else {
            continue;
        };
        let (a, b) = (slots[li][0].point(), slots[li][1].point());
        let (ef, pf) = exit_through(&squares[ui], a, b)?;
        let (et, pt) = exit_through(&squares[vi], b, a)?;
        assign[li] = Some([ef, et]);
        pos[li] = [Some(pf), Some(pt)];
    }
    Some(Derived { assign, pos })
}

/// A foreign line whose temporary one **fully overlaps** this line's
/// (both slot points coincident — a bundle on its center line, or a
/// coincident fan at a corner exit) — not a conflict: the overlap is
/// the corridor the router separates at the connection points (the
/// derivation ties by the line id — the old projection order), and
/// today's pipeline routes exactly such overlapping center lines.
/// Every other touch is a conflict.
fn overlapping(slots: &[[Slot; 2]], lj: usize, li: usize) -> bool {
    (slots[lj][0].point() - slots[li][0].point()).length() < 1e-3 && (slots[lj][1].point() - slots[li][1].point()).length() < 1e-3
}

/// The slot's nearest conflict-free rail position: `cur` itself when
/// the segment slot→partner touches no foreign segment, else the
/// midpoint of the **nearest conflict-free interval** — the critical
/// parameters (the rail crossings of the rays partner → foreign
/// endpoint) subdivide the rail into intervals of constant touch state
/// (a rotational-sweep argument), and each interval's midpoint is
/// tested against **all** foreign segments. `None` when no
/// conflict-free interval exists — the clamp cannot resolve this slot.
fn nearest_free(rail: &Rail, cur: f32, partner: egui::Pos2, segs: &[(egui::Pos2, egui::Pos2)]) -> Option<f32> {
    let touches = |p: egui::Pos2| segs.iter().any(|&(a, b)| segments_touch(p, partner, a, b));
    if !touches(rail.point(cur)) {
        return Some(cur);
    }
    let mut crit: Vec<f32> = vec![-1.0, 1.0];
    for &(a, b) in segs {
        for e in [a, b] {
            if let Some(t) = rail_crossing(partner, e, rail) {
                if (-1.0..=1.0).contains(&t) {
                    crit.push(t);
                }
            }
        }
    }
    crit.sort_by(f32::total_cmp);
    crit.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    let mut best: Option<(f32, f32)> = None; // (distance, t)
    for w in crit.windows(2) {
        let mid = (w[0] + w[1]) / 2.0;
        if touches(rail.point(mid)) {
            continue;
        }
        let dist = (mid - cur).abs();
        let better = match best {
            None => true,
            Some((d0, t0)) => dist < d0 - 1e-9 || ((dist - d0).abs() <= 1e-9 && mid < t0),
        };
        if better {
            best = Some((dist, mid));
        }
    }
    best.map(|(_, t)| t)
}

/// The two edges meeting at the corner the crossing `(e, c)` sits on
/// — `None` when the crossing is strictly inside the edge. A crossing
/// **at a corner** is the degenerate case: the temporary line leaves
/// the rectangle exactly at the corner, where the exit is ambiguous
/// (both edges contain the point).
fn corner_edges(r: &Rectangle, e: usize, c: f32) -> Option<(usize, usize)> {
    let rect = r.base_rect();
    let (at_lo, at_hi) = if e <= 1 {
        ((c - rect.min.y).abs() < 1e-6, (c - rect.max.y).abs() < 1e-6)
    } else {
        ((c - rect.min.x).abs() < 1e-6, (c - rect.max.x).abs() < 1e-6)
    };
    if !(at_lo || at_hi) {
        return None;
    }
    let other = match e {
        0 | 1 => {
            if at_lo {
                2
            } else {
                3
            }
        }
        _ => {
            if at_lo {
                0
            } else {
                1
            }
        }
    };
    Some((e, other))
}

/// The rail parameters where the segment slot(t)→partner leaves `r`
/// through `edge` — **exact**, no monotonicity assumption: for a fixed
/// partner the exit edge only flips where the segment passes exactly
/// through a rectangle corner, so the four corner-rays' rail crossings
/// subdivide the rail into intervals of constant exit edge, and each
/// interval's midpoint decides. The restore uses it (the fan keeps the
/// bisection — its placement is pinned by the documented strategy).
fn stable_intervals(r: &Rectangle, rail: &Rail, edge: usize, partner: egui::Pos2) -> Vec<(f32, f32)> {
    let rect = r.base_rect();
    let mut crit: Vec<f32> = vec![-1.0, 1.0];
    // The critical t's: where the rail meets the **lines** partner→corner
    // (no segment bound — the rail point may sit beyond the corner on
    // the ray; the segment slot(t)→partner still passes through the
    // corner when the slot is on the corner's line through the partner):
    let a = rail.point(-1.0);
    let b = rail.point(1.0);
    let s = b - a;
    for c in [
        egui::pos2(rect.min.x, rect.min.y),
        egui::pos2(rect.max.x, rect.min.y),
        egui::pos2(rect.max.x, rect.max.y),
        egui::pos2(rect.min.x, rect.max.y),
    ] {
        let rr = c - partner;
        let denom = rr.x * s.y - rr.y * s.x;
        if denom.abs() < f32::EPSILON {
            continue; // the corner ray runs along the rail — no flip
        }
        let qp = a - partner;
        let u = (qp.x * rr.y - qp.y * rr.x) / denom;
        let t = 2.0 * u - 1.0;
        if (-1.0..=1.0).contains(&t) {
            crit.push(t);
        }
    }
    crit.sort_by(f32::total_cmp);
    crit.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    let mut out = Vec::new();
    for w in crit.windows(2) {
        let mid = (w[0] + w[1]) / 2.0;
        if exit_through(r, rail.point(mid), partner).is_some_and(|(e, _)| e == edge) {
            out.push((w[0], w[1]));
        }
    }
    out
}

/// The **edge-drift restore** — after the sweep converges, before the
/// corner nudge. The sweep resolves touches with free moves, and a
/// slide can carry an endpoint's crossing off the edge the fan placed
/// it on — past a corner onto a neighbouring edge, or (the reported
/// elongated squares.svg) the sweep moving a whole line's stub pair
/// onto a neighbouring facing pair the rectangle extension pinches to
/// one grid step, where the sealed pocket has no route at all. The
/// nudge restores a drifted end: its **intended edge** is the
/// topology's exit edge of the **center line** (the fan's pass-0
/// window edge — the edge the fan measured against the partner
/// centers), and the end moves to the nearest conflict-free t inside
/// that edge's stable window (measured against the partner **slot**,
/// which moves with it). A placement refinement, not an invariant:
/// the edge an endpoint ends up on is still defined solely by where
/// its clamped temporary line crosses the boundary (the derivation) —
/// the nudge only undoes the drift the sweep introduced. Per line
/// **all-or-nothing** (the corner nudge's pattern): when an end
/// cannot be restored or the line touches in the final geometry, the
/// line's nudges roll back.
fn restore_edge_crossings(
    squares: &[Rectangle],
    lines: &[Line],
    slots: &mut [[Slot; 2]],
    id_order: &[usize],
) {
    let pos_of: HashMap<u32, usize> = squares.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
    for &li in id_order {
        let line = &lines[li];
        if line.from == line.to {
            continue;
        }
        // The drifted ends: per side, the rectangle and the intended
        // edge when the crossing leaves through another edge:
        let mut targets: [Option<(usize, usize)>; 2] = [None, None];
        let mut any_drift = false;
        for side in 0..2 {
            let (ri, vi) = match (
                pos_of.get(if side == 0 { &line.from } else { &line.to }),
                pos_of.get(if side == 0 { &line.to } else { &line.from }),
            ) {
                (Some(&i), Some(&j)) => (i, j),
                _ => continue,
            };
            let r = &squares[ri];
            let partner = slots[li][1 - side].point();
            let Some((e_now, _)) = exit_through(r, slots[li][side].point(), partner) else {
                continue;
            };
            // The fan's pass-0 window edge: the center line's exit:
            let e_want = topology::exit_edge(r, squares[vi].center);
            if e_now != e_want {
                any_drift = true;
                targets[side] = Some((ri, e_want));
            }
        }
        if !any_drift {
            continue;
        }
        // The restores (side 0 first — deterministic) and the final
        // verification:
        let origs = [slots[li][0].t, slots[li][1].t];
        let mut ok = true;
        for side in 0..2 {
            let Some((ri, e_want)) = targets[side] else { continue };
            let r = &squares[ri];
            let partner = slots[li][1 - side].point();
            let segs: Vec<(egui::Pos2, egui::Pos2)> = id_order
                .iter()
                .filter(|&&lj| lj != li && !overlapping(&slots, lj, li))
                .map(|&lj| (slots[lj][0].point(), slots[lj][1].point()))
                .collect();
            // The intended edge's stable intervals (the exact scan —
            // the bisection window can claim a rail the partner slot
            // leaves through another edge everywhere), the one nearest
            // the current position:
            let cur = slots[li][side].t;
            let mut ivs = stable_intervals(r, &slots[li][side].rail, e_want, partner);
            if ivs.is_empty() {
                ok = false;
                break;
            }
            ivs.sort_by(|a, b| {
                let da = ((a.0 + a.1) / 2.0 - cur).abs();
                let db = ((b.0 + b.1) / 2.0 - cur).abs();
                da.total_cmp(&db)
            });
            let (i0, i1) = ivs[0];
            let m = 1e-3 * (i1 - i0);
            let win = (i0 + m, i1 - m);
            if win.1 < win.0 {
                ok = false;
                break;
            }
            // The drifted slot sits **outside** the window — seed the
            // scan with the current position clamped into it (a
            // conflict-free seed is the answer; a touching one scans
            // the window's intervals):
            let seed = cur.clamp(win.0, win.1);
            match nearest_free_in(&slots[li][side].rail, seed, partner, &segs, win) {
                // Accept only when the crossing lands strictly inside
                // the intended edge (a corner crossing belongs to the
                // corner nudge):
                Some(t) => {
                    let p = slots[li][side].rail.point(t);
                    if exit_through(r, p, partner).is_some_and(|(e2, c2)| {
                        e2 == e_want && corner_edges(r, e2, c2).is_none()
                    }) {
                        slots[li][side].t = t;
                    } else {
                        ok = false;
                        break;
                    }
                }
                _ => {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            for side in 0..2 {
                if let Some((ri, e_want)) = targets[side] {
                    let r = &squares[ri];
                    let partner = slots[li][1 - side].point();
                    ok = exit_through(r, slots[li][side].point(), partner)
                        .is_some_and(|(e2, _)| e2 == e_want);
                    if !ok {
                        break;
                    }
                }
            }
            if ok {
                // The line must not touch in the final geometry:
                let a = slots[li][0].point();
                let b = slots[li][1].point();
                ok = id_order
                    .iter()
                    .copied()
                    .filter(|&lj| lj != li && !overlapping(&slots, lj, li))
                    .all(|lj| !segments_touch(a, b, slots[lj][0].point(), slots[lj][1].point()));
            }
        }
        if !ok {
            slots[li][0].t = origs[0];
            slots[li][1].t = origs[1];
        }
    }
}

/// The **corner nudge** — the last placement rule. A temporary line
/// whose boundary crossing lands exactly at a corner would make its
/// edge ambiguous: move the slot **minimally** so the crossing falls
/// strictly inside one edge — of the two edges meeting at the corner,
/// the one with **fewer connection points** (the corner's own crossing
/// counts under both — a tie keeps the edge the exit tie rule picks) —
/// the new crossing being the nearest point of that edge to the
/// corner. Each line's corners resolve **all-or-nothing** (a nudge at
/// one end moves the other end's corner crossing with it — when any
/// end's target is unreachable the line's corners stand and the exit
/// tie rule resolves them). The temporary line
/// then leaves each of the two rectangles it connects through exactly
/// one edge: no unintended edge crossing anywhere (a straight segment
/// between two points inside convex rectangles can only cross an
/// unintended edge via this corner degeneracy). The nudge is
/// epsilon-sized, so it cannot create a new touch — no re-sweep.
fn nudge_corners(
    squares: &[Rectangle],
    lines: &[Line],
    slots: &mut [[Slot; 2]],
    id_order: &[usize],
) {
    let pos_of: HashMap<u32, usize> = squares.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
    // The connection points' counts per (rectangle, edge) under the
    // current crossings — a corner crossing belongs to **both** edges
    // meeting at the corner and counts under both (it is ambiguous;
    // the nudge resolves it), so the comparison reflects the other
    // lines' connection points:
    let mut counts = vec![[0_usize; 4]; squares.len()];
    for &li in id_order {
        let line = &lines[li];
        if line.from == line.to {
            continue;
        }
        let (Some(&ui), Some(&vi)) = (pos_of.get(&line.from), pos_of.get(&line.to)) else {
            continue;
        };
        for (ri, p, q) in [
            (ui, slots[li][0].point(), slots[li][1].point()),
            (vi, slots[li][1].point(), slots[li][0].point()),
        ] {
            if let Some((e, c)) = exit_through(&squares[ri], p, q) {
                counts[ri][e] += 1;
                if let Some((_, other)) = corner_edges(&squares[ri], e, c) {
                    counts[ri][other] += 1;
                }
            }
        }
    }
    // The nudges, per line **all-or-nothing**, in line-id order (order
    // independence). A line's two ends can share the corner degeneracy
    // — a nudge at one end moves the temporary line, so the other
    // end's corner crossing moves with it (it may even flip to another
    // edge by the tie rule, resolving the other corner by accident —
    // process order, not the connection points' counts). So each
    // line's corners resolve together: snapshot both ends' corners and
    // their target edges first, nudge each cornered end toward its
    // target, and when any end's target is unreachable (no slot on the
    // rail lands its crossing strictly inside that edge) or the final
    // geometry does not hold the targets, roll the line's nudges back —
    // the corner crossings stand and the exit tie rule resolves them
    // (the vertical-edge convention).
    for &li in id_order {
        let line = &lines[li];
        if line.from == line.to {
            continue;
        }
        // The snapshot: per side, `(ri, e_now, e_target)` when the
        // side's crossing lands at a corner (the target: the candidate
        // edge with fewer connection points, the tie keeping the edge
        // the exit tie rule picks):
        let mut targets: [Option<(usize, usize, usize)>; 2] = [None, None];
        let mut any_corner = false;
        for side in 0..2 {
            let ri = match pos_of.get(if side == 0 { &line.from } else { &line.to }) {
                Some(&i) => i,
                None => continue,
            };
            let r = &squares[ri];
            let partner = slots[li][1 - side].point();
            if let Some((e_now, other)) =
                exit_through(r, slots[li][side].point(), partner).and_then(|(e, c)| corner_edges(r, e, c))
            {
                any_corner = true;
                let e = if counts[ri][e_now] <= counts[ri][other] { e_now } else { other };
                targets[side] = Some((ri, e_now, e));
            }
        }
        if !any_corner {
            continue;
        }
        // The nudges toward the targets (side 0 first — deterministic)
        // and the final verification against the final geometry:
        let origs = [slots[li][0].t, slots[li][1].t];
        let mut ok = true;
        for side in 0..2 {
            let Some((ri, _, e)) = targets[side] else { continue };
            let r = &squares[ri];
            let partner = slots[li][1 - side].point();
            let mut landed = false;
            // The minimal move landing strictly inside `e`: the smallest
            // step (and, at it, the +side first) whose crossing leaves
            // through `e` and is not a corner again:
            'deltas: for delta in [1e-4_f32, 1e-3, 1e-2, 1e-1, 0.5] {
                for s in [delta, -delta] {
                    let t = (origs[side] + s).clamp(-1.0, 1.0);
                    let p = slots[li][side].rail.point(t);
                    if exit_through(r, p, partner).is_some_and(|(e2, c2)| {
                        e2 == e && corner_edges(r, e2, c2).is_none()
                    }) {
                        slots[li][side].t = t;
                        landed = true;
                        break 'deltas;
                    }
                }
            }
            if !landed {
                ok = false;
                break;
            }
        }
        if ok {
            for side in 0..2 {
                if let Some((ri, e_now, e)) = targets[side] {
                    let r = &squares[ri];
                    let partner = slots[li][1 - side].point();
                    ok = exit_through(r, slots[li][side].point(), partner)
                        .is_some_and(|(e2, c2)| e2 == e && corner_edges(r, e2, c2).is_none());
                    if !ok {
                        break;
                    }
                    // The counts follow: the corner crossing (counted
                    // under both candidate edges) becomes a crossing
                    // strictly inside `e`:
                    counts[ri][e_now] -= 1;
                    counts[ri][e] += 1;
                }
            }
        }
        if !ok {
            slots[li][0].t = origs[0];
            slots[li][1].t = origs[1];
        }
    }
}

/// The slot's nearest conflict-free rail position **inside its stable
/// window**: like [`nearest_free`], but the rail is bounded by the
/// window `(wlo, whi)` — the critical crossings outside it are ignored
/// and the window's ends bound the scan, so the slot never leaves the
/// window. `None` when no conflict-free position exists inside the
/// window.
fn nearest_free_in(
    rail: &Rail,
    cur: f32,
    partner: egui::Pos2,
    segs: &[(egui::Pos2, egui::Pos2)],
    win: (f32, f32),
) -> Option<f32> {
    let touches = |p: egui::Pos2| segs.iter().any(|&(a, b)| segments_touch(p, partner, a, b));
    if !touches(rail.point(cur)) {
        return Some(cur);
    }
    let (wlo, whi) = win;
    let mut crit: Vec<f32> = vec![wlo, whi];
    for &(a, b) in segs {
        for e in [a, b] {
            if let Some(t) = rail_crossing(partner, e, rail) {
                if (wlo..=whi).contains(&t) {
                    crit.push(t);
                }
            }
        }
    }
    crit.sort_by(f32::total_cmp);
    crit.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    let mut best: Option<(f32, f32)> = None; // (distance, t)
    for w in crit.windows(2) {
        let mid = (w[0] + w[1]) / 2.0;
        if touches(rail.point(mid)) {
            continue;
        }
        let dist = (mid - cur).abs();
        let better = match best {
            None => true,
            Some((d0, t0)) => dist < d0 - 1e-9 || ((dist - d0).abs() <= 1e-9 && mid < t0),
        };
        if better {
            best = Some((dist, mid));
        }
    }
    best.map(|(_, t)| t)
}

/// The clamp pass: the slots' positions after the fan init and the
/// conflict resolution — **no two temporary lines of the active lines
/// touch** when it returns `Some`. `None` = the planning failed (the
/// sweep hit the cap, or a slot had no conflict-free position): the
/// caller falls back to today's behavior for the whole document (the
/// safety net).
///
/// The pass ([the plan](../../doc/PLAN_VIRTUAL_LINE_ROUTING.md), step
/// 2.1):
///
/// 1. **The fan** — the endpoints are grouped per rectangle by their
///    rail **line** (endpoints of collinear same-direction-and-opposite
///    lines share the line through the center), ordered by the fan key,
///    and the i-th of n is placed at `t = −1 + (2i+1)/n` on the
///    group's **canonical** rail (the first member's direction — the
///    per-member directions of one line differ in sign, and a fan in
///    mixed signs would coincide). A lone endpoint lands at `t = 0`:
///    its temporary line is the center line.
/// 2. **The sweep** — every slot whose temporary line touches a
///    foreign one moves along its rail. The touch state of a slot's
///    temporary line (the segment slot → partner) against a foreign
///    line can only change where the rail crosses the rays from the
///    **partner** through the foreign line's endpoints (a
///    rotational-sweep argument), so the critical `t`s subdivide the
///    rail into intervals of constant state; each interval's midpoint
///    is tested against **all** foreign lines, and the slot moves to
///    the midpoint of the **nearest conflict-free interval** (ties:
///    smaller `t`). A slot with no conflict-free position escapes by
///    displacing a touching foreign line's nearer slot (every touching
///    line in id order) or by swinging the segment from its own other
///    end; a pass that ends without a move and with a stuck slot left
///    fails the plan.
///
/// The fan placement prefers the **linearized mapping** (its band
/// inside the members' windows), falls back to the **true exit map**
/// per member when the band leaves a window (see the fan's placement
/// notes), and the **fan scale** narrows the band (full, half,
/// quarter) — but a greedy sweep can deadlock on one strategy's
/// placement while another resolves it, so the clamp tries the
/// (mode, scale) strategies in this fixed order and keeps the first
/// plan that resolves. The strategy list is a constant of the
/// geometry: the result stays a pure, order-independent function of
/// the document.
pub(crate) fn clamp_slots(squares: &[Rectangle], lines: &[Line], active: &[bool]) -> Option<Vec<[Slot; 2]>> {
    let strategies: &[(bool, f32)] = &[
        (false, 1.0),
        (true, 1.0),
        (false, 0.5),
        (true, 0.5),
        (false, 0.25),
        (true, 0.25),
    ];
    for &(true_map, step_scale) in strategies {
        if let Some(slots) = clamp_with(squares, lines, active, true_map, step_scale) {
            return Some(slots);
        }
    }
    None
}

/// The clamp pass with one **fan placement strategy**: `true_map`
/// places every group member through the true exit map (see the fan's
/// placement notes); `false` takes the linearized mapping. `step_scale`
/// multiplies the fan's step (the band width). A greedy sweep can
/// deadlock on one strategy's placement while another resolves it, so
/// [`clamp_slots`] tries the (mode, scale) strategies in this fixed
/// order and keeps the first plan that resolves. The strategy list is
/// a constant of the geometry: the result stays a pure,
/// order-independent function of the document.
fn clamp_with(squares: &[Rectangle], lines: &[Line], active: &[bool], true_map: bool, step_scale: f32) -> Option<Vec<[Slot; 2]>> {
    // The endpoint table (the self-loops and the missing rectangles are
    // already filtered by `active` — asserted here for safety):
    let pos: HashMap<u32, usize> = squares.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
    let mut ends: Vec<Option<[End; 2]>> = vec![None; lines.len()];
    for (li, line) in lines.iter().enumerate() {
        if !active[li] || line.from == line.to {
            continue;
        }
        let (Some(&ui), Some(&vi)) = (pos.get(&line.from), pos.get(&line.to)) else {
            continue;
        };
        ends[li] = Some([
            End {
                rect: ui,
                other: squares[vi].center,
            },
            End {
                rect: vi,
                other: squares[ui].center,
            },
        ]);
    }
    let valid = |li: usize| ends[li].is_some();

    // 1. The fan: per rectangle, the members grouped by their rail line.
    // The members in sort order; the group's canonical rail = the first
    // member's rail:
    let mut slots: Vec<[Slot; 2]> = vec![[
        Slot {
            rail: Rail {
                center: egui::Pos2::ZERO,
                dir: egui::Vec2::ZERO,
                half: 0.0,
            },
            t: 0.0,
        };
        2
    ]; lines.len()];
    // The per-rectangle fan groups (computed once — they depend only
    // on the input geometry):
    let mut all_groups: Vec<Vec<(egui::Vec2, Vec<(usize, usize, Rail, egui::Pos2)>)>> = vec![Vec::new(); squares.len()];
    for (si, r) in squares.iter().enumerate() {
        // The rectangle's members (line, side, end):
        let mut members: Vec<(FanKey, usize, usize, End)> = Vec::new();
        for (li, line) in lines.iter().enumerate() {
            let Some([a, b]) = ends[li] else { continue };
            if a.rect == si {
                members.push((fan_key(r, &a, line.id, 0), li, 0, a));
            }
            if b.rect == si {
                members.push((fan_key(r, &b, line.id, 1), li, 1, b));
            }
        }
        if members.is_empty() {
            continue;
        }
        members.sort_by(|x, y| x.0.0.total_cmp(&y.0.0).then(x.0.1.total_cmp(&y.0.1)).then(x.0.2.cmp(&y.0.2)).then(x.0.3.cmp(&y.0.3)));
        // Group by rail-line parallelism (the members in rotation
        // order, so the groups come out in the center lines' rotation
        // order too):
        let mut groups: Vec<(egui::Vec2, Vec<(usize, usize, Rail, egui::Pos2)>)> = Vec::new();
        for &(_, li, side, ref e) in &members {
            let rail = rail(r, e.other).expect("the fan's members have rails");
            let par = groups.iter().any(|(d, _)| (d.x * rail.dir.y - d.y * rail.dir.x).abs() < 1e-6);
            if par {
                groups
                    .iter_mut()
                    .find(|(d, _)| (d.x * rail.dir.y - d.y * rail.dir.x).abs() < 1e-6)
                    .expect("the parallel group")
                    .1
                    .push((li, side, rail, e.other));
            } else {
                groups.push((rail.dir, vec![(li, side, rail, e.other)]));
            }
        }
        all_groups[si] = groups;
    }
    // The fan placement, iterated. The members of a group target the
    // boundary coordinates `c + (i − (n−1)/2) · step` along the rail —
    // the group's center line's crossing `c` (the old order key,
    // [`crate::topology::slot_projection`]) plus the fan spread — the
    // step the full fan's (`2/n` of the rail's coordinate span) capped
    // by the room to the groups whose `c` neighbors it (a quarter of it
    // — groups on one edge never interleave, and groups with
    // near-collinear center lines never fan into each other's bands).
    //
    // Every slot starts inside its member's **stable window**: the
    // t's where the segment from the slot to the member's partner slot
    // exits through the window's edge (the window moves with the
    // partner — pass 0 measures against the partner centers (the
    // center lines), the passes after against the previous pass's
    // partner slots; each pass reads the previous pass's slots, so
    // the result is a function of the geometry and the ids alone —
    // order independent). The window is a **placement heuristic**
    // only: the edge an endpoint ends up on is defined solely by
    // where its clamped temporary line crosses the boundary (the
    // derivation) — the sweep may move a slot out of its window, and
    // the temporary line then leaves through a different edge, which
    // is fine. The **window margin** keeps the plan sound: a slot
    // clamped onto the window's edge sits exactly on a corner, where
    // the exit tie goes to the vertical edge — the placement keeps a
    // margin inside the window instead.
    //
    // Each member is placed by one of three rules. The group's
    // placement is **linear** whenever every member's linearized
    // target lands inside its window (a collapsed window is exempt —
    // its member takes the coincident slot in either mode, so it
    // cannot judge the group); otherwise each member decides on its
    // own:
    //
    // - **The linearized mapping** (`coord(t) = center_axis + span·t`,
    //   clamped into the member's window) — the established placement,
    //   taken while the whole fan band lands inside the windows.
    // - **The true exit map** — when the band leaves a window: the
    //   linearized mapping anchors `t = 0` at the rail's center
    //   coordinate, not at `c`, so with `c` far from the center
    //   relative to `span` the mapped band leaves the window even
    //   though the group fans perfectly inside it (the reported
    //   squares.svg layout — the false group-level coincident test
    //   this replaces pinned two pairs to the rectangle's center,
    //   every rail passes through that pivot, and the sweep
    //   deadlocked). When the member's window holds the center, the
    //   true exit map places it: f(t) is the boundary coordinate at
    //   which the slot's ray to the partner leaves the rectangle
    //   through the topology's edge — monotone in t within the
    //   window, and f(0) = c exactly — and the bisection on
    //   f(t) = coord lands the member at its target (clamped to the
    //   reachable band).
    // - **The coincident slot** (t = 0) — the corner exit (the
    //   diagonal bundle: the window holds no t whose segment to the
    //   partner exits through the window's edge at the center —
    //   separation demands a tilt, and any tilt flips the exit edge)
    //   or a collapsed window: the member cannot fan without twisting
    //   its temporary line off the center line. The sweep treats a
    //   fully overlapping temporary line as the bundle's center line,
    //   not a conflict, and the derivation ties by the line id.
    for pass in 0..3 {
        let prev = slots.clone();
        for (si, r) in squares.iter().enumerate() {
            let groups = &all_groups[si];
            if groups.is_empty() {
                continue;
            }
            let gc: Vec<(usize, f32)> = groups
                .iter()
                .map(|(_, group)| {
                    let other = group[0].3;
                    let edge = topology::exit_edge(r, other);
                    (edge, topology::slot_projection(r, edge, other))
                })
                .collect();
            for (g, (_, group)) in groups.iter().enumerate() {
                let n = group.len();
                // The group's canonical rail direction (sign-canonicalized:
                // the two ends of a bundle parameterize their rails toward
                // their partners — opposite directions — and a fan in mixed
                // signs maps rank i to opposite physical sides, twisting
                // every bundle into an X):
                let dir0 = group[0].2.dir;
                let canon = if dir0.y > 1e-6 || (dir0.y.abs() <= 1e-6 && dir0.x > 0.0) { dir0 } else { -dir0 };
                let crail = Rail {
                    center: r.center,
                    dir: canon,
                    half: group[0].2.half,
                };
                let (edge, c) = gc[g];
                if n == 1 {
                    // The lone member: t = 0 — its temporary line is the
                    // center line, and the derivation reproduces the
                    // topology's exit exactly.
                    slots[group[0].0][group[0].1] = Slot { rail: crail, t: 0.0 };
                    continue;
                }
                // The rail's boundary-coordinate span per unit t:
                let span = if edge <= 1 { canon.y * crail.half } else { canon.x * crail.half };
                let center_axis = if edge <= 1 { r.center.y } else { r.center.x };
                if span.abs() < 1e-6 {
                    // The degenerate mapping (the rail runs along the edge —
                    // every member derives the same crossing coordinate; the
                    // line-id tie-break orders them exactly as the old
                    // projection order): the classic full-rail fan.
                    for (i, &(li, side, _, _)) in group.iter().enumerate() {
                        let t = -1.0 + (2 * i + 1) as f32 / n as f32;
                        slots[li][side] = Slot { rail: crail, t };
                    }
                    continue;
                }
                // The stable window [t_lo, t_hi] around the center for
                // a given partner point (see [`stable_window`]):
                let window = |partner: egui::Pos2| stable_window(r, &crail, edge, partner);
                let room_lo = gc
                    .iter()
                    .filter(|(_, h)| *h < c - 1e-6)
                    .map(|(_, h)| c - *h)
                    .fold(f32::INFINITY, f32::min);
                let room_hi = gc
                    .iter()
                    .filter(|(_, h)| *h > c + 1e-6)
                    .map(|(_, h)| *h - c)
                    .fold(f32::INFINITY, f32::min);
                let step = (((2.0 / n as f32) * span.abs())
                    .min(0.5 * room_lo.max(0.0).min(room_hi).max(0.0) / (n as f32 - 1.0).max(1.0))
                    .max(1e-4)) * step_scale;
                // The per-member windows (against the partner slots the
                // derivation really measures against) with the margin
                // inside their edges:
                let wins: Vec<(f32, f32)> = group
                    .iter()
                    .map(|&(lj, side, _, other)| {
                        let partner = if pass == 0 { other } else { prev[lj][1 - side].point() };
                        let (wlo, whi) = window(partner);
                        let m = 1e-3 * (whi - wlo);
                        (wlo + m, whi - m)
                    })
                    .collect();
                // Whether **every** member's linearized target lands
                // inside its window — a collapsed window (zero-width
                // included: the bisection converges onto the center)
                // is exempt: its member takes the same slot in either
                // mode (the clamp or the bisection both land on the
                // window), so it cannot judge the group's placement:
                let linear_ok = !true_map
                    && (0..n).all(|j| {
                        let (wlo, whi) = wins[j];
                        wlo >= whi
                            || {
                                let coord_j = c + (j as f32 - (n as f32 - 1.0) / 2.0) * step;
                                let tj = (coord_j - center_axis) / span;
                                wlo <= tj && tj <= whi
                            }
                    });
                for (i, &(li, side, _, _)) in group.iter().enumerate() {
                    let (wlo, whi) = wins[i];
                    let coord = c + (i as f32 - (n as f32 - 1.0) / 2.0) * step;
                    let t = if wlo > whi {
                        // The window collapsed — the coincident slot:
                        0.0
                    } else if linear_ok {
                        // The linearized mapping's band sits inside
                        // every window — take it (the established
                        // placement):
                        ((coord - center_axis) / span).clamp(wlo, whi)
                    } else if wlo <= 0.0 && 0.0 <= whi {
                        // The band leaves a window (the linearized
                        // mapping anchors `t = 0` at the rail's center
                        // coordinate, not at `c` — with `c` far from
                        // the center relative to `span` the whole band
                        // maps off the window even though the group
                        // fans perfectly inside it). The window holds
                        // the center (`f(0) = c` exactly), so a fan
                        // through the **true exit map** exists: f(t)
                        // is the boundary coordinate at which the
                        // slot's ray to the partner leaves the
                        // rectangle through the topology's edge —
                        // monotone in t within the window. Place
                        // through it:
                        let partner = if pass == 0 { group[i].3 } else { prev[li][1 - side].point() };
                        let f = |t: f32| exit_through(r, crail.point(t), partner).map(|(_, v)| v).unwrap_or(f32::NAN);
                        let (fa, fb) = (f(wlo), f(whi));
                        let asc = fa <= fb;
                        // The reachable band of exit coordinates — a
                        // target outside it clamps to the nearer end:
                        let (blo, bhi) = if asc { (fa, fb) } else { (fb, fa) };
                        let coord = coord.clamp(blo, bhi);
                        // Bisect f(t) = coord inside the window:
                        let (mut lo, mut hi) = (wlo, whi);
                        for _ in 0..32 {
                            let mid = (lo + hi) / 2.0;
                            let at = f(mid);
                            let towards = if asc { at < coord } else { at > coord };
                            if towards {
                                lo = mid;
                            } else {
                                hi = mid;
                            }
                        }
                        (lo + hi) / 2.0
                    } else {
                        // The corner exit (the diagonal bundle: the
                        // window holds no t whose segment to the
                        // partner exits through the topology's edge at
                        // the center — separation demands a tilt, and
                        // any tilt flips the exit edge): the group
                        // cannot fan without breaking the topology's
                        // edge — the member stays at the coincident
                        // slot t = 0 (the sweep treats a fully
                        // overlapping temporary line as the bundle's
                        // center line, not a conflict, and the
                        // derivation ties by the line id — exactly the
                        // old projection order).
                        0.0
                    };
                    slots[li][side] = Slot { rail: crail, t };
                }
            }
        }
    }


    // 2. The sweep: resolve every touch — move the touching slot to
    // its nearest conflict-free position; when it has none, the
    // escapes (the rule of the sketches: the connection that causes
    // the crossing gives way so the clamped slot keeps an interval):
    // displace a touching foreign line's nearer slot (every touching
    // line in id order), or swing the segment from its own other end.
    // A slot that escapes nothing keeps sweeping the rest (a later
    // line's move may change its touches); a pass that ends without a
    // move and with a stuck slot left fails the plan. The lines are
    // processed in **line-id order** (never the array's — the plan
    // must be order independent): every choice below is a function of
    // the geometry and the ids alone.
    let mut id_order: Vec<usize> = (0..lines.len()).filter(|&li| valid(li)).collect();
    id_order.sort_by_key(|&li| lines[li].id);
    for _pass in 0..MAX_SWEEPS {
        let mut moved = false;
        let mut stuck = false;

        for &li in &id_order {
            for side in 0..2 {
                let segs: Vec<(egui::Pos2, egui::Pos2)> = id_order
                    .iter()
                    .filter(|&&lj| lj != li && !overlapping(&slots, lj, li))
                    .map(|&lj| (slots[lj][0].point(), slots[lj][1].point()))
                    .collect();
                let (a, b) = (slots[li][0].point(), slots[li][1].point());
                // The foreign lines touching this line's temporary one
                // (in id order — the displacement tries them in this
                // order):
                let touching: Vec<usize> = id_order
                    .iter()
                    .copied()
                    .filter(|&lj| lj != li && !overlapping(&slots, lj, li))
                    .filter(|&lj| segments_touch(a, b, slots[lj][0].point(), slots[lj][1].point()))
                    .collect();
                if touching.is_empty() {
                    continue; // conflict-free — stay
                }
                match nearest_free(&slots[li][side].rail, slots[li][side].t, b, &segs) {
                    Some(t) => {
                        slots[li][side].t = t;
                        moved = true;
                    }
                    // No conflict-free position on this rail — the
                    // escapes, in order (all deterministic):
                    //
                    // 1. displace a touching foreign line's nearer
                    //    slot — trying every touching line in id order;
                    // 2. swing the segment from its **other** end;
                    // 3. nothing works — keep sweeping the rest (a
                    //    later line's move may change the touches); a
                    //    pass that ends without a move and with a stuck
                    //    slot left fails the plan (the safety net).
                    None => {
                        let mut escaped = false;
                        for &blocker in &touching {
                            let my_point = slots[li][side].point();
                            let bl = if (slots[blocker][0].point() - my_point).length()
                                <= (slots[blocker][1].point() - my_point).length()
                            {
                                0
                            } else {
                                1
                            };
                            let bsegs: Vec<(egui::Pos2, egui::Pos2)> = id_order
                                .iter()
                                .filter(|&&lj| lj != blocker && !overlapping(&slots, lj, blocker))
                                .map(|&lj| (slots[lj][0].point(), slots[lj][1].point()))
                                .collect();
                            let bpartner = slots[blocker][1 - bl].point();
                            if let Some(t) = nearest_free(&slots[blocker][bl].rail, slots[blocker][bl].t, bpartner, &bsegs) {
                                slots[blocker][bl].t = t;
                                escaped = true;
                                break;
                            }
                        }
                        if escaped {
                            moved = true;
                        } else if let Some(t) = nearest_free(
                            &slots[li][1 - side].rail,
                            slots[li][1 - side].t,
                            slots[li][side].point(),
                            &segs,
                        ) {
                            // The displacement is blocked — swing the
                            // segment from its **other** end: moving
                            // this line's partner slot changes the ray
                            // the touching lines cover — the stuck
                            // slot's own rail may stay covered while
                            // the partner's does not.
                            slots[li][1 - side].t = t;
                            moved = true;
                        } else {
                            // No escape for this slot — keep sweeping
                            // the rest: a later line's move may change
                            // this line's touches. A pass that ends
                            // without a single move and with a stuck
                            // slot left fails the plan (the safety
                            // net); the cap bounds any oscillation.
                            stuck = true;
                            continue;
                        }
                    }
                }
            }
        }
        if !moved {
            if stuck {
                return None;
            }
            // The corner nudge — the last placement rule:
            restore_edge_crossings(squares, lines, &mut slots, &id_order);
            nudge_corners(squares, lines, &mut slots, &id_order);
            return Some(slots);
        }
    }
    None // the cap — the planning failed
}

#[cfg(test)]
#[path = "../test/slotplan_tests.rs"]
pub(crate) mod tests;