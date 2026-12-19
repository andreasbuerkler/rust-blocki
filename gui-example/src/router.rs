//! The line router: the grid-based routing of the lines between the
//! rectangles — the [`RoutingGrid`] byte array (the routing grid lines,
//! marked unroutable where a rectangle and its keep-out spacing sit,
//! plus the per-crossing occupancy of the routed lines), the
//! connection-point layout (the even distribution along the rectangle
//! edges, with the automatic rectangle extension when an edge runs out
//! of connection points — `effective_sizes`), and the A* search that
//! routes every line with the least bends possible.
//!
//! **Where** the endpoints sit and **which** lines can connect at all
//! is decided by the [`crate::topology`] planner (the paper's
//! connection-graph formulation — the center-line exit edges, the
//! angular order around each rectangle, and the planarity decision
//! that dashes the topologically unroutable lines); this module draws
//! the routes over that assignment.
//!
//! # The routing rules
//!
//! - Lines follow the **routing grid**: the grid lines every
//!   [`GRID_STEP`] (5) SVG units, aligned to the world origin — a line
//!   only ever runs from one grid crossing to the next.
//! - Lines are connected between the edges the **topology** assigns:
//!   the edge the center-to-center segment **exits** its rectangle
//!   through ([`crate::topology`] — for equal-sized rectangles the
//!   facing edge; for elongated ones the genuinely closer edge) — the
//!   segment leaving and arriving at a rectangle is perpendicular to
//!   its edge.
//! - Lines **never cross** and **never overlap** another line: a routed
//!   line marks every grid crossing it touches as occupied
//!   ([`RoutingGrid::crossings`]), and since every segment runs between
//!   two adjacent crossings, two lines sharing a segment would share
//!   both of its crossings — crossing exclusion rules both out. The
//!   topology additionally decides **which** lines a non-crossing
//!   routing can connect at all (the connection graph's planarity —
//!   [`crate::topology`]): a topologically unroutable line is drawn
//!   dashed like the grid fallback below.
//! - Lines **keep [`CLEARANCE`] (5 units) from every rectangle**: a
//!   grid crossing inside a rectangle expanded by the clearance is
//!   unroutable, which marks the [`RoutingGrid::lines`] byte array
//!   (one byte per unit grid-line segment, set where either of its two
//!   crossings is unroutable) — the impassable area including the
//!   required spacing. The only exception is the **stub**: the short
//!   perpendicular segment from the connection point on the rectangle's
//!   edge to the first grid crossing (`CLEARANCE` away) — a line must
//!   touch its rectangle, and the first bend then sits exactly
//!   `CLEARANCE` from the edge, never closer.
//! - Lines are routed with the **least bends possible** (the A* cost is
//!   `bends × BEND_PENALTY + off-corridor distance × OFF_STEP_PENALTY +
//!   stub-guard hits × STUB_GUARD_PENALTY + steps`, so a hit on
//!   another line's **stub guard** ([`stub_guard`]: its stub
//!   crossing, or the crossing one step outboard of it) outweighs
//!   every bend, the bend count dominates, and the corridor-hugging
//!   distance comes next — the guard outweighs the
//!   corridor preference, so no route walls a neighbour's stub in to
//!   hug its corridor column — and the path length breaks the
//!   remaining ties),
//!   **perpendicular** from the rectangle edge (the stub leaves
//!   the edge at 90°), and the connection points are **equally spaced**
//!   along each edge: with several lines the gaps between the lines
//!   *and* between the lines and the edge ends are all equal grid
//!   multiples (the edge extends to make them so — see the pipeline
//!   below); a lone line lands in the middle. The order of the lines on
//!   an edge is the **boundary order** of the center lines
//!   ([`crate::topology::slot_projection`] — the coordinate along the
//!   edge at which each center-to-center segment crosses it: the
//!   rotation system's cyclic order linearized at the edge, so the
//!   stubs sit where the center lines actually exit and never twist).
//! - The line's **bends sit on its corridor line**, and the lines
//!   between one rectangle pair **stay the same distance apart along
//!   their whole paths** ([`corridor_targets`]): the corridor lines
//!   form a stack at the **connection spacing** (the distance between
//!   the connection points on the edges — the distance the lines
//!   already have in their stub sections), **centered in the gap**
//!   between the two assigned edges (a lone line on the gap's snapped
//!   middle). Which line takes which line of the stack is chosen by
//!   simulating the candidates — the assignment where every line lands
//!   on its corridor line wins. It is a strong preference in the A*
//!   too — the bend count still dominates, but among the least-bend
//!   routes the one hugging the corridor line wins, so a route only
//!   bends off it when that line is blocked or occupied by an earlier
//!   line (then hugging the corridor line as closely as the occupancy
//!   allows). A line whose two endpoints are **not** on facing edges
//!   has no corridor (it cannot ride the gap's stack) and routes with
//!   the least bends alone.
//! - **Two lines never touch the same grid crossing** (the occupancy
//!   above), and lines never touch a rectangle's corner (a corner
//!   crossing is inside its own keep-out area).
//! - When no valid route exists (another rectangle or an already-routed
//!   line blocks the stub or every path), the line falls back to the
//!   **shortest direct connection** between its two connection points —
//!   drawn dashed, not following the grid ([`fallback_points`]; the
//!   Z-shape's bends sit on the corridor line, like the solid route's).
//!
//! # The pipeline ([`route_all`])
//!
//! 1. **Topology** ([`crate::topology`]) — the per-line edge assignment
//!    (the center-line exit edges, from the *base* geometry — stable
//!    against the extension below) and the topologically dashed lines
//!    (the connection graph's planarity decision — a line no non-crossing
//!    routing can connect).
//! 2. **Effective sizes** — several lines on one edge are **equally
//!    spaced**: the `count + 1` gaps (edge → first line, line → line,
//!    …, last line → edge) are all equal and every gap a multiple of
//!    [`GRID_STEP`] (so every connection point lands on the grid) — an
//!    edge carrying `count ≥ 2` lines is therefore extended to the
//!    smallest multiple of `GRID_STEP·(count + 1)` at or above its
//!    length. A lone line keeps the middle placement, under the
//!    capacity rule: an edge of length `L` offers `L/GRID_STEP − 1`
//!    connection points (the interior grid crossings; corners are
//!    shared by two edges and stay free), and an edge that runs out
//!    extends to `GRID_STEP·(count + 1)` — `effective_sizes`. The
//!    extension grows the rectangle in one direction (right/down from
//!    the base min corner) and is recomputed from the line counts
//!    every frame, so it reverts automatically when it is not needed
//!    anymore.
//! 3. **Connection points** — the lines on one edge are ordered by the
//!    **boundary order** of their center lines (ties by the line id —
//!    [`crate::topology::slot_projection`]) and **equally spaced**: the
//!    `i`-th of `n` sits at
//!    `i·L/(n+1)` — for several lines `L` is a multiple of
//!    `GRID_STEP·(n+1)` (the equal-spacing extension above), so every
//!    gap, line-to-line and line-to-edge, is an equal grid multiple;
//!    a lone line lands in the middle (`L/2`, quantized to the grid).
//! 4. **Routing** — the lines are routed in the **routing order**
//!    ([`routing_order`] — each corridor gap's lines routed
//!    **together** in the gap's canonical order, the least-free line
//!    of a gap first (the bends of its route in the empty grid), then
//!    the topology's slot order within the gap — refined by the
//!    [slot-direction search](best_order): each gap's lines' run
//!    reversed or not, the combination routing the most lines solid
//!    wins, so no single within-gap direction rule can wall a stub
//!    in; a function of the geometry alone, so the plan is
//!    **order independent**) with A* over the
//!    [`RoutingGrid`], preferring the route whose bends sit on the
//!    line's **corridor line** ([`corridor_targets`] — the centered
//!    stack at the connection spacing inside the assigned edges' gap);
//!    each routed line marks its crossings as occupied. A topologically
//!    dashed line skips the search and takes the dashed fallback
//!    directly.
//!
//! Cost: the grid is `129 × 129` crossings (the placeable region
//! `[-240, 400]²` at [`GRID_STEP`]); one [`route_all`] is
//! `O(S² + (1 + 2^G) · L · A*)` (S = rectangles, L = lines, A* over ≤
//! 66 k states — the [ray-aware heuristic](heuristic) keeps the
//! explored tie set well below that bound; the routing order's
//! freedom pass adds one empty-grid A* per line and the slot-direction
//! search up to `2^G` simulated passes over the multi-line gaps, cut
//! short at the first all-solid plan and capped at
//! [`SLOT_DIRECTION_SEARCH_GAPS`] gaps) plus the topology's linear
//! planarity decision. It runs on every SVG build, on every line hit
//! test and on every Line-tool preview change, but it is **memoized**
//! on the exact `(squares, lines)` input (a thread-local entry for the
//! two most recent documents): the app asks far more often than the
//! document changes, so an unchanged document answers from the memo
//! instead of re-routing.

use std::cell::RefCell;
use std::collections::{BinaryHeap, HashMap};

use eframe::egui;

use crate::model::{GRID_STEP, Line, LineShape, Rectangle, WORLD_MAX, WORLD_MIN, quantize};
use crate::slotplan;
use crate::topology;
use crate::trackplan;

/// The keep-out spacing around a rectangle (SVG units): a line keeps
/// this distance from every rectangle — the routing grid line one step
/// away is the closest one a routed line may use ("5 units distance
/// from a rectangle").
pub(crate) const CLEARANCE: f32 = GRID_STEP;

/// The A* bend penalty: the cost is
/// `bends × BEND_PENALTY + off-corridor distance × OFF_STEP_PENALTY +
/// stub-guard hits × STUB_GUARD_PENALTY + steps`, so the bend count
/// strictly dominates (a path is never longer to save a bend — the
/// largest possible step count, ~66 k, is far below the penalty).

const BEND_PENALTY: i64 = 10_000_000_000;

/// The A* off-corridor penalty (the **corridor-line preference**):
/// every step onto a crossing off the line's corridor line (see
/// [`corridor_off`]) costs this much **times the crossing's distance
/// (in grid steps) from the corridor line** — far above any step
/// count and far below one bend, so among the least-bend routes the
/// one that hugs the corridor line wins, and a route that must detour
/// off it (the corridor line blocked or occupied by another line)
/// does so **as close to it as the occupancy allows** — the weight
/// grows with the distance, so a detour far from the corridor line
/// (a riser hugging the far rectangle instead of joining the stack
/// of the lines it routes between) never ties with one beside it.
const OFF_STEP_PENALTY: i64 = 100_000;

/// The number of grid crossings per axis: the placeable region
/// `[WORLD_MIN, WORLD_MAX]²` (640 units) at [`GRID_STEP`], inclusive.
const NODES: usize = ((WORLD_MAX - WORLD_MIN) / GRID_STEP) as usize + 1;

/// The A* **stub-guard** charge for a **grazing** step (see
/// [`stub_guard`]): stepping onto the crossing one step outboard of
/// another line's stub costs this much **times the crossing's guard
/// weight** (1) — grazing costs the neighbour a bend or a longer
/// approach, a soft preference that ranks among the bend-equal
/// routes (the reported squares.svg v5: an all-solid plan existed,
/// but the 1→2 line's riser sat on its corridor column x = 45, which
/// runs straight through the 3→1 line's approach cell and the 3→1
/// neighbour's stub mouth — the guard pushes the riser to x = 50 and
/// the 3→1 line's descent follows to x = 45, and every line routes
/// solid). The heavier guard (another line's **stub crossing itself**,
/// weight 2) is not a charge but a **hard block**: stepping onto it
/// marks the crossing occupied, and a walled-in stub goes dashed —
/// [`find_path`] never routes through it (the reported elongated
/// squares.svg: rect2's bottom-edge stub row carries three lines, and
/// a route along that row that priced the stub hit below the bends
/// needed to detour around it walling the next line's stub in).
const STUB_GUARD_PENALTY: i64 = 2 * OFF_STEP_PENALTY;

/// The number of unit grid-line segments per orientation (horizontal
/// and vertical each): `NODES · (NODES − 1)`.
const SEGS: usize = NODES * (NODES - 1);

/// Coordinate tolerance (SVG units) for the on-grid checks: every
/// coordinate in the app is a multiple of [`GRID_STEP`] (an f32-exact
/// small integer), so anything above a hair's breadth off the grid
/// means "not on the grid".
const EPS: f32 = 1e-3;

/// The routing grid: the **byte array of grid lines** plus the
/// per-crossing line occupancy, over the placeable region
/// `[WORLD_MIN, WORLD_MAX]²` at [`GRID_STEP`].
///
/// - [`lines`](Self::lines): one byte per unit grid-line segment (the
///   edge between two adjacent crossings) — `1` = **unroutable**:
///   either of its two crossings lies inside a rectangle expanded by
///   [`CLEARANCE`] (the rectangle and its required spacing). This is
///   the byte array the rectangles mark as impassable area.
/// - [`crossings`](Self::crossings): one byte per grid crossing
///   (node) — `1` = **occupied**: a previously routed line touches this
///   crossing (the "two lines must not touch the same grid crossing"
///   rule). Since every segment runs between two adjacent crossings,
///   crossing exclusion also rules out overlapping and crossing lines.
/// - [`blocked`](Self::blocked): one byte per crossing — `1` = inside
///   a rectangle's keep-out area (the `lines` array is derived from
///   it; it is kept for the O(1) stub checks).
///
/// A segment is routable only when its two crossings are neither
/// blocked nor occupied; the connection **stubs** (the perpendicular
/// segments from the rectangle edges) are exempt from the blocking —
/// they cross the keep-out area by construction, from the edge to the
/// first crossing.
pub(crate) struct RoutingGrid {
    lines: Vec<u8>,
    crossings: Vec<u8>,
    blocked: Vec<u8>,
    /// The A\* scratch, **reused across every [`find_path`] call on
    /// this grid** (one per line of a routing pass, one per simulated
    /// candidate): the best cost per state, the predecessor state, and
    /// the generation each entry was written in. A state holds the
    /// current call's values iff its stamp equals [`stamp_gen`](Self::stamp_gen) —
    /// so a call never allocates or zeroes the arrays, it just stamps
    /// the states it touches.
    g: Vec<i64>,
    parent: Vec<u32>,
    stamp: Vec<u32>,
    stamp_gen: u32,
}

/// A recycled [`RoutingGrid`]'s arrays plus its stamp counter (the
/// [`GRID_POOL`] entry — see [`RoutingGrid::new`]).
type PooledGrid = (
    Vec<u8>,  // lines
    Vec<u8>,  // crossings
    Vec<u8>,  // blocked
    Vec<i64>, // g
    Vec<u32>, // parent
    Vec<u32>, // stamp
    u32,      // stamp_gen
);

/// The most grids the pool keeps. The pipeline never holds two grids at
/// once; the slack covers a caller that does (a pool miss just
/// allocates — the pool never aliases).
const GRID_POOL_MAX: usize = 2;

thread_local! {
    /// The [`RoutingGrid`] pool: a grid returns its arrays here on
    /// drop (see its [`Drop`] impl) and [`RoutingGrid::new`] takes one
    /// instead of allocating — the pipeline builds a grid per simulated
    /// corridor candidate and per search evaluation, and a fresh grid
    /// would allocate and zero ~1.3 MB of scratch each time. A grid
    /// owns its arrays exclusively (only dropped grids are pooled), so
    /// reuse is aliasing-free; the stamp counter travels with the
    /// arrays and keeps growing, so a recycled stamp can never
    /// false-match the next generation.
    static GRID_POOL: RefCell<Vec<PooledGrid>> = const { RefCell::new(Vec::new()) };
}

impl RoutingGrid {
    /// The grid with every rectangle (and its [`CLEARANCE`] spacing)
    /// marked unroutable, no crossings occupied yet — the arrays come
    /// from the [`GRID_POOL`] when one is available, so a pipeline that
    /// builds a grid per candidate or per evaluation reuses the scratch
    /// instead of allocating and zeroing it every time.
    pub(crate) fn new(rects: &[egui::Rect]) -> Self {
        let pooled = GRID_POOL
            .try_with(|pool| pool.borrow_mut().pop())
            .ok()
            .flatten();
        let mut grid = match pooled {
            Some((lines, crossings, blocked, g, parent, stamp, stamp_gen)) => Self {
                lines,
                crossings,
                blocked,
                g,
                parent,
                stamp,
                stamp_gen,
            },
            None => Self::fresh(),
        };
        grid.reset(rects);
        grid
    }

    /// A grid on freshly allocated arrays (the pool-miss path): the
    /// stamp counter starts at 0, so the first [`find_path`] generation
    /// is 1 — no stale stamp can false-match it.
    fn fresh() -> Self {
        Self {
            lines: vec![0_u8; 2 * SEGS],
            crossings: vec![0_u8; NODES * NODES],
            blocked: vec![0_u8; NODES * NODES],
            g: vec![0_i64; NODES * NODES * 4],
            parent: vec![0_u32; NODES * NODES * 4],
            stamp: vec![0_u32; NODES * NODES * 4],
            stamp_gen: 0,
        }
    }

    /// Rebuild the grid for `rects` on its (possibly recycled) arrays:
    /// the keep-out bytes, the derived segment bytes and the crossing
    /// occupancy are rewritten from scratch. The A\* scratch keeps its
    /// contents — [`stamp_gen`](Self::stamp_gen) is *not* reset, so the
    /// recycled stamps (all ≤ the last generation the arrays saw) can
    /// never match the next one.
    fn reset(&mut self, rects: &[egui::Rect]) {
        self.blocked.fill(0);
        for r in rects {
            // The crossings strictly inside `r` expanded by the
            // clearance: x in (r.min − CLEARANCE, r.max + CLEARANCE) —
            // a crossing exactly CLEARANCE away is on the boundary and
            // stays routable (the distance rule is "keep 5 units").
            let i0 = first_index_above(r.min.x - CLEARANCE).max(0);
            let i1 = last_index_below(r.max.x + CLEARANCE).min(NODES as i64 - 1);
            let j0 = first_index_above(r.min.y - CLEARANCE).max(0);
            let j1 = last_index_below(r.max.y + CLEARANCE).min(NODES as i64 - 1);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    self.blocked[j as usize * NODES + i as usize] = 1;
                }
            }
        }
        // The grid lines (byte array): a unit segment is unroutable
        // when either of its two crossings is.
        for j in 0..NODES {
            for i in 0..NODES - 1 {
                let b = self.blocked[j * NODES + i] | self.blocked[j * NODES + i + 1];
                self.lines[j * (NODES - 1) + i] = b; // horizontal (i,j)→(i+1,j)
                if j + 1 < NODES {
                    let b = self.blocked[j * NODES + i] | self.blocked[(j + 1) * NODES + i];
                    self.lines[SEGS + j * (NODES - 1) + i] = b; // vertical (i,j)→(i,j+1)
                }
            }
        }
        self.crossings.fill(0);
    }

    /// `true` when the crossing `node` may start/end a route or be
    /// passed: on the grid, not blocked by a rectangle's keep-out area
    /// and not occupied by a routed line.
    pub(crate) fn is_free(&self, node: usize) -> bool {
        self.blocked[node] == 0 && self.crossings[node] == 0
    }

    /// The SVG position of the crossing `node` (`j * NODES + i`).
    pub(crate) fn node_pos(&self, node: usize) -> egui::Pos2 {
        let (i, j) = (node % NODES, node / NODES);
        egui::pos2(
            WORLD_MIN + i as f32 * GRID_STEP,
            WORLD_MIN + j as f32 * GRID_STEP,
        )
    }

    /// Mark every crossing of a routed path as occupied (the "two lines
    /// must not touch the same grid crossing" rule — the stub nodes are
    /// part of the path).
    pub(crate) fn mark(&mut self, path: &[usize]) {
        for &n in path {
            self.crossings[n] = 1;
        }
    }

    /// The unit grid-line segment between the adjacent crossings
    /// `from` and `to`, or `None` when they are not adjacent / the step
    /// leaves the grid.
    fn segment_free(&self, from: usize, dir: usize) -> Option<usize> {
        let (i, j) = (from % NODES, from / NODES);
        match dir {
            0 if i + 1 < NODES => Some(j * (NODES - 1) + i),
            1 if i > 0 => Some(j * (NODES - 1) + i - 1),
            2 if j + 1 < NODES => Some(SEGS + j * (NODES - 1) + i),
            3 if j > 0 => Some(SEGS + (j - 1) * (NODES - 1) + i),
            _ => None,
        }
    }

    /// The crossing next to `from` in direction `dir`
    /// (0 = +x, 1 = −x, 2 = +y, 3 = −y), or `None` off the grid.
    fn neighbor(from: usize, dir: usize) -> Option<usize> {
        let (i, j) = (from % NODES, from / NODES);
        match dir {
            0 if i + 1 < NODES => Some(j * NODES + i + 1),
            1 if i > 0 => Some(j * NODES + i - 1),
            2 if j + 1 < NODES => Some((j + 1) * NODES + i),
            3 if j > 0 => Some((j - 1) * NODES + i),
            _ => None,
        }
    }

    /// The stub-guard weight of the crossing `node` (see
    /// [`stub_guard`]): its guard weight, or 0 when the crossing is not
    /// guarded. The guard is sorted by crossing, so the lookup is a
    /// binary search.
    fn guard_hit(guard: &[(usize, i64)], node: usize) -> i64 {
        guard
            .binary_search_by(|&(n, _)| n.cmp(&node))
            .map(|i| guard[i].1)
            .unwrap_or(0)
    }
}

/// The A* search priority: the smallest `(f, node, dir)` pops first —
/// the deterministic tie-break makes the chosen (equally optimal) route
/// reproducible from run to run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Item {
    /// The priority, reversed so the max-heap pops the smallest
    /// `(f, node, dir)` first (the derived orderings stay consistent —
    /// a hand-rolled `Ord` that disagreed with the derived `PartialOrd`
    /// made `BinaryHeap` pop in the wrong order).
    rev_f: std::cmp::Reverse<i64>,
    node: u32,
    dir: u8,
}

/// The A* heuristic: the Manhattan distance (in grid steps) from the
/// crossing `node` to the goal — admissible and consistent (every step
/// costs at least 1, bends cost more). `dir` is the state's incoming
/// direction: a route that must leave the state in another direction
/// pays a bend, and one that stays on the goal's forward ray pays none
/// — so the ray term `[goal not on ray(node, dir)] × BEND_PENALTY`
/// lower-bounds the remaining bends (admissible: any completion pays
/// it; consistent: a straight step preserves on-ray-ness, and a turning
/// step pays the bend the term adds).
fn heuristic(node: usize, goal: usize, dir: usize) -> i64 {
    let (ni, nj) = (node % NODES, node / NODES);
    let (gi, gj) = (goal % NODES, goal / NODES);
    let on_ray = match dir {
        0 => gj == nj && gi >= ni,
        1 => gj == nj && gi <= ni,
        2 => gi == ni && gj >= nj,
        _ => gi == ni && gj <= nj,
    };
    (ni.abs_diff(gi) + nj.abs_diff(gj)) as i64 + if on_ray { 0 } else { BEND_PENALTY }
}

/// The distance (in grid steps) from the crossing `node` to the
/// line's **corridor line** — the grid line the bends belong on (see
/// [`RoutingGrid::find_path`]): a grid coordinate along the facing
/// edges' run axis, equally spaced inside the facing edges' gap
/// ([`corridor_targets`]). `0` when the crossing sits on the corridor
/// line. `vertical` selects the axis: `true` → the corridor line is
/// the **column** x = `c` (the facing edges are left/right, the line
/// runs along x); `false` → the corridor line is the **row** y = `c`
/// (top/bottom facing edges, the line runs along y).
fn corridor_off(node: usize, corridor: Option<(bool, f32)>) -> i64 {
    let Some((vertical, c)) = corridor else {
        return 0; // no corridor line (degenerate): every node is "on" it
    };
    // The corridor line's coordinate along the run axis:
    let coord = if vertical {
        WORLD_MIN + (node % NODES) as f32 * GRID_STEP
    } else {
        WORLD_MIN + (node / NODES) as f32 * GRID_STEP
    };
    (((coord - c) / GRID_STEP).abs().round()) as i64
}

impl RoutingGrid {
    /// The least-bend route (then the one hugging the line's **corridor
    /// line**, then the shortest one) between the two free, unoccupied
    /// crossings `start` and `goal`, as the list of crossings it visits
    /// (including both ends) — or `None` when no route exists.
    ///
    /// A state is `(crossing, incoming direction)` (directions 0 = +x,
    /// 1 = −x, 2 = +y, 3 = −y); a step is allowed when its grid-line
    /// segment is routable and its crossing is unoccupied, and costs
    /// `1 + BEND_PENALTY` when it turns. The cost counts the line's
    /// **real** bends — every direction change of the full sequence
    /// (leaving stub, steps, arriving stub), including the ones at the
    /// stub crossings: `start_dir` is the direction of the stub leaving
    /// `start` (the first step turns when it leaves in another
    /// direction) and `goal_dir` the direction of the stub arriving at
    /// `goal` (the step into the goal turns when it arrives in another
    /// direction). The two stub charges are **separate** from the
    /// step's own turn charge: a step that both turns at its origin
    /// and arrives at the goal against the stub pays the bend penalty
    /// twice — two direction changes at two distinct crossings.
    ///
    /// `corridor` is the line's corridor line (see [`corridor_off`]):
    /// every step onto a crossing **off** the corridor line additionally
    /// costs [`OFF_STEP_PENALTY`] **times the crossing's distance from
    /// it** — the bend count still dominates, so the bends sit on the
    /// corridor line inside the facing edges' gap whenever that does
    /// not cost a bend, and a route whose corridor line is blocked or
    /// occupied by an earlier line detours off it **hugging it as
    /// closely as the occupancy allows** (the distance weighting keeps
    /// a far detour — a riser beside the far rectangle instead of
    /// beside the stack — from tying with one next to the stack).
    /// The first pop of a state at the goal crossing is the optimal
    /// route (consistent heuristic).
    ///
    /// `guard` is the line's [`stub_guard`] (sorted by crossing):
    /// every step onto a guarded crossing adds
    /// [`STUB_GUARD_PENALTY`] times the crossing's weight — charged
    /// *above* the corridor distance and *below* a bend, so a route
    /// never detours further to save a guard hit at the cost of a
    /// bend, but walling a neighbour's stub in (or grazing its mouth)
    /// costs more than hugging the corridor line — the line's own
    /// stubs and approach cells are not in the guard (the caller
    /// excludes them).
    fn find_path(
        &mut self,
        start: usize,
        goal: usize,
        start_dir: usize,
        goal_dir: usize,
        corridor: Option<(bool, f32)>,
        guard: &[(usize, i64)],
    ) -> Option<Vec<usize>> {
        if start == goal {
            return Some(vec![start]);
        }
        // A fresh generation: the stamps mark which scratch entries
        // hold this call's values, so the (reused) arrays are never
        // zeroed — a state is untouched by this call while its stamp
        // differs. `stamp_gen` wraps only after four billion calls; on the
        // wrap the stamps reset and the counter starts over.
        self.stamp_gen = self.stamp_gen.wrapping_add(1);
        if self.stamp_gen == 0 {
            self.stamp.fill(0);
            self.stamp_gen = 1;
        }
        let mut heap: BinaryHeap<Item> = BinaryHeap::new();
        // The first step leaves the start crossing in any direction —
        // but a direction other than the stub's would turn the line at
        // the stub crossing, so it pays the bend penalty.
        for dir in 0..4_usize {
            let Some(next) = Self::neighbor(start, dir) else {
                continue;
            };
            let Some(seg) = self.segment_free(start, dir) else {
                continue;
            };
            if self.lines[seg] != 0 || self.crossings[next] != 0 {
                continue;
            }
            if next != goal && Self::guard_hit(guard, next) >= 2 {
                continue;
            }
            let st = next * 4 + dir;
            let cost = 1
                + if dir != start_dir { BEND_PENALTY } else { 0 }
                // A single-step path (start next to goal) can also
                // arrive against the stub's direction — that is a
                // second, distinct bend (at the goal crossing):
                + if next == goal && dir != goal_dir { BEND_PENALTY } else { 0 }
                + corridor_off(next, corridor) * OFF_STEP_PENALTY
                + Self::guard_hit(guard, next) * STUB_GUARD_PENALTY;
            self.stamp[st] = self.stamp_gen;
            self.g[st] = cost;
            self.parent[st] = u32::MAX;
            heap.push(Item {
                rev_f: std::cmp::Reverse(cost + heuristic(next, goal, dir)),
                node: next as u32,
                dir: dir as u8,
            });
        }
        while let Some(item) = heap.pop() {
            let (node, dir) = (item.node as usize, item.dir as usize);
            let st = node * 4 + dir;
            // Stale entry (the state was improved after the push)?
            if item.rev_f.0 != self.g[st] + heuristic(node, goal, dir) {
                continue;
            }
            if node == goal {
                let mut path = vec![node];
                let mut cur = st;
                while self.parent[cur] != u32::MAX {
                    cur = self.parent[cur] as usize;
                    path.push(cur / 4);
                }
                path.push(start);
                path.reverse();
                return Some(path);
            }
            for nd in 0..4_usize {
                let Some(next) = Self::neighbor(node, nd) else {
                    continue;
                };
                let Some(seg) = self.segment_free(node, nd) else {
                    continue;
                };
                if self.lines[seg] != 0 || self.crossings[next] != 0 {
                    continue;
                }
                if next != goal && Self::guard_hit(guard, next) >= 2 {
                    continue;
                }
                // A turn costs the penalty — and so does stepping into
                // the goal crossing against the arriving stub's
                // direction (the bend the stub itself adds). The two
                // are charged **separately**, never merged: a step can
                // be both (it turns at its origin crossing *and*
                // arrives at the goal against the stub) — and then it
                // carries two distinct direction changes at two
                // distinct crossings, i.e. two real bends (merging
                // them undercounted the route and let a corner path
                // beat the corridor-line Z with a phantom bend saving).
                // A step onto a crossing off the corridor line adds the
                // off-corridor penalty — its distance from the corridor
                // line times [`OFF_STEP_PENALTY`] (the corridor-line
                // preference).
                let turn = nd != dir;
                let arrival_bend = next == goal && nd != goal_dir;
                let cost = 1
                    + if turn { BEND_PENALTY } else { 0 }
                    + if arrival_bend { BEND_PENALTY } else { 0 }
                    + corridor_off(next, corridor) * OFF_STEP_PENALTY
                    + Self::guard_hit(guard, next) * STUB_GUARD_PENALTY;
                let ng = self.g[st] + cost;
                let mst = next * 4 + nd;
                if self.stamp[mst] != self.stamp_gen {
                    // First touch this call — claim the state:
                    self.stamp[mst] = self.stamp_gen;
                    self.g[mst] = ng;
                    self.parent[mst] = st as u32;
                    heap.push(Item {
                        rev_f: std::cmp::Reverse(ng + heuristic(next, goal, nd)),
                        node: next as u32,
                        dir: nd as u8,
                    });
                } else if ng < self.g[mst] {
                    self.g[mst] = ng;
                    self.parent[mst] = st as u32;
                    heap.push(Item {
                        rev_f: std::cmp::Reverse(ng + heuristic(next, goal, nd)),
                        node: next as u32,
                        dir: nd as u8,
                    });
                }
            }
        }
        None
    }
}

impl Drop for RoutingGrid {
    /// Recycle the grid's arrays into the [`GRID_POOL`] (see
    /// [`RoutingGrid::new`]) so the next grid reuses them. Moving the
    /// vectors out leaves the grid's own ones empty — a recycled grid's
    /// drop is a no-op (`g` is empty), so nothing is ever pooled twice.
    /// The pool is skipped during thread teardown (`try_with`): the
    /// arrays then die with the grid.
    fn drop(&mut self) {
        if self.g.is_empty() {
            return;
        }
        let _ = GRID_POOL.try_with(|pool| {
            let mut pool = pool.borrow_mut();
            if pool.len() < GRID_POOL_MAX {
                pool.push((
                    std::mem::take(&mut self.lines),
                    std::mem::take(&mut self.crossings),
                    std::mem::take(&mut self.blocked),
                    std::mem::take(&mut self.g),
                    std::mem::take(&mut self.parent),
                    std::mem::take(&mut self.stamp),
                    self.stamp_gen,
                ));
            }
        });
    }
}

/// The index of the first grid line with coordinate strictly greater
/// than `v` (the crossing coordinate is `WORLD_MIN + i·GRID_STEP`) —
/// clamped by the caller into `0..NODES`.
fn first_index_above(v: f32) -> i64 {
    ((v - WORLD_MIN) / GRID_STEP).floor() as i64 + 1
}

/// The index of the last grid line with coordinate strictly smaller
/// than `v` — clamped by the caller into `0..NODES`; the range
/// `first..=last` is empty (after the clamp) when no crossing qualifies.
fn last_index_below(v: f32) -> i64 {
    ((v - WORLD_MIN) / GRID_STEP).ceil() as i64 - 1
}

/// The grid crossing at the SVG position `p`, or `None` when `p` is not
/// on the grid (off a multiple of [`GRID_STEP`]) or outside the placeable
/// region — the stub endpoints of off-grid or out-of-region rectangles.
pub(crate) fn stub_node(p: egui::Pos2) -> Option<usize> {
    let fi = (p.x - WORLD_MIN) / GRID_STEP;
    let fj = (p.y - WORLD_MIN) / GRID_STEP;
    if (fi - fi.round()).abs() > EPS || (fj - fj.round()).abs() > EPS {
        return None;
    }
    let (i, j) = (fi.round() as i64, fj.round() as i64);
    if !(0..NODES as i64).contains(&i) || !(0..NODES as i64).contains(&j) {
        return None;
    }
    Some(j as usize * NODES + i as usize)
}

/// The edge index → geometry helpers. The edge indices are the shared
/// convention of the [`crate::topology`] planner and the router:
/// 0 = left, 1 = right, 2 = top, 3 = bottom.
///
/// The **length** of the edge (the extent its connection points are
/// distributed along), its **start** (the corner the offsets are
/// measured from — top for the vertical edges, left for the horizontal
/// ones, matching the ascending occupant order) and its **outward
/// normal** (the stub direction — perpendicular to the edge).
fn edge_length(r: egui::Rect, edge: usize) -> f32 {
    match edge {
        0 | 1 => r.height(),
        _ => r.width(),
    }
}

fn edge_start(r: egui::Rect, edge: usize) -> egui::Pos2 {
    match edge {
        0 => egui::pos2(r.min.x, r.min.y),
        1 => egui::pos2(r.max.x, r.min.y),
        2 => egui::pos2(r.min.x, r.min.y),
        _ => egui::pos2(r.min.x, r.max.y),
    }
}

fn edge_normal(edge: usize) -> egui::Vec2 {
    match edge {
        0 => egui::vec2(-1.0, 0.0),
        1 => egui::vec2(1.0, 0.0),
        2 => egui::vec2(0.0, -1.0),
        _ => egui::vec2(0.0, 1.0),
    }
}

/// The stub direction of an edge as an A* direction index (0 = +x,
/// 1 = −x, 2 = +y, 3 = −y): the edge's **outward** normal — the
/// direction the stub leaves the rectangle in (the connection point →
/// the first grid crossing).
fn edge_stub_dir(edge: usize) -> usize {
    match edge {
        0 => 1, // left edge: outward −x
        1 => 0, // right: +x
        2 => 3, // top: −y
        _ => 2, // bottom: +y
    }
}

/// The opposite A* direction (0 ↔ 1, 2 ↔ 3).
fn opposite_dir(dir: usize) -> usize {
    match dir {
        0 => 1,
        1 => 0,
        2 => 3,
        _ => 2,
    }
}

/// Line `li`'s **stub guard**: the crossings whose occupation walls off
/// **another** line's stub — every other grid-riding line's two stub
/// crossings (weight 2: a route stepping onto a neighbour's stub
/// crossing kills that line outright — its start/end check fails) and
/// the crossing one step outboard of each (weight 1: the cell a route
/// leaves its `from` stub through and arrives at its `to` stub from —
/// grazing it costs the neighbour a bend or a longer approach, but not
/// its route). A\* charges [`STUB_GUARD_PENALTY`] per weight point per
/// step onto one ([`RoutingGrid::find_path`]), so between the routes
/// that tie on bends *and* corridor distance the line steers clear of
/// the neighbours' mouths — the tie-break the reported squares.svg v5
/// needed (an all-solid plan existed, but the 3→1 line's tie-broken
/// descent stepped onto its 3→1 neighbour's stub crossing and the 1→2
/// line's tie-broken detour sat on the 3→1 line's approach cell). The
/// topologically dashed lines are excluded — they never ride the grid,
/// so their stubs are free crossings — and so is the line itself (its
/// own stubs and approach cells are the route's own). Sorted by
/// crossing, duplicates merged keeping the heavier weight.
fn stub_guard(
    lines: &[Line],
    assign: &[Option<Assign>],
    topo_dashed: &[bool],
    conns: &[(Option<Conn>, Option<Conn>)],
    li: usize,
) -> Vec<(usize, i64)> {
    let mut guard: Vec<(usize, i64)> = Vec::new();
    for (m, _line) in lines.iter().enumerate() {
        if m == li || topo_dashed[m] {
            continue;
        }
        let Some(a) = &assign[m] else { continue };
        for (c, edge) in [
            (conns[m].0.as_ref(), a.from_edge),
            (conns[m].1.as_ref(), a.to_edge),
        ] {
            let Some(c) = c else { continue };
            let Some(s) = c.stub else { continue };
            guard.push((s, 2));
            // The crossing outboard of the stub: the connection point
            // sits on the edge, the stub one step out — the route's
            // first step (from stub) and last approach (to stub) both
            // run through the crossing two steps out from the edge:
            if let Some(out) = stub_node(c.pos + edge_normal(edge) * (2.0 * GRID_STEP)) {
                guard.push((out, 1));
            }
        }
    }
    guard.sort_unstable();
    let mut merged: Vec<(usize, i64)> = Vec::with_capacity(guard.len());
    for entry in guard {
        match merged.last_mut() {
            Some(last) if last.0 == entry.0 => last.1 = last.1.max(entry.1),
            _ => merged.push(entry),
        }
    }
    merged
}

/// The point at `offset` along the edge starting at `start`.
fn point_on_edge(start: egui::Pos2, edge: usize, offset: f32) -> egui::Pos2 {
    match edge {
        0 | 1 => egui::pos2(start.x, start.y + offset),
        _ => egui::pos2(start.x + offset, start.y),
    }
}

/// The per-line **corridor lines**: the grid line each line's bends sit
/// on (see [`corridor_off`]).
///
/// The lines that cross the same **track band** stay **the same
/// distance apart along their whole paths**: their corridor lines form
/// a stack of `n` grid lines at the **connection spacing** `s` (the
/// distance between the connection points, `L/(n+1)` of the shortest
/// facing edge), **centered in the band** between its extreme edges
/// (the stack's margins to the edges as equal as the grid allows); a
/// lone line sits on the quantized band center.
///
/// A **band** is not one gap but the union of the gaps that share a
/// **(rectangle, edge)** endpoint — the lines of several gaps can run
/// in the same track columns/rows anchored at that edge, and the stack
/// must count **all of them**: the number of lines routed between the
/// facing edges is what fixes the required spacing between the tracks.
/// Counting per gap instead undercounts the band (the new squares.svg:
/// rect 3's left edge carries the 1↔3 *and* the 2↔3 pair — four lines
/// at the stub spacing 5, while two per-gap stacks at spacing 10
/// collided in the same columns and walled each other's lines out).
///
/// Which line takes which line of the stack depends on the lines'
/// directions (a leg may block another line's stub or its own turn), so
/// for several lines the candidates are **simulated** on a scratch grid
/// (each candidate routed in the routing order, like the real pass) and
/// the one where every line actually lands on its corridor line wins:
/// fewest failed lines, then the least total off-corridor distance,
/// then shortest. The candidates: the stack assigned in **routing
/// order** and reversed; for a band with a **shared edge**, also the
/// **stub nesting** on that edge (the order the stubs sit along it —
/// what keeps the legs from crossing the neighbours' tracks) and its
/// reverse.
/// The result is a strong preference in the real A*, too — the bend
/// count still dominates, but among the least-bend routes the one
/// hugging the corridor line wins, and a forced detour hugs it as
/// closely as the occupancy allows.
///
/// Returns `(vertical, c)` per line — `None` for a line without an
/// assignment (a missing endpoint rectangle or a self-loop), for a
/// **topologically dashed** line (it never rides the grid — its fallback
/// has no corridor), and for a line whose two endpoints are **not** on
/// facing edges (a line leaving through, say, a top and a left edge has
/// no gap to stack in — it routes with no corridor preference):
/// `vertical = true` → the corridor line is the **column** x = `c` (the
/// assigned edges are left/right, the line runs along x); `false` → the
/// **row** y = `c` (top/bottom edges, the line runs along y).
fn corridor_targets(
    lines: &[Line],
    assign: &[Option<Assign>],
    topo_dashed: &[bool],
    eff_by_id: &HashMap<u32, egui::Rect>,
    eff_rects: &[egui::Rect],
    conns: &[(Option<Conn>, Option<Conn>)],
    order: &[usize],
) -> Vec<Option<(bool, f32)>> {
    let mut out: Vec<Option<(bool, f32)>> = vec![None; lines.len()];
    // The lines grouped by the **gap** they cross: the pair of
    // (rectangle, facing edge) endpoints, direction-independent — the
    // lines 1→2 on a's right / b's left and 2→1 on b's left / a's
    // right cross the same gap and share one corridor stack. Only the
    // lines **on facing edges** join a stack — a line leaving through
    // perpendicular edges (or a topologically dashed one) routes
    // without a corridor:
    let facing = |a: &Assign| {
        matches!(
            (a.from_edge, a.to_edge),
            (0, 1) | (1, 0) | (2, 3) | (3, 2)
        )
    };
    let mut groups: HashMap<[(u32, usize); 2], Vec<usize>> = HashMap::new();
    for (li, line) in lines.iter().enumerate() {
        if let (Some(a), false) = (&assign[li], topo_dashed[li]) {
            if facing(a) {
                let mut ends = [(line.from, a.from_edge), (line.to, a.to_edge)];
                ends.sort();
                groups.entry(ends).or_default().push(li);
            }
        }
    }
    // The rank of each line in the routing order:
    let mut rank = vec![0_usize; lines.len()];
    for (r, &li) in order.iter().enumerate() {
        rank[li] = r;
    }
    // **Bands**: the gap groups sharing a **(rectangle, edge)** endpoint
    // belong to the same track band — their lines run in the same track
    // columns/rows anchored at that edge, and the stack must count all
    // of them (the required spacing between the tracks is fixed by the
    // number of lines routed between the facing edges, not by one gap's
    // share). Union-find over the gap keys:
    let mut keys: Vec<[(u32, usize); 2]> = groups.keys().cloned().collect();
    keys.sort();
    let mut parent: Vec<usize> = (0..keys.len()).collect();
    fn find(parent: &mut Vec<usize>, mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for i in 0..keys.len() {
        for j in (i + 1)..keys.len() {
            if keys[i].iter().any(|e| keys[j].contains(e)) {
                let (a, b) = (find(&mut parent, i), find(&mut parent, j));
                if a != b {
                    parent[b] = a;
                }
            }
        }
    }
    let mut bands: std::collections::BTreeMap<usize, Vec<[(u32, usize); 2]>> =
        std::collections::BTreeMap::new();
    for (gi, key) in keys.iter().enumerate() {
        bands.entry(find(&mut parent, gi)).or_default().push(*key);
    }
    // Each facing edge's own coordinate along the run axis (the edge
    // lies on it: left/top at the min, right/bottom at the max):
    let coord = |r: egui::Rect, edge: usize| match edge {
        0 => r.min.x,
        1 => r.max.x,
        2 => r.min.y,
        _ => r.max.y,
    };
    for (_root, band_keys) in bands {
        // The band's lines — every gap's, in the document's routing
        // order (least freedom first): the real pass routes in it, and
        // so does every simulation:
        let mut group: Vec<usize> = Vec::new();
        for key in &band_keys {
            if let Some(g) = groups.get(key) {
                group.extend_from_slice(g);
            }
        }
        group.sort_by_key(|&li| rank[li]);
        let n = group.len();
        // The band's geometry: the union extent of all the gaps' facing
        // edges, and the shortest edge among them (the spacing's basis —
        // the tracks can be no further apart than the tightest stub
        // section in the band):
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        let mut l_min = f32::INFINITY;
        for key in &band_keys {
            let (Some(&fr), Some(&tr)) =
                (eff_by_id.get(&key[0].0), eff_by_id.get(&key[1].0))
            else {
                continue;
            };
            let (e1, e2) = (coord(fr, key[0].1), coord(tr, key[1].1));
            lo = lo.min(e1.min(e2));
            hi = hi.max(e1.max(e2));
            l_min = l_min
                .min(edge_length(fr, key[0].1))
                .min(edge_length(tr, key[1].1));
        }
        if !lo.is_finite() {
            continue;
        }
        // Left/right facing edges (0/1) → the line runs along x and the
        // corridor lines are columns; top/bottom (2/3) → rows. Every gap
        // of a band shares its shared edge, hence the axis:
        let vertical = band_keys[0][0].1 < 2;
        // The connection spacing — from the **band's** line count: the
        // tracks must separate every line routed between the facing
        // edges, at the spacing their stubs occupy:
        let spacing = quantize(l_min / (n as f32 + 1.0)).max(GRID_STEP);
        // The centered stack: the n lines at the spacing, the whole
        // stack centered in the band (snapped, clamped one step inside):
        let span = (n as f32 - 1.0) * spacing;
        let t0 = quantize(lo + ((hi - lo) - span) / 2.0)
            .clamp(lo + GRID_STEP, (hi - GRID_STEP - span).max(lo + GRID_STEP));
        let cols: Vec<f32> = (0..n).map(|k| t0 + k as f32 * spacing).collect();
        let lone = Some((vertical, quantize((lo + hi) / 2.0)));
        if n == 1 {
            out[group[0]] = lone;
            continue;
        }
        // The candidate stack assignments. The baseline: the stack in
        // **routing order** and reversed. For the bands with a shared
        // edge, also the **stub nesting** on that edge and reversed:
        // the tracks in the stubs' order along the edge — the nesting
        // the slot order's boundary order encodes (the line whose stub
        // sits first along the shared edge claims the first column),
        // which is what keeps the legs from crossing the neighbours'
        // columns:
        let mut orders: Vec<Vec<usize>> = vec![(0..n).collect(), (0..n).rev().collect()];
        let mut endpoints: Vec<(u32, usize)> = Vec::new();
        for key in &band_keys {
            endpoints.push(key[0]);
            endpoints.push(key[1]);
        }
        endpoints.sort();
        let shared = endpoints
            .windows(2)
            .find(|w| w[0] == w[1])
            .map(|w| w[0]);
        if let Some((rid, redge)) = shared {
            let along = |p: egui::Pos2| if vertical { p.y } else { p.x };
            let mut stubbed: Vec<(f32, usize)> = Vec::new();
            let mut plain: Vec<usize> = Vec::new();
            for (i, &li) in group.iter().enumerate() {
                let a = assign[li].as_ref().expect("grouped by assignment");
                let on = match (
                    lines[li].from == rid && a.from_edge == redge,
                    lines[li].to == rid && a.to_edge == redge,
                ) {
                    (true, _) => conns[li].0.as_ref().map(|c| along(c.pos)),
                    (_, true) => conns[li].1.as_ref().map(|c| along(c.pos)),
                    _ => None,
                };
                match on {
                    Some(c) => stubbed.push((c, i)),
                    None => plain.push(i),
                }
            }
            stubbed.sort_by(|x, y| x.0.total_cmp(&y.0));
            let mut order: Vec<usize> = stubbed.into_iter().map(|(_, i)| i).collect();
            order.extend_from_slice(&plain);
            if order.len() == n {
                let mut reversed = order.clone();
                reversed.reverse();
                orders.push(order);
                orders.push(reversed);
            }
        }
        let cands: Vec<Vec<Option<(bool, f32)>>> = orders
            .iter()
            .map(|ord| {
                group
                    .iter()
                    .enumerate()
                    .map(|(i, _li)| Some((vertical, cols[ord[i]])))
                    .collect()
            })
            .collect();
        // Simulate every candidate on a scratch grid (the group's lines
        // only — the other corridors' occupancy is second order) and
        // keep the best: fewest failed lines, then the least total
        // off-corridor distance, then shortest — the assignment where
        // every line lands on its corridor line.
        let mut best: Option<((usize, i64, usize), Vec<Option<(bool, f32)>>)> = None;
        for cand in &cands {
            let mut sim = RoutingGrid::new(eff_rects);
            let (mut failed, mut off, mut steps) = (0_usize, 0_i64, 0_usize);
            for (k, &li) in group.iter().enumerate() {
                let target = cand[k];
                let a = assign[li].as_ref().expect("grouped by assignment");
                let (Some(cf), Some(ct)) = (conns[li].0.as_ref(), conns[li].1.as_ref()) else {
                    continue; // unroutable in the real pass too — constant
                };
                let start_dir = edge_stub_dir(a.from_edge);
                let goal_dir = opposite_dir(edge_stub_dir(a.to_edge));
                let route = match (cf.stub, ct.stub) {
                    (Some(s), Some(t)) if sim.is_free(s) && sim.is_free(t) => {
                        // No stub guard here: the simulation picks the
                        // stack *direction* by corridor quality — the
                        // guard only breaks ties between equal routes.
                        sim.find_path(s, t, start_dir, goal_dir, target, &[])
                    }
                    _ => None,
                };
                match route {
                    Some(path) => {
                        off += path.iter().map(|&node| corridor_off(node, target)).sum::<i64>();
                        steps += path.len();
                        sim.mark(&path);
                    }
                    None => failed += 1,
                }
            }
            let score = (failed, off, steps);
            if best.as_ref().map_or(true, |(bs, _)| score < *bs) {
                best = Some((score, cand.clone()));
            }
        }
        for (k, &li) in group.iter().enumerate() {
            let col = best.as_ref().expect("at least one candidate").1[k];
            // The band's stack may sit outside a band **member's own
            // gap**: the merged extent spans every gap of the band, and
            // a gap the extension pinched to a step wide (the reported
            // elongated squares.svg's 2→3 line: its two facing edges
            // 5 apart, no column between) owns no column at all — a
            // corridor column inside a neighbouring rectangle is not a
            // preference the line can serve (its stubs sit on the far
            // side of the wall), and steering it toward one drags its
            // route through the bands' real traffic. The line keeps the
            // column only when it lies strictly inside **its own** gap
            // (one step clear of the edges); otherwise it routes
            // without a corridor preference:
            out[li] = match (col, &assign[li]) {
                (Some((v, c)), Some(a)) => {
                    let fr = eff_by_id.get(&lines[li].from);
                    let tr = eff_by_id.get(&lines[li].to);
                    if let (Some(fr), Some(tr)) = (fr, tr) {
                        let (e1, e2) = (coord(*fr, a.from_edge), coord(*tr, a.to_edge));
                        let (lo, hi) = (e1.min(e2), e1.max(e2));
                        if c >= lo + GRID_STEP && c <= hi - GRID_STEP {
                            Some((v, c))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                }
                _ => None,
            };
        }
    }
    out
}

/// One line's edge assignment: the edge its `from` end leaves on and
/// the edge its `to` end lands on (the indices of the router's edge
/// convention: 0 = left, 1 = right, 2 = top, 3 = bottom).
#[derive(Clone, Copy, PartialEq, Eq)]
struct Assign {
    from_edge: usize,
    to_edge: usize,
}

/// The per-line edge assignments, the topologically dashed flags and
/// the **slot order keys** — `None` for a line without a shape (a
/// missing endpoint rectangle or a self-loop).
///
/// The assignment comes **only** from the slot planning (the
/// virtual-line approach — [doc/PLAN_VIRTUAL_LINE_ROUTING.md](../../doc/PLAN_VIRTUAL_LINE_ROUTING.md)):
/// an active line's edge is where its clamped **temporary line**
/// crosses the rectangle's boundary — the derivation, step 2 only, no
/// topology exit-edge invariant and no per-line fallback (a temporary
/// line that moves until it leaves through a different edge is
/// fine). The [`crate::topology`] plan still runs first, but only its
/// planarity decision stands (the dashed flags, and the active mask);
/// its exit edges are planning geometry inside the topology, not the
/// routed edges. When the planning fails for the whole document (the
/// clamp contradiction or an underivable exit — the safety net),
/// today's behavior stands: the center-line exit edges and the
/// [`topology::slot_projection`] order (the `None` keys). Computed
/// from the **base** geometry (the user-selected sizes), so nothing
/// flips because of the router's own extension: stable frame to
/// frame.
fn assignments(squares: &[Rectangle], lines: &[Line]) -> (Vec<Option<Assign>>, Vec<bool>, Vec<[Option<f32>; 2]>) {
    let topo = topology::plan(squares, lines);
    let mut assign: Vec<Option<Assign>> = topo
        .assign
        .iter()
        .map(|a| a.map(|[from_edge, to_edge]| Assign { from_edge, to_edge }))
        .collect();
    let active: Vec<bool> = (0..lines.len()).map(|li| topo.assign[li].is_some() && !topo.dashed[li]).collect();
    let mut order: Vec<[Option<f32>; 2]> = vec![[None, None]; lines.len()];
    if let Some(slots) = slotplan::clamp_slots(squares, lines, &active) {
        if let Some(d) = slotplan::derive(squares, lines, &slots, &active) {
            // The derived crossings **are** the edges and the order
            // for the active lines:
            for li in 0..lines.len() {
                if !active[li] {
                    continue;
                }
                if let Some([ef, et]) = d.assign[li] {
                    assign[li] = Some(Assign { from_edge: ef, to_edge: et });
                    order[li] = d.pos[li];
                }
            }
        }
    }
    (assign, topo.dashed, order)
}

/// The **effective sizes** (the second size value every rectangle
/// stores — `Rectangle::route_size`): the user-selected size extended
/// in one direction per axis just enough to provide the connection
/// points the lines on its edges need. Recomputed from the line counts
/// every frame (`Document::reroute`) — when the extra points are not
/// needed anymore, the extension reverts to the user-selected size.
#[cfg(test)]
pub(crate) fn effective_sizes(squares: &[Rectangle], lines: &[Line]) -> Vec<egui::Vec2> {
    let (assign, _, _) = assignments(squares, lines);
    effective_sizes_from(squares, lines, &assign)
}

fn effective_sizes_from(
    squares: &[Rectangle],
    lines: &[Line],
    assign: &[Option<Assign>],
) -> Vec<egui::Vec2> {
    let pos: HashMap<u32, usize> = squares.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
    // The lines per (rectangle, edge):
    let mut counts = vec![[0_usize; 4]; squares.len()];
    for (line, a) in lines.iter().zip(assign) {
        let Some(a) = a else { continue };
        if let Some(&i) = pos.get(&line.from) {
            counts[i][a.from_edge] += 1;
        }
        if let Some(&i) = pos.get(&line.to) {
            counts[i][a.to_edge] += 1;
        }
    }
    squares
        .iter()
        .zip(&counts)
        .map(|(sq, c)| {
            // The top/bottom edges need width, the left/right ones
            // height — the extension grows the rectangle right/down
            // from its base min corner ("only in one direction").
            let need_w = needed_len(c[2].max(c[3]), sq.size.x);
            let need_h = needed_len(c[0].max(c[1]), sq.size.y);
            egui::vec2(need_w.max(sq.size.x), need_h.max(sq.size.y))
        })
        .collect()
}

/// The edge length needed to provide `count` connection points.
///
/// **Several lines on one edge are equally spaced**: the `count + 1`
/// gaps (edge → first line, line → line, …, last line → edge) are all
/// equal, and every gap a multiple of [`GRID_STEP`] — so each
/// connection point lands on the grid. The edge must therefore be
/// `GRID_STEP·(count + 1)·k` long: for `count ≥ 2` lines it extends
/// to the smallest such length at or above its current length (the
/// user-selected size is kept — this is the router's automatic
/// extension, [`effective_sizes_from`]).
///
/// A lone line (and an empty edge) keeps the middle placement — the
/// capacity rule: an edge of length `L` offers `L/GRID_STEP − 1`
/// connection points (the interior grid crossings — the corners are
/// shared by two edges and stay free), so an edge that runs out
/// extends to `GRID_STEP·(count + 1)`.
fn needed_len(count: usize, len: f32) -> f32 {
    if count >= 2 {
        // The equal spacing: the edge is (count + 1) equal gaps of a
        // grid multiple — the smallest multiple of GRID_STEP·(count+1)
        // at or above `len` (always ≥ GRID_STEP·(count+1), so the
        // capacity is covered too).
        let unit = GRID_STEP * (count as f32 + 1.0);
        unit * (len / unit).ceil().max(1.0)
    } else {
        let cap = (len / GRID_STEP).floor() as i64 - 1;
        if count as i64 > cap {
            GRID_STEP * (count as f32 + 1.0)
        } else {
            len
        }
    }
}

/// The routed shapes of a whole document, by line id (see
/// [`route_all`]).
#[derive(Clone)]
pub(crate) struct RoutePlan {
    shapes: HashMap<u32, LineShape>,
    /// The effective sizes the shapes were routed with, in `squares`
    /// order — the rectangle extension the plan assumes
    /// ([`Rectangle::route_size`], which `Document::reroute` sets from
    /// them every frame). They follow the **final** assignment: an
    /// edge swap (the edge-alternative search) moves an endpoint to a
    /// different edge, and the extension is derived from the per-edge
    /// line counts there.
    sizes: Vec<egui::Vec2>,
}

impl RoutePlan {
    /// The shape of `line` — `None` when the line has no shape (a
    /// missing endpoint rectangle or a self-loop).
    pub(crate) fn shape_of(&self, line: &Line) -> Option<&LineShape> {
        self.shapes.get(&line.id)
    }

    /// The effective sizes the plan was routed with (see the field).
    pub(crate) fn sizes(&self) -> &[egui::Vec2] {
        &self.sizes
    }
}

/// One line endpoint's connection: the point on the rectangle's edge
/// (perpendicular to it — the stub leaves at 90°) and the first grid
/// crossing of the stub (`CLEARANCE` away from the edge), or `None`
/// when the stub does not land on a grid crossing inside the placeable
/// region (the endpoint then falls back — [`fallback_points`]).
struct Conn {
    pos: egui::Pos2,
    stub: Option<usize>,
}

/// One line endpoint's place on a (rectangle, edge) slot group: its
/// sort **key** — the **radial projection** of the center-to-center
/// segment onto the edge ([`topology::slot_projection`]: the coordinate
/// along the edge at which the center line crosses the boundary — the
/// topology's rotation order linearized at the edge, so the stubs sit
/// where the center lines actually exit and never twist; ties by the
/// line id) — the line's index and whether it is the line's `from`
/// endpoint.
type SlotEntry = ((f32, i64), usize, bool);

/// The line endpoints on every (rectangle, edge), grouped and in the
/// **slot order** — the derived boundary order of the temporary lines
/// (the slot planning's crossing coordinates, [`slotplan::derive`];
/// ties by line id). The order the equally spaced connection points
/// follow. The planning's keys stand where they exist; the endpoints
/// of the topologically dashed lines (and a failed planning) fall back
/// to the center line's crossing of the edge
/// ([`topology::slot_projection`]) — the same coordinate space.
fn slot_groups(
    squares: &[Rectangle],
    lines: &[Line],
    assign: &[Option<Assign>],
    order: &[[Option<f32>; 2]],
) -> Vec<[Vec<SlotEntry>; 4]> {
    let by_id: HashMap<u32, &Rectangle> = squares.iter().map(|s| (s.id, s)).collect();
    let pos: HashMap<u32, usize> = squares.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
    let mut groups: Vec<[Vec<SlotEntry>; 4]> = vec![Default::default(); squares.len()];
    for (li, line) in lines.iter().enumerate() {
        let Some(a) = &assign[li] else { continue };
        if let (Some(&si), Some(other)) = (pos.get(&line.from), by_id.get(&line.to)) {
            let key = (
                order[li][0].unwrap_or_else(|| topology::slot_projection(&squares[si], a.from_edge, other.center)),
                line.id as i64,
            );
            groups[si][a.from_edge].push((key, li, true));
        }
        if let (Some(&si), Some(other)) = (pos.get(&line.to), by_id.get(&line.from)) {
            let key = (
                order[li][1].unwrap_or_else(|| topology::slot_projection(&squares[si], a.to_edge, other.center)),
                line.id as i64,
            );
            groups[si][a.to_edge].push((key, li, false));
        }
    }
    // The slot order: by the derived crossing coordinate (ties by the
    // line id).
    for edges in groups.iter_mut() {
        for group in edges.iter_mut() {
            group.sort_by(|x, y| x.0.0.total_cmp(&y.0.0).then(x.0.1.cmp(&y.0.1)));
        }
    }
    groups
}

/// The connection points of every line for a given slot order: the
/// `(from, to)` [`Conn`]s, **equally spaced** along each rectangle
/// edge — the `i`-th of `n` entries on an edge sits at `i·L/(n+1)` of
/// the edge. For several lines the edge length `L` is a multiple of
/// `GRID_STEP·(n+1)` (the equal-spacing extension — [`needed_len`]):
/// every gap, line-to-line *and* line-to-edge, is an equal multiple
/// of the grid step, so every connection point lands on the grid
/// exactly. A lone line lands in the middle (`L/2`, quantized to the
/// grid). An edge that runs out of connection points was already
/// extended by [`effective_sizes_from`].
fn connection_points_from(
    groups: &[[Vec<SlotEntry>; 4]],
    eff_rects: &[egui::Rect],
    n_lines: usize,
) -> Vec<(Option<Conn>, Option<Conn>)> {
    let mut conns: Vec<(Option<Conn>, Option<Conn>)> =
        (0..n_lines).map(|_| (None, None)).collect();
    for (si, edges) in groups.iter().enumerate() {
        for (edge, group) in edges.iter().enumerate() {
            let n = group.len();
            if n == 0 {
                continue;
            }
            let r = eff_rects[si];
            let len = edge_length(r, edge);
            let start = edge_start(r, edge);
            let normal = edge_normal(edge);
            for (slot, &(_, li, is_from)) in group.iter().enumerate() {
                // The even distribution: i·L/(n+1), quantized to the
                // grid, clamped into the interior connection points
                // [GRID_STEP, len − GRID_STEP] (the defensive clamp —
                // `effective_sizes_from` guarantees the fit).
                let offset = quantize((slot + 1) as f32 * len / (n as f32 + 1.0))
                    .clamp(GRID_STEP, (len - GRID_STEP).max(GRID_STEP));
                let p = point_on_edge(start, edge, offset);
                let conn = Conn {
                    pos: p,
                    stub: stub_node(p + normal * GRID_STEP),
                };
                let entry = &mut conns[li];
                if is_from {
                    entry.0 = Some(conn);
                } else {
                    entry.1 = Some(conn);
                }
            }
        }
    }
    conns
}

/// The per-gap **slot structure** ([`best_order`]'s search space and
/// [`routing_order`]'s third key): per line, the gap's canonical
/// (corner, edge) pair and the line's connection coordinate on the
/// gap's canonical edge — `None` for the lines that ride no gap stack
/// (the ungrouped ones, the topologically dashed, the incomplete). The
/// grouping matches [`corridor_targets`] exactly — the same lines, the
/// same gaps:
fn gap_slots(
    lines: &[Line],
    assign: &[Option<Assign>],
    topo_dashed: &[bool],
    conns: &[(Option<Conn>, Option<Conn>)],
    eff_by_id: &HashMap<u32, egui::Rect>,
) -> Vec<Option<([(f32, f32, usize); 2], f32)>> {
    let mut slots: Vec<Option<([(f32, f32, usize); 2], f32)>> = vec![None; lines.len()];
    for li in 0..lines.len() {
        if topo_dashed[li] {
            continue;
        }
        let Some(a) = &assign[li] else { continue };
        // Only the lines on facing edges join a gap stack:
        if !matches!(
            (a.from_edge, a.to_edge),
            (0, 1) | (1, 0) | (2, 3) | (3, 2)
        ) {
            continue;
        }
        let (Some(fr), Some(tr)) =
            (eff_by_id.get(&lines[li].from), eff_by_id.get(&lines[li].to))
        else {
            continue;
        };
        let mut ends = [
            (fr.min.x, fr.min.y, a.from_edge),
            (tr.min.x, tr.min.y, a.to_edge),
        ];
        ends.sort_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then(a.1.total_cmp(&b.1))
                .then(a.2.cmp(&b.2))
        });
        // The canonical edge: the facing edge of the gap's
        // smaller-corner rectangle. The line's connection on it —
        // exactly one of its two ends sits there (the endpoints are
        // on different rectangles):
        let from_canon = (fr.min.x, fr.min.y, a.from_edge) == ends[0];
        let conn = if from_canon { &conns[li].0 } else { &conns[li].1 };
        let Some(pos) = conn.as_ref().map(|c| c.pos) else {
            continue;
        };
        // The run axis: left/right edges stack along y, top/bottom
        // along x:
        let coord = if ends[0].2 < 2 { pos.y } else { pos.x };
        slots[li] = Some((ends, coord));
    }
    slots
}

/// The **routing order** — the lines of each corridor gap routed
/// **together** (the gap's canonical order), the least-free line of a
/// gap first, then the topology's slot order within the gap; a
/// function of the document's geometry alone (never of the line ids'
/// creation order), so the whole plan is **order independent**: the
/// same rectangles and lines route the same way whichever order they
/// were created in.
///
/// The per-line key, in order:
///
/// 1. **The corridor gap** — ungrouped lines first (they ride no
///    stack), then the lines of each gap (the same pair of facing
///    edges — [`corridor_targets`]) in the gap's canonical order (the
///    two endpoints' corner-and-edge, sorted — geometry, not ids),
///    **contiguously**: a gap's lines route together as one block.
///    The gap contiguity is what the reported squares.svg v4 taught:
///    with the freedom pass on top, the most route-flexible line of a
///    gap (the 3→1 line whose every free route bends 4 times around
///    the moved rectangle) sorted behind its own slot neighbour and
///    out of the gap's block — and its stub pocket, which the
///    neighbour's run walls in, went dashed. Freedom measures the
///    *route*, not the *stub*: the stub's exposure to the neighbours'
///    runs is what needs the gap's block.
/// 2. **Routing freedom within the gap** — the bends of the line's
///    route in the *empty* grid (the rectangles' keep-outs only, no
///    other lines; one A* per line). The straightest line of a gap
///    claims its block's grid first: a line whose free route is
///    straight (0 bends) has **no detour room** — its stub sits
///    exactly where a detour around the blocking rectangle must turn
///    (the stub is `CLEARANCE` out of the edge, the keep-out boundary
///    `CLEARANCE` out — the same column). Under the old id order the
///    earliest-created lines kept the grid and later ones fell back
///    dashed even though a larger routable subset existed (the first
///    reported squares.svg: 2 solid lines instead of 5).
/// 3. **The slot order within the gap** — the topology's boundary
///    order of the connection points on the gap's canonical edge (the
///    run coordinate of the connection on that edge), ascending — the
///    **base order** [`best_order`] refines: a gap whose lines all
///    stay near their slots routes fine in this direction, but a gap
///    whose corridor-preferred routes wall a slot neighbour's stub in
///    (the reported squares.svg v2/v3: the upper line's boundary-row
///    run seals the lower line's stub pocket) routes better with the
///    direction **flipped** — which one, no single geometric rule can
///    say, so [`best_order`] simply tries both per gap and keeps the
///    plan that dashes the fewest lines.
///
/// Ties fall through to the connection points' geometry (the `from`
/// point, the `to` point), so even a document whose line ids are
/// permuted routes the same — the slot order's own id tie-break for
/// collinear center lines lives in the topology ([`crate::topology`])
/// and is the only place the ids still matter. Lines without an
/// assignment or connection (a missing endpoint rectangle, a
/// self-loop, an off-grid stub), the topologically dashed ones, and
/// lines with no free route sort last — the pass skips or dashes them
/// either way.
fn routing_order(
    lines: &[Line],
    assign: &[Option<Assign>],
    topo_dashed: &[bool],
    conns: &[(Option<Conn>, Option<Conn>)],
    eff_rects: &[egui::Rect],
    slots: &[Option<([(f32, f32, usize); 2], f32)>],
) -> Vec<usize> {
    // 1. The free-space bend counts — one A* per line on a grid with
    //    the rectangles only (nothing is ever marked on it, so every
    //    count is against the empty grid):
    let mut free = RoutingGrid::new(eff_rects);
    let mut bends = vec![usize::MAX; lines.len()];
    for li in 0..lines.len() {
        if topo_dashed[li] {
            continue; // it never rides the grid — its order is moot
        }
        let Some(a) = &assign[li] else { continue };
        let (Some(cf), Some(ct)) = (conns[li].0.as_ref(), conns[li].1.as_ref()) else {
            continue;
        };
        let (Some(s), Some(t)) = (cf.stub, ct.stub) else {
            continue;
        };
        if !free.is_free(s) || !free.is_free(t) {
            continue; // not even the empty grid leaves the stubs free
        }
        let start_dir = edge_stub_dir(a.from_edge);
        let goal_dir = opposite_dir(edge_stub_dir(a.to_edge));
        // No stub guard: the guard only breaks ties between equal-bend
        // routes, so the bend *count* of the route it returns is the
        // same either way.
        if let Some(path) = free.find_path(s, t, start_dir, goal_dir, None, &[]) {
            bends[li] = free_bends(&path, &free, start_dir, goal_dir);
        }
    }
    // 2. The order: the gap structure first (the gap's canonical ends —
    //    contiguous gaps in the canonical order: a gap's lines route
    //    together, the freedom pass never splits a gap — then the
    //    freedom within the gap, then the slot coordinate), then the
    //    geometry:
    let geom = |li: usize| -> [f32; 4] {
        match (&conns[li].0, &conns[li].1) {
            (Some(cf), Some(ct)) => [cf.pos.x, cf.pos.y, ct.pos.x, ct.pos.y],
            _ => [f32::MAX; 4],
        }
    };
    let mut order: Vec<usize> = (0..lines.len()).collect();
    order.sort_by(|&x, &y| {
        // 1. The gap structure: ungrouped lines first (they ride no
        //    stack), then the lines of each gap in the gap's canonical
        //    order — contiguous, so the slot-direction search sees
        //    every gap as one run:
        let gap = match (&slots[x], &slots[y]) {
            (None, None) => std::cmp::Ordering::Equal,
            (None, Some(_)) => std::cmp::Ordering::Less,
            (Some(_), None) => std::cmp::Ordering::Greater,
            (Some((ex, _)), Some((ey, _))) => {
                let mut ord = std::cmp::Ordering::Equal;
                for i in 0..2 {
                    ord = ex[i]
                        .0
                        .total_cmp(&ey[i].0)
                        .then(ex[i].1.total_cmp(&ey[i].1))
                        .then(ex[i].2.cmp(&ey[i].2));
                    if ord != std::cmp::Ordering::Equal {
                        break;
                    }
                }
                ord
            }
        };
        // 2. The routing freedom within the gap (the bends of the free
        //    route — the straightest line claims its gap's grid first),
        //    then 3. the slot order within the gap:
        gap.then_with(|| bends[x].cmp(&bends[y]))
            .then_with(|| match (&slots[x], &slots[y]) {
                (Some((_, sx)), Some((_, sy))) => sx.total_cmp(sy),
                _ => std::cmp::Ordering::Equal,
            })
            // 4. The connection points' geometry:
            .then_with(|| {
                let (gx, gy) = (geom(x), geom(y));
                (0..4)
                    .map(|i| gx[i].total_cmp(&gy[i]))
                    .find(|&c| c != std::cmp::Ordering::Equal)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });
    order
}

/// The most grid lines up to how many gaps a document has: at most
/// `2^SLOT_DIRECTION_SEARCH_GAPS` candidate orders are evaluated
/// exhaustively — beyond that the search degrades to the base order
/// plus one flip per gap (the passes are full routing runs, so the
/// bound keeps a pathological document's `route_all` bounded).
const SLOT_DIRECTION_SEARCH_GAPS: usize = 6;

/// The **slot-direction search** — the refinement of [`routing_order`]'s
/// base order that makes the plan robust without a single geometric
/// rule for the within-gap direction: the base order sorts each gap's
/// lines by their slot coordinate ascending, but which direction a gap
/// actually wants depends on the whole layout — a gap whose lines stay
/// near their slots routes fine either way (the earlier reported
/// layouts), a gap whose corridor-preferred routes wall a slot
/// neighbour's stub in wants the direction **flipped** (the reported
/// squares.svg v2: the 1→2 line's keep-out-hugging route above the
/// blocking rectangle plus the neighbouring gap's run below it island
/// the 2→1 line's stub; v3: the upper 3→1 line's boundary-row run
/// seals the lower line's stub pocket) — and a gap whose reverse
/// direction would wall the *first* slot's stub in wants ascending
/// (the second reported layout's long diagonal gap: its 2→1 line's
/// run under the topmost slot plus the third rectangle's marks island
/// that stub). No local geometric feature separates the three cases,
/// so the search simply tries them: every multi-line gap in the base
/// order contributes one bit (its lines' run reversed or not), each
/// combination is evaluated with a full simulated routing pass (the
/// corridors re-simulated for the candidate order, exactly as
/// [`route_uncached`] runs them), and the combination routing the most
/// lines solid wins.
///
/// Purely geometry-driven — the same document always evaluates the
/// same candidates in the same order and picks the same winner, so the
/// plan stays **order independent** — and conservative: ties (and the
/// all-solid base plan, the common case) keep the base order and its
/// asserted routes unchanged, so the search only ever kicks in where
/// it saves a line.
fn best_order(
    lines: &[Line],
    assign: &[Option<Assign>],
    topo_dashed: &[bool],
    conns: &[(Option<Conn>, Option<Conn>)],
    eff_rects: &[egui::Rect],
    eff_by_id: &HashMap<u32, egui::Rect>,
    order: &[usize],
    slots: &[Option<([(f32, f32, usize); 2], f32)>],
) -> Vec<usize> {
    // The multi-line gaps' runs in the base order: contiguous, sharing
    // the gap's canonical ends — the sort guarantees the contiguity:
    let mut runs: Vec<(usize, usize)> = Vec::new(); // (start, len)
    let mut i = 0;
    while i < order.len() {
        let key = slots[order[i]].as_ref().map(|(e, _)| *e);
        let mut j = i + 1;
        if let Some(k) = key {
            while j < order.len() && slots[order[j]].as_ref().map(|(e, _)| *e) == Some(k) {
                j += 1;
            }
        }
        if j - i >= 2 {
            runs.push((i, j - i));
        }
        i = j;
    }
    if runs.is_empty() {
        return order.to_vec();
    }
    // The candidate masks, ascending — mask 0 (the base order) first,
    // so a tie keeps it:
    let candidates: Vec<u64> = if runs.len() <= SLOT_DIRECTION_SEARCH_GAPS {
        (0..1u64 << runs.len()).collect()
    } else {
        let mut c = vec![0u64];
        c.extend((0..runs.len()).map(|r| 1u64 << r));
        c
    };
    let mut best_dashed = usize::MAX;
    let mut best: Option<Vec<usize>> = None;
    for mask in candidates {
        let mut cand = order.to_vec();
        for (r, &(start, len)) in runs.iter().enumerate() {
            if mask & (1 << r) != 0 {
                cand[start..start + len].reverse();
            }
        }
        // The simulated pass — the grid decisions of [`route_pass`]
        // exactly (the corridors re-simulated for the candidate, as the
        // real pipeline does):
        let corridors =
            corridor_targets(lines, assign, topo_dashed, eff_by_id, eff_rects, conns, &cand);
        let mut grid = RoutingGrid::new(eff_rects);
        let mut dashed = 0;
        for &li in &cand {
            let Some(a) = &assign[li] else { continue };
            if topo_dashed[li] {
                continue; // it never rides the grid — its outcome is fixed
            }
            let (Some(cf), Some(ct)) = (conns[li].0.as_ref(), conns[li].1.as_ref()) else {
                continue;
            };
            if eff_by_id.get(&lines[li].from).is_none() || eff_by_id.get(&lines[li].to).is_none()
            {
                continue;
            }
            // The stub guard — exactly as the real pass charges it:
            let guard = stub_guard(lines, assign, topo_dashed, conns, li);
            let route = match (cf.stub, ct.stub) {
                (Some(s), Some(t)) if grid.is_free(s) && grid.is_free(t) => grid.find_path(
                    s,
                    t,
                    edge_stub_dir(a.from_edge),
                    opposite_dir(edge_stub_dir(a.to_edge)),
                    corridors[li],
                    &guard,
                ),
                _ => None,
            };
            match route {
                Some(path) => grid.mark(&path),
                None => dashed += 1,
            }
        }
        if dashed < best_dashed {
            best_dashed = dashed;
            best = Some(cand);
            if dashed == 0 {
                break; // the base order (mask 0) wins every tie — stop
            }
        }
    }
    best.unwrap_or_else(|| order.to_vec())
}
fn free_bends(path: &[usize], grid: &RoutingGrid, start_dir: usize, goal_dir: usize) -> usize {
    let mut bends = 0;
    let mut prev = start_dir;
    for w in path.windows(2) {
        let d = grid.node_pos(w[1]) - grid.node_pos(w[0]);
        let dir = if d.x > 0.0 {
            0
        } else if d.x < 0.0 {
            1
        } else if d.y > 0.0 {
            2
        } else {
            3
        };
        if dir != prev {
            bends += 1;
            prev = dir;
        }
    }
    if goal_dir != prev {
        bends += 1;
    }
    bends
}

/// The routing pass: the A* route per line in the **routing order**
/// ([`routing_order`] as refined by [`best_order`]) over the
/// [`RoutingGrid`] with the given
/// connection points and corridor lines — each routed line marks its
/// crossings as occupied, so later lines never cross, overlap or touch
/// it. The grid arrives **pre-marked with the predicted track
/// assignment's routes** ([`crate::trackplan`]), and the predicted
/// lines' shapes are taken from `predicted` as they are — the pass
/// searches only for the lines the assignment could not place. A
/// **topologically dashed** line (the [`crate::topology`]
/// planarity decision) skips the search and takes the dashed fallback
/// directly; a line without a valid grid route (a blocked or occupied
/// stub crossing, or no path) gets it too ([`fallback_points`]) — it
/// still connects its two rectangles, just not on the grid.
fn route_pass(
    lines: &[Line],
    assign: &[Option<Assign>],
    topo_dashed: &[bool],
    eff_by_id: &HashMap<u32, egui::Rect>,
    conns: &[(Option<Conn>, Option<Conn>)],
    corridors: &[Option<(bool, f32)>],
    order: &[usize],
    predicted: &HashMap<u32, LineShape>,
    mut grid: RoutingGrid,
) -> HashMap<u32, LineShape> {
    let mut shapes = HashMap::new();
    // The routing order: least routing freedom first — a function of
    // the geometry alone, so the plan is order independent.
    for &li in order {
        let line = &lines[li];
        // The predicted line: its track-assigned shape is committed —
        // its crossings are already marked on the grid:
        if let Some(shape) = predicted.get(&line.id) {
            shapes.insert(line.id, shape.clone());
            continue;
        }
        let Some(a) = &assign[li] else { continue };
        let (Some(cf), Some(ct)) = (conns[li].0.as_ref(), conns[li].1.as_ref()) else {
            continue;
        };
        // The topologically dashed line: no grid route exists for it in
        // any non-crossing plan — the dashed fallback connects its
        // connection points directly:
        if topo_dashed[li] {
            shapes.insert(
                line.id,
                LineShape {
                    points: fallback_points(cf.pos, ct.pos, None),
                    dashed: true,
                },
            );
            continue;
        }
        if eff_by_id.get(&line.from).is_none() || eff_by_id.get(&line.to).is_none() {
            continue;
        }
        // The stub directions: the from stub leaves its edge outward
        // (`start_dir`), the arriving route meets the `to` stub head
        // on (`goal_dir` — the stub's own direction reversed):
        let start_dir = edge_stub_dir(a.from_edge);
        let goal_dir = opposite_dir(edge_stub_dir(a.to_edge));
        // The line's corridor line — where its bends sit (the equal
        // spacing inside the gap between the two facing edges):
        let corridor = corridors[li];
        // The stub guard: among the routes that tie on bends and
        // corridor distance, the one that steers clear of the other
        // lines' stub mouths wins (see [`stub_guard`]):
        let guard = stub_guard(lines, assign, topo_dashed, conns, li);
        let route = match (cf.stub, ct.stub) {
            (Some(s), Some(t)) if grid.is_free(s) && grid.is_free(t) => {
                grid.find_path(s, t, start_dir, goal_dir, corridor, &guard)
            }
            _ => None,
        };
        let shape = match route {
            Some(path) => {
                let mut pts = vec![cf.pos];
                pts.extend(path.iter().map(|&n| grid.node_pos(n)));
                pts.push(ct.pos);
                // The routed line occupies every crossing it touches
                // (stubs included — they are the path's ends).
                grid.mark(&path);
                LineShape {
                    points: compress(pts),
                    dashed: false,
                }
            }
            None => LineShape {
                points: fallback_points(cf.pos, ct.pos, corridor),
                dashed: true,
            },
        };
        shapes.insert(line.id, shape);
    }
    shapes
}

/// Route every line of the document — the whole routing pipeline (the
/// module docs above): the **topology** assignment ([`crate::topology`]
/// — the center-line exit edges and the topologically dashed lines),
/// the effective sizes (the automatic rectangle extension — capacity
/// and equal spacing), the equally spaced connection points **in the
/// topology's order**, and the A* route per line in the
/// **routing order** ([`routing_order`] — each corridor gap's lines
/// routed together in the gap's canonical order, the least-free line
/// of a gap first, then the slot order within the gap — refined by the
/// [slot-direction search](best_order), the combination that routes
/// the most lines solid winning; a function of the geometry alone, so
/// the plan is **order independent**) over the
/// [`RoutingGrid`] (each routed line marks its crossings as occupied,
/// so later lines never cross, overlap or touch it), each A* charged
/// the **stub guard** ([`stub_guard`]) so no route walls another
/// line's stub in to hug its corridor column.
///
/// A line without a valid grid route (a blocked or occupied stub
/// crossing, or no path) — or a topologically dashed one — gets the
/// dashed fallback shape instead ([`fallback_points`]): it still
/// connects its two rectangles, just not on the grid.
///
/// The returned plan carries the **effective sizes** it was routed with
/// ([`RoutePlan::sizes`]) — the extension follows the topology's
/// assignment — and `Document::reroute` renders them every frame.
///
/// The Line tool's preview runs the same pipeline with the candidate
/// line appended (id `u32::MAX` — it routes in the freedom order like
/// any other line), so the preview shows
/// the route (and any rectangle extension) the commit will produce.
///
/// The result is **memoized** per document (see [`ROUTE_MEMO`]): the
/// app asks for the routes far more often than the document changes.
pub(crate) fn route_all(squares: &[Rectangle], lines: &[Line]) -> RoutePlan {
    if let Some(plan) = memo_get(squares, lines) {
        return plan;
    }
    let plan = route_uncached(squares, lines);
    memo_put(squares, lines, plan.clone());
    plan
}

/// One routed document in the [`route_all`] memo: the exact inputs it
/// was routed from and the plan they produced.
struct RouteMemo {
    squares: Vec<Rectangle>,
    lines: Vec<Line>,
    plan: RoutePlan,
}

thread_local! {
    /// The [`route_all`] memo — at most two routed documents, so the
    /// render path and the Line tool's preview (the candidate line
    /// appended) alternate per frame and both stay warm. `route_all`
    /// is a pure function of the rectangles and the lines, and the app
    /// asks it far more often than the document changes — the
    /// Delete/Color tool's line hit test on every pointer move, the
    /// Line tool's preview on every hover frame — so an unchanged
    /// document answers from the memo instead of re-routing. The match
    /// is an exact field comparison (no hash collisions possible), and
    /// the colors and the router's own extension values are part of
    /// it, so anything a render reads invalidates the entry: the memo
    /// can only ever serve a plan the uncached pipeline produces.
    static ROUTE_MEMO: RefCell<Vec<RouteMemo>> = const { RefCell::new(Vec::new()) };
}

/// The memo hit for `(squares, lines)` — the cached plan, or `None`.
fn memo_get(squares: &[Rectangle], lines: &[Line]) -> Option<RoutePlan> {
    ROUTE_MEMO.with(|memo| {
        memo.borrow()
            .iter()
            .find(|m| m.squares.as_slice() == squares && m.lines.as_slice() == lines)
            .map(|m| m.plan.clone())
    })
}

/// Store `(squares, lines, plan)` in the memo — dropping an older
/// entry for the same document and keeping at most two.
fn memo_put(squares: &[Rectangle], lines: &[Line], plan: RoutePlan) {
    ROUTE_MEMO.with(|memo| {
        let mut memo = memo.borrow_mut();
        memo.retain(|m| !(m.squares.as_slice() == squares && m.lines.as_slice() == lines));
        memo.push(RouteMemo {
            squares: squares.to_vec(),
            lines: lines.to_vec(),
            plan,
        });
        if memo.len() > 2 {
            memo.remove(0);
        }
    });
}

/// The routing pipeline, uncached — see [`route_all`].
fn route_uncached(squares: &[Rectangle], lines: &[Line]) -> RoutePlan {
    // 1. The topology (the planarity decision) and the slot planning
    //    (the derived edges and slot order — the virtual-line
    //    approach):
    let (assign, topo_dashed, order) = assignments(squares, lines);
    // 2. The effective sizes (the automatic extension from the
    //    topology's per-edge line counts):
    let eff = effective_sizes_from(squares, lines, &assign);
    let eff_rects: Vec<egui::Rect> = squares
        .iter()
        .zip(&eff)
        .map(|(sq, e)| egui::Rect::from_min_size(sq.base_rect().min, *e))
        .collect();
    let eff_by_id: HashMap<u32, egui::Rect> = squares
        .iter()
        .zip(&eff_rects)
        .map(|(sq, r)| (sq.id, *r))
        .collect();
    // 3. The connection points: the slot planning's order, equally
    //    spaced:
    let groups = slot_groups(squares, lines, &assign, &order);
    let conns = connection_points_from(&groups, &eff_rects, lines.len());
    // 3b. The slot structure (the gap's canonical ends and the slot
    //    coordinates — shared by the routing order, the corridors and
    //    the track assignment):
    let slots = gap_slots(lines, &assign, &topo_dashed, &conns, &eff_by_id);
    // 4. The routing order — least routing freedom first, then the
    //    slot order within each corridor gap, refined by the
    //    slot-direction search (each gap's lines' run reversed or
    //    not, the combination routing the most lines solid wins); a
    //    function of the geometry alone, so the plan is order
    //    independent:
    let base_order = routing_order(
        lines,
        &assign,
        &topo_dashed,
        &conns,
        &eff_rects,
        &slots,
    );
    let order = best_order(
        lines,
        &assign,
        &topo_dashed,
        &conns,
        &eff_rects,
        &eff_by_id,
        &base_order,
        &slots,
    );
    // 5. The per-line corridor lines — the centered stack of the lines'
    //    bend corridors inside each pair's gap (simulated per group);
    //    the lines on non-facing edges and the topologically dashed
    //    ones have none:
    let corridors = corridor_targets(
        lines,
        &assign,
        &topo_dashed,
        &eff_by_id,
        &eff_rects,
        &conns,
        &order,
    );
    // 5b. The routing pass — the proven A* pipeline first, over an
    //    empty grid, no prediction:
    let mut shapes = route_pass(
        lines,
        &assign,
        &topo_dashed,
        &eff_by_id,
        &conns,
        &corridors,
        &order,
        &HashMap::new(),
        RoutingGrid::new(&eff_rects),
    );
    // 5c. The predictive track assignment as a **repair layer**
    //    (doc/PLAN_TRACK_ASSIGNMENT.md): only if the A* pass left a
    //    line dashed, the gap lines' bends are placed without any
    //    search — pass 1 corridor-aimed, pass 2 outward nesting (see
    //    [`crate::trackplan::predict`]), all-or-nothing over a fresh
    //    grid — and the predicted plan replaces the A* one only where
    //    it routes **strictly fewer** lines dashed. A layout the A*
    //    pass routes solid keeps its plan untouched, so the prediction
    //    can never regress a working document:
    if shapes.values().any(|s| s.dashed) {
        let (gap_lines, mouths) =
            track_inputs(lines, &assign, &topo_dashed, &conns, &eff_by_id, &slots, &corridors);
        let (predicted, grid) = trackplan::predict(&eff_rects, &gap_lines, &mouths);
        if !predicted.is_empty() {
            let repaired = route_pass(
                lines,
                &assign,
                &topo_dashed,
                &eff_by_id,
                &conns,
                &corridors,
                &order,
                &predicted,
                grid,
            );
            let dashed_of = |m: &HashMap<u32, LineShape>| m.values().filter(|s| s.dashed).count();
            if dashed_of(&repaired) < dashed_of(&shapes) {
                shapes = repaired;
            }
        }
    }
    // 5d. The **rescue pass** — lines still dashed may be dashed by a
    // routing-order artifact, not by blocked geometry: a line whose
    // only routes are long detours (its stubs sit in a pocket the
    // keep-outs seal — the elongated layout's 2→3 line, whose gap the
    // rectangle extension pinched to the width of one grid step) sorts
    // last by the gap's canonical ends, and the earlier lines' runs
    // wall its detours in — on a fresh grid the line routes fine (the
    // dashed line's own routes are the detours the others took). The
    // rescue reroutes on a fresh grid with the **dashed lines first**
    // (line-id order), the rest in the routing order: the dashed lines
    // claim the grid before the runs that sealed them. Deterministic
    // (the dashed set and both orders are functions of the geometry
    // and the ids), and strictly-fewer-dashed replaces — the rescue
    // can never regress a working plan (the pattern of the track
    // repair above):
    if shapes.values().any(|s| s.dashed) {
        let dashed_set: std::collections::HashSet<u32> = shapes
            .iter()
            .filter(|(_, s)| s.dashed)
            .map(|(id, _)| *id)
            .collect();
        let mut rescue_order: Vec<usize> = (0..lines.len())
            .filter(|&li| !topo_dashed[li] && dashed_set.contains(&lines[li].id))
            .collect();
        rescue_order.sort_by_key(|&li| lines[li].id);
        let in_rescue: std::collections::HashSet<usize> = rescue_order.iter().copied().collect();
        rescue_order.extend(
            order
                .iter()
                .copied()
                .filter(|&li| !in_rescue.contains(&li)),
        );
        let corridors = corridor_targets(
            lines,
            &assign,
            &topo_dashed,
            &eff_by_id,
            &eff_rects,
            &conns,
            &rescue_order,
        );
        let rescued = route_pass(
            lines,
            &assign,
            &topo_dashed,
            &eff_by_id,
            &conns,
            &corridors,
            &rescue_order,
            &HashMap::new(),
            RoutingGrid::new(&eff_rects),
        );
        let dashed_of = |m: &HashMap<u32, LineShape>| m.values().filter(|s| s.dashed).count();
        if dashed_of(&rescued) < dashed_of(&shapes) {
            shapes = rescued;
        }
    }
    RoutePlan { shapes, sizes: eff }
}

/// The track assignment's inputs (see [`crate::trackplan`]): the gap
/// lines — the lines on a pair of opposing edges, with their canonical
/// end, slot coordinate, candidate-range geometry and **corridor line**
/// (the track they aim for — the centered stack's column/row) — and
/// every grid-riding line's stub mouths (the crossings no predicted leg
/// may touch). The lines the conversion skips (the topologically dashed,
/// the non-facing, the incomplete) ride the A* pass instead.
fn track_inputs(
    lines: &[Line],
    assign: &[Option<Assign>],
    topo_dashed: &[bool],
    conns: &[(Option<Conn>, Option<Conn>)],
    eff_by_id: &HashMap<u32, egui::Rect>,
    slots: &[Option<([(f32, f32, usize); 2], f32)>],
    corridors: &[Option<(bool, f32)>],
) -> (Vec<trackplan::GapLine>, Vec<trackplan::StubMouth>) {
    let mut gap_lines = Vec::new();
    let mut mouths = Vec::new();
    for li in 0..lines.len() {
        if topo_dashed[li] {
            continue;
        }
        let Some(a) = &assign[li] else { continue };
        let (Some(cf), Some(ct)) = (conns[li].0.as_ref(), conns[li].1.as_ref()) else {
            continue;
        };
        let (Some(fs), Some(ts)) = (cf.stub, ct.stub) else {
            continue;
        };
        mouths.push(trackplan::StubMouth { node: fs, line: lines[li].id });
        mouths.push(trackplan::StubMouth { node: ts, line: lines[li].id });
        // Only the lines on a pair of opposing edges ride a track:
        if !matches!(
            (a.from_edge, a.to_edge),
            (0, 1) | (1, 0) | (2, 3) | (3, 2)
        ) {
            continue;
        }
        let (Some(fr), Some(tr)) =
            (eff_by_id.get(&lines[li].from), eff_by_id.get(&lines[li].to))
        else {
            continue;
        };
        let Some((ends, coord)) = slots[li] else {
            continue;
        };
        // The canonical edge: the facing edge of the gap's
        // smaller-corner rectangle (the same pick as [`gap_slots`]):
        let from_canon = (fr.min.x, fr.min.y, a.from_edge) == ends[0];
        let (cr, ce, co, oe) = if from_canon {
            (fr, a.from_edge, tr, a.to_edge)
        } else {
            (tr, a.to_edge, fr, a.from_edge)
        };
        // The canonical edge's coordinate and the outward direction
        // (the edge-index convention: 0 = left, 1 = right, 2 = top,
        // 3 = bottom):
        let (canon_axis, outward) = match ce {
            0 => (cr.min.x, -1.0),
            1 => (cr.max.x, 1.0),
            2 => (cr.min.y, -1.0),
            _ => (cr.max.y, 1.0),
        };
        let far_axis = match oe {
            0 => co.min.x,
            1 => co.max.x,
            2 => co.min.y,
            _ => co.max.y,
        };
        gap_lines.push(trackplan::GapLine {
            id: lines[li].id,
            canon_end: ends[0],
            canon_coord: coord,
            vertical: ce < 2,
            canon_axis,
            outward,
            far_axis,
            // The line's corridor line — the track the candidate
            // enumeration aims for (a gap line always has one: the
            // facing edges guarantee a stack):
            ideal: corridors[li].map(|(_, c)| c),
            from_pos: cf.pos,
            from_stub: fs,
            to_pos: ct.pos,
            to_stub: ts,
        });
    }
    (gap_lines, mouths)
}

/// The **fallback** shape's points: the shortest direct connection
/// between the two connection points when no valid grid route exists —
/// the straight segment when they share a row or column, otherwise the
/// Z-shape with **both bends on the line's corridor line** (the same
/// place the solid route's bends sit — the equal spacing inside the
/// facing edges' gap; the dashed line does not have to follow the
/// grid). The result is drawn dashed (the user's choice for the
/// unroutable case).
pub(crate) fn fallback_points(
    from: egui::Pos2,
    to: egui::Pos2,
    corridor: Option<(bool, f32)>,
) -> Vec<egui::Pos2> {
    let aligned = (from.x - to.x).abs() < EPS || (from.y - to.y).abs() < EPS;
    let mut pts = vec![from];
    if aligned {
        pts.push(to);
        return pts;
    }
    match corridor {
        // The Z-shape: run to the corridor line, cross it, run to the
        // other connection point — both bends on the corridor line:
        Some((true, c)) => {
            pts.push(egui::pos2(c, from.y));
            pts.push(egui::pos2(c, to.y));
        }
        Some((false, c)) => {
            pts.push(egui::pos2(from.x, c));
            pts.push(egui::pos2(to.x, c));
        }
        // No corridor line (a line on non-facing edges, or a
        // topologically dashed one — it has no gap stack): the
        // single corner on the dominant axis:
        None => {
            let corner = if (from.x - to.x).abs() >= (from.y - to.y).abs() {
                egui::pos2(to.x, from.y)
            } else {
                egui::pos2(from.x, to.y)
            };
            pts.push(corner);
        }
    }
    pts.push(to);
    // A zero-length leg (the corridor line on a connection point) would
    // leave a duplicate point:
    pts.dedup();
    pts
}

/// Compress a polyline: drop duplicate points and the middle point of
/// three collinear ones (not a bend — the route runs straight through
/// it). The coordinates are grid multiples (f32-exact), so the cross
/// product is exactly 0 for collinear runs.
pub(crate) fn compress(pts: Vec<egui::Pos2>) -> Vec<egui::Pos2> {
    let mut out: Vec<egui::Pos2> = Vec::with_capacity(pts.len());
    for p in pts {
        let n = out.len();
        if n > 0 {
            let last = out[n - 1];
            if (last.x - p.x).abs() < EPS && (last.y - p.y).abs() < EPS {
                continue;
            }
            if n >= 2 {
                let a = out[n - 2];
                let cross = (last.x - a.x) * (p.y - a.y) - (last.y - a.y) * (p.x - a.x);
                if cross.abs() < EPS {
                    out[n - 1] = p;
                    continue;
                }
            }
        }
        out.push(p);
    }
    out
}

#[cfg(test)]
#[path = "../test/router_tests.rs"]
pub(crate) mod tests;

