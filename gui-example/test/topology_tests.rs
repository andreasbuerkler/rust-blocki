//! Unit tests for the `topology` module — the code under test is
//! [src/topology.rs](../../src/topology.rs).
//!
//! This file is not compiled on its own: it is pulled into the crate
//! as `crate::topology::tests` by the `#[path]` declaration at the end
//! of `src/topology.rs`, so `use super::*;` below still reaches the
//! module's private items.
//!
//! The tests pin the paper's polynomial parts end to end: the
//! center-line exit edges, the connection graph's angular rotation,
//! the face-trace planarity decision (Euler), the greedy repair
//! (non-planar systems dash the involved line), the planar multi-arc
//! cases (several lines between one pair), and the determinism.

use super::*;

/// A rectangle with its **min corner** at `(x, y)` and the given size
/// — the grid-friendly constructor (the tests place everything on the
/// routing grid, like the Add tool does).
fn sq(id: u32, x: f32, y: f32, w: f32, h: f32) -> Rectangle {
    Rectangle {
        id,
        center: egui::pos2(x + w / 2.0, y + h / 2.0),
        size: egui::vec2(w, h),
        route_size: egui::vec2(w, h),
        color: egui::Color32::from_rgb(255, 122, 89),
    }
}

fn line(id: u32, from: u32, to: u32) -> Line {
    Line {
        id,
        from,
        to,
        color: egui::Color32::from_rgb(214, 214, 214),
    }
}

// ---------------------------------------------------------------------------
// exit_edge — the center line's boundary exit
// ---------------------------------------------------------------------------

#[test]
fn the_exit_edge_is_the_center_lines_boundary_crossing() {
    let a = sq(1, 0.0, 0.0, 25.0, 25.0);
    // The other center directly right → the right edge:
    assert_eq!(exit_edge(&a, egui::pos2(100.0, 12.5)), 1);
    // Directly left → the left edge:
    assert_eq!(exit_edge(&a, egui::pos2(-100.0, 12.5)), 0);
    // Directly above (y grows down) → the top edge:
    assert_eq!(exit_edge(&a, egui::pos2(12.5, -100.0)), 2);
    // Directly below → the bottom edge:
    assert_eq!(exit_edge(&a, egui::pos2(12.5, 100.0)), 3);
}

#[test]
fn an_elongated_rectangle_exits_through_the_genuinely_closer_edge() {
    // A wide, flat rectangle: the other center up-right — the dominant
    // axis (x) would say the right edge, but the center line reaches
    // the top boundary first (the rectangle is flat):
    let a = sq(1, 0.0, 0.0, 50.0, 5.0);
    assert_eq!(exit_edge(&a, egui::pos2(30.0, -20.0)), 2);
    // The mirror — a tall, thin rectangle exits through the side:
    let b = sq(2, 0.0, 0.0, 5.0, 50.0);
    assert_eq!(exit_edge(&b, egui::pos2(20.0, -30.0)), 1);
}

#[test]
fn a_corner_exit_goes_to_the_vertical_edge() {
    // Equal squares, the other center on the 45° diagonal — the segment
    // exits through the corner; the tie goes to x (the vertical edge),
    // the old dominant-axis convention:
    let a = sq(1, 0.0, 0.0, 25.0, 25.0);
    assert_eq!(exit_edge(&a, egui::pos2(100.0, 100.0)), 1);
    assert_eq!(exit_edge(&a, egui::pos2(-100.0, -100.0)), 0);
}

// ---------------------------------------------------------------------------
// plan — the exit-edge assignment and the planar cases
// ---------------------------------------------------------------------------

#[test]
fn one_line_connects_the_facing_exit_edges() {
    let a = sq(1, 0.0, 50.0, 25.0, 25.0);
    let b = sq(2, 100.0, 50.0, 25.0, 25.0);
    let l = line(1, 1, 2);
    let topo = plan(&[a, b], &[l]);
    assert_eq!(topo.assign, vec![Some([1, 0])]); // a's right, b's left
    assert_eq!(topo.dashed, vec![false]);
}

#[test]
fn several_lines_between_one_pair_stay_solid() {
    // The parallel arcs between one pair form bigons — planar (Euler:
    // F = 2 − V + E = 3): nothing is dashed. The bundle's rotations at
    // the two endpoints are reversed (the consistent tie-break), so the
    // face trace sees the bigons instead of a torus:
    let a = sq(1, 0.0, 50.0, 25.0, 25.0);
    let b = sq(2, 100.0, 50.0, 25.0, 25.0);
    let lines = [line(1, 1, 2), line(2, 2, 1), line(3, 1, 2)];
    let topo = plan(&[a, b], &lines);
    assert_eq!(topo.dashed, vec![false; 3]);
    // The exit edges: a's right / b's left — and the reversed line
    // (2 → 1) the mirror:
    assert_eq!(topo.assign, vec![Some([1, 0]), Some([0, 1]), Some([1, 0])]);
}

#[test]
fn a_tree_of_rectangles_is_planar() {
    // A chain A — B — C plus a branch: a tree is always planar
    // (F = 1 per component, Euler: 2 − V + (V − 1) = 1):
    let a = sq(1, 0.0, 0.0, 25.0, 25.0);
    let b = sq(2, 100.0, 0.0, 25.0, 25.0);
    let c = sq(3, 100.0, 100.0, 25.0, 25.0);
    let d = sq(4, 0.0, 100.0, 25.0, 25.0);
    let lines = [
        line(1, 1, 2),
        line(2, 2, 3),
        line(3, 3, 4),
        line(4, 4, 1), // a cycle, still planar (F = 2)
    ];
    let topo = plan(&[a, b, c, d], &lines);
    assert_eq!(topo.dashed, vec![false; 4]);
}

#[test]
fn a_line_without_endpoints_or_a_self_loop_has_no_assignment() {
    let a = sq(1, 0.0, 0.0, 25.0, 25.0);
    let lines = [line(1, 1, 99), line(2, 1, 1)];
    let topo = plan(&[a], &lines);
    assert_eq!(topo.assign, vec![None, None]);
    assert_eq!(topo.dashed, vec![false, false]); // skipped, never dashed
}

// ---------------------------------------------------------------------------
// is_planar — the face-trace decision on the connection graph
// ---------------------------------------------------------------------------

/// Builds the connection graph over `n` nodes from the arc list
/// (pairs of node indices) with the given rotation at every node — the
/// rotation given as the per-node incident arc indices.
fn system(pairs: &[(usize, usize)], rotation: &[Vec<usize>]) -> (Vec<Arc>, Vec<Vec<usize>>) {
    let arcs: Vec<Arc> = pairs
        .iter()
        .enumerate()
        .map(|(i, &(u, v))| (u, v, i as u32))
        .collect();
    (arcs, rotation.to_vec())
}

#[test]
fn the_face_trace_decides_the_classic_planar_graphs() {
    // One arc: V=2, E=1, F=1 = 2 − 2 + 1 ✓:
    let (arcs, rot) = system(&[(0, 1)], &[vec![0], vec![0]]);
    assert!(is_planar(&arcs, &rot));
    // A triangle (A-B, B-C, C-A) with the planar rotation:
    // V=3, E=3, F=2:
    let (arcs, rot) = system(
        &[(0, 1), (1, 2), (2, 0)],
        &[vec![0, 2], vec![0, 1], vec![1, 2]],
    );
    assert!(is_planar(&arcs, &rot));
    // K4 with the planar rotation (the tetrahedron): V=4, E=6, F=4 —
    // the rotation the geometry gives (node 0 inside the triangle
    // 1-2-3, angles ascending, y down):
    let (arcs, rot) = system(
        &[(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)],
        &[
            vec![0, 1, 2],
            vec![3, 0, 4],
            vec![5, 1, 3],
            vec![4, 2, 5],
        ],
    );
    assert!(is_planar(&arcs, &rot));
}

#[test]
fn the_face_trace_detects_k33() {
    // K3,3 (the utility graph) — non-planar (genus 1: its standard
    // rotation traces F = 3 faces, Euler would demand 5):
    let pairs = [
        (0, 3),
        (0, 4),
        (0, 5),
        (1, 3),
        (1, 4),
        (1, 5),
        (2, 3),
        (2, 4),
        (2, 5),
    ];
    // The standard rotation: every u sees the v's in the same order,
    // every v the u's in the same order:
    let rotation = vec![
        vec![0, 1, 2], // u1
        vec![3, 4, 5], // u2
        vec![6, 7, 8], // u3
        vec![0, 3, 6], // v1
        vec![1, 4, 7], // v2
        vec![2, 5, 8], // v3
    ];
    let (arcs, rot) = system(&pairs, &rotation);
    assert!(!is_planar(&arcs, &rot));
    // Removing **one** arc does not restore planarity: in a 2-connected
    // component the removed arc's two darts lie on two distinct faces,
    // whose merge keeps the Euler characteristic (and the genus) — the
    // greedy repair's single-removal premise only holds for the graphs
    // whose obstruction is a bridge-like conflict:
    let rotation2 = vec![
        vec![0, 1, 2], // u1
        vec![3, 4],    // u2 (its edge to v1 removed)
        vec![5, 6, 7], // u3
        vec![0, 5],    // v1
        vec![1, 3, 6], // v2
        vec![2, 4, 7], // v3
    ];
    let pairs2 = [
        (0, 3),
        (0, 4),
        (0, 5),
        (1, 4),
        (1, 5),
        (2, 3),
        (2, 4),
        (2, 5),
    ];
    let (arcs2, rot2) = system(&pairs2, &rotation2);
    assert!(!is_planar(&arcs2, &rot2));
}

// ---------------------------------------------------------------------------
// plan — the greedy repair dashes the involved line
// ---------------------------------------------------------------------------

#[test]
fn the_geometric_k33_dashes_the_involved_lines() {
    // The geometric K3,3: three rectangles on the left, three on the
    // right, every left one connected to every right one. Its angular
    // rotation is the standard (non-planar) K3,3 rotation. Removing one
    // arc does **not** restore planarity (a 2-connected component keeps
    // its Euler characteristic under an edge removal — the two faces
    // beside the arc merge), so the greedy repair dashes **two** lines
    // here — more than the abstract minimum of one (which would need a
    // different rotation, i.e. different exit edges); the dashed set is
    // deterministic and the remainder planar:
    let squares = [
        sq(1, 0.0, 0.0, 25.0, 25.0),
        sq(2, 0.0, 60.0, 25.0, 25.0),
        sq(3, 0.0, 120.0, 25.0, 25.0),
        sq(4, 200.0, 30.0, 25.0, 25.0),
        sq(5, 200.0, 90.0, 25.0, 25.0),
        sq(6, 200.0, 150.0, 25.0, 25.0),
    ];
    let mut lines = Vec::new();
    let mut id = 1;
    for &u in &[1, 2, 3] {
        for &v in &[4, 5, 6] {
            lines.push(line(id, u, v));
            id += 1;
        }
    }
    let topo = plan(&squares, &lines);
    let dashed = topo.dashed.iter().filter(|&&d| d).count();
    assert_eq!(dashed, 2, "K3,3's induced rotation needs two removals");
    // Deterministic across runs:
    let topo2 = plan(&squares, &lines);
    assert_eq!(topo.dashed, topo2.dashed);
    // The exit edges are still assigned for every line (the dashed
    // ones connect their connection points like any fallback):
    assert!(topo.assign.iter().all(|a| a.is_some()));
}

#[test]
fn the_repair_leaves_a_planar_remainder() {
    // The repair's guarantee, on the geometric K3,3: removing every
    // dashed line leaves a document whose topology dashes nothing —
    // the plan is self-consistent:
    let squares = [
        sq(1, 0.0, 0.0, 25.0, 25.0),
        sq(2, 0.0, 60.0, 25.0, 25.0),
        sq(3, 0.0, 120.0, 25.0, 25.0),
        sq(4, 200.0, 30.0, 25.0, 25.0),
        sq(5, 200.0, 90.0, 25.0, 25.0),
        sq(6, 200.0, 150.0, 25.0, 25.0),
    ];
    let mut lines = Vec::new();
    let mut id = 1;
    for &u in &[1, 2, 3] {
        for &v in &[4, 5, 6] {
            lines.push(line(id, u, v));
            id += 1;
        }
    }
    let topo = plan(&squares, &lines);
    let kept: Vec<Line> = lines
        .iter()
        .cloned()
        .zip(topo.dashed.iter())
        .filter(|&(_, &d)| !d)
        .map(|(l, _)| l)
        .collect();
    let topo2 = plan(&squares, &kept);
    assert!(
        topo2.dashed.iter().all(|&d| !d),
        "the undashed remainder must be routable"
    );
}

// ---------------------------------------------------------------------------
// slot_angle — the angular order shared with the router's slots
// ---------------------------------------------------------------------------

#[test]
fn the_slot_angle_orders_the_directions_counterclockwise() {
    let c = egui::pos2(0.0, 0.0);
    let right = slot_angle(c, egui::pos2(10.0, 0.0));
    let below = slot_angle(c, egui::pos2(0.0, 10.0)); // y grows down
    let left = slot_angle(c, egui::pos2(-10.0, 0.0));
    let above = slot_angle(c, egui::pos2(0.0, -10.0));
    // Ascending angle: above (−π/2) < right (0) < below (+π/2) < left (π):
    assert!(above < right && right < below && below < left);
}



#[test]
fn the_slot_projection_is_the_boundary_order_not_the_angular_order() {
    // The rotation system's cyclic order linearized at an edge is **not**
    // the raw angular order: on the bottom edge the radial projection
    // **reverses** it (y grows down), and on the left edge the ±180°
    // branch cut scrambles it. The reported squares.svg hit exactly
    // this: rect 2's bottom edge carries the 1→2 bundle (center lines
    // exiting at x ≈ 71) and the 3→2 bundle (x ≈ 81); the angular sort
    // (98.1° < 131.6°) put the 3→2 bundle on the left — reversed —
    // which walled its stubs off behind the 1→2 corridor row:
    let r = sq(1, 0.0, 0.0, 25.0, 25.0); // center (12.5, 12.5), bottom edge y = 25
    // The other center down-**left** (angle ≈ 123° — the *larger*
    // angle) and down-**right** (angle ≈ 52°):
    let left = egui::pos2(-20.0, 60.0);
    let right = egui::pos2(50.0, 60.0);
    assert!(
        slot_angle(r.center, left) > slot_angle(r.center, right),
        "the left target has the larger angle"
    );
    // The radial projection orders them by where the center lines
    // **cross the edge**: the left target's crossing is further left:
    assert!(slot_projection(&r, 3, left) < slot_projection(&r, 3, right));
    // The crossings sit exactly where the center lines meet y = 25:
    // s = (25 − 12.5)/dy, x = 12.5 + s·dx:
    assert!((slot_projection(&r, 3, left) - (12.5 + (12.5 / 47.5) * -32.5)).abs() < 1e-3);
    assert!((slot_projection(&r, 3, right) - (12.5 + (12.5 / 47.5) * 37.5)).abs() < 1e-3);
}

#[test]
fn the_slot_projection_survives_the_branch_cut_on_the_left_edge() {
    // The left edge (dx < 0): the raw angle wraps at ±180° — a target
    // due left (angle 180°) sorts *last* by angle, though its crossing
    // sits in the **middle** of the edge. The projection orders by the
    // crossing's y, immune to the cut:
    let r = sq(1, 0.0, 0.0, 25.0, 25.0); // center (12.5, 12.5), left edge x = 0
    let above = egui::pos2(12.5, -50.0); // angle −90°, crosses at y ≈ 0
    let middle = egui::pos2(-50.0, 12.5); // angle 180°, crosses at y = 12.5
    let below = egui::pos2(12.5, 75.0); // angle +90°, crosses at y ≈ 25
    assert!(slot_angle(r.center, middle) > slot_angle(r.center, below));
    assert!(
        slot_projection(&r, 0, above) < slot_projection(&r, 0, middle)
            && slot_projection(&r, 0, middle) < slot_projection(&r, 0, below),
        "the projections keep the boundary order above → middle → below"
    );
}

