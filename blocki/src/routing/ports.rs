//! The port layout: every line's candidate port on every edge of both of
//! its endpoint rectangles, spaced evenly along each shared edge
//! ([`PortLayout`]) — plus the per-pass port bookkeeping types
//! ([`PortChoice`], [`fraction_along`]).
//! The canonical pipeline description lives in [`super`]'s header.

use eframe::egui;

use super::consts::STUB;
use crate::model::{Line, Rectangle};

/// The outward normal of an edge (index order shared with the port
/// layout: 0 = left, 1 = right, 2 = bottom, 3 = top; y grows downward).
pub(crate) fn edge_normal(edge: usize) -> (f32, f32) {
    match edge {
        0 => (-1.0_f32, 0.0_f32),
        1 => (1.0_f32, 0.0_f32),
        2 => (0.0_f32, 1.0_f32),
        3 => (0.0_f32, -1.0_f32),
        _ => unreachable!("edge indices are 0..=3"),
    }
}

/// One line's candidate port on one edge of one of its endpoint
/// rectangles: the point on the edge, the outward normal, and the stub
/// tip (the port pushed [`super::STUB`] units along the normal — the first node
/// of the routed path, guaranteed outside the rectangle's clearance
/// zone).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Port {
    /// The edge the port sits on (0 = left, 1 = right, 2 = bottom,
    /// 3 = top).
    pub(crate) edge: usize,
    /// The port point on the rectangle's edge.
    pub(crate) point: egui::Pos2,
    /// The stub tip: `point + normal * STUB`.
    pub(crate) tip: egui::Pos2,
}

impl Port {
    /// The port on edge `edge` of `r` at the even-slot `fraction` along
    /// the edge (0 = the edge's start corner, 1 = its end corner).
    pub(crate) fn new(r: &Rectangle, edge: usize, fraction: f32) -> Self {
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
pub(crate) struct LinePorts {
    /// The line's id.
    pub(crate) line_id: u32,
    /// The ports on the `from` rectangle (indexed by edge).
    pub(crate) from: [Port; 4],
    /// The ports on the `to` rectangle (indexed by edge).
    pub(crate) to: [Port; 4],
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
#[derive(Clone)]
pub(crate) struct PortLayout {
    /// The resolved ports per line, sorted by line id — the
    /// O(log L) [`PortLayout::ports_of`] lookup.
    pub(crate) by_line: Vec<LinePorts>,
}

impl PortLayout {
    /// Build the port layout for `lines` over `squares`: every line that
    /// touches two existing rectangles lands one slot on **every** edge
    /// of **both** endpoint rectangles (the router picks the edge pair;
    /// the slots keep the ports of lines sharing an edge evenly spaced —
    /// equal bundle spacing, among all the *candidate* lines — the rule-12
    /// even spacing among the lines actually **connected** to an edge is
    /// enforced by [`super::respread_uneven_edges`], which moves the ports and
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
    pub(crate) fn ports_of(&self, line_id: u32) -> Option<&LinePorts> {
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

/// One routable line's chosen port edges — the edges of the `from` and
/// the `to` rectangle the route actually connects to (the grouping
/// input of [`super::respread_uneven_edges`], rule 12).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PortChoice {
    /// The line's id.
    pub(crate) line_id: u32,
    /// The edge index on the `from` rectangle (0..=3).
    pub(crate) from_edge: usize,
    /// The edge index on the `to` rectangle (0..=3).
    pub(crate) to_edge: usize,
}

/// The fraction of the point `p` along the edge `edge` of `r` (0 = the
/// edge's start corner, 1 = its end corner) — the inverse of the
/// fraction [`Port::new`] places a port at.
pub(crate) fn fraction_along(r: &Rectangle, edge: usize, p: egui::Pos2) -> f32 {
    let rect = r.rect();
    match edge {
        0 | 1 => (p.y - rect.min.y) / rect.height(),
        _ => (p.x - rect.min.x) / rect.width(),
    }
}
