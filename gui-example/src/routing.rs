//! Orthogonal line routing between the rectangles: turns the document's
//! `(squares, lines)` into routed **Manhattan polylines** that satisfy
//! the routing rules (perpendicular exits, 90° bends, minimum clearances
//! to rectangle edges and other lines, the soft minimum bend distance,
//! no bends near rectangle edges, deterministic shortest paths, evenly
//! spaced ports on shared edges, the parallel-line spacing preserved
//! through same-direction bends, routing independent of the routing
//! order, unroutable fallback) — the user-confirmed
//! **rule 1–15** of [REQUIREMENTS.md → Routing
//! rules](../doc/REQUIREMENTS.md#routing-rules).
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
//! physically binds it, rule 10). It runs in passes:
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
//! 2. **Routing** (`route_line` / `route_all`): the lines are routed one
//!    by one in a fixed deterministic order (shortest center-to-center
//!    distance first, ties by line id). Each line is routed with **A\***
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
//!    not come within [`LINE_CLEARANCE`] of any other line (rule 5) or
//!    within [`RECT_CLEARANCE`] of any rectangle edge (rule 6 — the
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
//! 3. **The dashed-line retry** (the recovery step of [`route_all`]): a
//!    pass whose greedy order **walls a line in** — every combo sealed by
//!    the lines routed before it — dashes it. The pass is then re-run with
//!    the dashed lines routed **first** (before the walls exist) and the
//!    retry cascades: each retry's own dashed lines join the promoted
//!    front (bounded by the line count, the promoted set only grows). The
//!    result with the fewest dashed lines stands (ties keep the earlier
//!    pass). The promoted lines are the geometry's own dashed lines —
//!    never an input (rule 10); a pass with no dashed lines pays nothing.
//!
//! 4. **Rule-12 re-spacing** (`respread_uneven_edges`): the slots are
//!    spaced among all the lines that *could* land on an edge, so an
//!    edge whose slots not every candidate used comes out unevenly
//!    spaced for the lines actually **connected** to it. After each
//!    pass, every such edge is found and its connected lines re-spaced
//!    to the canonical `(rank + 1) / (n + 1)` fractions (equal gaps and
//!    equal end margins — a lone connected line at the edge midpoint;
//!    order along the edge kept), and everything is re-routed —
//!    repeated until the spacing is stable or [`MAX_ROUTING_PASSES`] is
//!    reached.
//!
//! 5. **Convergence** (the cycle-breaking step of [`route_all`]): the
//!    re-spacing moves ports, which can flip a line's cheapest edge and
//!    change the groups — a scene whose spacing keeps flip-flopping has
//!    no fixed point. When a pass's edge choices repeat an earlier
//!    pass's, [`route_all`] alternates **pinned** rounds (every line
//!    pinned to its group's canonical ports) with **free** rounds, and
//!    bans the (line, rectangle, edge) triples of the lines a pinned
//!    round knocked out — those lines re-route over another edge instead
//!    of re-joining the contested one; the bans are scoped to the
//!    knocked-out line, so the contested edges stay open to the other
//!    lines. The rounds repeat until one output holds rule 12 (bounded
//!    by [`CONVERGENCE_ROUNDS`], deterministic). The same rounds run as
//!    an **epilogue** after the pass loop when the loop ended without
//!    any repeat — the free dynamics *wandered* (or settled on a
//!    non-canonical fixed point) — and the best is not canonical: the
//!    pinned dynamics then still get their chance to surface the
//!    canonical arrangement the acceptance prefers.
//!
//! 6. **Acceptance & repair** ([`consider`], [`repair_pass`]): every
//!    pass's and round's output is a candidate for the returned result,
//!    ranked by rule-12 canonical spacing first (a canonical result is
//!    never displaced by a non-canonical one), then — among canonical
//!    results — by the dashed-line count, then by the total length. When
//!    the best is still imperfect (fully routed but non-canonical, or
//!    canonical but dashing lines), or the best still carries a rule-15
//!    departure, a bounded **repair** re-pins pairs of lines — the pairs
//!    sharing a group of the best fully-routed configuration, then the
//!    pairs carrying the departure (candidates in the router's own
//!    trial-bound order, the budget sliced per pair so one pair cannot
//!    starve the others), re-routes them on the re-spaced board, and
//!    takes the first fully-routed canonical candidate it finds
//!    ([`REPAIR_BUDGET`], deterministic, no randomness).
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
//!   length) centers the middle segment of 3-segment (Z) paths; L-shapes
//!   have no free bend, and longer paths keep their A\* bends. A centering
//!   slide that would break a rule-15 spacing **or slide into** a bundle
//!   departure the route did not have is no candidate (rule 15 wins over
//!   rule 8) — the centering never grows the route *and* never breaks the
//!   spacing.
//! - The rule-15 **neighbouring** scope and the connected-bundle transfer
//!   read the ports of the lines routed **so far**: a line routed later
//!   whose port lands between a pair's ports on their shared edge makes
//!   the pair a non-neighbour in the final picture (the check ran while
//!   they were neighbours), and a pair that is no neighbouring pair on
//!   **any** shared `(rectangle, edge)` has no spacing reading — it is
//!   exempt (its distance follows from the neighbouring gaps, rule 12).

use eframe::egui;

use crate::file_io::round2;
use crate::model::{Line, Rectangle};

/// Test-only work counters: how much routing work a call costs, in
/// calls (not microseconds — deterministic, no wall-clock flakiness).
/// Thread-local, so parallel tests never mix their counts; the budget
/// regression test in `routing_tests.rs` resets, runs one `route_all`
/// and asserts the work stays within the bound. The production build
/// compiles all of this away.
#[cfg(test)]
pub(crate) mod stats {
    use std::cell::Cell;

    thread_local! {
        /// The [`route_pass`] calls since the last [`stats::reset`].
        static PASSES: Cell<u64> = const { Cell::new(0) };
        /// The [`route_line`] calls since the last [`stats::reset`].
        static LINES: Cell<u64> = const { Cell::new(0) };
        /// The A\* searches since the last [`stats::reset`].
        static ASTARS: Cell<u64> = const { Cell::new(0) };
    }

    /// Reset all three counters (the start of a budget test).
    pub(crate) fn reset() {
        PASSES.with(|c| c.set(0));
        LINES.with(|c| c.set(0));
        ASTARS.with(|c| c.set(0));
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
}

/// The minimum clearance a routed line keeps to every **other line**
/// (rule 5, SVG units): a path may not come closer than this to any
/// already-routed line, and may never cross or overlap one.
pub(crate) const LINE_CLEARANCE: f32 = 1.0;

/// The minimum clearance a routed line keeps to every **rectangle
/// edge** (rule 6, SVG units): a path may not come closer than this to
/// any rectangle — the rect plus its clearance zone, read as a
/// **Euclidean distance** ([`seg_near_rect`]/[`point_near_rect`]), not
/// as an inflated box — and may never cross an edge. The one exception
/// is the connecting stub leaving a port on the rectangle's own edge
/// (rule 1 — the line must touch that edge). Rule 14 uses the same
/// distance for bends: no bend sits within this much of any rectangle
/// edge.
pub(crate) const RECT_CLEARANCE: f32 = 5.0;

/// The minimum distance between two bends (rule 3, SVG units) —
/// **soft**: per rule 7 a route is never lengthened to fulfill it, so
/// the constraint only breaks ties between otherwise equal routes (see
/// [`BEND_VIOLATION_WEIGHT`] and the A\* cost).
pub(crate) const MIN_BEND_DIST: f32 = 5.0;

/// The length of a line's **stub**: the fixed first (and last) segment
/// from the port on the rectangle's edge, straight out along the edge
/// normal, to the first grid node (the stub tip). It is longer than the
/// rectangle clearance ([`RECT_CLEARANCE`] + [`LINE_CLEARANCE`]) so the
/// stub tip always sits strictly outside the rectangle's clearance
/// zone — and at least [`MIN_BEND_DIST`] from the edge, so a bend right
/// at the tip still satisfies rule 14.
pub(crate) const STUB: f32 = RECT_CLEARANCE + LINE_CLEARANCE;

/// Tolerance for the clearance comparisons: a distance of exactly the
/// required clearance (two parallel stubs in adjacent slots, a segment
/// grazing a rectangle's clearance zone, a bend [`RECT_CLEARANCE`] from
/// an edge) counts as *clear* — the rule is "at least this much", and
/// float arithmetic must not reject the exactly-allowed case.
const EPS: f32 = 1e-3;

/// The A\* cost packs the bend count into the path length: the cost is
/// `length * ASTAR_BEND_SCALE + bends`, so a bend outweighs any length
/// difference below `1 / ASTAR_BEND_SCALE` — far outside the float
/// noise of equal-length staircases, well inside the router's tie band
/// — while the length still dominates any real difference (rule 13's
/// fewest bends never beat a meaningfully shorter path). The scale
/// must exceed the largest possible bend count with room for the
/// length noise (a path bends at most a few dozen times; the noise
/// stays under ~0.1 scaled units).
const ASTAR_BEND_SCALE: f32 = 1000.0;

/// The tie-break weight of a rule-3 violation in the A\* cost (rule 3
/// is soft — rule 7): every hop shorter than [`MIN_BEND_DIST`] that
/// forms its own segment adds this much, so among the routes that tie
/// on length **and** bend count the one with fewer rule-3 violations
/// wins — while the weight stays far below the bend weight (a bend
/// outweighs a hundred violations) and below any real length
/// difference, so a violation never lengths or complicates a route
/// (the constraint only re-orders ties).
const BEND_VIOLATION_WEIGHT: f32 = 0.01;

/// The A\* cost weight of one bundle split (rule 15's outcome-2 departure):
/// a split outweighs any realistic count of rule-3 violations (0.01 each)
/// and is outweighed by the bend count (1 each) — the cascade order
/// length ≫ bends ≫ splits ≫ violations. Ties at pathological counts fall
/// back to the deterministic heap order, as the existing scales do.
const ASTAR_SPLIT_WEIGHT: f32 = 0.1;

/// The outward normal of an edge (index order shared with the port
/// layout: 0 = left, 1 = right, 2 = bottom, 3 = top; y grows downward).
fn edge_normal(edge: usize) -> (f32, f32) {
    match edge {
        0 => (-1.0_f32, 0.0_f32),
        1 => (1.0_f32, 0.0_f32),
        2 => (0.0_f32, 1.0_f32),
        3 => (0.0_f32, -1.0_f32),
        _ => unreachable!("edge indices are 0..=3"),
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
    /// The line's id (matches [`Line::id`]).
    pub(crate) id: u32,
    /// The routed polyline, or `None` when unroutable.
    pub(crate) path: Option<Vec<egui::Pos2>>,
}

impl RoutedLine {
    /// An unroutable line (no path — the dashed center-to-center
    /// fallback).
    fn unroutable(id: u32) -> Self {
        Self { id, path: None }
    }
}

/// Quantize every square's center and size onto the grid precision the
/// file format stores: the geometry a load rebuilds from the saved file.
/// Computed exactly the way the metadata writer and reader round-trip it
/// — the writer emits [`round2`](crate::file_io::round2) of
/// `r.rect().min.x`/`r.rect().width()` (f64 arithmetic, 2 decimals), the
/// reader rebuilds `center = x̂ + ŵ/2` (f32 arithmetic) from those values
/// ([`parse_rectangles`](crate::file_io::parse_rectangles)) — so the
/// quantized scene is **bit-identical** to the loaded one.
///
/// The router quantizes its input this way ([`route_all`]), so the
/// display always routes the scene the save file describes: a drag's
/// sub-`0.01` f32 accumulation (which moves a rectangle by up to ~0.005
/// units around a stored value) can never flip the routing into another
/// basin, and the picture matches the reloaded one at every placement.
/// The quantization is idempotent on loaded scenes (their rounded values
/// are fixed points of the round-trip).
fn quantize_squares(squares: &[Rectangle]) -> Vec<Rectangle> {
    squares
        .iter()
        .map(|r| {
            let rect = r.rect();
            // The writer's `round2` (f64) then the reader's `as f32`
            // cast — the exact stored geometry, see [`round2`].
            let w = round2(rect.width() as f64) as f32;
            let h = round2(rect.height() as f64) as f32;
            Rectangle {
                center: egui::pos2(
                    round2(rect.min.x as f64) as f32 + w / 2.0,
                    round2(rect.min.y as f64) as f32 + h / 2.0,
                ),
                size: egui::vec2(w, h),
                ..*r
            }
        })
        .collect()
}

/// One line's candidate port on one edge of one of its endpoint
/// rectangles: the point on the edge, the outward normal, and the stub
/// tip (the port pushed [`STUB`] units along the normal — the first node
/// of the routed path, guaranteed outside the rectangle's clearance
/// zone).
#[derive(Clone, Copy, PartialEq, Debug)]
struct Port {
    /// The edge the port sits on (0 = left, 1 = right, 2 = bottom,
    /// 3 = top).
    edge: usize,
    /// The port point on the rectangle's edge.
    point: egui::Pos2,
    /// The stub tip: `point + normal * STUB`.
    tip: egui::Pos2,
}

impl Port {
    /// The port on edge `edge` of `r` at the even-slot `fraction` along
    /// the edge (0 = the edge's start corner, 1 = its end corner).
    fn new(r: &Rectangle, edge: usize, fraction: f32) -> Self {
        let rect = r.rect();
        let point = match edge {
            0 => egui::pos2(rect.min.x, rect.min.y + fraction * rect.height()),
            1 => egui::pos2(rect.max.x, rect.min.y + fraction * rect.height()),
            2 => egui::pos2(rect.min.x + fraction * rect.width(), rect.max.y),
            3 => egui::pos2(rect.min.x + fraction * rect.width(), rect.min.y),
            _ => unreachable!("edge indices are 0..=3"),
        };
        let (nx, ny) = edge_normal(edge);
        Self {
            edge,
            point,
            tip: egui::pos2(point.x + nx * STUB, point.y + ny * STUB),
        }
    }
}

/// The four candidate ports of one line on one endpoint rectangle — one
/// per edge, spaced evenly along each edge among the lines that touch
/// that rectangle (see [`PortLayout`]).
#[derive(Clone, Copy, Debug)]
struct LinePorts {
    /// The line's id.
    line_id: u32,
    /// The ports on the `from` rectangle (indexed by edge).
    from: [Port; 4],
    /// The ports on the `to` rectangle (indexed by edge).
    to: [Port; 4],
}

/// One line's slot on one edge of one rectangle: the sort key (the
/// other endpoint's **full** center, along the edge's axis first — the
/// geometry-only discriminator, rule 10), the line's id (the tie-break
/// among true twins) and the resolved port.
struct SlotPort {
    key: (f32, f32),
    line_id: u32,
    port: Port,
}

/// The port layout: every line's candidate port on every edge of both
/// endpoint rectangles, spaced evenly along each shared edge.
///
/// Built once per routing pass over a document snapshot (`squares`,
/// `lines`) and queried per line: [`PortLayout::ports_of`] resolves a
/// line's four ports on each endpoint rectangle in O(log L).
///
/// A line whose endpoint rectangle is missing from `squares` gets `None`
/// (the line is skipped — the same contract the old `LineEndpointLayout`
/// had).
pub(crate) struct PortLayout {
    /// The resolved ports per line, sorted by line id — the
    /// O(log L) [`PortLayout::ports_of`] lookup.
    by_line: Vec<LinePorts>,
}

impl PortLayout {
    /// Build the port layout for `lines` over `squares`: every line that
    /// touches two existing rectangles lands one slot on **every** edge
    /// of **both** endpoint rectangles (the router picks the edge pair;
    /// the slots keep the ports of lines sharing an edge evenly spaced —
    /// equal bundle spacing, among all the *candidate* lines — the rule-12
    /// even spacing among the lines actually **connected** to an edge is
    /// enforced by [`respread_uneven_edges`], which moves the ports and
    /// re-routes). A line with a missing endpoint rectangle is skipped
    /// (its `ports_of` query returns `None`).
    pub(crate) fn new(squares: &[Rectangle], lines: &[Line]) -> Self {
        let mut rects: Vec<&Rectangle> = squares.iter().collect();
        rects.sort_by_key(|a| a.id);
        // Per rectangle, per edge: the lines landing a slot on that
        // edge, sorted by (key, line id), with the even-slot fraction
        // resolved into the port.
        let mut slots: Vec<[Vec<SlotPort>; 4]> = Vec::with_capacity(rects.len());
        for a in &rects {
            let mut per_edge: [Vec<SlotPort>; 4] = Default::default();
            for line in lines {
                let other_id = match (line.from, line.to) {
                    (f, t) if f == a.id => t,
                    (f, t) if t == a.id => f,
                    _ => continue,
                };
                let Some(other) = rects
                    .binary_search_by(|s| s.id.cmp(&other_id))
                    .ok()
                    .map(|i| rects[i])
                else {
                    continue;
                };
                // The slot key: the other rectangle's **full** center —
                // along the edge's axis first (the rule the old
                // facing-edge layout used), the other coordinate as the
                // tie-break. Two different rectangles tie only when they
                // share their whole center (degenerate), so a relabeling
                // of the line ids only swaps true twins (the picture is
                // invariant — rule 10).
                for (edge, list) in per_edge.iter_mut().enumerate() {
                    let key = match edge {
                        0 | 1 => (other.center.y, other.center.x),
                        _ => (other.center.x, other.center.y),
                    };
                    list.push(SlotPort {
                        key,
                        line_id: line.id,
                        port: Port::new(a, edge, 0.0), // fraction filled below
                    });
                }
            }
            for (edge, list) in per_edge.iter_mut().enumerate() {
                list.sort_by(|x, y| {
                    x.key
                        .0
                        .total_cmp(&y.key.0)
                        .then(x.key.1.total_cmp(&y.key.1))
                        .then(x.line_id.cmp(&y.line_id))
                });
                let n = list.len();
                for (rank, slot) in list.iter_mut().enumerate() {
                    let fraction = (rank + 1) as f32 / (n + 1) as f32;
                    slot.port = Port::new(a, edge, fraction);
                }
            }
            slots.push(per_edge);
        }
        // The per-line resolution: for every line with both endpoints
        // present, its four ports on each endpoint rectangle.
        let mut by_line: Vec<LinePorts> = Vec::new();
        for line in lines {
            let (Some(fa), Some(ti)) = (
                rects.binary_search_by(|s| s.id.cmp(&line.from)).ok(),
                rects.binary_search_by(|s| s.id.cmp(&line.to)).ok(),
            ) else {
                continue;
            };
            let mut from = [Port::new(rects[fa], 0, 0.5); 4];
            let mut to = [Port::new(rects[ti], 0, 0.5); 4];
            for edge in 0..4_usize {
                from[edge] = slot_port(&slots[fa][edge], line.id)
                    .unwrap_or_else(|| Port::new(rects[fa], edge, 0.5));
                to[edge] = slot_port(&slots[ti][edge], line.id)
                    .unwrap_or_else(|| Port::new(rects[ti], edge, 0.5));
            }
            by_line.push(LinePorts {
                line_id: line.id,
                from,
                to,
            });
        }
        by_line.sort_by_key(|lp| lp.line_id);
        Self { by_line }
    }

    /// `line_id`'s ports on its `from` and `to` rectangles, or `None`
    /// when the line (or an endpoint rectangle) is missing from the
    /// snapshot — O(log L).
    fn ports_of(&self, line_id: u32) -> Option<&LinePorts> {
        self.by_line
            .binary_search_by(|lp| lp.line_id.cmp(&line_id))
            .ok()
            .map(|i| &self.by_line[i])
    }
}

/// The slot of `line_id` in a sorted edge list, or `None` when the line
/// has no slot on that edge.
fn slot_port(slots: &[SlotPort], line_id: u32) -> Option<Port> {
    slots.iter().find(|s| s.line_id == line_id).map(|s| s.port)
}

// ---------------------------------------------------------------------------
// Geometry helpers (the obstacle tests)
// ---------------------------------------------------------------------------

/// True when the closed segment `p`–`q` violates the rectangle clearance
/// of the **solid** rect `r`: it crosses the rect itself, or comes within
/// [`RECT_CLEARANCE`] of it — rule 6's clearance read as the true
/// Euclidean distance. The obstacle is the rect plus its clearance zone
/// (the rect Minkowski-summed with the clearance disc), **not** the
/// rect's inflated box: a segment turning in a corner quadrant at
/// Euclidean ≥ `RECT_CLEARANCE` from the rect stays clear even when its
/// AABB sits inside the inflated box. The test is
/// `hypot(gap_x, gap_y) < RECT_CLEARANCE − EPS`, `gap_x`/`gap_y` the
/// per-axis gaps between the segment's AABB and the solid rect (0 where
/// an axis overlaps): for an **axis-aligned** segment outside the solid
/// rect this *is* the Euclidean distance from the segment to the rect
/// (and to its edges); a diagonal segment's AABB gaps understate that
/// distance, so the test can only over-report violations for it (never
/// under-report — and the router only feeds it axis-aligned segments).
/// The grazing convention holds: a segment exactly `RECT_CLEARANCE` away
/// counts as clear (the [`EPS`] sits on the violation side).
fn seg_near_rect(p: egui::Pos2, q: egui::Pos2, r: egui::Rect) -> bool {
    // Crossing the solid rect itself is always a violation.
    if seg_hits_aabb(p, q, r.min.to_vec2(), r.max.to_vec2()) {
        return true;
    }
    let gap_x = (r.min.x - p.x.max(q.x)).max(p.x.min(q.x) - r.max.x).max(0.0);
    let gap_y = (r.min.y - p.y.max(q.y)).max(p.y.min(q.y) - r.max.y).max(0.0);
    gap_x.hypot(gap_y) < RECT_CLEARANCE - EPS
}

/// True when the point `p` violates the rectangle clearance of the
/// **solid** rect `r` as a grid node (a bend the path may stand on): it
/// lies strictly inside the rect itself, or within [`RECT_CLEARANCE`] of
/// one of its edges ([`point_near_rect_edge`] — rule 14's distance
/// read). The inside clause keeps the nodes deep inside a large rect
/// illegal — [`point_near_rect_edge`] alone would pass a point ≥
/// `RECT_CLEARANCE` from every edge that still sits **inside** the rect.
fn point_near_rect(p: egui::Pos2, r: egui::Rect) -> bool {
    (p.x > r.min.x && p.x < r.max.x && p.y > r.min.y && p.y < r.max.y)
        || point_near_rect_edge(p, r)
}

/// The slab test: true when the closed segment `p`–`q` intersects the
/// axis-aligned box `[min, max]` (touching the boundary counts).
fn seg_hits_aabb(p: egui::Pos2, q: egui::Pos2, min: egui::Vec2, max: egui::Vec2) -> bool {
    let d = egui::vec2(q.x - p.x, q.y - p.y);
    let mut tmin = 0.0_f32;
    let mut tmax = 1.0_f32;
    for i in 0..2 {
        let (p_i, d_i, lo, hi) = if i == 0 {
            (p.x, d.x, min.x, max.x)
        } else {
            (p.y, d.y, min.y, max.y)
        };
        if d_i.abs() < f32::EPSILON {
            if p_i < lo || p_i > hi {
                return false;
            }
        } else {
            let t1 = (lo - p_i) / d_i;
            let t2 = (hi - p_i) / d_i;
            tmin = tmin.max(t1.min(t2));
            tmax = tmax.min(t1.max(t2));
            if tmin > tmax {
                return false;
            }
        }
    }
    true
}

/// The Euclidean distance between the two segments `p1`–`q1` and
/// `p2`–`q2`: 0 when they intersect (or touch), otherwise the minimum of
/// the four endpoint-to-segment distances (the exact segment distance in
/// 2D for non-intersecting segments).
fn seg_seg_distance(p1: egui::Pos2, q1: egui::Pos2, p2: egui::Pos2, q2: egui::Pos2) -> f32 {
    if segs_cross(p1, q1, p2, q2) {
        return 0.0_f32;
    }
    crate::model::point_segment_distance(p1, p2, q2)
        .min(crate::model::point_segment_distance(q1, p2, q2))
        .min(crate::model::point_segment_distance(p2, p1, q1))
        .min(crate::model::point_segment_distance(q2, p1, q1))
}

/// True when the segments `p1`–`q1` and `p2`–`q2` cross or touch (the
/// straddle orientation test plus the on-segment touching cases).
fn segs_cross(p1: egui::Pos2, q1: egui::Pos2, p2: egui::Pos2, q2: egui::Pos2) -> bool {
    let d1 = cross(p2, q2, p1);
    let d2 = cross(p2, q2, q1);
    let d3 = cross(p1, q1, p2);
    let d4 = cross(p1, q1, q2);
    if ((d1 > 0.0) != (d2 > 0.0)) && ((d3 > 0.0) != (d4 > 0.0)) {
        return true;
    }
    // Touching cases (an endpoint of one segment lying on the other):
    (d1.abs() < EPS && on_segment(p1, p2, q2))
        || (d2.abs() < EPS && on_segment(q1, p2, q2))
        || (d3.abs() < EPS && on_segment(p2, p1, q1))
        || (d4.abs() < EPS && on_segment(q2, p1, q1))
}

/// True when the point `p` lies on the segment `a`–`b` (within [`EPS`]).
fn on_segment(p: egui::Pos2, a: egui::Pos2, b: egui::Pos2) -> bool {
    p.x >= a.x.min(b.x) - EPS
        && p.x <= a.x.max(b.x) + EPS
        && p.y >= a.y.min(b.y) - EPS
        && p.y <= a.y.max(b.y) + EPS
}

/// The 2D cross product of `b - a` and `c - a` (the orientation test).
fn cross(a: egui::Pos2, b: egui::Pos2, c: egui::Pos2) -> f32 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// True when the two axis-aligned closed segments `p`–`q` and `r`–`s`
/// intersect or touch anywhere (the interval-overlap read: parallel
/// segments on one line whose spans overlap, a crossing pair whose
/// coordinates meet — touching counts, the distance-0 reads rule 16's
/// T-touch ban).
fn seg_touches(p: egui::Pos2, q: egui::Pos2, r: egui::Pos2, s: egui::Pos2) -> bool {
    let p_vert = (p.x - q.x).abs() < EPS;
    let r_vert = (r.x - s.x).abs() < EPS;
    if p_vert && r_vert {
        // Both vertical: one line, overlapping spans.
        (p.x - r.x).abs() < EPS
            && p.y.min(q.y) <= r.y.max(s.y) + EPS
            && r.y.min(s.y) <= p.y.max(q.y) + EPS
    } else if !p_vert && !r_vert {
        // Both horizontal: one line, overlapping spans.
        (p.y - r.y).abs() < EPS
            && p.x.min(q.x) <= r.x.max(s.x) + EPS
            && r.x.min(s.x) <= p.x.max(q.x) + EPS
    } else {
        // One vertical, one horizontal: the crossing point must lie on
        // both segments.
        let (vx, vy0, vy1) = if p_vert {
            (p.x, p.y.min(q.y), p.y.max(q.y))
        } else {
            (r.x, r.y.min(s.y), r.y.max(s.y))
        };
        let (hy, hx0, hx1) = if p_vert {
            (r.y, r.x.min(s.x), r.x.max(s.x))
        } else {
            (p.y, p.x.min(q.x), p.x.max(q.x))
        };
        vx >= hx0 - EPS && vx <= hx1 + EPS && hy >= vy0 - EPS && hy <= vy1 + EPS
    }
}

/// Rule 16: true when the polyline `path` is a **simple** path — it
/// never crosses or touches itself, its own stubs (the first and last
/// segments, the rectangle connections) included. Every pair of
/// segments is scanned: adjacent segments may share only their common
/// endpoint (a collinear overlap — the walk retracing itself — is not
/// that), every other pair must neither intersect nor touch (a T-touch,
/// an endpoint of one run landing inside another run, is illegal — the
/// distance between a line and itself is 0, and rules 4/5/6 never read
/// a line against its own runs). The segments are axis-aligned (the
/// router's invariant), so the test is the interval-overlap read
/// [`seg_touches`].
fn path_self_clear(path: &[egui::Pos2]) -> bool {
    let n = path.len();
    if n < 2 {
        return true;
    }
    for i in 0..n - 1 {
        let (p, q) = (path[i], path[i + 1]);
        for j in (i + 1)..(n - 1) {
            let (r, s) = (path[j], path[j + 1]);
            if j == i + 1 {
                // Adjacent: the shared endpoint is legal; only a
                // collinear overlap over a positive length is not (the
                // spike-back the search's U-turn skip never places —
                // the test keeps the helper honest on any path).
                let both_vert = (p.x - q.x).abs() < EPS && (r.x - s.x).abs() < EPS;
                let both_horiz = (p.y - q.y).abs() < EPS && (r.y - s.y).abs() < EPS;
                if both_vert && (p.x - r.x).abs() < EPS {
                    let lo = p.y.min(q.y).max(r.y.min(s.y));
                    let hi = p.y.max(q.y).min(r.y.max(s.y));
                    if hi > lo + EPS {
                        return false;
                    }
                } else if both_horiz && (p.y - r.y).abs() < EPS {
                    let lo = p.x.min(q.x).max(r.x.min(s.x));
                    let hi = p.x.max(q.x).min(r.x.max(s.x));
                    if hi > lo + EPS {
                        return false;
                    }
                }
                continue;
            }
            if seg_touches(p, q, r, s) {
                return false;
            }
        }
    }
    true
}

/// The search-side rule-16 test of one candidate hop `p`→`q` (the A\*
/// hop placement): the hop must not cross or touch the walk so far
/// (`walk_segs`, in walk order — the expanding state's cached segments)
/// or either stub (`stub_a_seg` the port→tip start stub,
/// `stub_b_seg` the tip→port goal stub). The adjacency exemptions
/// mirror [`path_self_clear`]: the walk's **last** segment ends at the
/// hop's start point `p` (the hop continues it — skipped); the **first**
/// hop starts at the first stub's tip (skipping the start stub — it can
/// touch only there: the retrace direction is ruled out by the U-turn
/// skip and the outward continuation shares only the tip); the hop
/// **into the goal** ends at the last stub's tip (skipping the goal
/// stub — the arrival connection; a hop that would overlap it comes
/// from the port side, arrives in the ruled-out arrival direction, and
/// its escapes touch the stub and die here). Everything else is the
/// [`seg_touches`] read: a crossing **or a touch** (the distance-0
/// T-touch) rules the hop out.
fn hop_simple(
    walk_segs: &[(egui::Pos2, egui::Pos2)],
    stub_a_seg: [egui::Pos2; 2],
    stub_b_seg: [egui::Pos2; 2],
    p: egui::Pos2,
    q: egui::Pos2,
    first: bool,
    into_goal: bool,
) -> bool {
    let n = walk_segs.len();
    for (i, &(a, b)) in walk_segs.iter().enumerate() {
        if i + 1 == n {
            break; // the last segment ends at `p` — adjacent, legal
        }
        if seg_touches(p, q, a, b) {
            return false;
        }
    }
    if !first && seg_touches(p, q, stub_a_seg[0], stub_a_seg[1]) {
        return false;
    }
    if !into_goal && seg_touches(p, q, stub_b_seg[0], stub_b_seg[1]) {
        return false;
    }
    true
}

// ---------------------------------------------------------------------------
// The router
// ---------------------------------------------------------------------------

/// The obstacle set one line is routed against: every rectangle (rule 6:
/// the line may not come within [`RECT_CLEARANCE`] of any rectangle
/// edge — the rect read as a **Euclidean distance**, [`seg_near_rect`],
/// not as an inflated box) and the polylines of the already-routed lines
/// (rule 5: a line may not come within [`LINE_CLEARANCE`] of another
/// line, and may never cross or overlap one). Unroutable lines are
/// **not** obstacles.
///
/// The obstacle geometry is **precomputed once per construction** (the
/// per-node ray scan of the A\* runs it thousands of times per route):
/// the routed polylines flattened into segments — the segment-distance
/// test runs only when the hop's and the segment's AABBs are not
/// separated by at least the clearance on either axis (the
/// separating-axis gap proves the distance, so the pruned pairs are
/// exactly the clear ones — the test result is unchanged). The
/// rectangle test runs per rectangle behind a separating-axis prefilter
/// of the same kind (a gap ≥ the clearance on either axis proves the
/// Euclidean distance ≥ the clearance).
struct Obstacles<'a> {
    /// Every rectangle of the document.
    rects: &'a [Rectangle],
    /// The routable lines routed so far, in routing order: their raw
    /// polyline (port → stub tip → bends → stub tip → port).
    routed: &'a [(u32, Vec<egui::Pos2>)],
    /// The rule-15 bend table of the routed lines ([`rule15_bends_of`],
    /// built incrementally as the lines route): the flat bend list the
    /// rule-15 checks read.
    bends: &'a [Rule15Bend],
    /// The routed lines' **ports per `(rectangle, edge)`** — the along-edge
    /// coordinates ([`port_coord_on`]) of every routed line's two ports on
    /// each `(rectangle, edge)` they sit on: the port set rule 15's
    /// **neighbouring** scope reads (no other port of the edge sits strictly
    /// between a pair's ports — rule 15's options apply per neighbouring
    /// pair only; the distances of non-neighbouring members follow from the
    /// equal neighbouring gaps, rule 12). Built once here (the routed list
    /// only grows), the candidate line's own port is checked against it.
    edge_ports: Vec<((u32, usize), Vec<f32>)>,
    /// The routed polylines flattened into their segments, each with
    /// its AABB — the [`seg_clear`] pre-filter (see there).
    segs: Vec<RoutedSeg>,
    /// The number of **leading** `routed` entries that are frozen
    /// carryover routes — the final routes of the components routed
    /// before this one in [`route_all`]. They bind their clearance and
    /// their passability like any routed line, but they never join the
    /// grid's hug coordinates: the grid of this component's search
    /// stays the grid of the component alone, so a far-away frozen
    /// route cannot renumber the nodes and shift the tie-breaks of
    /// this component's picture (the components are line-disconnected,
    /// so the frozen routes share no rectangle — and no bundle — with
    /// this component's lines anyway).
    frozen: usize,
}

/// One flattened routed segment with its axis-aligned bounding box —
/// the [`Obstacles::seg_clear`] pre-filter's pair.
struct RoutedSeg {
    /// The segment's endpoints.
    a: egui::Pos2,
    /// The segment's other endpoint.
    b: egui::Pos2,
    /// The AABB's min/max corners (x0, y0, x1, y1).
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
}

impl<'a> Obstacles<'a> {
    /// Build the obstacle set: the flattened routed segments (see the
    /// struct docs). `frozen` is the number of leading `routed` entries
    /// that are frozen carryover routes (see the field docs) — they bind
    /// their clearance like any routed line, but they stay out of the
    /// grid's hug coordinates; [`route_pass`] passes the component's
    /// frozen count, the unit tests pass 0.
    fn new(
        rects: &'a [Rectangle],
        routed: &'a [(u32, Vec<egui::Pos2>)],
        bends: &'a [Rule15Bend],
        frozen: usize,
    ) -> Self {
        let mut segs = Vec::new();
        let mut edge_ports: Vec<((u32, usize), Vec<f32>)> = Vec::new();
        for (_, poly) in routed {
            for w in poly.windows(2) {
                let (a, b) = (w[0], w[1]);
                segs.push(RoutedSeg {
                    a,
                    b,
                    x0: a.x.min(b.x),
                    y0: a.y.min(b.y),
                    x1: a.x.max(b.x),
                    y1: a.y.max(b.y),
                });
            }
            // The line's two ports on their `(rectangle, edge)`s — the
            // rule-15 neighbouring scope's port set.
            for port in [poly[0], poly[poly.len() - 1]] {
                if let Some(exit) = exit_of(port, rects) {
                    match edge_ports.iter_mut().find(|(k, _)| *k == exit) {
                        Some((_, v)) => v.push(port_coord_on(exit.1, port)),
                        None => edge_ports.push((exit, vec![port_coord_on(exit.1, port)])),
                    }
                }
            }
        }
        Self {
            rects,
            routed,
            bends,
            edge_ports,
            segs,
            frozen,
        }
    }

    /// True when the segment `p`–`q` may carry routed line: at least
    /// [`RECT_CLEARANCE`] from every rectangle — the Euclidean-distance
    /// read [`seg_near_rect`] — and at least [`LINE_CLEARANCE`] away
    /// from every routed polyline.
    fn seg_clear(&self, p: egui::Pos2, q: egui::Pos2) -> bool {
        // The rectangles: the separating-axis prefilter first — a gap
        // of at least the clearance between the hop's AABB and the rect
        // on either axis proves the Euclidean distance ≥ the clearance
        // (a violation needs hypot(gap_x, gap_y) < the clearance) — so
        // the exact distance test only runs on the rects that can
        // matter.
        let (hx0, hx1) = (p.x.min(q.x), p.x.max(q.x));
        let (hy0, hy1) = (p.y.min(q.y), p.y.max(q.y));
        if self.rects.iter().any(|r| {
            let rect = r.rect();
            let gap_x = (rect.min.x - hx1).max(hx0 - rect.max.x);
            let gap_y = (rect.min.y - hy1).max(hy0 - rect.max.y);
            gap_x.max(gap_y) < RECT_CLEARANCE - EPS && seg_near_rect(p, q, rect)
        }) {
            return false;
        }
        // The routed lines: the flattened segments with the separating-
        // axis pre-filter — a gap of at least the clearance between the
        // hop's and the segment's AABBs on either axis proves the two
        // segments at least that far apart (the Euclidean distance is
        // never smaller than the axis gaps), so the pruned pairs are
        // exactly the clear ones and the test result is unchanged.
        self.segs.iter().all(|s| {
            let gap_x = (s.x0 - hx1).max(hx0 - s.x1);
            let gap_y = (s.y0 - hy1).max(hy0 - s.y1);
            gap_x.max(gap_y) >= LINE_CLEARANCE - EPS
                || seg_seg_distance(p, q, s.a, s.b) >= LINE_CLEARANCE - EPS
        })
    }

    /// True when the **stub** of the port `port` (the fixed segment from
    /// the port point to the stub tip) may carry routed line: it is
    /// exempt from the clearance of the rectangle it exits (`exit_rect`
    /// — the connection itself lives inside that rectangle's clearance
    /// zone) but must stay clear of every other rectangle and of every
    /// routed polyline.
    fn stub_clear(&self, port: &Port, exit_rect: u32) -> bool {
        let (p, q) = (port.point, port.tip);
        !self
            .rects
            .iter()
            .filter(|r| r.id != exit_rect)
            .any(|r| seg_near_rect(p, q, r.rect()))
            && self
                .routed
                .iter()
                .all(|(_, poly)| seg_poly_clear(p, q, poly, LINE_CLEARANCE))
    }

    /// The rectangle with `id`, or `None` when it is missing.
    fn rect(&self, id: u32) -> Option<&Rectangle> {
        self.rects.iter().find(|r| r.id == id)
    }
}

/// True when the segment `p`–`q` keeps at least `clearance` from every
/// segment of the polyline `poly`.
fn seg_poly_clear(p: egui::Pos2, q: egui::Pos2, poly: &[egui::Pos2], clearance: f32) -> bool {
    poly.windows(2)
        .all(|w| seg_seg_distance(p, q, w[0], w[1]) >= clearance - EPS)
}

/// True when the point `p` keeps at least `clearance` from every
/// segment of the polyline `poly`.
fn point_poly_clear(p: egui::Pos2, poly: &[egui::Pos2], clearance: f32) -> bool {
    poly.windows(2).all(|w| {
        crate::model::point_segment_distance(p, w[0], w[1]) >= clearance - EPS
    })
}

/// True when the point `p` sits within [`RECT_CLEARANCE`] of any of the
/// rect `r`'s four edges (rule 14: no bend within the rectangle
/// clearance of a rectangle edge — the distance to the nearest edge
/// segment).
fn point_near_rect_edge(p: egui::Pos2, r: egui::Rect) -> bool {
    let corners = [
        egui::pos2(r.min.x, r.min.y),
        egui::pos2(r.max.x, r.min.y),
        egui::pos2(r.max.x, r.max.y),
        egui::pos2(r.min.x, r.max.y),
    ];
    corners
        .iter()
        .enumerate()
        .any(|(i, &a)| {
            let b = corners[(i + 1) % 4];
            crate::model::point_segment_distance(p, a, b) < RECT_CLEARANCE - EPS
        })
}

// ---------------------------------------------------------------------------
// Rule 15: the parallel-line spacing survives a same-direction bend
// ---------------------------------------------------------------------------

/// The turn direction of a 90° bend: the sign of the cross product of the
/// incoming unit axis `u` and the outgoing unit axis `v` (+1 one rotational
/// way, −1 the other — screen coordinates, y growing downward). Two bends
/// turn in the **same direction** when their signs are equal.
fn turn_sign(u: (f32, f32), v: (f32, f32)) -> f32 {
    let c = u.0 * v.1 - u.1 * v.0;
    if c > 0.0 {
        1.0
    } else {
        -1.0
    }
}

/// One bend of a routed polyline, precomputed for the rule-15 check: the
/// bend point, the incoming run's axis and the turn direction. Rule 15
/// reads every bend **on its own** (the new rule: "it applies to every
/// bend, independent of what the line does afterwards — a step is just
/// two bends, each checked on its own"): the bend's **after-run** is the
/// run leaving the bend point immediately — its supporting coordinate
/// ([`after_offset_of`]) is the bend point's coordinate on the
/// perpendicular axis, known the moment the bend is placed (no closure
/// reading). The walk direction is the line's **canonical orientation**
/// (rule 10 — [`canonical_orientations`]): every routed path, the bend
/// table and the checks all read the same orientation, so the picture
/// and the rule-15 verdict agree. Built once per routed line (the
/// obstacle set only grows), so the rule-15 checks read a flat table
/// instead of re-walking every routed polyline.
struct Rule15Bend {
    /// The bend point (the polyline's interior vertex).
    point: egui::Pos2,
    /// The incoming run's axis: true = horizontal.
    horiz: bool,
    /// The turn direction: the sign of the incoming × outgoing cross.
    sign: f32,
    /// The two `(rectangle, edge)` stubs this bend's line **exits or
    /// arrives** at — the rule-15 bundle scope. Two bends are only
    /// compared when their lines share a `(rectangle, edge)` **and**
    /// their ports are neighbours on it (rule 15's options apply per
    /// **neighboring pair**). The "no exit" sentinel `(u32::MAX,
    /// usize::MAX)` shares with nothing but an identical sentinel (a
    /// degenerate line whose endpoint rectangle is missing — it is then
    /// only ever exempt).
    exits: [(u32, usize); 2],
    /// The line's two **ports** (the polyline's endpoints) — the bundle
    /// spacings of a compared pair are read off the two lines' ports on
    /// their shared `(rectangle, edge)`s (rule 15: the bundle spacing is
    /// the port spacing on the shared edge, rule 12; the connected
    /// bundles' spacings are the pair's port spacings on the other
    /// shared edges — the transfer targets).
    ports: [egui::Pos2; 2],
    /// The **stored walk**'s incoming and outgoing unit axis vectors at
    /// the bend — the two runs the bend turns between, as directions
    /// (the polyline's walk order). The rule-15 coupling reads every
    /// bend in a **shape-based frame** (the walk out of the pair's shared
    /// `(rectangle, edge)` — [`rule15_frame_of`]): reversing the stored
    /// walk maps `(din, dout) → (−dout, −din)`, so the frame's turn sign
    /// and run axes are derived from these two — never off the polyline's
    /// stored direction alone (rule 15: the bundle and every distance are
    /// read off the finished shape, never off the walk direction).
    din: (f32, f32),
    /// The outgoing unit axis vector (see [`Rule15Bend::din`]).
    dout: (f32, f32),
    /// The bend's arc-length position along the stored walk from
    /// `ports[0]` (`ports[1]` minus this is the distance from the other
    /// end). The frame's walk order reads it: in the frame out of a shared
    /// `(rectangle, edge)`, the bend whose port sits at `exits[0]` keeps
    /// the distance, the one at `exits[1]` takes the complement — which
    /// bend of the pair bends **first** decides the band clause's ordered
    /// reading (the earlier bend's after-run against the later bend's
    /// incoming run). Equal positions = the twins bend together (a step's
    /// two runs side by side) — neither is first, the band clause skips.
    along: f32,
    /// The polyline's total length (see [`Rule15Bend::along`]).
    len: f32,
}

/// The supporting coordinate of a bend's **after-run** — the run leaving
/// the bend point immediately (the x of the bend point when the
/// after-run is vertical, its y when horizontal). Rule 15 measures the
/// after-bend distance between two lines' parallel after-runs — "the x
/// difference for vertical runs, the y difference for horizontal runs"
/// — each bend on its own.
fn after_offset_of(b: &Rule15Bend) -> f32 {
    if b.horiz {
        b.point.x
    } else {
        b.point.y
    }
}

/// The `(rectangle, edge)` exit a polyline endpoint sits at: the port
/// point lies exactly on one rectangle's edge — the rule-15 bundle scope
/// of the line (the user's re-scope: rule 15 applies to line segments
/// sharing a rectangle edge). `None` when the point is on no edge (a
/// degenerate line whose endpoint rectangle is missing).
fn exit_of(p: egui::Pos2, squares: &[Rectangle]) -> Option<(u32, usize)> {
    for r in squares {
        let rect = r.rect();
        // The four edges, as [`Port::new`] places them: 0 left (min x),
        // 1 right (max x), 2 bottom (max y), 3 top (min y).
        let on = [
            (p.x - rect.min.x).abs() < EPS && (rect.min.y - EPS..=rect.max.y + EPS).contains(&p.y),
            (p.x - rect.max.x).abs() < EPS && (rect.min.y - EPS..=rect.max.y + EPS).contains(&p.y),
            (p.y - rect.max.y).abs() < EPS && (rect.min.x - EPS..=rect.max.x + EPS).contains(&p.x),
            (p.y - rect.min.y).abs() < EPS && (rect.min.x - EPS..=rect.max.x + EPS).contains(&p.x),
        ];
        if let Some(edge) = on.iter().position(|&b| b) {
            return Some((r.id, edge));
        }
    }
    None
}

/// The "no exit" sentinel — a degenerate line's bends share with nothing
/// but an identical sentinel (so they are only ever checked against
/// themselves, never against another line).
const NO_EXIT: (u32, usize) = (u32::MAX, usize::MAX);

/// Do the two lines' exit sets share a `(rectangle, edge)` — the rule-15
/// bundle test? (The sentinels match only each other.)
fn exits_share(a: &[(u32, usize); 2], b: &[(u32, usize); 2]) -> bool {
    a.iter().any(|x| b.contains(x))
}

/// The rule-15 bend table of one routed polyline: every interior vertex
/// (a bend — the merged path's segments are pairwise non-collinear) with
/// its stored walk's incoming/outgoing runs, its turn direction, the
/// line's two `(rectangle, edge)` exits and ports (the bundle scope and
/// the bundle spacings' anchor), and its walk position (the frame's
/// walk order). The table stores the **stored walk** only — the rule-15
/// coupling reads every bend in a **shape-based frame** (the walk out of
/// the compared pair's shared `(rectangle, edge)` — [`rule15_frame_of`]),
/// derived from `din`/`dout`/`along`, so the verdict never depends on
/// which way the line happens to be stored (rule 15: "read off the
/// finished shape, never off the walk direction"). Built once per routed
/// line (the obstacle set only grows), so the rule-15 checks read a flat
/// table instead of re-walking every routed polyline.
fn rule15_bends_of(poly: &[egui::Pos2], squares: &[Rectangle]) -> Vec<Rule15Bend> {
    let exits = [
        exit_of(poly[0], squares).unwrap_or(NO_EXIT),
        exit_of(poly[poly.len() - 1], squares).unwrap_or(NO_EXIT),
    ];
    let ports = [poly[0], poly[poly.len() - 1]];
    let mut along = 0.0;
    let mut out: Vec<Rule15Bend> = Vec::new();
    for w in poly.windows(3) {
        let (a, e, b) = (w[0], w[1], w[2]);
        along += l1(a, e);
        let din = (e.x - a.x, e.y - a.y);
        let dout = (b.x - e.x, b.y - e.y);
        out.push(Rule15Bend {
            point: e,
            horiz: din.1.abs() < EPS,
            sign: turn_sign(din, dout),
            exits,
            ports,
            din,
            dout,
            along,
            len: 0.0, // filled below (the total length)
        });
    }
    let len = poly.windows(2).map(|w| l1(w[0], w[1])).sum::<f32>();
    for b in out.iter_mut() {
        b.len = len;
    }
    out
}

/// The along-edge coordinate of a port sitting on a `(rectangle, edge)`:
/// the y on the vertical edges (0 left, 1 right), the x on the
/// horizontal ones (2 bottom, 3 top) — the coordinate rule 12's even
/// spacing and rule 15's bundle spacing read along an edge.
fn port_coord_on(edge: usize, p: egui::Pos2) -> f32 {
    if edge <= 1 {
        p.y
    } else {
        p.x
    }
}

/// The port of a line on one of its exits: the endpoint sitting on
/// `exit` — `None` when the line has no port there (the exit is the
/// sentinel, or neither endpoint sits on it).
fn port_on_exit(
    exit: (u32, usize),
    exits: &[(u32, usize); 2],
    ports: &[egui::Pos2; 2],
) -> Option<egui::Pos2> {
    exits
        .iter()
        .position(|&e| e == exit)
        .map(|i| ports[i])
}

/// Are the two ports **neighbours** on their `(rectangle, edge)` — does
/// no other line's port on the edge sit strictly between them? Rule
/// 15's options apply per **neighboring pair**; the distances of
/// non-neighboring members are not checked on their own (they follow
/// from the equal neighboring gaps, rule 12). `routed` are the routed
/// lines' port coordinates on the edge (the table of
/// [`Obstacles::edge_ports`]) — the candidate's own port is checked
/// against them.
fn neighbours_on(ca: f32, cb: f32, routed: &[f32]) -> bool {
    let (lo, hi) = (ca.min(cb), ca.max(cb));
    !routed.iter().any(|&c| c > lo + EPS && c < hi - EPS)
}

/// The axis a stored run takes when read in a coupling frame: `true` =
/// horizontal. `orient` is the frame's walk orientation of the bend's
/// stored walk (+1 — the stored walk already leaves the shared
/// `(rectangle, edge)`; −1 — it ends there and the frame reads it
/// reversed): reversing maps `(din, dout) → (−dout, −din)`, so the
/// frame's incoming run is the stored **outgoing** run's axis — the
/// frame's axes swap with the orientation (rule 15: the runs are read
/// off the finished shape, never off the walk direction).
fn rule15_frame_axis(horiz: bool, orient: f32) -> bool {
    if orient > 0.0 {
        horiz
    } else {
        !horiz
    }
}

/// One bend of a coupled pair as the pair's **coupling frame** reads it:
/// the walk out of the pair's shared `(rectangle, edge)` (the exit the
/// two lines' ports neighbour on). `orient` is the bend's stored-walk
/// orientation in the frame (+1 — its port on the exit sits at
/// `exits[0]`, the stored walk leaves the exit; −1 — it ends there), and
/// `pos` the bend's frame walk position (the arc length from the exit
/// port). Every run the strengthened verdict reads — the turn sign, the
/// incoming/after axes and their supporting coordinates — is derived
/// here, so the picture's verdict never depends on the stored direction
/// (rule 15: "read off the finished shape, never off the walk
/// direction").
struct Rule15FrameBend {
    /// The bend point.
    point: egui::Pos2,
    /// The frame's turn sign: `orient * sign` — reversing the walk maps
    /// `(din, dout) → (−dout, −din)`, whose cross is the negated one.
    sign: f32,
    /// The frame's incoming run's axis: true = horizontal.
    in_horiz: bool,
    /// The frame's after-run's axis: true = horizontal (perpendicular to
    /// the incoming run — a 90° bend).
    out_horiz: bool,
    /// The frame's after-run's supporting coordinate — the bend point's
    /// coordinate on the axis perpendicular to the incoming run (the
    /// after-run leaves the bend point immediately).
    after_offset: f32,
    /// The frame's incoming run's supporting coordinate — the bend
    /// point's coordinate on the axis perpendicular to the **after**-run
    /// (the run the bend arrives on: the band clause's twin-side read).
    in_offset: f32,
    /// The bend's frame walk position (the arc length from the exit
    /// port) — the band clause's walk order.
    pos: f32,
    /// The bend's stored-walk orientation in the frame (+1 — the stored
    /// walk leaves the shared exit; −1 — the frame reads it reversed):
    /// the band clause's overlap test reads the **frame** runs off the
    /// stored ones — a reversed line's frame after-run is its stored
    /// **incoming** segment (and its frame incoming-run the stored
    /// outgoing one).
    orient: f32,
    /// The stored walk's raw run vectors at the bend (the segment
    /// geometry — orientation-invariant: reversing the walk swaps and
    /// negates them, the segments they span are the same). The band
    /// clause's overlap test reads the two runs' extents off these.
    din: (f32, f32),
    /// The outgoing run vector (see [`Rule15FrameBend::din`]).
    dout: (f32, f32),
}

/// Read one bend in the coupling frame out of the shared `(rectangle,
/// edge)` `exit`: `exit_at` is the index (`0`/`1`) at which the bend's
/// line carries the shared exit in its `exits` (the port [`port_on_exit`]
/// found sits there).
fn rule15_frame_of(b: &Rule15Bend, exit_at: usize) -> Rule15FrameBend {
    let orient = if exit_at == 0 { 1.0 } else { -1.0 };
    let in_horiz = rule15_frame_axis(b.horiz, orient);
    let out_horiz = !in_horiz;
    Rule15FrameBend {
        point: b.point,
        sign: orient * b.sign,
        in_horiz,
        out_horiz,
        // The after-run is perpendicular to the incoming one: horizontal
        // after ⇒ its supporting coordinate is the point's y, vertical ⇒
        // its x (and the incoming run's the other one).
        after_offset: if out_horiz { b.point.y } else { b.point.x },
        in_offset: if in_horiz { b.point.y } else { b.point.x },
        pos: if exit_at == 0 { b.along } else { b.len - b.along },
        orient,
        din: b.din,
        dout: b.dout,
    }
}

/// The rule-15 reading of one bend pair: `Some(spacings)` when the two
/// bends' lines are **neighbouring** members of a shared
/// `(rectangle, edge)` bundle — `spacings` are the pair's port spacings
/// on the shared `(rectangle, edge)`s where their ports are neighbours:
/// the bundle spacing (outcome 1's anchor — the distance the bends
/// keep, rule 12's port spacing on the shared edge) and the **connected
/// bundles'** spacings (the transfer targets — the spacings the pair's
/// lines form at their other ends, which the spacing may change to
/// after a bend, *even a smaller one*). `None` for every exempt pair:
/// no shared `(rectangle, edge)` (no bundle), a same-line or degenerate
/// pair (a bundle consists of at least two lines — a lone line is no
/// bundle), and the pair not neighboring on any shared edge.
///
/// The strengthened rule judges **every** coupled neighbouring pair by
/// the outcomes 1/2 ([`rule15_pair_verdict`]) — the blanket
/// same-direction requirement is gone (rule 15: "if one line of the
/// bundle bends in a different direction, the other lines keep the
/// parallel routing" — the bending line leaves the bundle, which the
/// facing verdict reads). What stays exempt is read per facing
/// ([`rule15_facing`]): the non-parallel after-runs (REQUIREMENTS —
/// "when the two lines' after-runs are not parallel ... no spacing is
/// required between them — rules 5/6 govern their distance") and the
/// degenerate guard ([`rule15_pair_verdict`]).
fn rule15_pair_spacings(
    q: &Rule15Bend,
    b: &Rule15Bend,
    edge_ports: &[((u32, usize), Vec<f32>)],
) -> Option<Vec<f32>> {
    // A pair of bends of the same line (or a degenerate twin on the
    // same ports): a lone line is no bundle — exempt.
    if q.exits == b.exits && q.ports == b.ports {
        return None;
    }
    // The bundle scope: rule 15 only applies to lines sharing a
    // (rectangle, edge) — lines that exit or arrive at ports on the
    // same edge of the same rectangle.
    if !exits_share(&q.exits, &b.exits) {
        return None;
    }
    // The shared (rectangle, edge)s where the pair's ports are
    // neighbors: their port spacings are the bundle spacings the
    // after-bend distance may take.
    let mut spacings: Vec<f32> = Vec::new();
    for i in 0..2 {
        let ka = q.exits[i];
        if ka == NO_EXIT {
            continue;
        }
        for j in 0..2 {
            if b.exits[j] != ka {
                continue;
            }
            let (Some(pa), Some(pb)) = (
                port_on_exit(ka, &q.exits, &q.ports),
                port_on_exit(ka, &b.exits, &b.ports),
            ) else {
                continue;
            };
            let (ca, cb) = (port_coord_on(ka.1, pa), port_coord_on(ka.1, pb));
            let routed = edge_ports
                .iter()
                .find(|(k, _)| *k == ka)
                .map(|(_, v)| v.as_slice())
                .unwrap_or_default();
            if !neighbours_on(ca, cb, routed) {
                continue; // not a neighboring pair on this edge
            }
            let s = (ca - cb).abs();
            if !spacings.iter().any(|&x| (x - s).abs() < EPS) {
                spacings.push(s);
            }
        }
    }
    (!spacings.is_empty()).then_some(spacings)
}

/// The **facing distance** the strengthened rule-15 reads between two
/// frame bends of a coupled pair — `Some(facing)` when the two runs the
/// pair reads are parallel and **face each other**, `None` — exempt, no
/// spacing required. Two reads, the rule's own measurement first:
///
/// 1. **The after-bend distance** (the rule's example): both
///    after-runs parallel **and** the twins turning into the same frame
///    direction — the after-runs' perpendicular distance (the x
///    difference for vertical runs, the y difference for horizontal
///    ones). The read is symmetric; the walk order does not enter.
/// 2. **The band read** (the staggered staircase): the **earlier**
///    bend's after-run against the **later** bend's incoming run — the
///    twin's run it has not left yet — parallel and **overlapping**
///    along their axis over a positive length: the earlier line has
///    already turned where the later one still runs parallel beside it,
///    so the facing *is* the distance the two lines run at (the
///    staircase compression). The runs must overlap: parallel runs
///    whose supporting lines face but whose segments do not run side by
///    side (a step's two disjoint runs, diverging risers) are not this
///    read — rules 5/6 govern their distance (REQUIREMENTS — "when the
///    two lines' after-runs are not parallel ... no spacing is required
///    between them"). Equal walk positions — the twins bend together, a
///    step's two runs side by side — are not this read either: neither
///    bend is first.
///
/// Exempt (`None`): non-parallel runs of either read (the twins bending
/// into different frame directions with non-parallel after-runs — the
/// rule's "if one line of the bundle bends in a different direction, the
/// other lines keep the parallel routing" — nothing faces), and the
/// non-overlapping band pairs.
fn rule15_facing(q: &Rule15FrameBend, b: &Rule15FrameBend) -> Option<f32> {
    // 1. The after-bend distance: both after-runs parallel and the
    //    twins turning the same way — the rule's own measurement, read
    //    between the two parallel after-runs' supporting coordinates.
    if q.out_horiz == b.out_horiz && q.sign == b.sign {
        return Some((q.after_offset - b.after_offset).abs());
    }
    // 2. The band read: the earlier bend's after-run against the later
    //    bend's incoming run — ordered by the frame walk position.
    let (e, l) = if q.pos <= b.pos { (q, b) } else { (b, q) };
    if e.pos >= l.pos {
        return None; // the twins bend together — neither is first
    }
    if e.out_horiz != l.in_horiz {
        return None; // the runs not parallel
    }
    // The overlap of the two runs along their axis — the **frame**
    // segments: the earlier bend's frame after-run leaves it away from
    // the shared exit (the stored outgoing run when the stored walk
    // leaves the exit, `orient > 0` — spanning `point → point + dout`;
    // the stored incoming run when it ends there, `orient < 0` —
    // spanning `point − din → point`), the later bend's frame incoming
    // run arrives from the exit side (the mirror read).
    let (ea, eb) = if e.out_horiz {
        let far = if e.orient > 0.0 {
            e.point.x + e.dout.0
        } else {
            e.point.x - e.din.0
        };
        (e.point.x, far)
    } else {
        let far = if e.orient > 0.0 {
            e.point.y + e.dout.1
        } else {
            e.point.y - e.din.1
        };
        (e.point.y, far)
    };
    let (la, lb) = if e.out_horiz {
        let far = if l.orient > 0.0 {
            l.point.x - l.din.0
        } else {
            l.point.x + l.dout.0
        };
        (far, l.point.x)
    } else {
        let far = if l.orient > 0.0 {
            l.point.y - l.din.1
        } else {
            l.point.y + l.dout.1
        };
        (far, l.point.y)
    };
    let (elo, ehi) = (ea.min(eb), ea.max(eb));
    let (llo, lhi) = (la.min(lb), la.max(lb));
    if ehi.min(lhi) - elo.max(llo) <= EPS {
        return None; // not running side by side — rules 5/6 govern
    }
    // The facing: the perpendicular distance of the two parallel
    // supporting lines — the earlier's after-run's against the later's
    // incoming run's supporting coordinate.
    Some((e.after_offset - l.in_offset).abs())
}

/// The strengthened rule-15 verdict on one facing of a coupled pair in
/// one coupling frame: `(feasible, splits)` — the band rule's readings
/// of the facing distance:
///
/// - **facing < the narrowest spacing** — **infeasible** (the hard band
///   rule): the two lines run closer than one bundle spacing where their
///   runs face — the bundle is compressed. Rule 15 has priority over
///   rule 7 ("the equal parallel spacing is never relaxed to shorten a
///   route"), so the placement is ruled out outright.
/// - **facing == one of the spacings** — outcome 1, the bundle kept (or
///   the connected-bundle **transfer** — the spacings carry the transfer
///   targets, *even a smaller one*).
/// - **facing > the widest spacing** — outcome 2, the pair **departs**
///   (leaves the bundle — legal only when the bend is mandatory for the
///   shortest connection, which the router enforces: the A\* placement
///   check counts the departures and packs them into the cost
///   ([`ASTAR_SPLIT_WEIGHT`]), and [`route_line`]'s fewest-split cascade
///   compares them across combos).
///
/// Anything strictly between two spacings is illegal: a distance smaller
/// than one bundle spacing without being one of them (the rule's
/// "a distance smaller than one bundle spacing — including 0 — is
/// illegal", the connected-bundle transfer being the only exception,
/// already carried by the spacings).
fn rule15_frame_verdict(facing: f32, spacings: &[f32]) -> (bool, usize) {
    let narrowest = spacings.iter().cloned().fold(f32::MAX, f32::min);
    let widest = spacings.iter().cloned().fold(f32::MIN, f32::max);
    if facing < narrowest - EPS {
        (false, 0) // the band rule: compressed below one spacing
    } else if spacings.iter().any(|&s| (facing - s).abs() <= EPS) {
        (true, 0) // outcome 1: kept (or the transfer)
    } else if facing > widest + EPS {
        (true, 1) // outcome 2: departed
    } else {
        (false, 0) // between two spacings: illegal
    }
}

/// The strengthened rule-15 verdict of one bend pair — `Some((feasible,
/// splits))` for every **coupled neighbouring pair** ([`rule15_pair_spacings`]),
/// `None` for the exempt ones. The pair is read in **every** coupling
/// frame — each shared `(rectangle, edge)` where the two lines' ports are
/// neighbours (the walk out of that exit, [`rule15_frame_of`]) — and the
/// **worst** reading wins: infeasible if any frame reads the pair
/// compressed below one spacing (the hard band rule), a split if any
/// frame reads it departed (outcome 2 — counted once per pair, however
/// many frames couple).
///
/// The degenerate guard is read **in the frame**: the two bends' frame
/// incoming runs closer than [`LINE_CLEARANCE`] apart stay exempt — the
/// decision that survives scrutiny: such runs are not parallel bundle
/// runs at a bundle spacing but staggered, non-bundled segments (only
/// those can sit that close), and the collinear case (distance zero)
/// would make "keeping" the spacing force the two bends to coincide —
/// which the line clearances already forbid. Read in the frame (not the
/// stored walk), the guard is direction-invariant like everything else —
/// and it no longer hides a compression: the saved picture's 0.63 pair
/// (lines 4/1 at rect 3's top) has its frame incoming runs a full
/// spacing apart, so the guard passes and the 0.63 facing is judged
/// (illegal — the stored-walk read had the guard firing on the 0.63
/// incoming-run separation and exempting the pair).
fn rule15_pair_verdict(
    q: &Rule15Bend,
    b: &Rule15Bend,
    edge_ports: &[((u32, usize), Vec<f32>)],
) -> Option<(bool, usize)> {
    let spacings = rule15_pair_spacings(q, b, edge_ports)?;
    let mut feasible = true;
    let mut splits = 0usize;
    for i in 0..2 {
        let ka = q.exits[i];
        if ka == NO_EXIT {
            continue;
        }
        let Some(j) = b.exits.iter().position(|&e| e == ka) else {
            continue;
        };
        // The frame out of `ka`: only where the pair's ports are
        // neighbours (the neighbouring scope — [`rule15_pair_spacings`]
        // verified at least one such frame exists).
        let (Some(pa), Some(pb)) = (
            port_on_exit(ka, &q.exits, &q.ports),
            port_on_exit(ka, &b.exits, &b.ports),
        ) else {
            continue;
        };
        let (ca, cb) = (port_coord_on(ka.1, pa), port_coord_on(ka.1, pb));
        let routed = edge_ports
            .iter()
            .find(|(k, _)| *k == ka)
            .map(|(_, v)| v.as_slice())
            .unwrap_or_default();
        if !neighbours_on(ca, cb, routed) {
            continue;
        }
        let (qa, ba) = (rule15_frame_of(q, i), rule15_frame_of(b, j));
        // The degenerate guard, read in the frame: the two bends' frame
        // incoming runs closer than the line clearance — exempt.
        if qa.in_horiz == ba.in_horiz
            && (qa.in_offset - ba.in_offset).abs() < LINE_CLEARANCE - EPS
        {
            continue;
        }
        let Some(facing) = rule15_facing(&qa, &ba) else {
            continue; // exempt read — no spacing required
        };
        let (ok, sp) = rule15_frame_verdict(facing, &spacings);
        feasible &= ok;
        splits = splits.max(sp); // counted once per pair
    }
    Some((feasible, splits))
}

/// Rule 15's verdict on a bend being placed: `(feasible, splits)`.
/// `feasible` — no coupled bend pair read illegal in any coupling frame
/// ([`rule15_pair_verdict`]: the facing compressed below one spacing —
/// the hard band rule — or strictly between two spacings). `splits` —
/// the coupled pairs the bend **leaves** (outcome 2 — a facing beyond
/// every bundle spacing in some frame), counted once per pair. The search
/// minimises splits among the equal-length equal-bend routes: rule 15's
/// "mandatory" condition — a split survives only when no bundle-keeping
/// route ties on length (the cross-combo cascade of [`route_line`] still
/// enforces the exact ordering; the cost is the within-combo criterion).
fn rule15_bend_verdict(
    q: &Rule15Bend,
    bends: &[Rule15Bend],
    edge_ports: &[((u32, usize), Vec<f32>)],
) -> (bool, usize) {
    let mut feasible = true;
    let mut splits = 0usize;
    for b in bends {
        let Some((ok, sp)) = rule15_pair_verdict(q, b, edge_ports) else {
            continue; // exempt pair
        };
        if !ok {
            feasible = false; // keep iterating for the split count
        }
        splits += sp;
    }
    (feasible, splits)
}

/// The rule-15 **departure count** of a whole routed picture: the number
/// of coupled bend pairs ([`rule15_pair_verdict`]) the strengthened rule
/// reads as **outcome 2** — a facing beyond the pair's widest bundle
/// spacing in some coupling frame, the lines have *departed* from their
/// bundle — **or** as illegal (the hard band rule: a facing compressed
/// below one spacing): the conservative signal, so a picture the
/// strengthened rule rejects never reads as dep-free (the sweep's
/// departure metric; the per-bend read of [`rule15_bend_verdict`] counted
/// the same pairs against the bend's own line). The acceptance's splits
/// key and the repair's dep-aware trigger read it: fewer departures rank
/// above more among the equal canonical, fully-routed pictures, and a
/// settled best with any departure left sends the repair looking for the
/// keeping arrangement.
fn rule15_departures_of(routed: &[RoutedLine], squares: &[Rectangle]) -> usize {
    let (all, edge_ports) = rule15_coupling_table(routed, squares);
    let mut count = 0usize;
    for (i, (_, q)) in all.iter().enumerate() {
        for (_, b) in all.iter().skip(i + 1) {
            let Some((ok, sp)) = rule15_pair_verdict(q, b, &edge_ports) else {
                continue; // exempt pair — never departs
            };
            if !ok || sp > 0 {
                count += 1; // outcome 2 (or the hard band rule): counted
            }
        }
    }
    count
}

/// The rule-15 **coupling table** of a routed picture: every bend of every
/// routed line with its line's id, plus the routed lines' ports per
/// (rectangle, edge) — the neighbouring scope (the same table
/// [`Obstacles`] builds). [`rule15_departures_of`] and
/// [`rule15_departing_line_pairs`] read the same table.
fn rule15_coupling_table(
    routed: &[RoutedLine],
    squares: &[Rectangle],
) -> (Vec<(u32, Rule15Bend)>, Vec<((u32, usize), Vec<f32>)>) {
    // Every bend of every routed line, with its line's id.
    let mut all: Vec<(u32, Rule15Bend)> = Vec::new();
    for r in routed {
        if let Some(path) = r.path.as_ref() {
            all.extend(rule15_bends_of(path, squares).into_iter().map(|b| (r.id, b)));
        }
    }
    // The routed lines' ports per (rectangle, edge) — the rule-15
    // neighbouring scope (the same table [`Obstacles`] builds).
    let mut edge_ports: Vec<((u32, usize), Vec<f32>)> = Vec::new();
    for r in routed.iter().filter_map(|r| r.path.as_ref().map(|p| (r.id, p))) {
        let (_, path) = r;
        for port in [path[0], path[path.len() - 1]] {
            if let Some(exit) = exit_of(port, squares) {
                match edge_ports.iter_mut().find(|(k, _)| *k == exit) {
                    Some((_, v)) => v.push(port_coord_on(exit.1, port)),
                    None => edge_ports.push((exit, vec![port_coord_on(exit.1, port)])),
                }
            }
        }
    }
    (all, edge_ports)
}

/// The **line pairs** carrying a rule-15 departure in `routed`: for every
/// departing bend pair ([`rule15_departures_of`]'s count), the two lines
/// whose bends depart — sorted within the pair, deduplicated (a pair with
/// several departing bends appears once), and deterministic (sorted by
/// (ia, ib)). A line's bends departing against **itself** are dropped:
/// the repair re-pins pairs of **distinct** lines (its candidate machinery
/// re-pins two lines' edge pairs), and a same-line departure is the
/// line's own geometry, not a re-pinning target. The repair's reachability
/// extension reads it ([`repair_pass`]): a departure couples lines that
/// may share **no** (rectangle, edge) in the base, so the endpoint-sharing
/// enumeration alone cannot re-pin them away.
fn rule15_departing_line_pairs(routed: &[RoutedLine], squares: &[Rectangle]) -> Vec<(u32, u32)> {
    let (all, edge_ports) = rule15_coupling_table(routed, squares);
    let mut pairs: Vec<(u32, u32)> = Vec::new();
    for (i, (ia, q)) in all.iter().enumerate() {
        for (ib, b) in all.iter().skip(i + 1) {
            let Some((ok, sp)) = rule15_pair_verdict(q, b, &edge_ports) else {
                continue; // exempt pair — never departs
            };
            if (!ok || sp > 0) && ia != ib {
                let pair = ((*ia).min(*ib), (*ia).max(*ib));
                if !pairs.contains(&pair) {
                    pairs.push(pair);
                }
            }
        }
    }
    pairs.sort();
    pairs
}

/// Rule 15: may the bend `q` stand against the routed lines' bend table
/// — every **coupled** bend pair ([`rule15_pair_verdict`]) keeps a legal
/// facing ([`rule15_frame_verdict`]: never compressed below one bundle
/// spacing, never strictly between two)? Read per bend on its own — the
/// new rule applies to *every* bend, independent of what the line does
/// afterwards. The feasibility half of [`rule15_bend_verdict`]; the
/// verdict's split count is packed into the A\* cost
/// ([`ASTAR_SPLIT_WEIGHT`]).
fn rule15_bend_ok(
    q: &Rule15Bend,
    bends: &[Rule15Bend],
    edge_ports: &[((u32, usize), Vec<f32>)],
) -> bool {
    rule15_bend_verdict(q, bends, edge_ports).0
}

/// The port spacings of two lines on the `(rectangle, edge)`s they
/// share: for every shared `(rectangle, edge)`, the distance between
/// the two lines' ports on it (rule 12's port spacing — the bundle
/// spacing's anchor). The grid's pinned coordinates read them
/// ([`Grid::new`]); the real check ([`rule15_pair_spacings`]) adds the
/// neighbouring scope and the axis/turn guards on top.
fn exit_port_spacings(
    exits_a: &[(u32, usize); 2],
    ports_a: &[egui::Pos2; 2],
    exits_b: &[(u32, usize); 2],
    ports_b: &[egui::Pos2; 2],
) -> Vec<f32> {
    let mut out: Vec<f32> = Vec::new();
    for i in 0..2 {
        let ka = exits_a[i];
        if ka == NO_EXIT {
            continue;
        }
        for j in 0..2 {
            if exits_b[j] != ka {
                continue;
            }
            let s =
                (port_coord_on(ka.1, ports_a[i]) - port_coord_on(ka.1, ports_b[j])).abs();
            if !out.iter().any(|&x| (x - s).abs() < EPS) {
                out.push(s);
            }
        }
    }
    out
}

/// The number of **bundle splits** of a candidate path: its coupled bend
/// pairs ([`rule15_pair_verdict`]) whose facing exceeds every bundle
/// spacing in some coupling frame — the line **leaves the bundle** there
/// (outcome 2: "the distance between the two lines after the bend is
/// more than one bundle spacing"). Leaving is legal only when the bend is
/// mandatory for the shortest-distance connection — [`route_line`]'s
/// cascade makes it so: among the equal-length equal-bend candidates the
/// one with the **fewest splits** wins ("lines shall be kept in the
/// bundle"), so a split survives only when no bundle-keeping route ties
/// on length.
fn rule15_splits_of(path: &[egui::Pos2], obs: &Obstacles<'_>) -> usize {
    rule15_bends_of(path, obs.rects)
        .iter()
        .map(|q| {
            obs.bends
                .iter()
                .filter(|b| {
                    rule15_pair_verdict(q, b, &obs.edge_ports)
                        .is_some_and(|(_, sp)| sp > 0)
                })
                .count()
        })
        .sum()
}

/// Rule 15 for a **complete** path: every bend of `path` — every interior
/// point, the stub tips included — keeps a legal after-bend distance
/// against every **coupled** bend of the routed lines ([`rule15_bend_ok`]:
/// neighbouring bundle members bending into the same direction, read off
/// the two lines' ports on their shared `(rectangle, edge)`s). The new
/// rule has no closure reading and no separate squeeze clause: every bend
/// is checked on its own, its after-run the run leaving it immediately —
/// the check the search already ran at the bend's placement, re-read here
/// off the finished shape (the backstop of [`route_combo`], and the gate
/// of the centering pass, whose slides move bends).
fn path_rule15_ok(path: &[egui::Pos2], obs: &Obstacles<'_>) -> bool {
    rule15_bends_of(path, obs.rects)
        .iter()
        .all(|q| rule15_bend_ok(q, obs.bends, &obs.edge_ports))
}

/// The L1 (Manhattan) distance between the two points — the grid's
/// edge-weight metric (every grid segment is axis-aligned, so the L1
/// distance *is* the segment length).
fn l1(a: egui::Pos2, b: egui::Pos2) -> f32 {
    (a.x - b.x).abs() + (a.y - b.y).abs()
}

/// The A\* heap key: `(f, h, node index)` with a **total** order (the
/// f32s via [`f32::total_cmp`], the indices as the final tie-breaks) —
/// the heap pops in a fully deterministic order, which is what makes
/// the whole routing deterministic.
#[derive(PartialEq)]
struct Key(f32, f32, u32);

impl Eq for Key {}

impl PartialOrd for Key {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Key {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0
            .total_cmp(&other.0)
            .then(self.1.total_cmp(&other.1))
            .then(self.2.cmp(&other.2))
    }
}

/// The sparse orthogonal candidate grid of one routing run: the x/y
/// coordinates the routed path may bend on. Built from the rectangle
/// edges inflated by [`RECT_CLEARANCE`] (the corner-hugging lines), the
/// stub tips and ports of the two endpoints (required — the path must
/// be able to reach them), the coordinates of the already-routed
/// polylines ± [`LINE_CLEARANCE`] (hugging a routed line at the
/// clearance), and the **rule-15 pinned coordinates** — the
/// columns/rows at `after-offset ± bundle spacing` around a bundle
/// partner's bend, where the new line's same-direction bend keeps the
/// rule-15 spacing against it (without them the least-bends corner
/// routes the spacing makes attractive are unreachable and the line
/// falls back to a longer route with more bends, rule 13). The A\* expansion
/// connects every node to every node in
/// its row and column (the Hanan-graph neighbourhood) — the coordinate
/// list is **not** thinned: the minimum bend distance (rule 3) is a
/// soft constraint on the path (rule 7 — the shortest path wins),
/// accounted for in the A\* cost, not on the coordinates.
struct Grid {
    /// The kept x coordinates, sorted ascending.
    xs: Vec<f32>,
    /// The kept y coordinates, sorted ascending.
    ys: Vec<f32>,
    /// Per node (`yi * xs.len() + xi`): whether the path may stand on
    /// the intersection — not inside any rectangle and at least
    /// [`RECT_CLEARANCE`] from every rectangle edge ([`point_near_rect`],
    /// the rule-6/14 Euclidean-distance read) and at least
    /// [`LINE_CLEARANCE`] from every routed polyline.
    passable: Vec<bool>,
}

impl Grid {
    /// Build the grid for the run between the two stub tips: `required`
    /// carries the tip (and port) coordinates that must survive the
    /// filtering, `obs` the obstacles whose ± clearance coordinates join
    /// the candidates.
    fn new(tips: [(egui::Pos2, egui::Pos2); 2], obs: &Obstacles<'_>) -> Self {
        // The candidate + required coordinates.
        let mut xs: Vec<(f32, bool)> = Vec::new();
        let mut ys: Vec<(f32, bool)> = Vec::new();
        for (tip, port) in tips {
            // The stub tip and the port: the grid lines through them.
            xs.push((tip.x, true));
            ys.push((tip.y, true));
            xs.push((port.x, true));
            ys.push((port.y, true));
        }
        for r in obs.rects {
            let rect = r.rect();
            xs.push((rect.min.x - RECT_CLEARANCE, false));
            xs.push((rect.max.x + RECT_CLEARANCE, false));
            ys.push((rect.min.y - RECT_CLEARANCE, false));
            ys.push((rect.max.y + RECT_CLEARANCE, false));
        }
        for (ri, (_, poly)) in obs.routed.iter().enumerate() {
            // The frozen carryover routes (the components routed before
            // this one) stay out of the grid's coordinates: they bind
            // their clearance through the passability below and the
            // segment checks, but hugging them would renumber every
            // node of this component's grid and shift the tie-breaks
            // of the search — a far-away frozen route must not move
            // this component's picture (they share no rectangle, so
            // their rule-15 pinned coordinates below would be skipped
            // anyway).
            if ri < obs.frozen {
                continue;
            }
            // Hug a routed line at the clearance: the parallel lines
            // and the corner wraps around its points.
            for p in poly {
                xs.push((p.x - LINE_CLEARANCE, false));
                xs.push((p.x + LINE_CLEARANCE, false));
                ys.push((p.y - LINE_CLEARANCE, false));
                ys.push((p.y + LINE_CLEARANCE, false));
            }
            // The rule-15 pinned coordinates: a bend of a routed line
            // that shares a (rectangle, edge) bundle with this line
            // couples with this line's same-direction bend on the same
            // incoming axis — the new rule reads every bend on its own,
            // through the run leaving it immediately, and the two
            // after-runs' distance must be one of the pair's port
            // spacings on their shared (rectangle, edge)s (outcome 1).
            // The candidate's bend sits on the grid, so its after-run
            // offset (its point's coordinate on the axis perpendicular
            // to the routed bend's incoming run) must be the routed
            // bend's after-offset ± a spacing: pin that axis's
            // coordinates at `after-offset ± spacing`. The bundle-
            // keeping corners of rule 15 sit on such columns/rows;
            // without them the least-bends routes the spacing makes
            // attractive are unreachable on the grid and the line falls
            // back to a longer route with more bends (rule 13). Only
            // candidates — every feasibility check (clearances, the
            // rule-15 placement/terminus checks, the validators) still
            // decides (the spacings here are over-approximate: the
            // neighbouring scope and the axis/turn guards of
            // [`rule15_pair_spacings`] are not applied).
            let their_exits = [
                exit_of(poly[0], obs.rects).unwrap_or(NO_EXIT),
                exit_of(poly[poly.len() - 1], obs.rects).unwrap_or(NO_EXIT),
            ];
            let their_ports = [poly[0], poly[poly.len() - 1]];
            let our_exits = [
                exit_of(tips[0].1, obs.rects).unwrap_or(NO_EXIT),
                exit_of(tips[1].1, obs.rects).unwrap_or(NO_EXIT),
            ];
            let our_ports = [tips[0].1, tips[1].1];
            if !exits_share(&our_exits, &their_exits) {
                continue;
            }
            let spacings = exit_port_spacings(&our_exits, &our_ports, &their_exits, &their_ports);
            for b in rule15_bends_of(poly, obs.rects) {
                // The routed bend's after-run offset — its point's
                // coordinate on the axis perpendicular to its incoming
                // run (the run leaving it immediately): the coordinate
                // the rule-15 after-distance is read against.
                let offset = after_offset_of(&b);
                for s in &spacings {
                    if b.horiz {
                        // The candidate's coupled bend turns from a
                        // horizontal run: its after-run is vertical and
                        // the after-distance is the bends' x difference
                        // — pin the columns.
                        xs.push((offset + s, false));
                        xs.push((offset - s, false));
                        // The band read: the candidate's after-run
                        // horizontal against this bend's horizontal
                        // incoming run (the staggered staircase) — the
                        // facing is the bends' y difference — pin the
                        // rows at the bend's coordinate ± the spacing.
                        ys.push((b.point.y + s, false));
                        ys.push((b.point.y - s, false));
                    } else {
                        ys.push((offset + s, false));
                        ys.push((offset - s, false));
                        // The band read, the other axis: the candidate's
                        // after-run vertical against this bend's vertical
                        // incoming run — the facing is the bends' x
                        // difference — pin the columns.
                        xs.push((b.point.x + s, false));
                        xs.push((b.point.x - s, false));
                    }
                }
            }
        }
        let xs = filter_coords(xs);
        let ys = filter_coords(ys);
        // The per-node passability.
        let mut passable = vec![true; xs.len() * ys.len()];
        for (yi, &y) in ys.iter().enumerate() {
            for (xi, &x) in xs.iter().enumerate() {
                let p = egui::pos2(x, y);
                let ok = !obs
                    .rects
                    .iter()
                    .any(|r| point_near_rect(p, r.rect()))
                    && obs
                        .routed
                        .iter()
                        .all(|(_, poly)| point_poly_clear(p, poly, LINE_CLEARANCE));
                passable[yi * xs.len() + xi] = ok;
            }
        }
        Self { xs, ys, passable }
    }

    /// The node index of the point `p` — `None` when it is not a grid
    /// intersection or the node is not passable.
    fn node_at(&self, p: egui::Pos2) -> Option<usize> {
        let xi = self
            .xs
            .binary_search_by(|x| x.total_cmp(&p.x))
            .ok()
            .filter(|i| (self.xs[*i] - p.x).abs() < EPS)?;
        let yi = self
            .ys
            .binary_search_by(|y| y.total_cmp(&p.y))
            .ok()
            .filter(|i| (self.ys[*i] - p.y).abs() < EPS)?;
        let id = yi * self.xs.len() + xi;
        self.passable[id].then_some(id)
    }

    /// The point of the node `id`.
    fn point_of(&self, id: usize) -> egui::Pos2 {
        let xi = id % self.xs.len();
        let yi = id / self.xs.len();
        egui::pos2(self.xs[xi], self.ys[yi])
    }
}

/// Sort + de-dupe the `(coordinate, required)` list, keeping the
/// required coordinates first among equal values. The list is **not**
/// thinned by any spacing rule: the minimum bend distance (rule 3) is a
/// soft constraint on the path (rule 7), accounted for in the A\* cost
/// — not on the coordinate set. Dropping coordinates here (as an
/// earlier version did around the required ones) deletes the corridor
/// coordinates next to the ports and forces huge detours.
fn filter_coords(mut coords: Vec<(f32, bool)>) -> Vec<f32> {
    coords.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
    let mut out: Vec<f32> = Vec::with_capacity(coords.len());
    for (c, _) in coords {
        if out.last().is_none_or(|l| (c - *l).abs() >= EPS) {
            out.push(c);
        }
    }
    out
}

/// The four axis directions by index (the opposite of `d` is `d ^ 1`):
/// 0 = −x, 1 = +x, 2 = −y, 3 = +y.
const DIRS: [(f32, f32); 4] = [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)];

/// The direction index of an axis-aligned unit vector.
fn dir_of(v: (f32, f32)) -> usize {
    DIRS.iter()
        .position(|&(dx, dy)| (dx - v.0).abs() < EPS && (dy - v.1).abs() < EPS)
        .expect("an axis-aligned unit vector")
}

/// Rule 15's verdict on the **goal-tip bend** — the verdict analogue of
/// [`rule15_bend_verdict`] for the terminus: `(feasible, splits)`. The
/// goal pop places the path's last bend (unless the arrival merges with
/// the last stub, then the path ends straight into the port): the tip
/// bend's after-run is the last stub, read off the bend point
/// immediately (the new rule reads every bend on its own); the pair loop
/// is the one [`rule15_bend_verdict`] runs — exempt pairs skipped, an
/// illegal after-bend distance rules the arrival out, a departure
/// (after-distance beyond every coupled spacing — outcome 2) counts as
/// a split. The keeping-first phase of [`route_line`] rejects the goal
/// on `splits > 0`; the weighted phase only needs `.0`. Every other
/// bend of the path was already checked when its hop placed it (the
/// placement check in [`astar`]), so the terminus reads only this one.
fn rule15_terminus_verdict(
    goal: egui::Pos2,
    d: usize,
    no_last: usize,
    q_exits: &[(u32, usize); 2],
    q_ports: &[egui::Pos2; 2],
    obs: &Obstacles<'_>,
) -> (bool, usize) {
    if d == no_last ^ 1 {
        return (true, 0); // the arrival merges with the last stub: no tip bend
    }
    let (din, dout) = (DIRS[d], DIRS[no_last ^ 1]);
    let tip = Rule15Bend {
        point: goal,
        horiz: din.1.abs() < EPS,
        sign: turn_sign(din, dout),
        exits: *q_exits,
        ports: *q_ports,
        din,
        dout,
        // The tip bend sits at the walk's far end: `along = len` (any
        // value past every real position) reads it **last** in a frame
        // out of `ports[0]`'s exit (`pos = along`) and **first** in a
        // frame out of `ports[1]`'s exit (`pos = len − along = 0`) —
        // the band clause's walk order, without the (unknown at the goal
        // pop) path length: every other bend's frame position lies
        // strictly between the two. The unit run vectors keep the band
        // read's overlap test inert here (the extents are ~1 long) —
        // the finished path's backstop re-checks the tip with the real
        // segments.
        along: f32::MAX / 4.0,
        len: f32::MAX / 4.0,
    };
    rule15_bend_verdict(&tip, obs.bends, &obs.edge_ports)
}

/// Rule 15 at the **terminus**: may the goal-tip bend stand (the
/// feasibility half of [`rule15_terminus_verdict`])? A no-tip-bend
/// arrival (the last stub's direction) is trivially feasible.
fn rule15_terminus_ok(
    goal: egui::Pos2,
    d: usize,
    no_last: usize,
    q_exits: &[(u32, usize); 2],
    q_ports: &[egui::Pos2; 2],
    obs: &Obstacles<'_>,
) -> bool {
    rule15_terminus_verdict(goal, d, no_last, q_exits, q_ports, obs).0
}

/// A\* from `start` to `goal` over `grid`, obstacles `obs`: the shortest
/// (L1) feasible path as the list of node points, or `None` when the
/// goal is unreachable.
///
/// The search runs over **(node, incoming direction)** states: the
/// state carries the incoming direction, so the expansion never takes
/// the hop back along the line it came in on (no spikes — a path may
/// hop down and back up in the same column, and the merged segment
/// would be shorter than the two hops suggest); `no_first` is applied
/// on the real first hop (the start states' directions are phantoms)
/// and `no_last` on the arrival at the goal (the same spike against
/// the rectangle connections). All hops are clear of the obstacles.
/// The Manhattan distance to the goal is the admissible + consistent
/// heuristic; the heap's total order (state ids include the direction)
/// makes the expansion fully deterministic.
///
/// The cost packs the bend count into the length (see
/// [`ASTAR_BEND_SCALE`]): among the equal-length routes the search
/// returns the one with the **fewest bends** (rule 13) — the bends it
/// counts include the two stub-tip corners (the first hop bends at the
/// first tip unless it continues the stub; the hop into the goal bends
/// at the goal's tip unless it merges with the last stub). Under the
/// bends the **bundle splits** are packed (see [`ASTAR_SPLIT_WEIGHT`]):
/// a placement that leaves the bundle (rule 15 outcome 2 — its
/// after-distance exceeds every coupled spacing, counted by
/// [`rule15_bend_verdict`]) adds the weight, so among the routes that
/// tie on length **and** bend count the one with the **fewest bundle
/// splits** wins — outcome 2 survives only when no bundle-keeping
/// route ties (rule 15's "mandatory" condition, the within-combo half).
/// Under the splits the **soft rule-3** bend-distance violations are
/// packed (see [`BEND_VIOLATION_WEIGHT`]): a hop shorter than
/// [`MIN_BEND_DIST`] that forms its own segment in the merged path — it
/// turns instead of continuing the run before it, and it does not merge
/// away with one of the two fixed stubs — adds the weight, so among the
/// routes that tie on length, bend count **and** splits the one with
/// fewer rule-3 violations wins. Rule 3 is never a hard constraint: no
/// hop is skipped for being short (rule 7 — the shortest path is the
/// top priority, the constraint only re-orders ties).
///
/// **Rule 15** is a hard constraint read **per bend on its own** — the
/// new rule applies to every bend, "independent of what the line does
/// afterwards": the hop that places a bend (it turns at `p`) checks the
/// bend against the routed lines' bend table right there
/// ([`rule15_bend_verdict`]) — the bend's after-run is the run leaving
/// it immediately, its offset the bend point's coordinate on the
/// perpendicular axis, known at the placement — and a violated spacing
/// rules the hop direction out entirely (the edge-pair combo then finds
/// no route and the line moves on to the next combo). The goal pop
/// checks the one bend the hops never placed — the **goal-tip bend**
/// ([`rule15_terminus_ok`]) — and [`route_combo`] re-checks the
/// finished merged path with [`path_rule15_ok`] as a backstop (it
/// catches the degenerate routes the placement checks never ran on,
/// the start == goal early return).
///
/// Residual: the goal-tip bend is placed at the goal pop, so its split
/// count is **not** in the cost — its feasibility is checked there
/// ([`rule15_terminus_ok`]) and its splits are compared by the
/// cross-combo fewest-split cascade of [`route_line`] (the within-combo
/// criterion cannot see a bend the search has not walked to yet). This
/// residual applies to the **weighted** phase (`no_splits == false`)
/// only: the keeping phase rejects every split placement — hop and
/// goal-tip alike — outright.
///
/// `no_splits` selects the **keeping-first phase** of [`route_line`]
/// (rule 15 outranks rule 7/13 — "the equal parallel spacing is never
/// relaxed to shorten a route"): every hop whose placement leaves a
/// bundle ([`rule15_bend_verdict`]'s splits) and every goal arrival
/// whose tip bend would ([`rule15_terminus_verdict`]) is **skipped** —
/// the search returns the shortest **0-split** route or `None` (the
/// departure is then mandatory: no bundle-keeping route exists for
/// this combo). With `no_splits == false` the search is the weighted
/// one above: the splits ride the cost ([`ASTAR_SPLIT_WEIGHT`]) as the
/// within-combo tie-break. The phase split is a **hard constraint**,
/// not a cost re-weighting: the f32 cost already blurs at ~1e6 scale
/// (`ASTAR_BEND_SCALE` 1000 over path lengths), so a split tier big
/// enough to dominate length and bends would have to sit ≥ 1e8 — where
/// the float noise eats the bend/violation tiers below it.
fn astar(
    grid: &Grid,
    start: usize,
    goal: usize,
    obs: &Obstacles<'_>,
    no_first: usize,
    no_last: usize,
    q_exits: &[(u32, usize); 2],
    q_ports: &[egui::Pos2; 2],
    no_splits: bool,
) -> Option<Vec<egui::Pos2>> {
    #[cfg(test)]
    stats::note_astar();
    if start == goal {
        return Some(vec![grid.point_of(start)]);
    }
    let n = grid.passable.len();
    let mut g = vec![f32::INFINITY; n * 4];
    let mut parent = vec![u32::MAX; n * 4];
    let mut closed = vec![false; n * 4];
    let mut heap = std::collections::BinaryHeap::new();
    // Rule 16 (the search half): the simplicity test of the candidate
    // hops — the two stubs (port → tip) as segments and the cached
    // walk-segment lists of the closed states (filled at the pop, the
    // parent chain fixed by then; the test reads the list, never the
    // chain, so no walk is reconstructed per hop).
    let stub_a_seg = [q_ports[0], grid.point_of(start)];
    let stub_b_seg = [grid.point_of(goal), q_ports[1]];
    let mut walks: Vec<Vec<(egui::Pos2, egui::Pos2)>> = vec![Vec::new(); n * 4];
    let h = |id: usize| l1(grid.point_of(id), grid.point_of(goal)) * ASTAR_BEND_SCALE;
    // The stub lengths at the two ports: the rule-15 table's walk
    // position (`along`) reads from the **port** (the arc length from
    // `ports[0]`), while `g` measures from the start **tip** — the
    // placed bend's position adds the first stub, and the goal-side
    // frame's complement (`len − along`) the last one.
    let stub_a = l1(grid.point_of(start), q_ports[0]);
    let stub_b = l1(grid.point_of(goal), q_ports[1]);
    // The start states: the first hop in any direction but the one that
    // would spike back along the first stub.
    for d in 0..4 {
        if d == no_first {
            continue;
        }
        let s = start * 4 + d;
        g[s] = 0.0_f32;
        heap.push(std::cmp::Reverse(Key(h(start), h(start), s as u32)));
    }
    while let Some(std::cmp::Reverse(Key(_, _, st))) = heap.pop() {
        let st = st as usize;
        let (id, d) = (st / 4, st % 4);
        if closed[st] {
            continue;
        }
        if id == goal && d != no_last {
            // Rule 15 (the terminus): the goal pop places the path's
            // last bend — the goal-tip bend (its after-run is the last
            // stub, unless the arrival merges with it) — checked against
            // the routed lines' table here; every other bend was checked
            // when its hop placed it. The goal tip is a fixed node: an
            // arrival direction that violates the spacing is not
            // accepted; the search goes on with the other goal states
            // (the combo fails when none of them is valid). In the
            // keeping phase a tip bend that would **leave** a bundle
            // (splits > 0 — outcome 2) rules the arrival out too: the
            // route must not depart here.
            let terminus_ok = if no_splits {
                let (ok, splits) =
                    rule15_terminus_verdict(grid.point_of(id), d, no_last, q_exits, q_ports, obs);
                ok && splits == 0
            } else {
                rule15_terminus_ok(grid.point_of(id), d, no_last, q_exits, q_ports, obs)
            };
            if terminus_ok {
                // Reconstruct: walk the parent states back to the start.
                let mut path = vec![grid.point_of(id)];
                let mut cur = st;
                while g[cur] > 0.0 {
                    cur = parent[cur] as usize;
                    path.push(grid.point_of(cur / 4));
                }
                path.reverse();
                return Some(path);
            }
        }
        closed[st] = true;
        let p = grid.point_of(id);
        let first = g[st] == 0.0;
        // Rule 16 (the search half): cache this state's walk segments —
        // the parent chain back to the start state, the segments in
        // walk order. The chain is fixed once the state is closed (the
        // consistent heuristic never improves a closed state), so the
        // list is built **once per expansion** and every candidate hop
        // below reads it — no walk is reconstructed per hop. The last
        // entry ends at `p`, the hop's start point: the adjacency
        // exemption of [`hop_simple`] skips it.
        {
            let mut chain: Vec<egui::Pos2> = Vec::new();
            let mut cur = st;
            chain.push(grid.point_of(cur / 4));
            while g[cur] > 0.0 {
                cur = parent[cur] as usize;
                chain.push(grid.point_of(cur / 4));
            }
            chain.reverse();
            walks[st] = chain.windows(2).map(|w| (w[0], w[1])).collect();
        }
        let (xi, yi) = (id % grid.xs.len(), id / grid.xs.len());
        for (d2, &(dx, dy)) in DIRS.iter().enumerate() {
            // No hop back along the line the path came in on (the spike).
            if d2 == d ^ 1 {
                continue;
            }
            // The first hop must not spike back along the first stub:
            // the start states carry phantom incoming directions, so
            // `no_first` cannot ride on the `d ^ 1` rule — it is applied
            // here, on the real first hop (a start state's `g` is 0).
            if g[st] == 0.0 && d2 == no_first {
                continue;
            }
            // Rule 15 (the placement): this hop places a bend at `p`
            // when it turns — and the new rule reads every bend **on its
            // own**, through the run leaving it immediately: the bend's
            // after-run is the `d2` run from `p`, its offset the bend
            // point's coordinate on the perpendicular axis — known the
            // moment the bend is placed. The bend must keep a legal
            // after-bend distance against every coupled bend of the
            // routed lines; a violated spacing rules this hop direction
            // out entirely. The verdict ([`rule15_bend_verdict`]) also
            // counts the bundle splits the placement makes (outcome 2 —
            // the bend leaves the bundle): in the keeping phase
            // (`no_splits`) the split placement is ruled out like the
            // violated one, in the weighted phase it rides the cost
            // ([`ASTAR_SPLIT_WEIGHT`]) so the equal-length equal-bend
            // search prefers the bundle-keeping bend positions.
            let bends_here = if first {
                d2 != no_first ^ 1
            } else {
                d2 != d
            };
            let mut splits_here = 0usize;
            if bends_here {
                let din = if first { DIRS[no_first ^ 1] } else { DIRS[d] };
                let placed = Rule15Bend {
                    point: p,
                    horiz: din.1.abs() < EPS,
                    sign: turn_sign(din, DIRS[d2]),
                    exits: *q_exits,
                    ports: *q_ports,
                    din,
                    dout: DIRS[d2],
                    // The walk position (the table's convention — the
                    // arc length from `ports[0]`'s port): the first
                    // stub plus the walked distance. `len` — only the
                    // goal-side frame's complement reads it — is the
                    // walk's tightest lower bound (the stubs plus the
                    // straight-line remainder): exact when the rest of
                    // the walk is straight, and the band clause's walk
                    // order then reads the placed bend marginally early
                    // at worst. The unit run vectors keep the band
                    // read's overlap test to the bend's immediate
                    // neighbourhood. Both approximations are safe: the
                    // finished path's backstop ([`path_rule15_ok`])
                    // re-checks every bend with the real table.
                    along: stub_a + g[st],
                    len: stub_a + g[st] + stub_b + l1(p, grid.point_of(goal)),
                };
                let (ok, splits) = rule15_bend_verdict(&placed, obs.bends, &obs.edge_ports);
                if !ok || (no_splits && splits > 0) {
                    continue;
                }
                splits_here = splits;
            }
            // Scan the nodes along the ray in direction d2: the first
            // blocked node blocks the whole ray beyond it (the hops are
            // collinear and would cross it), so the scan breaks there.
            //
            // The obstacle test runs **once per ray**, not per node: a
            // prefix of a clear segment is clear (the distance to every
            // obstacle only grows when the segment shrinks — the
            // Euclidean rectangle clearance and the segment distances
            // alike), so the clear steps
            // of the ray form a prefix, and
            //
            // 1. a boolean pass finds the last *passable* node `k`
            //    (the grid nodes alone — no obstacle test),
            // 2. one `seg_clear` on the full hop `p → node(k)` settles
            //    the whole ray when it is clear,
            // 3. when it is not, a binary search over the monotone
            //    prefix finds the last **clear** step `m ≤ k`
            //    (`log2(k)` tests instead of `k`).
            //
            // The pushed states — and so the result — are exactly the
            // ones the per-node test pushed.
            let (nx_dir, ny_dir) = (dx as i64, dy as i64);
            let mut k = 0_i64; // the last passable step (0 = none)
            loop {
                let step = k + 1;
                let (nx, ny) = (xi as i64 + nx_dir * step, yi as i64 + ny_dir * step);
                if nx < 0 || ny < 0 || nx >= grid.xs.len() as i64 || ny >= grid.ys.len() as i64 {
                    break;
                }
                let nid = (ny as usize) * grid.xs.len() + (nx as usize);
                if !grid.passable[nid] {
                    break;
                }
                k = step;
            }
            // The node of ray step `s` (the ray's origin is step 0).
            let node_at = |s: i64| -> Option<usize> {
                let nx = xi as i64 + nx_dir * s;
                let ny = yi as i64 + ny_dir * s;
                Some((ny as usize) * grid.xs.len() + (nx as usize))
            };
            // The full hop clear? (step 0 is the origin itself — the
            // empty hop, always clear.)
            let m = if k == 0 {
                0
            } else if obs.seg_clear(p, grid.point_of(node_at(k).unwrap())) {
                k
            } else {
                // Binary search the last clear step of the monotone
                // prefix [0, k]:
                let (mut lo, mut hi) = (0_i64, k);
                while lo < hi {
                    let mid = (lo + hi + 1) / 2;
                    if obs.seg_clear(p, grid.point_of(node_at(mid).unwrap())) {
                        lo = mid;
                    } else {
                        hi = mid - 1;
                    }
                }
                lo
            };
            let mut step = 1_i64;
            while step <= m {
                let nid = node_at(step).unwrap();
                let q = grid.point_of(nid);
                let len = l1(p, q);
                step += 1;
                let ns = nid * 4 + d2;
                if closed[ns] {
                    continue;
                }
                // Rule 16 (the search half): the hop must not cross or
                // touch the walk so far or either stub — a loop closing
                // on the line's own runs, or a T-touch on them, is
                // ruled out **at the placement**, so the search never
                // returns (nor spends its budget on) a non-simple path
                // and the combo keeps its simple shortest route instead
                // of losing the whole combo to the post-hoc validator.
                if !hop_simple(
                    &walks[st],
                    stub_a_seg,
                    stub_b_seg,
                    p,
                    q,
                    first,
                    nid == goal,
                ) {
                    continue;
                }
                // The bends this hop adds (rule 13): the first hop
                // bends at the stub tip unless it continues the first
                // stub (collinear); every later hop bends at the node
                // unless it goes straight on; a hop into the goal bends
                // at the goal's tip unless it merges with the last
                // stub (packed into the cost — see [`ASTAR_BEND_SCALE`]).
                let bends = if g[st] == 0.0 {
                    usize::from(d2 != no_first ^ 1)
                } else {
                    usize::from(d2 != d)
                };
                let tip = if nid == goal {
                    usize::from(d2 != no_last ^ 1)
                } else {
                    0
                };
                // The soft rule-3 violation this hop adds: a hop
                // shorter than [`MIN_BEND_DIST`] that forms its own
                // segment in the merged path — it does not merge away
                // with the run before it (going straight on) and not
                // with one of the two fixed stubs (the first hop
                // continuing the first stub outward, the hop into the
                // goal continuing the last stub toward the port). Packed
                // under the bend count (see [`BEND_VIOLATION_WEIGHT`]) —
                // a tie-break only, never a hard constraint (rule 7:
                // the shortest path is never lengthened to fulfill
                // rule 3).
                let merges = if g[st] == 0.0 {
                    // The first hop: the phantom `d` is no run to merge
                    // with — it merges with the first stub only when it
                    // continues it outward.
                    d2 == no_first ^ 1
                } else {
                    d2 == d || (nid == goal && d2 == no_last ^ 1)
                };
                let violation = len < MIN_BEND_DIST - EPS && !merges;
                // The cascade order length ≫ bends ≫ splits ≫ violations:
                // the bend placement's bundle splits ([`ASTAR_SPLIT_WEIGHT`])
                // sit between the bend count and the rule-3 violations,
                // the within-combo half of rule 15's "mandatory" condition.
                let g_new = g[st] + len * ASTAR_BEND_SCALE
                    + (bends + tip) as f32
                    + splits_here as f32 * ASTAR_SPLIT_WEIGHT
                    + f32::from(violation) * BEND_VIOLATION_WEIGHT;
                if g_new < g[ns] - EPS {
                    g[ns] = g_new;
                    parent[ns] = st as u32;
                    heap.push(std::cmp::Reverse(Key(g_new + h(nid), h(nid), ns as u32)));
                }
            }
        }
    }
    None
}

/// The edge pair the old facing-edge rule would pick (the dominant
/// center axis; a tie goes left/right) — the first combo tried, ahead of
/// the lower-bound order, so the familiar routing wins ties.
fn facing_pair(from: &Rectangle, to: &Rectangle) -> (usize, usize) {
    let dx = to.center.x - from.center.x;
    let dy = to.center.y - from.center.y;
    if dx.abs() >= dy.abs() {
        (if dx >= 0.0 { 1 } else { 0 }, if dx >= 0.0 { 0 } else { 1 })
    } else {
        (if dy >= 0.0 { 2 } else { 3 }, if dy >= 0.0 { 3 } else { 2 })
    }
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
/// rule-12 re-spacing pass ([`respread_uneven_edges`]) groups by.
fn route_line(
    line: &Line,
    ports: &LinePorts,
    obs: &Obstacles<'_>,
    pin: Option<(usize, usize)>,
    banned: &[(u32, u32, usize)],
) -> Option<(Vec<egui::Pos2>, usize, usize)> {
    #[cfg(test)]
    stats::note_line();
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
/// (the cycle-breaking convergence pass of [`route_all`], which pins
/// every line to the canonical ports its group re-spaced to); `None`
/// tries all sixteen pairs. `banned` lists the (line, rectangle, edge)
/// triples a knocked-out line's failed placement forbids **for that
/// line only** — the contested edge stays open to the other lines.
fn route_combos(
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
    let mut combos: Vec<(f32, usize, usize, usize, usize)> = Vec::with_capacity(16);
    for (ci, (ae, be)) in (0..4_usize)
        .flat_map(|ae| (0..4).map(move |be| (ae, be)))
        .enumerate()
    {
        let (pa, pb) = (ports.from[ae], ports.to[be]);
        let lb = l1(pa.tip, pb.tip) + 2.0 * STUB;
        let facing_rank = usize::from((ae, be) != facing);
        combos.push((lb, facing_rank, ci, ae, be));
    }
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
        if let Some(raw) = route_combo(line, ports, ae, be, obs, no_splits) {
            let merged = merge_collinear(raw);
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
/// its own at the bend's placement ([`astar`]) and for the goal-tip bend
/// at the terminus ([`rule15_terminus_verdict`]): the combo's route is
/// its shortest rule-15-feasible one, or the combo is infeasible. In the
/// keeping phase (`no_splits`) "feasible" tightens to **0-split** — a
/// hop or a goal-tip bend that would leave a bundle rules the combo's
/// route out (the departure is then mandatory for this combo only when
/// the keeping phase fails as a whole). The finished merged path is
/// re-checked with [`path_rule15_ok`] — the backstop for the degenerate
/// routes the placement checks never ran on (the start == goal early
/// return).
fn route_combo(
    line: &Line,
    ports: &LinePorts,
    ae: usize,
    be: usize,
    obs: &Obstacles<'_>,
    no_splits: bool,
) -> Option<Vec<egui::Pos2>> {
    let (pa, pb) = (ports.from[ae], ports.to[be]);
    // The stubs must be clear (they are exempt from their own exit
    // rectangle's clearance zone, but not from anything else).
    if !obs.stub_clear(&pa, line.from) || !obs.stub_clear(&pb, line.to) {
        return None;
    }
    // The line's two (rectangle, edge) exits — the rule-15 bundle scope:
    // a bend of another line is only compared when that line shares one
    // of these (rectangles, edges) (the user's re-scope) — and its two
    // ports, the bundle spacings' anchor: a compared pair's legal
    // after-bend distances are its port spacings on the shared
    // (rectangle, edge)s (and anything farther).
    let exits = [exit_of(pa.point, obs.rects).unwrap_or(NO_EXIT), exit_of(pb.point, obs.rects).unwrap_or(NO_EXIT)];
    let q_ports = [pa.point, pb.point];
    let grid = Grid::new([(pa.tip, pa.point), (pb.tip, pb.point)], obs);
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
/// [`EPS`]) — the stub tips and the grid path's endpoints coincide by
/// construction.
fn push_unique(path: &mut Vec<egui::Pos2>, p: egui::Pos2) {
    if !path
        .last()
        .is_some_and(|l| (l.x - p.x).abs() < EPS && (l.y - p.y).abs() < EPS)
    {
        path.push(p);
    }
}

/// The length of the polyline `path` (the sum of its segment lengths —
/// every segment is axis-aligned, so the L1 distance is the length).
fn path_length(path: &[egui::Pos2]) -> f32 {
    path.windows(2).map(|w| l1(w[0], w[1])).sum()
}

/// True when the path is a valid route: every segment axis-aligned and
/// clear of the obstacles, every bend — the interior points (the
/// stub tips and the grid bends) — at least [`RECT_CLEARANCE`] from
/// every rectangle edge (rule 14), and the whole path a **simple** path
/// (rule 16 — [`path_self_clear`]: it never crosses or touches itself,
/// its own stubs included). The first and last segments are the
/// **stubs** (the rectangle connections): each is exempt from the
/// clearance of its *own* exit rectangle — the connection itself lives
/// inside that rectangle's clearance zone — but must still stay clear of
/// every other rectangle and of every routed polyline; every middle
/// (grid) segment must be clear of everything. The bend distance (rule
/// 3) is soft (rule 7): segments shorter than [`MIN_BEND_DIST`] are
/// **not** rejected — the shortest path wins. Taking the endpoint ids
/// lets the centering pass re-validate a path whose stubs changed
/// length.
fn path_valid(path: &[egui::Pos2], obs: &Obstacles<'_>, from_id: u32, to_id: u32) -> bool {
    let n = path.len();
    if n < 2 {
        return false;
    }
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
            .all(|(_, poly)| seg_poly_clear(p, q, poly, LINE_CLEARANCE));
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

// ---------------------------------------------------------------------------
// The centering pass
// ---------------------------------------------------------------------------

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

/// The unit axis vector from `a` to `b` (±1 on the dominant axis) — the
/// slide direction of the centering pass. `None` for a zero-length
/// segment (cannot happen on a valid path).
fn unit_axis(a: egui::Pos2, b: egui::Pos2) -> Option<(f32, f32)> {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    if dx.abs() >= dy.abs() {
        if dx.abs() < EPS {
            None
        } else {
            Some((dx.signum(), 0.0))
        }
    } else if dy.abs() < EPS {
        None
    } else {
        Some((0.0, dy.signum()))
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
/// feature — against the slide-dependent total — keeps both adjacent
/// segments at least [`MIN_BEND_DIST`] long (which also rules out the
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
fn center_bends(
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
    let segs: Vec<f32> = (0..n - 1).map(|i| l1(path[i], path[i + 1])).collect();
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
        // Bends p[j]: j < k do not move; j >= k shift by t.
        // Segment midpoints: j < k - 1 do not move; j == k - 1 shift by
        // t/2 (the segment before the slide grows by t); j >= k shift by
        // t.
        let mut features: Vec<(f32, f32, bool)> = Vec::new();
        for (j, &pre_j) in pre.iter().enumerate().take(n - 1).skip(1) {
            let b = if j >= k { 1.0_f32 } else { 0.0_f32 };
            features.push((pre_j, b, true));
        }
        for j in 0..n - 2 {
            let (a0, b) = if j >= k {
                (pre[j] + segs[j] / 2.0, 1.0_f32)
            } else if j == k - 1 {
                (pre[j] + segs[j] / 2.0, 0.5_f32)
            } else {
                (pre[j] + segs[j] / 2.0, 0.0_f32)
            };
            features.push((a0, b, false));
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
/// path lands on a bend or on a segment midpoint (within [`EPS`]).
fn is_centered(path: &[egui::Pos2], half: f32) -> bool {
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

/// The polyline with consecutive **collinear** points merged away (a
/// middle point that does not bend is dropped) — the shape the
/// consumers render and hit-test; the geometry is unchanged. Applied to
/// the routed path at the end of [`route_all`] (the router itself works
/// on the raw stub/tip/bend shape).
fn merge_collinear(path: Vec<egui::Pos2>) -> Vec<egui::Pos2> {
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

// ---------------------------------------------------------------------------
// The whole-document pass
// ---------------------------------------------------------------------------

/// The maximum number of routing passes: the initial pass plus the
/// rule-12 re-spacing passes (each re-spacing moves the ports of the
/// unevenly spaced edges and re-routes everything against them). A
/// scene whose re-spacing keeps flip-flopping the edge choices is
/// caught earlier by the cycle detection in [`route_all`]; this cap is
/// the deterministic backstop for a pass sequence that never repeats
/// within the budget.
const MAX_ROUTING_PASSES: usize = 6;

/// The maximum number of convergence rounds of the cycle-breaking
/// step in [`route_all`]: each round canonicalises the current groups
/// and re-routes pinned to them; a round whose pinned output does not
/// hold rule 12 (a pinned line's canonical port was blocked) feeds its
/// own choices to the next round. Deterministic budget for a scene
/// whose canonical routing keeps knocking lines out.
const CONVERGENCE_ROUNDS: usize = 6;

/// One routable line's chosen port edges — the edges of the `from` and
/// the `to` rectangle the route actually connects to (the grouping
/// input of [`respread_uneven_edges`], rule 12).
#[derive(Clone, Copy)]
struct PortChoice {
    /// The line's id.
    line_id: u32,
    /// The edge index on the `from` rectangle (0..=3).
    from_edge: usize,
    /// The edge index on the `to` rectangle (0..=3).
    to_edge: usize,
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
const REPAIR_BUDGET: usize = 64;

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
const REPAIR_BUDGET_DEP_PASS: usize = 256;

/// Route every line of the document: the deterministic entry point the
/// app consumes (the SVG build, the line hit tests and the Line tool's
/// preview all go through it).
///
/// The lines are routed **per line-connected component** (the rects a
/// chain of lines links — [`line_components`]): each component runs the
/// whole pipeline below alone ([`route_component`]), with every
/// rectangle of the scene and the final routes of the components routed
/// before it (the shortest connection first — the frozen-obstacle order
/// mirrors the global shortest-first semantics) in its obstacle set.
/// The components share nothing but the obstacle set — not the passes,
/// not the convergence rounds, not the repair budget, not the
/// acceptance — so a component's result is exactly the one routing it
/// alone against those obstacles would give: deleting or moving a
/// far-away component never changes a component's routes (locality —
/// the routing of one cluster is a pure function of its own geometry
/// plus the geometry that physically binds it, rule 10).
///
/// The lines are routed one by one in the fixed order — shortest
/// center-to-center distance first, ties by line id — each against the
/// rectangles and the already-routed lines as obstacles (see
/// [`route_line`]); the result is returned **in the input order** of
/// `lines`. A line whose endpoint rectangle is missing from `squares`
/// comes back unroutable (the consumers skip it — there is no center to
/// draw the fallback to); an unroutable line is not an obstacle for the
/// others.
///
/// The routing runs in passes until the rule-12 spacing is stable (the
/// lines connected to one edge evenly spaced on it) — see
/// [`respread_uneven_edges`]. The re-spacing moves ports, which can
/// flip a line's cheapest edge and change the groups, so the iteration
/// can cycle without a fixed point. When a pass's edge choices repeat
/// an earlier pass's, the cycle is broken in rounds: the repeated
/// choice vector's groups are canonicalised and everything is re-routed
/// **pinned to that vector**, then **free** (the knocked-out lines
/// re-join on the re-spaced board, their own failed (line, rectangle,
/// edge) triples banned for them alone); the rounds repeat until one
/// holds rule 12 — bounded and deterministic. Every pass and every
/// round's output is a candidate for the returned result, ranked by
/// [`consider`]: rule-12 canonical spacing comes first (a canonical
/// result is never displaced by a non-canonical one); among canonical
/// results the dashed-line count beats the length; among the rest the
/// total path length ascending decides. When the best is still
/// imperfect — fully routed but non-canonical, or canonical but
/// dashing lines — the bounded [`repair_pass`] tries to surface the
/// fully-routed canonical arrangement the greedy passes missed. The
/// iteration is also capped at [`MAX_ROUTING_PASSES`], the rounds at
/// [`CONVERGENCE_ROUNDS`], the repair at [`REPAIR_BUDGET`]
/// (deterministic budgets).
/// A rect's pure-geometry order key: center (top-to-bottom, then
/// left-to-right), then size. The tuple [`rect_order`] and the routing
/// order / slot / repair tie-breaks compare — a relabeling of line ids
/// ties only true twins (the same endpoint rects), so it only ever
/// swaps which physical line fills which slot (the picture, the set of
/// drawn segments, is invariant).
type RectKey = (f32, f32, f32, f32);

fn rect_geom_key(r: &Rectangle) -> RectKey {
    (r.center.y, r.center.x, r.size.y, r.size.x)
}

fn key_cmp(a: &RectKey, b: &RectKey) -> std::cmp::Ordering {
    a.0
        .total_cmp(&b.0)
        .then(a.1.total_cmp(&b.1))
        .then(a.2.total_cmp(&b.2))
        .then(a.3.total_cmp(&b.3))
}

/// The order of two lines' geometry keys ((from-rect, to-rect) each):
/// the relabeling-invariant line discriminator (rule 10).
fn line_key_cmp(a: &(RectKey, RectKey), b: &(RectKey, RectKey)) -> std::cmp::Ordering {
    key_cmp(&a.0, &b.0).then(key_cmp(&a.1, &b.1))
}

/// The canonical rect order (rule 10): top-to-bottom, then left-to-
/// right, then by size, and finally by id. A pure function of the
/// rect's **geometry** — the id is only the last resort for degenerate
/// identical-geometry rects; the color is never read (colors must not
/// affect routing).
fn rect_order(a: &Rectangle, b: &Rectangle) -> std::cmp::Ordering {
    key_cmp(&rect_geom_key(a), &rect_geom_key(b)).then(a.id.cmp(&b.id))
}

/// The canonical orientations of the lines (rule 10): every line's
/// `from` is the endpoint rect that comes first in [`rect_order`].
/// The router's tie-breaks (the A* state order, the centering, the
/// slot sort) are **not** reversal-symmetric, so a line flipped in
/// the input would otherwise route a mirror-image route — one
/// canonical orientation per line removes that variance at the root:
/// flipping a line's direction in the input routes the same picture.
/// The orientation is a function of the endpoint rects' geometry only
/// (line id and colors are never read; a degenerate identical-geometry
/// rect pair falls back to the rect id). A line whose endpoint rect is
/// missing keeps its orientation (it is skipped anyway). The output
/// preserves the input order and the line ids.
fn canonical_orientations(squares: &[Rectangle], lines: &[Line]) -> Vec<Line> {
    lines
        .iter()
        .map(|l| {
            let ra = squares.iter().find(|r| r.id == l.from);
            let rb = squares.iter().find(|r| r.id == l.to);
            match (ra, rb) {
                (Some(a), Some(b)) if rect_order(b, a) == std::cmp::Ordering::Less => Line {
                    id: l.id,
                    from: l.to,
                    to: l.from,
                    color: l.color,
                },
                _ => *l,
            }
        })
        .collect()
}

pub(crate) fn route_all(squares: &[Rectangle], lines: &[Line]) -> Vec<RoutedLine> {
    // Quantize to the file format's grid precision first (see
    // [`quantize_squares`]): the display routes the scene the save file
    // describes, and a drag's sub-precision f32 accumulation can never
    // flip the routing into another basin. The loaded scenes are fixed
    // points of the quantization, so the reloaded picture is identical.
    let squares = quantize_squares(squares);
    let squares = squares.as_slice();
    // Rule 10: the canonical orientations — the routing below never
    // sees the input's line directions (see [`canonical_orientations`]).
    // The output keeps the canonical orientation: a routed path's first
    // point is the canonical `from` port (the picture — the drawn
    // segments — is the same route whichever end the input named `from`).
    let lines = canonical_orientations(squares, lines);
    let lines = lines.as_slice();
    // Locality: the lines split into their line-connected components —
    // the rects a chain of lines links ([`line_components`]) — and each
    // component runs the whole pipeline below **alone**
    // ([`route_component`]): its own passes, convergence rounds, repair
    // budget and acceptance. The components share nothing but the
    // obstacle set — every rectangle of the scene binds its clearance
    // zone for every route (rules 1 and 2), and each component routes
    // against the **final routes of the components routed before it**
    // (frozen line obstacles — the crossing-line detour semantics, the
    // shortest connection first): a component's result is exactly the
    // one routing it alone against those obstacles would give. Deleting
    // or moving a far-away component therefore never changes a
    // component's routes (the squares.svg red cluster influenced the
    // blue one through the shared repair budget and the all-lines
    // candidate boards — that dependency is gone by construction).
    let mut out: Vec<Option<RoutedLine>> = vec![None; lines.len()];
    // The previous components' final routes — the frozen line obstacles
    // of the components routed after them (an unroutable line has no
    // path and stays no obstacle — rule 11).
    let mut frozen: Vec<(u32, Vec<egui::Pos2>)> = Vec::new();
    for comp in line_components(squares, lines) {
        let comp_lines: Vec<Line> = comp.iter().map(|&i| lines[i]).collect();
        let routed = route_component(squares, &comp_lines, &frozen);
        // `route_component` returns its lines in input order — the
        // scatter back to the global input order is positional.
        for (pos, &gi) in comp.iter().enumerate() {
            out[gi] = Some(routed[pos].clone());
        }
        for r in &routed {
            if let Some(path) = &r.path {
                frozen.push((r.id, path.clone()));
            }
        }
    }
    out.into_iter()
        .map(|r| r.expect("every line is routed by its component"))
        .collect()
}

/// The line-connected components of the scene: the rects a chain of
/// lines links, with every line attached to the component of its
/// (existing) endpoint rects. Returns the line **indices** (into the
/// input `lines`) per component, ascending within a component, the
/// components ordered by their **routing key** — the same geometry-first
/// discriminator the line order of [`route_pass`] uses, read per
/// component: the smallest center-to-center distance of the component's
/// lines first (the component holding the globally shortest connection
/// routes first — the frozen-obstacle order mirrors the global
/// shortest-first semantics), then the component's geometry-first line
/// key, then the line id (the last resort among true twins, rule 10). A
/// line with one missing endpoint rect joins the existing one's
/// component; a line whose endpoint rects are **both** missing forms a
/// singleton component (it routes unroutable wherever it sits — the
/// component carries no rect at all, and its distance key is maximal,
/// so it routes last). Every input line lands in exactly one component.
fn line_components(squares: &[Rectangle], lines: &[Line]) -> Vec<Vec<usize>> {
    // Union-find over the rects the lines touch: a line links its
    // endpoint rects. The line ids and the colors never enter (rule 10).
    let mut parent: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    for l in lines {
        for id in [l.from, l.to] {
            if squares.iter().any(|r| r.id == id) {
                parent.entry(id).or_insert(id);
            }
        }
    }
    fn find(parent: &mut std::collections::HashMap<u32, u32>, id: u32) -> u32 {
        let mut root = id;
        while parent[&root] != root {
            root = parent[&root];
        }
        let mut cur = id;
        while cur != root {
            let next = parent[&cur];
            parent.insert(cur, root);
            cur = next;
        }
        root
    }
    for l in lines {
        let (fa, fb) = (
            squares.iter().any(|r| r.id == l.from),
            squares.iter().any(|r| r.id == l.to),
        );
        if fa && fb {
            let (ra, rb) = (find(&mut parent, l.from), find(&mut parent, l.to));
            if ra != rb {
                // The smaller id becomes the root — deterministic.
                let (lo, hi) = if ra < rb { (ra, rb) } else { (rb, ra) };
                parent.insert(hi, lo);
            }
        }
    }
    // The components: the line indices per rect root, plus one singleton
    // per line whose endpoint rects are both missing.
    let mut comps: std::collections::HashMap<u32, Vec<usize>> = std::collections::HashMap::new();
    let mut singletons: Vec<Vec<usize>> = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let (fa, fb) = (
            squares.iter().any(|r| r.id == l.from),
            squares.iter().any(|r| r.id == l.to),
        );
        match (fa, fb) {
            (true, _) => comps.entry(find(&mut parent, l.from)).or_default().push(i),
            (false, true) => comps.entry(find(&mut parent, l.to)).or_default().push(i),
            (false, false) => singletons.push(vec![i]),
        }
    }
    let mut list: Vec<Vec<usize>> = comps.into_values().collect();
    list.extend(singletons);
    // The routing key per component (see the doc): the smallest
    // center-to-center distance of the component's lines (a line with a
    // missing endpoint rect contributes the maximal distance), then the
    // component's geometry-first line key, then the smallest line id.
    let center_of = |id: u32| squares.iter().find(|r| r.id == id).map(|r| r.center);
    let dist_sq_of = |l: &Line| match (center_of(l.from), center_of(l.to)) {
        (Some(p), Some(q)) => (p.x - q.x).powi(2) + (p.y - q.y).powi(2),
        _ => f32::MAX,
    };
    let rect_key = |id: u32| -> RectKey {
        squares
            .iter()
            .find(|r| r.id == id)
            .map_or((f32::MAX, f32::MAX, f32::MAX, f32::MAX), rect_geom_key)
    };
    let line_gk = |l: &Line| (rect_key(l.from), rect_key(l.to));
    let key_of = |comp: &Vec<usize>| -> (f32, (RectKey, RectKey), u32) {
        let ls: Vec<&Line> = comp.iter().map(|&i| &lines[i]).collect();
        let min_dist = ls.iter().map(|l| dist_sq_of(l)).fold(f32::MAX, f32::min);
        let min_gk = ls
            .iter()
            .map(|l| line_gk(l))
            .min_by(|a, b| line_key_cmp(a, b))
            .unwrap_or(((f32::MAX, f32::MAX, f32::MAX, f32::MAX), (f32::MAX, f32::MAX, f32::MAX, f32::MAX)));
        let min_id = ls.iter().map(|l| l.id).min().unwrap_or(u32::MAX);
        (min_dist, min_gk, min_id)
    };
    list.sort_by(|a, b| {
        let (ka, kb) = (key_of(a), key_of(b));
        ka.0
            .total_cmp(&kb.0)
            .then(line_key_cmp(&ka.1, &kb.1))
            .then(ka.2.cmp(&kb.2))
    });
    list
}

/// The routing pipeline for one line-connected component (the body of
/// [`route_all`] below the component split): the passes, the convergence
/// rounds, the repair and the acceptance run over the component's lines
/// alone — with **every** rectangle of the scene and the `frozen` routes
/// (the final routes of the components routed before this one) in the
/// obstacle set, so the other components' rects keep binding their
/// clearance zones and their routes keep detouring each other without
/// sharing any search state (the repair budget, the candidate boards and
/// the acceptance are component-local). Returns the results **in the
/// input order** of `lines`.
fn route_component(
    squares: &[Rectangle],
    lines: &[Line],
    frozen: &[(u32, Vec<egui::Pos2>)],
) -> Vec<RoutedLine> {
    let mut layout = PortLayout::new(squares, lines);
    // The best result seen across all passes and convergence rounds —
    // the rank of [`consider`] (deterministic: the first candidate of
    // a rank wins its ties).
    let mut best: Option<RouteBest> = None;
    // The best fully-routed result seen — the first repair pass's base:
    // its edge choices cover **every** line (a complete assignment to
    // re-pin from), even when `best` is a canonical result that dashed
    // some.
    let mut routed_best: Option<RouteBest> = None;
    // The choice vectors seen so far — the cycle detection below.
    let mut seen: Vec<Vec<(u32, usize, usize)>> = Vec::new();
    // The last pass's choices — the convergence-rounds epilogue (after
    // the loop) pins from them when the loop ended without cycling.
    let mut last_choices: Vec<PortChoice> = Vec::new();
    // Whether the convergence rounds ran (the cycle branch) — the
    // epilogue below only fires when they did not.
    let mut rounds_ran = false;
    // Whether any convergence round knocked a line out (banned its tried
    // edge pairs) — the dynamics hit a wall. The repair's deeper search
    // fires on this struggle (or an imperfect best), not on a clean
    // canonical settle (the work budget pins that).
    let mut banned_any = false;
    for pass in 0..MAX_ROUTING_PASSES {
        let (routed, choices) = route_pass(&layout, squares, lines, None, &[], &[], frozen);
        // The dashed-line retry: a pass whose greedy order walls a line
        // in (every combo sealed by the lines routed before it) dashes
        // it — re-run the pass with the dashed lines routed **first**,
        // before the walls exist, and cascade: each retry's own dashed
        // lines join the promoted front (bounded by the line count, the
        // promoted set only grows). The result with the fewest dashed
        // lines stands; ties keep the earlier pass (the geometry, not an
        // input, picked the promoted lines — rule 10).
        let (routed, choices) = {
            let dashed_of = |rs: &[RoutedLine]| -> Vec<u32> {
                rs.iter()
                    .filter(|r| r.path.is_none())
                    .map(|r| r.id)
                    .collect()
            };
            let (mut best_routed, mut best_choices) = (routed, choices);
            let mut best_dashed = dashed_of(&best_routed).len();
            let mut last_routed = best_routed.clone();
            let mut promote: Vec<u32> = Vec::new();
            for _ in 0..lines.len() {
                let dashed = dashed_of(&last_routed);
                if dashed.is_empty() || best_dashed == 0 {
                    break;
                }
                for id in dashed {
                    if !promote.contains(&id) {
                        promote.push(id);
                    }
                }
                let (retry, retry_choices) =
                    route_pass(&layout, squares, lines, None, &[], &promote, frozen);
                let retry_dashed = dashed_of(&retry).len();
                if retry_dashed < best_dashed {
                    best_routed = retry.clone();
                    best_choices = retry_choices;
                    best_dashed = retry_dashed;
                }
                last_routed = retry;
            }
            (best_routed, best_choices)
        };
        let canonical = rule12_holds(&layout, squares, lines, &choices);
        consider(&mut best, &mut routed_best, &routed, &choices, canonical, squares);
        last_choices = choices.clone();
        if pass + 1 == MAX_ROUTING_PASSES {
            // The cap stopped the iteration: the last pass may carry
            // non-canonical ports — the epilogue below still gives the
            // convergence rounds their chance.
            break;
        }
        let key: Vec<(u32, usize, usize)> = choices
            .iter()
            .map(|c| (c.line_id, c.from_edge, c.to_edge))
            .collect();
        if seen.contains(&key) {
            // The re-spacing iteration cycles (no fixed point): break
            // it in rounds — see [`convergence_rounds`].
            banned_any |= convergence_rounds(
                &mut layout,
                squares,
                lines,
                choices,
                &mut best,
                &mut routed_best,
                frozen,
            );
            rounds_ran = true;
            break;
        }
        seen.push(key);
        // Rule 12: re-space the unevenly spaced edges (if any) and
        // re-route — until a pass changes nothing.
        if !respread_uneven_edges(&mut layout, squares, lines, &choices) {
            break;
        }
    }
    // The convergence-rounds epilogue: the pass loop can end without
    // ever repeating a choice vector — the free dynamics **wander**
    // (or settle on a stable non-canonical fixed point) — so the cycle
    // detector never fires and the rounds never run, even though the
    // pinned dynamics may surface the canonical arrangement the
    // acceptance ranks above any non-canonical one (the jittered
    // squares.svg scene). When the best is not canonical and the rounds
    // did not run (the cycle branch above), they get their chance here,
    // pinned from the last pass's choices.
    if !rounds_ran && !best.as_ref().is_some_and(|b| b.canonical) {
        banned_any |= convergence_rounds(
            &mut layout,
            squares,
            lines,
            last_choices,
            &mut best,
            &mut routed_best,
            frozen,
        );
    }
    // The repair: the passes and the rounds route greedily, so a best can
    // stand that a fully-routed canonical arrangement exists which needs
    // **non-greedy** edge choices to reach. The bounded repair of
    // [`repair_pass`] re-pins the group-mates of the over-subscribed edges
    // of the best **fully-routed** candidate (its choices cover every line)
    // and hands its fully-routed canonical candidates to the same
    // acceptance.
    //
    // When it fires:
    // 1. The best is **imperfect** (non-canonical, or dashing a line) — the
    //    original case: the greedy pipeline could not reach a fully-routed
    //    canonical arrangement, and the repair's first such candidate ranks
    //    above any imperfect best (the repair settles on the
    //    closest-to-greedy one, as before).
    // 2. The best is canonical, but a convergence round **knocked a line
    //    out** (`banned_any` — the pinned/free dynamics hit a wall: a
    //    line's canonical port was sealed, it came back unroutable, and
    //    its tried edges were banned). That struggle is exactly what hides
    //    a **shorter** canonical arrangement behind a non-greedy re-pinning
    //    (the squares.svg scene: line 8's left-side wall-loop stands only
    //    because line 1 grabbed the contested corner first — no pass or
    //    round re-pins the pair, the repair does, and line 8 escapes to a
    //    short right-side route). The repair keeps trying re-pinnings
    //    until the accepted best is dep-free (the acceptance ranks
    //    canonical results by departures, then length).
    // 3. The best carries a **rule-15 departure** (`splits > 0` — the
    //    dep-aware trigger): the keeping-first dynamics settled on a
    //    picture where some coupled bend pair left its bundle, even
    //    though a fully-routed canonical **dep-free** arrangement may sit
    //    behind a non-greedy re-pinning the greedy passes never reach (the
    //    dep families: the clean-settle rule below used to block exactly
    //    this search). The repair explores while any departure remains and
    //    stops at the first dep-free best (or the budget's end). Its pair
    //    set covers the departing lines themselves, not just the
    //    endpoint-sharing groups — a departure couples lines that may
    //    share **no** (rectangle, edge) in the base (the saved scene's
    //    twins 1/8 couple on rect 3's bends while standing on different
    //    edges of it), and re-pinning only shared groups could never
    //    re-pin them away.
    //
    // A canonical best the dynamics settled on **cleanly** — no round ever
    // knocked a line out (`banned_any == false`, whether the free
    // respread reached a fixed point or cycled without excluding anyone) —
    // **and** carrying no departure gets no repair: the greedy search
    // succeeded, and the deeper search is reserved for the scenes that
    // signal they struggled (an imperfect best, a knocked-out line, or a
    // departure left standing). That keeps the clean-settle work cost down
    // — the work budget (`the_user_scene_routes_within_the_work_budget`)
    // pins it, so the deeper search must not run on a dep-free clean
    // settle (the user's saved-file scene settles that way: no repair, no
    // extra work).
    //
    // The base: the best fully-routed candidate's choices — cloned so the
    // borrow of `routed_best` ends before the repair takes it mutably (the
    // repair's candidates feed the same acceptance).
    let needs_repair = best
        .as_ref()
        .is_some_and(|b| b.unroutable > 0 || !b.canonical || b.splits > 0)
        || banned_any;
    if needs_repair {
        let base = routed_best.as_ref().map(|rb| rb.choices.clone());
        if let Some(base) = base {
            repair_pass(squares, lines, &base, &mut best, &mut routed_best, frozen, false);
        }
        // The dep-standing second pass: the departing pairs are read off
        // the accepted best's **picture**, but the first pass re-pins from
        // the length-ranked base — which can be a **different**
        // configuration, and re-pinning the departing pair from it may
        // reach no dep-free candidate at all (the (−17,−8) sweep scene:
        // from the base the dep pair (1,5) has no dep-free candidate among
        // all 255, while from the dep picture's own choices the same pair
        // reaches one at candidate 5 — the base's line-4 choice walls off
        // every dep-free arrangement). When a departure stands after the
        // first pass and the best is fully routed, the repair re-runs from
        // the dep picture's **own** choices — the configuration the dep
        // lives in — with the same bounded mechanism and its **own**
        // budget ([`REPAIR_BUDGET_DEP_PASS`]: the full re-pinning space
        // of one departing pair — C's dep-free re-pinning sits past rank
        // 64, the slice a shared budget leaves; only the scenes whose
        // departure stands after the first pass pay it, the clean settle
        // and the first-pass dep-free successes pay nothing). It runs
        // **dep-pairs only** ([`repair_pass`] with `dep_only`): the
        // second pass exists to remove the standing departure, and the
        // departing pairs are its direct lever — sharing the budget with
        // the endpoint-sharing pairs starves them (their slices shrink
        // to ~budget/(P+1) ≈ 7 each). Alone, the departing pairs divide
        // the whole dep-pass budget.
        let dep_base = best
            .as_ref()
            .filter(|b| b.unroutable == 0 && b.splits > 0)
            .map(|b| b.choices.clone());
        if let Some(base) = dep_base {
            repair_pass(squares, lines, &base, &mut best, &mut routed_best, frozen, true);
        }
    }
    best.map(|b| b.routes).expect("the pass loop ran at least once")
}

/// The convergence rounds: canonicalise the current groups and re-route
/// pinned to them. A pinned line whose canonical port is blocked comes
/// back unroutable and shrinks its group, so the rounds repeat (each
/// one re-spaces the shrunken groups and routes the dropped lines
/// free), bounded and deterministic. Every round's output is a candidate
/// for the best rank — a round that dashes lines never displaces a
/// fully-routed one. The rounds stop at the first canonical output
/// (rule 12 achieved); the repair epilogue of [`route_all`] still tries
/// to remove the dashed lines from the best result.
///
/// [`route_all`] runs them from two places: the pass loop's cycle
/// detection (the free dynamics repeat a choice vector — no fixed
/// point) and the epilogue after the loop (the free dynamics **wander**
/// without repeating, or settle on a non-canonical fixed point, and the
/// best is not canonical — the rounds get their chance anyway).
fn convergence_rounds(
    layout: &mut PortLayout,
    squares: &[Rectangle],
    lines: &[Line],
    pinned_choices: Vec<PortChoice>,
    best: &mut Option<RouteBest>,
    routed_best: &mut Option<RouteBest>,
    frozen: &[(u32, Vec<egui::Pos2>)],
) -> bool {
    let mut pinned_choices = pinned_choices;
    // The (line, rectangle, edge) triples a knocked-out line may not
    // exit from any more: the canonical placement of the pair it tried
    // is what knocked it out, so the free rounds send it somewhere
    // else instead of letting it re-join the same contested edge and
    // undo the exclusion. The triples are scoped to the knocked-out
    // line — the contested edges stay open to the other lines.
    let mut banned: Vec<(u32, u32, usize)> = Vec::new();
    for round in 0..CONVERGENCE_ROUNDS {
        respread_uneven_edges(layout, squares, lines, &pinned_choices);
        // Alternate pinned and free rounds: the pinned round holds the
        // groups on their canonical ports; a free round lets the lines
        // a pinned round knocked out (their canonical port was blocked)
        // re-join on the re-spaced board — the free round's re-spacing
        // then canonicalises the re-joined groups for the next pinned
        // round.
        let pins = (round % 2 == 0).then_some(pinned_choices.as_slice());
        let (routed, rchoices) = route_pass(layout, squares, lines, pins, &banned, &[], frozen);
        let canonical = rule12_holds(layout, squares, lines, &rchoices);
        consider(best, routed_best, &routed, &rchoices, canonical, squares);
        if canonical {
            // Rule 12 achieved: this round's output holds the canonical
            // spacing — stop the rounds (a later round would only re-run
            // the same dynamics). The repair epilogue still tries to
            // surface a fully-routed arrangement when this result dashes
            // lines.
            break;
        }
        if pins.is_some() {
            // Ban the knocked-out lines' tried edge pairs — for those
            // lines only.
            for c in &pinned_choices {
                if rchoices.iter().any(|r| r.line_id == c.line_id) {
                    continue;
                }
                if let Some(l) = lines.iter().find(|l| l.id == c.line_id) {
                    banned.push((c.line_id, l.from, c.from_edge));
                    banned.push((c.line_id, l.to, c.to_edge));
                }
            }
        }
        pinned_choices = rchoices;
    }
    // Whether any round knocked a line out (banned its tried edge pairs):
    // the pinned/free dynamics hit a wall — a line's canonical port was
    // sealed, so it came back unroutable and was excluded. That struggle
    // is the signal [`route_component`] uses to decide whether the bounded
    // repair runs its deeper search.
    !banned.is_empty()
}

/// The best routing result seen across the passes, the convergence
/// rounds and the repair of [`route_all`], with its rank key: rule-12
/// canonical spacing first, then — among canonical results — the
/// dashed-line count and the rule-15 departure count ascending; among
/// the rest the total path length ascending decides (see [`consider`]).
struct RouteBest {
    /// The number of dashed (unroutable) lines.
    unroutable: u32,
    /// Whether the result's port spacing holds rule 12.
    canonical: bool,
    /// The result's rule-15 departure count ([`rule15_departures_of`]) —
    /// the coupled bend pairs whose after-distance left their bundle's
    /// widest spacing (outcome 2). The rank's third key (among canonical
    /// results) and the repair's dep-aware trigger read it.
    splits: usize,
    /// The total path length of the routed lines.
    length: f32,
    /// The routed results (in the input order of the lines).
    routes: Vec<RoutedLine>,
    /// The routable lines' chosen port edges (the repair's base
    /// assignment — complete when `unroutable == 0`).
    choices: Vec<PortChoice>,
}

/// Take `routed` (with its `choices`) as a candidate for `best` (and,
/// when fully routed, for `routed_best`): it replaces the current best
/// only on a **strict** improvement of the rank — so the first candidate
/// of a rank wins its ties and the whole selection is deterministic.
/// The rank, in order:
/// 1. **Rule 12's canonical spacing comes first** — a canonical result
///    is never displaced by a non-canonical one, however many lines the
///    non-canonical one routes: the dashed fallback is the last resort,
///    but so is uneven port spacing (the contested-bundle scenes dash
///    lines rather than accept uneven ports).
/// 2. **Among canonical results, the dashed-line count** — fewer
///    unroutable lines wins even against a shorter route (the
///    squares.svg fixture: the fully-routed canonical arrangement beats
///    a shorter canonical one that dashes a line).
/// 3. **Among canonical results of equal dashed count, the rule-15
///    departure count** — fewer departures wins even against a shorter
///    route (the keeping-first router's picture: a bundle-keeping route
///    that is longer or bend-heavier than a departing one beats it —
///    rule 15 outranks rule 7/13 at the acceptance, mirroring the
///    within-line keeping-first phases of [`route_line`]). The key sits
///    behind the canonical ones (a non-canonical result's departures
///    never rank — it is already the last resort) and is read on the
///    true count ([`rule15_departures_of`]), which the dep-aware repair
///    trigger of [`route_component`] uses even for a non-canonical best.
/// 4. **Among the rest, the total length** — the deterministic last
///    resort (within the [`EPS`] tie band).
///
/// `routed_best` takes the fully-routed candidates ranked by length
/// alone — the first repair pass's base: its edge choices cover **every**
/// line (a complete assignment to re-pin from), even when `best` is a
/// canonical result that dashed some of them. Ranking `routed_best` by
/// length alone is deliberate: it is a working configuration, not an
/// output picture — its departures are none of its business (the
/// candidates it seeds are re-ranked by the acceptance above). When a
/// departure **stands** after that pass and the best is fully routed,
/// [`route_component`] re-runs the repair from the best's **own**
/// choices — the dep picture's configuration (see the second pass there:
/// the length-ranked base can wall off every dep-free re-pinning).
fn consider(
    best: &mut Option<RouteBest>,
    routed_best: &mut Option<RouteBest>,
    routed: &[RoutedLine],
    choices: &[PortChoice],
    canonical: bool,
    squares: &[Rectangle],
) -> bool {
    let unroutable = routed.iter().filter(|r| r.path.is_none()).count() as u32;
    let length: f32 = routed
        .iter()
        .filter_map(|r| r.path.as_ref())
        .map(|p| path_length(p))
        .sum();
    let splits = rule15_departures_of(routed, squares);
    let rank = (
        u8::from(!canonical),
        if canonical { unroutable } else { 0 },
        if canonical { splits } else { 0 },
    );
    let better = match best.as_ref() {
        None => true,
        Some(b) => {
            let brank = (
                u8::from(!b.canonical),
                if b.canonical { b.unroutable } else { 0 },
                if b.canonical { b.splits } else { 0 },
            );
            rank < brank || (rank == brank && length < b.length - EPS)
        }
    };
    if better {
        *best = Some(RouteBest {
            unroutable,
            canonical,
            splits,
            length,
            routes: routed.to_vec(),
            choices: choices.to_vec(),
        });
    }
    if unroutable == 0 {
        let better_routed = match routed_best.as_ref() {
            None => true,
            Some(rb) => length < rb.length - EPS,
        };
        if better_routed {
            *routed_best = Some(RouteBest {
                unroutable,
                canonical,
                splits,
                length,
                routes: routed.to_vec(),
                choices: choices.to_vec(),
            });
        }
    }
    // Whether the candidate replaced `best` — the repair's stop signal
    // (with the dep-aware extension: a candidate that improves the best
    // to a **dep-free** picture ends the search; one that leaves
    // departures standing — or does not improve at all — leaves the
    // repair to keep trying within the budget).
    better
}

/// The bounded deterministic repair of [`route_all`]: the greedy passes
/// and the convergence rounds route each line through its cheapest edge
/// pair, so an imperfect best can stand even when a fully-routed
/// canonical arrangement exists that needs **non-greedy** edge choices
/// (the squares.svg scene: the two lines leaving rect 1's right edge
/// must move to its top edge — or the re-spaced contested groups' rule
/// 15 spacing knocks a line out, and the ban-and-free rounds cannot
/// undo the greedy choice). The repair re-pins **pairs of lines** in the
/// base configuration (the best fully-routed candidate's choices —
/// complete: they cover every line; [`route_component`] may run the
/// repair a second time from the accepted best's **own** choices when a
/// departure stands after the first pass — the dep picture's
/// configuration, see there) — first the pairs **sharing a
/// (rectangle, edge) group** (a shared edge is what over-subscribes the
/// group, so its lines are the ones whose re-pinning can free it), then
/// the pairs **carrying a rule-15 departure** in the accepted best (a
/// departure couples lines that may share no edge in the base — the
/// endpoint enumeration alone cannot re-pin them away) — to every
/// alternative edge pair, and re-routes each candidate pinned to its own
/// edges on a freshly re-spaced board. The first candidate that routes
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
fn repair_pass(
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
    // second pass of [`route_component`] runs with `dep_only` — the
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
            .map_or((f32::MAX, f32::MAX, f32::MAX, f32::MAX), rect_geom_key)
    };
    let line_gk = |l: &Line| (rect_gk(l.from), rect_gk(l.to));
    let mut pairs: Vec<(u32, u32, u32, (RectKey, RectKey), (RectKey, RectKey))> = Vec::new();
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
                    // The pair's geometry key, sorted within the pair — the
                    // (ia, ib) id order can flip under a relabeling, the
                    // sorted key cannot (equal keys: either order reads the
                    // same):
                    let (ka, kb) = (line_gk(la), line_gk(lb));
                    let (g1, g2) = if line_key_cmp(&ka, &kb) == std::cmp::Ordering::Less {
                        (ka, kb)
                    } else {
                        (kb, ka)
                    };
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
        let (ka, kb) = (line_gk(la), line_gk(lb));
        let (g1, g2) = if line_key_cmp(&ka, &kb) == std::cmp::Ordering::Less {
            (ka, kb)
        } else {
            (kb, ka)
        };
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
        let mut keyed: Vec<(f32, usize, usize)> = Vec::with_capacity(16);
        let facing = squares
            .iter()
            .find(|s| s.id == line.from)
            .zip(squares.iter().find(|s| s.id == line.to))
            .map(|(f, t)| facing_pair(f, t));
        match init_layout.ports_of(line.id) {
            Some(ports) => {
                for (ci, (ae, be)) in (0..4_usize)
                    .flat_map(|ae| (0..4).map(move |be| (ae, be)))
                    .enumerate()
                {
                    let lb = l1(ports.from[ae].tip, ports.to[be].tip) + 2.0 * STUB;
                    let facing_rank = usize::from(facing.is_none_or(|f| (ae, be) != f));
                    keyed.push((lb, facing_rank, ci));
                }
            }
            None => keyed.extend((0..16).map(|ci| (f32::MAX, 1usize, ci))),
        }
        keyed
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
        for pa in 0..16usize {
            for pb in 0..16usize {
                if pa / 4 == ba.from_edge
                    && pa % 4 == ba.to_edge
                    && pb / 4 == bb.from_edge
                    && pb % 4 == bb.to_edge
                {
                    continue; // the base configuration itself
                }
                cands.push((
                    keys_a[pa].0 + keys_b[pb].0,
                    keys_a[pa].1 + keys_b[pb].1,
                    pa,
                    pb,
                ));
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
            let (routed, rchoices) =
                route_pass(&layout, squares, lines, Some(&assignment), &[], &[], frozen);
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

/// One full routing pass over the document with the given port layout
/// and optional edge pins: the lines routed shortest-direct-distance
/// first, each against the rectangles and the already-routed lines as
/// obstacles. `frozen` seeds the obstacle set with the final routes of
/// the line-disconnected components routed before this pass's component
/// in [`route_all`] — they bind their clearance like routed lines (the
/// detour semantics) without being re-routed here. With `pins` (the
/// cycle-breaking pass of [`route_all`]),
/// every pinned line must connect through the given edge pair — the
/// rule-12 canonical ports the pin names — or it comes back unroutable.
/// `banned` lists the (line, rectangle, edge) triples no exit may use
/// (the convergence step's per-line exclusion of the knocked-out
/// lines' tried edges — a triple forbids **that line** from exiting
/// through the rectangle's edge, the edge stays open to the others).
/// Returns the results **in the input order** of `lines`, plus one
/// [`PortChoice`] per routable line (the port edges the route landed
/// on).
fn route_pass(
    layout: &PortLayout,
    squares: &[Rectangle],
    lines: &[Line],
    pins: Option<&[PortChoice]>,
    banned: &[(u32, u32, usize)],
    promote: &[u32],
    frozen: &[(u32, Vec<egui::Pos2>)],
) -> (Vec<RoutedLine>, Vec<PortChoice>) {
    #[cfg(test)]
    stats::note_pass();
    let mut by_id: Vec<&Rectangle> = squares.iter().collect();
    by_id.sort_by_key(|r| r.id);
    // The routing order: shortest center-to-center distance first, then
    // the lines' endpoint-rect geometry (the pure-geometry discriminator
    // — a relabeling of the line ids ties only true twins, rule 10),
    // then the line id (the deterministic priority the user confirmed).
    // The `promote` ids route **first** (before every other line, in the
    // same order among themselves): the retry of a pass that dashed
    // lines sends its knocked-out lines to the front, so they route
    // before the other lines wall them in (the geometry, not an input,
    // decides which lines those are — rule 10).
    let dist_sq = |l: &Line| match (find_center(&by_id, l.from), find_center(&by_id, l.to)) {
        (Some(p), Some(q)) => (p.x - q.x).powi(2) + (p.y - q.y).powi(2),
        _ => f32::MAX,
    };
    let rect_key = |id: u32| -> RectKey {
        by_id
            .binary_search_by(|r| r.id.cmp(&id))
            .map(|i| rect_geom_key(by_id[i]))
            .unwrap_or((f32::MAX, f32::MAX, f32::MAX, f32::MAX))
    };
    let mut order: Vec<&Line> = lines
        .iter()
        .filter(|l| layout.ports_of(l.id).is_some())
        .collect();
    order.sort_by(|a, b| {
        usize::from(!promote.contains(&a.id))
            .cmp(&usize::from(!promote.contains(&b.id)))
            .then(
                dist_sq(a)
                    .total_cmp(&dist_sq(b))
                    .then(key_cmp(&rect_key(a.from), &rect_key(b.from)))
                    .then(key_cmp(&rect_key(a.to), &rect_key(b.to)))
                    .then(a.id.cmp(&b.id)),
            )
    });
    // The frozen routes (the final routes of the components routed
    // before this one in [`route_all`]) seed the obstacle set: they bind
    // their clearance like any routed line (the crossing-line detours),
    // without being re-routed here. Their bends never join the rule-15
    // table — a bundle is a pair of lines sharing a (rectangle, edge),
    // and the frozen routes share no rectangle with this component's
    // lines (the components are line-disconnected), so no bundle pairs
    // with them exist.
    let mut routed_obs: Vec<(u32, Vec<egui::Pos2>)> = frozen.to_vec();
    // The rule-15 bend table: every routed line's bends, appended as the
    // lines route (the table the A* bend checks read).
    let mut rule15_table: Vec<Rule15Bend> = Vec::new();
    let mut results: Vec<RoutedLine> = Vec::with_capacity(order.len());
    let mut choices: Vec<PortChoice> = Vec::new();
    for line in order {
        // Safety: filtered by `ports_of` above.
        let ports = layout.ports_of(line.id).expect("filtered above");
        let obs = Obstacles::new(squares, &routed_obs, &rule15_table, frozen.len());
        // The cycle-breaking pin: the edge pair the line must connect
        // through (None in the ordinary passes).
        let pin = pins.and_then(|ps| {
            ps.iter()
                .find(|c| c.line_id == line.id)
                .map(|c| (c.from_edge, c.to_edge))
        });
        let routed = route_line(line, ports, &obs, pin, banned);
        if let Some((path, from_edge, to_edge)) = routed {
            choices.push(PortChoice {
                line_id: line.id,
                from_edge,
                to_edge,
            });
            rule15_table.extend(rule15_bends_of(&path, squares));
            routed_obs.push((line.id, path.clone()));
            results.push(RoutedLine {
                id: line.id,
                path: Some(path),
            });
        } else {
            results.push(RoutedLine::unroutable(line.id));
        }
    }
    // Return in the input order of `lines`.
    (
        lines
            .iter()
            .map(|l| {
                results
                    .iter()
                    .find(|r| r.id == l.id)
                    .cloned()
                    .unwrap_or_else(|| RoutedLine::unroutable(l.id))
            })
            .collect(),
        choices,
    )
}

/// The connected ports of one routing pass, grouped per (rectangle,
/// edge): one entry per endpoint of every routable line — (rectangle
/// id, edge index, line id, the port's fraction along the edge) —
/// sorted by (rectangle, edge, fraction, line id), so each edge's
/// connected ports form consecutive runs ordered along the edge
/// (deterministic). The grouping input of [`respread_uneven_edges`]
/// and [`rule12_holds`].
fn port_group_entries(
    layout: &PortLayout,
    squares: &[Rectangle],
    lines: &[Line],
    choices: &[PortChoice],
) -> Vec<(u32, usize, u32, f32)> {
    let mut rects: Vec<&Rectangle> = squares.iter().collect();
    rects.sort_by_key(|r| r.id);
    let mut entries: Vec<(u32, usize, u32, f32)> = Vec::new();
    for choice in choices {
        let Some(line) = lines.iter().find(|l| l.id == choice.line_id) else {
            continue;
        };
        let Some(ports) = layout.ports_of(choice.line_id) else {
            continue;
        };
        for (rect_id, is_from) in [(line.from, true), (line.to, false)] {
            let Some(rect) = rects.iter().find(|r| r.id == rect_id) else {
                continue;
            };
            let edge = if is_from {
                choice.from_edge
            } else {
                choice.to_edge
            };
            let point = if is_from {
                ports.from[edge].point
            } else {
                ports.to[edge].point
            };
            entries.push((
                rect_id,
                edge,
                choice.line_id,
                fraction_along(rect, edge, point),
            ));
        }
    }
    entries.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(a.1.cmp(&b.1))
            .then(a.3.total_cmp(&b.3))
            .then(a.2.cmp(&b.2))
    });
    entries
}

/// Does the pass's port spacing hold rule 12 — does every (rectangle,
/// edge) group of connected ports sit on the canonical `(rank + 1) /
/// (n + 1)` fractions (within [`EPS`]; a lone connected line at the
/// edge midpoint)? The check the [`route_all`] loop applies to each
/// pass's output (same grouping as [`respread_uneven_edges`], so a
/// `false` here is exactly what the next re-spacing would move).
fn rule12_holds(
    layout: &PortLayout,
    squares: &[Rectangle],
    lines: &[Line],
    choices: &[PortChoice],
) -> bool {
    let entries = port_group_entries(layout, squares, lines, choices);
    let mut i = 0;
    while i < entries.len() {
        let mut j = i + 1;
        while j < entries.len() && (entries[j].0, entries[j].1) == (entries[i].0, entries[i].1) {
            j += 1;
        }
        let group = &entries[i..j];
        let n = group.len();
        let even = group
            .iter()
            .enumerate()
            .all(|(rank, entry)| (entry.3 - (rank + 1) as f32 / (n + 1) as f32).abs() < EPS);
        if !even {
            return false;
        }
        i = j;
    }
    true
}

/// The rule-12 pass: the lines **connected** to one rectangle edge must
/// be evenly spaced on it — canonically: `n` connected lines sit at the
/// `(rank + 1) / (n + 1)` fractions along the edge (equal gaps **and**
/// equal end margins — so an edge's ports always spread symmetrically,
/// and a lone connected line (n = 1) sits at the edge's midpoint).
/// [`PortLayout::new`] spaces the slots among all the lines that
/// *could* land on an edge, so an edge whose slots not every candidate
/// used comes out unevenly spaced for the lines actually connected to
/// it. This finds every group off the canonical fractions and re-spaces
/// it — the connected lines keep their order along the edge. Returns
/// `true` when at least one port moved (the caller re-routes).
fn respread_uneven_edges(
    layout: &mut PortLayout,
    squares: &[Rectangle],
    lines: &[Line],
    choices: &[PortChoice],
) -> bool {
    let mut rects: Vec<&Rectangle> = squares.iter().collect();
    rects.sort_by_key(|r| r.id);
    let entries = port_group_entries(layout, squares, lines, choices);
    // Re-space the groups off the canonical fractions (the canonical
    // even spacing, in the current order along each edge).
    let mut changed = false;
    let mut i = 0;
    while i < entries.len() {
        let (rect_id, edge, _, _) = entries[i];
        let mut j = i;
        while j < entries.len() && (entries[j].0, entries[j].1) == (rect_id, edge) {
            j += 1;
        }
        let group = &entries[i..j];
        // On the canonical fractions already? Every rank sits at
        // (rank + 1) / (n + 1) (within [`EPS`]) — a lone connected
        // line (n = 1) at the edge midpoint.
        let n = group.len();
        let even = group
            .iter()
            .enumerate()
            .all(|(rank, entry)| (entry.3 - (rank + 1) as f32 / (n + 1) as f32).abs() < EPS);
        if !even {
            let rect = *rects
                .iter()
                .find(|r| r.id == rect_id)
                .expect("the group key came from the rects");
            for (rank, entry) in group.iter().enumerate() {
                let fraction = (rank + 1) as f32 / (n + 1) as f32;
                move_port(layout, lines, rect, edge, entry.2, fraction);
                changed = true;
            }
        }
        i = j;
    }
    changed
}

/// Move one line's candidate port on edge `edge` of rectangle `rect` to
/// `fraction` along the edge (the rule-12 re-spacing): the line's port
/// on `rect`'s edge is replaced wherever the layout resolved it — both
/// the `from` and the `to` side when the endpoints are the same
/// rectangle.
fn move_port(
    layout: &mut PortLayout,
    lines: &[Line],
    rect: &Rectangle,
    edge: usize,
    line_id: u32,
    fraction: f32,
) {
    let Some(line) = lines.iter().find(|l| l.id == line_id) else {
        return;
    };
    let Some(lp) = layout.by_line.iter_mut().find(|lp| lp.line_id == line_id) else {
        return;
    };
    let port = Port::new(rect, edge, fraction);
    if line.from == rect.id {
        lp.from[edge] = port;
    }
    if line.to == rect.id {
        lp.to[edge] = port;
    }
}

/// The fraction of the point `p` along the edge `edge` of `r` (0 = the
/// edge's start corner, 1 = its end corner) — the inverse of the
/// fraction [`Port::new`] places a port at.
fn fraction_along(r: &Rectangle, edge: usize, p: egui::Pos2) -> f32 {
    let rect = r.rect();
    match edge {
        0 | 1 => (p.y - rect.min.y) / rect.height(),
        _ => (p.x - rect.min.x) / rect.width(),
    }
}

/// The center of the rectangle with `id` in the sorted `by_id`, or
/// `None` when it is missing.
fn find_center(by_id: &[&Rectangle], id: u32) -> Option<egui::Pos2> {
    by_id.iter().find(|r| r.id == id).map(|r| r.center)
}

#[cfg(test)]
#[path = "../test/routing_tests.rs"]
mod tests;

