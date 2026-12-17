//! The line router: the grid-based routing of the lines between the
//! rectangles — the [`RoutingGrid`] byte array (the routing grid lines,
//! marked unroutable where a rectangle and its keep-out spacing sit,
//! plus the per-crossing occupancy of the routed lines), the
//! connection-point layout (the even distribution along the rectangle
//! edges, with the automatic rectangle extension when an edge runs out
//! of connection points — [`effective_sizes`]), and the A* search that
//! routes every line with the least bends possible.
//!
//! # The routing rules
//!
//! - Lines follow the **routing grid**: the grid lines every
//!   [`GRID_STEP`] (5) SVG units, aligned to the world origin — a line
//!   only ever runs from one grid crossing to the next.
//! - Lines are connected between two **facing edges**: every endpoint
//!   keeps the edge its rectangle faces along the **dominant axis** of
//!   the center-to-center direction ([`from_edge_and_key`] /
//!   [`to_edge_and_key`]) — the segment leaving and arriving at a
//!   rectangle is perpendicular to its edge.
//! - Lines **never cross** and **never overlap** another line: a routed
//!   line marks every grid crossing it touches as occupied
//!   ([`RoutingGrid::crossings`]), and since every segment runs between
//!   two adjacent crossings, two lines sharing a segment would share
//!   both of its crossings — crossing exclusion rules both out.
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
//!   steps`, so the bend count dominates, the corridor-hugging distance
//!   comes next and the path length breaks the remaining ties),
//!   **perpendicular** from the rectangle edge (the stub leaves
//!   the edge at 90°), and the connection points are **equally spaced**
//!   along each edge: with several lines the gaps between the lines
//!   *and* between the lines and the edge ends are all equal grid
//!   multiples (the edge extends to make them so — see the pipeline
//!   below); a lone line lands in the middle.
//! - The line's **bends sit on its corridor line**, and the lines
//!   between one rectangle pair **stay the same distance apart along
//!   their whole paths** ([`corridor_targets`]): the corridor lines
//!   form a stack at the **connection spacing** (the distance between
//!   the connection points on the edges — the distance the lines
//!   already have in their stub sections), **centered in the facing
//!   edges' gap** (a lone line on the gap's snapped middle). Which
//!   line takes which line of the stack is chosen by simulating the
//!   candidates — the assignment where every line lands on its
//!   corridor line wins. It is a strong preference in the A* too —
//!   the bend count still dominates, but among the least-bend routes
//!   the one hugging the corridor line wins, so a route only bends off
//!   it when that line is blocked or occupied by an earlier line (then
//!   hugging the corridor line as closely as the occupancy allows).
//! - **Two lines never touch the same grid crossing** (the occupancy
//!   above), and lines never touch a rectangle's corner (a corner
//!   crossing is inside its own keep-out area).
//! - **Which line takes which (equally spaced) slot on a shared edge
//!   is free and may be reordered** to route the lines better
//!   ([`optimize_slot_orders`]): a line whose slot sits behind the
//!   legs of the lines above it can be walled in and forced into a
//!   long detour — the order is searched to minimize the total bends
//!   first, then the total length (the worst-routed line moves to
//!   each other slot, every move scored by a full re-routing over it).
//! - When no valid route exists (another rectangle or an already-routed
//!   line blocks the stub or every path), the line falls back to the
//!   **shortest direct connection** between its two connection points —
//!   drawn dashed, not following the grid ([`fallback_points`]; the
//!   Z-shape's bends sit on the corridor line, like the solid route's).
//!
//! # The pipeline ([`route_all`])
//!
//! 1. **Edge assignment** — every line's endpoints keep the **facing
//!    edges** of their rectangles ([`from_edge_and_key`] /
//!    [`to_edge_and_key`], from the *base* geometry — stable against
//!    the extension below).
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
//!    extends to `GRID_STEP·(count + 1)` — [`effective_sizes`]. The
//!    extension grows the rectangle in one direction (right/down from
//!    the base min corner) and is recomputed from the line counts
//!    every frame, so it reverts automatically when it is not needed
//!    anymore.
//! 3. **Connection points** — the lines on one edge are ordered by
//!    their other endpoint's position along it (ties by line id) and
//!    **equally spaced**: the `i`-th of `n` sits at `i·L/(n+1)` — for
//!    several lines `L` is a multiple of `GRID_STEP·(n+1)` (the
//!    equal-spacing extension above), so every gap, line-to-line and
//!    line-to-edge, is an equal grid multiple; a lone line lands in
//!    the middle (`L/2`, quantized to the grid).
//! 4. **Slot-order search** — when the baseline routing leaves lines
//!    with visibly bad routes (3+ bends, or dashed), every bad line is
//!    attacked (worst first) in three phases: it moves to each other
//!    slot on each of its edges (the other entries shift along); then
//!    — since a route threads the slots of *both* of a line's edges —
//!    it moves to a target slot on one edge *and* a target slot on the
//!    other at once; and if no move helps, the *other* lines around the
//!    bad lines are reordered. Every candidate is scored by a full
//!    re-routing ([`evaluate_slots`], over the baseline corridor lines —
//!    their geometry is slot-order-independent) and kept when it
//!    improves the overall score ([`plan_score`]: routable first, then
//!    total bends, then total length); the best is applied and the
//!    search repeats while *any* line still routes badly, within a
//!    size-aware evaluation budget ([`optimize_slot_orders`]).
//! 5. **Routing** — the lines are routed in id order with A* over the
//!    [`RoutingGrid`], preferring the route whose bends sit on the
//!    line's **corridor line** ([`corridor_targets`] — the centered
//!    stack at the connection spacing inside the facing edges' gap);
//!    each routed line marks its crossings as occupied.
//! 6. **Edge alternatives** — a line that still routes badly after the
//!    slot search (3+ bends, or dashed) may reconnect an endpoint to an
//!    edge **perpendicular** to its facing edge (never the opposite —
//!    the perpendicular ones are always closer): the whole pipeline
//!    re-runs on the trial assignment (the extension follows the swapped
//!    edges, the swapped line leaves the corridor stack), and the swap
//!    is kept only when it improves the whole plan
//!    ([`optimize_edge_alternatives`]).
//!
//! Cost: the grid is `129 × 129` crossings (the placeable region
//! `[-240, 400]²` at [`GRID_STEP`]); one [`route_all`] is
//! `O(S² + L · A*)` (S = rectangles, L = lines, A* over ≤ 66 k states —
//! the [ray-aware heuristic](heuristic) keeps the explored tie set
//! well below that bound). It runs on every SVG build, on every line
//! hit test and on every Line-tool preview change, but it is
//! **memoized** on the exact `(squares, lines)` input (a thread-local
//! entry for the two most recent documents): the app asks far more
//! often than the document changes, so an unchanged document answers
//! from the memo instead of re-routing.

use std::cell::RefCell;
use std::collections::{BinaryHeap, HashMap};

use eframe::egui;

use crate::model::{
    GRID_STEP, Line, LineShape, Rectangle, WORLD_MAX, WORLD_MIN, from_edge_and_key, quantize,
    to_edge_and_key,
};

/// The keep-out spacing around a rectangle (SVG units): a line keeps
/// this distance from every rectangle — the routing grid line one step
/// away is the closest one a routed line may use ("5 units distance
/// from a rectangle").
pub(crate) const CLEARANCE: f32 = GRID_STEP;

/// The A* bend penalty: the cost is
/// `bends × BEND_PENALTY + off-corridor distance × OFF_STEP_PENALTY +
/// steps`, so the bend count strictly dominates (a path is never
/// longer to save a bend — the largest possible step count, ~66 k, is
/// far below the penalty).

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
    fn new(rects: &[egui::Rect]) -> Self {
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
    fn is_free(&self, node: usize) -> bool {
        self.blocked[node] == 0 && self.crossings[node] == 0
    }

    /// The SVG position of the crossing `node` (`j * NODES + i`).
    fn node_pos(&self, node: usize) -> egui::Pos2 {
        let (i, j) = (node % NODES, node / NODES);
        egui::pos2(
            WORLD_MIN + i as f32 * GRID_STEP,
            WORLD_MIN + j as f32 * GRID_STEP,
        )
    }

    /// Mark every crossing of a routed path as occupied (the "two lines
    /// must not touch the same grid crossing" rule — the stub nodes are
    /// part of the path).
    fn mark(&mut self, path: &[usize]) {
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
    fn find_path(
        &mut self,
        start: usize,
        goal: usize,
        start_dir: usize,
        goal_dir: usize,
        corridor: Option<(bool, f32)>,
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
            let st = next * 4 + dir;
            let cost = 1
                + if dir != start_dir { BEND_PENALTY } else { 0 }
                // A single-step path (start next to goal) can also
                // arrive against the stub's direction — that is a
                // second, distinct bend (at the goal crossing):
                + if next == goal && dir != goal_dir { BEND_PENALTY } else { 0 }
                + corridor_off(next, corridor) * OFF_STEP_PENALTY;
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
                    + corridor_off(next, corridor) * OFF_STEP_PENALTY;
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
fn stub_node(p: egui::Pos2) -> Option<usize> {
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
/// convention of [`from_edge_and_key`] / [`to_edge_and_key`]:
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
/// All the lines between the same rectangle pair share the gap between
/// their facing edges (the facing edges are a function of the pair), and
/// the lines must stay **the same distance apart along their whole
/// paths**: the corridor lines form a stack of `n` grid lines at the
/// **connection spacing** `s` (the distance between the connection
/// points on the edges, `L/(n+1)` of the shorter edge), **centered in
/// the gap** (the stack's margins to the facing edges as equal as the
/// grid allows); a lone line sits on the quantized gap center.
///
/// Which line takes which line of the stack depends on the lines'
/// directions (a leg may block another line's stub or its own turn), so
/// for several lines the candidates — the stack assigned in line-id
/// order and reversed — are **simulated** on a scratch grid (each
/// candidate routed in id order, like the real pass) and the one where
/// every line actually lands on its corridor line wins: fewest failed
/// lines, then the least total off-corridor distance, then shortest.
/// The result is a strong preference in the real A*, too — the bend
/// count still dominates, but among the least-bend routes the one
/// hugging the corridor line wins, and a forced detour hugs it as
/// closely as the occupancy allows.
///
/// Returns `(vertical, c)` per line — `None` for a line without an
/// assignment (a missing endpoint rectangle or a self-loop) **and for
/// a line the edge-alternative search moved off its facing edges**
/// (its `assign` differs from `base_assign` — a line on a different
/// edge cannot ride the facing gap's stack; it routes with no corridor
/// preference, and the group simulates the stack **without** it, so the
/// remaining lines re-stack around it):
/// `vertical = true` → the corridor line is the **column** x = `c` (the
/// facing edges are left/right, the line runs along x); `false` → the
/// **row** y = `c` (top/bottom facing edges, the line runs along y).
fn corridor_targets(
    lines: &[Line],
    assign: &[Option<Assign>],
    base_assign: &[Option<Assign>],
    eff_by_id: &HashMap<u32, egui::Rect>,
    eff_rects: &[egui::Rect],
    conns: &[(Option<Conn>, Option<Conn>)],
) -> Vec<Option<(bool, f32)>> {
    let mut out: Vec<Option<(bool, f32)>> = vec![None; lines.len()];
    // The lines grouped by their rectangle pair (the pair determines
    // the facing edges and the gap — both directions of a pair share
    // the corridor): only the lines **on their facing edges** join the
    // stack — a line the edge-alternative search moved off them routes
    // without a corridor (it cannot ride the facing gap's stack from a
    // different edge):
    let mut groups: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (li, line) in lines.iter().enumerate() {
        if assign[li].is_some() && assign[li] == base_assign[li] {
            let key = (line.from.min(line.to), line.from.max(line.to));
            groups.entry(key).or_default().push(li);
        }
    }
    for (_key, mut group) in groups {
        // The routing order within the corridor: by line id — the real
        // pass routes in id order, and so does every simulation.
        group.sort_by_key(|&li| lines[li].id);
        let n = group.len();
        let a = assign[group[0]].as_ref().expect("grouped by assignment");
        let (Some(&fi), Some(&ti)) = (
            eff_by_id.get(&lines[group[0]].from),
            eff_by_id.get(&lines[group[0]].to),
        ) else {
            continue;
        };
        // Each facing edge's own coordinate along the run axis (the edge
        // lies on it: left/top at the min, right/bottom at the max):
        let coord = |r: egui::Rect, edge: usize| match edge {
            0 => r.min.x,
            1 => r.max.x,
            2 => r.min.y,
            _ => r.max.y,
        };
        let (e1, e2) = (coord(fi, a.from_edge), coord(ti, a.to_edge));
        let (lo, hi) = if e1 <= e2 { (e1, e2) } else { (e2, e1) };
        // Left/right facing edges (0/1) → the line runs along x and the
        // corridor lines are columns; top/bottom (2/3) → rows:
        let vertical = a.from_edge < 2;
        // The connection spacing: the distance between the connection
        // points on the facing edges — from the shorter edge (the lines
        // can be no further apart in the corridor than their tightest
        // stub section). Both edges carry `n ≥ 1` lines and were
        // extended to a `GRID_STEP·(n+1)` multiple, so this is
        // grid-exact:
        let l_min = edge_length(fi, a.from_edge).min(edge_length(ti, a.to_edge));
        let spacing = quantize(l_min / (n as f32 + 1.0)).max(GRID_STEP);
        // The centered stack: the n lines at the spacing, the whole
        // stack centered in the gap (snapped, clamped one step inside):
        let span = (n as f32 - 1.0) * spacing;
        let t0 = quantize(lo + ((hi - lo) - span) / 2.0)
            .clamp(lo + GRID_STEP, (hi - GRID_STEP - span).max(lo + GRID_STEP));
        let cols: Vec<f32> = (0..n).map(|k| t0 + k as f32 * spacing).collect();
        let lone = Some((vertical, quantize((lo + hi) / 2.0)));
        if n == 1 {
            out[group[0]] = lone;
            continue;
        }
        // The candidates: the stack in line-id order and reversed:
        let cands: Vec<Vec<Option<(bool, f32)>>> = [false, true]
            .map(|rev| {
                group
                    .iter()
                    .enumerate()
                    .map(|(i, _li)| {
                        let c = cols[if rev { n - 1 - i } else { i }];
                        Some((vertical, c))
                    })
                    .collect()
            })
            .to_vec();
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
                        sim.find_path(s, t, start_dir, goal_dir, target)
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
            out[li] = best
                .as_ref()
                .expect("at least one candidate")
                .1[k];
        }
    }
    out
}

/// One line's edge assignment: the edge its `from` end leaves on and
/// the edge its `to` end lands on (the indices of
/// [`from_edge_and_key`] / [`to_edge_and_key`]: 0 = left, 1 = right,
/// 2 = top, 3 = bottom).
#[derive(Clone, Copy, PartialEq, Eq)]
struct Assign {
    from_edge: usize,
    to_edge: usize,
}

/// The two edges **perpendicular** to the facing edge `e` (0 = left,
/// 1 = right, 2 = top, 3 = bottom): the edge alternatives a
/// too-complex route may use (the edge-alternative search,
/// [`optimize_edge_alternatives`]). The **opposite** edge is never an
/// alternative — it sits behind the rectangle, so the perpendicular
/// ones are always closer.
fn perpendicular_edges(e: usize) -> [usize; 2] {
    if e < 2 {
        [2, 3]
    } else {
        [0, 1]
    }
}

/// The per-line edge assignments — `None` for a line without a shape
/// (a missing endpoint rectangle or a self-loop). Computed from the
/// **base** geometry (the user-selected sizes), so an assignment never
/// flips because of the router's own extension: stable frame to frame.
fn assignments(squares: &[Rectangle], lines: &[Line]) -> Vec<Option<Assign>> {
    let by_id: HashMap<u32, &Rectangle> = squares.iter().map(|s| (s.id, s)).collect();
    lines
        .iter()
        .map(|line| {
            if line.from == line.to {
                return None;
            }
            let (Some(a), Some(c)) = (by_id.get(&line.from), by_id.get(&line.to)) else {
                return None;
            };
            let (from_edge, _) = from_edge_and_key(a, c);
            let (to_edge, _) = to_edge_and_key(c, a);
            Some(Assign { from_edge, to_edge })
        })
        .collect()
}

/// The **effective sizes** (the second size value every rectangle
/// stores — `Rectangle::route_size`): the user-selected size extended
/// in one direction per axis just enough to provide the connection
/// points the lines on its edges need. Recomputed from the line counts
/// every frame (`Document::reroute`) — when the extra points are not
/// needed anymore, the extension reverts to the user-selected size.
pub(crate) fn effective_sizes(squares: &[Rectangle], lines: &[Line]) -> Vec<egui::Vec2> {
    let assign = assignments(squares, lines);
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
/// sort **key** (the other endpoint's position along the edge — the
/// baseline order), the line's id (the tie-break), the line's index
/// and whether it is the line's `from` endpoint.
type SlotEntry = (f32, u32, usize, bool);

/// The line endpoints on every (rectangle, edge), grouped and in the
/// **baseline order** — by their other endpoint's position along the
/// edge (ties by line id). [`optimize_slot_orders`] permutes these
/// groups: which line takes which (equally spaced) slot of an edge is
/// free, and it decides how the routes come out.
fn slot_groups(
    squares: &[Rectangle],
    lines: &[Line],
    assign: &[Option<Assign>],
) -> Vec<[Vec<SlotEntry>; 4]> {
    let by_id: HashMap<u32, &Rectangle> = squares.iter().map(|s| (s.id, s)).collect();
    let pos: HashMap<u32, usize> = squares.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
    let mut groups: Vec<[Vec<SlotEntry>; 4]> = vec![Default::default(); squares.len()];
    for (li, line) in lines.iter().enumerate() {
        let Some(a) = &assign[li] else { continue };
        if let (Some(&si), Some(other)) = (pos.get(&line.from), by_id.get(&line.to)) {
            let key = match a.from_edge {
                0 | 1 => other.center.y,
                _ => other.center.x,
            };
            groups[si][a.from_edge].push((key, line.id, li, true));
        }
        if let (Some(&si), Some(other)) = (pos.get(&line.to), by_id.get(&line.from)) {
            let key = match a.to_edge {
                0 | 1 => other.center.y,
                _ => other.center.x,
            };
            groups[si][a.to_edge].push((key, line.id, li, false));
        }
    }
    // The baseline order: by the other endpoint's position along the
    // edge (ties by line id).
    for edges in groups.iter_mut() {
        for group in edges.iter_mut() {
            group.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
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
            for (slot, &(_, _, li, is_from)) in group.iter().enumerate() {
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

/// The routing score of a whole plan: `(failed, bends, length)` — the
/// number of dashed (unroutable) lines, then the **total bends** of
/// the solid routes, then their **total length**. Fewer is better,
/// compared lexicographically: routable first, then the fewest bends,
/// then the shortest paths — the user's priorities. (Every coordinate
/// is a grid multiple, so the f32 lengths are exact and the
/// comparison is deterministic.)
fn plan_score(shapes: &HashMap<u32, LineShape>, lines: &[Line]) -> (usize, usize, f32) {
    let (mut failed, mut bends, mut length) = (0_usize, 0_usize, 0.0_f32);
    for line in lines {
        let Some(shape) = shapes.get(&line.id) else {
            continue; // no shape (a missing endpoint rectangle) — constant
        };
        if shape.dashed {
            failed += 1;
            continue;
        }
        bends += shape.points.len().saturating_sub(2);
        for w in shape.points.windows(2) {
            length += (w[1] - w[0]).length();
        }
    }
    (failed, bends, length)
}

/// The routing pass: the A* route per line in id order over the
/// [`RoutingGrid`] with the given connection points and corridor
/// lines — each routed line marks its crossings as occupied, so later
/// lines never cross, overlap or touch it. A line without a valid grid
/// route (a blocked or occupied stub crossing, or no path) gets the
/// dashed fallback shape instead ([`fallback_points`]) — it still
/// connects its two rectangles, just not on the grid.
fn route_pass(
    lines: &[Line],
    assign: &[Option<Assign>],
    eff_rects: &[egui::Rect],
    eff_by_id: &HashMap<u32, egui::Rect>,
    conns: &[(Option<Conn>, Option<Conn>)],
    corridors: &[Option<(bool, f32)>],
) -> HashMap<u32, LineShape> {
    let mut shapes = HashMap::new();
    let mut grid = RoutingGrid::new(eff_rects);
    // The routing order: by line id — deterministic, and the earliest
    // lines keep the best routes.
    let mut order: Vec<usize> = (0..lines.len()).collect();
    order.sort_by_key(|&li| lines[li].id);
    for li in order {
        let line = &lines[li];
        let Some(a) = &assign[li] else { continue };
        let (Some(cf), Some(ct)) = (conns[li].0.as_ref(), conns[li].1.as_ref()) else {
            continue;
        };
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
        let route = match (cf.stub, ct.stub) {
            (Some(s), Some(t)) if grid.is_free(s) && grid.is_free(t) => {
                grid.find_path(s, t, start_dir, goal_dir, corridor)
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

/// The search's work target: the candidate budget scales as
/// `SLOT_SEARCH_WORK / lines`, so the worst-case search cost (budget ×
/// the per-candidate routing pass, which re-routes every line) stays
/// roughly constant instead of multiplying with the document size — a
/// big document simply tries fewer candidate orders. Clamped into
/// `[SLOT_SEARCH_MIN_EVALS, SLOT_SEARCH_BUDGET]`. The value matters:
/// the paired-move phase explores the *product* of the two edges' slot
/// counts (a several-lines edge is a couple of dozen candidates on its
/// own), and the search runs several rounds — a budget below that would
/// cut it off before it sees the best order. 224 lets a small document
/// (a handful of lines) finish the paired neighbourhood and a follow-up
/// round; bigger documents scale down from there.
const SLOT_SEARCH_WORK: usize = 224;

/// The upper bound of the candidate budget [`optimize_slot_orders`]
/// evaluates per [`route_all`] (the lower bound is
/// [`SLOT_SEARCH_MIN_EVALS`]). The render re-runs the whole pipeline
/// while the document is dragged, so the search must stay bounded.
const SLOT_SEARCH_BUDGET: usize = 32;

/// The lower bound of the candidate budget — enough for the search to
/// explore the worst line's neighbourhood (see [`SLOT_SEARCH_WORK`]).
const SLOT_SEARCH_MIN_EVALS: usize = 8;

/// The worst line's route is this bad (bends) before the
/// connection-point order search runs at all — a 2-bend route is the
/// minimal Z between two offset connection points, so a document
/// without a line at 3+ bends (or a dashed one) has nothing the slot
/// order could fix, and the search (the most expensive part of the
/// pipeline) is skipped.
const SLOT_SEARCH_MIN_BENDS: usize = 3;

/// A route's bend **cost**: its bend count when solid, [`usize::MAX`]
/// when dashed — the unroutable fallback is worse than any solid route
/// (however many bends), so it must never win a comparison. The slot-
/// order search ranks the bad lines by it (worst first) and gates on
/// it (a line is "bad" at [`SLOT_SEARCH_MIN_BENDS`] or dashed).
fn route_bends(shape: &LineShape) -> usize {
    if shape.dashed {
        usize::MAX
    } else {
        shape.points.len().saturating_sub(2)
    }
}

/// One candidate slot order's evaluation: the connection points for
/// the trial order and the routing pass over them — scored with the
/// **baseline corridor lines** (passed in, not recomputed): the
/// corridor stack's geometry (the centered, equally spaced columns)
/// depends only on the facing edges and the lines per pair, never on
/// the slot order, and the corridor is a strong *preference* (the bend
/// count dominates), so the baseline's stack is a consistent reference
/// for comparing candidate orders — recomputing it per candidate would
/// multiply the search's cost for no ranking gain.
fn evaluate_slots(
    groups: &[[Vec<SlotEntry>; 4]],
    lines: &[Line],
    assign: &[Option<Assign>],
    eff_rects: &[egui::Rect],
    eff_by_id: &HashMap<u32, egui::Rect>,
    corridors: &[Option<(bool, f32)>],
) -> ((usize, usize, f32), HashMap<u32, LineShape>) {
    let conns = connection_points_from(groups, eff_rects, lines.len());
    let shapes = route_pass(lines, assign, eff_rects, eff_by_id, &conns, corridors);
    let score = plan_score(&shapes, lines);
    (score, shapes)
}

/// The **connection-point order search**: the slots on an edge are
/// equally spaced, but *which* line takes *which* slot is free — and
/// it decides how the routes come out. A line whose slot sits behind
/// the legs of the lines above it can be walled in (its stub's exits
/// blocked), forcing a long detour — the reported squares.svg's blue
/// line, routed around the whole orange rectangle with 6 bends instead
/// of the 2 its far slot allowed.
///
/// The search runs in rounds, each attacking **every badly-routed
/// line** (3+ bends or dashed — [`route_bends`]), worst first, in three
/// phases:
///
/// 1. **move them** — each bad line to each other slot on each of its
///    edges (the other entries shift along);
/// 2. **move them in pairs** — a line's route threads the slots of
///    *both* of its edges (the facing edges of its two rectangles), so
///    moving it on one edge alone can leave it walled in on the other.
///    For a bad line with two entries, also try every combination of a
///    target slot on one edge with a target slot on the other — both
///    moves at once. (The reported squares.svg's line 6: every
///    single-slot move kept it at 4 bends, while moving it one slot
///    earlier on *both* edges routed it with 2.)
/// 3. **move around them** — when no move of any bad line helps (they
///    are *stuck*: walled in by the lines around them), reorder those
///    *other* lines on their edges (the bad line keeps its slot) — its
///    route can open up only once they move.
///
/// Attacking all bad lines (not just the worst) matters twice: fixing
/// one can leave another bad behind, and a stuck worst line must not
/// make the search give up while a second-bad line could still improve.
///
/// Every candidate is scored with a full re-routing over the trial
/// order ([`evaluate_slots`], total score [`plan_score`]: routable
/// first, then total bends, then total length) and kept when it beats
/// the current order's score — the bad lines only pick the
/// neighbourhood, the overall score ranks the candidates, so a move
/// can never dash another line to help an attacked one. The
/// candidates run over the **baseline corridor lines** — the
/// corridor stack's geometry (the centered columns) depends only on the
/// facing edges and the lines per pair, never on the slot order, and
/// the corridor is a strong preference (the bend count dominates), so
/// the baseline stack is the consistent reference for comparing the
/// moves. The best candidate is applied and the rounds repeat while
/// *any* line still routes badly ([`SLOT_SEARCH_MIN_BENDS`] — fixing
/// the worst one can leave another bad behind) and the budget
/// ([`SLOT_SEARCH_BUDGET`], size-aware via [`SLOT_SEARCH_WORK`]) lasts.
/// The accepted orders stay in `groups`; the return value is the
/// shapes of the best order found (the caller uses them directly — the
/// last evaluation *was* a full routing pass), or `None` when nothing
/// improved (the caller keeps the baseline shapes).
fn optimize_slot_orders(
    lines: &[Line],
    assign: &[Option<Assign>],
    eff_rects: &[egui::Rect],
    eff_by_id: &HashMap<u32, egui::Rect>,
    groups: &mut Vec<[Vec<SlotEntry>; 4]>,
    corridors: &[Option<(bool, f32)>],
    base_shapes: &HashMap<u32, LineShape>,
    base_score: (usize, usize, f32),
) -> Option<HashMap<u32, LineShape>> {
    let mut cur_score = base_score;
    let mut cur_shapes: HashMap<u32, LineShape> = base_shapes.clone();
    let mut best: Option<HashMap<u32, LineShape>> = None;
    // The size-aware budget (see [`SLOT_SEARCH_WORK`]): every candidate
    // re-routes the whole document, so bigger documents try fewer.
    let mut budget = (SLOT_SEARCH_WORK / lines.len().max(1))
        .clamp(SLOT_SEARCH_MIN_EVALS, SLOT_SEARCH_BUDGET);
    loop {
        // Every badly-routed line of the current order, by severity
        // (dashed and 3+-bend lines; worst first, ties in document
        // order). Attacking *all* of them — not just the worst — matters
        // twice over: fixing one can leave another bad behind, and a
        // stuck worst line must not make the search give up while a
        // second-bad line could still improve.
        let mut bad: Vec<(usize, u32)> = lines
            .iter()
            .filter_map(|l| cur_shapes.get(&l.id).map(|s| (route_bends(s), l.id)))
            .filter(|(b, _)| *b >= SLOT_SEARCH_MIN_BENDS)
            .collect();
        if bad.is_empty() || budget == 0 {
            return best;
        }
        // Stable sort: worst (most bends, dashed = `usize::MAX`) first,
        // ties keep document order.
        bad.sort_by(|a, b| b.0.cmp(&a.0));
        // The candidate move with the best **score** `(failed, bends,
        // length)`. A bad line only defines the *neighbourhood* (which
        // moves to try); the ranking is the overall score, which already
        // treats a dashed line as the worst (its `failed` count
        // dominates) — so a move that lowers an attacked line's bends but
        // dashes another line is never accepted, and the whole plan can
        // only improve.
        let mut found:
            Option<((usize, usize, f32), Vec<[Vec<SlotEntry>; 4]>, HashMap<u32, LineShape>)> = None;
        // Phase 1 — each bad line to each other slot of each of its
        // edges (a line has one entry per edge — the facing edges of its
        // two rectangles); the other entries shift along:
        for &(_, id) in &bad {
            // The line's index in `lines` — the slot groups are indexed
            // by it (the line's id is the render/save key):
            let Some(li) = lines.iter().position(|l| l.id == id) else {
                continue;
            };
            for si in 0..groups.len() {
                for edge in 0..4 {
                    let group = &groups[si][edge];
                    let Some(pos) = group.iter().position(|e| e.2 == li) else {
                        continue;
                    };
                    for target in 0..group.len() {
                        if target == pos || budget == 0 {
                            continue;
                        }
                        budget -= 1;
                        let mut trial = groups.to_vec();
                        let entry = trial[si][edge].remove(pos);
                        trial[si][edge].insert(target, entry);
                        let (score, shapes) =
                            evaluate_slots(&trial, lines, assign, eff_rects, eff_by_id, corridors);
                        if score < cur_score
                            && found.as_ref().map_or(true, |(fs, _, _)| score < *fs)
                        {
                            found = Some((score, trial, shapes));
                        }
                    }
                }
            }
        }
        // Phase 1b — the **paired move**: a line's route threads the
        // slots of *both* of its edges (the facing edges of its two
        // rectangles), so moving it on one edge alone can leave it
        // walled in on the other. The reported squares.svg's line 6:
        // every single-slot move kept it at 4 bends (its rect-1 slot
        // freed, but its rect-2 slot still sat behind the other legs),
        // while moving it one slot earlier on **both** edges routed it
        // with 2. So for a bad line with exactly two entries on
        // different groups, also try every combination of a target
        // slot on one edge with a target slot on the other — both
        // moves applied at once (the single-edge moves were tried in
        // phase 1, so the combinations here move *both* ends).
        for &(_, id) in &bad {
            let Some(li) = lines.iter().position(|l| l.id == id) else {
                continue;
            };
            // The line's entries — (group, edge, pos); a line has one
            // per endpoint rectangle, so exactly two in the normal case
            // (a degenerate count has no paired neighbourhood):
            let entries: Vec<(usize, usize, usize)> = groups
                .iter()
                .enumerate()
                .flat_map(|(si, edges)| {
                    edges
                        .iter()
                        .enumerate()
                        .filter_map(move |(edge, group)| {
                            group.iter().position(|e| e.2 == li).map(|pos| (si, edge, pos))
                        })
                })
                .collect();
            if entries.len() != 2 {
                continue;
            }
            let (s1, e1, p1) = entries[0];
            let (s2, e2, p2) = entries[1];
            // A self-loop's two entries can share a group — no pairing
            // to try (phase 1 already moved each entry on its own):
            if (s1, e1) == (s2, e2) {
                continue;
            }
            let n1 = groups[s1][e1].len();
            let n2 = groups[s2][e2].len();
            for t1 in 0..n1 {
                if t1 == p1 || budget == 0 {
                    continue;
                }
                for t2 in 0..n2 {
                    if t2 == p2 || budget == 0 {
                        continue;
                    }
                    budget -= 1;
                    let mut trial = groups.to_vec();
                    let entry = trial[s1][e1].remove(p1);
                    trial[s1][e1].insert(t1, entry);
                    let entry = trial[s2][e2].remove(p2);
                    trial[s2][e2].insert(t2, entry);
                    let (score, shapes) =
                        evaluate_slots(&trial, lines, assign, eff_rects, eff_by_id, corridors);
                    if score < cur_score && found.as_ref().map_or(true, |(fs, _, _)| score < *fs) {
                        found = Some((score, trial, shapes));
                    }
                }
            }
        }
        // Phase 2 — no move of any bad line helps: reorder the *other*
        // lines around each bad line (it keeps its slot). Its route can
        // open up only once the lines around it move — no move of it
        // helps, but the reordering does. Same ranking (the overall
        // score), so it is accepted only when the whole plan improves.
        if found.is_none() {
            for &(_, id) in &bad {
                let Some(li) = lines.iter().position(|l| l.id == id) else {
                    continue;
                };
                for si in 0..groups.len() {
                    for edge in 0..4 {
                        let group = &groups[si][edge];
                        let Some(pos) = group.iter().position(|e| e.2 == li) else {
                            continue;
                        };
                        // The other entries, and the slots they may take
                        // (the bad line's own slot is left untouched):
                        let others: Vec<SlotEntry> = group
                            .iter()
                            .enumerate()
                            .filter(|&(i, _)| i != pos)
                            .map(|(_, e)| e.clone())
                            .collect();
                        let slots: Vec<usize> = (0..group.len()).filter(|&i| i != pos).collect();
                        for perm in slot_permutations(others.len()) {
                            if budget == 0 {
                                break;
                            }
                            budget -= 1;
                            let mut trial = groups.to_vec();
                            for (s, &oi) in slots.iter().enumerate() {
                                trial[si][edge][oi] = others[perm[s]].clone();
                            }
                            let (score, shapes) = evaluate_slots(
                                &trial,
                                lines,
                                assign,
                                eff_rects,
                                eff_by_id,
                                corridors,
                            );
                            if score < cur_score
                                && found.as_ref().map_or(true, |(fs, _, _)| score < *fs)
                            {
                                found = Some((score, trial, shapes));
                            }
                        }
                    }
                }
            }
        }
        // No improving move — the current order is the best the search
        // found:
        let Some((score, trial, shapes)) = found else {
            return best;
        };
        *groups = trial;
        cur_score = score;
        cur_shapes = shapes;
        best = Some(cur_shapes.clone());
    }
}

/// The work target of the edge-alternative search: every candidate
/// re-runs the **whole pipeline** (effective sizes, slot groups,
/// connection points, corridor simulation, routing pass — several
/// times a slot-order candidate, which only recomputes the connection
/// points and the routing pass), so the budget scales with the
/// document size and stays small. Clamped into
/// `[EDGE_SWAP_MIN_EVALS, EDGE_SWAP_BUDGET]`. The search only runs
/// where lines route badly (3+ bends or dashed —
/// [`SLOT_SEARCH_MIN_BENDS`]), so a well-routed document pays nothing.
const EDGE_SWAP_WORK: usize = 36;

/// The upper bound of the candidate budget [`optimize_edge_alternatives`]
/// evaluates per [`route_all`].
const EDGE_SWAP_BUDGET: usize = 6;

/// The lower bound of the candidate budget — at least one swap per bad
/// line's two single-endpoint alternatives, so the search never quits
/// before it has seen a bad line's perpendicular edges.
const EDGE_SWAP_MIN_EVALS: usize = 2;

/// One edge-swap candidate's evaluation: the line `li` reconnects its
/// endpoints to `new_from_edge`/`new_to_edge` (perpendicular edges of
/// the same rectangles — [`perpendicular_edges`]), and the **whole
/// pipeline** re-runs on the trial assignment: the effective sizes (the
/// extension follows the per-edge line counts — the swapped-off edges
/// may shrink back, the swapped-on edges may grow), the slot groups
/// (the line's entries move to the new edges' groups, keyed for the new
/// edge orientation and re-sorted into the baseline order), the
/// connection points, the corridor lines (the swapped line leaves the
/// stack — [`corridor_targets`] ranks on the base assignment — and the
/// remaining lines re-stack around it), and the routing pass — scored
/// with [`plan_score`]. The return value carries everything the search
/// needs to adopt the candidate: score, shapes, trial assignment,
/// trial slot groups.
fn evaluate_edge_swap(
    squares: &[Rectangle],
    lines: &[Line],
    assign: &[Option<Assign>],
    base_assign: &[Option<Assign>],
    li: usize,
    new_from_edge: usize,
    new_to_edge: usize,
    groups: &[[Vec<SlotEntry>; 4]],
) -> (
    (usize, usize, f32),
    HashMap<u32, LineShape>,
    Vec<Option<Assign>>,
    Vec<[Vec<SlotEntry>; 4]>,
) {
    let mut trial_assign = assign.to_vec();
    let a = trial_assign[li]
        .as_mut()
        .expect("a badly-routed line has an assignment");
    a.from_edge = new_from_edge;
    a.to_edge = new_to_edge;
    // The extension follows the trial assignment:
    let eff = effective_sizes_from(squares, lines, &trial_assign);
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
    // The trial slot groups: the line's entries move from their current
    // groups to the new edges' — the sort key is the other endpoint's
    // position along the **new** edge (the vertical edges key on y, the
    // horizontal ones on x, like [`slot_groups`]) — and re-sort into
    // the baseline order:
    let mut trial = groups.to_vec();
    let line = &lines[li];
    for (is_from, new_edge) in [(true, new_from_edge), (false, new_to_edge)] {
        let (rect_id, other_id) = if is_from {
            (line.from, line.to)
        } else {
            (line.to, line.from)
        };
        let (Some(si), Some(other)) = (
            squares.iter().position(|s| s.id == rect_id),
            squares.iter().find(|s| s.id == other_id),
        ) else {
            continue; // a missing rectangle — the line has no shape anyway
        };
        // The entry's current group (the edge it is assigned to now —
        // an earlier round's swap may have moved it already):
        let mut removed = None;
        'find: for si2 in 0..trial.len() {
            for edge in 0..4 {
                if let Some(pos) =
                    trial[si2][edge].iter().position(|e| e.2 == li && e.3 == is_from)
                {
                    removed = Some(trial[si2][edge].remove(pos));
                    break 'find;
                }
            }
        }
        let Some(entry) = removed else {
            continue; // not grouped — nothing to move
        };
        let key = match new_edge {
            0 | 1 => other.center.y,
            _ => other.center.x,
        };
        trial[si][new_edge].push((key, entry.1, li, is_from));
        trial[si][new_edge].sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
    }
    let conns = connection_points_from(&trial, &eff_rects, lines.len());
    let corridors =
        corridor_targets(lines, &trial_assign, base_assign, &eff_by_id, &eff_rects, &conns);
    let shapes = route_pass(lines, &trial_assign, &eff_rects, &eff_by_id, &conns, &corridors);
    let score = plan_score(&shapes, lines);
    (score, shapes, trial_assign, trial)
}

/// The **edge-alternative search**: a line whose route is too complex
/// (3+ bends or dashed — [`SLOT_SEARCH_MIN_BENDS`], the same gate as
/// the slot-order search) may reconnect an endpoint to an edge
/// **perpendicular** to its facing edge — the opposite edge is never
/// tried (it sits behind the rectangle; the perpendicular ones are
/// always closer). A facing-edge route that needs a long detour (the
/// corridor blocked, the stub walled in) often routes with fewer bends
/// from a side edge — the line leaves its facing edge for one of the
/// rectangle's other two.
///
/// Runs on the slot-order search's output, attacking **every still
/// badly-routed line**, worst first. The candidates per bad line: the
/// `from` endpoint on each perpendicular edge of its rectangle, the
/// `to` endpoint on each perpendicular edge of its rectangle, and
/// every combination of the two (the paired-move precedent — one
/// endpoint's new edge can leave the other walled in). Each candidate
/// re-runs the **whole pipeline** on the trial assignment
/// ([`evaluate_edge_swap`] — the extension follows the swapped edges,
/// the swapped line leaves the corridor stack) and is scored with
/// [`plan_score`], kept when it improves the whole plan — so a swap
/// can never dash or worsen another line to help the attacked one. The
/// best candidate is applied and the rounds repeat while *any* line
/// still routes badly, within a size-aware budget
/// ([`EDGE_SWAP_WORK`]).
///
/// The return value is the best plan's shapes **and the assignment
/// they were routed with** — the caller derives the plan's effective
/// sizes from it (the rendered extension follows the swapped edges) —
/// or `None` when nothing improved (the caller keeps the input shapes
/// and the baseline sizes).
fn optimize_edge_alternatives(
    squares: &[Rectangle],
    lines: &[Line],
    base_assign: &[Option<Assign>],
    groups: &[[Vec<SlotEntry>; 4]],
    base_shapes: &HashMap<u32, LineShape>,
    base_score: (usize, usize, f32),
) -> Option<(HashMap<u32, LineShape>, Vec<Option<Assign>>)> {
    let mut cur_assign: Vec<Option<Assign>> = base_assign.to_vec();
    let mut cur_groups: Vec<[Vec<SlotEntry>; 4]> = groups.to_vec();
    let mut cur_shapes: HashMap<u32, LineShape> = base_shapes.clone();
    let mut cur_score = base_score;
    let mut best: Option<(HashMap<u32, LineShape>, Vec<Option<Assign>>)> = None;
    // The size-aware budget (see [`EDGE_SWAP_WORK`]): every candidate
    // re-runs the whole pipeline, so bigger documents try fewer.
    let mut budget = (EDGE_SWAP_WORK / lines.len().max(1))
        .clamp(EDGE_SWAP_MIN_EVALS, EDGE_SWAP_BUDGET);
    loop {
        // Every still-badly-routed line of the current plan, by
        // severity (dashed and 3+-bend lines; worst first, ties in
        // document order) — the same gate as the slot-order search:
        let mut bad: Vec<(usize, u32)> = lines
            .iter()
            .filter_map(|l| cur_shapes.get(&l.id).map(|s| (route_bends(s), l.id)))
            .filter(|(b, _)| *b >= SLOT_SEARCH_MIN_BENDS)
            .collect();
        if bad.is_empty() || budget == 0 {
            return best;
        }
        // Stable sort: worst (most bends, dashed = `usize::MAX`) first,
        // ties keep document order.
        bad.sort_by(|a, b| b.0.cmp(&a.0));
        // The candidate with the best score of the round. The bad lines
        // only pick the *neighbourhood*; the whole-plan score ranks the
        // candidates, so a swap that helps an attacked line by dashing
        // or worsening another is never accepted.
        let mut found: Option<(
            (usize, usize, f32),
            HashMap<u32, LineShape>,
            Vec<Option<Assign>>,
            Vec<[Vec<SlotEntry>; 4]>,
        )> = None;
        for &(_, id) in &bad {
            let Some(li) = lines.iter().position(|l| l.id == id) else {
                continue;
            };
            let Some(a) = &cur_assign[li] else {
                continue; // no assignment — no shape either, unreachable
            };
            // The candidates: one endpoint on each perpendicular edge
            // of its rectangle, and every combination of the two:
            let mut trials: Vec<(usize, usize)> = Vec::new();
            for e in perpendicular_edges(a.from_edge) {
                trials.push((e, a.to_edge));
            }
            for e in perpendicular_edges(a.to_edge) {
                trials.push((a.from_edge, e));
            }
            for f in perpendicular_edges(a.from_edge) {
                for t in perpendicular_edges(a.to_edge) {
                    trials.push((f, t));
                }
            }
            for (fe, te) in trials {
                if budget == 0 {
                    break;
                }
                budget -= 1;
                let (score, shapes, cand_assign, cand_groups) = evaluate_edge_swap(
                    squares,
                    lines,
                    &cur_assign,
                    base_assign,
                    li,
                    fe,
                    te,
                    &cur_groups,
                );
                if score < cur_score
                    && found.as_ref().map_or(true, |(fs, _, _, _)| score < *fs)
                {
                    found = Some((score, shapes, cand_assign, cand_groups));
                }
            }
        }
        // No improving swap — the current plan is the best the search
        // found:
        let Some((score, shapes, cand_assign, cand_groups)) = found else {
            return best;
        };
        cur_score = score;
        cur_shapes = shapes;
        cur_assign = cand_assign;
        cur_groups = cand_groups;
        best = Some((cur_shapes.clone(), cur_assign.clone()));
    }
}

/// All orderings of `n` items, as permutations of `0..n` — the
/// neighbour generator for the slot-order search's multi-line
/// reordering (the *other* lines around the worst line on its edges).
/// Insertion recursion; only ever called for small groups (the search's
/// budget bounds the work).
fn slot_permutations(n: usize) -> Vec<Vec<usize>> {
    if n == 0 {
        return vec![vec![]];
    }
    let mut out = vec![];
    for first in 0..n {
        let rest: Vec<usize> = (0..n).filter(|&x| x != first).collect();
        for p in slot_permutations(rest.len()) {
            let mut v = Vec::with_capacity(n);
            v.push(first);
            for &i in &p {
                v.push(rest[i]);
            }
            out.push(v);
        }
    }
    out
}

/// Route every line of the document — the whole routing pipeline (the
/// module docs above): the facing-edge assignment, the effective sizes
/// (the automatic rectangle extension — capacity and equal spacing),
/// the equally spaced connection points **in the order that routes the
/// lines best** (the slot-order search — [`optimize_slot_orders`]), the
/// A* route per line in id order over the [`RoutingGrid`] (each routed
/// line marks its crossings as occupied, so later lines never cross,
/// overlap or touch it), and — for any line that still routes badly
/// afterwards (3+ bends, dashed) — the **edge-alternative search**
/// ([`optimize_edge_alternatives`]), which reconnects an endpoint to an
/// edge perpendicular to its facing edge when that improves the whole
/// plan.
///
/// A line without a valid grid route (a blocked or occupied stub
/// crossing, or no path) gets the dashed fallback shape instead
/// ([`fallback_points`]) — it still connects its two rectangles, just
/// not on the grid.
///
/// The returned plan carries the **effective sizes** it was routed with
/// ([`RoutePlan::sizes`]) — the extension follows the final assignment
/// (an edge swap moves an endpoint to a different edge), and
/// `Document::reroute` renders them every frame.
///
/// The Line tool's preview runs the same pipeline with the candidate
/// line appended (id `u32::MAX` — it routes last), so the preview shows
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
    let assign = assignments(squares, lines);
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
    // The connection points: the baseline slot order (by the other
    // endpoint's position along the edge), equally spaced:
    let mut groups = slot_groups(squares, lines, &assign);
    let conns = connection_points_from(&groups, &eff_rects, lines.len());
    // The per-line corridor lines — the centered stack of the lines'
    // bend corridors inside each facing gap (simulated per group; the
    // baseline: every line is on its facing edges — `assign` ==
    // `base_assign`):
    let corridors = corridor_targets(lines, &assign, &assign, &eff_by_id, &eff_rects, &conns);
    let baseline = route_pass(lines, &assign, &eff_rects, &eff_by_id, &conns, &corridors);
    let base_score = plan_score(&baseline, lines);
    // The slot-order search: which line takes which (equally spaced)
    // slot of an edge decides how the routes come out — it moves the
    // worst-routed line, scoring every move by re-routing over it (the
    // corridor stack's geometry is slot-order-independent, so the
    // baseline's corridors are the consistent reference for comparing
    // the moves):
    let shapes = match optimize_slot_orders(
        lines,
        &assign,
        &eff_rects,
        &eff_by_id,
        &mut groups,
        &corridors,
        &baseline,
        base_score,
    ) {
        Some(shapes) => shapes,
        None => baseline,
    };
    // The edge-alternative search: a line still routing badly (3+
    // bends, dashed) may reconnect an endpoint to an edge perpendicular
    // to its facing edge — the whole pipeline re-runs on the trial
    // assignment (the extension follows the swapped edges, the swapped
    // line leaves the corridor stack), so the plan's effective sizes
    // follow the **final** assignment (the caller renders them via
    // `Document::reroute`):
    let (shapes, sizes) = match optimize_edge_alternatives(
        squares,
        lines,
        &assign,
        &groups,
        &shapes,
        plan_score(&shapes, lines),
    ) {
        Some((shapes, final_assign)) => {
            let sizes = effective_sizes_from(squares, lines, &final_assign);
            (shapes, sizes)
        }
        None => (shapes, eff.clone()),
    };
    RoutePlan { shapes, sizes }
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
        // No corridor line (a line the edge-alternative search swapped
        // onto a different edge — it has no facing corridor): the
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
fn compress(pts: Vec<egui::Pos2>) -> Vec<egui::Pos2> {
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

