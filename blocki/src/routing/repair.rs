//! The bounded deterministic repair of the greedy dynamics
//! ([`repair_pass`]): re-pins pairs of lines in the best fully-routed
//! configuration — the pairs sharing a `(rectangle, edge)` group, then the
//! pairs carrying a rule-15 departure — and re-routes each candidate pinned
//! to its own edges through the unified forward-pass runner ([`run_passes`]
//! at a **zero** swap budget — the conflict handling inert, one plain pass
//! per candidate), within the per-pair-sliced budget ([`REPAIR_BUDGET`],
//! [`REPAIR_BUDGET_DEP_PASS`]).
//! The canonical pipeline description lives in [`super`]'s header.

use eframe::egui;

use super::canonical::{NO_RECT_KEY, RectKey, line_key_cmp, rect_geom_key};
use super::pipeline::{RouteBest, base_order_of, consider};
use super::ports::{PortChoice, PortLayout};
use super::ripup::{RipupCtx, run_passes};
use super::route::{combo_trial_keys, facing_pair};
use super::rule15::rule15_departing_line_pairs;
use super::spacing::{respread_uneven_edges, rule12_holds};
use crate::model::{Line, Rectangle};

/// One repair pair: the two line ids, the count of shared `(rectangle,
/// edge)` endpoints (the sort key — dep pairs join with 0), and the
/// pair's sorted endpoint-rect geometry keys.
type RepairPair = (u32, u32, u32, (RectKey, RectKey), (RectKey, RectKey));

/// The pair's geometry key ((from, to) endpoint rect of each line),
/// sorted within the pair — the (ia, ib) id order can flip under a
/// relabeling, the sorted key cannot (equal keys: either order reads
/// the same).
fn ordered_gk(
    la: &Line,
    lb: &Line,
    line_gk: impl Fn(&Line) -> (RectKey, RectKey),
) -> ((RectKey, RectKey), (RectKey, RectKey)) {
    let (ka, kb) = (line_gk(la), line_gk(lb));
    if line_key_cmp(&ka, &kb) == std::cmp::Ordering::Less {
        (ka, kb)
    } else {
        (kb, ka)
    }
}

/// The repair budget: the maximum number of candidate re-routings the
/// [`repair_pass`] evaluates (a deterministic bound — the repair also
/// stops early on the first fully-routed canonical candidate). The
/// budget is **sliced per pair** (the budget divided among the pairs not
/// yet tried, unused slices carrying over — a pair whose dep-free
/// re-pinning sits deep in its candidate order must not starve the pairs
/// carrying one at the front; a single-pair repair keeps the whole
/// budget). The deepest single-pair success the tests exercise is the
/// squares.svg fixture at candidate 14; the budget leaves it generous
/// headroom while keeping the exhausted scenes (which find nothing at
/// any prefix) cheap.
pub(crate) const REPAIR_BUDGET: usize = 64;

/// The dep-standing second pass's budget ([`repair_pass`] with
/// `dep_only`): it covers the **full re-pinning space of one departing
/// pair** — the 255 non-identity edge-pair combinations in the router's
/// trial-bound order — so a departing pair whose dep-free re-pinning
/// sits deep in the bound order is reached even when it is far behind
/// the greedy choice (the rect-3 sweep's family C: the dep pair's first
/// dep-free candidate sits past rank 64, the [`REPAIR_BUDGET`] slice a
/// shared budget leaves a departing pair among many endpoint-sharing
/// pairs). Only the scenes whose departure **stands** after the first
/// pass pay it; the clean settle and the first-pass successes pay
/// nothing.
pub(crate) const REPAIR_BUDGET_DEP_PASS: usize = 256;

/// The bounded deterministic repair of [`super::route_all`]: the greedy passes
/// and the convergence rounds route each line through its cheapest edge
/// pair, so an imperfect best can stand even when a fully-routed
/// canonical arrangement exists that needs **non-greedy** edge choices
/// (the squares.svg scene: the two lines leaving rect 1's right edge
/// must move to its top edge — or the re-spaced contested groups' rule
/// 15 spacing knocks a line out, and the ban-and-free rounds cannot
/// undo the greedy choice). The repair re-pins **pairs of lines** in the
/// base configuration (the best fully-routed candidate's choices —
/// complete: they cover every line; [`super::route_component_with_report`] may run the
/// repair a second time from the accepted best's **own** choices when a
/// departure stands after the first pass — the dep picture's
/// configuration, see there) — first the pairs **sharing a
/// (rectangle, edge) group** (a shared edge is what over-subscribes the
/// group, so its lines are the ones whose re-pinning can free it), then
/// the pairs **carrying a rule-15 departure** in the accepted best (a
/// departure couples lines that may share no edge in the base — the
/// endpoint enumeration alone cannot re-pin them away) — to every
/// alternative edge pair, and re-routes each candidate pinned to its own
/// edges on a freshly re-spaced board — through the rip-up runner's
/// [`run_passes`] at a **zero** swap budget with every line pinned to
/// the candidate (the conflict handling inert: a pinned line's conflict
/// reads blocker-less, a zero budget never swaps — exactly one plain
/// forward pass per candidate, the shape the old greedy pass had). The first candidate that routes
/// **every** line on canonical ports goes to the acceptance (which then
/// ranks one above any imperfect best). The pairs are tried
/// most-shared-group first (ties by the line ids), the dep pairs after
/// every endpoint-sharing pair (ties by the line ids), the candidates of
/// a pair in the router's own trial-bound order (combined lower bound
/// ascending — closest to the greedy choice first), deterministic, no
/// randomness; the candidate count is capped at [`REPAIR_BUDGET`]
/// ([`REPAIR_BUDGET_DEP_PASS`] in the `dep_only` second pass),
/// **sliced per pair** (the budget divided among the pairs not yet tried,
/// unused slices carrying over — a pair whose dep-free re-pinning sits
/// deep in its candidate order must not starve the pairs carrying one at
/// the front; a single-pair repair keeps the whole budget; no unbounded
/// search).
pub(crate) fn repair_pass(
    squares: &[Rectangle],
    lines: &[Line],
    base: &[PortChoice],
    best: &mut Option<RouteBest>,
    routed_best: &mut Option<RouteBest>,
    frozen: &[(u32, Vec<egui::Pos2>)],
    dep_only: bool,
) {
    // The line pairs sharing a (rectangle, edge) endpoint in `base`,
    // most shared endpoints first. The order after that is the pair's
    // **geometry**: the two lines' endpoint-rect keys, sorted within the
    // pair (symmetric under a line-id relabeling — rule 10), then the
    // line ids (the last resort among true twins). The dep-standing
    // second pass of [`route_component_with_report`] runs with `dep_only` — the
    // endpoint-sharing enumeration is skipped so the departing pairs (the
    // direct lever of a standing departure) are the only pairs, dividing
    // the **dep-pass budget** ([`REPAIR_BUDGET_DEP_PASS`] — the full
    // 255-candidate re-pinning space of one pair): sharing the first
    // pass's budget with many endpoint-sharing pairs shrinks a departing
    // pair's slice to ~budget/(P+1) ≈ 7, below the rank of its dep-free
    // re-pinning (the sweep's families B/C stayed dep this way; C's sits
    // past rank 64 and needs the full space).
    let rect_gk = |id: u32| -> RectKey {
        squares
            .iter()
            .find(|r| r.id == id)
            .map_or(NO_RECT_KEY, rect_geom_key)
    };
    let line_gk = |l: &Line| (rect_gk(l.from), rect_gk(l.to));
    let mut pairs: Vec<RepairPair> = Vec::new();
    if !dep_only {
        for (x, ca) in base.iter().enumerate() {
            for cb in &base[x + 1..] {
                let (Some(la), Some(lb)) = (
                    lines.iter().find(|l| l.id == ca.line_id),
                    lines.iter().find(|l| l.id == cb.line_id),
                ) else {
                    continue;
                };
                let shared = [(la.from, ca.from_edge), (la.to, ca.to_edge)]
                    .iter()
                    .filter(|e| [(lb.from, cb.from_edge), (lb.to, cb.to_edge)].contains(e))
                    .count() as u32;
                if shared > 0 {
                    let (ia, ib) = (ca.line_id.min(cb.line_id), ca.line_id.max(cb.line_id));
                    // The pair's geometry key, sorted within the pair (see
                    // `ordered_gk`):
                    let (g1, g2) = ordered_gk(la, lb, line_gk);
                    pairs.push((ia, ib, shared, g1, g2));
                }
            }
        }
    }
    // The rule-15 **dep pairs** (the reachability extension): a departure
    // couples the bends of two lines that may share **no** (rectangle,
    // edge) in the base — the saved scene's twins 1/8 couple on rect 3's
    // bends while standing on different edges of it — so the
    // endpoint-sharing enumeration alone cannot re-pin them away (the
    // repair fires on the departure, finds no pair to re-pin, and the
    // departure stands). The accepted best's departing line pairs
    // ([`rule15_departing_line_pairs`]) join the set with shared = 0:
    // they sort after **every** endpoint-sharing pair, so the scenes the
    // endpoint enumeration already fixes keep their exact candidate order
    // and early exit — the shared budget only reaches the dep pairs when
    // the departures stand.
    let dep_pairs: Vec<(u32, u32)> = best
        .as_ref()
        .filter(|b| b.splits > 0)
        .map(|b| rule15_departing_line_pairs(&b.routes, squares))
        .unwrap_or_default();
    for (ia, ib) in dep_pairs {
        if pairs.iter().any(|p| (p.0, p.1) == (ia, ib)) {
            continue; // already enumerated (endpoint-sharing)
        }
        let (Some(la), Some(lb)) = (
            lines.iter().find(|l| l.id == ia),
            lines.iter().find(|l| l.id == ib),
        ) else {
            continue;
        };
        let (g1, g2) = ordered_gk(la, lb, line_gk);
        pairs.push((ia, ib, 0, g1, g2));
    }
    pairs.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then(line_key_cmp(&a.3, &b.3))
            .then(line_key_cmp(&a.4, &b.4))
            .then(a.0.cmp(&b.0))
            .then(a.1.cmp(&b.1))
    });
    // A line's 16 edge pairs keyed by the router's own trial bound (the
    // tips' L1 distance + stubs, facing pairs first among equal bounds —
    // see [`route_line`]), indexed by the combo index.
    let init_layout = PortLayout::new(squares, lines);
    let trial_keys = |line: &Line| -> Vec<(f32, usize, usize)> {
        let facing = squares
            .iter()
            .find(|s| s.id == line.from)
            .zip(squares.iter().find(|s| s.id == line.to))
            .map(|(f, t)| facing_pair(f, t));
        match init_layout.ports_of(line.id) {
            Some(ports) => combo_trial_keys(ports, facing),
            None => (0..16).map(|ci| (f32::MAX, 1usize, ci)).collect(),
        }
    };
    let mut budget = if dep_only {
        REPAIR_BUDGET_DEP_PASS
    } else {
        REPAIR_BUDGET
    };
    for (pi, &(ia, ib, _, _, _)) in pairs.iter().enumerate() {
        if budget == 0 {
            return;
        }
        // The pair's **slice** of the budget: the budget divided among
        // the pairs not yet tried (at least one), the unused remainder
        // carrying over to the later pairs — the last pair gets all of
        // it. A pair whose dep-free arrangement sits deep in its
        // candidate order must not starve the pairs whose dep-free
        // arrangement sits at the front (the saved scene: pair (5,8)'s
        // first dep-free re-pinning is candidate 77 while pairs (4,8)
        // and (4,5) carry one at candidate 1 — the unsliced first pair
        // burned the whole budget and the departure stood). A
        // **single-pair** repair keeps the whole budget exactly as
        // before (the squares.svg scene's candidate-14 escape).
        let slice = (budget / (pairs.len() - pi)).max(1);
        let mut used = 0usize;
        let (Some(ba), Some(bb)) = (
            base.iter().find(|c| c.line_id == ia),
            base.iter().find(|c| c.line_id == ib),
        ) else {
            continue;
        };
        let (Some(la), Some(lb)) = (
            lines.iter().find(|l| l.id == ia),
            lines.iter().find(|l| l.id == ib),
        ) else {
            continue;
        };
        let keys_a = trial_keys(la);
        let keys_b = trial_keys(lb);
        // The pair's candidates: the 255 non-identity edge-pair
        // combinations in ascending combined trial bound (the two lines'
        // bounds summed, facing ranks summed, then the combo indices) —
        // the repair tries the re-pinnings closest to the greedy choice
        // first, so the early exit lands on a short route.
        let mut cands: Vec<(f32, usize, usize, usize)> = Vec::with_capacity(255);
        for (pa, ka) in keys_a.iter().enumerate() {
            for (pb, kb) in keys_b.iter().enumerate() {
                if pa / 4 == ba.from_edge
                    && pa % 4 == ba.to_edge
                    && pb / 4 == bb.from_edge
                    && pb % 4 == bb.to_edge
                {
                    continue; // the base configuration itself
                }
                cands.push((ka.0 + kb.0, ka.1 + kb.1, pa, pb));
            }
        }
        cands.sort_by(|x, y| {
            x.0
                .total_cmp(&y.0)
                .then(x.1.cmp(&y.1))
                .then(x.2.cmp(&y.2))
                .then(x.3.cmp(&y.3))
        });
        for &(_, _, pa, pb) in &cands {
            if used == slice || budget == 0 {
                break;
            }
            budget -= 1;
            used += 1;
            // The candidate: `base` with the two lines re-pinned.
            let assignment: Vec<PortChoice> = base
                .iter()
                .map(|c| {
                    if c.line_id == ia {
                        PortChoice {
                            line_id: ia,
                            from_edge: pa / 4,
                            to_edge: pa % 4,
                        }
                    } else if c.line_id == ib {
                        PortChoice {
                            line_id: ib,
                            from_edge: pb / 4,
                            to_edge: pb % 4,
                        }
                    } else {
                        *c
                    }
                })
                .collect();
            let mut layout = PortLayout::new(squares, lines);
            respread_uneven_edges(&mut layout, squares, lines, &assignment);
            // The candidate runs through the **unified forward-pass
            // runner** ([`run_passes`]) at a **zero** swap budget with
            // every line pinned to the candidate's assignment: the
            // conflict handling is inert — a pinned line's conflict
            // reads blocker-less (no probe) and the swap branch is
            // gated on the budget — so the run is exactly one plain
            // forward pass over the base order: one `route_line` per
            // line against the accumulated obstacles, one counted pass
            // (the shape the old greedy pass loop had).
            let order = base_order_of(&layout, squares, lines);
            let mut ctx = RipupCtx {
                squares,
                lines,
                frozen,
                budget: 0,
                swaps: 0,
                best: None,
                routed_best: None,
                swapped_pairs: Vec::new(),
            };
            let (run_order, routed, pass_choices, _canonical) =
                run_passes(&layout, &mut ctx, &order, Some(&assignment), &[]);
            // The runner assembles the choices in the **input** order of
            // the lines; the candidate vector the acceptance (and the
            // report) has always received is in **routing** order —
            // restore it (a zero budget never swaps, so `run_order` is
            // `order` itself).
            let rchoices: Vec<PortChoice> = run_order
                .iter()
                .filter_map(|id| pass_choices.iter().find(|c| c.line_id == *id).copied())
                .collect();
            if routed.iter().all(|r| r.path.is_some())
                && rule12_holds(&layout, squares, lines, &rchoices)
            {
                // The candidate goes to the acceptance, and the repair
                // stops as soon as the accepted best is **dep-free**. For
                // an imperfect best the first fully-routed canonical
                // candidate always improves — the acceptance ranks one
                // above any imperfect one — so a dep-free canonical
                // candidate ends the search exactly as before (the repair
                // settles on the closest-to-greedy dep-free arrangement).
                // The dep-aware extension: a candidate that improves the
                // best but leaves departures standing (the accepted best
                // still has rule-15 departures) does **not** end the
                // search — the repair keeps trying re-pinnings within the
                // budget until the accepted best is dep-free or the budget
                // ends. The dep families need this: the first improving
                // re-pinning in bound order reduces the departures but may
                // still leave one behind, with the dep-free arrangement
                // further along the candidate order. A best that is
                // already dep-free only improves on length, so it stops at
                // the first shorter canonical candidate exactly as before
                // — the squares.svg scene's line 8 escapes its left-side
                // wall-loop this way.
                if consider(best, routed_best, &routed, &rchoices, true, squares)
                    && best.as_ref().is_some_and(|b| b.splits == 0)
                {
                    return;
                }
            }
        }
    }
}
