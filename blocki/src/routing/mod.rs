//! Orthogonal line routing between the rectangles: turns the document's
//! `(squares, lines)` into routed **Manhattan polylines** that satisfy
//! the routing rules (perpendicular exits, 90° bends, minimum clearances
//! to rectangle edges and other lines, the soft minimum bend distance,
//! no bends near rectangle edges, deterministic shortest paths, evenly
//! spaced ports on shared edges, the parallel-line spacing preserved
//! through same-direction bends, routing independent of the routing
//! order, the simple path that never crosses or touches itself,
//! unroutable fallback) — the user-confirmed **rule 1–16** of
//! [REQUIREMENTS.md → Routing
//! rules](../../doc/REQUIREMENTS.md#routing-rules).
//!
//! The routing is a pure, deterministic function of the geometry — the
//! result is *derived*, never stored (the saved metadata keeps only the
//! endpoint ids and the color). The geometry is first quantized to the
//! grid precision the file format stores (see [`quantize_squares`]) —
//! the display and the save then always route the same, rounded scene,
//! and the routing can never depend on the sub-precision accumulation of
//! a drag. [`route_all`] splits the scene into its **line-connected
//! components** — the rects a chain of lines links (`line_components`) —
//! and runs the pipeline below **per component** (`route_component`):
//! the components share nothing but the obstacle set (every rect of the
//! scene binds its clearance zone for every route, and the final routes
//! of the components routed before bind theirs as frozen line obstacles —
//! the crossing-line detours), never any search state, so a far-away
//! component never moves another's routes (locality — a component's
//! picture is a pure function of its own geometry plus the geometry that
//! physically binds it, rule 10). It runs in phases:
//!
//! 1. **Ports** ([`PortLayout`]): every line gets a candidate port on
//!    *every* edge of *both* of its endpoint rectangles — the ports on a
//!    shared edge are spaced evenly along it (`(rank + 1) / (n + 1)`,
//!    ordered by the other endpoint's position along the edge, ties by
//!    line id — the rule the old `LineEndpointLayout` used, generalized
//!    from the facing edge to all four edges), so lines that end up
//!    sharing an edge leave through evenly spaced slots (equal bundle
//!    spacing at the ports).
//!
//! 2. **Routing** (`route_line`): each line is routed with **A\***
//!    over a sparse orthogonal candidate grid (the rectangle edges
//!    inflated by [`RECT_CLEARANCE`], the port stub tips, the
//!    coordinates of the already-routed lines ± [`LINE_CLEARANCE`], and
//!    the **rule-15 pinned coordinates** — the columns/rows the
//!    bundle partners' bends make the new line's parallel runs attractive)
//!    with the Manhattan distance as the admissible heuristic. Routing
//!    runs in **two phases, keeping first** (rule 15 outranks rule 7/13
//!    — the equal parallel spacing is **never relaxed to shorten a
//!    route**): **phase 1** searches the combos for the shortest
//!    **0-split** route — the A\* skips every hop that would leave a
//!    bundle and rejects a departing goal-tip bend
//!    ([`rule15_terminus_verdict`]) — so a route leaves the bundle only
//!    when **no** bundle-keeping route exists (phase 1's failure is
//!    rule 15's "mandatory" proof); only then does **phase 2** run, the
//!    weighted-split search below. The A\*
//!    cost packs the bend count into the length ([`ASTAR_BEND_SCALE`]),
//!    the **rule-15 bundle splits** under it ([`ASTAR_SPLIT_WEIGHT`])
//!    and the **soft** rule-3 bend-distance violations under that
//!    ([`BEND_VIOLATION_WEIGHT`]): within a phase the result is the
//!    shortest feasible path (rule 7 — the path is never lengthened to
//!    fulfill rule 3), with the **fewest bends** among the equal-length
//!    shortest paths (rule 13), with the **fewest bundle splits** among
//!    those (in phase 2 the within-tie cascade's criterion — a
//!    departure survives only when no bundle-keeping route exists at
//!    all), and with the **fewest rule-3 violations** among those —
//!    rule 3 (every bend pair at least [`MIN_BEND_DIST`] apart) is
//!    honored only when it neither lengthens the path nor adds bends.
//!    The fixed expansion order with a total tie-break makes the whole
//!    routing deterministic (no greedy fallback, no randomness).
//!    Already-routed lines and the rectangles are obstacles: a path may
//!    not come within [`LINE_CLEARANCE`] of any other line (rule 5 — the
//!    minimum applies only between lines that do **not** belong to the
//!    same bundle: same-bundle mates keep rule 15's bundle spacing and
//!    rule 4's no-crossing/no-touching only) or within
//!    [`RECT_CLEARANCE`] of any rectangle edge (rule 6 — the
//!    connecting stub is exempt from its *own* rectangle's clearance
//!    zone, rule 1), and may never cross one; no bend sits within
//!    [`RECT_CLEARANCE`]
//!    of any rectangle edge (rule 14). Every bend a hop places must also
//!    keep the **rule-15** spacing of every **neighbouring** same-direction
//!    bend of the routed lines whose line shares a `(rectangle, edge)`
//!    bundle with it — read **per bend on its own** (the new rule: a bend
//!    applies "independent of what the line does afterwards"): the
//!    distance between the two parallel **after-runs** (the runs leaving
//!    the bend points immediately) must be exactly one of the pair's
//!    **bundle spacings** — the two lines' port distances on their shared
//!    `(rectangle, edge)`s, the anchor of the rule-12 spacing and the
//!    transfer targets of the connected-bundle transfer (the spacing may
//!    change to another connected bundle's, *even a smaller one*) — or
//!    more than every bundle spacing (outcome 2 — the lines leave the
//!    bundle, legal only when the bend is mandatory for the shortest
//!    connection — enforced by [`route_line`]'s keeping-first phase:
//!    the 0-split phase-1 search fails only when no bundle-keeping
//!    route exists, and only then does the weighted-split phase run,
//!    its splits ranked under length by [`ASTAR_SPLIT_WEIGHT`]). A
//!    smaller
//!    distance that is not one of the spacings — including 0 (collinear
//!    after-runs) — is illegal.
//!    Every edge pair of the two endpoint rectangles is tried (facing
//!    pair and lowest lower-bound first, with pruning); the cheapest
//!    feasible route wins.
//!
//! 3. **The rip-up loop** ([`route_component`] →
//!    [`route_component_ripup`], `ripup.rs`): the component's lines
//!    route one by one in the canonical geometry order — shortest
//!    center-to-center distance first, then the endpoint-rect geometry
//!    keys, then the line id (the base order). A line that comes back
//!    **unroutable** (every combo sealed by the lines routed before it)
//!    or routes with a rule-15 **departure** is a **conflict**: the
//!    blocker is identified within a bounded probe budget
//!    ([`BLOCKER_PROBE_CAP`] candidates, ranked geometry-first —
//!    [`unroutable_blockers`]'s corridor scan over the failed line's
//!    top combos' stub tips, [`departing_partners`]'s coupled pairs for
//!    a departure), and the winner R at order position j with the
//!    conflict line L at k > j triggers the **undo-and-swap**: the
//!    routing is undone in reverse down to R (R and everything after it
//!    become unrouted), R and L swap places in the order, and routing
//!    resumes forward from j — new conflicts apply the same mechanism
//!    recursively. A **swap-pair memory** guard (a swapped pair never
//!    swaps again) prevents the ping-pong; **pinned** lines (the
//!    canonicalization phase's pins) read **blocker-less** — the pin,
//!    not the learned order, caused their conflict. The swap budget is
//!    [`ripup_cap`] (4 swaps per line, floor 4); every completed
//!    forward pass feeds the acceptance (item 5).
//!
//! 4. **Canonicalization** (`ripup.rs`, only when the best is
//!    non-canonical or dep-carrying): a bounded fixed point
//!    ([`MAX_CANON_ROUNDS`] rounds) — the **last completed free
//!    pass's** choices are re-spaced on a working-layout clone
//!    ([`respread_uneven_edges`] — the lines **connected** to an uneven
//!    edge move to the canonical `(rank + 1) / (n + 1)` fractions,
//!    equal gaps and equal end margins, order along the edge kept) and
//!    the free phase re-runs from the learned order. A repeating choice
//!    vector (the free dynamics cycle without a fixed point) hands over
//!    to the **pinned rounds** ([`MAX_CONVERGENCE_ROUNDS`]: lines
//!    pinned to the respread canonical edge pairs via [`route_line`]'s
//!    pin, the knocked-out lines' tried (line, rectangle, edge)
//!    triples banned for them alone, the rounds stopping at the first
//!    **canonical** output — a standing departure goes to the tail);
//!    the pinned rounds also run as an **epilogue** when the loop ends
//!    without any repeat and the best is still imperfect.
//!
//! 5. **Acceptance** ([`consider`]): every completed pass's and round's
//!    output is a candidate for the returned result, ranked by rule-12
//!    canonical spacing first (a canonical result is never displaced by
//!    a non-canonical one), then — among canonical results — by the
//!    dashed-line count, then by the rule-15 departure count
//!    ([`rule15_departures_of`]), then by the total length. Only a
//!    **strict** improvement replaces the best — the whole selection is
//!    deterministic.
//!
//! 6. **Dep-removal repair** ([`repair_pass`], `repair.rs`): fires
//!    only when the dynamics **struggled** — the best carries dashed
//!    lines, is non-canonical, or still has a rule-15 departure
//!    (`splits > 0`) — the bounded repair re-pins pairs of lines of the
//!    best fully-routed configuration (the shared-`(rectangle, edge)`
//!    groups, then the departing pairs; the budget sliced per pair so
//!    one pair cannot starve the others, [`REPAIR_BUDGET`]), and a
//!    dep-standing fully-routed best gets the `dep_only` **second
//!    pass** from the dep picture's **own** choices
//!    ([`REPAIR_BUDGET_DEP_PASS`]) — kept because departure-driven
//!    swaps alone could not clear every departure (measured). A
//!    canonical, dep-free best pays nothing.
//!
//! The per-component driver is the **cacheable driver**
//! (`route_all_cached` + `cache.rs`): each component's cache entry
//! (inside [`ComponentRouteCache`]) carries the component's effective
//! inputs (the quantized scene rects, the component's lines, the frozen
//! routes), its routes and the **learned order** the free phase
//! converged on — a warm hit (bit-identical effective inputs) costs
//! **zero router work** and returns bit-identical routes **and** the
//! same learned order (exact memoization; nearest-neighbor order
//! seeding across changed inputs is deliberately rejected — rule 10:
//! the routes must stay a pure function of the geometry).
//!
//! A line whose every edge pair fails is **unroutable**
//! ([`RoutedLine::path`] is `None`): the app draws it as a dashed
//! straight line between the two rectangle centers, below the
//! rectangles. Unroutable lines are not obstacles for other lines.
//!
//! Known approximations (documented trade-offs):
//!
//! - The candidate grid is Hanan-style but built from the rectangle
//!   edges ± [`RECT_CLEARANCE`] and the *routed* lines' coordinates ±
//!   [`LINE_CLEARANCE`] — a path hugging a rectangle **corner**
//!   diagonally is only representable on the grid's axis-aligned lines
//!   (the obstacle test itself reads the true Euclidean distance, so
//!   the grid is the only corner approximation left).
//! - The rule-3 violation count inside A\* is approximated per hop (a
//!   short hop that turns into its own segment counts; collinear hops
//!   merge into the run before them) — the weight is small enough
//!   ([`BEND_VIOLATION_WEIGHT`]) that it only re-orders genuinely tied
//!   routes and never overrides a real length or bend difference.
//! - The centering pass (rule 8: bends centered relative to the line
//!   length) slides a middle segment of any path with at least three
//!   segments so the halfway point lands on a bend or a segment
//!   midpoint (the slide's effect on each feature's arc position —
//!   `(1−σ)·t` after the slid segment — is solved against the
//!   slide-dependent total, and every candidate is re-checked with
//!   the centered read before it counts). L-shapes (two segments) have
//!   no slideable middle segment, and a path whose every slide fails a
//!   check keeps its A\* bends. A centering slide that would break a
//!   rule-15 spacing **or slide into** a bundle departure the route
//!   did not have is no candidate (rule 15 wins over rule 8) — the
//!   centering never grows the route *and* never breaks the spacing.
//! - The rule-15 **neighbouring** scope and the connected-bundle transfer
//!   read the ports of the lines routed **so far**: a line routed later
//!   whose port lands between a pair's ports on their shared edge makes
//!   the pair a non-neighbour in the final picture (the check ran while
//!   they were neighbours), and a pair that is no neighbouring pair on
//!   **any** shared `(rectangle, edge)` has no spacing reading — it is
//!   exempt (its distance follows from the neighbouring gaps, rule 12).

// The re-export block below is the module's face for the unit tests
// (`use super::*` in `test/routing_tests.rs` reaches every item through
// it) and for the doc links above — not every item is consumed through
// it in every build, hence the allow.
#![allow(unused_imports)]

mod astar;
mod cache;
mod canonical;
mod centering;
mod conflict;
mod consts;
mod geometry;
mod grid;
mod obstacles;
mod pipeline;
mod ports;
mod repair;
mod ripup;
mod route;
mod rule15;
mod spacing;

use eframe::egui;
// The unit tests (`use super::*`) read the model types and the
// quantization helper through this module's scope, as they did when the
// routing lived in one file.
use crate::file_io::round2;
use crate::model::{Line, Rectangle};

// The module's face: the public API the rest of the crate consumes
// (`route_all`, `RoutedLine`, `stats`) plus the items the unit tests
// (and the doc links above) reach through `super` — the pipeline is
// split one module per concern, the re-exports keep the flat
// `crate::routing::*` namespace the consumers and the tests use.
pub(crate) use astar::rule15_terminus_verdict;
pub(crate) use cache::{ComponentRouteCache, RouteKey, route_key};
pub(crate) use canonical::{
    NO_RECT_KEY, RectKey, canonical_orientations, key_cmp, line_key_cmp, quantize_squares,
    rect_geom_key,
};
pub(crate) use centering::{center_bends, is_centered};
pub(crate) use conflict::{BLOCKER_PROBE_CAP, TOP_COMBOS, departing_partners, unroutable_blockers};
pub(crate) use consts::{
    ASTAR_BEND_SCALE, ASTAR_SPLIT_WEIGHT, BEND_VIOLATION_WEIGHT, EPS, LINE_CLEARANCE,
    MIN_BEND_DIST, RECT_CLEARANCE, STUB,
};
pub(crate) use geometry::{
    DIRS, cross, dir_of, hop_simple, l1, on_segment, path_length, path_self_clear,
    point_near_rect, point_near_rect_edge, seg_near_rect, seg_seg_distance, segs_cross,
    unit_axis,
};
pub(crate) use grid::{Grid, Key};
pub(crate) use obstacles::{Obstacles, clearance_to, seg_poly_clear};
pub(crate) use ports::{LinePorts, Port, PortChoice, PortLayout, edge_normal, fraction_along};
pub(crate) use pipeline::{
    RouteBest, consider, find_center, line_components, route_all, route_all_cached,
    route_component, route_pass,
};
pub(crate) use repair::{REPAIR_BUDGET, REPAIR_BUDGET_DEP_PASS, repair_pass};
pub(crate) use ripup::{
    MAX_CANON_ROUNDS, MAX_CONVERGENCE_ROUNDS, RIPUPS_PER_LINE, RipupReport, ripup_cap,
    route_component_ripup, route_component_ripup_with_report,
};
pub(crate) use route::{
    facing_pair, merge_collinear, path_valid, route_combo, route_combos, route_line,
};
pub(crate) use rule15::{
    NO_EXIT, EdgePort, Rule15Bend, Rule15FrameBend, after_offset_of, exit_of, exit_port_spacings,
    exits_share, path_rule15_ok, port_coord_on, rule15_bend_ok, rule15_bend_verdict,
    rule15_bends_of, rule15_departing_line_pairs, rule15_departures_of, rule15_facing,
    rule15_pair_verdict, rule15_splits_of, turn_sign,
};
pub(crate) use spacing::{respread_uneven_edges, rule12_holds};

/// Test-only timing buckets: where the routing's wall-clock goes, in
/// nanoseconds, per named hot spot. Thread-local, reset/get like
/// [`stats`]; the `#[ignore]`d drag-timing harness in `routing_tests.rs`
/// prints them. Production builds compile all of this away (every
/// instrumentation point is `#[cfg(test)]`). The buckets **nest** by
/// design (a [`RouteLine`] total contains the grid/A\*/validation
/// buckets below it) — the harness reports them as-is.
#[cfg(test)]
pub(crate) mod time {
    use std::cell::Cell;
    use std::time::Instant;

    /// The instrumented hot spots (the names the harness prints).
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub(crate) enum Bucket {
        /// [`Grid::new`](super::grid::Grid::new) — the per-combo grid
        /// build with its per-node passability loop.
        GridNew,
        /// The A\* search body ([`astar`](super::astar::astar)).
        Astar,
        /// [`Obstacles::new`](super::obstacles::Obstacles::new) — the
        /// per-line segment flattening + edge-ports build.
        ObstaclesNew,
        /// [`prefix_state`](super::ripup::prefix_state) — the probe
        /// path's from-scratch prefix rebuild.
        PrefixState,
        /// The finished-path validation (`path_valid` +
        /// `path_rule15_ok`, the centering gate's re-checks included).
        Validate,
        /// [`Obstacles::seg_clear`] — the per-ray obstacle test.
        SegClear,
        /// [`Obstacles::point_clear`] — the grid's per-node passability
        /// (inside [`Bucket::GridNew`]).
        PointClear,
        /// The rule-15 verdict calls inside A\* (bend placement +
        /// terminus).
        Rule15,
        /// The [`hop_simple`](super::geometry::hop_simple) calls inside
        /// A\* (rule 16).
        HopSimple,
        /// [`route_line`](super::route::route_line) total (nests the
        /// buckets above).
        RouteLine,
    }

    const N: usize = 10;
    const IDX: [Bucket; N] = [
        Bucket::GridNew,
        Bucket::Astar,
        Bucket::ObstaclesNew,
        Bucket::PrefixState,
        Bucket::Validate,
        Bucket::SegClear,
        Bucket::PointClear,
        Bucket::Rule15,
        Bucket::HopSimple,
        Bucket::RouteLine,
    ];

    thread_local! {
        static NS: [Cell<u128>; N] = const {
            [
                Cell::new(0),
                Cell::new(0),
                Cell::new(0),
                Cell::new(0),
                Cell::new(0),
                Cell::new(0),
                Cell::new(0),
                Cell::new(0),
                Cell::new(0),
                Cell::new(0),
            ]
        };
    }

    fn idx(b: Bucket) -> usize {
        IDX.iter().position(|&x| x == b).expect("known bucket")
    }

    /// Reset all buckets (the start of a timing run).
    pub(crate) fn reset() {
        NS.with(|ns| {
            for c in ns {
                c.set(0);
            }
        });
    }

    /// The accumulated nanoseconds per bucket, in [`Bucket`] order.
    pub(crate) fn get() -> [u128; N] {
        NS.with(|ns| {
            let mut out = [0_u128; N];
            for (i, c) in ns.iter().enumerate() {
                out[i] = c.get();
            }
            out
        })
    }

    /// A stop-watch adding its elapsed time to its bucket on drop.
    pub(crate) struct Timer {
        bucket: Bucket,
        start: Instant,
    }

    impl Timer {
        pub(crate) fn new(bucket: Bucket) -> Self {
            Self {
                bucket,
                start: Instant::now(),
            }
        }
    }

    impl Drop for Timer {
        fn drop(&mut self) {
            let elapsed = self.start.elapsed().as_nanos();
            NS.with(|cells| cells[idx(self.bucket)].set(cells[idx(self.bucket)].get() + elapsed));
        }
    }
}

/// Test-only work counters: how much routing work a call costs, in
/// calls (not microseconds — deterministic, no wall-clock flakiness).
/// Thread-local, so parallel tests never mix their counts; the budget
/// regression test in `routing_tests.rs` resets, runs one `route_all`
/// and asserts the work stays within the bound. The production build
/// compiles all of this away.
#[cfg(test)]
pub(crate) mod stats {
    use std::cell::Cell;
    use std::cell::RefCell;
    use std::collections::HashSet;

    thread_local! {
        /// The [`route_pass`] calls since the last [`stats::reset`].
        static PASSES: Cell<u64> = const { Cell::new(0) };
        /// The [`route_line`] calls since the last [`stats::reset`].
        static LINES: Cell<u64> = const { Cell::new(0) };
        /// The A\* searches since the last [`stats::reset`].
        static ASTARS: Cell<u64> = const { Cell::new(0) };
        /// The [`route_combo`](super::route::route_combo) calls.
        static COMBOS: Cell<u64> = const { Cell::new(0) };
        /// The combo calls whose input fingerprint was already seen in
        /// this run (the memoization opportunity — an estimate: the
        /// fingerprint is a hash, collisions would overcount).
        static COMBO_REPEATS: Cell<u64> = const { Cell::new(0) };
        /// The [`Grid::new`](super::grid::Grid::new) builds.
        static GRID_BUILDS: Cell<u64> = const { Cell::new(0) };
        /// The grid nodes built (xs × ys per grid).
        static GRID_NODES: Cell<u64> = const { Cell::new(0) };
        /// The weighted (phase-2) `route_combos` calls.
        static PHASE2: Cell<u64> = const { Cell::new(0) };
        /// The A\* state expansions (pops past the closed check).
        static EXPANSIONS: Cell<u64> = const { Cell::new(0) };
        /// The walk segments built by the per-expansion chain walks.
        static WALK_SEGS: Cell<u64> = const { Cell::new(0) };
        /// The combo input fingerprints seen since the last reset.
        static FINGERS: RefCell<HashSet<u64>> = RefCell::new(HashSet::new());
        /// The `seg_clear` calls.
        static SEGCLEARS: Cell<u64> = const { Cell::new(0) };
        /// The `point_clear` calls.
        static POINTCLEARS: Cell<u64> = const { Cell::new(0) };
        /// The rule-15 verdict calls inside A\*.
        static RULE15S: Cell<u64> = const { Cell::new(0) };
        /// The `hop_simple` calls inside A\*.
        static HOPS: Cell<u64> = const { Cell::new(0) };
    }

    /// Reset all counters (the start of a budget test).
    pub(crate) fn reset() {
        PASSES.with(|c| c.set(0));
        LINES.with(|c| c.set(0));
        ASTARS.with(|c| c.set(0));
        COMBOS.with(|c| c.set(0));
        COMBO_REPEATS.with(|c| c.set(0));
        GRID_BUILDS.with(|c| c.set(0));
        GRID_NODES.with(|c| c.set(0));
        PHASE2.with(|c| c.set(0));
        EXPANSIONS.with(|c| c.set(0));
        WALK_SEGS.with(|c| c.set(0));
        SEGCLEARS.with(|c| c.set(0));
        POINTCLEARS.with(|c| c.set(0));
        RULE15S.with(|c| c.set(0));
        HOPS.with(|c| c.set(0));
        FINGERS.with(|f| f.borrow_mut().clear());
    }

    /// The current counts: `(route_pass, route_line, astar)` calls.
    pub(crate) fn get() -> (u64, u64, u64) {
        (
            PASSES.with(|c| c.get()),
            LINES.with(|c| c.get()),
            ASTARS.with(|c| c.get()),
        )
    }

    pub(crate) fn note_pass() {
        PASSES.with(|c| c.set(c.get() + 1));
    }

    pub(crate) fn note_line() {
        LINES.with(|c| c.set(c.get() + 1));
    }

    pub(crate) fn note_astar() {
        ASTARS.with(|c| c.set(c.get() + 1));
    }

    /// The measurement counters: `(combos, combo_repeats, grid_builds,
    /// grid_nodes, phase2, expansions, walk_segs, seg_clears,
    /// point_clears, rule15s, hops)`.
    pub(crate) fn get_extra() -> [u64; 11] {
        [
            COMBOS.with(|c| c.get()),
            COMBO_REPEATS.with(|c| c.get()),
            GRID_BUILDS.with(|c| c.get()),
            GRID_NODES.with(|c| c.get()),
            PHASE2.with(|c| c.get()),
            EXPANSIONS.with(|c| c.get()),
            WALK_SEGS.with(|c| c.get()),
            SEGCLEARS.with(|c| c.get()),
            POINTCLEARS.with(|c| c.get()),
            RULE15S.with(|c| c.get()),
            HOPS.with(|c| c.get()),
        ]
    }

    /// Note one `seg_clear` / `point_clear` / rule-15 verdict /
    /// `hop_simple` call (the fine-grained A\* breakdown).
    pub(crate) fn note_seg_clear() {
        SEGCLEARS.with(|c| c.set(c.get() + 1));
    }
    pub(crate) fn note_point_clear() {
        POINTCLEARS.with(|c| c.set(c.get() + 1));
    }
    pub(crate) fn note_rule15() {
        RULE15S.with(|c| c.set(c.get() + 1));
    }
    pub(crate) fn note_hop() {
        HOPS.with(|c| c.set(c.get() + 1));
    }

    /// Note one `route_combo` call with its input fingerprint (the
    /// repeat estimate).
    pub(crate) fn note_combo(fingerprint: u64) {
        COMBOS.with(|c| c.set(c.get() + 1));
        let repeated = FINGERS.with(|f| !f.borrow_mut().insert(fingerprint));
        if repeated {
            COMBO_REPEATS.with(|c| c.set(c.get() + 1));
        }
    }

    /// Note one `Grid::new` build with its node count.
    pub(crate) fn note_grid(nodes: usize) {
        GRID_BUILDS.with(|c| c.set(c.get() + 1));
        GRID_NODES.with(|c| c.set(c.get() + nodes as u64));
    }

    /// Note one weighted (phase-2) `route_combos` call.
    pub(crate) fn note_phase2() {
        PHASE2.with(|c| c.set(c.get() + 1));
    }

    /// Note one A\* state expansion with its walk length.
    pub(crate) fn note_expansion(walk_segs: usize) {
        EXPANSIONS.with(|c| c.set(c.get() + 1));
        WALK_SEGS.with(|c| c.set(c.get() + walk_segs as u64));
    }
}

/// One routed line: the orthogonal polyline from the `from` rectangle's
/// edge to the `to` rectangle's edge, or `None` when the line is
/// **unroutable** (no feasible path for any edge pair — the app then
/// draws a dashed straight line between the two rectangle centers).
///
/// The polyline's first and last points are the ports on the rectangle
/// edges; the intermediate points are the bends (all segments are
/// axis-aligned; consecutive segments meet at 90°). Consecutive
/// collinear points are merged away (the path is the clean bent shape —
/// [`merge_collinear`]), so a straight connection is exactly two points.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct RoutedLine {
    /// The line's id (matches [`crate::model::Line::id`]).
    pub(crate) id: u32,
    /// The routed polyline, or `None` when unroutable.
    pub(crate) path: Option<Vec<egui::Pos2>>,
}

impl RoutedLine {
    /// An unroutable line (no path — the dashed center-to-center
    /// fallback).
    pub(crate) fn unroutable(id: u32) -> Self {
        Self { id, path: None }
    }
}

#[cfg(test)]
#[path = "../../test/routing_tests.rs"]
mod tests;
