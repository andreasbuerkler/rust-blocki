//! The predictive **bend placement** (the track assignment —
//! [doc/PLAN_TRACK_ASSIGNMENT.md](../doc/PLAN_TRACK_ASSIGNMENT.md)):
//! the **repair layer** for the layouts the greedy A\* search cannot
//! route solid (the reported squares.svg v0.3.4: the 2→1 line's stub
//! sealed — all 720 line permutations dashed). The router runs the A\*
//! pass first and calls this only where a line went dashed; the
//! predicted plan replaces the A\* one only where it routes strictly
//! fewer lines dashed — a document the search routes solid keeps its
//! plan untouched, so a regression is impossible.
//!
//! The placement: a line whose endpoints sit on a pair of opposing
//! edges has its bends **assigned, not searched** — the line claims its
//! own **track** (the bend column of a left/right gap, the bend row of
//! a top/bottom gap). **Pass 1** is corridor-aimed — every line takes
//! the free candidate track nearest its corridor line (the centered
//! stack's column/row). **Pass 2** (when pass 1 leaves a line out) is
//! the feasibility order — the candidates enumerated **outward from the
//! gap's canonical edge in slot order**, which is what dense
//! shared-edge layouts need (the reported squares.svg: the four lines
//! on rect 2's right edge take the tracks x = 60/65/70/75 in their slot
//! order, and the centre-first alternative walls the second line's
//! arrival row in). A candidate is skipped when it carries **another
//! line's stub mouth within the line's leg span** (a leg through a stub
//! mouth walls that line's stub in) or an **allocated track whose leg
//! span overlaps** (a column may be shared only where the spans are
//! disjoint). The polyline is built directly and **validated** against
//! a fresh routing grid — every crossing routable and unoccupied, no
//! other line's stub mouth touched — before it is committed (its
//! crossings marked); a line whose validation fails walks to its next
//! candidate. A pass that leaves **any** gap line unplaced is
//! discarded whole (the all-or-nothing rule — a partial prediction
//! would leave marks for the fallback lines' A\* to trip over).
//!
//! A pure function of the geometry — the processing order is the
//! canonical end, the slot coordinate and the line id (the collinear
//! tie-break, as everywhere) — so the same document assigns the same
//! tracks under any line-id permutation: the plan is **order
//! independent by construction**. The predicted route of a gap line is
//! **bend-optimal whenever feasible**: straight (0 bends) when the
//! stubs align, else exactly the two bends opposing edges force — the
//! minimum possible (arriving at a facing edge requires travel along
//! it, so one bend can never connect two different stub rows).

use std::collections::HashMap;

use eframe::egui;

use crate::model::{LineShape, GRID_STEP, WORLD_MAX, WORLD_MIN};
use crate::router::{compress, stub_node, RoutingGrid, CLEARANCE};

/// Coordinate tolerance (SVG units) for the on-grid and alignment
/// checks — the same hair's breadth as the router's (every coordinate
/// in the app is a multiple of [`GRID_STEP`]).
const EPS: f32 = 1e-3;

/// One gap line's track-planning input — the router converts its
/// per-line state (the assignment, the connections, the gap structure)
/// into this plain form:
#[derive(Clone)]
pub(crate) struct GapLine {
    /// The line's id — the collinear tie-break, as everywhere.
    pub(crate) id: u32,
    /// The gap's canonical end (the smaller-corner rectangle's corner
    /// and its facing edge — the sorted pair's first entry): the
    /// geometry-only ordering key. Lines of one gap share it, and so do
    /// the lines of the gaps sharing that canonical edge (the reported
    /// squares.svg: all four lines on rect 2's right edge) — they then
    /// interleave by their slot coordinates into one outward track
    /// sequence.
    pub(crate) canon_end: (f32, f32, usize),
    /// The line's slot coordinate on the canonical edge (the run-axis
    /// coordinate of its connection there) — the within-edge order.
    pub(crate) canon_coord: f32,
    /// `true` when the gap's facing edges are left/right (the track is
    /// a **column**, the legs run along rows); `false` for top/bottom
    /// (the track is a **row**, the legs run along columns).
    pub(crate) vertical: bool,
    /// The canonical edge's coordinate along the track axis (x for a
    /// column track, y for a row track) — where the candidates start.
    pub(crate) canon_axis: f32,
    /// The direction from the canonical edge into the gap along the
    /// track axis (+1 / −1) — the outward enumeration direction.
    pub(crate) outward: f32,
    /// The opposite facing edge's coordinate along the track axis —
    /// the candidate range ends [`CLEARANCE`] short of it.
    pub(crate) far_axis: f32,
    /// The line's **corridor line** — the column/row its bends aim for
    /// (the gap's centered stack's position on the track axis, see
    /// [`crate::router::corridor_targets`]): the candidate tracks are
    /// enumerated by their distance from it, nearest first — the
    /// corridor preference of the A* pass, made constructive. `None`
    /// (no stack — cannot happen for a facing-edge line, but the
    /// conversion guards it anyway) falls back to the pure outward walk
    /// from the canonical edge.
    pub(crate) ideal: Option<f32>,
    /// The `from` endpoint's connection point and stub crossing.
    pub(crate) from_pos: egui::Pos2,
    pub(crate) from_stub: usize,
    /// The `to` endpoint's connection point and stub crossing.
    pub(crate) to_pos: egui::Pos2,
    pub(crate) to_stub: usize,
}

/// One line's stub mouth — a grid crossing a stub leaves through (the
/// connection point's [`CLEARANCE`]-outward first crossing). No
/// predicted leg may touch another line's mouth (it would wall that
/// line's stub in — the failure the whole prediction exists to
/// prevent), so the candidate filter and the commit validation both
/// check against the mouths.
pub(crate) struct StubMouth {
    /// The stub crossing's grid node.
    pub(crate) node: usize,
    /// The line the stub belongs to (its own mouths are exempt — a
    /// track runs into its own stub by design).
    pub(crate) line: u32,
}

/// The predicted shapes, keyed by the line id — the lines the track
/// assignment placed, **committed**: their crossings are marked on the
/// returned grid, which the caller (the router's repair layer) hands to
/// a second A\* pass for the lines outside the gap band. Empty when
/// neither pass covers the band — the caller then keeps the first
/// (A\*) plan.
///
/// **Two passes** (the preference, then feasibility): pass 1 is
/// corridor-aimed — every line takes the free candidate track nearest
/// its **corridor line** (the gap's centered stack position, see
/// [`crate::router::corridor_targets`]): a lone line on the quantized
/// gap middle, a stacked gap's lines on their centered columns/rows.
/// If that places **every** gap line, it is the plan. If any line ran
/// out of candidates, pass 2 retries the whole band in the **nesting
/// order** — outward from the canonical edge in slot order — which is
/// what dense shared-edge layouts need (the reported squares.svg: one
/// edge carrying two gaps' lines, where the corridor stack's spacing
/// overestimates the real stub spacing and the committed legs wall the
/// neighbours out): the bend count dominates, the corridor is a
/// preference.
///
/// **All-or-nothing:** a pass that leaves any gap line unplaced is
/// **discarded whole** — the returned grid comes back unmarked and the
/// shapes empty, and every line rides the A\* pass as before. A partial
/// prediction would leave its marks behind for the fallback lines' A\*
/// to trip over (the committed legs wall the unplaced lines' routes —
/// the v5 document's stub-guard dance the greedy search used to find),
/// so prediction only ever runs when it covers the entire gap-line
/// band: **a regression is impossible by construction**. Both passes
/// are pure functions of the geometry — the plan is order independent
/// by construction.
pub(crate) fn predict(
    eff_rects: &[egui::Rect],
    gap_lines: &[GapLine],
    mouths: &[StubMouth],
) -> (HashMap<u32, LineShape>, RoutingGrid) {
    // Pass 1 — the corridor-aimed preference:
    let (shapes, grid) = allocate(eff_rects, gap_lines, mouths, true);
    if shapes.len() == gap_lines.len() {
        return (shapes, grid);
    }
    // Pass 2 — the feasibility order (outward nesting, no corridor
    // aim): fresh grid, the whole band re-allocated:
    let (shapes, grid) = allocate(eff_rects, gap_lines, mouths, false);
    if shapes.len() == gap_lines.len() {
        return (shapes, grid);
    }
    // Neither pass covers the band — no prediction at all (the grid
    // stays unmarked; the A* pass routes everything as before):
    (HashMap::new(), RoutingGrid::new(eff_rects))
}

/// One allocation pass on a fresh grid: the gap lines processed in the
/// canonical order (the canonical end, the slot coordinate on it, the
/// id — the collinear tie-break), each taking its dedicated track. With
/// `aim_corridor` the candidate tracks are ordered by their distance
/// from the line's corridor line (nearest first, ties outward); without
/// it the pure outward walk from the canonical edge. Returns the
/// predicted shapes and the grid marked with their crossings.
fn allocate(
    eff_rects: &[egui::Rect],
    gap_lines: &[GapLine],
    mouths: &[StubMouth],
    aim_corridor: bool,
) -> (HashMap<u32, LineShape>, RoutingGrid) {
    let mut grid = RoutingGrid::new(eff_rects);
    let mut shapes = HashMap::new();
    // The processing order: the canonical end first (geometry), then
    // the slot coordinate on it, then the id (the collinear tie-break):
    let mut order: Vec<usize> = (0..gap_lines.len()).collect();
    order.sort_by(|&x, &y| {
        let (a, b) = (&gap_lines[x], &gap_lines[y]);
        end_cmp(a.canon_end, b.canon_end)
            .then(a.canon_coord.total_cmp(&b.canon_coord))
            .then(a.id.cmp(&b.id))
    });
    // The allocated tracks: (vertical?, axis coordinate, leg span) —
    // the overlap guard that keeps two lines off the same column (row)
    // where their legs could reach the same crossing:
    let mut allocated: Vec<(bool, f32, f32, f32)> = Vec::new();
    for &li in &order {
        let g = &gap_lines[li];
        let sa = grid.node_pos(g.from_stub);
        let sb = grid.node_pos(g.to_stub);
        // The stubs' coordinates: `along` on the run axis (the row a
        // column-track's leg runs along / the column a row-track's leg
        // runs along), `cross` on the track axis:
        let (a_from, a_to, c_from, c_to) = if g.vertical {
            (sa.y, sb.y, sa.x, sb.x)
        } else {
            (sa.x, sb.x, sa.y, sb.y)
        };
        let (lo, hi) = (a_from.min(a_to), a_from.max(a_to));
        // The straight case: the stubs already align on one axis — the
        // line runs straight between them, no track at all. A straight
        // path that does not validate falls through to the search (the
        // A* finds the least-bend detour if one exists):
        if (a_from - a_to).abs() < EPS || (c_from - c_to).abs() < EPS {
            let nodes = leg_nodes(sa, sb);
            if validate(&nodes, g.id, mouths, &grid) {
                commit(&mut grid, &mut shapes, g, &nodes, None, &mut allocated);
            }
            continue;
        }
        // The candidate tracks: every grid column/row of the band
        // between the facing edges (CLEARANCE short of each), ordered
        // by the distance from the line's **corridor line** — nearest
        // first, ties broken outward from the canonical edge (the slot
        // order's nesting direction): the corridor preference made
        // constructive — a lone line takes the quantized gap middle, a
        // stacked gap's lines their centered columns/rows, and a blocked
        // corridor detours to the nearest free track ("as close to the
        // stack as the occupancy allows"). A line without a corridor
        // walks purely outward from the canonical edge:
        let reach = (g.far_axis - g.canon_axis) * g.outward - CLEARANCE;
        let mut candidates: Vec<f32> = Vec::new();
        let mut d = CLEARANCE;
        while d <= reach + EPS {
            candidates.push(g.canon_axis + g.outward * d);
            d += GRID_STEP;
        }
        // The corridor the pass aims for (pass 2 ignores it — the pure
        // outward walk):
        let ideal = if aim_corridor { g.ideal } else { None };
        let ideal_dist = |c: f32| match ideal {
            Some(i) => (c - i).abs(),
            None => 0.0,
        };
        let outward_dist = |c: f32| (c - g.canon_axis) * g.outward;
        candidates.sort_by(|&x, &y| {
            ideal_dist(x)
                .total_cmp(&ideal_dist(y))
                .then(outward_dist(x).total_cmp(&outward_dist(y)))
        });
        for &coord in &candidates {
            // The exclusions: another line's stub mouth within the leg
            // span on this track, and an allocated track whose leg span
            // overlaps this one (sharing where the spans are disjoint
            // is allowed — the legs never reach the same crossing):
            let mouth_hit = mouths.iter().any(|m| {
                m.line != g.id
                    && axis_of(&grid, m.node, g.vertical) == coord
                    && along_of(&grid, m.node, g.vertical) >= lo - EPS
                    && along_of(&grid, m.node, g.vertical) <= hi + EPS
            });
            let alloc_hit = allocated.iter().any(|&(v, c, l, h)| {
                v == g.vertical && (c - coord).abs() < EPS && l <= hi + EPS && lo - EPS <= h
            });
            if !mouth_hit && !alloc_hit {
                let nodes = track_nodes(g, coord, sa, sb, a_from, a_to);
                if validate(&nodes, g.id, mouths, &grid) {
                    commit(&mut grid, &mut shapes, g, &nodes, Some((coord, lo, hi)), &mut allocated);
                    break; // the track is taken
                }
            }
        }
    }
    (shapes, grid)
}

/// Commit a predicted line: mark its crossings, record its track (the
/// `(coord, lo, hi)` of a track line — `None` for the straight case —
/// for the overlap guard) and store its shape.
fn commit(
    grid: &mut RoutingGrid,
    shapes: &mut HashMap<u32, LineShape>,
    g: &GapLine,
    nodes: &[usize],
    track: Option<(f32, f32, f32)>,
    allocated: &mut Vec<(bool, f32, f32, f32)>,
) {
    grid.mark(nodes);
    if let Some((coord, lo, hi)) = track {
        allocated.push((g.vertical, coord, lo, hi));
    }
    let mut pts = vec![g.from_pos];
    pts.extend(nodes.iter().map(|&n| grid.node_pos(n)));
    pts.push(g.to_pos);
    shapes.insert(
        g.id,
        LineShape {
            points: compress(pts),
            dashed: false,
        },
    );
}

/// The commit validation: every crossing of the polyline routable and
/// unoccupied on the grid (the keep-out, the clearance and the
/// no-shared-crossing rules — a segment is routable exactly when both
/// its crossings are), and no crossing on another line's stub mouth.
fn validate(nodes: &[usize], id: u32, mouths: &[StubMouth], grid: &RoutingGrid) -> bool {
    nodes.iter().all(|&n| {
        grid.is_free(n) && !mouths.iter().any(|m| m.node == n && m.line != id)
    })
}

/// The crossings along the segment between the two aligned stub
/// crossings `sa`, `sb` (they share a row or a column), **in order from
/// `sa` to `sb`** (the direction matters — the polyline runs from one
/// endpoint's stub to the other's).
fn leg_nodes(sa: egui::Pos2, sb: egui::Pos2) -> Vec<usize> {
    let mut nodes = Vec::new();
    let horizontal = (sa.y - sb.y).abs() < EPS;
    let (fixed, start_v, end_v) = if horizontal {
        (sa.y, sa.x, sb.x)
    } else {
        (sa.x, sa.y, sb.y)
    };
    let dir = if start_v <= end_v { GRID_STEP } else { -GRID_STEP };
    let mut v = start_v;
    // The coordinates are exact grid multiples, so the walk always
    // lands on `end_v`; the counter is the off-grid safety net:
    for _ in 0..((WORLD_MAX - WORLD_MIN) / GRID_STEP) as usize + 2 {
        let p = if horizontal {
            egui::pos2(v, fixed)
        } else {
            egui::pos2(fixed, v)
        };
        if let Some(n) = stub_node(p) {
            nodes.push(n);
        }
        if (v - end_v).abs() < EPS {
            break;
        }
        v += dir;
    }
    nodes
}

/// The crossings of the line's full polyline on the track `coord`: the
/// leg from the `from` stub to the first bend, the bend leg along the
/// track, the leg from the second bend to the `to` stub — the shared
/// bends de-duplicated.
fn track_nodes(
    g: &GapLine,
    coord: f32,
    sa: egui::Pos2,
    sb: egui::Pos2,
    a_from: f32,
    a_to: f32,
) -> Vec<usize> {
    // The bends: (track coordinate, the stub's run-axis coordinate):
    let b1 = if g.vertical {
        egui::pos2(coord, a_from)
    } else {
        egui::pos2(a_from, coord)
    };
    let b2 = if g.vertical {
        egui::pos2(coord, a_to)
    } else {
        egui::pos2(a_to, coord)
    };
    let mut nodes: Vec<usize> = Vec::new();
    for leg in [leg_nodes(sa, b1), leg_nodes(b1, b2), leg_nodes(b2, sb)] {
        for n in leg {
            if nodes.last() != Some(&n) {
                nodes.push(n);
            }
        }
    }
    nodes
}

/// A mouth node's coordinate on the track axis (`true`: x — the column;
/// `false`: y — the row).
fn axis_of(grid: &RoutingGrid, node: usize, vertical: bool) -> f32 {
    let p = grid.node_pos(node);
    if vertical {
        p.x
    } else {
        p.y
    }
}

/// A mouth node's coordinate on the run axis (the leg-span axis: `true`
/// — column tracks — the row y; `false` — row tracks — the column x).
fn along_of(grid: &RoutingGrid, node: usize, vertical: bool) -> f32 {
    let p = grid.node_pos(node);
    if vertical {
        p.y
    } else {
        p.x
    }
}

/// The canonical ends' comparison — the same geometry-only order as the
/// router's gap sorting (x, then y, then the edge index).
fn end_cmp(a: (f32, f32, usize), b: (f32, f32, usize)) -> std::cmp::Ordering {
    a.0.total_cmp(&b.0)
        .then(a.1.total_cmp(&b.1))
        .then(a.2.cmp(&b.2))
}

#[cfg(test)]
#[path = "../test/trackplan_tests.rs"]
pub(crate) mod tests;