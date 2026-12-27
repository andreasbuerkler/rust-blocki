//! The per-line routing: the cheapest feasible route over all 4×4 edge
//! pairs ([`route_line`]), in the two keeping-first phases, over the combos
//! in the deterministic trial order with the lower-bound pruning
//! ([`route_combos`]), one combo at a time ([`route_combo`]) — plus the
//! path assembly and the hard-rule validation of the finished route
//! ([`path_valid`]).

use eframe::egui;

use super::astar::astar;
use super::centering::center_bends;
use super::consts::{EPS, MIN_BEND_DIST, STUB};
use super::geometry::{dir_of, l1, path_length, path_self_clear, point_near_rect_edge, seg_near_rect, unit_axis};
use super::grid::Grid;
use super::obstacles::{Obstacles, clearance_to, seg_poly_clear};
use super::ports::{LinePorts, Port};
use super::rule15::{NO_EXIT, exit_of, path_rule15_ok, rule15_splits_of};
use crate::model::{Line, Rectangle};

/// The edge pair the old facing-edge rule would pick (the dominant
/// center axis; a tie goes left/right) — the first combo tried, ahead of
/// the lower-bound order, so the familiar routing wins ties.
pub(crate) fn facing_pair(from: &Rectangle, to: &Rectangle) -> (usize, usize) {
    let dx = to.center.x - from.center.x;
    let dy = to.center.y - from.center.y;
    if dx.abs() >= dy.abs() {
        (if dx >= 0.0 { 1 } else { 0 }, if dx >= 0.0 { 0 } else { 1 })
    } else {
        (if dy >= 0.0 { 2 } else { 3 }, if dy >= 0.0 { 3 } else { 2 })
    }
}

/// The line's 16 edge-pair combos keyed by the router's own trial
/// order: `(lower bound — the tips' L1 distance + the two stubs,
/// facing rank — the facing combo first among equal bounds, combo
/// index)`, indexed by the combo index (`ae = ci / 4`, `be = ci % 4`).
/// The caller sorts; [`route_combos`] sorts for the trial order, the
/// repair reads the keys without the edge indices
/// ([`super::repair_pass`]).
pub(crate) fn combo_trial_keys(
    ports: &LinePorts,
    facing: Option<(usize, usize)>,
) -> Vec<(f32, usize, usize)> {
    let mut keyed: Vec<(f32, usize, usize)> = Vec::with_capacity(16);
    for (ci, (ae, be)) in (0..4_usize)
        .flat_map(|ae| (0..4).map(move |be| (ae, be)))
        .enumerate()
    {
        let lb = l1(ports.from[ae].tip, ports.to[be].tip) + 2.0 * STUB;
        let facing_rank = usize::from(facing.is_none_or(|f| (ae, be) != f));
        keyed.push((lb, facing_rank, ci));
    }
    keyed
}

/// Route one line: the cheapest feasible route over all 4×4 edge pairs,
/// or `None` when no pair is routable (the line is unroutable).
///
/// **Two phases, keeping first** — rule 15 outranks rule 7/13: the equal
/// parallel spacing is **never relaxed to shorten a route**, so a bundle
/// departure (outcome 2) survives only when **no** bundle-keeping route
/// exists (rule 15's "leaving is allowed only when the bend is mandatory
/// for the shortest-distance connection"). **Phase 1**
/// ([`route_combos`] with `no_splits`) searches every combo for the
/// shortest **0-split** route: the A\* skips every hop that would leave a
/// bundle and rejects a departing goal-tip bend, so all its candidates
/// keep — the length-based combo pruning stays sound within the phase
/// (among the keeping routes the shortest wins, then the ordering below).
/// Only when phase 1 fails — its failure **is** the "mandatory" proof —
/// does **phase 2** run (the weighted-split search: the splits ride the
/// cost and the cascade compares them within the length tie-band).
///
/// Returns the merged path **and** the chosen edge pair `(from_edge,
/// to_edge)` — the ports the line actually landed on — which the
/// rule-12 re-spacing pass ([`super::respread_uneven_edges`]) groups by.
pub(crate) fn route_line(
    line: &Line,
    ports: &LinePorts,
    obs: &Obstacles<'_>,
    pin: Option<(usize, usize)>,
    banned: &[(u32, u32, usize)],
) -> Option<(Vec<egui::Pos2>, usize, usize)> {
    #[cfg(test)]
    super::stats::note_line();
    // Rule 15 outranks rule 7/13: the bundle-keeping route wins even
    // when it is longer or bend-heavier — "the equal parallel spacing
    // is never relaxed to shorten a route"; a departure survives only
    // when no keeping route exists (phase 1's failure is the
    // "mandatory" proof). A hard phase, not a cost re-weighting: the
    // f32 cost's length/bend tiers already blur at ~1e6 scale, so a
    // split tier dominant enough to outrank length would have to sit
    // ≥ 1e8 — where the float noise eats the tiers below it.
    if let Some(r) = route_combos(line, ports, obs, pin, banned, true) {
        return Some(r);
    }
    route_combos(line, ports, obs, pin, banned, false)
}

/// One phase of [`route_line`]: the combo search + the selection cascade
/// over the combos' best routes. `no_splits` is the phase selector —
/// `true`: the keeping phase (only 0-split routes are candidates);
/// `false`: the weighted-split fallback (splits ride the A\* cost and
/// the cascade's fewest-split comparison).
///
/// The combos are tried in a deterministic order — the facing pair
/// first, then by the path lower bound (the stub-to-stub L1 distance
/// plus the two stubs), ties by the enumeration order — with pruning
/// once a combo's lower bound reaches the best route found so far: the
/// first feasible route at the lowest lower bound **is** the shortest
/// one (A\* is optimal per combo), so the result is the shortest
/// feasible path without ever falling back to a greedy choice. (In the
/// keeping phase every candidate keeps, so the length pruning is sound
/// there too — it drops only combos that cannot beat the best keeping
/// route on length.)
///
/// `pin` restricts the trial to the one edge pair `(pin.0, pin.1)`
/// (the cycle-breaking convergence pass of [`super::route_all`], which pins
/// every line to the canonical ports its group re-spaced to); `None`
/// tries all sixteen pairs. `banned` lists the (line, rectangle, edge)
/// triples a knocked-out line's failed placement forbids **for that
/// line only** — the contested edge stays open to the other lines.
pub(crate) fn route_combos(
    line: &Line,
    ports: &LinePorts,
    obs: &Obstacles<'_>,
    pin: Option<(usize, usize)>,
    banned: &[(u32, u32, usize)],
    no_splits: bool,
) -> Option<(Vec<egui::Pos2>, usize, usize)> {
    let from_rect = obs.rect(line.from)?;
    let to_rect = obs.rect(line.to)?;
    let facing = facing_pair(from_rect, to_rect);
    // The 16 combos in the deterministic trial order: by the tips' L1
    // distance + stubs, facing pairs first among equal bounds, then the
    // fixed combo index.
    let mut combos: Vec<(f32, usize, usize, usize, usize)> = combo_trial_keys(ports, Some(facing))
        .into_iter()
        .map(|(lb, facing_rank, ci)| (lb, facing_rank, ci, ci / 4, ci % 4))
        .collect();
    combos.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    // The selection: the **shortest** route wins, always — centering
    // is not a selection criterion (the shortest path is the top
    // priority); it is a shaping pass applied to the chosen route
    // (`center_bends` slides the bends so the halfway point of the
    // total path length lands on a bend or a segment midpoint, never
    // growing the route). Among the shortest routes (within the tie
    // band) the **fewest bends** wins (rule 13 — the A* pass has
    // already minimised the bends within one combo's shortest routes,
    // so this compares across combos); among those the **fewest bundle
    // splits** wins (rule 15's soft half — "lines shall be kept in the
    // bundle": a split is a coupled bend pair whose
    // after-distance exceeds the bundle spacing, [`rule15_splits_of`]);
    // among those the **fewest rule-3 violations** wins (rule 3 is soft
    // — rule 7: it only breaks the ties the length, the bend count and
    // the bundle leave, a route is never lengthened to fulfill it);
    // among those the first one the centering pass can shape is taken
    // (rule 8's shaping preference). When none can be shaped — a
    // two-segment L-path whose corner the ports fix, or a path whose
    // every slide is blocked — the shortest fewest-bend fewest-split
    // fewest-violation route stands as it is.
    let mut best_cost = f32::INFINITY;
    let mut ties: Vec<(f32, Vec<egui::Pos2>, usize, usize)> = Vec::new();
    for &(lb, _, _, ae, be) in &combos {
        // The cycle-breaking pin (the [`route_all`] convergence pass):
        // only the pinned edge pair is tried; the (line, rectangle,
        // edge) triples this line's own failed placements forbids
        // (its exclusion list) are never tried.
        if let Some(p) = pin
            && (ae, be) != p
        {
            continue;
        }
        if banned.contains(&(line.id, line.from, ae))
            || banned.contains(&(line.id, line.to, be))
        {
            continue;
        }
        // The combos are sorted by their lower bound: once a bound
        // reaches the top of the tie band, every remaining combo's
        // route is strictly longer than the best — no tie left to
        // find, and the search stops (deterministic and cheap).
        if lb >= best_cost + EPS {
            break;
        }
        if let Some(merged) = route_combo(line, ports, ae, be, obs, no_splits) {
            // `route_combo` already returns the merged path (its
            // `assemble_route` merges the collinear points).
            let cost = path_length(&merged);
            if cost < best_cost - EPS {
                best_cost = cost;
                ties.clear();
            }
            if cost <= best_cost + EPS {
                ties.push((cost, merged, ae, be));
            }
        }
    }
    // The fewest bends among the tied routes (rule 13; the merged
    // path's bend count is its point count minus two), then the fewest
    // bundle splits among those (rule 15's soft half — "lines shall be
    // kept in the bundle"; a split is a coupled bend pair
    // whose after-distance exceeds the bundle spacing,
    // [`rule15_splits_of`]), then the fewest rule-3 violations among
    // those (rule 3 is soft — rule 7: it only breaks the ties the
    // length, the bend count and the bundle leave — a segment shorter
    // than [`MIN_BEND_DIST`] is a violation):
    let bends_of = |m: &[egui::Pos2]| m.len().saturating_sub(2);
    let violations_of = |m: &[egui::Pos2]| {
        m.windows(2)
            .filter(|w| l1(w[0], w[1]) < MIN_BEND_DIST - EPS)
            .count()
    };
    let min_bends = ties
        .iter()
        .map(|(_, m, _, _)| bends_of(m))
        .min()
        .unwrap_or(0);
    let fewest_bend: Vec<&(f32, Vec<egui::Pos2>, usize, usize)> = ties
        .iter()
        .filter(|(_, m, _, _)| bends_of(m) == min_bends)
        .collect();
    let min_splits = fewest_bend
        .iter()
        .map(|(_, m, _, _)| rule15_splits_of(m, obs))
        .min()
        .unwrap_or(0);
    let fewest_split: Vec<&(f32, Vec<egui::Pos2>, usize, usize)> = fewest_bend
        .into_iter()
        .filter(|(_, m, _, _)| rule15_splits_of(m, obs) == min_splits)
        .collect();
    let min_violations = fewest_split
        .iter()
        .map(|(_, m, _, _)| violations_of(m))
        .min()
        .unwrap_or(0);
    let candidates: Vec<_> = fewest_split
        .into_iter()
        .filter(|(_, m, _, _)| violations_of(m) == min_violations)
        .collect();
    // The centering pass on the candidates, in the trial order: the
    // first shapeable one wins, else the first (the shortest
    // fewest-bend fewest-split fewest-violation route in the trial
    // order):
    for (_, merged, ae, be) in candidates.iter() {
        let (path, centered) = center_bends(merged, obs, line.from, line.to);
        if centered {
            return Some((path, *ae, *be));
        }
    }
    candidates
        .first()
        .map(|(_, merged, ae, be)| (merged.clone(), *ae, *be))
}

/// Route one edge-pair combo: the stubs + the A\* grid path between the
/// stub tips, validated (axis alignment, clearances, rule 14, rule 15,
/// rule 16) —
/// or `None` when the combo is infeasible (a blocked stub, a blocked
/// tip, an unreachable goal, or a validation failure).
///
/// Rule 15 is a hard constraint of the search itself, read per bend on
/// its own at the bend's placement ([`super::astar`]) and for the goal-tip bend
/// at the terminus ([`super::rule15_terminus_verdict`]): the combo's route is
/// its shortest rule-15-feasible one, or the combo is infeasible. In the
/// keeping phase (`no_splits`) "feasible" tightens to **0-split** — a
/// hop or a goal-tip bend that would leave a bundle rules the combo's
/// route out (the departure is then mandatory for this combo only when
/// the keeping phase fails as a whole). The finished merged path is
/// re-checked with [`super::path_rule15_ok`] — the backstop for the degenerate
/// routes the placement checks never ran on (the start == goal early
/// return).
pub(crate) fn route_combo(
    line: &Line,
    ports: &LinePorts,
    ae: usize,
    be: usize,
    obs: &Obstacles<'_>,
    no_splits: bool,
) -> Option<Vec<egui::Pos2>> {
    let (pa, pb) = (ports.from[ae], ports.to[be]);
    // The line's two (rectangle, edge) exits — the rule-15 bundle scope:
    // a bend of another line is only compared when that line shares one
    // of these (rectangles, edges) (the user's re-scope) — and its two
    // ports, the bundle spacings' anchor: a compared pair's legal
    // after-bend distances are its port spacings on the shared
    // (rectangle, edge)s (and anything farther). They also carry the
    // rule-5 bundle exemption's scope: the routed lines sharing one of
    // the two exits are the candidate's same-bundle mates
    // ([`super::Obstacles::bundle_mates`]) — rule 5's minimum applies
    // only between lines that do not belong to the same bundle.
    let exits = [exit_of(pa.point, obs.rects).unwrap_or(NO_EXIT), exit_of(pb.point, obs.rects).unwrap_or(NO_EXIT)];
    let mates = obs.bundle_mates(&exits);
    // The stubs must be clear (they are exempt from their own exit
    // rectangle's clearance zone, but not from anything else — the
    // same-bundle mates keeping [`super::clearance_to`]'s clearance).
    if !obs.stub_clear(&pa, line.from, &mates) || !obs.stub_clear(&pb, line.to, &mates) {
        return None;
    }
    let q_ports = [pa.point, pb.point];
    let grid = Grid::new([(pa.tip, pa.point), (pb.tip, pb.point)], obs, &mates);
    let start = grid.node_at(pa.tip)?;
    let goal = grid.node_at(pb.tip)?;
    // The stub directions: the first grid hop must not spike back along
    // the first stub (the reverse of the port→tip normal), the arrival
    // hop must not come back along the last stub (the tip→port normal).
    let no_first = dir_of(unit_axis(pa.point, pa.tip)?) ^ 1;
    let no_last = dir_of(unit_axis(pb.point, pb.tip)?);
    // The constrained search: rule 15 is read per bend on its own — at
    // every bend's placement and for the goal-tip bend at the terminus
    // ([`rule15_terminus_verdict`]); a violated spacing rules the hop (or
    // the goal arrival) out, the keeping phase additionally rules every
    // split placement out, and the combo is infeasible when the search
    // exhausts without a valid arrival.
    let grid_path =
        astar(&grid, start, goal, obs, no_first, no_last, &exits, &q_ports, no_splits)?;
    let path = assemble_route(&pa, &pb, &grid_path);
    // The backstop re-check: rule 15 read off the merged path (it also
    // catches the degenerate routes — the start == goal early return —
    // the placement checks never ran on).
    if !path_valid(&path, obs, line.from, line.to) || !path_rule15_ok(&path, obs) {
        return None;
    }
    Some(path)
}

/// Assemble the full route: port → stub tip → grid bends → stub tip →
/// port, with the collinear points merged (the grid path starts at the
/// first tip and ends at the second — join them without repeating a
/// point).
fn assemble_route(pa: &Port, pb: &Port, grid_path: &[egui::Pos2]) -> Vec<egui::Pos2> {
    let mut path = vec![pa.point];
    push_unique(&mut path, pa.tip);
    for p in grid_path.iter().copied() {
        push_unique(&mut path, p);
    }
    push_unique(&mut path, pb.point);
    merge_collinear(path)
}

/// Append `p` to `path` unless it repeats the last point (within
/// [`super::EPS`]) — the stub tips and the grid path's endpoints coincide by
/// construction.
fn push_unique(path: &mut Vec<egui::Pos2>, p: egui::Pos2) {
    if !path
        .last()
        .is_some_and(|l| (l.x - p.x).abs() < EPS && (l.y - p.y).abs() < EPS)
    {
        path.push(p);
    }
}

/// True when the path is a valid route: every segment axis-aligned and
/// clear of the obstacles, every bend — the interior points (the
/// stub tips and the grid bends) — at least [`super::RECT_CLEARANCE`] from
/// every rectangle edge (rule 14), and the whole path a **simple** path
/// (rule 16 — [`super::path_self_clear`]: it never crosses or touches itself,
/// its own stubs included. The first and last segments are the
/// **stubs** (the rectangle connections): each is exempt from the
/// clearance of its *own* exit rectangle — the connection itself lives
/// inside that rectangle's clearance zone — but must still stay clear of
/// every other rectangle and of every routed polyline — the same-bundle
/// mates keeping [`clearance_to`]'s clearance instead of the rule-5
/// minimum (rule 5's exemption: their spacing is rule 15's bundle
/// spacing, rule 4's no-crossing/no-touching binding); every middle
/// (grid) segment must be clear of everything. The bend distance (rule
/// 3) is soft (rule 7): segments shorter than [`super::MIN_BEND_DIST`] are
/// **not** rejected — the shortest path wins. Taking the endpoint ids
/// lets the centering pass re-validate a path whose stubs changed
/// length.
pub(crate) fn path_valid(path: &[egui::Pos2], obs: &Obstacles<'_>, from_id: u32, to_id: u32) -> bool {
    let n = path.len();
    if n < 2 {
        return false;
    }
    // The rule-5 bundle exemption's scope: the path's endpoints are the
    // ports (the assembled path starts and ends at them; the centering
    // pass's slides move the middle points only) — the two exits and the
    // routed lines sharing them are the same-bundle mates
    // ([`super::Obstacles::bundle_mates`]) that [`clearance_to`] exempts
    // from the rule-5 minimum (rule 4's no-crossing/no-touching binding).
    let exits = [
        exit_of(path[0], obs.rects).unwrap_or(NO_EXIT),
        exit_of(path[n - 1], obs.rects).unwrap_or(NO_EXIT),
    ];
    let mates = obs.bundle_mates(&exits);
    let last = n - 2; // the index of the final segment
    for i in 0..n - 1 {
        let (p, q) = (path[i], path[i + 1]);
        let aligned = (p.x - q.x).abs() < EPS || (p.y - q.y).abs() < EPS;
        if !aligned {
            return false;
        }
        let skip_from = i == 0;
        let skip_to = i == last;
        let clear = !obs.rects.iter().any(|r| {
            if skip_from && r.id == from_id {
                return false;
            }
            if skip_to && r.id == to_id {
                return false;
            }
            seg_near_rect(p, q, r.rect())
        }) && obs
            .routed
            .iter()
            .all(|(id, poly)| seg_poly_clear(p, q, poly, clearance_to(*id, &mates)));
        if !clear {
            return false;
        }
    }
    // Rule 14: no bend within the rectangle clearance of a rectangle
    // edge — the two endpoints are the ports (they live on the edge by
    // rule 1), every interior point is a bend.
    if !path[1..n - 1]
        .iter()
        .all(|p| !obs.rects.iter().any(|r| point_near_rect_edge(*p, r.rect())))
    {
        return false;
    }
    // Rule 16: the path is a **simple** path — it never crosses or
    // touches itself, its own stubs (the first and last segments)
    // included; a T-touch is illegal too. This is the backstop every
    // accepted route passes through (the `route_combo` validation and
    // the centering pass's slide candidates alike), so a slide can
    // never reintroduce a loop.
    path_self_clear(path)
}

/// The polyline with consecutive **collinear** points merged away (a
/// middle point that does not bend is dropped) — the shape the
/// consumers render and hit-test; the geometry is unchanged. Applied to
/// the routed path at the end of [`super::route_all`] (the router itself works
/// on the raw stub/tip/bend shape).
pub(crate) fn merge_collinear(path: Vec<egui::Pos2>) -> Vec<egui::Pos2> {
    let mut out: Vec<egui::Pos2> = Vec::with_capacity(path.len());
    for p in path {
        if out.len() >= 2 {
            let a = out[out.len() - 2];
            let b = out[out.len() - 1];
            let straight = ((b.x - a.x).abs() < EPS && (p.x - b.x).abs() < EPS)
                || ((b.y - a.y).abs() < EPS && (p.y - b.y).abs() < EPS);
            if straight {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}
