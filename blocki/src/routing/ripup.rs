//! The rip-up-and-reroute loop of the routing pipeline: the
//! undo-and-swap recovery of a component whose greedy base order walls a
//! line in ([`route_component_ripup`] — the component router
//! [`super::route_component`] delegates to).
//!
//! The run has **three phases**:
//!
//! 1. The **free phase** ([`run_passes`]): the loop routes the
//!    component's lines one by one in the canonical geometry order
//!    ([`base_order`] — shortest center-to-center distance first, then
//!    the endpoint-rect geometry keys, then the line id — the same order
//!    [`super::route_pass`] uses), building the rule-15 bend table
//!    incrementally. A line is a **conflict** when it comes back
//!    unroutable (every combo sealed) or routes with rule-15 splits > 0
//!    (a bundle departure — [`super::rule15_splits_of`] on the chosen
//!    route, read off the same obstacle set the router used). For a
//!    conflict the blocker is identified within the bounded probe budget
//!    ([`super::BLOCKER_PROBE_CAP`] candidates, in the ranked order of
//!    [`super::unroutable_blockers`] / [`super::departing_partners`]):
//!    the first candidate whose temporary removal lets the line route (0
//!    splits for a departure) is **THE blocker** R. The undo-and-swap
//!    rip-up then drops R and every line routed after it, swaps R and
//!    the conflict line L in the order, and resumes routing forward from
//!    R's old position — new conflicts apply the same mechanism
//!    recursively. A line that comes back unroutable (or departing)
//!    **pinned** (the convergence rounds' pin, below) reads
//!    **blocker-less** — no probe, no swap: the pin, not the learned
//!    order, caused the conflict, and reordering cannot unseal its port;
//!    the pinned rounds' ban mechanism is its recovery (the simplest
//!    deterministic rule — swapping a pinned line only burns budget on
//!    a port the pin fixes).
//!
//! 2. The **canonicalization phase** ([`route_component_ripup_with_report`]):
//!    when the accepted best is non-canonical — or carries a rule-15
//!    departure — a bounded convergence
//!    dynamics — the old pipeline's pass loop + convergence rounds
//!    adapted to this runner. While the best is non-canonical or
//!    dep-carrying and fewer
//!    than [`MAX_CANON_ROUNDS`] rounds ran: re-space the connected ports
//!    of the **last completed free pass** on a working layout clone
//!    ([`super::respread_uneven_edges`]) and re-run the **free phase**
//!    from the learned order (the canonicalization phase never recurses
//!    into itself — it only ever re-runs the free phase). The seed is
//!    the last pass's choice vector, never the acceptance's best — the
//!    old pass loop's board evolves along the free trajectory, and a
//!    pass that does not improve the best still moves the board (a
//!    stale-best seed re-runs the identical round and trips the cycle
//!    detector — see the phase's code comment for the scene family that
//!    proved it). The choice
//!    vectors the free re-runs respread from go into a `seen` list; when
//!    one repeats (the free dynamics cycle without a fixed point, the
//!    flip-flop the old pipeline's cycle detection caught), the
//!    **pinned rounds** of [`canonicalize_pinned`] take over: up to
//!    [`MAX_CONVERGENCE_ROUNDS`] rounds alternating pinned (every line
//!    pinned to the canonical edge pair its group respread to —
//!    [`route_line`]'s pin parameter, threaded through the free phase's
//!    runner; a pinned line that cannot use its pinned edges comes back
//!    unroutable) and free (the knocked-out lines re-join on the
//!    re-spaced board, their own failed (line, rectangle, edge) triples
//!    banned for them alone — [`route_line`]'s banned parameter), every
//!    round feeding the same acceptance and stopping at the first
//!    **canonical** round output (the old pipeline's rule — a
//!    canonical round that still carries a departure stops the rounds
//!    too: continuing lets the later pinned dynamics displace the
//!    dep-carrying picture the acceptance then demotes below a longer
//!    dep-free one, and the clean settle blocks the dep-removal repair
//!    that would re-pin the departing pair away — the dense scene's
//!    line 6). What still stands goes to the dep-removal repair tail.
//!    When the loop ends
//!    **without** any repeat and
//!    the best is still non-canonical, the pinned rounds run as an
//!    epilogue anyway (the old pipeline's epilogue: the free dynamics
//!    wandered, and the pinned dynamics still get their chance). A
//!    canonical, dep-free best pays nothing — the clean settle skips
//!    the phase.
//!
//! 3. The **dep-removal repair** (the tail of
//!    [`route_component_ripup_with_report`]): when the dynamics settle
//!    and the accepted best still struggles — dashed lines, a
//!    non-canonical picture or a standing rule-15 departure (`splits >
//!    0`) — the old pipeline's bounded repair ([`super::repair_pass`],
//!    used **as-is**) runs on the best **fully-routed** candidate's
//!    choices (the `routed_best` the acceptance tracks): first the
//!    ordinary pass (dep-aware, [`super::REPAIR_BUDGET`]-capped), then —
//!    when a departure **still** stands and the best is fully routed —
//!    the dep-standing second pass from the dep picture's **own**
//!    choices ([`super::REPAIR_BUDGET_DEP_PASS`], `dep_only`). Every
//!    repair candidate feeds the same acceptance ([`super::consider`]),
//!    so the acceptance ranking is unchanged; a canonical, dep-free
//!    best pays nothing (the clean-settle cost property).
//!
//! Every completed forward pass (the initial greedy pass, each
//! swap-resume that runs to the end, and every canonicalization re-run)
//! feeds the existing acceptance ([`super::consider`]) — canonical
//! spacing first, then fewest dashed, then fewest departures, then total
//! length — and the best candidate seen stands when the swap cap
//! ([`ripup_cap`]) ends the loop. The whole run is a pure, deterministic
//! function of its inputs: no randomness, no wall-clock, no history,
//! every tie-break a total order (geometry first, line id the
//! last-resort twin tie-break — rule 10).

// Every item is wired into the production pipeline (the rip-up loop is
// the component router — see [`super::route_component`], and the
// report's `order` is cached with the routes); the test-only reads left
// are [`route_component_ripup`] (the driver takes the report variant
// directly) and the remaining `RipupReport` bookkeeping fields, which
// carry their own documented allows below.

use eframe::egui;

use super::RoutedLine;
use super::conflict::{BLOCKER_PROBE_CAP, departing_partners, unroutable_blockers};
use super::obstacles::Obstacles;
use super::pipeline::{RouteBest, base_order_of, consider};
use super::ports::{PortChoice, PortLayout};
use super::repair::repair_pass;
use super::route::route_line;
use super::rule15::{Rule15Bend, rule15_bends_of, rule15_splits_of};
use super::spacing::{respread_uneven_edges, rule12_holds};
use crate::model::{Line, Rectangle};

/// The swap budget: [`RIPUPS_PER_LINE`] swap events per line of the
/// component (the anti-brute-force cap of the rip-up loop — a component
/// of `n` lines may perform at most this many undo-and-swap events per
/// run, canonicalization re-runs included; the floor 4 keeps a small
/// component's budget from starving). Deterministic, no history.
pub(crate) const RIPUPS_PER_LINE: usize = 4;

/// The swap cap of [`route_component_ripup`]: `4 * lines.len()` swap
/// events (floor 4). When the cap ends the loop, the best candidate the
/// acceptance ([`super::consider`]) has seen stands.
pub(crate) fn ripup_cap(lines: &[Line]) -> usize {
    (RIPUPS_PER_LINE * lines.len()).max(4)
}

/// The maximum number of canonicalization rounds of the fixed-point
/// loop in [`route_component_ripup_with_report`]: each round re-spaces
/// the accepted best's connected ports and re-runs the free phase — the
/// rip-up runner's answer to the old pipeline's `MAX_ROUTING_PASSES`
/// pass loop. A scene whose re-spacing keeps flip-flopping the edge
/// choices is caught earlier by the cycle detection on the choice
/// vectors (the pinned rounds of [`canonicalize_pinned`] take over);
/// this cap is the deterministic backstop for a round sequence that
/// never repeats within the budget.
pub(crate) const MAX_CANON_ROUNDS: usize = 6;

/// The maximum number of pinned convergence rounds of
/// [`canonicalize_pinned`] — the rip-up runner's port of the old
/// pipeline's `CONVERGENCE_ROUNDS`: alternating pinned/free
/// rounds pinned to the respread groups, the knocked-out lines' tried
/// (line, rectangle, edge) triples banned for them alone, stopping at
/// the first clean round output (canonical and dep-free). Deterministic
/// budget for a scene whose canonical routing keeps knocking lines out.
pub(crate) const MAX_CONVERGENCE_ROUNDS: usize = 6;

/// The report of [`route_component_ripup_with_report`]: the result, the
/// routable lines' chosen port edges (the accepted best's choices — the
/// rule-12 reads), the **learned order** the loop converged on (the base
/// order when no swap ran — production-read: the component cache carries
/// it next to the routes), the swap events the whole run spent, the
/// canonicalization rounds and the repair passes the run spent (the
/// bounded-round assertions' reads).
#[derive(Debug)]
pub(crate) struct RipupReport {
    /// The routed results, in the input order of `lines`.
    pub(crate) routes: Vec<RoutedLine>,
    /// The routable lines' chosen port edges of the accepted best (the
    /// grouping input of the rule-12 reads — complete when nothing is
    /// dashed). Read by the unit tests only — the production consumer
    /// ([`route_component_ripup`]) takes the routes alone.
    #[allow(dead_code)]
    pub(crate) choices: Vec<PortChoice>,
    /// The routing order the loop converged on (line ids) — the
    /// component cache carries it next to the routes (its entry stores
    /// it as metadata), so the production driver
    /// ([`super::pipeline::route_all_impl`]) reads it; the unit tests
    /// read it directly too.
    pub(crate) order: Vec<u32>,
    /// The undo-and-swap events of the whole run. Read by the unit tests
    /// only — the production consumer takes the routes alone.
    #[allow(dead_code)]
    pub(crate) swaps: usize,
    /// The free canonicalization rounds (the fixed-point loop's
    /// respread + free re-runs) of the whole run — ≤ [`MAX_CANON_ROUNDS`].
    /// Read by the unit tests only — the production consumer takes the
    /// routes alone.
    #[allow(dead_code)]
    pub(crate) canon_rounds: usize,
    /// The pinned convergence rounds of the whole run — ≤
    /// [`MAX_CONVERGENCE_ROUNDS`]. Read by the unit tests only — the
    /// production consumer takes the routes alone.
    #[allow(dead_code)]
    pub(crate) pinned_rounds: usize,
    /// The bounded repair passes the run spent (0..=2): the ordinary
    /// first pass ([`super::repair_pass`] on the best fully-routed
    /// candidate's choices) and — when a departure still stands after
    /// it and the best is fully routed — the dep-standing second pass
    /// (`dep_only`). A canonical, dep-free settle fires none. Read by the
    /// unit tests only — the production consumer takes the routes alone.
    #[allow(dead_code)]
    pub(crate) repairs: usize,
}

/// One routed line of the loop's working state: the merged path, the
/// chosen port edges and nothing else — the rule-15 bend table is
/// rebuilt from the prefix's paths per route (the paths are the truth;
/// the table is a derived read, [`rule15_bends_of`]).
#[derive(Clone)]
struct Entry {
    /// The line's id.
    id: u32,
    /// The routed polyline.
    path: Vec<egui::Pos2>,
    /// The port edges the route landed on.
    choice: PortChoice,
}

/// The rip-up-and-reroute routing of one line-connected component,
/// paralleling [`super::route_component`]'s contract: `squares` are the
/// quantized scene rects and `lines` the component's lines in their
/// canonical orientation (the caller quantizes and canonicalizes, like
/// [`super::route_component`]'s caller does), `frozen` the final routes
/// of the components routed before. Returns the results **in the input
/// order** of `lines`. Read by the unit tests only — the production
/// component router ([`super::route_component`]) takes the report
/// variant directly, so this routes-only wrapper carries the allow
/// below.
#[allow(dead_code)]
pub(crate) fn route_component_ripup(
    squares: &[Rectangle],
    lines: &[Line],
    frozen: &[(u32, Vec<egui::Pos2>)],
) -> Vec<RoutedLine> {
    route_component_ripup_with_report(squares, lines, frozen).routes
}

/// [`route_component_ripup`] with the report ([`RipupReport`]): the
/// learned order (the component cache carries it next to the routes —
/// the production driver's read), the swap count and the
/// canonicalization-round counts the tests assert on.
pub(crate) fn route_component_ripup_with_report(
    squares: &[Rectangle],
    lines: &[Line],
    frozen: &[(u32, Vec<egui::Pos2>)],
) -> RipupReport {
    let layout = PortLayout::new(squares, lines);
    let mut best: Option<RouteBest> = None;
    // The best **fully-routed** candidate seen (ranked by length alone —
    // the acceptance's `routed_best` semantics): the repair stage's base,
    // its edge choices covering every line even when `best` dashed some.
    let mut routed_best: Option<RouteBest> = None;
    let mut budget = ripup_cap(lines);
    let mut swaps = 0usize;
    // The swap-pair memory of the whole run (see [`probe_blocker`]).
    let mut swapped_pairs: Vec<(u32, u32)> = Vec::new();
    // The free phase: the initial greedy pass in the base order; its
    // result feeds the acceptance like every other candidate.
    let base = base_order(&layout, squares, lines);
    let (mut order, used, first_choices, _canonical) = run_passes(
        &layout, squares, lines, frozen, &base,
        &mut budget, &mut best, &mut routed_best, &mut swapped_pairs, None, &[],
    );
    swaps += used;
    // The canonicalization phase: the bounded convergence dynamics for
    // a non-canonical best (see the module docs) — the fixed-point loop
    // over respread + free re-runs, the pinned rounds on a repeating
    // choice vector, the pinned rounds as the epilogue when the loop
    // ends without any repeat. A canonical best pays nothing.
    //
    // [`PortLayout`] is built once per run; the phase respreads a
    // working **clone** (the base layout stays pristine) — the same
    // layout the old pipeline's pass loop mutates in place.
    //
    // The dynamics seed — the respread source, the cycle-detection key
    // and the pinned-rounds' pin — is the **last completed free pass's**
    // choice vector, never the acceptance's best: the old pass loop
    // respreads from each pass's own output and the board evolves along
    // the free trajectory, and a pass that does not improve the best
    // (same rank, longer) still moves the board to its next state.
    // Respreading from a stale best re-runs the identical round, trips
    // the cycle detector on the stale key and abandons the trajectory —
    // the sweep-sample (-13,-20)…(-13,-16) family's missed canonical
    // fixed point (line 4's respread-to-midpoint port sits inside the
    // other rect's clearance zone; the free pass's own escape route is
    // the canonical fixed point the old pass loop walks to and this
    // phase used to never seed).
    let mut last_choices = first_choices;
    let mut work = layout.clone();
    // The choice vectors seen so far — the cycle detection, the old
    // pipeline's `seen` list adapted to this runner.
    let mut seen: Vec<Vec<(u32, usize, usize)>> = Vec::new();
    let mut canon_rounds = 0usize;
    let mut pinned_rounds = 0usize;
    for _ in 0..MAX_CANON_ROUNDS {
        let Some(b) = best.as_ref() else {
            break; // unreachable: run_passes always considers one candidate
        };
        if b.canonical && b.splits == 0 {
            // The clean settle — canonical and dep-free: the phase pays
            // nothing (and so does the repair tail below — the old
            // pipeline's trigger philosophy). A canonical best that
            // still carries a departure keeps the rounds running (the
            // acceptance's dep rank then prefers a dep-free picture
            // whenever one surfaces — whatever survives the rounds goes
            // to the dep-removal repair tail).
            break;
        }
        let key = choice_key(&last_choices);
        if seen.contains(&key) {
            // The free dynamics repeat a choice vector (no fixed
            // point — the flip-flop): the pinned rounds take over,
            // pinned from the repeating vector.
            let pinned_from = last_choices.clone();
            pinned_rounds = canonicalize_pinned(
                &mut work, squares, lines, frozen, &mut order, &mut swaps,
                &mut budget, &mut best, &mut routed_best, &mut swapped_pairs,
                &pinned_from,
            );
            break;
        }
        seen.push(key);
        canon_rounds += 1;
        respread_uneven_edges(&mut work, squares, lines, &last_choices);
        let (o, used, choices, _canonical) = run_passes(
            &work, squares, lines, frozen, &order,
            &mut budget, &mut best, &mut routed_best, &mut swapped_pairs, None, &[],
        );
        order = o;
        swaps += used;
        last_choices = choices;
    }
    // The epilogue (the old pipeline's convergence-rounds epilogue):
    // the loop can end without ever repeating a choice vector — the
    // free dynamics **wandered** (or settled on a non-canonical fixed
    // point) — and the best is not canonical: the pinned dynamics still
    // get their chance to surface the canonical arrangement the
    // acceptance prefers, pinned from the last pass's choices (the old
    // pipeline's `last_choices` seed).
    if pinned_rounds == 0
        && !best
            .as_ref()
            .is_some_and(|b| b.canonical && b.splits == 0)
    {
        pinned_rounds = canonicalize_pinned(
            &mut work, squares, lines, frozen, &mut order, &mut swaps,
            &mut budget, &mut best, &mut routed_best, &mut swapped_pairs,
            &last_choices,
        );
    }
    // The dep-removal repair (the tail of the canonicalization phase —
    // the old [`super::route_component`]'s repair, reused **as-is**):
    // the greedy dynamics and the convergence rounds can settle on a
    // picture that still struggles — dashed lines, a non-canonical
    // spacing or a standing rule-15 departure — with a fully-routed
    // canonical dep-free arrangement sitting behind a non-greedy
    // re-pinning none of them reaches. The old pipeline's trigger
    // philosophy: the repair fires only when the dynamics **struggled**
    // (the best is imperfect — this runner's pinned rounds have no
    // `banned_any` signal of their own; the struggle they signal is the
    // imperfect best itself), never on a clean canonical dep-free
    // settle (the clean-settle cost property).
    //
    // The base: the best **fully-routed** candidate's choices (the
    // acceptance's `routed_best` — cloned so the borrow ends before the
    // repair takes it mutably). The first pass is the ordinary dep-aware
    // [`repair_pass`] (`REPAIR_BUDGET`, sliced per pair); when a
    // departure **still** stands after it and the best is fully routed,
    // the old second pass re-runs from the dep picture's **own**
    // choices — the configuration the dep lives in, since the first
    // pass re-pins from the length-ranked fully-routed candidate, which
    // can be a *different* configuration whose re-pinnings of the
    // departing pair reach no dep-free candidate at all — with
    // `dep_only` on its own budget ([`super::REPAIR_BUDGET_DEP_PASS`]).
    // Every candidate the repair evaluates feeds the same acceptance
    // ([`super::consider`]), so the acceptance ranking is unchanged.
    let mut repairs = 0usize;
    let needs_repair = best
        .as_ref()
        .is_some_and(|b| b.unroutable > 0 || !b.canonical || b.splits > 0);
    if needs_repair {
        if let Some(base) = routed_best.as_ref().map(|rb| rb.choices.clone()) {
            repair_pass(squares, lines, &base, &mut best, &mut routed_best, frozen, false);
            repairs += 1;
        }
        let dep_base = best
            .as_ref()
            .filter(|b| b.unroutable == 0 && b.splits > 0)
            .map(|b| b.choices.clone());
        if let Some(base) = dep_base {
            repair_pass(squares, lines, &base, &mut best, &mut routed_best, frozen, true);
            repairs += 1;
        }
    }
    let best = best.expect("run_passes ran at least once");
    RipupReport {
        routes: best.routes,
        choices: best.choices,
        order,
        swaps,
        canon_rounds,
        pinned_rounds,
        repairs,
    }
}

/// The cycle-detection key of a choice vector: one
/// `(line, from-edge, to-edge)` tuple per routable line — the old
/// pipeline's `seen`-list key.
fn choice_key(choices: &[PortChoice]) -> Vec<(u32, usize, usize)> {
    choices
        .iter()
        .map(|c| (c.line_id, c.from_edge, c.to_edge))
        .collect()
}

/// The pinned convergence rounds of [`route_component_ripup_with_report`]
/// — the old pipeline's `convergence_rounds` mechanism ported
/// to this runner: canonicalise the current groups and re-run the free
/// phase **pinned** to them. A pinned line whose canonical port is
/// blocked comes back unroutable (its pin admits no other edge pair) and
/// shrinks its group, so the rounds repeat — alternating pinned and
/// free (the free rounds let the knocked-out lines re-join on the
/// re-spaced board), the knocked-out lines' tried (line, rectangle,
/// edge) triples banned **for those lines only** (the contested edges
/// stay open to the others) — bounded and deterministic. Every round's
/// output feeds the acceptance; the rounds stop at the first **canonical**
/// round output (rule 12 achieved — the old pipeline's rule; a canonical
/// round that still carries a departure stops them too, the standing
/// departure going to the dep-removal repair tail — see the break's
/// comment for why the dep-aware continuation loses).
/// The conflict handling of the pinned
/// rounds is the free phase's own — a pinned line's conflict reads
/// blocker-less (no probe, no swap; see [`run_passes`]), an unpinned
/// line's resolves with the undo-and-swap as usual. Returns the rounds
/// spent.
#[allow(clippy::too_many_arguments)]
fn canonicalize_pinned(
    work: &mut PortLayout,
    squares: &[Rectangle],
    lines: &[Line],
    frozen: &[(u32, Vec<egui::Pos2>)],
    order: &mut Vec<u32>,
    swaps: &mut usize,
    budget: &mut usize,
    best: &mut Option<RouteBest>,
    routed_best: &mut Option<RouteBest>,
    swapped_pairs: &mut Vec<(u32, u32)>,
    first_choices: &[PortChoice],
) -> usize {
    let mut pinned_choices = first_choices.to_vec();
    // The (line, rectangle, edge) triples a knocked-out line may not
    // exit from any more: the canonical placement of the pair it tried
    // is what knocked it out, so the free rounds send it somewhere
    // else instead of letting it re-join the same contested edge and
    // undo the exclusion. Scoped to the knocked-out line (the old
    // pipeline's scoping — the global ban is what used to dash lines
    // 3 and 6 of the squares.svg scene).
    let mut banned: Vec<(u32, u32, usize)> = Vec::new();
    let mut rounds = 0usize;
    for round in 0..MAX_CONVERGENCE_ROUNDS {
        rounds += 1;
        respread_uneven_edges(work, squares, lines, &pinned_choices);
        // Alternate pinned and free rounds: the pinned round holds the
        // groups on their canonical ports; a free round lets the lines
        // a pinned round knocked out re-join on the re-spaced board —
        // the free round's re-spacing then canonicalises the re-joined
        // groups for the next pinned round.
        let pins = (round % 2 == 0).then_some(pinned_choices.as_slice());
        let (o, used, choices, canonical) = run_passes(
            work, squares, lines, frozen, order,
            budget, best, routed_best, swapped_pairs, pins, &banned,
        );
        *order = o;
        *swaps += used;
        if canonical {
            // Rule 12 achieved: this round's output holds the canonical
            // spacing — stop the rounds (a later round would only re-run
            // the same dynamics). A canonical round that still carries a
            // departure stops them too — the old pipeline's rule, and
            // the dep-aware continuation measurably loses: continuing
            // past a canonical dep-carrying round lets the later pinned
            // dynamics **displace** it (the acceptance's dep rank
            // demotes the dep-carrying picture below whatever dep-free
            // picture a later round surfaces — the dense scene's line 6
            // at 54.36 dep-carrying picture loses to the dep-free one
            // with line 6 at 81.20), and the clean settle the rounds
            // end on then blocks the dep-removal repair tail that would
            // have re-pinned the departing pair away. Stopping here
            // hands the standing departure to that repair, exactly as
            // the old pipeline does.
            break;
        }
        if pins.is_some() {
            // Ban the knocked-out lines' tried edge pairs — for those
            // lines only (a line of the pin set with no choice in the
            // round's output came back unroutable: its pinned placement
            // was sealed).
            for c in &pinned_choices {
                if choices.iter().any(|r| r.line_id == c.line_id) {
                    continue;
                }
                if let Some(l) = lines.iter().find(|l| l.id == c.line_id) {
                    banned.push((c.line_id, l.from, c.from_edge));
                    banned.push((c.line_id, l.to, c.to_edge));
                }
            }
        }
        pinned_choices = choices;
    }
    rounds
}

/// The base routing order: the canonical geometry order
/// [`super::route_pass`] uses — shortest center-to-center distance
/// first, then the lines' endpoint-rect geometry keys (the
/// relabeling-invariant discriminator, rule 10), then the line id (the
/// deterministic priority, and the last-resort twin tie-break). Lines
/// without ports (a missing endpoint rectangle — the same contract
/// [`super::route_pass`] filters on) stay out; [`assemble`] dashes them.
/// The order itself lives in [`base_order_of`] — the one copy the
/// rip-up free phase and [`super::route_pass`] share.
fn base_order(layout: &PortLayout, squares: &[Rectangle], lines: &[Line]) -> Vec<u32> {
    base_order_of(layout, squares, lines)
}

/// The forward-pass runner — the **free phase** of the run: routes
/// `order`'s lines from `from` on, resolving conflicts with the
/// undo-and-swap rip-up until a pass runs to the end — every completed
/// pass feeds the acceptance ([`super::consider`]) exactly like
/// [`super::route_pass`]'s outputs do in [`super::route_component`], and
/// each completion is one counted forward pass ([`super::stats::note_pass`]).
/// Returns the (possibly swapped) order, the swap events this call
/// spent, the completed pass's choice vector and whether that vector's
/// spacing holds rule 12 (the canonicalization phase's cycle detection
/// and stop-at-clean-settle read them).
///
/// The conflict handling, per [`route_component_ripup`]'s contract:
///
/// - a line that comes back **unroutable** probes
///   [`super::unroutable_blockers`]'s ranked candidates; a line that
///   routes with **splits > 0** probes
///   [`super::departing_partners`]'s ranked partners. At most
///   [`super::BLOCKER_PROBE_CAP`] candidates are probed (frozen ids and
///   unknown ids — not this component's routed lines — cannot be ripped
///   up and are skipped): the candidate is temporarily removed from the
///   routed-obstacle list and the rule-15 table and the line re-routes
///   against the probe set — `Some` settles an unroutable line, a 0-split
///   probe route settles a departure. The first success is THE blocker.
/// - the **undo-and-swap**: R and every line routed after R's position
///   are dropped (their entries truncate), R and the conflict line L
///   swap places in the order, and routing resumes forward from R's old
///   position — the new conflicts apply this mechanism recursively.
/// - no candidate succeeds (or the [`ripup_cap`] budget is spent): the
///   line stays unroutable (rule 11 dashed — it is no obstacle) or keeps
///   its departing route, and the pass continues.
///
/// The convergence pins (`pins` — the pinned rounds of
/// [`canonicalize_pinned`]) and the per-line banned triples (`banned` —
/// the knocked-out lines' exclusions) thread through every `route_line`
/// call of the run (the conflict read and the probes alike), exactly
/// like [`super::route_pass`]'s `pins`/`banned` parameters. **The
/// pin/swap interaction rule** (the simplest deterministic one): a
/// **pinned** line's conflict — unroutable (its pinned edge pair sealed)
/// or departing — reads **blocker-less**: no probe runs for it and no
/// swap is spent on it. The pin, not the learned order, caused that
/// conflict, so reordering cannot fix it; the pinned rounds' ban
/// mechanism (the knocked-out line's tried triples banned for it alone,
/// the next free round re-joining it elsewhere) is its recovery. An
/// **unpinned** line's conflict resolves with the undo-and-swap as
/// usual — its blocker may be a pinned line (the probe removes the
/// pinned line's route temporarily; a swap only moves it in the order,
/// and its re-route still honors its pin — a swap never moves a pinned
/// line off its pinned edge pair).
#[allow(clippy::too_many_arguments)]
fn run_passes(
    layout: &PortLayout,
    squares: &[Rectangle],
    lines: &[Line],
    frozen: &[(u32, Vec<egui::Pos2>)],
    order0: &[u32],
    budget: &mut usize,
    best: &mut Option<RouteBest>,
    routed_best: &mut Option<RouteBest>,
    swapped_pairs: &mut Vec<(u32, u32)>,
    pins: Option<&[PortChoice]>,
    banned: &[(u32, u32, usize)],
) -> (Vec<u32>, usize, Vec<PortChoice>, bool) {
    let mut order = order0.to_vec();
    let n = order.len();
    // The routed state per order position: `None` = not routed (yet, or
    // undone by a rip-up).
    let mut entry: Vec<Option<Entry>> = vec![None; n];
    let mut from = 0usize;
    let mut swaps = 0usize;
    // The prefix's obstacle set and rule-15 bend table, carried
    // **incrementally** across the pass (the shape [`super::route_pass`]
    // uses) instead of rebuilt per line: the frozen routes first, then
    // each routed line's push as it routes. `snap[i]` records the state
    // at the START of position `i` — the undo-and-swap's truncate target
    // (the prefix of positions `0..j`, exactly what a fresh
    // [`prefix_state`] rebuild of the cleared `entry` would give).
    let mut routed_obs = frozen.to_vec();
    let mut bends: Vec<Rule15Bend> = Vec::new();
    let mut snap: Vec<(usize, usize)> = vec![(0, 0); n];
    'passes: loop {
        let mut i = from;
        while i < n {
            let id = order[i];
            let line = lines
                .iter()
                .find(|l| l.id == id)
                .expect("the order is built from the lines");
            // Safety: the base order filters the lines without ports and
            // the swap only permutes ids.
            let ports = layout
                .ports_of(id)
                .expect("the order holds only the lines with ports");
            // The incremental prefix state (the frozen routes first, then
            // the positions routed so far in order — an unroutable line is
            // no obstacle — with the rule-15 bends of their paths): at the
            // start of position `i` it is exactly what [`prefix_state`]
            // rebuilds from `entry`, carried forward instead of rebuilt per
            // line. `snap[i]` records it for the undo-and-swap truncate.
            snap[i] = (routed_obs.len(), bends.len());
            let obs = Obstacles::new(squares, &routed_obs, &bends, frozen.len());
            // The convergence pin: the canonical edge pair the line must
            // connect through (None in the free dynamics — see the
            // function docs for the pin/swap interaction rule).
            let pin = pins.and_then(|ps| {
                ps.iter()
                    .find(|c| c.line_id == id)
                    .map(|c| (c.from_edge, c.to_edge))
            });
            // The conflict read: the line's own splits, off the same
            // obstacle set the router used (the way
            // [`super::route_combos`]'s cascade reads them).
            let conflict_at = match route_line(line, ports, &obs, pin, banned) {
                None => {
                    // A pinned line's unroutable reads blocker-less
                    // (the pin — not the learned order — caused it).
                    if pin.is_some() {
                        None
                    } else {
                        probe_blocker(
                            line, ports, &entry, &order, squares, frozen, i,
                            false,
                            &swapped_pairs,
                            banned,
                            unroutable_blockers(line, ports, &obs),
                        )
                    }
                }
                Some((path, from_edge, to_edge)) => {
                    let splits = rule15_splits_of(&path, &obs);
                    // The line joins the prefix state — the same push and
                    // bend-table extend [`prefix_state`] makes for its
                    // entry (the obstacle list carries a clone, the entry
                    // keeps the path itself).
                    routed_obs.push((id, path.clone()));
                    bends.extend(rule15_bends_of(&path, squares));
                    entry[i] = Some(Entry {
                        id,
                        path,
                        choice: PortChoice {
                            line_id: id,
                            from_edge,
                            to_edge,
                        },
                    });
                    if splits == 0 || pin.is_some() {
                        // A pinned line's departing route stands as it is
                        // (the acceptance ranks it; the pinned rounds'
                        // next respread re-spaces its group).
                        None
                    } else {
                        // The departing picture: the prefix **plus L's own
                        // departing route** — [`super::departing_partners`]
                        // reads the departing pairs of the picture, and L's
                        // bends are half of every pair it lives in (without
                        // L in the picture the pair list is always empty).
                        let routed = prefix_routed_lines(&entry, i + 1);
                        let partners = departing_partners(&routed, squares, id);
                        probe_blocker(
                            line, ports, &entry, &order, squares, frozen, i,
                            true,
                            &swapped_pairs,
                            banned,
                            partners,
                        )
                    }
                }
            };
            // The swap budget: spent budget ends the loop — the best
            // candidate the acceptance has seen stands.
            if *budget > 0 && let Some(j) = conflict_at {
                // Undo in reverse order: drop R (position `j`) and every
                // line routed after it.
                for e in entry[j..].iter_mut() {
                    *e = None;
                }
                // Roll the prefix state back to the start of position
                // `j` — `snap[j]` is what the incremental vectors carried
                // when position `j` last began, i.e. the prefix of
                // positions `0..j`: exactly what a fresh [`prefix_state`]
                // rebuild of the cleared `entry` gives (positions below
                // `j` pushed nothing when unroutable and exactly one
                // entry each when routed; positions at and above `j`
                // contributed nothing to the resumed pass).
                routed_obs.truncate(snap[j].0);
                bends.truncate(snap[j].1);
                // Swap R and L: L takes R's position, R moves to L's;
                // the lines between keep their places. The pair enters
                // the swap-pair memory (see [`probe_blocker`]).
                order.swap(j, i);
                swapped_pairs.push((id.min(order[i]), id.max(order[i])));
                *budget -= 1;
                swaps += 1;
                // Resume routing forward from R's old position.
                from = j;
                continue 'passes;
            }
            // No blocker (or no budget): an unroutable line stays
            // unroutable (its entry stays `None`), a departing one keeps
            // its route — the pass continues.
            i += 1;
        }
        // The forward pass completed to the end: one counted pass, one
        // candidate for the acceptance.
        #[cfg(test)]
        super::stats::note_pass();
        let (routes, choices) = assemble(lines, &entry);
        let canonical = rule12_holds(layout, squares, lines, &choices);
        consider(best, routed_best, &routes, &choices, canonical, squares);
        return (order, swaps, choices, canonical);
    }
}

/// The bounded blocker probe: walks the ranked candidate ids in order,
/// probes at most [`super::BLOCKER_PROBE_CAP`] of them (the first ones
/// that are this component's routed lines — a frozen carryover or an
/// unknown id cannot be ripped up and is skipped), and returns the order
/// position of the first candidate whose temporary removal lets `line`
/// route: `Some` for the unroutable case (`zero_splits == false`), a
/// 0-split probe route for the departure case (`zero_splits`). The
/// probe's re-route honors the run's `banned` triples (the knocked-out
/// lines' exclusions of the pinned rounds — the conflict line is
/// unpinned whenever it probes, see [`run_passes`]).
fn probe_blocker(
    line: &Line,
    ports: &super::ports::LinePorts,
    entry: &[Option<Entry>],
    order: &[u32],
    squares: &[Rectangle],
    frozen: &[(u32, Vec<egui::Pos2>)],
    upto: usize,
    zero_splits: bool,
    swapped_pairs: &[(u32, u32)],
    banned: &[(u32, u32, usize)],
    candidates: Vec<u32>,
) -> Option<usize> {
    let mut probed = 0usize;
    for rid in candidates {
        if probed == BLOCKER_PROBE_CAP {
            break;
        }
        let Some(j) = order.iter().position(|&x| x == rid) else {
            continue; // frozen / not this component's — not rip-up-able
        };
        // The swap-pair memory: a pair already swapped once in this run
        // is never swapped again — the undo-and-swap of the pair (L, R)
        // ping-pongs when R's re-route walls L in just as hard as L's
        // route walls R in (the probe data of the tight twin rows showed
        // exactly that cycle burning the whole budget); a conflict whose
        // only successful candidate is an already-swapped partner reads
        // as blocker-less and the pass continues.
        let pair = (line.id.min(rid), line.id.max(rid));
        if swapped_pairs.contains(&pair) {
            continue;
        }
        probed += 1;
        // The probe: the prefix's obstacle set and rule-15 table with
        // the candidate removed.
        let (routed_obs, bends) = prefix_state(entry, upto, Some(j), squares, frozen);
        let probe = Obstacles::new(squares, &routed_obs, &bends, frozen.len());
        if let Some((path, _, _)) = route_line(line, ports, &probe, None, banned) {
            if !zero_splits || rule15_splits_of(&path, &probe) == 0 {
                return Some(j);
            }
        }
    }
    None
}

/// The prefix's obstacle set and rule-15 bend table: the frozen routes
/// first, then the entries of positions `0..upto` in order (`skip`'s
/// position removed — the probe's candidate). The **probe path's**
/// construction ([`probe_blocker`] — the bounded, conflict-time rebuild);
/// the main loop of [`run_passes`] carries the same state incrementally
/// instead of rebuilding it per line.
fn prefix_state(
    entry: &[Option<Entry>],
    upto: usize,
    skip: Option<usize>,
    squares: &[Rectangle],
    frozen: &[(u32, Vec<egui::Pos2>)],
) -> (Vec<(u32, Vec<egui::Pos2>)>, Vec<Rule15Bend>) {
    #[cfg(test)]
    let _timer = super::time::Timer::new(super::time::Bucket::PrefixState);
    let mut routed_obs = frozen.to_vec();
    let mut bends: Vec<Rule15Bend> = Vec::new();
    for (i, e) in entry.iter().take(upto).enumerate() {
        if skip == Some(i) {
            continue;
        }
        if let Some(e) = e {
            routed_obs.push((e.id, e.path.clone()));
            bends.extend(rule15_bends_of(&e.path, squares));
        }
    }
    (routed_obs, bends)
}

/// The prefix's routed lines as a [`RoutedLine`] picture (the
/// [`super::departing_partners`] read — paths only, no choices).
fn prefix_routed_lines(entry: &[Option<Entry>], upto: usize) -> Vec<RoutedLine> {
    entry
        .iter()
        .take(upto)
        .filter_map(|e| e.as_ref())
        .map(|e| RoutedLine {
            id: e.id,
            path: Some(e.path.clone()),
        })
        .collect()
}

/// The loop's result in the **input order** of `lines` (the same
/// contract [`super::route_pass`] returns): one [`RoutedLine`] per line
/// — the routed path where an entry stands, the unroutable fallback
/// (rule 11) everywhere else — plus one [`PortChoice`] per routable
/// line, in the input order.
fn assemble(lines: &[Line], entry: &[Option<Entry>]) -> (Vec<RoutedLine>, Vec<PortChoice>) {
    let mut routes = Vec::with_capacity(lines.len());
    let mut choices = Vec::new();
    for l in lines {
        match entry.iter().flatten().find(|e| e.id == l.id) {
            Some(e) => {
                routes.push(RoutedLine {
                    id: l.id,
                    path: Some(e.path.clone()),
                });
                choices.push(e.choice);
            }
            None => routes.push(RoutedLine::unroutable(l.id)),
        }
    }
    (routes, choices)
}
