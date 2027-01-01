//! The rip-up-and-reroute run of one line-connected component — the
//! undo-and-swap recovery of a component whose base order walls a line
//! in ([`route_component_ripup_with_report`], the component router
//! [`super::route_component_with_report`] delegates to) — plus its
//! canonicalization dynamics and the dep-removal repair tail.
//! **The canonical description of the whole pipeline — the phases, the
//! acceptance and the repair — lives in [`super`]'s header**; this
//! header keeps only the module-specific invariants:
//!
//! - The run's three phases — the free phase ([`run_passes`], the
//!   **one** forward-pass loop the whole pipeline rides on, also
//!   carrying the repair's zero-budget candidate passes), the
//!   canonicalization phase ([`route_component_ripup_with_report`] with
//!   [`canonicalize_pinned`]) and the repair tail ([`super::repair_pass`])
//!   — are described phase by phase in [`super`]; the conflict handling,
//!   the probe budget and the undo-and-swap live in [`run_passes`]'s
//!   docs, the budget/cap/swap-pair memory in [`RipupCtx`]'s field docs.
//! - The canonicalization phase never recurses into itself — it only
//!   ever re-runs the free phase, seeded from the respread clone of the
//!   **last completed free pass's** choices, never the acceptance's
//!   stale best (the scene family that proved it is in the phase's code
//!   comment), handing repeating choice vectors to the pinned rounds;
//!   the rounds stop at the first canonical output — a canonical
//!   dep-carrying round stops them too (the rationale, with the dense
//!   scene's line 6, is in the break's code comment).
//! - The whole run is a pure, deterministic function of its inputs —
//!   rule 10, [`super`]'s purity paragraph.

// Every item is wired into the production pipeline (the rip-up loop is
// the component router — see [`super::route_component_with_report`], and
// the report's `order` is cached with the routes); the only test-only
// reads left are the remaining `RipupReport` bookkeeping fields, which
// carry their own documented allows below.

use eframe::egui;

use super::RoutedLine;
#[cfg(test)]
use super::canonical::canonical_orientations;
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

/// The swap cap of [`route_component_ripup_with_report`]: `4 * lines.len()` swap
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
    /// takes the routes alone.
    #[allow(dead_code)]
    pub(crate) choices: Vec<PortChoice>,
    /// The routing order the loop converged on (line ids) — the
    /// component cache carries it next to the routes (its entry stores
    /// it as metadata), so the production driver (`pipeline::route_all_impl`)
    /// reads it; the unit tests read it directly too.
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

/// The shared read-only inputs and the mutable run state of one
/// [`route_component_ripup_with_report`] run, built once by the
/// component router and threaded through the helpers ([`run_passes`],
/// [`canonicalize_pinned`], [`probe_blocker`]) instead of their ten-
/// and eleven-argument parameter lists: the helpers take `&mut
/// RipupCtx` plus only their genuinely per-call parameters (the
/// working [`PortLayout`], the starting order, the convergence
/// `pins`/`banned`, and for the probe the line/ports/entry/order/
/// upto/zero_splits/candidates). The run stays a pure, deterministic
/// function of its inputs — the context is the thread only, nothing
/// crosses runs through it. [`super::repair_pass`] builds a fresh
/// context per repair candidate the same way — **zero** swap budget,
/// every line pinned to the candidate's assignment — and drives
/// [`run_passes`] with it: the one forward-pass loop the whole
/// pipeline runs on.
pub(crate) struct RipupCtx<'a> {
    /// The quantized scene rects (read-only, shared): every rect binds
    /// its clearance zone for every route of this component.
    pub(crate) squares: &'a [Rectangle],
    /// The component's lines in their canonical orientation
    /// (read-only, shared).
    pub(crate) lines: &'a [Line],
    /// The final routes of the components routed before (read-only,
    /// shared) — the frozen line obstacles and rule-15-table seeds of
    /// every pass and probe.
    pub(crate) frozen: &'a [(u32, Vec<egui::Pos2>)],
    /// The remaining undo-and-swap budget: [`ripup_cap`] (`4 *
    /// lines.len()`, floor 4) swap events for the whole run — the
    /// initial free pass, the canonicalization re-runs and the pinned
    /// rounds included (the anti-brute-force cap). Spent budget ends
    /// the loop; the best candidate the acceptance has seen stands. A
    /// **zero** budget (the repair's candidate passes) never swaps —
    /// the conflict handling stays inert and the run is one plain
    /// forward pass.
    pub(crate) budget: usize,
    /// The undo-and-swap events spent so far this run — the
    /// [`RipupReport::swaps`] read — accumulated in place on the
    /// context instead of being returned and re-added per call.
    pub(crate) swaps: usize,
    /// The best candidate the acceptance ([`super::consider`]) has
    /// seen (rule-12 canonical spacing first, then fewest dashed, then
    /// fewest rule-15 departures, then total length). Read and written
    /// by the acceptance at the pass callers (the runner itself only
    /// returns the pictures).
    pub(crate) best: Option<RouteBest>,
    /// The best **fully-routed** candidate seen (ranked by length
    /// alone — the acceptance's `routed_best` semantics): the repair
    /// stage's base, its edge choices covering every line even when
    /// `best` dashed some.
    pub(crate) routed_best: Option<RouteBest>,
    /// The swap-pair memory of the whole run (see [`probe_blocker`]):
    /// a pair already swapped once in this run is never swapped again
    /// — the undo-and-swap of the pair (L, R) ping-pongs when R's
    /// re-route walls L in just as hard as L's route walls R in.
    pub(crate) swapped_pairs: Vec<(u32, u32)>,
}

/// The rip-up-and-reroute routing of one line-connected component,
/// paralleling [`super::route_component_with_report`]'s contract:
/// `squares` are the quantized scene rects and `lines` the component's
/// lines in their canonical orientation (the caller quantizes and
/// canonicalizes, like [`super::route_component_with_report`]'s caller
/// does), `frozen` the final routes of the components routed before.
/// Returns the results **in the input order** of `lines` with the
/// report ([`RipupReport`]): the learned order (the component cache
/// carries it next to the routes — the production driver's read), the
/// swap count and the canonicalization-round counts the tests assert
/// on.
pub(crate) fn route_component_ripup_with_report(
    squares: &[Rectangle],
    lines: &[Line],
    frozen: &[(u32, Vec<egui::Pos2>)],
) -> RipupReport {
    let layout = PortLayout::new(squares, lines);
    // The run state in one context: the shared read-only inputs and
    // the mutable run state (the budget, the spent swaps, the
    // acceptance's best candidates, the swap-pair memory — see the
    // struct's field docs); the helpers take `&mut RipupCtx` plus
    // only their per-call parameters.
    let mut ctx = RipupCtx {
        squares,
        lines,
        frozen,
        budget: ripup_cap(lines),
        swaps: 0,
        best: None,
        routed_best: None,
        swapped_pairs: Vec::new(),
    };
    // The free phase: the initial greedy pass in the base order; its
    // result feeds the acceptance like every other candidate.
    let base = base_order_of(&layout, squares, lines);
    let (mut order, first_routes, first_choices, first_canonical) =
        run_passes(&layout, &mut ctx, &base, None, &[]);
    // The completed pass feeds the acceptance at the exact point the
    // runner used to consider it inline (the runner returns the
    // picture; the callers consider).
    consider(
        &mut ctx.best, &mut ctx.routed_best, &first_routes, &first_choices, first_canonical,
        squares,
    );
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
        let Some(b) = ctx.best.as_ref() else {
            break; // unreachable: every run_passes result is considered by its caller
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
            pinned_rounds =
                canonicalize_pinned(&mut work, &mut ctx, &mut order, &pinned_from);
            break;
        }
        seen.push(key);
        canon_rounds += 1;
        respread_uneven_edges(&mut work, squares, lines, &last_choices);
        let (o, routes, choices, canonical) = run_passes(&work, &mut ctx, &order, None, &[]);
        // The completed pass feeds the acceptance at the point the
        // runner used to consider it inline.
        consider(
            &mut ctx.best, &mut ctx.routed_best, &routes, &choices, canonical, squares,
        );
        order = o;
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
        && !ctx
            .best
            .as_ref()
            .is_some_and(|b| b.canonical && b.splits == 0)
    {
        pinned_rounds =
            canonicalize_pinned(&mut work, &mut ctx, &mut order, &last_choices);
    }
    // The dep-removal repair (the tail of the canonicalization phase —
    // the old [`super::route_component_with_report`]'s repair, reused **as-is**):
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
    // departing pair reach no dep-free candidate at all (the (−17,−8)
    // sweep scene) — with `dep_only` on its own budget
    // ([`super::REPAIR_BUDGET_DEP_PASS`]).
    // Every candidate the repair evaluates feeds the same acceptance
    // ([`super::consider`]), so the acceptance ranking is unchanged.
    let mut repairs = 0usize;
    let needs_repair = ctx
        .best
        .as_ref()
        .is_some_and(|b| b.unroutable > 0 || !b.canonical || b.splits > 0);
    if needs_repair {
        if let Some(base) = ctx.routed_best.as_ref().map(|rb| rb.choices.clone()) {
            repair_pass(
                squares, lines, &base, &mut ctx.best, &mut ctx.routed_best, frozen, false,
            );
            repairs += 1;
        }
        let dep_base = ctx
            .best
            .as_ref()
            .filter(|b| b.unroutable == 0 && b.splits > 0)
            .map(|b| b.choices.clone());
        if let Some(base) = dep_base {
            repair_pass(
                squares, lines, &base, &mut ctx.best, &mut ctx.routed_best, frozen, true,
            );
            repairs += 1;
        }
    }
    let best = ctx.best.expect("run_passes ran at least once");
    RipupReport {
        routes: best.routes,
        choices: best.choices,
        order,
        swaps: ctx.swaps,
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
/// spent (the swap events accrue on the [`RipupCtx`]).
fn canonicalize_pinned(
    work: &mut PortLayout,
    ctx: &mut RipupCtx,
    order: &mut Vec<u32>,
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
        respread_uneven_edges(work, ctx.squares, ctx.lines, &pinned_choices);
        // Alternate pinned and free rounds: the pinned round holds the
        // groups on their canonical ports; a free round lets the lines
        // a pinned round knocked out re-join on the re-spaced board —
        // the free round's re-spacing then canonicalises the re-joined
        // groups for the next pinned round.
        let pins = (round % 2 == 0).then_some(pinned_choices.as_slice());
        let (o, routes, choices, canonical) = run_passes(work, ctx, order, pins, &banned);
        // The completed round feeds the acceptance at the point the
        // runner used to consider it inline.
        consider(
            &mut ctx.best, &mut ctx.routed_best, &routes, &choices, canonical, ctx.squares,
        );
        *order = o;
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
                if let Some(l) = ctx.lines.iter().find(|l| l.id == c.line_id) {
                    banned.push((c.line_id, l.from, c.from_edge));
                    banned.push((c.line_id, l.to, c.to_edge));
                }
            }
        }
        pinned_choices = choices;
    }
    rounds
}

/// The forward-pass runner — the **one** routing loop of the pipeline:
/// the **free phase** of the run ([`route_component_ripup_with_report`])
/// and — at a **zero** swap budget with every line pinned — the
/// repair's candidate passes ([`super::repair_pass`]) alike. It routes
/// `order`'s lines from `from` on, resolving conflicts with the
/// undo-and-swap rip-up until a pass runs to the end — every completed
/// pass returns its picture, choice vector and canonical flag to its
/// caller, which feeds the acceptance ([`super::consider`]) (the runner
/// itself no longer considers), and each completion is one counted
/// forward pass (the test-only `stats` counter `note_pass`). Returns
/// the (possibly
/// swapped) order, the completed pass's routes **in the input order of
/// the lines**, its choice vector and whether that vector's spacing
/// holds rule 12 (the canonicalization phase's cycle detection and
/// stop-at-clean-settle read them); the swap events this call spent
/// accrue on the [`RipupCtx`]'s `swaps` instead of coming back in the
/// tuple.
///
/// The conflict handling, per [`route_component_ripup_with_report`]'s contract:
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
/// [`canonicalize_pinned`], or the repair's re-pinning assignment) and
/// the per-line banned triples (`banned` — the knocked-out lines'
/// exclusions) thread through every `route_line` call of the run (the
/// conflict read and the probes alike) — the same `pins`/`banned`
/// parameters [`super::repair_pass`]'s candidate passes use. **The
/// pin/swap interaction rule** (the simplest deterministic one): a
/// **pinned** line's conflict — unroutable (its pinned edge pair sealed)
/// or departing — reads **blocker-less**: no probe runs for it and no
/// swap is spent on it. The pin, not the learned order, caused that
/// conflict, so reordering cannot fix it — swapping a pinned line only
/// burns budget on a port the pin fixes; the pinned rounds' ban
/// mechanism (the knocked-out line's tried triples banned for it alone,
/// the next free round re-joining it elsewhere) is its recovery. An
/// **unpinned** line's conflict resolves with the undo-and-swap as
/// usual — its blocker may be a pinned line (the probe removes the
/// pinned line's route temporarily; a swap only moves it in the order,
/// and its re-route still honors its pin — a swap never moves a pinned
/// line off its pinned edge pair).
///
/// The **pinned zero-budget** mode (the repair's shape): with every
/// line pinned and `ctx.budget == 0` the conflict handling is inert —
/// a pinned line's conflict reads blocker-less (no probe, per the rule
/// above) and the swap branch is gated on the budget — so the run is
/// exactly **one plain forward pass** over `order0`: every line routes
/// once, in order, against the incrementally accumulated obstacles, one
/// `route_line` per line and one counted pass — the shape the old
/// greedy pass loop (`route_pass`) had before the unification.
pub(crate) fn run_passes(
    layout: &PortLayout,
    ctx: &mut RipupCtx,
    order0: &[u32],
    pins: Option<&[PortChoice]>,
    banned: &[(u32, u32, usize)],
) -> (Vec<u32>, Vec<RoutedLine>, Vec<PortChoice>, bool) {
    let mut order = order0.to_vec();
    let n = order.len();
    // The routed state per order position: `None` = not routed (yet, or
    // undone by a rip-up).
    let mut entry: Vec<Option<Entry>> = vec![None; n];
    let mut from = 0usize;
    // The prefix's obstacle set and rule-15 bend table, carried
    // **incrementally** across the pass (the shape every forward pass
    // uses) instead of rebuilt per line: the frozen routes first, then
    // each routed line's push as it routes. `snap[i]` records the state
    // at the START of position `i` — the undo-and-swap's truncate target
    // (the prefix of positions `0..j`, exactly what a fresh
    // [`prefix_state`] rebuild of the cleared `entry` would give).
    let mut routed_obs = ctx.frozen.to_vec();
    let mut bends: Vec<Rule15Bend> = Vec::new();
    let mut snap: Vec<(usize, usize)> = vec![(0, 0); n];
    'passes: loop {
        let mut i = from;
        while i < n {
            let id = order[i];
            let line = ctx
                .lines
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
            let obs = Obstacles::new(ctx.squares, &routed_obs, &bends, ctx.frozen.len());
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
                            ctx, line, ports, &entry, &order, i,
                            false,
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
                    bends.extend(rule15_bends_of(&path, ctx.squares));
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
                        let partners = departing_partners(&routed, ctx.squares, id);
                        probe_blocker(
                            ctx, line, ports, &entry, &order, i,
                            true,
                            banned,
                            partners,
                        )
                    }
                }
            };
            // The swap budget: spent budget ends the loop — the best
            // candidate the acceptance has seen stands.
            if ctx.budget > 0 && let Some(j) = conflict_at {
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
                ctx.swapped_pairs.push((id.min(order[i]), id.max(order[i])));
                ctx.budget -= 1;
                ctx.swaps += 1;
                // Resume routing forward from R's old position.
                from = j;
                continue 'passes;
            }
            // No blocker (or no budget): an unroutable line stays
            // unroutable (its entry stays `None`), a departing one keeps
            // its route — the pass continues.
            i += 1;
        }
        // The forward pass completed to the end: one counted pass — the
        // picture goes back to the caller, which feeds it to the
        // acceptance ([`super::consider`]).
        #[cfg(test)]
        super::stats::note_pass();
        let (routes, choices) = assemble(ctx.lines, &entry);
        let canonical = rule12_holds(layout, ctx.squares, ctx.lines, &choices);
        return (order, routes, choices, canonical);
    }
}

/// Test-only: the **plain** forward pass — the unified runner with a
/// **zero** swap budget, no pins and no bans: every line routes exactly
/// once in the base order against the accumulated obstacles and the
/// conflict handling stays inert (a zero budget never swaps, so the
/// probes' results can only ever *inform* a swap that never runs). The
/// picture is the one the old greedy pass loop (`route_pass`) produced —
/// the tests' "plain pass" baselines (the walled-in rescue, the
/// departure-driven swap) read it to contrast the loop's dynamics
/// against the greedy base order. Production drives [`run_passes`]
/// through [`route_component_ripup_with_report`] and [`super::repair_pass`].
#[cfg(test)]
pub(crate) fn plain_pass(squares: &[Rectangle], lines: &[Line]) -> Vec<RoutedLine> {
    let cl = canonical_orientations(squares, lines);
    let layout = PortLayout::new(squares, &cl);
    let order = base_order_of(&layout, squares, &cl);
    let mut ctx = RipupCtx {
        squares,
        lines: &cl,
        frozen: &[],
        budget: 0,
        swaps: 0,
        best: None,
        routed_best: None,
        swapped_pairs: Vec::new(),
    };
    let (_order, routes, _choices, _canonical) = run_passes(&layout, &mut ctx, &order, None, &[]);
    routes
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
/// unpinned whenever it probes, see [`run_passes`]). The shared reads
/// (the scene rects, the frozen routes, the swap-pair memory) come
/// from the [`RipupCtx`].
fn probe_blocker(
    ctx: &RipupCtx,
    line: &Line,
    ports: &super::ports::LinePorts,
    entry: &[Option<Entry>],
    order: &[u32],
    upto: usize,
    zero_splits: bool,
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
        if ctx.swapped_pairs.contains(&pair) {
            continue;
        }
        probed += 1;
        // The probe: the prefix's obstacle set and rule-15 table with
        // the candidate removed.
        let (routed_obs, bends) = prefix_state(entry, upto, Some(j), ctx.squares, ctx.frozen);
        let probe = Obstacles::new(ctx.squares, &routed_obs, &bends, ctx.frozen.len());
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

/// The loop's result in the **input order** of `lines` (the contract
/// every completed forward pass returns): one [`RoutedLine`] per line —
/// the routed path where an entry stands, the unroutable fallback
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
