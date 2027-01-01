//! The blocker analysis of the routing pipeline's rip-up step: which
//! already-routed lines stand in the way of a line that failed to route
//! ([`unroutable_blockers`]), and which lines a departing route is coupled
//! to ([`departing_partners`], rule 15). Both are **pure functions of the
//! geometry** (rule 10): the ids only tie-break true twins — they never
//! decide the ranking — and neither function reads colors or the routing
//! order. Nothing here changes a route: the module is the candidate list
//! the rip-up step reads (wired into the production pipeline — the rip-up
//! loop consumes every item below).
//! The canonical pipeline description lives in [`super`]'s header.

// Every item is wired into the production pipeline: the rip-up loop
// ([`super::ripup`]) reads the candidate lists and the probe cap, so the
// module needs no dead-code allow.

use eframe::egui;

use super::RoutedLine;
use super::canonical::{NO_RECT_KEY, RectKey, key_cmp, rect_geom_key};
use super::consts::{EPS, LINE_CLEARANCE};
use super::geometry::seg_seg_distance;
use super::obstacles::Obstacles;
use super::ports::LinePorts;
use super::route::{combo_trial_keys, facing_pair};
use super::rule15::{exit_of, rule15_departing_line_pairs};
use crate::model::{Line, Rectangle};

/// How many of the failed line's edge-pair combos the blocker scan reads:
/// the front of the router's own trial order ([`combo_trial_keys`]'s
/// sort — the facing pair first among equal lower bounds, then by the
/// tips' L1 distance + the two stubs, [`super::STUB`] each, then the combo
/// index). The corridors of the combos deeper in the order are skipped —
/// the rip-up step re-pins the *front* of the trial order first, so the
/// analysis mirrors it.
pub(crate) const TOP_COMBOS: usize = 4;

/// The probe cap the rip-up step applies to [`unroutable_blockers`]'s
/// ranked list (the plan's B = 3: at most this many candidate blockers
/// are probed per failed line). The function itself returns the **full**
/// ranked list — the cap is the caller's budget, not the analysis'.
pub(crate) const BLOCKER_PROBE_CAP: usize = 3;

/// The ranked candidate blockers of the unroutable line `line`: the
/// already-routed lines of `obs` whose geometry stands in the way of the
/// line's corridors, most-blocking first.
///
/// A line's **corridors** are the axis-aligned rectangles spanned by the
/// stub-tip pairs of its edge-pair combos, in the router's deterministic
/// trial order ([`combo_trial_keys`]: the facing pair first among equal
/// lower bounds — the tips' L1 distance + `2 * STUB`), the top
/// [`TOP_COMBOS`] of them. The superset reading — the full bounding
/// rectangle between the two tips, not the L-shaped stub corridor — is
/// deliberate: a wall that seals any part of the band between the tips
/// seals the combo's direct route, and the bounding read keeps the test
/// a pure rectangle-vs-segment distance.
///
/// A routed line is a **candidate blocker** when any of its segments,
/// inflated by [`LINE_CLEARANCE`] (rule 5's clearance read as the
/// Euclidean distance, the same reading [`Obstacles`] uses), intersects
/// a corridor region — the test is the segment-to-rect Euclidean distance
/// behind the separating-axis prefilter of [`Obstacles::seg_clear`]'s
/// kind (a gap ≥ the clearance between the segment's AABB and the corridor
/// rect on either axis proves the two apart, so the exact test only runs
/// on the pairs that can matter).
///
/// The ranking is a deterministic **total order, geometry-first**: the
/// summed length of the candidate's segments inside the corridor regions
/// (the deeper the intrusion, the stronger the block), then the number of
/// corridors touched, then the candidate's endpoint-rect geometry key
/// (the relabeling-invariant discriminator, rule 10), and only then the
/// line id — the last-resort tie-break among true twins (rule 10: ids
/// never decide anything else). The caller applies the
/// [`BLOCKER_PROBE_CAP`] probe budget to the returned list.
pub(crate) fn unroutable_blockers(
    line: &Line,
    ports: &LinePorts,
    obs: &Obstacles<'_>,
) -> Vec<u32> {
    let corridors = corridor_rects(line, ports, obs);
    if corridors.is_empty() {
        return Vec::new();
    }
    // (overlap, touched, geometry key, id) per candidate — the sort key
    // of the total order above.
    let mut scored: Vec<(f32, usize, (RectKey, RectKey), u32)> = Vec::new();
    for (id, poly) in obs.routed {
        let (overlap, touched) = corridor_overlap(poly, &corridors);
        if touched > 0 {
            scored.push((overlap, touched, poly_geom_key(poly, obs.rects), *id));
        }
    }
    scored.sort_by(|a, b| {
        let (ka, kb) = (&a.2, &b.2);
        b.0.total_cmp(&a.0) // more blocked corridor overlap first
            .then(b.1.cmp(&a.1)) // then more corridors touched
            // geometry first (rule 10):
            .then(key_cmp(&ka.0, &kb.0).then(key_cmp(&ka.1, &kb.1)))
            .then(a.3.cmp(&b.3)) // the id: true twins only (rule 10)
    });
    scored.into_iter().map(|(_, _, _, id)| id).collect()
}

/// The coupled partner line ids of the line `line_id` in `routed` — the
/// rule-15 **departure blockers** of the rip-up step.
///
/// The pairing itself is the existing rule-15 read
/// ([`rule15_departing_line_pairs`] — the departing bend pairs of the
/// picture, reuse, not a reimplementation); this helper filters the pairs
/// down to the ones carrying `line_id` and ranks the partners in the same
/// deterministic geometry-first order as [`unroutable_blockers`]: the
/// partner's endpoint-rect geometry key (sorted, walk-direction
/// invariant), the line id as the last-resort twin tie-break (rule 10).
/// A line carrying no departure — or no route at all — has no partners;
/// the caller reaches this function for a line whose route shows splits
/// ([`super::rule15_splits_of`] > 0).
pub(crate) fn departing_partners(
    routed: &[RoutedLine],
    squares: &[Rectangle],
    line_id: u32,
) -> Vec<u32> {
    let pairs = rule15_departing_line_pairs(routed, squares);
    let mut partners: Vec<u32> = pairs
        .iter()
        .filter_map(|&(a, b)| {
            if a == line_id {
                Some(b)
            } else if b == line_id {
                Some(a)
            } else {
                None
            }
        })
        .collect();
    let key_of = |id: u32| -> (RectKey, RectKey) {
        routed
            .iter()
            .find(|r| r.id == id)
            .and_then(|r| r.path.as_deref())
            .map_or((NO_RECT_KEY, NO_RECT_KEY), |poly| poly_geom_key(poly, squares))
    };
    partners.sort_by(|x, y| {
        let (kx, ky) = (key_of(*x), key_of(*y));
        key_cmp(&kx.0, &ky.0)
            .then(key_cmp(&kx.1, &ky.1))
            .then(x.cmp(y)) // the id: true twins only (rule 10)
    });
    partners
}

/// The failed line's corridor regions: the axis-aligned rectangles
/// spanned by the stub-tip pairs of its top [`TOP_COMBOS`] edge-pair
/// combos, in the router's trial order (the [`combo_trial_keys`] sort —
/// the facing pair first among equal lower bounds, then the combo index).
/// Empty when both endpoint rectangles are missing (the line could not
/// have ports at all — degenerate).
fn corridor_rects(line: &Line, ports: &LinePorts, obs: &Obstacles<'_>) -> Vec<egui::Rect> {
    let facing = match (obs.rect(line.from), obs.rect(line.to)) {
        (Some(a), Some(b)) => Some(facing_pair(a, b)),
        _ => None,
    };
    let mut keyed = combo_trial_keys(ports, facing);
    keyed.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    keyed
        .iter()
        .take(TOP_COMBOS)
        .map(|&(_, _, ci)| {
            let (pa, pb) = (ports.from[ci / 4], ports.to[ci % 4]);
            egui::Rect::from_min_max(
                egui::pos2(pa.tip.x.min(pb.tip.x), pa.tip.y.min(pb.tip.y)),
                egui::pos2(pa.tip.x.max(pb.tip.x), pa.tip.y.max(pb.tip.y)),
            )
        })
        .collect()
}

/// The candidate's blocked-corridor score against the corridor regions:
/// the summed length of its segments inside the regions (the intrusion
/// depth — the ranking's first tier) and the number of regions it touches
/// at all (the second tier). A segment **blocks** a corridor when it comes
/// within [`LINE_CLEARANCE`] of the corridor rect (rule 5's clearance read
/// as the Euclidean distance, the same reading [`Obstacles`] uses) — the
/// separating-axis prefilter of [`Obstacles::seg_clear`]'s kind first (a
/// gap ≥ the clearance between the segment's AABB and the rect on either
/// axis proves the two segments' distance ≥ the clearance, so the exact
/// test only runs on the pairs that can matter), then the exact
/// segment-to-rect read [`seg_blocks_rect`]. The scored overlap clips the
/// blocking segment to the corridor rect itself — a graze that stays
/// outside the region counts as touched, not as intrusion.
fn corridor_overlap(poly: &[egui::Pos2], corridors: &[egui::Rect]) -> (f32, usize) {
    let mut overlap = 0.0_f32;
    let mut touched = 0_usize;
    for w in poly.windows(2) {
        let (p, q) = (w[0], w[1]);
        let (hx0, hx1) = (p.x.min(q.x), p.x.max(q.x));
        let (hy0, hy1) = (p.y.min(q.y), p.y.max(q.y));
        for c in corridors {
            let gap_x = (c.min.x - hx1).max(hx0 - c.max.x);
            let gap_y = (c.min.y - hy1).max(hy0 - c.max.y);
            if gap_x.max(gap_y) >= LINE_CLEARANCE - EPS {
                continue; // provably clear — the prefilter prunes
            }
            if seg_blocks_rect(p, q, *c) {
                touched += 1;
                overlap += clip_len_in_rect(p, q, *c);
            }
        }
    }
    (overlap, touched)
}

/// True when the segment `p`–`q` comes within [`LINE_CLEARANCE`] of the
/// **solid** rect `r` (the exact read behind [`corridor_overlap`]'s
/// prefilter): an endpoint inside the rect, or the segment within the
/// clearance of any of its four edges — [`seg_seg_distance`] reads 0 for
/// a crossing segment, so a segment running through the rect blocks too.
fn seg_blocks_rect(p: egui::Pos2, q: egui::Pos2, r: egui::Rect) -> bool {
    let inside = |pt: egui::Pos2| {
        pt.x >= r.min.x - EPS
            && pt.x <= r.max.x + EPS
            && pt.y >= r.min.y - EPS
            && pt.y <= r.max.y + EPS
    };
    if inside(p) || inside(q) {
        return true;
    }
    let corners = [
        egui::pos2(r.min.x, r.min.y),
        egui::pos2(r.max.x, r.min.y),
        egui::pos2(r.max.x, r.max.y),
        egui::pos2(r.min.x, r.max.y),
    ];
    corners.iter().enumerate().any(|(i, &a)| {
        let b = corners[(i + 1) % 4];
        seg_seg_distance(p, q, a, b) < LINE_CLEARANCE - EPS
    })
}

/// The length of the part of the segment `p`–`q` that lies inside the
/// rect `r` — the intrusion-depth scoring of [`corridor_overlap`]. The
/// routed polylines are axis-aligned (the router's invariant,
/// [`super::path_valid`]), so the clip is the per-axis interval overlap:
/// a horizontal segment's x-span (counted only while the run sits within
/// the rect's y span), a vertical segment's y-span (the other axis), a
/// degenerate (zero-length) segment none.
fn clip_len_in_rect(p: egui::Pos2, q: egui::Pos2, r: egui::Rect) -> f32 {
    if (p.y - q.y).abs() < EPS {
        if p.y < r.min.y - EPS || p.y > r.max.y + EPS {
            return 0.0;
        }
        let x0 = p.x.min(q.x).max(r.min.x);
        let x1 = p.x.max(q.x).min(r.max.x);
        (x1 - x0).max(0.0)
    } else if (p.x - q.x).abs() < EPS {
        if p.x < r.min.x - EPS || p.x > r.max.x + EPS {
            return 0.0;
        }
        let y0 = p.y.min(q.y).max(r.min.y);
        let y1 = p.y.max(q.y).min(r.max.y);
        (y1 - y0).max(0.0)
    } else {
        0.0
    }
}

/// The candidate's endpoint-rect geometry key: the geometry keys of the
/// two endpoint rectangles ([`rect_geom_key`] — center, then size, the
/// pure-geometry discriminator), **sorted** so the walk direction cannot
/// swap them — the ranking's geometry tier (rule 10: a relabeling ties
/// only true twins). A missing endpoint rect falls back to the
/// [`NO_RECT_KEY`] sentinel (it sorts last, like every degenerate line).
fn poly_geom_key(poly: &[egui::Pos2], rects: &[Rectangle]) -> (RectKey, RectKey) {
    let mut keys: [RectKey; 2] = [poly[0], poly[poly.len() - 1]].map(|p| {
        exit_of(p, rects)
            .and_then(|(id, _)| rects.iter().find(|r| r.id == id))
            .map_or(NO_RECT_KEY, rect_geom_key)
    });
    keys.sort_by(key_cmp);
    (keys[0], keys[1])
}
