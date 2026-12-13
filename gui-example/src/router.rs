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
//!   `bends × BEND_PENALTY + off-line steps × OFF_STEP_PENALTY +
//!   steps`, so the bend count dominates and the path length breaks
//!   ties), **perpendicular** from the rectangle edge (the stub leaves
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
//!   with the fewest off-line steps).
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
//! 4. **Routing** — the lines are routed in id order with A* over the
//!    [`RoutingGrid`], preferring the route whose bends sit on the
//!    line's **corridor line** ([`corridor_targets`] — the centered
//!    stack at the connection spacing inside the facing edges' gap);
//!    each routed line marks its crossings as occupied.
//!
//! Cost: the grid is `129 × 129` crossings (the placeable region
//! `[-240, 400]²` at [`GRID_STEP`]); one [`route_all`] is
//! `O(S² + L · A*)` (S = rectangles, L = lines, A* over ≤ 66 k states).
//! It runs on every SVG build, on every line hit test and on every
//! Line-tool preview change — all small-document operations.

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
/// `bends × BEND_PENALTY + off-line steps × OFF_STEP_PENALTY +
/// steps`, so the bend count strictly dominates (a path is never
/// longer to save a bend — the largest possible step count, ~66 k, is
/// far below the penalty).
const BEND_PENALTY: i64 = 10_000_000_000;

/// The A* off-line-step penalty (the **corridor-line preference**):
/// every step onto a crossing off the line's corridor line (see
/// [`on_corridor_line`]) costs this much — far above any step count
/// (≤ ~66 k) and far below one bend, so among the least-bend routes
/// the one that hugs the corridor line wins, and a route that must
/// detour off it (the corridor line blocked or occupied by another
/// line) does so with the fewest off-line steps.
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
}

impl RoutingGrid {
    /// The grid with every rectangle (and its [`CLEARANCE`] spacing)
    /// marked unroutable, no crossings occupied yet.
    fn new(rects: &[egui::Rect]) -> Self {
        let mut blocked = vec![0_u8; NODES * NODES];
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
                    blocked[j as usize * NODES + i as usize] = 1;
                }
            }
        }
        // The grid lines (byte array): a unit segment is unroutable
        // when either of its two crossings is.
        let mut lines = vec![0_u8; 2 * SEGS];
        for j in 0..NODES {
            for i in 0..NODES - 1 {
                let b = blocked[j * NODES + i] | blocked[j * NODES + i + 1];
                lines[j * (NODES - 1) + i] = b; // horizontal (i,j)→(i+1,j)
                if j + 1 < NODES {
                    let b = blocked[j * NODES + i] | blocked[(j + 1) * NODES + i];
                    lines[SEGS + j * (NODES - 1) + i] = b; // vertical (i,j)→(i,j+1)
                }
            }
        }
        Self {
            lines,
            crossings: vec![0_u8; NODES * NODES],
            blocked,
        }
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
/// costs at least 1, bends cost more).
fn heuristic(node: usize, goal: usize) -> i64 {
    let (ni, nj) = (node % NODES, node / NODES);
    let (gi, gj) = (goal % NODES, goal / NODES);
    (ni.abs_diff(gi) + nj.abs_diff(gj)) as i64
}

/// `true` when the crossing `node` sits on the line's **corridor line**
/// — the grid line the bends belong on (see [`RoutingGrid::find_path`]):
/// a grid coordinate along the facing edges' run axis, equally spaced
/// inside the facing edges' gap ([`corridor_targets`]).
/// `vertical` selects the axis: `true` → the corridor line is the
/// **column** x = `c` (the facing edges are left/right, the line runs
/// along x); `false` → the corridor line is the **row** y = `c`
/// (top/bottom facing edges, the line runs along y).
fn on_corridor_line(node: usize, corridor: Option<(bool, f32)>) -> bool {
    let Some((vertical, c)) = corridor else {
        return true; // no corridor line (degenerate): every node is "on" it
    };
    if vertical {
        // The corridor line is the column x = c:
        WORLD_MIN + (node % NODES) as f32 * GRID_STEP == c
    } else {
        // The corridor line is the row y = c:
        WORLD_MIN + (node / NODES) as f32 * GRID_STEP == c
    }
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
    /// `corridor` is the line's corridor line (see [`on_corridor_line`]):
    /// every step onto a crossing **off** the corridor line additionally
    /// costs [`OFF_STEP_PENALTY`] — the bend count still dominates, so
    /// the bends sit on the corridor line inside the facing edges' gap
    /// whenever that does not cost a bend, and a route whose corridor
    /// line is blocked or occupied by an earlier line detours off it
    /// with the fewest off-line steps. The first pop of a state at
    /// the goal crossing is the optimal route (consistent heuristic).
    fn find_path(
        &self,
        start: usize,
        goal: usize,
        start_dir: usize,
        goal_dir: usize,
        corridor: Option<(bool, f32)>,
    ) -> Option<Vec<usize>> {
        if start == goal {
            return Some(vec![start]);
        }
        let mut g = vec![i64::MAX; NODES * NODES * 4];
        let mut parent = vec![u32::MAX; NODES * NODES * 4];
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
                + if on_corridor_line(next, corridor) {
                    0
                } else {
                    OFF_STEP_PENALTY
                };
            g[st] = cost;
            heap.push(Item {
                rev_f: std::cmp::Reverse(cost + heuristic(next, goal)),
                node: next as u32,
                dir: dir as u8,
            });
        }
        while let Some(item) = heap.pop() {
            let (node, dir) = (item.node as usize, item.dir as usize);
            let st = node * 4 + dir;
            // Stale entry (the state was improved after the push)?
            if item.rev_f.0 != g[st] + heuristic(node, goal) {
                continue;
            }
            if node == goal {
                let mut path = vec![node];
                let mut cur = st;
                while parent[cur] != u32::MAX {
                    cur = parent[cur] as usize;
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
                // off-line penalty (the corridor-line preference).
                let turn = nd != dir;
                let arrival_bend = next == goal && nd != goal_dir;
                let cost = 1
                    + if turn { BEND_PENALTY } else { 0 }
                    + if arrival_bend { BEND_PENALTY } else { 0 }
                    + if on_corridor_line(next, corridor) {
                        0
                    } else {
                        OFF_STEP_PENALTY
                    };
                let ng = g[st] + cost;
                let mst = next * 4 + nd;
                if ng < g[mst] {
                    g[mst] = ng;
                    parent[mst] = st as u32;
                    heap.push(Item {
                        rev_f: std::cmp::Reverse(ng + heuristic(next, goal)),
                        node: next as u32,
                        dir: nd as u8,
                    });
                }
            }
        }
        None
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
/// on (see [`on_corridor_line`]).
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
/// lines, then fewest off-line steps, then shortest. The result is a
/// strong preference in the real A*, too — the bend count still
/// dominates, but among the least-bend routes the one hugging the
/// corridor line wins.
///
/// Returns `(vertical, c)` per line — `None` for a line without an
/// assignment (a missing endpoint rectangle or a self-loop):
/// `vertical = true` → the corridor line is the **column** x = `c` (the
/// facing edges are left/right, the line runs along x); `false` → the
/// **row** y = `c` (top/bottom facing edges, the line runs along y).
fn corridor_targets(
    lines: &[Line],
    assign: &[Option<Assign>],
    eff_by_id: &HashMap<u32, egui::Rect>,
    eff_rects: &[egui::Rect],
    conns: &[(Option<Conn>, Option<Conn>)],
) -> Vec<Option<(bool, f32)>> {
    let mut out: Vec<Option<(bool, f32)>> = vec![None; lines.len()];
    // The lines grouped by their rectangle pair (the pair determines
    // the facing edges and the gap — both directions of a pair share
    // the corridor):
    let mut groups: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (li, line) in lines.iter().enumerate() {
        if assign[li].is_some() {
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
        // keep the best: fewest failed lines, then fewest off-line
        // steps, then shortest — the assignment where every line lands
        // on its corridor line.
        let mut best: Option<((usize, usize, usize), Vec<Option<(bool, f32)>>)> = None;
        for cand in &cands {
            let mut sim = RoutingGrid::new(eff_rects);
            let (mut failed, mut off, mut steps) = (0_usize, 0_usize, 0_usize);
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
                        off += path
                            .iter()
                            .filter(|&&node| !on_corridor_line(node, target))
                            .count();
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
struct Assign {
    from_edge: usize,
    to_edge: usize,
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
pub(crate) struct RoutePlan {
    shapes: HashMap<u32, LineShape>,
}

impl RoutePlan {
    /// The shape of `line` — `None` when the line has no shape (a
    /// missing endpoint rectangle or a self-loop).
    pub(crate) fn shape_of(&self, line: &Line) -> Option<&LineShape> {
        self.shapes.get(&line.id)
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

/// The connection points of every line: the `(from, to)` [`Conn`]s,
/// **equally spaced** along each rectangle edge — the lines on one
/// edge are ordered by their other endpoint's position along it (ties
/// by line id), and the `i`-th of `n` sits at `i·L/(n+1)` of the edge.
/// For several lines the edge length `L` is a multiple of
/// `GRID_STEP·(n+1)` (the equal-spacing extension — [`needed_len`]):
/// every gap, line-to-line *and* line-to-edge, is an equal multiple
/// of the grid step, so every connection point lands on the grid
/// exactly. A lone line lands in the middle (`L/2`, quantized to the
/// grid). An edge that runs out of connection points was already
/// extended by [`effective_sizes_from`].
fn connection_points(
    squares: &[Rectangle],
    eff_rects: &[egui::Rect],
    lines: &[Line],
    assign: &[Option<Assign>],
) -> Vec<(Option<Conn>, Option<Conn>)> {
    let by_id: HashMap<u32, &Rectangle> = squares.iter().map(|s| (s.id, s)).collect();
    // (key along the edge, line id, line idx, is_from) per
    // (rectangle, edge):
    let mut groups: Vec<[Vec<(f32, u32, usize, bool)>; 4]> = vec![Default::default(); squares.len()];
    let pos: HashMap<u32, usize> = squares.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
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
    let mut conns: Vec<(Option<Conn>, Option<Conn>)> =
        (0..lines.len()).map(|_| (None, None)).collect();
    for (si, edges) in groups.into_iter().enumerate() {
        for (edge, mut group) in edges.into_iter().enumerate() {
            let n = group.len();
            if n == 0 {
                continue;
            }
            group.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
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

/// Route every line of the document — the whole routing pipeline (the
/// module docs above): the facing-edge assignment, the effective sizes
/// (the automatic rectangle extension — capacity and equal spacing),
/// the equally spaced connection points, and the A* route per line in
/// id order over the
/// [`RoutingGrid`] (each routed line marks its crossings as occupied,
/// so later lines never cross, overlap or touch it).
///
/// A line without a valid grid route (a blocked or occupied stub
/// crossing, or no path) gets the dashed fallback shape instead
/// ([`fallback_points`]) — it still connects its two rectangles, just
/// not on the grid.
///
/// The Line tool's preview runs the same pipeline with the candidate
/// line appended (id `u32::MAX` — it routes last), so the preview shows
/// the route (and any rectangle extension) the commit will produce.
pub(crate) fn route_all(squares: &[Rectangle], lines: &[Line]) -> RoutePlan {
    let mut shapes = HashMap::new();
    let assign = assignments(squares, lines);
    let eff = effective_sizes_from(squares, lines, &assign);
    let eff_rects: Vec<egui::Rect> = squares
        .iter()
        .zip(&eff)
        .map(|(sq, e)| egui::Rect::from_min_size(sq.base_rect().min, *e))
        .collect();
    let conns = connection_points(squares, &eff_rects, lines, &assign);
    let eff_by_id: HashMap<u32, egui::Rect> = squares
        .iter()
        .zip(&eff_rects)
        .map(|(sq, r)| (sq.id, *r))
        .collect();
    // The per-line corridor lines — the equal spacing of the bends
    // The per-line corridor lines — the centered stack of the lines'
    // bend corridors inside each facing gap (simulated per group):
    let corridors = corridor_targets(lines, &assign, &eff_by_id, &eff_rects, &conns);
    let mut grid = RoutingGrid::new(&eff_rects);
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
    RoutePlan { shapes }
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
        // No corridor line (degenerate — an assigned pair always has
        // one): the single corner on the dominant axis:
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
