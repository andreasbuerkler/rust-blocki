//! The obstacle set one line is routed against: every rectangle at
//! [`super::RECT_CLEARANCE`] Euclidean distance and the already-routed
//! polylines at [`super::LINE_CLEARANCE`], with the rule-15 bend table and
//! the edge-ports table precomputed once per construction.

use eframe::egui;

use super::consts::{EPS, LINE_CLEARANCE, RECT_CLEARANCE};
use super::geometry::{seg_near_rect, seg_seg_distance};
use super::ports::Port;
use super::rule15::{EdgePort, Rule15Bend};
use crate::model::Rectangle;

/// The obstacle set one line is routed against: every rectangle (rule 6:
/// the line may not come within [`super::RECT_CLEARANCE`] of any rectangle
/// edge — the rect read as a **Euclidean distance**, [`super::seg_near_rect`],
/// not as an inflated box) and the polylines of the already-routed lines
/// (rule 5: a line may not come within [`super::LINE_CLEARANCE`] of another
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
    /// its AABB — the [`seg_clear`] pre-filter (see there).
    segs: Vec<RoutedSeg>,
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
    /// grid's hug coordinates; [`super::route_pass`] passes the component's
    /// frozen count, the unit tests pass 0.
    pub(crate) fn new(
        rects: &'a [Rectangle],
        routed: &'a [(u32, Vec<egui::Pos2>)],
        bends: &'a [Rule15Bend],
        frozen: usize,
    ) -> Self {
        let mut segs = Vec::new();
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
        }
        let edge_ports =
            super::rule15::edge_ports_of(routed.iter().map(|(_, poly)| poly.as_slice()), rects);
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
    /// [`super::RECT_CLEARANCE`] from every rectangle — the Euclidean-distance
    /// read [`super::seg_near_rect`] — and at least [`super::LINE_CLEARANCE`] away
    /// from every routed polyline.
    pub(crate) fn seg_clear(&self, p: egui::Pos2, q: egui::Pos2) -> bool {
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

    /// True when the point `p` may stand as a grid node: at least
    /// [`super::RECT_CLEARANCE`] from every rectangle — the Euclidean-distance
    /// clamp read [`super::point_near_rect`] — and at least
    /// [`super::LINE_CLEARANCE`] from every routed polyline segment. The
    /// segments are the ones [`Obstacles::new`] already flattened (the
    /// frozen carryovers included — they bind their passability like any
    /// routed line), tested behind the separating-axis prefilter of
    /// [`Obstacles::seg_clear`]'s kind: a gap of at least the clearance
    /// between the point and a segment's AABB on either axis proves the
    /// distance (every point of the segment sits within the AABB's span on
    /// both axes), so the exact distance test only runs on the pairs that
    /// can matter — the result is unchanged.
    pub(crate) fn point_clear(&self, p: egui::Pos2) -> bool {
        if self
            .rects
            .iter()
            .any(|r| super::geometry::point_near_rect(p, r.rect()))
        {
            return false;
        }
        self.segs
            .iter()
            .all(|s| {
                let gap_x = (s.x0 - p.x).max(p.x - s.x1);
                let gap_y = (s.y0 - p.y).max(p.y - s.y1);
                gap_x.max(gap_y) >= LINE_CLEARANCE - EPS
                    || crate::model::point_segment_distance(p, s.a, s.b) >= LINE_CLEARANCE - EPS
            })
    }

    /// True when the **stub** of the port `port` (the fixed segment from
    /// the port point to the stub tip) may carry routed line: it is
    /// exempt from the clearance of the rectangle it exits (`exit_rect`
    /// — the connection itself lives inside that rectangle's clearance
    /// zone) but must stay clear of every other rectangle and of every
    /// routed polyline.
    pub(crate) fn stub_clear(&self, port: &Port, exit_rect: u32) -> bool {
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
