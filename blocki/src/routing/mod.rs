//! Orthogonal line routing between the rectangles: turns the document's
//! `(squares, lines)` into routed **Manhattan polylines** satisfying the
//! user-confirmed **rule 1–16** of
//! [REQUIREMENTS.md → Routing rules](../../doc/REQUIREMENTS.md#routing-rules)
//! — hard: 1 (perpendicular exits), 2 (90° bends), 4 (no crossing), 5/6
//! (the minimum clearances), 12 (even port spacing), 14 (no bends near
//! rect edges), 15 (bundle spacing), 16 (simple path); soft: 3 (min bend
//! distance); objectives: 7 (shortest), 13 (fewest bends), 8 (centering);
//! 11 the dashed fallback; 10 the geometry-only purity; 9 removed (it
//! followed from 12/15). **This header is the canonical description of
//! the routing pipeline** — every submodule's header points here (module
//! map at the end); the function docs carry the per-item mechanics.
//!
//! Purity and determinism (rule 10): routing is a pure, deterministic
//! function of the quantized geometry — the result is *derived*, never
//! stored (saved metadata keeps only the endpoint ids and the color; ids,
//! colors and input directions never reach the router —
//! [`canonical_orientations`] fixes one canonical orientation per line,
//! the output keeps it). The geometry is first quantized to the file
//! format's grid precision ([`quantize_squares`] — exactly the geometry a
//! load rebuilds), so the display always routes the scene the save file
//! describes and a drag's sub-precision f32 accumulation can never flip
//! the routing into another basin. The fixed expansion order and the
//! total tie-breaks — the A\* heap's total order ([`Key`]), the
//! geometry-first orders with the line id the last-resort twin
//! tie-break, the strict-improvement acceptance — are the determinism:
//! no greedy fallback, no randomness, no wall-clock, no history.
//!
//! [`route_all`] splits the scene into its **line-connected components**
//! ([`line_components`] — the rects a chain of lines links) and runs the
//! pipeline below **per component** ([`route_component_with_report`]):
//! the components share nothing but the obstacle set — every rect binds
//! its clearance zone for every route, and the components routed before
//! bind their final routes as **frozen line obstacles** (clearance and
//! passability, but out of the grid's hug coordinates,
//! [`Obstacles::frozen`]) — never any search state (the rip-up budgets,
//! the candidate boards and the acceptance are component-local), so a
//! far-away component can never renumber another's grid nodes or move
//! its routes (locality). The components route in the geometry-key
//! order, the globally shortest connection first. The same loop is the
//! **cacheable driver** ([`route_all_cached`], `cache.rs`): each entry
//! (inside [`ComponentRouteCache`]) carries the component's effective
//! inputs (the quantized scene rects, its own lines, the frozen routes),
//! the routes and the **learned order** the free phase converged on — a
//! warm hit (bit-identical inputs) costs **zero router work** and
//! returns bit-identical routes *and* the same learned order (exact
//! memoization — the exactness argument lives in the `cache.rs` type
//! docs; nearest-neighbor order seeding across changed inputs is
//! deliberately rejected — rule 10). The whole-scene key [`RouteKey`]
//! ([`route_key`] — quantized geometry only) gates the driver.
//!
//! The per-component pipeline runs in phases:
//!
//! 1. **Ports** ([`PortLayout`]): every line gets a candidate port on
//!    *every* edge of *both* endpoint rectangles — the ports on a shared
//!    edge are spaced evenly along it (`(rank + 1) / (n + 1)`, ordered by
//!    the other endpoint's position along the edge, ties by line id).
//!
//! 2. **Per-line routing** ([`route_line`]): each line is routed with
//!    **A\*** over a sparse orthogonal candidate grid (the rect edges
//!    inflated by [`RECT_CLEARANCE`], the stub tips, the routed lines'
//!    coordinates ± [`LINE_CLEARANCE`] and the **rule-15 pinned
//!    coordinates** keeping the spacing-enforced corner routes
//!    reachable (`grid.rs`) with the Manhattan distance as the
//!    admissible heuristic. Routing runs in **two phases, keeping first**
//!    (rule 15 outranks rule 7/13 — the equal parallel spacing is never
//!    relaxed to shorten a route): **phase 1** searches the shortest
//!    **0-split** route (the A\* skips every hop that would leave a
//!    bundle and rejects a departing goal-tip bend,
//!    [`rule15_terminus_verdict`]), so a route leaves the bundle only
//!    when **no** bundle-keeping route exists; only then does **phase 2**
//!    run, the weighted-split search. Within a phase the result is the
//!    shortest feasible path (rule 7 — never lengthened to fulfill rule
//!    3), with the **fewest bends** among the equal-length shortest
//!    paths (rule 13), the **fewest bundle splits** among those and the
//!    **fewest rule-3 violations** among those — the A\* cost packs the
//!    tiers under each other ([`ASTAR_BEND_SCALE`],
//!    [`ASTAR_SPLIT_WEIGHT`], [`BEND_VIOLATION_WEIGHT`]; the full
//!    cascade lives in `astar.rs`). Obstacles: a path keeps
//!    [`LINE_CLEARANCE`] to every other line (rule 5 — waived for the
//!    **same-bundle** mates, which keep rule 15's spacing and rule 4's
//!    no-touching floor only) and [`RECT_CLEARANCE`] to every rect edge
//!    (rule 6 — the stub exempt from its *own* rect's zone, rule 1),
//!    never crosses one, and places no bend within [`RECT_CLEARANCE`] of
//!    a rect edge (rule 14). Every bend a hop places must also keep
//!    **rule 15** against every bend of every routed line sharing a
//!    `(rectangle, edge)` bundle with it: the distance between the two
//!    parallel **after-runs** must be exactly one of the pair's **bundle
//!    spacings** (the port distances on their shared `(rectangle, edge)`s
//!    where the ports are neighbours — the rule-12 anchor and the
//!    connected-bundle transfer targets, which may be *even smaller*) or
//!    more than every one of them (departure — legal only when
//!    mandatory); any other distance — including 0 — is illegal (the
//!    verdict mechanics, incl. the strengthened every-frame reading, live
//!    in `rule15.rs`, [`rule15`]). Every edge pair is tried; the
//!    cheapest feasible route wins, then the rule-8 **centering** pass
//!    shapes it ([`center_bends`] — never growing the route, never
//!    sliding into a bundle departure the route did not have: rule 15
//!    wins over rule 8).
//!
//! 3. **The rip-up loop** ([`route_component_ripup_with_report`],
//!    `ripup.rs`): the lines route one by one in the canonical geometry
//!    order — shortest center-to-center distance first, then the
//!    endpoint-rect geometry keys, then the line id (the base order) —
//!    through [`ripup::run_passes`], the **one** forward-pass loop the
//!    whole pipeline runs on (the repair's candidate passes of item 6
//!    ride the same runner). A line that comes back **unroutable**
//!    (every combo sealed by the lines routed before it) or routes with
//!    a rule-15 **departure** is a **conflict**: the blocker is
//!    identified within a bounded probe budget ([`BLOCKER_PROBE_CAP`]
//!    candidates, ranked geometry-first — [`unroutable_blockers`] for an
//!    unroutable line, [`departing_partners`] for a departure), and the
//!    winner R at order position j with the conflict line L at k > j
//!    triggers the **undo-and-swap**: the routing is undone in reverse
//!    down to R, R and L swap places in the order, routing resumes
//!    forward from j — recursively for new conflicts. A **swap-pair
//!    memory** guard (a swapped pair never swaps again) prevents the
//!    ping-pong; **pinned** lines read **blocker-less** — the pin, not
//!    the learned order, caused their conflict. The swap budget is
//!    [`ripup_cap`] (4 per line, floor 4); the run state rides as one
//!    [`ripup::RipupCtx`]. Every completed forward pass feeds the
//!    acceptance (item 5).
//!
//! 4. **Canonicalization** (`ripup.rs`, only when the best is
//!    non-canonical or dep-carrying): a bounded fixed point
//!    ([`MAX_CANON_ROUNDS`] rounds) — the **last completed free pass's**
//!    choices are re-spaced on a working-layout clone
//!    ([`respread_uneven_edges`] — the lines **connected** to an uneven
//!    edge move to the canonical `(rank + 1) / (n + 1)` fractions, order
//!    kept) and the free phase re-runs from the learned order. A
//!    repeating choice vector (the free dynamics cycle without a fixed
//!    point) hands over to the **pinned rounds**
//!    ([`MAX_CONVERGENCE_ROUNDS`]: lines pinned to the respread
//!    canonical edge pairs via [`route_line`]'s pin, the knocked-out
//!    lines' tried (line, rect, edge) triples banned for them alone,
//!    stopping at the first **canonical** output — a standing departure
//!    goes to the tail); the pinned rounds also run as an **epilogue**
//!    when the loop ends without any repeat and the best is still
//!    imperfect.
//!
//! 5. **Acceptance** ([`consider`]): every completed pass's and round's
//!    output is a candidate, ranked by rule-12 canonical spacing first
//!    (never displaced by a non-canonical one), then — among canonical
//!    results — by the dashed-line count, then by the rule-15 departure
//!    count ([`rule15_departures_of`] — fewer bundle departures outrank
//!    a shorter route, mirroring the keeping-first router), then by the
//!    total length. Only a **strict** improvement replaces the best.
//!
//! 6. **Dep-removal repair** ([`repair_pass`], `repair.rs`): fires only
//!    when the dynamics **struggled** — the best carries dashed lines,
//!    is non-canonical, or still has a rule-15 departure (`splits > 0`;
//!    the tail is kept because departure-driven swaps alone could not
//!    clear every departure — measured: fuzz scene 22). It re-pins pairs
//!    of lines of the best fully-routed configuration — the shared
//!    `(rectangle, edge)` groups, then the departing pairs — and
//!    re-routes each candidate pinned to its own edges through the
//!    **same** forward-pass runner at a **zero** swap budget (the
//!    conflict handling inert — one plain pass per candidate), within
//!    the per-pair-sliced budget ([`REPAIR_BUDGET`] — one pair cannot
//!    starve the others); a dep-standing fully-routed best gets the
//!    `dep_only` **second pass** from the dep picture's **own** choices
//!    ([`REPAIR_BUDGET_DEP_PASS`]). A canonical, dep-free best pays
//!    nothing.
//!
//! A line whose every edge pair fails is **unroutable** (rule 11 —
//! [`RoutedLine::path`] is `None`): the app draws it as a dashed straight
//! line between the two rectangle centers, below the rectangles.
//! Unroutable lines are not obstacles for other lines.
//!
//! The module map (one module per concern — each file's header points
//! back here): the search stack — `consts`, `canonical` (the
//! quantization, orientations and order keys), `ports`, `geometry`,
//! `obstacles`, `grid`, `astar`, `route` (the combo search and the
//! validation); the rule machinery — `rule15`, `centering` (rule 8),
//! `spacing` (rule 12); the loop — `conflict`, `ripup`, `pipeline` (the
//! whole-document driver and the acceptance), `repair`; plus `cache`,
//! the test-only `instrumentation` and `worker` (the async bridge that
//! runs the driver on a dedicated thread while the UI keeps rendering).
//! `mod.rs` holds [`RoutedLine`] and
//! re-exports the module's face, so `crate::routing::*` keeps its flat
//! namespace.
//!
//! Known approximations (documented trade-offs):
//!
//! - The candidate grid is Hanan-style but built from the rect edges ±
//!   [`RECT_CLEARANCE`] and the *routed* lines' coordinates ±
//!   [`LINE_CLEARANCE`] — a path hugging a rect **corner** diagonally is
//!   only representable on the grid's axis-aligned lines (the obstacle
//!   test reads the true Euclidean distance, so the grid is the only
//!   corner approximation left).
//! - The rule-3 violation count inside A\* is approximated per hop (a
//!   short hop that turns into its own segment counts; collinear hops
//!   merge into the run before them) — the weight is small enough
//!   ([`BEND_VIOLATION_WEIGHT`]) that it only re-orders genuinely tied
//!   routes and never overrides a real length or bend difference.
//! - The centering pass (rule 8) slides a middle segment of any path
//!   with at least three segments so the halfway point lands on a bend
//!   or a segment midpoint (the full mechanics in `centering.rs`).
//!   L-shapes have no slideable middle segment; a slide that would
//!   break a rule-15 spacing **or slide into** a bundle departure the
//!   route did not have is no candidate (rule 15 wins over rule 8) —
//!   the centering never grows the route *and* never breaks the spacing.
//! - The rule-15 **neighbouring** scope and the connected-bundle
//!   transfer read the ports of the lines routed **so far**: a line
//!   routed later whose port lands between a pair's ports on their
//!   shared edge makes the pair a non-neighbour in the final picture
//!   (the check ran while they were neighbours), and a pair that is no
//!   neighbouring pair on **any** shared `(rectangle, edge)` has no
//!   spacing reading — it is exempt (its distance follows from the
//!   neighbouring gaps, rule 12).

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
#[cfg(test)]
mod instrumentation;
mod obstacles;
mod pipeline;
mod ports;
mod repair;
mod ripup;
mod route;
mod rule15;
mod spacing;
mod worker;

use eframe::egui;
// The unit tests (`use super::*`) read the model types and the
// quantization helper through this module's scope, as they did when the
// routing lived in one file.
use crate::file_io::round2;
use crate::model::Rectangle;

// The module's face: the public API the rest of the crate consumes
// (`route_all`, `RoutedLine`) plus the items the unit tests (and the doc
// links above) reach through `super` — the pipeline is split one module
// per concern, the re-exports keep the flat `crate::routing::*` namespace
// the consumers and the tests use. The test-only work counters and timing
// buckets (`stats`/`time`) live in `instrumentation` and are re-exported
// below, keeping the `super::stats::…` / `super::time::…` call sites.
pub(crate) use astar::rule15_terminus_verdict;
pub(crate) use cache::{ComponentRouteCache, RouteKey, route_key};
pub(crate) use canonical::{
    NO_RECT_KEY, RectKey, canonical_orientations, key_cmp, quantize_squares, rect_geom_key,
};
pub(crate) use centering::{center_bends, is_centered};
pub(crate) use conflict::{BLOCKER_PROBE_CAP, departing_partners, unroutable_blockers};
pub(crate) use consts::{
    ASTAR_BEND_SCALE, ASTAR_SPLIT_WEIGHT, BEND_VIOLATION_WEIGHT, EPS, LINE_CLEARANCE,
    MIN_BEND_DIST, RECT_CLEARANCE, STUB,
};
pub(crate) use geometry::{
    DIRS, l1, on_segment, path_length, path_self_clear, point_near_rect,
    point_near_rect_edge, seg_near_rect, seg_seg_distance, segs_cross,
};
pub(crate) use grid::{Grid, Key};
pub(crate) use obstacles::{Obstacles, clearance_to};
pub(crate) use ports::{PortChoice, PortLayout, edge_normal};
pub(crate) use pipeline::{
    consider, find_center, line_components, route_all, route_all_cached,
    route_component_with_report, route_preview,
};
pub(crate) use repair::{REPAIR_BUDGET, REPAIR_BUDGET_DEP_PASS, repair_pass};
pub(crate) use ripup::{
    MAX_CANON_ROUNDS, MAX_CONVERGENCE_ROUNDS, RipupReport, ripup_cap,
    route_component_ripup_with_report,
};
pub(crate) use route::{
    merge_collinear, path_valid, route_combo, route_combos, route_line,
};
pub(crate) use rule15::{
    NO_EXIT, EdgePort, Rule15Bend, Rule15FrameBend, after_offset_of, exit_of, exit_port_spacings,
    exits_share, path_rule15_ok, port_coord_on, rule15_bend_ok, rule15_bend_verdict,
    rule15_bends_of, rule15_departing_line_pairs, rule15_departures_of, rule15_facing,
    rule15_pair_verdict, rule15_splits_of, turn_sign,
};
pub(crate) use spacing::{respread_uneven_edges, rule12_holds};
pub(crate) use worker::{RoutingJob, RoutingPoll, RoutingResult, RoutingWorker};

// The test-only instrumentation lives in its own file (extracted to
// keep the module face small); the re-export keeps every `super::stats::…`
// / `super::time::…` call site in the routing modules and every
// `crate::routing::{stats, time}` path in the tests resolving unchanged.
#[cfg(test)]
pub(crate) use instrumentation::{stats, time};
// The test-only plain-pass driver of the rip-up runner (the tests'
// "plain pass" baselines — see `plain_pass` in ripup.rs).
#[cfg(test)]
pub(crate) use ripup::plain_pass;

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
