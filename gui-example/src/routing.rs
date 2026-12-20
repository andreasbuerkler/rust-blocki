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
//! endpoint ids and the color). It runs in passes:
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
//!    inflated by [`RECT_CLEARANCE`], the port stub tips, and the
//!    coordinates of the already-routed lines ± [`LINE_CLEARANCE`]) with
//!    the Manhattan distance as the admissible heuristic. The A\* cost
//!    packs the bend count into the length ([`ASTAR_BEND_SCALE`]) and the
//!    **soft** rule-3 bend-distance violations under it
//!    ([`BEND_VIOLATION_WEIGHT`]): the result is the shortest feasible
//!    path (rule 7 — the path is never lengthened to fulfill rule 3),
//!    with the **fewest bends** among the equal-length shortest paths
//!    (rule 13), and with the **fewest rule-3 violations** among those —
//!    rule 3 (every bend pair at least [`MIN_BEND_DIST`] apart) is
//!    honored only when it neither lengthens the path nor adds bends.
//!    The fixed expansion order with a total tie-break makes the whole
//!    routing deterministic (no greedy fallback, no randomness).
//!    Already-routed lines and the rectangles are obstacles: a path may
//!    not come within [`LINE_CLEARANCE`] of any other line (rule 4) or
//!    within [`RECT_CLEARANCE`] of any rectangle edge (rule 6 — the
//!    connecting stub is exempt from its *own* rectangle's band, rule
//!    1), and may never cross one; no bend sits within [`RECT_CLEARANCE`]
//!    of any rectangle edge (rule 14). Every bend a hop places must also
//!    keep the **rule-15** spacing of every parallel same-direction bend
//!    of the routed lines — read at the bend's **closure**
//!    ([`rule15_close_ok`]): the distance between the two lines after
//!    the bend equals the distance before it (staggered steps with equal
//!    depth are fine; a bend that never resumes keeps its turn column
//!    exactly one spacing apart). Every edge pair of the two
//!    endpoint rectangles is tried (facing pair and lowest lower-bound
//!    first, with pruning); the cheapest feasible route wins.
//!
//! 3. **Rule-12 re-spacing** (`respread_uneven_edges`): the slots are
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
//! 4. **Convergence** (the cycle-breaking step of [`route_all`]): the
//!    re-spacing moves ports, which can flip a line's cheapest edge and
//!    change the groups — a scene whose spacing keeps flip-flopping has
//!    no fixed point. When a pass's edge choices repeat an earlier
//!    pass's, [`route_all`] alternates **pinned** rounds (every line
//!    pinned to its group's canonical ports) with **free** rounds, and
//!    bans the (rectangle, edge) pairs whose canonical placement
//!    knocked a line out — the knocked-out line re-routes over another
//!    edge instead of re-joining the contested one. The first round's
//!    output that holds rule 12 wins; failing that the shortest
//!    canonical pass seen (bounded, deterministic).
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
//!   (the AABB obstacle test is likewise slightly conservative at
//!   corners).
//! - The rule-3 violation count inside A\* is approximated per hop (a
//!   short hop that turns into its own segment counts; collinear hops
//!   merge into the run before them) — the weight is small enough
//!   ([`BEND_VIOLATION_WEIGHT`]) that it only re-orders genuinely tied
//!   routes and never overrides a real length or bend difference.
//! - The centering pass (rule 8: bends centered relative to the line
//!   length) centers the middle segment of 3-segment (Z) paths; L-shapes
//!   have no free bend, and longer paths keep their A\* bends. A centering
//!   slide that would break a rule-15 spacing is no candidate — the
//!   centering never grows the route *and* never breaks the spacing.
//! - The rule-15 spacing check reads the bend pairs of two routes off
//!   their **merged** polylines: a parallel run whose bend the merge
//!   folded into a longer collinear run is not seen as a bend pair (the
//!   runs then share no bend to preserve a spacing against). Pairs whose
//!   supporting lines sit closer than [`LINE_CLEARANCE`] (only staggered,
//!   non-bundled parallel segments can be that close) and collinear pairs
//!   (distance zero — the same line, where "preserving" the distance would
//!   force the two bends to coincide) are exempt.

use eframe::egui;

use crate::model::{Line, Rectangle};

/// The minimum clearance a routed line keeps to every **other line**
/// (rule 4, SVG units): a path may not come closer than this to any
/// already-routed line, and may never cross or overlap one.
pub(crate) const LINE_CLEARANCE: f32 = 1.0;

/// The minimum clearance a routed line keeps to every **rectangle
/// edge** (rule 6, SVG units): a path may not come closer than this to
/// any rectangle (inflated by this amount it becomes an obstacle) and
/// may never cross an edge. The one exception is the connecting stub
/// leaving a port on the rectangle's own edge (rule 1 — the line must
/// touch that edge). Rule 14 uses the same distance for bends: no bend
/// sits within this much of any rectangle edge.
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
/// stub tip always sits strictly outside the rectangle's inflated
/// obstacle band — and at least [`MIN_BEND_DIST`] from the edge, so a
/// bend right at the tip still satisfies rule 14.
pub(crate) const STUB: f32 = RECT_CLEARANCE + LINE_CLEARANCE;

/// Tolerance for the clearance comparisons: a distance of exactly the
/// required clearance (two parallel stubs in adjacent slots, a path
/// hugging an inflated obstacle, a bend [`RECT_CLEARANCE`] from an edge)
/// counts as *clear* — the rule is "at least this much", and float
/// arithmetic must not reject the exactly-allowed case.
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

/// One line's candidate port on one edge of one of its endpoint
/// rectangles: the point on the edge, the outward normal, and the stub
/// tip (the port pushed [`STUB`] units along the normal — the first node
/// of the routed path, guaranteed outside the rectangle's inflated
/// obstacle band).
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

/// One line's slot on one edge of one rectangle: the sort key (the other
/// endpoint's position along the edge), the line's id (the tie-break)
/// and the resolved port.
struct SlotPort {
    key: f32,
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
                // The key along a vertical edge is the other rectangle's
                // center y, along a horizontal one its center x (the rule
                // the old facing-edge layout used).
                for (edge, list) in per_edge.iter_mut().enumerate() {
                    let key = match edge {
                        0 | 1 => other.center.y,
                        _ => other.center.x,
                    };
                    list.push(SlotPort {
                        key,
                        line_id: line.id,
                        port: Port::new(a, edge, 0.0), // fraction filled below
                    });
                }
            }
            for (edge, list) in per_edge.iter_mut().enumerate() {
                list.sort_by(|x, y| x.key.total_cmp(&y.key).then(x.line_id.cmp(&y.line_id)));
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

/// True when the closed segment `p`–`q` passes through the **interior**
/// of the rect `r` inflated by `inflate` (the inflated box shrunk by
/// [`EPS`] first, so a segment that only *grazes* the inflated boundary
/// — the exactly-`inflate`-away case — counts as clear).
fn seg_hits_rect(p: egui::Pos2, q: egui::Pos2, r: egui::Rect, inflate: f32) -> bool {
    let min = egui::vec2(r.min.x - inflate + EPS, r.min.y - inflate + EPS);
    let max = egui::vec2(r.max.x + inflate - EPS, r.max.y + inflate - EPS);
    seg_hits_aabb(p, q, min, max)
}

/// True when the point is strictly inside the rect `r` inflated by
/// `inflate` (the [`EPS`]-shrunk test — a point on the inflated boundary
/// is outside).
fn point_hits_rect(p: egui::Pos2, r: egui::Rect, inflate: f32) -> bool {
    p.x > r.min.x - inflate + EPS
        && p.x < r.max.x + inflate - EPS
        && p.y > r.min.y - inflate + EPS
        && p.y < r.max.y + inflate - EPS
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

// ---------------------------------------------------------------------------
// The router
// ---------------------------------------------------------------------------

/// The obstacle set one line is routed against: every rectangle
/// (inflated by [`RECT_CLEARANCE`] — rule 6: the line may not come
/// within the rectangle clearance of any rectangle edge) and the
/// polylines of the already-routed lines (rule 4: a line may not come
/// within [`LINE_CLEARANCE`] of another line, and may never cross or
/// overlap one). Unroutable lines are **not** obstacles.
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
}

impl Obstacles<'_> {
    /// True when the segment `p`–`q` may carry routed line: clear of
    /// every rectangle's inflated band (the [`EPS`]-shrunk interior
    /// test) and at least [`LINE_CLEARANCE`] away from every routed
    /// polyline.
    fn seg_clear(&self, p: egui::Pos2, q: egui::Pos2) -> bool {
        !self
            .rects
            .iter()
            .any(|r| seg_hits_rect(p, q, r.rect(), RECT_CLEARANCE))
            && self
                .routed
                .iter()
                .all(|(_, poly)| seg_poly_clear(p, q, poly, LINE_CLEARANCE))
    }

    /// True when the **stub** of the port `port` (the fixed segment from
    /// the port point to the stub tip) may carry routed line: it is
    /// exempt from the clearance of the rectangle it exits (`exit_rect`
    /// — the connection itself lives inside that band) but must stay
    /// clear of every other rectangle and of every routed polyline.
    fn stub_clear(&self, port: &Port, exit_rect: u32) -> bool {
        let (p, q) = (port.point, port.tip);
        !self
            .rects
            .iter()
            .filter(|r| r.id != exit_rect)
            .any(|r| seg_hits_rect(p, q, r.rect(), RECT_CLEARANCE))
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
/// bend point, the span of its incoming run along the run axis, the run
/// axis, the turn direction — and the **after-run**: the run the line
/// follows once its bend is over (the segment after the resumption bend
/// that returns to the incoming direction, or the path's last segment
/// when the bend never resumes). Built once per routed line (the obstacle
/// set only grows), so the rule-15 checks read a flat table instead of
/// re-walking every routed polyline.
struct Rule15Bend {
    /// The bend point (the polyline's interior vertex).
    point: egui::Pos2,
    /// The incoming run's axis: true = horizontal.
    horiz: bool,
    /// The incoming run's span along the run axis.
    lo: f32,
    hi: f32,
    /// The turn direction: the sign of the incoming × outgoing cross.
    sign: f32,
    /// The after-run's axis: true = horizontal.
    after_horiz: bool,
    /// The after-run's supporting coordinate — its y when horizontal,
    /// its x when vertical.
    after_offset: f32,
}

/// The rule-15 bend table of one routed polyline: every interior vertex
/// (a bend — the merged path's segments are pairwise non-collinear) with
/// its run span, axis, turn direction and after-run.
fn rule15_bends_of(poly: &[egui::Pos2]) -> Vec<Rule15Bend> {
    poly.windows(3)
        .enumerate()
        .map(|(k, w)| {
            let (a, e, b) = (w[0], w[1], w[2]);
            let din = (e.x - a.x, e.y - a.y);
            let dout = (b.x - e.x, b.y - e.y);
            let horiz = din.1.abs() < EPS;
            let (lo, hi) = if horiz {
                (a.x.min(e.x), a.x.max(e.x))
            } else {
                (a.y.min(e.y), a.y.max(e.y))
            };
            // The after-run: the segment after the first later bend whose
            // outgoing direction is the incoming direction — the
            // resumption that ends the bend (a step's return to the
            // original run) — or the path's last segment when the bend
            // never resumes.
            let din_u = (din.0.signum(), din.1.signum());
            let resume = (k + 1..=poly.len().saturating_sub(3)).find(|&m| {
                let o = (poly[m + 2].x - poly[m + 1].x, poly[m + 2].y - poly[m + 1].y);
                (o.0.signum(), o.1.signum()) == din_u
            });
            let (sa, sb) = match resume {
                Some(m) => (poly[m + 1], poly[m + 2]),
                None => (poly[poly.len() - 2], poly[poly.len() - 1]),
            };
            let after_horiz = (sb.y - sa.y).abs() < EPS;
            let after_offset = if after_horiz { sb.y } else { sb.x };
            Rule15Bend {
                point: e,
                horiz,
                lo,
                hi,
                sign: turn_sign(din, dout),
                after_horiz,
                after_offset,
            }
        })
        .collect()
}

/// Rule 15: may the bend `q` — its incoming run (the run it turned away
/// from: axis `q_horiz`, span `[q_lo, q_hi]` along that axis, turn
/// direction `q_sign`) — stand here, now that its bend is **over**?
///
/// Two parallel lines that bend in the same direction keep the distance
/// between them after the bend. Read per bend pair: for every bend `e` of
/// the rule-15 table whose incoming segment runs parallel to `q`'s —
/// **and overlaps it along the run**: the lines only run parallel
/// together where the two segments share a stretch — and whose turn has
/// the **same direction**, the two lines run parallel into their bends at
/// the spacing `d` — the distance between the two runs' supporting lines
/// — and leave them along their after-runs. The rule demands the distance
/// be maintained: the after-runs' distance equals `d`.
///
/// A bend's after-run is only known once its bend is over — the segment
/// after the resumption bend that returns to the incoming direction (a
/// step), or the path's last segment (a bend that never resumes) — which
/// is why the check runs at the bend's **closure**, not at its placement
/// (a step's depth is a choice of the future path). When one line stepped
/// and the other cornered, the after-runs are not parallel and no single
/// distance is read across them: the pair is exempt.
///
/// Exempt pairs (documented in the module header): runs that do not
/// overlap along the run axis (aligned on parallel lines but not routed
/// parallel together — e.g. a bend far down the same column), supporting
/// lines closer than [`LINE_CLEARANCE`], and the collinear case (`d == 0`
/// — the same line, where "maintaining" the distance would force the two
/// bends to coincide, which the line clearances already forbid).
fn rule15_close_ok(
    q_point: egui::Pos2,
    q_horiz: bool,
    q_lo: f32,
    q_hi: f32,
    q_sign: f32,
    q_after_horiz: bool,
    q_after_offset: f32,
    bends: &[Rule15Bend],
) -> bool {
    for b in bends {
        if b.horiz != q_horiz {
            continue;
        }
        if q_hi.min(b.hi) - q_lo.max(b.lo) < EPS {
            continue; // no shared stretch: not routed parallel
        }
        if (b.sign > 0.0) != (q_sign > 0.0) {
            continue; // opposite turn directions: exempt
        }
        // The spacing `d` between the two incoming runs' supporting lines:
        let d = if q_horiz {
            (q_point.y - b.point.y).abs()
        } else {
            (q_point.x - b.point.x).abs()
        };
        if d < LINE_CLEARANCE - EPS {
            continue; // too close to matter (incl. the collinear case)
        }
        // The after-runs must be parallel for the rule to read a distance
        // across them:
        if b.after_horiz != q_after_horiz {
            continue; // one stepped, the other cornered: exempt
        }
        // The distance after the bend must equal the distance before it:
        let after = (q_after_offset - b.after_offset).abs();
        if (after - d).abs() >= EPS {
            return false;
        }
    }
    true
}

/// Rule 15 for a **complete** path: every bend of `path` — every interior
/// point, the stub tips included — whose after-run the complete path
/// determines keeps the parallel same-direction spacing of the routed
/// lines **and** of the path's own bends (the search checks the routed
/// lines' table as it goes; the own-bend pairs are read here, off the
/// finished shape). The post-routing check of a finished shape (the
/// centering pass slides bends, so its candidates are re-checked with
/// this).
fn path_rule15_ok(path: &[egui::Pos2], obs: &Obstacles<'_>) -> bool {
    let own = rule15_bends_of(path);
    own.iter().all(|q| {
        rule15_close_ok(
            q.point,
            q.horiz,
            q.lo,
            q.hi,
            q.sign,
            q.after_horiz,
            q.after_offset,
            obs.bends,
        ) && own.iter().all(|b| {
            rule15_close_ok(
                q.point,
                q.horiz,
                q.lo,
                q.hi,
                q.sign,
                q.after_horiz,
                q.after_offset,
                std::slice::from_ref(b),
            )
        })
    })
}

/// The L1 (Manhattan) distance between the two points — the grid's
/// edge-weight metric (every grid segment is axis-aligned, so the L1
/// distance *is* the segment length).
fn l1(a: egui::Pos2, b: egui::Pos2) -> f32 {
    (a.x - b.x).abs() + (a.y - b.y).abs()
}

/// The A\* heap key: `(f, h, node index)` with a **total** order (the
/// f32s via [`f32::total_cmp`], the index as the final tie-break) — the
/// heap pops in a fully deterministic order, which is what makes the
/// whole routing deterministic.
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
/// be able to reach them), and the coordinates of the already-routed
/// polylines ± [`LINE_CLEARANCE`] (hugging a routed line at the
/// clearance). The A\* expansion connects every node to every node in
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
    /// the intersection — outside every rectangle's inflated band and
    /// at least [`LINE_CLEARANCE`] from every routed polyline.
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
        for (_, poly) in obs.routed {
            for p in poly {
                // Hug a routed line at the clearance: the parallel lines
                // and the corner wraps around its points.
                xs.push((p.x - LINE_CLEARANCE, false));
                xs.push((p.x + LINE_CLEARANCE, false));
                ys.push((p.y - LINE_CLEARANCE, false));
                ys.push((p.y + LINE_CLEARANCE, false));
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
                    .any(|r| point_hits_rect(p, r.rect(), RECT_CLEARANCE))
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

/// One bend of the path under construction: the point, the incoming
/// direction (the run the bend turns away from) and the outgoing
/// direction.
#[derive(Clone)]
struct Turn {
    point: egui::Pos2,
    din: (f32, f32),
    dout: (f32, f32),
}

impl Turn {
    /// The start of the bend's incoming run: the previous bend's point —
    /// or, for the path's **first** bend, the port: the stub (with the
    /// collinear hops that merged into it on the merged path) runs from
    /// the port to the tip, so the first bend's run reaches back through
    /// the stub to its port.
    fn run_start(&self, prev: Option<&Turn>, outward: (f32, f32)) -> egui::Pos2 {
        match prev {
            Some(t) => t.point,
            None => egui::pos2(
                self.point.x - outward.0 * STUB,
                self.point.y - outward.1 * STUB,
            ),
        }
    }
}

/// The direction of an axis-aligned vector as a sign key (two vectors
/// point the same way iff their keys are equal).
fn dir_key(v: (f32, f32)) -> (i32, i32) {
    (v.0.signum() as i32, v.1.signum() as i32)
}

/// The bends of the grid path `pts` (the start tip first, when the first
/// hop turns off the first stub), in path order: the interior vertices
/// where the direction changes.
fn path_turns(pts: &[egui::Pos2], no_first: usize) -> Vec<Turn> {
    let outward = DIRS[no_first ^ 1];
    let mut turns: Vec<Turn> = Vec::new();
    if pts.len() >= 2 {
        if let Some(h1) = unit_axis(pts[0], pts[1]) {
            if dir_key(h1) != dir_key(outward) {
                turns.push(Turn {
                    point: pts[0],
                    din: outward,
                    dout: h1,
                });
            }
        }
    }
    for i in 1..pts.len().saturating_sub(1) {
        if let (Some(din), Some(dout)) =
            (unit_axis(pts[i - 1], pts[i]), unit_axis(pts[i], pts[i + 1]))
        {
            if dir_key(din) != dir_key(dout) {
                turns.push(Turn {
                    point: pts[i],
                    din,
                    dout,
                });
            }
        }
    }
    turns
}

/// The bends of the path from the start state to the state `s` (the
/// stub-tip bend included when the first hop turns off the first stub),
/// in path order — memoised per state: the bend list grows by one bend
/// per direction change along the parent chain, so every state's list is
/// the nearest cached ancestor's plus (at most) one.
fn turns_of(
    s: usize,
    parent: &[u32],
    grid: &Grid,
    cache: &mut [Option<Vec<Turn>>],
    no_first: usize,
) -> Vec<Turn> {
    if let Some(t) = cache[s].as_ref() {
        return t.clone();
    }
    // The uncached states from `s` up to (but excluding) the nearest
    // cached ancestor or the start state — walked top-down, filled
    // back up, so no recursion on long parent chains:
    let mut chain: Vec<usize> = Vec::new();
    let mut cur = s;
    while cache[cur].is_none() {
        chain.push(cur);
        if parent[cur] == u32::MAX {
            break;
        }
        cur = parent[cur] as usize;
    }
    chain.reverse();
    // The base list: `cur` is the start state (no bends — the stub
    // only) or a cached state (its list is the base):
    let mut t = match cache[cur].as_ref() {
        Some(t) => t.clone(),
        None => Vec::new(),
    };
    for &node in &chain {
        if parent[node] == u32::MAX {
            cache[node] = Some(t.clone()); // the start state: no bend of its own
            continue;
        }
        // The bend at the parent state's node: the run before it ends
        // there — the stub outward for a start state (the stub is the
        // first run), the parent's arrival direction otherwise.
        let p = parent[node] as usize;
        let din = if parent[p] == u32::MAX {
            DIRS[no_first ^ 1]
        } else {
            DIRS[p % 4]
        };
        let dout = DIRS[node % 4];
        if dir_key(din) != dir_key(dout) {
            t.push(Turn {
                point: grid.point_of(p / 4),
                din,
                dout,
            });
        }
        cache[node] = Some(t.clone());
    }
    t
}

/// Rule 15 at the **closure**: the hop in direction `d2` places a bend at
/// `p` (it turns) — and that bend closes every earlier bend of the path
/// whose incoming direction `d2` resumes, unless an intermediate bend
/// already closed it. Each closed bend's after-run is the segment after
/// the closing bend; its rule-15 spacing is checked against the routed
/// lines' table here ([`rule15_close_ok`]). The bend this hop places is
/// not checked — its after-run is a choice of the future path. `turns`
/// are the bends up to the hop's node ([`turns_of`]); `no_first` anchors
/// the first bend's run at the port (through the stub).
fn rule15_closure_ok(
    turns: &[Turn],
    no_first: usize,
    d2: usize,
    p: egui::Pos2,
    obs: &Obstacles<'_>,
) -> bool {
    let outward = DIRS[no_first ^ 1];
    let key_r = dir_key(DIRS[d2]);
    for j in 0..turns.len() {
        let q = &turns[j];
        if dir_key(q.din) != key_r {
            continue; // this hop does not resume q's run
        }
        // q is closed by this hop unless an intermediate bend already
        // closed it (that closure ran the check when it was placed):
        if turns[j + 1..].iter().any(|t| dir_key(t.dout) == key_r) {
            continue;
        }
        let prev = if j == 0 { None } else { Some(&turns[j - 1]) };
        let rs = q.run_start(prev, outward);
        let horiz = q.din.1.abs() < EPS;
        let (lo, hi) = if horiz {
            (rs.x.min(q.point.x), rs.x.max(q.point.x))
        } else {
            (rs.y.min(q.point.y), rs.y.max(q.point.y))
        };
        let after_horiz = DIRS[d2].1.abs() < EPS;
        let after_offset = if after_horiz { p.y } else { p.x };
        if !rule15_close_ok(
            q.point,
            horiz,
            lo,
            hi,
            turn_sign(q.din, q.dout),
            after_horiz,
            after_offset,
            obs.bends,
        ) {
            return false;
        }
    }
    true
}

/// Rule 15 at the **terminus**: the goal pop completes the path — every
/// bend whose after-run the complete path determines is checked against
/// the routed lines' table ([`rule15_close_ok`]): the bends closed by a
/// later bend (the segment after the closing bend), and the path's last
/// bend when it never closed (its after-run is the arrival run — or the
/// goal-tip bend's after-run is the last stub). A bend left open with a
/// bend still after it keeps an ambiguous after-run: exempt.
fn rule15_terminus_ok(
    g: &[f32],
    parent: &[u32],
    grid: &Grid,
    st: usize,
    no_first: usize,
    no_last: usize,
    d: usize,
    obs: &Obstacles<'_>,
) -> bool {
    let mut pts = vec![grid.point_of(st / 4)];
    let mut cur = st;
    while g[cur] > 0.0 {
        cur = parent[cur] as usize;
        pts.push(grid.point_of(cur / 4));
    }
    pts.reverse();
    let mut turns = path_turns(&pts, no_first);
    // The goal-tip bend — unless the arrival merges with the last stub:
    if d != no_last ^ 1 {
        turns.push(Turn {
            point: *pts.last().unwrap(),
            din: DIRS[d],
            dout: DIRS[no_last ^ 1],
        });
    }
    let outward = DIRS[no_first ^ 1];
    for j in 0..turns.len() {
        let q = &turns[j];
        let key_q = dir_key(q.din);
        // The bend that closes q (resumes its run), if any:
        let close = (j + 1..turns.len()).find(|&m| dir_key(turns[m].dout) == key_q);
        let (after_horiz, after_offset) = match close {
            Some(m) => {
                let pt = turns[m].point;
                let horiz = turns[m].dout.1.abs() < EPS;
                (horiz, if horiz { pt.y } else { pt.x })
            }
            None => {
                if j + 1 != turns.len() {
                    continue; // open and not last: the after-run stays ambiguous
                }
                let horiz = q.dout.1.abs() < EPS;
                (horiz, if horiz { q.point.y } else { q.point.x })
            }
        };
        let prev = if j == 0 { None } else { Some(&turns[j - 1]) };
        let rs = q.run_start(prev, outward);
        let horiz = q.din.1.abs() < EPS;
        let (lo, hi) = if horiz {
            (rs.x.min(q.point.x), rs.x.max(q.point.x))
        } else {
            (rs.y.min(q.point.y), rs.y.max(q.point.y))
        };
        if !rule15_close_ok(
            q.point,
            horiz,
            lo,
            hi,
            turn_sign(q.din, q.dout),
            after_horiz,
            after_offset,
            obs.bends,
        ) {
            return false;
        }
    }
    true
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
/// at the goal's tip unless it merges with the last stub). Under it
/// the **soft rule-3** bend-distance violations are packed (see
/// [`BEND_VIOLATION_WEIGHT`]): a hop shorter than [`MIN_BEND_DIST`]
/// that forms its own segment in the merged path — it turns instead
/// of continuing the run before it, and it does not merge away with
/// one of the two fixed stubs — adds the weight, so among the routes
/// that tie on length **and** bend count the one with fewer rule-3
/// violations wins. Rule 3 is never a hard constraint: no hop is
/// skipped for being short (rule 7 — the shortest path is the top
/// priority, the constraint only re-orders ties).
///
/// **Rule 15** is a hard constraint read at every bend's **closure** —
/// the turn that resumes the bend's run, or the path's end: a bend whose
/// run is parallel to a same-direction bend of a routed line must keep
/// the spacing between the two lines after the bend
/// ([`rule15_close_ok`]). A step's depth is only fixed when the line
/// resumes parallel, so the check runs at the closure
/// ([`rule15_closure_ok`], [`rule15_terminus_ok`]) — the stub and goal
/// tips are fixed nodes, so a violated spacing rules the hop direction
/// (or the goal arrival) out — the edge-pair combo then finds no route
/// and the line moves on to the next combo. [`route_combo`] re-checks
/// the finished merged path with [`path_rule15_ok`] as a backstop (it
/// catches the degenerate routes the closure checks never ran on).
fn astar(
    grid: &Grid,
    start: usize,
    goal: usize,
    obs: &Obstacles<'_>,
    no_first: usize,
    no_last: usize,
) -> Option<Vec<egui::Pos2>> {
    if start == goal {
        return Some(vec![grid.point_of(start)]);
    }
    let n = grid.passable.len();
    let mut g = vec![f32::INFINITY; n * 4];
    let mut parent = vec![u32::MAX; n * 4];
    let mut closed = vec![false; n * 4];
    let mut turn_cache: Vec<Option<Vec<Turn>>> = vec![None; n * 4];
    let mut heap = std::collections::BinaryHeap::new();
    let h = |id: usize| l1(grid.point_of(id), grid.point_of(goal)) * ASTAR_BEND_SCALE;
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
            // Rule 15 (the terminus): the goal pop completes the path —
            // the bends whose after-run was still open (the path's last
            // bend: its after-run is the arrival run) and the goal-tip
            // bend (its after-run is the last stub, unless the arrival
            // merges with it) are checked against the routed lines' table
            // here ([`rule15_terminus_ok`]). The goal tip is a fixed
            // node: an arrival direction that violates the spacing is not
            // accepted; the search goes on with the other goal states
            // (the combo fails when none of them is valid).
            if rule15_terminus_ok(
                &g, &parent, grid, st, no_first, no_last, d, obs,
            ) {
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
            // Rule 15 (the closure): this hop places a bend at `p` when
            // it turns — and that bend **closes** every earlier bend of
            // the path whose run `d2` resumes. A bend's rule-15 spacing
            // is read across its after-run, which is only determined once
            // the bend is closed (a step's depth is a choice of the
            // future path), so the check runs here, at the closure
            // ([`rule15_closure_ok`]); a violated spacing rules this hop
            // direction out entirely.
            let bends_here = if first {
                d2 != no_first ^ 1
            } else {
                d2 != d
            };
            if bends_here {
                let turns = turns_of(st, &parent, grid, &mut turn_cache, no_first);
                if !rule15_closure_ok(&turns, no_first, d2, p, obs) {
                    continue;
                }
            }
            // Scan the nodes along the ray in direction d2: the first
            // blocked node blocks the whole ray beyond it (the hops are
            // collinear and would cross it), so the scan breaks there.
            let mut step = 1_i64;
            loop {
                let (nx, ny) = (xi as i64 + dx as i64 * step, yi as i64 + dy as i64 * step);
                if nx < 0 || ny < 0 || nx >= grid.xs.len() as i64 || ny >= grid.ys.len() as i64 {
                    break;
                }
                let nid = (ny as usize) * grid.xs.len() + (nx as usize);
                let q = grid.point_of(nid);
                let len = l1(p, q);
                step += 1;
                if !grid.passable[nid] || !obs.seg_clear(p, q) {
                    break; // the ray is blocked from here on
                }
                let ns = nid * 4 + d2;
                if closed[ns] {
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
                let g_new = g[st] + len * ASTAR_BEND_SCALE
                    + (bends + tip) as f32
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
/// Returns the merged path **and** the chosen edge pair `(from_edge,
/// to_edge)` — the ports the line actually landed on — which the
/// rule-12 re-spacing pass ([`respread_uneven_edges`]) groups by.
///
/// The combos are tried in a deterministic order — the facing pair
/// first, then by the path lower bound (the stub-to-stub L1 distance
/// plus the two stubs), ties by the enumeration order — with pruning
/// once a combo's lower bound reaches the best route found so far: the
/// first feasible route at the lowest lower bound **is** the shortest
/// one (A\* is optimal per combo), so the result is the shortest
/// feasible path without ever falling back to a greedy choice.
///
/// `pin` restricts the trial to the one edge pair `(pin.0, pin.1)`
/// (the cycle-breaking convergence pass of [`route_all`], which pins
/// every line to the canonical ports its group re-spaced to); `None`
/// tries all sixteen pairs. `banned` skips the (rectangle, edge) pairs
/// a knocked-out line's failed canonical placement forbids.
fn route_line(
    line: &Line,
    ports: &LinePorts,
    obs: &Obstacles<'_>,
    pin: Option<(usize, usize)>,
    banned: &[(u32, usize)],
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
    // so this compares across combos); among those the **fewest rule-3
    // violations** wins (rule 3 is soft — rule 7: it only breaks the
    // ties the length and the bend count leave, a route is never
    // lengthened to fulfill it); among those the first one the
    // centering pass can shape is taken (rule 8's shaping preference).
    // When none can be shaped — a two-segment L-path whose corner the
    // ports fix, or a path whose every slide is blocked — the shortest
    // fewest-bend fewest-violation route stands as it is.
    let mut best_cost = f32::INFINITY;
    let mut ties: Vec<(f32, Vec<egui::Pos2>, usize, usize)> = Vec::new();
    for &(lb, _, _, ae, be) in &combos {
        // The cycle-breaking pin (the [`route_all`] convergence pass):
        // only the pinned edge pair is tried; the banned (rectangle,
        // edge) pairs (its exclusion list) are never tried.
        if let Some(p) = pin
            && (ae, be) != p
        {
            continue;
        }
        if banned.contains(&(line.from, ae)) || banned.contains(&(line.to, be)) {
            continue;
        }
        // The combos are sorted by their lower bound: once a bound
        // reaches the top of the tie band, every remaining combo's
        // route is strictly longer than the best — no tie left to
        // find, and the search stops (deterministic and cheap).
        if lb >= best_cost + EPS {
            break;
        }
        if let Some(raw) = route_combo(line, ports, ae, be, obs) {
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
    // rule-3 violations among those (rule 3 is soft — rule 7: it only
    // breaks the ties the length and the bend count leave — a segment
    // shorter than [`MIN_BEND_DIST`] is a violation):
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
    let min_violations = fewest_bend
        .iter()
        .map(|(_, m, _, _)| violations_of(m))
        .min()
        .unwrap_or(0);
    let candidates: Vec<_> = fewest_bend
        .into_iter()
        .filter(|(_, m, _, _)| violations_of(m) == min_violations)
        .collect();
    // The centering pass on the candidates, in the trial order: the
    // first shapeable one wins, else the first (the shortest
    // fewest-bend fewest-violation route in the trial order):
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
/// stub tips, validated (axis alignment, clearances, rule 14, rule 15) —
/// or `None` when the combo is infeasible (a blocked stub, a blocked
/// tip, an unreachable goal, or a validation failure).
///
/// Rule 15 is a hard constraint of the search itself, read at every bend
/// closure ([`rule15_closure_ok`], [`rule15_terminus_ok`]): the combo's
/// route is its shortest rule-15-feasible one, or the combo is
/// infeasible. The finished merged path is re-checked with
/// [`path_rule15_ok`] — the backstop for the degenerate routes the
/// closure checks never ran on (the start == goal early return).
fn route_combo(
    line: &Line,
    ports: &LinePorts,
    ae: usize,
    be: usize,
    obs: &Obstacles<'_>,
) -> Option<Vec<egui::Pos2>> {
    let (pa, pb) = (ports.from[ae], ports.to[be]);
    // The stubs must be clear (they are exempt from their own exit
    // rectangle's band, but not from anything else).
    if !obs.stub_clear(&pa, line.from) || !obs.stub_clear(&pb, line.to) {
        return None;
    }
    let grid = Grid::new([(pa.tip, pa.point), (pb.tip, pb.point)], obs);
    let start = grid.node_at(pa.tip)?;
    let goal = grid.node_at(pb.tip)?;
    // The stub directions: the first grid hop must not spike back along
    // the first stub (the reverse of the port→tip normal), the arrival
    // hop must not come back along the last stub (the tip→port normal).
    let no_first = dir_of(unit_axis(pa.point, pa.tip)?) ^ 1;
    let no_last = dir_of(unit_axis(pb.point, pb.tip)?);
    // The constrained search: rule 15 is read at every bend closure
    // ([`rule15_closure_ok`], [`rule15_terminus_ok`]); a violated
    // spacing rules the hop (or the goal arrival) out, and the combo is
    // infeasible when the search exhausts without a valid arrival.
    let grid_path = astar(&grid, start, goal, obs, no_first, no_last)?;
    let path = assemble_route(&pa, &pb, &grid_path);
    // The backstop re-check: rule 15 read off the merged path (it also
    // catches the degenerate routes — the start == goal early return —
    // the closure checks never ran on).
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
/// clear of the obstacles, and every bend — the interior points (the
/// stub tips and the grid bends) — at least [`RECT_CLEARANCE`] from
/// every rectangle edge (rule 14). The first and last segments are the
/// **stubs** (the rectangle connections): each is exempt from the
/// clearance of its *own* exit rectangle — the connection itself lives
/// inside that band — but must still stay clear of every other
/// rectangle and of every routed polyline; every middle (grid) segment
/// must be clear of everything. The bend distance (rule 3) is soft
/// (rule 7): segments shorter than [`MIN_BEND_DIST`] are **not**
/// rejected — the shortest path wins. Taking the endpoint ids lets the
/// centering pass re-validate a path whose stubs changed length.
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
            seg_hits_rect(p, q, r.rect(), RECT_CLEARANCE)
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
    !path[1..n - 1]
        .iter()
        .any(|p| obs.rects.iter().any(|r| point_near_rect_edge(*p, r.rect())))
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
/// rule-15 spacing included) — and keeps the best candidate (bend beats
/// midpoint, smallest slide, then path order).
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
struct PortChoice {
    /// The line's id.
    line_id: u32,
    /// The edge index on the `from` rectangle (0..=3).
    from_edge: usize,
    /// The edge index on the `to` rectangle (0..=3).
    to_edge: usize,
}

/// Route every line of the document: the deterministic entry point the
/// app consumes (the SVG build, the line hit tests and the Line tool's
/// preview all go through it).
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
/// an earlier pass's, the cycle is broken in one step: the repeated
/// choice vector's groups are canonicalised and everything is re-routed
/// **pinned to that vector** — the output holds rule 12 by construction
/// (a line whose pinned ports cannot serve it falls back to the dashed
/// unroutable line, rule 11). The iteration is also capped at
/// [`MAX_ROUTING_PASSES`] (deterministic); a capped pass that is not
/// canonical falls back to the shortest canonical pass seen, if any.
pub(crate) fn route_all(squares: &[Rectangle], lines: &[Line]) -> Vec<RoutedLine> {
    let mut layout = PortLayout::new(squares, lines);
    let mut results: Vec<RoutedLine> = Vec::new();
    // The choice vectors seen so far — the cycle detection below.
    let mut seen: Vec<Vec<(u32, usize, usize)>> = Vec::new();
    // The shortest pass seen whose output holds rule 12: (total path
    // length, routes) — the fallback for a capped non-canonical pass.
    let mut best: Option<(f32, Vec<RoutedLine>)> = None;
    for pass in 0..MAX_ROUTING_PASSES {
        let (routed, choices) = route_pass(&layout, squares, lines, None, &[]);
        let canonical = rule12_holds(&layout, squares, lines, &choices);
        if canonical {
            let len: f32 = routed
                .iter()
                .filter_map(|r| r.path.as_ref())
                .map(|p| path_length(p))
                .sum();
            if best.as_ref().is_none_or(|(blen, _)| len < blen - EPS) {
                best = Some((len, routed.clone()));
            }
        }
        results = routed;
        if pass + 1 == MAX_ROUTING_PASSES {
            // The cap stopped the iteration: the last pass may carry
            // non-canonical ports — fall back to the shortest canonical
            // pass seen, if any.
            if !canonical && let Some((_, routes)) = best {
                return routes;
            }
            break;
        }
        let key: Vec<(u32, usize, usize)> = choices
            .iter()
            .map(|c| (c.line_id, c.from_edge, c.to_edge))
            .collect();
        if seen.contains(&key) {
            // The re-spacing iteration cycles (no fixed point): break
            // it in rounds — canonicalise the current groups and
            // re-route pinned to them. A pinned line whose canonical
            // port is blocked comes back unroutable and shrinks its
            // group, so the rounds repeat (each one re-spaces the
            // shrunken groups and routes the dropped lines free),
            // bounded and deterministic. The first round's output that
            // holds rule 12 wins; failing that, the best canonical
            // pass seen, else this pass's ordinary (deterministic,
            // fully routed) result.
            let mut pinned_choices = choices;
            // The (rectangle, edge) pairs a knocked-out line may not
            // exit from any more: the canonical placement of the pair
            // it tried is what knocked it out, so the free rounds send
            // it somewhere else instead of letting it re-join the same
            // contested edge and undo the exclusion.
            let mut banned: Vec<(u32, usize)> = Vec::new();
            for round in 0..CONVERGENCE_ROUNDS {
                respread_uneven_edges(&mut layout, squares, lines, &pinned_choices);
                // Alternate pinned and free rounds: the pinned round
                // holds the groups on their canonical ports; a free
                // round lets the lines a pinned round knocked out
                // (their canonical port was blocked) re-join on the
                // re-spaced board — the free round's re-spacing then
                // canonicalises the re-joined groups for the next
                // pinned round.
                let pins = (round % 2 == 0).then_some(pinned_choices.as_slice());
                let (routed, rchoices) = route_pass(&layout, squares, lines, pins, &banned);
                if rule12_holds(&layout, squares, lines, &rchoices) {
                    return routed;
                }
                if pins.is_some() {
                    // Ban the knocked-out lines' tried edge pairs.
                    for c in &pinned_choices {
                        if rchoices.iter().any(|r| r.line_id == c.line_id) {
                            continue;
                        }
                        if let Some(l) = lines.iter().find(|l| l.id == c.line_id) {
                            banned.push((l.from, c.from_edge));
                            banned.push((l.to, c.to_edge));
                        }
                    }
                }
                pinned_choices = rchoices;
            }
            if let Some((_, routes)) = best {
                return routes;
            }
            return results;
        }
        seen.push(key);
        // Rule 12: re-space the unevenly spaced edges (if any) and
        // re-route — until a pass changes nothing.
        if !respread_uneven_edges(&mut layout, squares, lines, &choices) {
            break;
        }
    }
    results
}

/// One full routing pass over the document with the given port layout
/// and optional edge pins: the lines routed shortest-direct-distance
/// first, each against the rectangles and the already-routed lines as
/// obstacles. With `pins` (the cycle-breaking pass of [`route_all`]),
/// every pinned line must connect through the given edge pair — the
/// rule-12 canonical ports the pin names — or it comes back unroutable.
/// `banned` lists the (rectangle, edge) pairs no line may exit from
/// (the convergence step's exclusion of the knocked-out lines' tried
/// edges). Returns the results **in the input order** of `lines`, plus one
/// [`PortChoice`] per routable line (the port edges the route landed
/// on).
fn route_pass(
    layout: &PortLayout,
    squares: &[Rectangle],
    lines: &[Line],
    pins: Option<&[PortChoice]>,
    banned: &[(u32, usize)],
) -> (Vec<RoutedLine>, Vec<PortChoice>) {
    let mut by_id: Vec<&Rectangle> = squares.iter().collect();
    by_id.sort_by_key(|r| r.id);
    // The routing order: shortest center-to-center distance first, ties
    // by line id (the deterministic priority the user confirmed).
    let dist_sq = |l: &Line| match (find_center(&by_id, l.from), find_center(&by_id, l.to)) {
        (Some(p), Some(q)) => (p.x - q.x).powi(2) + (p.y - q.y).powi(2),
        _ => f32::MAX,
    };
    let mut order: Vec<&Line> = lines
        .iter()
        .filter(|l| layout.ports_of(l.id).is_some())
        .collect();
    order.sort_by(|a, b| dist_sq(a).total_cmp(&dist_sq(b)).then(a.id.cmp(&b.id)));
    let mut routed_obs: Vec<(u32, Vec<egui::Pos2>)> = Vec::new();
    // The rule-15 bend table: every routed line's bends, appended as the
    // lines route (the table the A* bend checks read).
    let mut rule15_table: Vec<Rule15Bend> = Vec::new();
    let mut results: Vec<RoutedLine> = Vec::with_capacity(order.len());
    let mut choices: Vec<PortChoice> = Vec::new();
    for line in order {
        // Safety: filtered by `ports_of` above.
        let ports = layout.ports_of(line.id).expect("filtered above");
        let obs = Obstacles {
            rects: squares,
            routed: &routed_obs,
            bends: &rule15_table,
        };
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
            rule15_table.extend(rule15_bends_of(&path));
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
