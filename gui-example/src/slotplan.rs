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
///    smaller `t`).
pub(crate) fn clamp_slots(squares: &[Rectangle], lines: &[Line], active: &[bool]) -> Option<Vec<[Slot; 2]>> {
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
    // Every slot stays inside its member's **stable window**: the t's
    // where the segment from the slot to the member's partner slot
    // exits through the topology's edge (the derivation measures
    // against the partner **slots**, so the window moves with them —
    // pass 0 measures against the partner centers (the center lines),
    // the passes after against the previous pass's partner slots; each
    // pass reads the previous pass's slots, so the result is a
    // function of the geometry and the ids alone — order
    // independent). Two guards keep the plan sound:
    //
    // - **The window margin**: a slot clamped onto the window's edge
    //   sits exactly on a corner, where the exit tie goes to the
    //   vertical edge — the placement keeps a margin inside the window
    //   instead.
    // - **The coincident fan**: when the center line's boundary
    //   coordinate `c` sits outside the window (the corner exit — the
    //   diagonal bundle: separation demands a tilt, and any tilt flips
    //   the exit edge), the group cannot fan without breaking the
    //   topology's edge — every member stays at t = 0 (the coincident
    //   slots: the sweep treats a fully-overlapping temporary line as
    //   the bundle's center line, not a conflict, and the derivation
    //   ties by the line id — exactly the old projection order).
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
                // The stable window [t_lo, t_hi] around the center for a
                // given partner point (bisection on the boundary — the
                // exit edge flips monotonically in practice; the searches
                // converge on the first stable t toward the center):
                let window = |partner: egui::Pos2| -> (f32, f32) {
                    let stable = |t: f32| matches!(exit_through(r, crail.point(t), partner), Some((e, _)) if e == edge);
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
                };
                let (t_lo, t_hi) = window(group[0].3);
                // The t at which the linear mapping would put the slot at
                // `c` — the coincident-fan test:
                let t_c = (c - center_axis) / span;
                if t_c < t_lo - 1e-4 || t_c > t_hi + 1e-4 {
                    // The coincident fan (see above):
                    for &(li, side, _, _) in group {
                        slots[li][side] = Slot { rail: crail, t: 0.0 };
                    }
                    continue;
                }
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
                let step = ((2.0 / n as f32) * span.abs())
                    .min(0.5 * room_lo.max(0.0).min(room_hi).max(0.0) / (n as f32 - 1.0).max(1.0))
                    .max(1e-4);
                for (i, &(li, side, _, other)) in group.iter().enumerate() {
                    // The member's own window (against the partner slot
                    // the derivation really measures against) and the
                    // margin inside its edges:
                    let partner = if pass == 0 { other } else { prev[li][1 - side].point() };
                    let (mut wlo, mut whi) = window(partner);
                    let m = 1e-3 * (whi - wlo);
                    wlo += m;
                    whi -= m;
                    let coord = c + (i as f32 - (n as f32 - 1.0) / 2.0) * step;
                    let t = if wlo > whi {
                        // The window collapsed — the coincident slot:
                        0.0
                    } else {
                        ((coord - center_axis) / span).clamp(wlo, whi)
                    };
                    slots[li][side] = Slot { rail: crail, t };
                }
            }
        }
    }

    // 2. The sweep: resolve every touch — move the touching slot to
    // its nearest conflict-free position; when it has none, move the
    // touching foreign line's nearer slot instead (the displacement —
    // the rule of the sketches: the connection that causes the
    // crossing gives way so the clamped slot keeps an interval). The
    // lines are processed in **line-id order** (never the array's —
    // the plan must be order independent): every choice below is a
    // function of the geometry and the ids alone.
    let mut id_order: Vec<usize> = (0..lines.len()).filter(|&li| valid(li)).collect();
    id_order.sort_by_key(|&li| lines[li].id);
    for _ in 0..MAX_SWEEPS {
        let mut moved = false;
        for &li in &id_order {
            for side in 0..2 {
                let segs: Vec<(egui::Pos2, egui::Pos2)> = id_order
                    .iter()
                    .filter(|&&lj| lj != li && !overlapping(&slots, lj, li))
                    .map(|&lj| (slots[lj][0].point(), slots[lj][1].point()))
                    .collect();
                let (a, b) = (slots[li][0].point(), slots[li][1].point());
                // The foreign lines touching this line's temporary one
                // (in id order — the displacement picks the first):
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
                    // No conflict-free position — displace the first
                    // touching foreign line's nearer slot:
                    None => {
                        let blocker = touching[0];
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
                        match nearest_free(&slots[blocker][bl].rail, slots[blocker][bl].t, bpartner, &bsegs) {
                            Some(t) => {
                                slots[blocker][bl].t = t;
                                moved = true;
                            }
                            // The displacement is blocked too — the
                            // planning failed (the safety net):
                            None => {
                                return None;
                            }
                        }
                    }
                }
            }
        }
        if !moved {
            return Some(slots);
        }
    }
    None // the cap — the planning failed
}

#[cfg(test)]
#[path = "../test/slotplan_tests.rs"]
pub(crate) mod tests;