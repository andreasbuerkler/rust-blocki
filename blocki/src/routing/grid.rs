//! The sparse orthogonal candidate grid of one routing run: the x/y
//! coordinates the routed path may bend on (the rectangle edges inflated by
//! the clearance, the stub tips, the routed lines' coordinates, the
//! rule-15 pinned coordinates) and the per-node passability.
//! The canonical pipeline description lives in [`super`]'s header.

use eframe::egui;

use super::consts::{EPS, LINE_CLEARANCE, RECT_CLEARANCE};
use super::obstacles::Obstacles;
use super::rule15::{NO_EXIT, after_offset_of, exit_of, exit_port_spacings, exits_share, rule15_bends_of};

/// The A\* heap key: `(f, h, node index)` with a **total** order (the
/// f32s via [`f32::total_cmp`], the indices as the final tie-breaks) —
/// the heap pops in a fully deterministic order, which is what makes
/// the whole routing deterministic.
#[derive(PartialEq)]
pub(crate) struct Key(pub(crate) f32, pub(crate) f32, pub(crate) u32);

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
/// edges inflated by [`super::RECT_CLEARANCE`] (the corner-hugging lines), the
/// stub tips and ports of the two endpoints (required — the path must
/// be able to reach them), the coordinates of the already-routed
/// polylines ± [`super::LINE_CLEARANCE`] (hugging a routed line at the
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
pub(crate) struct Grid {
    /// The kept x coordinates, sorted ascending.
    pub(crate) xs: Vec<f32>,
    /// The kept y coordinates, sorted ascending.
    pub(crate) ys: Vec<f32>,
    /// Per node (`yi * xs.len() + xi`): whether the path may stand on
    /// the intersection — not inside any rectangle and at least
    /// [`super::RECT_CLEARANCE`] from every rectangle edge (the
    /// Euclidean-distance read, rules 6/14) and at least
    /// [`super::LINE_CLEARANCE`] from every routed polyline — the
    /// candidate's same-bundle lines keeping [`super::clearance_to`]'s
    /// clearance instead ([`super::Obstacles::point_clear`]).
    pub(crate) passable: Vec<bool>,
    /// Per node id (`yi * xs.len() + xi`) **and direction** `d` (the
    /// [`super::DIRS`] order: 0 = −x, 1 = +x, 2 = −y, 3 = +y), entry
    /// `run[id * 4 + d]` = the largest `k` such that the `k` steps from
    /// node `id` in direction `d` all stay inside the grid **and** land
    /// on passable nodes (k = 0 when the first step is out of bounds or
    /// not passable). Exactly the `k` the A\* ray scan computes per
    /// expansion (the A\* search's own ray scan): the scan breaks at
    /// the first
    /// out-of-bounds or `!passable` node, and the origin node's own
    /// passability is not part of it (the scan never tests it either) —
    /// so the table's `k` is the scan's `k`. Computed once per grid with
    /// four reverse-order sweeps in [`Grid::new`], making the
    /// per-expansion ray read O(1) ([`Grid::run_at`]) instead of a
    /// cell-by-cell walk.
    pub(crate) run: Vec<u32>,
}

impl Grid {
    /// Build the grid for the run between the two stub tips: `required`
    /// carries the tip (and port) coordinates that must survive the
    /// filtering, `obs` the obstacles whose ± clearance coordinates join
    /// the candidates, `exempt` the candidate's same-bundle routed line
    /// ids ([`super::Obstacles::bundle_mates`]) — their segments keep
    /// [`super::clearance_to`]'s clearance in the per-node passability
    /// read instead of the rule-5 minimum.
    pub(crate) fn new(
        tips: [(egui::Pos2, egui::Pos2); 2],
        obs: &Obstacles<'_>,
        exempt: &[u32],
    ) -> Self {
        #[cfg(test)]
        let _timer = super::time::Timer::new(super::time::Bucket::GridNew);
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
        #[cfg(test)]
        super::stats::note_grid(xs.len() * ys.len());
        // The per-node passability: the obstacle read
        // [`super::Obstacles::point_clear`] — the rects behind the
        // Euclidean-distance clamp test, the routed segments behind the
        // separating-axis prefilter (the same prefilter
        // [`super::Obstacles::seg_clear`] runs).
        let mut passable = vec![true; xs.len() * ys.len()];
        for (yi, &y) in ys.iter().enumerate() {
            for (xi, &x) in xs.iter().enumerate() {
                let p = egui::pos2(x, y);
                passable[yi * xs.len() + xi] = obs.point_clear(p, exempt);
            }
        }
        // The run-length table for the A\* ray lookups ([`Grid::run_at`]),
        // filled by four reverse-order sweeps — one per direction in the
        // [`super::DIRS`] order. Each entry reads only its **neighbour's**
        // entry in the same direction, which a reverse sweep has already
        // written: for +x the sweep walks `xi` descending (neighbour
        // `xi + 1` first), for −x ascending (`xi − 1` first), likewise
        // for +y/−y over `yi`; the far-edge rows/columns (no neighbour in
        // the direction) keep the initial 0. Each entry is then
        // `1 + run[neighbour]` when the neighbour is passable, else 0 —
        // the induction that makes `run[id, d]` the largest passable-step
        // count from `id` in direction `d`, the exact `k` of the old
        // per-expansion ray scan.
        let mut run = vec![0_u32; xs.len() * ys.len() * 4];
        for yi in 0..ys.len() {
            let base = yi * xs.len();
            // d = 1 (+x): xi descending, neighbour xi + 1 written first.
            for xi in (0..xs.len() - 1).rev() {
                let nb = base + xi + 1;
                if passable[nb] {
                    run[(base + xi) * 4 + 1] = 1 + run[nb * 4 + 1];
                }
            }
            // d = 0 (−x): xi ascending, neighbour xi − 1 written first.
            for xi in 1..xs.len() {
                let nb = base + xi - 1;
                if passable[nb] {
                    run[(base + xi) * 4] = 1 + run[nb * 4];
                }
            }
        }
        for xi in 0..xs.len() {
            // d = 3 (+y): yi descending, neighbour yi + 1 written first.
            for yi in (0..ys.len() - 1).rev() {
                let nb = (yi + 1) * xs.len() + xi;
                if passable[nb] {
                    run[(yi * xs.len() + xi) * 4 + 3] = 1 + run[nb * 4 + 3];
                }
            }
            // d = 2 (−y): yi ascending, neighbour yi − 1 written first.
            for yi in 1..ys.len() {
                let nb = (yi - 1) * xs.len() + xi;
                if passable[nb] {
                    run[(yi * xs.len() + xi) * 4 + 2] = 1 + run[nb * 4 + 2];
                }
            }
        }
        Self {
            xs,
            ys,
            passable,
            run,
        }
    }

    /// The node index of the point `p` — `None` when it is not a grid
    /// intersection or the node is not passable.
    pub(crate) fn node_at(&self, p: egui::Pos2) -> Option<usize> {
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
    pub(crate) fn point_of(&self, id: usize) -> egui::Pos2 {
        let xi = id % self.xs.len();
        let yi = id / self.xs.len();
        egui::pos2(self.xs[xi], self.ys[yi])
    }

    /// The run length of node `id` in direction `d` (the [`super::DIRS`]
    /// order: 0 = −x, 1 = +x, 2 = −y, 3 = +y) — the largest `k` such that
    /// the `k` steps from `id` in direction `d` all stay inside the grid
    /// and land on passable nodes (0 = the first step is out of bounds or
    /// not passable). The precomputed ([`Grid::new`]) O(1) form of the
    /// A\* ray scan's per-expansion walk (the field docs' equivalence);
    /// the origin node's own passability is **not** part of it.
    pub(crate) fn run_at(&self, id: usize, d: usize) -> u32 {
        debug_assert!(id * 4 + d < self.run.len());
        self.run[id * 4 + d]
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
