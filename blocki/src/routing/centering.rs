//! The centering pass (rule 8): slides a middle segment of the chosen
//! shortest route so the halfway point of the total path length lands on a
//! bend or a segment midpoint — never growing the route, keeping every
//! segment at least [`super::MIN_BEND_DIST`] long and never sliding into a
//! bundle departure the route did not have (rule 15 wins over rule 8).
//! The canonical pipeline description lives in [`super`]'s header.

use eframe::egui;

use super::consts::{EPS, MIN_BEND_DIST};
use super::geometry::{l1, path_length, unit_axis};
use super::obstacles::Obstacles;
use super::rule15::{path_rule15_ok, rule15_splits_of};
use super::route::path_valid;

/// The comparison key of a centering candidate: bends beat segment
/// midpoints (the requirement prefers the halfway point *on a bend*),
/// then the smallest slide, then the feature's position along the path,
/// then the slid segment — a total, deterministic order.
#[derive(PartialEq)]
struct CenterKey(u8, f32, u32, u32);

impl Eq for CenterKey {}

impl PartialOrd for CenterKey {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for CenterKey {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0
            .cmp(&other.0)
            .then(self.1.total_cmp(&other.1))
            .then(self.2.cmp(&other.2))
            .then(self.3.cmp(&other.3))
    }
}

/// The centering pass (requirement: the bends are centered relative to
/// the line length — the halfway point of the total path length should
/// land on a bend or a segment midpoint).
///
/// Runs on the **merged** path (no two consecutive segments collinear —
/// the axes strictly alternate), which is what makes the slide well
/// defined: a path with at least three segments has a free **slide**
/// parameter per middle segment — translating that segment (and the two
/// bends around it) perpendicular to itself, along the axis of its two
/// neighbours, keeps the path orthogonal — but it does **not** keep the
/// total length fixed: the slide `t` grows the segment before it by `t`
/// and changes the segment after it by `−σ·t`, where `σ = +1` when that
/// segment points along the slide direction and `σ = −1` against it (a
/// Z-shaped path keeps its total; a C-shaped one changes by `2t` — the
/// two parallel neighbours point the same way relative to the slide, so
/// both grow or both shrink). The pass solves, for every middle segment
/// and every path feature (bend or segment midpoint) at or after the
/// slide, the slide `t` that puts the halfway point exactly on that
/// feature — against the slide-dependent total **and** against the
/// slide's effect on the feature's own arc position (a feature after
/// the slid segment shifts by `(1−σ)·t`, the segment-`k+1` midpoint by
/// `(1 − σ/2)·t`) — re-checks every candidate with the centered read
/// (a candidate whose solved `t` does not actually center is no
/// candidate), keeps both adjacent
/// segments at least [`super::MIN_BEND_DIST`] long (which also rules out the
/// sign-flip branch, and keeps the shaping from introducing a rule-3
/// violation), and validates the result (clearances, rule 14 and the
/// rule-15 spacing included — and a slide may not **create** a bundle
/// departure the route did not have: rule 15 wins over rule 8, so a
/// departing slide is no candidate and the route stands uncentered) —
/// and keeps the best candidate (bend beats midpoint, smallest slide,
/// then path order).
///
/// The second half of the result says whether the returned path is
/// **centered** — the halfway point lands on a bend or a segment
/// midpoint: either it already did (the path is returned unchanged), or
/// a valid slide candidate was applied. A two-segment L-path has no
/// slideable middle segment (its corner sits at the crossing of the two
/// ports' grid lines — fixed by the combo), and a path with no valid
/// candidate stays as it is: the shortest path is the top priority, so
/// centering never grows the route — when the chosen shortest route
/// cannot be centered, it stands uncentered.
pub(crate) fn center_bends(
    path: &[egui::Pos2],
    obs: &Obstacles<'_>,
    from_id: u32,
    to_id: u32,
) -> (Vec<egui::Pos2>, bool) {
    let n = path.len();
    if n < 3 {
        // A straight line: its only "feature" is the whole segment —
        // the halfway point is its midpoint, centered by definition.
        return (path.to_vec(), true);
    }
    let segs: Vec<f32> = path.windows(2).map(|w| l1(w[0], w[1])).collect();
    let total: f32 = segs.iter().sum();
    let half = total / 2.0_f32;
    if is_centered(path, half) {
        return (path.to_vec(), true);
    }
    if n == 3 {
        // The L-shape: the corner is fixed by the two ports — no slide,
        // nothing to center (the caller tries another combo).
        return (path.to_vec(), false);
    }
    // pre[i]: the cumulative length up to (and including) the point
    // path[i] — the feature positions before any slide.
    let mut pre = vec![0.0_f32; n];
    for i in 1..n {
        pre[i] = pre[i - 1] + segs[i - 1];
    }
    let mut best: Option<(CenterKey, Vec<egui::Pos2>)> = None;
    // Rule 15 wins over rule 8: the route stands as it is rather than a
    // slide creating a bundle departure it did not have (outcome 2's
    // "mandatory" condition — [`rule15_splits_of`]).
    let base_splits = rule15_splits_of(path, obs);
    // The slideable segments: the middle ones (a neighbour on each side).
    for k in 1..segs.len() - 1 {
        let Some(w) = unit_axis(path[k - 1], path[k]) else {
            continue;
        };
        // The segment after the slide: its direction relative to the
        // slide direction w decides how the slide changes the total.
        let Some(u) = unit_axis(path[k + 1], path[k + 2]) else {
            continue;
        };
        let sigma = w.0 * u.0 + w.1 * u.1; // ±1 (the axes alternate)
        // The features at or after the slide, as (a0, b, is_bend): the
        // feature's cumulative length under a slide of t is a0 + b·t.
        // The slide changes the segment before it by +t, the slid
        // segment's length by 0 and the segment after it by −σ·t, so a
        // feature's arc position shifts by the sum of those over the
        // segments before it:
        // Bends p[j]: j < k do not move; j ∈ {k, k+1} shift by t (the
        // two moved points); j ≥ k+2 shift by (1−σ)·t — both changed
        // segments lie before them (a Z's σ = +1 keeps them put).
        // Segment midpoints: j < k−1 do not move; j == k−1 shifts by
        // t/2 (its segment's far end moved along it); j == k shifts by
        // t (both its endpoints moved, its length is unchanged);
        // j == k+1 shifts by (1 − σ/2)·t (its start moved t along the
        // path, its length changed by −σ·t); j ≥ k+2 shifts by
        // (1−σ)·t.
        let mut features: Vec<(f32, f32, bool)> = Vec::new();
        for (j, &pre_j) in pre.iter().enumerate().take(n - 1).skip(1) {
            let b = if j >= k + 2 {
                1.0_f32 - sigma
            } else if j >= k {
                1.0_f32
            } else {
                0.0_f32
            };
            features.push((pre_j, b, true));
        }
        for j in 0..n - 2 {
            let b = if j >= k + 2 {
                1.0_f32 - sigma
            } else if j == k + 1 {
                1.0_f32 - sigma / 2.0
            } else if j == k {
                1.0_f32
            } else if j == k - 1 {
                0.5_f32
            } else {
                0.0_f32
            };
            features.push((pre[j] + segs[j] / 2.0, b, false));
        }
        for (fi, &(a0, b, is_bend)) in features.iter().enumerate() {
            if b <= 0.0 {
                continue;
            }
            // The condition a0 + b·t = (total + (1 − σ)·t)/2 solved for
            // t; a zero denominator means the feature moves exactly with
            // the halfway point — it is centered for every t or for no
            // t (the already-centered case returned above), so there is
            // no solution to find here.
            let denom = b - (1.0 - sigma) / 2.0;
            if denom.abs() < EPS {
                continue;
            }
            let t = (half - a0) / denom;
            // The slide must not **grow** the route — the shortest path
            // is the top priority, so centering shapes it at most. A
            // Z-shape (σ = +1) keeps the total for every t; a C-shape
            // (σ = −1) changes it by 2t, so a positive t would grow it
            // (a negative t shrinks it — that is fine, even better).
            if (1.0 - sigma) * t > EPS {
                continue;
            }
            // The adjacent segments must stay at least MIN_BEND_DIST
            // long — which also keeps the slide out of the sign-flip
            // branch (the segment after the slide keeps its sign) and
            // keeps the shaping from creating a rule-3 violation.
            let new_prev = segs[k - 1] + t;
            let new_next = segs[k + 1] - sigma * t;
            if new_prev < MIN_BEND_DIST - EPS || new_next < MIN_BEND_DIST - EPS {
                continue;
            }
            let moved = egui::vec2(t * w.0, t * w.1);
            let mut cand = path.to_vec();
            cand[k] += moved;
            cand[k + 1] += moved;
            // The solved t must **actually** land the halfway point on
            // the feature — re-check the shaped path with the centered
            // read (the guard: the feature model above solves for it,
            // but a candidate that does not hold it — a model drift, a
            // float edge — is no centering candidate, and the route
            // stands uncentered rather than mislabelled centered).
            if !is_centered(&cand, path_length(&cand) / 2.0_f32) {
                continue;
            }
            if !path_valid(&cand, obs, from_id, to_id) {
                continue;
            }
            // Rule 15: the slide moves two bends — the shaped path must
            // still keep the parallel same-direction spacing of the
            // routed lines (the shaping never breaks a rule).
            if !path_rule15_ok(&cand, obs) {
                continue;
            }
            // Rule 15 wins over rule 8: a slide that creates a bundle
            // departure the route did not have is not centerable — the
            // route stands uncentered rather than breaking the bundle's
            // spacing (outcome 2's "mandatory" condition).
            if rule15_splits_of(&cand, obs) > base_splits {
                continue;
            }
            let key = CenterKey(u8::from(!is_bend), t.abs(), fi as u32, k as u32);
            if best.as_ref().is_none_or(|(bk, _)| key < *bk) {
                best = Some((key, cand));
            }
        }
    }
    match best {
        Some((_, cand)) => (cand, true),
        None => (path.to_vec(), false),
    }
}

/// True when the halfway point (`half` = the total length / 2) of the
/// path lands on a bend or on a segment midpoint (within [`super::EPS`]).
pub(crate) fn is_centered(path: &[egui::Pos2], half: f32) -> bool {
    let mut acc = 0.0_f32;
    for w in path.windows(2) {
        let len = l1(w[0], w[1]);
        if (acc + len / 2.0 - half).abs() < EPS {
            return true; // a segment midpoint
        }
        acc += len;
        if (acc - half).abs() < EPS {
            return true; // the bend after this segment
        }
    }
    false
}
