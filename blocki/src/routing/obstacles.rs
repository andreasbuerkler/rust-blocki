//! The obstacle set one line is routed against: every rectangle at
//! [`super::RECT_CLEARANCE`] Euclidean distance and the already-routed
//! polylines at [`super::LINE_CLEARANCE`], with the rule-15 bend table and
//! the edge-ports table precomputed once per construction.
//! The canonical pipeline description lives in [`super`]'s header.

use eframe::egui;

use super::consts::{EPS, LINE_CLEARANCE, RECT_CLEARANCE};
use super::geometry::{seg_near_rect, seg_seg_distance};
use super::ports::Port;
use super::rule15::{EdgePort, NO_EXIT, Rule15Bend, exit_of};
use crate::model::Rectangle;

/// The obstacle set one line is routed against: every rectangle (rule 6:
/// the line may not come within [`super::RECT_CLEARANCE`] of any rectangle
/// edge — the rect read as a **Euclidean distance**, [`super::seg_near_rect`],
/// not as an inflated box) and the polylines of the already-routed lines
/// (rule 5: a line may not come within [`super::LINE_CLEARANCE`] of another
/// line, and may never cross or overlap one — the minimum is waived for
/// the **same-bundle** lines, [`Obstacles::bundle_mates`]: their spacing
/// is rule 15's bundle spacing, they keep rule 4 only — no crossing, no
/// touching). Unroutable lines are **not** obstacles.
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
pub(crate) struct Obstacles<'a> {
    /// Every rectangle of the document.
    pub(crate) rects: &'a [Rectangle],
    /// The routable lines routed so far, in routing order: their raw
    /// polyline (port → stub tip → bends → stub tip → port).
    pub(crate) routed: &'a [(u32, Vec<egui::Pos2>)],
    /// The rule-15 bend table of the routed lines ([`super::rule15_bends_of`],
    /// built incrementally as the lines route): the flat bend list the
    /// rule-15 checks read.
    pub(crate) bends: &'a [Rule15Bend],
    /// The routed lines' **ports per `(rectangle, edge)`** — the along-edge
    /// coordinates ([`super::port_coord_on`]) of every routed line's two ports on
    /// each `(rectangle, edge)` they sit on: the port set rule 15's
    /// **neighbouring** scope reads (no other port of the edge sits strictly
    /// between a pair's ports — rule 15's options apply per neighbouring
    /// pair only; the distances of non-neighbouring members follow from the
    /// equal neighbouring gaps, rule 12). Built once here (the routed list
    /// only grows), the candidate line's own port is checked against it.
    pub(crate) edge_ports: Vec<EdgePort>,
    /// The routed polylines flattened into their segments, each with
    /// its AABB — the [`Obstacles::seg_clear`] pre-filter (see there).
    segs: Vec<RoutedSeg>,
    /// The uniform-grid bucket index over [`Self::segs`] (built once in
    /// [`Obstacles::new`]): a `cols`×`rows` grid of cells of size
    /// [`LINE_CLEARANCE`] tiling the segment AABBs' extent inflated by
    /// one cell, the origin `(ox, oy)` the inflated min corner;
    /// `buckets[cy * cols + cx]` holds the indices of the segments
    /// whose AABBs overlap cell `(cx, cy)`. The `for_each_nearby`
    /// query — the index only **narrows the scan**, the
    /// per-segment tests are unchanged (the safety argument lives
    /// there). Degenerate: `cols * rows == 1` (an extent too large for
    /// the cap, or a single segment) makes the index scan-all; empty
    /// `segs` leaves `buckets` empty (the queries return nothing).
    cols: usize,
    rows: usize,
    /// The grid origin — the min corner of the (inflated) extent.
    ox: f32,
    oy: f32,
    buckets: Vec<Vec<u32>>,
    /// The number of **leading** `routed` entries that are frozen
    /// carryover routes — the final routes of the components routed
    /// before this one in [`super::route_all`]. They bind their clearance and
    /// their passability like any routed line, but they never join the
    /// grid's hug coordinates: the grid of this component's search
    /// stays the grid of the component alone, so a far-away frozen
    /// route cannot renumber the nodes and shift the tie-breaks of
    /// this component's picture (the components are line-disconnected,
    /// so the frozen routes share no rectangle — and no bundle — with
    /// this component's lines anyway).
    pub(crate) frozen: usize,
}

/// One flattened routed segment with its axis-aligned bounding box —
/// the [`Obstacles::seg_clear`] pre-filter's pair — and the id of the
/// routed line it belongs to (the rule-5 bundle exemption reads it:
/// [`Obstacles::bundle_mates`]).
struct RoutedSeg {
    /// The id of the routed line the segment belongs to.
    id: u32,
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
    /// grid's hug coordinates; [`super::ripup`] passes the component's
    /// frozen count, the unit tests pass 0.
    pub(crate) fn new(
        rects: &'a [Rectangle],
        routed: &'a [(u32, Vec<egui::Pos2>)],
        bends: &'a [Rule15Bend],
        frozen: usize,
    ) -> Self {
        #[cfg(test)]
        let _timer = super::time::Timer::new(super::time::Bucket::ObstaclesNew);
        let mut segs = Vec::new();
        for (id, poly) in routed {
            for w in poly.windows(2) {
                let (a, b) = (w[0], w[1]);
                segs.push(RoutedSeg {
                    id: *id,
                    a,
                    b,
                    x0: a.x.min(b.x),
                    y0: a.y.min(b.y),
                    x1: a.x.max(b.x),
                    y1: a.y.max(b.y),
                });
            }
        }
        // The uniform-grid bucket index over segs (see the field docs):
        // the cell size is the line clearance, the extent the segment
        // AABBs inflated by one cell; an extent needing more than
        // GRID_MAX cells per axis degenerates to a single cell covering
        // everything (scan-all — the index only narrows the queries,
        // correctness is unaffected).
        const GRID_MAX: usize = 128;
        let (cols, rows, ox, oy) = if segs.is_empty() {
            (0, 0, 0.0, 0.0)
        } else {
            let (mut minx, mut miny) = (f32::INFINITY, f32::INFINITY);
            let (mut maxx, mut maxy) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
            for s in &segs {
                minx = minx.min(s.x0);
                miny = miny.min(s.y0);
                maxx = maxx.max(s.x1);
                maxy = maxy.max(s.y1);
            }
            let (ox, oy) = (minx - LINE_CLEARANCE, miny - LINE_CLEARANCE);
            let cols = ((((maxx + LINE_CLEARANCE) - ox) / LINE_CLEARANCE).ceil() as usize).max(1);
            let rows = ((((maxy + LINE_CLEARANCE) - oy) / LINE_CLEARANCE).ceil() as usize).max(1);
            if cols > GRID_MAX || rows > GRID_MAX {
                (1, 1, ox, oy)
            } else {
                (cols, rows, ox, oy)
            }
        };
        let mut buckets = vec![Vec::new(); cols * rows];
        for (idx, s) in segs.iter().enumerate() {
            let (cx0, cx1) = (cell_of(s.x0, ox, cols), cell_of(s.x1, ox, cols));
            let (cy0, cy1) = (cell_of(s.y0, oy, rows), cell_of(s.y1, oy, rows));
            for cy in cy0..=cy1 {
                for cx in cx0..=cx1 {
                    buckets[cy * cols + cx].push(idx as u32);
                }
            }
        }
        let edge_ports =
            super::rule15::edge_ports_of(routed.iter().map(|(_, poly)| poly.as_slice()), rects);
        Self {
            rects,
            routed,
            bends,
            edge_ports,
            segs,
            cols,
            rows,
            ox,
            oy,
            buckets,
            frozen,
        }
    }

    /// The ids of the routed lines that share one of the candidate
    /// line's `(rectangle, edge)` exits with it — the **same-bundle**
    /// lines (rule 15: "lines that exit or arrive at ports on the same
    /// edge of the same rectangle always form a bundle"). Their mutual
    /// distance is rule 15's bundle spacing, **exempt from rule 5's
    /// minimum** (the user's clarification: rule 5 is valid only for
    /// lines that do not belong to the same bundle) — they keep rule 4
    /// only: no crossing, no touching. `exits` are the candidate's two
    /// `(rectangle, edge)` exits ([`super::exit_of`] of its ports); the
    /// [`NO_EXIT`] sentinel never matches (a degenerate line is no
    /// bundle's member). The frozen carryovers share no `(rectangle,
    /// edge)` with this component's lines (the components are
    /// line-disconnected), so they never come out as mates.
    pub(crate) fn bundle_mates(&self, exits: &[(u32, usize); 2]) -> Vec<u32> {
        self.routed
            .iter()
            .filter(|(_, poly)| {
                let theirs = [
                    exit_of(poly[0], self.rects).unwrap_or(NO_EXIT),
                    exit_of(poly[poly.len() - 1], self.rects).unwrap_or(NO_EXIT),
                ];
                exits
                    .iter()
                    .any(|e| *e != NO_EXIT && theirs.contains(e))
            })
            .map(|(id, _)| *id)
            .collect()
    }

    /// True when the segment `p`–`q` may carry routed line: at least
    /// [`super::RECT_CLEARANCE`] from every rectangle — the Euclidean-distance
    /// read [`super::seg_near_rect`] — and at least [`super::LINE_CLEARANCE`]
    /// away from every routed polyline, except the **same-bundle** lines
    /// `exempt` ([`Obstacles::bundle_mates`]), which keep [`clearance_to`]
    /// instead (rule 5 waived, rule 4's no-crossing/no-touching binding).
    ///
    /// The routed-segment scan runs **flat** over [`Self::segs`] rather than
    /// through the uniform-grid index [`Self::point_clear`] queries: measured
    /// on the dense 13-line scene, the grid's per-query overhead plus
    /// the long-ray fallbacks (a fifth of the hop tests span enough
    /// cells to scan everything anyway) cost more than the flat
    /// prefilter scan at these segment counts (~22 on average) — the
    /// index pays off for point queries only.
    pub(crate) fn seg_clear(&self, p: egui::Pos2, q: egui::Pos2, exempt: &[u32]) -> bool {
        #[cfg(test)]
        let _timer = super::time::Timer::new(super::time::Bucket::SegClear);
        #[cfg(test)]
        super::stats::note_seg_clear();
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
        // Flat on purpose — the measurement behind it lives in the
        // method docs.
        self.segs.iter().all(|s| {
            let gap_x = (s.x0 - hx1).max(hx0 - s.x1);
            let gap_y = (s.y0 - hy1).max(hy0 - s.y1);
            let clearance = clearance_to(s.id, exempt);
            gap_x.max(gap_y) >= clearance - EPS
                || seg_seg_distance(p, q, s.a, s.b) >= clearance - EPS
        })
    }

    /// True when the point `p` may stand as a grid node: at least
    /// [`super::RECT_CLEARANCE`] from every rectangle — the Euclidean-distance
    /// clamp read [`super::point_near_rect`] — and at least
    /// [`super::LINE_CLEARANCE`] from every routed polyline segment, except
    /// the **same-bundle** lines `exempt` ([`Obstacles::bundle_mates`]),
    /// which keep [`clearance_to`] instead. The segments are the ones
    /// [`Obstacles::new`] already flattened (the frozen carryovers
    /// included — they bind their passability like any routed line),
    /// tested behind the separating-axis prefilter of
    /// [`Obstacles::seg_clear`]'s kind: a gap of at least the clearance
    /// between the point and a segment's AABB on either axis proves the
    /// distance (every point of the segment sits within the AABB's span on
    /// both axes), so the exact distance test only runs on the pairs that
    /// can matter — the result is unchanged.
    pub(crate) fn point_clear(&self, p: egui::Pos2, exempt: &[u32]) -> bool {
        #[cfg(test)]
        let _timer = super::time::Timer::new(super::time::Bucket::PointClear);
        #[cfg(test)]
        super::stats::note_point_clear();
        if self
            .rects
            .iter()
            .any(|r| super::geometry::point_near_rect(p, r.rect()))
        {
            return false;
        }
        // The same uniform-grid narrowing as [`seg_clear`]: the point's
        // box inflated by LINE_CLEARANCE + 2 * EPS, the visited
        // segments running the existing prefilter + exact test
        // verbatim (the safety argument lives in
        // [`for_each_nearby`]).
        let infl = LINE_CLEARANCE + 2.0 * EPS;
        self.for_each_nearby(p.x - infl, p.y - infl, p.x + infl, p.y + infl, &mut |idx| {
            let s = &self.segs[idx as usize];
            let gap_x = (s.x0 - p.x).max(p.x - s.x1);
            let gap_y = (s.y0 - p.y).max(p.y - s.y1);
            let clearance = clearance_to(s.id, exempt);
            gap_x.max(gap_y) >= clearance - EPS
                || crate::model::point_segment_distance(p, s.a, s.b) >= clearance - EPS
        })
    }

    /// Calls `f` with the indices of the segments registered in the
    /// cells overlapping the query box `(x0, y0)–(x1, y1)`, stopping
    /// early when `f` returns `false` (the `all`-style short-circuit
    /// the [`Self::seg_clear`]/[`Self::point_clear`] scans had). The caller must
    /// pass the query box **inflated by `LINE_CLEARANCE + 2 * EPS`**
    /// on both axes (both call sites do).
    ///
    /// Safety (the exactness argument): a segment is skipped only
    /// when its raw AABB is disjoint from the query box inflated by
    /// `LINE_CLEARANCE + 2 * EPS` on either axis. The existing
    /// per-segment prefilter runs the exact test only when both axis
    /// gaps are `< clearance - EPS` with `clearance ≤ LINE_CLEARANCE`
    /// ([`clearance_to`]) — so any segment the existing code would
    /// exact-test has its AABB overlapping the query box inflated by
    /// `LINE_CLEARANCE` (hence by `LINE_CLEARANCE + 2 * EPS`), hence
    /// registered in an overlapped cell, hence visited: the
    /// registration range of an overlapping AABB and the (monotone,
    /// clamped) cell range of the box always intersect — see
    /// [`cell_of`]. Segments visited extra (AABB overlaps the
    /// inflated box but the existing prefilter would skip them) fall
    /// through to the existing gap prefilter + exact test unchanged.
    /// The visited set is a superset of the exact-tested set and each
    /// visit runs the identical existing test → the result is
    /// bit-identical; duplicates across cells are harmless (the test
    /// is a pure function of the segment). When the box covers more
    /// cells than there are segments (long hops/rays), `f` runs over
    /// all indices instead.
    fn for_each_nearby(
        &self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        mut f: impl FnMut(u32) -> bool,
    ) -> bool {
        if self.buckets.is_empty() {
            return true;
        }
        let (cx0, cx1) = (cell_of(x0, self.ox, self.cols), cell_of(x1, self.ox, self.cols));
        let (cy0, cy1) = (cell_of(y0, self.oy, self.rows), cell_of(y1, self.oy, self.rows));
        if (cx1 - cx0 + 1) * (cy1 - cy0 + 1) > self.segs.len() {
            for idx in 0..self.segs.len() as u32 {
                if !f(idx) {
                    return false;
                }
            }
            return true;
        }
        for cy in cy0..=cy1 {
            let row = &self.buckets[cy * self.cols..][..self.cols];
            for cx in cx0..=cx1 {
                for &idx in &row[cx] {
                    if !f(idx) {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// True when the **stub** of the port `port` (the fixed segment from
    /// the port point to the stub tip) may carry routed line: it is
    /// exempt from the clearance of the rectangle it exits (`exit_rect`
    /// — the connection itself lives inside that rectangle's clearance
    /// zone) but must stay clear of every other rectangle and of every
    /// routed polyline — the same-bundle lines `exempt`
    /// ([`Obstacles::bundle_mates`]) keeping [`clearance_to`] instead of
    /// the rule-5 minimum.
    pub(crate) fn stub_clear(&self, port: &Port, exit_rect: u32, exempt: &[u32]) -> bool {
        let (p, q) = (port.point, port.tip);
        !self
            .rects
            .iter()
            .filter(|r| r.id != exit_rect)
            .any(|r| seg_near_rect(p, q, r.rect()))
            && self
                .routed
                .iter()
                .all(|(id, poly)| seg_poly_clear(p, q, poly, clearance_to(*id, exempt)))
    }

    /// The rectangle with `id`, or `None` when it is missing.
    pub(crate) fn rect(&self, id: u32) -> Option<&Rectangle> {
        self.rects.iter().find(|r| r.id == id)
    }
}

/// True when the segment `p`–`q` keeps at least `clearance` from every
/// segment of the polyline `poly`.
pub(crate) fn seg_poly_clear(p: egui::Pos2, q: egui::Pos2, poly: &[egui::Pos2], clearance: f32) -> bool {
    poly.windows(2)
        .all(|w| seg_seg_distance(p, q, w[0], w[1]) >= clearance - EPS)
}

/// The grid cell a coordinate falls in: `floor((v - o) / cell)`
/// clamped to `[0, n - 1]`. The clamp is monotone and only catches
/// boundary/out-of-grid coordinates (the grid covers every registered
/// AABB by construction), so the cell range of a query box and the
/// registration range of an AABB overlapping it always intersect —
/// the invariant [`Obstacles::for_each_nearby`]'s safety argument
/// rests on.
fn cell_of(v: f32, o: f32, n: usize) -> usize {
    let c = ((v - o) / LINE_CLEARANCE).floor();
    if c <= 0.0 {
        0
    } else if c >= (n - 1) as f32 {
        n - 1
    } else {
        c as usize
    }
}

/// The clearance a hop keeps to the routed line `id`: [`LINE_CLEARANCE`]
/// between lines of **different** bundles (rule 5 — the user's
/// clarification: rule 5 is valid only for lines that do not belong to
/// the same bundle) and [`EPS`] to **same-bundle mates** (the
/// `exempt` list): rule 5's minimum is waived for them — their spacing
/// is rule 15's bundle spacing — but rule 4 still forbids crossing or
/// touching (a crossing or a touch sits at distance 0, while legitimate
/// bundle geometry stays at the port spacing, ≥ the file format's
/// 0.01 precision). The `2 * EPS` rides [`seg_poly_clear`]'s and the
/// prefilter comparisons' `- EPS` float slack, landing the exact
/// threshold at `EPS`.
pub(crate) fn clearance_to(id: u32, exempt: &[u32]) -> f32 {
    if exempt.contains(&id) {
        2.0 * EPS
    } else {
        LINE_CLEARANCE
    }
}
