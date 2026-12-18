//! The topology planner: **where** each line connects and **which
//! lines can be routed at all** — the polynomial part of Erickson &
//! Nayyeri, *Shortest Non-Crossing Walks in the Plane*
//! (https://jeffe.cs.illinois.edu/pubs/pdf/noncrossing.pdf), adapted
//! to the rectangle document.
//!
//! # The idea
//!
//! The router's hard rules (the grid, the clearance, the equal
//! spacing, the corridor stack) decide **how** a line is drawn — this
//! module decides **where** its endpoints sit and **which** lines a
//! non-crossing routing can connect at all, following the paper's
//! connection-graph formulation:
//!
//! 1. **Center lines** — every line starts as the segment between its
//!    two rectangles' centers. The edge each endpoint connects on is
//!    the edge the center line **exits** its rectangle through
//!    ([`exit_edge`]) — the geometric exit, not the dominant-axis
//!    facing edge (the two agree for equal-sized rectangles; for
//!    elongated ones the exit edge is the genuinely closer one).
//! 2. **The connection graph** `C` — one node per rectangle, one arc
//!    per line, embedded by the **counterclockwise angular order** of
//!    the incident lines around each rectangle ([`slot_angle`] — the
//!    rotation system's order at the node). The router's connection
//!    points follow the same order linearized at each edge
//!    ([`slot_projection`] — where the center lines cross it), so the
//!    topology and the slots never disagree.
//! 3. **The decision (the paper's Theorem 3.1/3.3)** — the terminal
//!    pairs can be connected by non-crossing walks **iff** `C`'s
//!    rotation system has a planar embedding, decided in linear time
//!    by tracing its faces: the embedding is planar iff every
//!    connected component's face count matches Euler's formula
//!    (`F = 2 − V + E`). A line whose removal is needed to make the
//!    system planar **cannot** be routed without crossing another
//!    line — it is marked dashed (the largest routable subset stays
//!    solid; the greedy removal is by line id, deterministic).
//!
//! The paper's full shortest-walk algorithm is exponential in the
//! number of rectangles (`2^(2^O(h))`), so it is **not** run — the
//! actual shortest routes on the grid (least bends, corridor stack)
//! are the [`crate::router`]'s A\* search's job, over the assignment
//! and the order this module fixes. Planarity guarantees non-crossing
//! *walks* exist, not that a grid route satisfying the hard rules
//! exists — the router keeps its dashed fallback for that gap.
//!
//! # Determinism
//!
//! Everything is a pure, deterministic function of the geometry: the
//! exit edges and the angular orders from the centers, the face trace
//! in arc-index order, the greedy removal in line-id order.

use std::collections::HashMap;

use eframe::egui;

use crate::model::{Line, Rectangle};

/// The topology plan of a document — see the [module docs](self).
pub(crate) struct Topo {
    /// Per line: the `(from_edge, to_edge)` the center line exits and
    /// enters (the router's edge indices: 0 = left, 1 = right,
    /// 2 = top, 3 = bottom), or `None` for a line without a shape (a
    /// missing endpoint rectangle or a self-loop).
    pub(crate) assign: Vec<Option<[usize; 2]>>,
    /// Per line: **topologically unroutable** — the connection graph
    /// is non-planar with it, so no non-crossing routing connects it
    /// (the greedy repair dashed it). Drawn dashed like the router's
    /// grid fallback.
    pub(crate) dashed: Vec<bool>,
}

/// The angular order key of an incident line around a rectangle: the
/// angle of the direction **to the other rectangle's center** (screen
/// coordinates, y grows down; ties are broken by the caller — the line
/// id). This is the rotation system's order at the node: radially
/// projecting the directions onto the boundary preserves their
/// **cyclic** order, so this angular order *is* the counterclockwise
/// boundary order of the connection points around the rectangle.
///
/// Note: as a **linear** order along one edge it is only the crossing
/// order on the top/left/right edges — on the bottom edge the radial
/// projection reverses it (y grows down), and the ±180° branch cut
/// scrambles it on the left edge. The router's connection points
/// therefore sort by [`slot_projection`] — this cyclic order
/// linearized at each edge — not by the raw angle.
pub(crate) fn slot_angle(from_center: egui::Pos2, other_center: egui::Pos2) -> f32 {
    (other_center.y - from_center.y).atan2(other_center.x - from_center.x)
}

/// The coordinate along the assigned edge at which the center-to-center
/// segment crosses the rectangle's boundary — the **radial projection**
/// of the segment onto the edge (the exit point [`exit_edge`] picks).
///
/// This is the boundary order of the connection points **on that edge**:
/// where the center lines actually cross it (the rotation system's
/// cyclic [`slot_angle`] order linearized at the edge — on the bottom
/// edge that is the *reverse* of the ascending-angle order, and the
/// ±180° branch cut makes the raw angle unsuitable as a linear order on
/// the left edge). Computed from the **base** geometry — stable against
/// the router's extension, like the assignment and the rotation. Ties
/// (collinear centers — a bundle) are broken by the caller (the line
/// id).
pub(crate) fn slot_projection(r: &Rectangle, edge: usize, other: egui::Pos2) -> f32 {
    let rect = r.base_rect();
    let dx = other.x - r.center.x;
    let dy = other.y - r.center.y;
    let tx = if dx != 0.0 {
        ((if dx > 0.0 { rect.max.x } else { rect.min.x }) - r.center.x) / dx
    } else {
        f32::INFINITY
    };
    let ty = if dy != 0.0 {
        ((if dy > 0.0 { rect.max.y } else { rect.min.y }) - r.center.y) / dy
    } else {
        f32::INFINITY
    };
    // The exit parameter (the edge `exit_edge` picks) — the crossing
    // point's coordinate along the edge:
    let s = tx.min(ty);
    match edge {
        0 | 1 => r.center.y + s * dy,
        _ => r.center.x + s * dx,
    }
}

/// The edge of `r` the center-to-center segment **exits** through:
/// the edge containing the segment's first boundary crossing. `tx` /
/// `ty` are the segment parameters (fractions of the center-to-center
/// span) at which it reaches the rectangle's vertical / horizontal
/// boundary; the smaller one is the exit. A tie (a corner exit) goes
/// to the vertical edge — the same convention as the old dominant-axis
/// rule (a tie goes to x).
pub(crate) fn exit_edge(r: &Rectangle, other: egui::Pos2) -> usize {
    let rect = r.base_rect();
    let dx = other.x - r.center.x;
    let dy = other.y - r.center.y;
    let tx = if dx != 0.0 {
        ((if dx > 0.0 { rect.max.x } else { rect.min.x }) - r.center.x) / dx
    } else {
        f32::INFINITY
    };
    let ty = if dy != 0.0 {
        ((if dy > 0.0 { rect.max.y } else { rect.min.y }) - r.center.y) / dy
    } else {
        f32::INFINITY
    };
    if tx <= ty {
        if dx >= 0.0 {
            1
        } else {
            0
        }
    } else if dy >= 0.0 {
        3
    } else {
        2
    }
}

/// One arc of the connection graph: the rectangles' **indices** in
/// `squares` (the from and to endpoint) and the line's id (the
/// deterministic order key).
type Arc = (usize, usize, u32);

/// The connection graph over the given lines: the arcs (in line order)
/// and the **rotation system** — per node, the incident arc indices in
/// the counterclockwise angular order (ties by line id, then arc
/// index — deterministic).
fn connection_graph(squares: &[Rectangle], lines: &[Line], active: &[bool]) -> (Vec<Arc>, Vec<Vec<usize>>) {
    let pos: HashMap<u32, usize> = squares.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
    // The arcs, in line order — the deterministic order key of the
    // whole planner:
    let arcs: Vec<Arc> = lines
        .iter()
        .enumerate()
        .filter(|&(li, _)| active[li])
        .filter_map(|(_, line)| {
            let (Some(&u), Some(&v)) = (pos.get(&line.from), pos.get(&line.to)) else {
                return None;
            };
            if u == v {
                return None; // a self-loop — not a connectable pair
            }
            Some((u, v, line.id))
        })
        .collect();
    // The rotation: per node, the incident arcs by the angle of the
    // direction to the other endpoint. Ties (collinear centers — e.g.
    // several lines between one pair) break **consistently**: ascending
    // line id at the arc's *from* endpoint, descending at its *to*
    // endpoint — the two endpoints of a tied bundle then see the arcs
    // in **reversed** orders, exactly as a planar bundle's embedding
    // does (the bigon chain: any tie configuration stays planar under
    // the reversed rotations; the same-order tie can trace a torus).
    // The router's connection points break the same ties the *other*
    // way (ascending id at both ends — the untwisted, straight-bundle
    // order); both are valid planar orders of the same bundle, so the
    // decision here never contradicts the drawing:
    let mut rotation: Vec<Vec<(f32, i64, usize)>> = vec![Vec::new(); squares.len()];
    for (ai, &(u, v, id)) in arcs.iter().enumerate() {
        let key = id as i64;
        rotation[u].push((slot_angle(squares[u].center, squares[v].center), key, ai));
        rotation[v].push((slot_angle(squares[v].center, squares[u].center), -key, ai));
    }
    let rotation = rotation
        .into_iter()
        .map(|mut node| {
            node.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
            node.into_iter().map(|(_, _, ai)| ai).collect()
        })
        .collect();
    (arcs, rotation)
}

/// The number of faces of the rotation system's embedding, traced per
/// connected component (Euler): every directed arc `(arc, dir)` —
/// `dir = 0` traversed from-to, `1` from-to reversed — has exactly one
/// **next**: at the arc's head node, the rotation's following arc,
/// traversed away from the head. The face cycles of that functional
/// graph are the embedding's faces; the component is planar iff its
/// face count matches `F = 2 − V + E` (genus 0). Components without
/// arcs (isolated nodes) are trivially planar and skipped.
fn is_planar(arcs: &[Arc], rotation: &[Vec<usize>]) -> bool {
    let n = rotation.len();
    // The components (nodes joined by arcs):
    let mut comp: Vec<Option<usize>> = vec![None; n];
    let mut next_comp = 0_usize;
    for &(u, v, _) in arcs {
        match (comp[u], comp[v]) {
            (Some(a), Some(b)) if a != b => {
                // Merge the two components (relabelling the smaller
                // one's nodes — the count below only needs the ids):
                let (lo, hi) = if a < b { (a, b) } else { (b, a) };
                for c in comp.iter_mut() {
                    if *c == Some(hi) {
                        *c = Some(lo);
                    }
                }
            }
            (None, None) => {
                comp[u] = Some(next_comp);
                comp[v] = Some(next_comp);
                next_comp += 1;
            }
            (Some(a), None) => comp[v] = Some(a),
            (None, Some(b)) => comp[u] = Some(b),
            _ => {}
        }
    }
    // Per component: the nodes, the arcs and the face trace:
    let mut planar = true;
    for cid in 0..next_comp {
        let members: Vec<usize> = (0..n).filter(|&i| comp[i] == Some(cid)).collect();
        let comp_arcs: Vec<usize> = arcs
            .iter()
            .enumerate()
            .filter(|&(_, &(u, v, _))| comp[u] == Some(cid) && comp[v] == Some(cid))
            .map(|(ai, _)| ai)
            .collect();
        if comp_arcs.is_empty() {
            continue; // no arcs — trivially planar
        }
        // The face cycles over the component's directed arcs:
        let mut seen = vec![false; comp_arcs.len() * 2];
        let mut faces = 0_usize;
        let idx_of = |ai: usize| comp_arcs.iter().position(|&x| x == ai).expect("component arc");
        for start in 0..comp_arcs.len() * 2 {
            if seen[start] {
                continue;
            }
            faces += 1;
            let mut state = start;
            loop {
                seen[state] = true;
                let ai = comp_arcs[state / 2];
                let dir = state % 2;
                // The head node (arrived at) and the next arc:
                let head = if dir == 0 { arcs[ai].1 } else { arcs[ai].0 };
                let rot = &rotation[head];
                let p = rot.iter().position(|&x| x == ai).expect("incident arc");
                let b = rot[(p + 1) % rot.len()];
                // b is traversed away from the head:
                let dir_b = if arcs[b].0 == head { 0 } else { 1 };
                state = idx_of(b) * 2 + dir_b;
                if state == start {
                    break;
                }
            }
        }
        // Euler: planar (genus 0) iff F = 2 − V + E:
        if faces as i64 != 2 - members.len() as i64 + comp_arcs.len() as i64 {
            planar = false;
            break;
        }
    }
    planar
}

/// The topology plan of the document — the module's three steps: the
/// exit-edge assignment, the connection graph with its angular
/// rotations, and the planarity decision with the greedy repair (the
/// lines dashed to restore planarity, by line id). Pure and
/// deterministic — see the [module docs](self).
pub(crate) fn plan(squares: &[Rectangle], lines: &[Line]) -> Topo {
    let pos: HashMap<u32, usize> = squares.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
    // 1. The exit-edge assignment (from the base geometry — stable
    //    against the router's extension, like the old facing edges):
    let assign: Vec<Option<[usize; 2]>> = lines
        .iter()
        .map(|line| {
            if line.from == line.to {
                return None;
            }
            let (Some(&ui), Some(&vi)) = (pos.get(&line.from), pos.get(&line.to)) else {
                return None;
            };
            let (a, c) = (&squares[ui], &squares[vi]);
            Some([exit_edge(a, c.center), exit_edge(c, a.center)])
        })
        .collect();
    let mut dashed = vec![false; lines.len()];
    // 2./3. The planarity decision with the greedy repair: while the
    // connection graph is non-planar, dash the line whose removal
    // restores it — the first by line id that does (a line whose
    // removal fixes the embedding is exactly an involved line); if no
    // single removal does, the most-connected line (deterministic
    // fallback for the dense cases).
    loop {
        let active: Vec<bool> = (0..lines.len()).map(|li| assign[li].is_some() && !dashed[li]).collect();
        let (arcs, rotation) = connection_graph(squares, lines, &active);
        if is_planar(&arcs, &rotation) {
            break;
        }
        let mut chosen: Option<usize> = None;
        for li in 0..lines.len() {
            if !active[li] {
                continue;
            }
            let mut trial = active.clone();
            trial[li] = false;
            let (t_arcs, t_rotation) = connection_graph(squares, lines, &trial);
            if is_planar(&t_arcs, &t_rotation) {
                chosen = Some(li);
                break;
            }
        }
        let li = match chosen {
            Some(li) => li,
            // No single removal restores planarity — the most-connected
            // line goes (ties by the lowest line index):
            None => {
                let degree = |li: usize| {
                    let (Some(&a), Some(&b)) = (pos.get(&lines[li].from), pos.get(&lines[li].to))
                    else {
                        return 0;
                    };
                    arcs.iter().filter(|&&(u, v, _)| u == a || v == a || u == b || v == b).count()
                };
                (0..lines.len())
                    .filter(|&x| active[x])
                    .max_by_key(|&x| (degree(x), std::cmp::Reverse(x)))
                    .expect("a non-planar system has an active line")
            }
        };
        dashed[li] = true;
    }
    Topo { assign, dashed }
}

#[cfg(test)]
#[path = "../test/topology_tests.rs"]
pub(crate) mod tests;
