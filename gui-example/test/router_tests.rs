//! Unit tests for the `router` module — the code under test is
//! [src/router.rs](../../src/router.rs).
//!
//! This file is not compiled on its own: it is pulled into the crate
//! as `crate::router::tests` by the `#[path]` declaration at the end
//! of `src/router.rs`, so `use super::*;` below still reaches the
//! module's private items.
//!
//! The tests pin the routing rules end to end (through
//! [`route_all`], the pipeline the app runs): grid routing with the
//! least bends possible, perpendicular stubs one [`CLEARANCE`] (5)
//! away from the rectangle edges, the keep-out spacing, the equally
//! spaced connection points in the boundary order of the center lines
//! (with the extension that makes the equal spacing land on the grid),
//! the automatic rectangle extension ([`effective_sizes`]), the
//! crossing/overlap exclusion between two routed lines, and the dashed
//! fallback for the unroutable cases.

use super::*;
use crate::model::INITIAL_SIDE;

/// A rectangle with its **min corner** at `(x, y)` and the given size —
/// the grid-friendly constructor (the tests place everything on the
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

/// The shape of the only line in a one-line document.
fn route_pair(a: &Rectangle, b: &Rectangle) -> LineShape {
    let squares = [*a, *b];
    let l = line(1, a.id, b.id);
    route_all(&squares, &[l])
        .shape_of(&l)
        .expect("both rectangles exist")
        .clone()
}

/// The number of 90° bends of a (compressed) polyline — every interior
/// point of a compressed polyline is a bend.
fn bends(shape: &LineShape) -> usize {
    shape.points.len() - 2
}

/// `true` when every point of the shape sits on a routing grid
/// crossing (a multiple of [`GRID_STEP`] within the placeable region).
fn all_on_grid(shape: &LineShape) -> bool {
    shape.points.iter().all(|p| {
        for c in [p.x, p.y] {
            let f = (c - WORLD_MIN) / GRID_STEP;
            if (f - f.round()).abs() > 1e-3 || f < 0.0 || f > (NODES as f32 - 1.0) {
                return false;
            }
        }
        true
    })
}

#[test]
fn a_single_line_lands_in_the_middle_of_its_edge() {
    // a (50..75 × 50..75) and b (100..125 × 50..75), same row: the
    // single line lands on each facing edge's middle — the edge's
    // middle (offset 12.5) quantizes to the nearest grid crossing
    // (offset 15):
    let a = sq(1, 50.0, 50.0, INITIAL_SIDE, INITIAL_SIDE);
    let b = sq(2, 100.0, 50.0, INITIAL_SIDE, INITIAL_SIDE);
    let shape = route_pair(&a, &b);
    assert!(!shape.dashed);
    // straight (same row) — the compressed polyline is the plain
    // segment between the two connection points:
    assert_eq!(shape.points, vec![egui::pos2(75.0, 65.0), egui::pos2(100.0, 65.0)]);
    assert_eq!(bends(&shape), 0);
    assert!(all_on_grid(&shape));
    // reversed — the connection points follow the from/to rectangles:
    let shape = route_pair(&b, &a);
    assert_eq!(shape.points, vec![egui::pos2(100.0, 65.0), egui::pos2(75.0, 65.0)]);
}

#[test]
fn the_stub_is_perpendicular_and_one_clearance_long() {
    // b above a (same column): the line leaves a's top edge
    // perpendicular (the stub runs from the connection point on the
    // edge to the first grid crossing — exactly CLEARANCE away — where
    // the first bend then sits, never closer):
    let a = sq(1, 50.0, 100.0, INITIAL_SIDE, INITIAL_SIDE); // y 100..125
    let b = sq(2, 50.0, 50.0, INITIAL_SIDE, INITIAL_SIDE); // y 50..75
    let shape = route_pair(&a, &b);
    assert!(!shape.dashed);
    // a's connection point is on its top edge (y = 100, the middle
    // quantized), b's on its bottom edge (y = 75):
    assert_eq!(shape.points[0], egui::pos2(65.0, 100.0));
    assert_eq!(*shape.points.last().unwrap(), egui::pos2(65.0, 75.0));
    // straight up the column — the stub segment (65, 100) → (65, 95)
    // and the whole route stay on the column x = 65:
    assert_eq!(shape.points, vec![egui::pos2(65.0, 100.0), egui::pos2(65.0, 75.0)]);
    assert!(all_on_grid(&shape));
}

#[test]
fn the_route_keeps_the_clearance_from_a_blocking_rectangle() {
    // a → b along the row y 0..25, with c (50..75 × 0..25) in between:
    // the straight route would run straight through c — the line
    // instead detours around it, keeping CLEARANCE (5) from every
    // point of c (the points exactly 5 away are the closest ones
    // allowed — the route hugs c's keep-out boundary):
    let a = sq(1, 0.0, 0.0, INITIAL_SIDE, INITIAL_SIDE);
    let b = sq(2, 100.0, 0.0, INITIAL_SIDE, INITIAL_SIDE);
    let c = sq(3, 50.0, 0.0, INITIAL_SIDE, INITIAL_SIDE);
    let squares = [a, b, c];
    let l = line(1, 1, 2);
    let plan = route_all(&squares, &[l]);
    let shape = plan.shape_of(&l).expect("a and b exist");
    assert!(!shape.dashed, "c must not block the line, only detour it");
    // every point stays out of c expanded by less than CLEARANCE
    // (strictly inside (45, 80) × (−5, 30) is off limits):
    for p in &shape.points {
        let too_close = 45.0 < p.x && p.x < 80.0 && -5.0 < p.y && p.y < 30.0;
        assert!(!too_close, "point {p:?} violates the clearance of c");
    }
    // The detour around c is a U-shape with 4 bends (out of the row,
    // along a clearance column, along a clearance row, back into the
    // row) — the route touches c's keep-out boundary exactly 5 away:
    assert_eq!(bends(&shape), 4);
    assert!(
        shape
            .points
            .iter()
            .any(|p| p.x == 45.0 || p.x == 80.0 || p.y == 30.0 || p.y == -5.0),
        "the detour hugs c's keep-out boundary: {:?}",
        shape.points
    );
    assert!(all_on_grid(&shape));
}

#[test]
fn two_lines_detour_around_a_blocker_on_opposite_sides() {
    // Two lines between the same facing pair (a's right, b's left),
    // with the blocker c (50..75 × 0..25) in the gap: the topology
    // keeps both lines on the facing edges (the center-line exits are
    // the facing ones here), so both rectangles extend to height 30
    // (the equal-spacing extension — two lines per facing edge) and
    // the corridor stack spans the gap. Both columns of the stack sit
    // inside c's keep-out, so both lines detour around c — the
    // corridor simulation hands them **opposite** sides (line 1 above,
    // line 2 below — the connection points one spacing apart at y 10
    // and 20): no crossing, each hugging c's clearance, 4 bends each.
    // The extension **stays** (the topology never moves a line off its
    // facing edges — no swap to revert):
    let a = sq(1, 0.0, 0.0, INITIAL_SIDE, INITIAL_SIDE);
    let b = sq(2, 100.0, 0.0, INITIAL_SIDE, INITIAL_SIDE);
    let c = sq(3, 50.0, 0.0, INITIAL_SIDE, INITIAL_SIDE);
    let squares = [a, b, c];
    let l1 = line(1, 1, 2);
    let l2 = line(2, 2, 1);
    let sizes = effective_sizes(&squares, &[l1, l2]);
    assert_eq!(
        sizes,
        vec![egui::vec2(25.0, 30.0), egui::vec2(25.0, 30.0), egui::vec2(25.0, 25.0)]
    );
    let plan = route_all(&squares, &[l1, l2]);
    // the plan carries the extended sizes — the topology keeps both
    // lines on the facing edges, so the extension stays:
    assert_eq!(plan.sizes(), sizes.as_slice());
    let s1 = plan.shape_of(&l1).expect("line 1 routes");
    let s2 = plan.shape_of(&l2).expect("line 2 routes");
    assert!(!s1.dashed && !s2.dashed);
    // line 1 (connection point y = 10 on both facing edges) detours
    // **above** c — along the row y = −5, exactly CLEARANCE above it:
    assert_eq!(
        s1.points,
        vec![
            egui::pos2(25.0, 10.0),
            egui::pos2(45.0, 10.0),
            egui::pos2(45.0, -5.0),
            egui::pos2(80.0, -5.0),
            egui::pos2(80.0, 10.0),
            egui::pos2(100.0, 10.0),
        ]
    );
    // line 2 (y = 20 — the next connection point) detours **below** c:
    assert_eq!(
        s2.points,
        vec![
            egui::pos2(100.0, 20.0),
            egui::pos2(80.0, 20.0),
            egui::pos2(80.0, 30.0),
            egui::pos2(45.0, 30.0),
            egui::pos2(45.0, 20.0),
            egui::pos2(25.0, 20.0),
        ]
    );
    assert_eq!(bends(&s1), 4);
    assert_eq!(bends(&s2), 4);
    assert!(all_on_grid(&s1) && all_on_grid(&s2));
    for p1 in &s1.points {
        for p2 in &s2.points {
            assert!(
                (p1.x - p2.x).abs() > 1e-3 || (p1.y - p2.y).abs() > 1e-3,
                "the two lines share the point {p1:?}"
            );
        }
    }
}

#[test]
fn the_route_uses_the_least_bends_possible_and_sits_on_the_corridor_line() {
    // a (50..75 × 50..75) and b (100..125 × 100..125) offset
    // diagonally: the facing edges are a's right and b's left (the
    // dominant axis x); the straight route is impossible. The least
    // bends are two — and among the two-bend routes the one whose
    // bends sit on the **corridor line** — the lone line's slot in the
    // facing edges' gap, the quantized middle — wins:
    // the gap spans x 75..100, its middle 87.5 snaps to the grid at
    // x = 90, so the route is the Z through the column x = 90 (the
    // single-corner route would also cost two bends — one at the
    // corner, one at the arriving stub — but bend off-center):
    let a = sq(1, 50.0, 50.0, INITIAL_SIDE, INITIAL_SIDE);
    let b = sq(2, 100.0, 100.0, INITIAL_SIDE, INITIAL_SIDE);
    let shape = route_pair(&a, &b);
    assert!(!shape.dashed);
    assert_eq!(
        bends(&shape),
        2,
        "the least-bend route needs exactly two bends, got {:?}",
        shape.points
    );
    // the endpoints are the connection points on the facing edges
    // (a's right, b's left — the middle of each, quantized):
    assert_eq!(shape.points[0], egui::pos2(75.0, 65.0));
    assert_eq!(*shape.points.last().unwrap(), egui::pos2(100.0, 115.0));
    // both bends sit on the corridor line (the column x = 90):
    assert_eq!(shape.points[1], egui::pos2(90.0, 65.0));
    assert_eq!(shape.points[2], egui::pos2(90.0, 115.0));
    assert!(all_on_grid(&shape));
}

#[test]
fn the_corridor_line_z_wins_even_when_the_corner_route_looks_cheaper() {
    // Regression (the document of the reported squares.svg): rect 1
    // (40..65 × 60..85) and rect 2 (105..130 × 65..90) — nearly the
    // same row, facing edges x = 65 / x = 105, so the corridor line is
    // the column x = 85. The corner route that runs along the from
    // connection's row, turns **one step above** the goal's stub row
    // and drops into the stub is geometrically two bends (the turn at
    // (100, 75) and the direction change at (100, 80) where the stub
    // leaves) — but the turn and the arriving stub's bend fell on the
    // *same* step, and merging them into one bend penalty made the
    // route look like a single bend and beat the true two-bend
    // corridor-line Z. The bend count now charges every direction
    // change, so the Z through the corridor line wins:
    let a = sq(1, 40.0, 60.0, INITIAL_SIDE, INITIAL_SIDE);
    let b = sq(2, 105.0, 65.0, INITIAL_SIDE, INITIAL_SIDE);
    let shape = route_pair(&a, &b);
    assert!(!shape.dashed);
    // the connection points (both edges' middle, quantized: offset 15)
    // and the Z through the center column x = 85:
    assert_eq!(
        shape.points,
        vec![
            egui::pos2(65.0, 75.0),
            egui::pos2(85.0, 75.0),
            egui::pos2(85.0, 80.0),
            egui::pos2(105.0, 80.0),
        ]
    );
    assert!(all_on_grid(&shape));
}

#[test]
fn two_routed_lines_never_touch_a_common_grid_crossing() {
    // Line 1: a (0..25 × 0..25) → b (200..225 × 0..25), the straight
    // row route at y = 15. Line 2: c (100..125 × 100..125) → d
    // (100..125 × −100..−75), the straight column route at x = 115 —
    // which would cross line 1 at (115, 15). Line 1 (the lower id)
    // routes first and occupies its crossings; line 2 must detour
    // around the occupied column/row instead of touching it:
    let a = sq(1, 0.0, 0.0, INITIAL_SIDE, INITIAL_SIDE);
    let b = sq(2, 200.0, 0.0, INITIAL_SIDE, INITIAL_SIDE);
    let c = sq(3, 100.0, 100.0, INITIAL_SIDE, INITIAL_SIDE);
    let d = sq(4, 100.0, -100.0, INITIAL_SIDE, INITIAL_SIDE);
    let squares = [a, b, c, d];
    let l1 = line(1, 1, 2);
    let l2 = line(2, 3, 4);
    let plan = route_all(&squares, &[l1, l2]);
    let s1 = plan.shape_of(&l1).expect("line 1 routes");
    let s2 = plan.shape_of(&l2).expect("line 2 routes");
    assert!(!s1.dashed);
    assert!(!s2.dashed, "line 2 detours around line 1, it stays routable");
    // No point of one shape sits on a point of the other (shared
    // crossings are excluded — and with them crossing and overlap):
    for p1 in &s1.points {
        for p2 in &s2.points {
            assert!(
                (p1.x - p2.x).abs() > 1e-3 || (p1.y - p2.y).abs() > 1e-3,
                "the two lines share the point {p1:?}"
            );
        }
    }
    // and no segment of one crosses a segment of the other (the
    // axis-aligned crossing test):
    let crosses = |pa: egui::Pos2, qa: egui::Pos2, pb: egui::Pos2, qb: egui::Pos2| {
        let h = |p: egui::Pos2, q: egui::Pos2| (p.y - q.y).abs() < 1e-3;
        let v = |p: egui::Pos2, q: egui::Pos2| (p.x - q.x).abs() < 1e-3;
        let x_range = |p: egui::Pos2, q: egui::Pos2| (p.x.min(q.x), p.x.max(q.x));
        let y_range = |p: egui::Pos2, q: egui::Pos2| (p.y.min(q.y), p.y.max(q.y));
        if h(pa, qa) && v(pb, qb) {
            let (x0, x1) = x_range(pa, qa);
            let (y0, y1) = y_range(pb, qb);
            return x0 < pb.x && pb.x < x1 && y0 < pa.y && pa.y < y1;
        }
        if v(pa, qa) && h(pb, qb) {
            let (x0, x1) = x_range(pb, qb);
            let (y0, y1) = y_range(pa, qa);
            return x0 < pa.x && pa.x < x1 && y0 < pb.y && pb.y < y1;
        }
        false
    };
    let segs1: Vec<(egui::Pos2, egui::Pos2)> =
        s1.points.windows(2).map(|w| (w[0], w[1])).collect();
    let segs2: Vec<(egui::Pos2, egui::Pos2)> =
        s2.points.windows(2).map(|w| (w[0], w[1])).collect();
    for (pa, qa) in &segs1 {
        for (pb, qb) in &segs2 {
            assert!(
                !crosses(*pa, *qa, *pb, *qb),
                "the two lines cross at ({}, {})",
                pa.x,
                pa.y
            );
        }
    }
    assert!(all_on_grid(s1) && all_on_grid(s2));
}

#[test]
fn a_blocked_stub_falls_back_to_the_dashed_direct_connection() {
    // Two aligned 25×25 rectangles exactly 10 apart (a's right edge at
    // x = 25, b's left edge at x = 35): the single line's stubs (one
    // grid step out of each connection point, y = 15) would both land
    // on the **same** grid crossing (30, 15). Rectangle c (25..35 ×
    // 15..25) — fitted exactly into the gap, touching both facing
    // edges — marks that crossing unroutable with its keep-out. The
    // edge-alternative search would rescue the line through a
    // perpendicular edge — d (45..55 × −10..0) and e (45..55 × 25..35)
    // seal b's top and bottom stubs ((50, −5) and (50, 30)) — so
    // **every** usable edge of b is blocked and no alternative exists:
    // the line falls back to the dashed direct connection between its
    // two connection points (the straight segment here — they share a
    // row), not following the grid.
    let a = sq(1, 0.0, 0.0, INITIAL_SIDE, INITIAL_SIDE);
    let b = sq(2, 35.0, 0.0, INITIAL_SIDE, INITIAL_SIDE);
    let c = sq(3, 25.0, 15.0, 10.0, 10.0);
    let d = sq(4, 45.0, -10.0, 10.0, 10.0);
    let e = sq(5, 45.0, 25.0, 10.0, 10.0);
    let l = line(1, 1, 2);
    let plan = route_all(&[a, b, c, d, e], &[l]);
    let shape = plan.shape_of(&l).expect("a and b exist");
    assert!(shape.dashed);
    assert_eq!(shape.points, vec![egui::pos2(25.0, 15.0), egui::pos2(35.0, 15.0)]);
}

#[test]
fn a_blocked_stub_falls_back_with_the_corridor_line_z_shape() {
    // The diagonal pair of `the_route_uses_the_least_bends_possible_and_sits_on_the_corridor_line`,
    // with a rectangle c (90..100 × 110..120) touching b's left edge
    // and covering b's stub crossing (95, 115) plus its keep-out. The
    // edge-alternative search would rescue the line through a
    // perpendicular edge — d (110..120 × 90..100) and e (110..120 ×
    // 125..135) seal b's top and bottom stubs ((115, 95) and
    // (115, 130)) — so every usable edge of b is blocked and no
    // alternative exists: the route cannot start, and the line falls
    // back — dashed, with both bends on the corridor line (the Z
    // through the column x = 90, the same corridor the solid route's
    // bends sit on):
    let a = sq(1, 50.0, 50.0, INITIAL_SIDE, INITIAL_SIDE);
    let b = sq(2, 100.0, 100.0, INITIAL_SIDE, INITIAL_SIDE);
    let c = sq(3, 90.0, 110.0, 10.0, 10.0);
    let d = sq(4, 110.0, 90.0, 10.0, 10.0);
    let e = sq(5, 110.0, 125.0, 10.0, 10.0);
    let squares = [a, b, c, d, e];
    let l = line(1, 1, 2);
    let plan = route_all(&squares, &[l]);
    let shape = plan.shape_of(&l).expect("a and b exist");
    assert!(shape.dashed);
    assert_eq!(
        shape.points,
        vec![
            egui::pos2(75.0, 65.0),
            egui::pos2(90.0, 65.0),
            egui::pos2(90.0, 115.0),
            egui::pos2(100.0, 115.0)
        ]
    );
}

#[test]
fn two_lines_between_a_pair_bend_on_the_centered_corridor_columns() {
    // The document of the third reported squares.svg: rect 1
    // (35..60 × 40..65, drawn height 30: y 40..70) and rect 2
    // (90..115 × 55..80, drawn y 55..85) — facing edges x = 60 / x = 90
    // (a 30-unit gap), two lines between them (1→2, 2→1). The corridor
    // stack is centered in the gap: the columns 70 and 80 (margins
    // 10/10/10, one connection spacing apart). Which line takes which
    // column is decided by the simulation — the first line's leg must
    // not block the second line's turn, so line 1 (routed first) takes
    // the column near rect 2 (x = 80) and line 2 the near one
    // (x = 70); both land exactly on their corridor lines:
    let a = sq(1, 35.0, 40.0, INITIAL_SIDE, INITIAL_SIDE);
    let b = sq(2, 90.0, 55.0, INITIAL_SIDE, INITIAL_SIDE);
    let squares = [a, b];
    let l1 = line(1, 1, 2);
    let l2 = line(2, 2, 1);
    // Both right/left edges carry two lines → both rectangles extend
    // to height 30 (the equal-spacing extension, 5·(2+1)·2):
    let sizes = effective_sizes(&squares, &[l1, l2]);
    assert_eq!(sizes, vec![egui::vec2(25.0, 30.0), egui::vec2(25.0, 30.0)]);
    let plan = route_all(&squares, &[l1, l2]);
    let s1 = plan.shape_of(&l1).expect("line 1 routes");
    let s2 = plan.shape_of(&l2).expect("line 2 routes");
    assert!(!s1.dashed && !s2.dashed);
    // line 1 bends on the column x = 80, line 2 on x = 70 — centered
    // in the gap (60..90) and exactly one connection spacing apart:
    assert_eq!(
        s1.points,
        vec![
            egui::pos2(60.0, 50.0),
            egui::pos2(80.0, 50.0),
            egui::pos2(80.0, 65.0),
            egui::pos2(90.0, 65.0),
        ]
    );
    assert_eq!(
        s2.points,
        vec![
            egui::pos2(90.0, 75.0),
            egui::pos2(70.0, 75.0),
            egui::pos2(70.0, 60.0),
            egui::pos2(60.0, 60.0),
        ]
    );
    assert_eq!(bends(&s1), 2);
    assert_eq!(bends(&s2), 2);
    assert!(all_on_grid(&s1) && all_on_grid(&s2));
    for p1 in &s1.points {
        for p2 in &s2.points {
            assert!(
                (p1.x - p2.x).abs() > 1e-3 || (p1.y - p2.y).abs() > 1e-3,
                "the two lines share the point {p1:?}"
            );
        }
    }
}

#[test]
fn the_two_lines_between_a_pair_land_on_their_centered_corridor_lines() {
    // Two lines between the same facing-edge pair (a's right, b's
    // left — the gap x 75..100): the corridor lines form the **centered
    // stack** at the connection spacing 10 — 75 + (25−10)/2 = 82.5 →
    // 85 and 95. The simulation picks the assignment where both lines
    // land on their corridor line (the reversed stack: the first line
    // takes the column nearest b, the second the one nearest a — the
    // first line's leg would otherwise block the second line's turn):
    let a = sq(1, 50.0, 50.0, INITIAL_SIDE, INITIAL_SIDE);
    let b = sq(2, 100.0, 100.0, INITIAL_SIDE, INITIAL_SIDE);
    let squares = [a, b];
    let l1 = line(1, 1, 2);
    let l2 = line(2, 1, 2);
    let plan = route_all(&squares, &[l1, l2]);
    let s1 = plan.shape_of(&l1).expect("line 1 routes");
    let s2 = plan.shape_of(&l2).expect("line 2 routes");
    assert!(!s1.dashed);
    assert!(!s2.dashed);
    // line 1 bends on the column x = 95, line 2 on the column x = 85 —
    // both exactly on their corridor lines, 10 apart:
    assert_eq!(s1.points[1], egui::pos2(95.0, 60.0));
    assert_eq!(s1.points[2], egui::pos2(95.0, 110.0));
    assert_eq!(s2.points[1], egui::pos2(85.0, 70.0));
    assert_eq!(s2.points[2], egui::pos2(85.0, 120.0));
    // both lines keep their least bends (2):
    assert_eq!(bends(&s1), 2);
    assert_eq!(bends(&s2), 2);
    // and the two lines share no crossing:
    for p1 in &s1.points {
        for p2 in &s2.points {
            assert!(
                (p1.x - p2.x).abs() > 1e-3 || (p1.y - p2.y).abs() > 1e-3,
                "the two lines share the point {p1:?}"
            );
        }
    }
    assert!(all_on_grid(&s1) && all_on_grid(&s2));
}

#[test]
fn an_off_grid_rectangle_falls_back() {
    // A rectangle whose min corner is not on the grid (it cannot be
    // placed by the Add tool, but a loaded file could carry one): its
    // connection points are off the grid, the stubs have no crossing
    // to start at → the dashed direct connection:
    let a = Rectangle {
        id: 1,
        center: egui::pos2(62.5, 62.5),
        size: egui::vec2(25.0, 25.0),
        route_size: egui::vec2(25.0, 25.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    };
    let b = Rectangle {
        id: 2,
        center: egui::pos2(62.5, 12.0), // off-grid min corner
        size: egui::vec2(25.0, 25.0),
        route_size: egui::vec2(25.0, 25.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    };
    let shape = route_pair(&a, &b);
    assert!(shape.dashed);
    assert!(shape.points.len() >= 2);
}

#[test]
fn lines_without_a_shape_are_skipped() {
    // A self-loop and a line to a missing rectangle get no shape:
    let a = sq(1, 0.0, 0.0, INITIAL_SIDE, INITIAL_SIDE);
    let loop_ = line(1, 1, 1);
    let dangling = line(2, 1, 99);
    let plan = route_all(&[a], &[loop_, dangling]);
    assert!(plan.shape_of(&loop_).is_none());
    assert!(plan.shape_of(&dangling).is_none());
}

#[test]
fn several_lines_on_an_edge_are_equally_spaced_including_to_the_edges() {
    // Three lines routed vertically between the facing edges (a's
    // bottom, b's top — b below a): the spacing must be equal
    // everywhere — between the lines *and* between the lines and the
    // edge ends. On the 5-grid that needs the edge to be a multiple of
    // 5·(3+1) = 20 that fits the 25-unit edge → 40, so the connection
    // points sit at offsets 10, 20, 30 — every gap exactly 10:
    let a = sq(1, 0.0, 0.0, INITIAL_SIDE, INITIAL_SIDE);
    let b = sq(2, 0.0, 50.0, INITIAL_SIDE, INITIAL_SIDE);
    let squares = [a, b];
    let lines: Vec<Line> = (1..=3).map(|id| line(id, 1, 2)).collect();
    // Both edges carry the three lines → both rectangles extend
    // (width 25 → 40, right/down from the base min corner):
    let sizes = effective_sizes(&squares, &lines);
    assert_eq!(sizes, vec![egui::vec2(40.0, 25.0), egui::vec2(40.0, 25.0)]);
    let plan = route_all(&squares, &lines);
    // The three lines are the straight verticals at x = 10, 20, 30 —
    // equal spacing (10) between them and equal spacing (10) to the
    // edge ends (x = 0 and x = 40):
    for (i, l) in lines.iter().enumerate() {
        let shape = plan.shape_of(l).expect("all three lines route");
        let x = 10.0 * (i as f32 + 1.0);
        assert!(!shape.dashed);
        assert_eq!(
            shape.points,
            vec![egui::pos2(x, 25.0), egui::pos2(x, 50.0)],
            "line {i} is the straight vertical at x = {x}"
        );
    }
    // The spacing reverts with the line count: down to one line, the
    // edge shrinks back to the user-selected size:
    let sizes = effective_sizes(&squares, &lines[..1]);
    assert_eq!(sizes, vec![egui::vec2(25.0, 25.0), egui::vec2(25.0, 25.0)]);
}

#[test]
fn effective_sizes_extend_only_the_overflowing_edges() {
    // a 25×25 square with 5 lines on its **right** edge (a vertical
    // edge — 4 connection points at 25): the extension grows the
    // height (right/down from the base min corner) to 5·(5+1) = 30;
    // the width stays. Four lines fit without an extension. (The
    // partners must be part of the slice — the edge assignment needs
    // both endpoints of every line.)
    let a = sq(1, 0.0, 0.0, 25.0, 25.0);
    let partners: Vec<Rectangle> = (2..=6)
        .map(|id| sq(id, 100.0, -30.0 + 20.0 * (id as f32 - 2.0), 25.0, 25.0))
        .collect();
    let lines: Vec<Line> = partners
        .iter()
        .enumerate()
        .map(|(i, p)| line(i as u32 + 1, 1, p.id))
        .collect();
    let all: Vec<Rectangle> = std::iter::once(a).chain(partners.iter().cloned()).collect();
    // Four lines — no extension:
    let sizes = effective_sizes(&all, &lines[..4]);
    assert_eq!(sizes[0], egui::vec2(25.0, 25.0));
    // Five — the height extends (the right edge overflows):
    let sizes = effective_sizes(&all, &lines);
    assert_eq!(sizes[0], egui::vec2(25.0, 30.0));
    // …and the partner rectangles (each alone on their edges) are
    // untouched:
    for s in &sizes[1..] {
        assert_eq!(*s, egui::vec2(25.0, 25.0));
    }
}



#[test]
fn two_lines_between_a_pair_keep_their_connection_spacing_between_their_bend_legs() {
    // The document of the first reported squares.svg: rect 1
    // (35..60 × 55..80) and rect 2 (15..40 × 105..130) offset
    // diagonally, with **two** lines between them (1→2 and 2→1). The
    // lines must stay the **same distance apart along their whole
    // paths**: 10 in their stub sections (the connection spacing on
    // the 30-unit edges), so their bend legs are 10 apart too — the
    // first line bends on the gap's first equal slot (80 + 25/3 ≈ 88.3
    // → 90), the second one connection spacing further (y = 100):
    let a = sq(1, 35.0, 55.0, INITIAL_SIDE, INITIAL_SIDE);
    let b = sq(2, 15.0, 105.0, INITIAL_SIDE, INITIAL_SIDE);
    let squares = [a, b];
    let l1 = line(1, 1, 2);
    let l2 = line(2, 2, 1);
    // Both edges carry two lines → both rectangles extend to width 30
    // (the equal-spacing extension, 5·(2+1)·2):
    let sizes = effective_sizes(&squares, &[l1, l2]);
    assert_eq!(sizes, vec![egui::vec2(30.0, 25.0), egui::vec2(30.0, 25.0)]);
    let plan = route_all(&squares, &[l1, l2]);
    let s1 = plan.shape_of(&l1).expect("line 1 routes");
    let s2 = plan.shape_of(&l2).expect("line 2 routes");
    assert!(!s1.dashed && !s2.dashed);
    // line 1 bends on its corridor line (the row y = 90 — the gap's
    // first equal slot, quantized):
    assert_eq!(
        s1.points,
        vec![
            egui::pos2(45.0, 80.0),
            egui::pos2(45.0, 90.0),
            egui::pos2(25.0, 90.0),
            egui::pos2(25.0, 105.0),
        ]
    );
    // line 2 bends one connection spacing further (the row y = 100):
    // the distance between the lines is 10 between their legs alike:
    assert_eq!(
        s2.points,
        vec![
            egui::pos2(35.0, 105.0),
            egui::pos2(35.0, 100.0),
            egui::pos2(55.0, 100.0),
            egui::pos2(55.0, 80.0),
        ]
    );
    assert!(all_on_grid(&s1) && all_on_grid(&s2));
    // and the two lines share no crossing:
    for p1 in &s1.points {
        for p2 in &s2.points {
            assert!(
                (p1.x - p2.x).abs() > 1e-3 || (p1.y - p2.y).abs() > 1e-3,
                "the two lines share the point {p1:?}"
            );
        }
    }
}

#[test]
fn the_lines_keep_their_spacing_over_a_long_corridor() {
    // The document of the second reported squares.svg: rect 1
    // (35..60 × 55..80) and rect 2 (5..30 × 195..220) far apart —
    // a 115-unit gap — with two lines between them (1→2, 2→1). The
    // lines keep their connection spacing (10, the 30-unit edges) over
    // the whole corridor, and the centered stack puts their legs at
    // the center of the facing edges: rows 135/145 (not the 35-apart
    // legs the equal-thirds snap used to leave):
    let a = sq(1, 35.0, 55.0, INITIAL_SIDE, INITIAL_SIDE);
    let b = sq(2, 5.0, 195.0, INITIAL_SIDE, INITIAL_SIDE);
    let squares = [a, b];
    let l1 = line(1, 1, 2);
    let l2 = line(2, 2, 1);
    let plan = route_all(&squares, &[l1, l2]);
    let s1 = plan.shape_of(&l1).expect("line 1 routes");
    let s2 = plan.shape_of(&l2).expect("line 2 routes");
    assert!(!s1.dashed && !s2.dashed);
    // the centered stack of the 115-unit gap: 80 + (115−10)/2 = 132.5
    // → 135 and 145 — the legs sit at the center of the facing edges,
    // one connection spacing apart:
    assert_eq!(
        s1.points,
        vec![
            egui::pos2(45.0, 80.0),
            egui::pos2(45.0, 135.0),
            egui::pos2(15.0, 135.0),
            egui::pos2(15.0, 195.0),
        ]
    );
    assert_eq!(
        s2.points,
        vec![
            egui::pos2(25.0, 195.0),
            egui::pos2(25.0, 145.0),
            egui::pos2(55.0, 145.0),
            egui::pos2(55.0, 80.0),
        ]
    );
    // the legs are exactly one connection spacing apart:
    assert_eq!((s1.points[1].y - s2.points[1].y).abs(), 10.0);
    assert!(all_on_grid(&s1) && all_on_grid(&s2));
}

#[test]
fn the_worst_line_is_moved_to_a_slot_that_routes_it_with_fewer_bends() {
    // The document of the reported squares.svg: rect 1 (15..40 ×
    // 100..125), rect 2 (105..125 × 35..60), the orange rect 3
    // (15..45 × -5..20) and rect 4 (180..205 × 40..65). Rect 3's
    // right edge carries three lines (3→2, 2→3, 3→4); in the baseline
    // order (by the other endpoint's position) the 3→4 line lands on
    // the *bottom* slot, behind the legs of the two lines above it —
    // walled in, it detours around the whole orange rectangle with 6
    // bends. The connection-point order search moves it to the top
    // slot, where it routes straight over the top with 2 bends:
    let squares = [
        sq(1, 15.0, 100.0, INITIAL_SIDE, INITIAL_SIDE),
        sq(2, 105.0, 35.0, 20.0, INITIAL_SIDE),
        sq(3, 15.0, -5.0, 30.0, INITIAL_SIDE),
        sq(4, 180.0, 40.0, INITIAL_SIDE, INITIAL_SIDE),
    ];
    let lines = [
        line(1, 1, 2),
        line(2, 2, 1),
        line(3, 3, 2),
        line(4, 2, 3),
        line(5, 1, 2),
        line(6, 1, 2),
        line(7, 3, 4),
    ];
    let plan = route_all(&squares, &lines);
    let blue = plan.shape_of(&lines[6]).expect("the 3→4 line routes");
    assert!(!blue.dashed);
    // 2 bends — straight over the top, down, into rect 4 (not the
    // 6-bend detour around the orange rectangle). The bends sit at
    // x = 130 — the closest feasible column to the line's corridor
    // (the lone line's centered column x = 115): rect 2's keep-out
    // blocks the columns 105–125 across the riser's span and column
    // 100 is occupied by the (1,2) group's legs, so 130 is the
    // nearest free column on either side:
    assert_eq!(bends(blue), 2);
    assert_eq!(
        blue.points,
        vec![
            egui::pos2(45.0, 5.0),
            egui::pos2(130.0, 5.0),
            egui::pos2(130.0, 55.0),
            egui::pos2(180.0, 55.0),
        ]
    );
    // every line routes solid on the grid with its least bends (line
    // 1's endpoints derive aligned — a single-bend L-route; the rest
    // with 2):
    for l in &lines {
        let s = plan.shape_of(l).expect("every line routes");
        assert!(!s.dashed, "line {} stays solid", l.id);
        // Line 1's endpoints derive aligned (an L-route with a single
        // bend), the rest with 2 — the least the grid allows each:
        assert!(bends(s) <= 2, "line {} routes with at most 2 bends", l.id);
        assert!(all_on_grid(s));
    }
    // no two lines share a crossing:
    let shapes: Vec<&LineShape> = lines.iter().filter_map(|l| plan.shape_of(l)).collect();
    for a in 0..shapes.len() {
        for b in (a + 1)..shapes.len() {
            for p1 in &shapes[a].points {
                for p2 in &shapes[b].points {
                    assert!(
                        (p1.x - p2.x).abs() > 1e-3 || (p1.y - p2.y).abs() > 1e-3,
                        "lines {} and {} share the point {p1:?}",
                        lines[a].id,
                        lines[b].id
                    );
                }
            }
        }
    }
}

#[test]
fn the_reported_squares_svg_layout_routes_every_line_with_its_least_bends() {
    // The layout of the squares.svg the user reported: rect 2 moved
    // further right and rect 4 next to rect 3. A full joint brute
    // force over all 24×720×6 slot orderings proves the least-bend
    // plan is **14** — every line at its minimal 2 bends — at the
    // total length 1040, and the router reaches exactly that plan:
    // the corridor simulation picks the stack direction where every
    // (1,2) line lands on its corridor line, and the distance-
    // weighted corridor preference packs the risers around the stack
    // at the uniform connection spacing (the stack direction that
    // keeps the whole bundle tight — no riser hugging the far
    // rectangle). The baseline slot order already routes it, so the
    // slot-order search has nothing to do here.
    let squares = [
        sq(1, 15.0, 100.0, 25.0, 25.0),
        sq(2, 160.0, 35.0, 20.0, 25.0),
        sq(3, 15.0, -5.0, 30.0, 25.0),
        sq(4, 70.0, 30.0, 25.0, 25.0),
    ];
    let lines = [
        line(1, 1, 2),
        line(2, 2, 1),
        line(3, 3, 2),
        line(4, 2, 3),
        line(5, 1, 2),
        line(6, 1, 2),
        line(7, 3, 4),
    ];
    let plan = route_all(&squares, &lines);
    // Every line routes solid with its least bends (2) — total 14 at
    // the total length 1040, the brute-force optimum (no line dashed,
    // none detouring):
    let mut total = 0;
    let mut length = 0.0;
    for l in &lines {
        let s = plan.shape_of(l).expect("every line routes");
        assert!(!s.dashed, "line {} stays solid", l.id);
        assert_eq!(bends(s), 2, "line {} keeps its least bends", l.id);
        assert!(all_on_grid(s), "line {} stays on the grid", l.id);
        total += bends(s);
        for w in s.points.windows(2) {
            length += (w[1].x - w[0].x).abs() + (w[1].y - w[0].y).abs();
        }
    }
    assert_eq!(total, 14, "the plan is the brute-force optimum");
    assert!((length - 1040.0).abs() < 1e-3, "the plan is the optimum's length");
    // The line the report singled out for the tight bundle: line 6
    // keeps its baseline slot and routes straight through, its riser
    // one connection spacing (5) beside line 5's:
    let l6 = plan.shape_of(&lines[5]).expect("line 6 routes");
    assert_eq!(
        l6.points,
        vec![
            egui::pos2(40.0, 120.0),
            egui::pos2(120.0, 120.0),
            egui::pos2(120.0, 65.0),
            egui::pos2(160.0, 65.0),
        ],
        "line 6 routes straight through, riser hugging the stack"
    );
    let l7 = plan.shape_of(&lines[6]).expect("line 7 routes");
    assert_eq!(
        l7.points,
        vec![
            egui::pos2(45.0, 25.0),
            egui::pos2(65.0, 25.0),
            egui::pos2(65.0, 45.0),
            egui::pos2(70.0, 45.0),
        ],
        "line 7 no longer detours around rect 3"
    );
    // no two lines share a point (the router's no-touch invariant):
    let shapes: Vec<&LineShape> = lines.iter().filter_map(|l| plan.shape_of(l)).collect();
    for a in 0..shapes.len() {
        for b in (a + 1)..shapes.len() {
            for p1 in &shapes[a].points {
                for p2 in &shapes[b].points {
                    assert!(
                        (p1.x - p2.x).abs() > 1e-3 || (p1.y - p2.y).abs() > 1e-3,
                        "lines {} and {} share the point {p1:?}",
                        lines[a].id,
                        lines[b].id
                    );
                }
            }
        }
    }
}

#[test]
fn the_reported_squares_svg_routes_every_line_solid() {
    // The reported squares.svg: rect 1 (30..55 × 70..95), rect 2
    // (70..95 × 25..50), rect 3 (55..80 × 130..155), two lines between
    // each pair (1→2 ×2, 3→1 ×2, 3→2 ×2). Regression: rect 2's bottom
    // edge carries four connection points (both the 1→2 and the 3→2
    // bundle land there). Their order must be the **boundary order of
    // the center lines** — the 1→2 lines exit the bottom edge at
    // x ≈ 71.4 (left), the 3→2 lines at x ≈ 80.7 (right) — so the 1→2
    // bundle takes the left slots (75, 80) and the 3→2 bundle the right
    // ones (85, 90). The raw angular order reversed this (the bottom
    // edge flips the angular order — y grows down), which put the 1→2
    // corridor row (y = 55, the centered stack) straight through the
    // 3→2 lines' stub crossings and dashed both of them. With the
    // boundary order every line routes solid on the grid:
    let squares = [
        sq(1, 30.0, 70.0, INITIAL_SIDE, INITIAL_SIDE),
        sq(2, 70.0, 25.0, INITIAL_SIDE, INITIAL_SIDE),
        sq(3, 55.0, 130.0, INITIAL_SIDE, INITIAL_SIDE),
    ];
    let lines = [
        line(1, 1, 2),
        line(2, 1, 2),
        line(3, 3, 1),
        line(4, 3, 1),
        line(5, 3, 2),
        line(6, 3, 2),
    ];
    let plan = route_all(&squares, &lines);
    for l in &lines {
        let s = plan.shape_of(l).expect("shape");
        assert!(!s.dashed, "line {} routes solid", l.id);
        assert_eq!(bends(s), 2, "line {}: least bends", l.id);
        assert!(all_on_grid(s), "line {} on the grid", l.id);
    }
    // The 3→2 bundle lands on rect 2's bottom edge **right** of the
    // 1→2 bundle (the boundary order — where the center lines exit):
    let s1 = plan.shape_of(&lines[0]).expect("line 1");
    let s5 = plan.shape_of(&lines[4]).expect("line 5");
    assert!(
        s1.points.last().unwrap().x < s5.points.last().unwrap().x,
        "the 1→2 bundle exits rect 2's bottom edge left of the 3→2 bundle"
    );
    // The exact routes (the previously-dashed 3→2 lines now ride the
    // grid as corridor Zs, the band stack's columns 80/85 — the pair's
    // tracks may swap between the two lines, the id tie-break):
    assert_eq!(
        s5.points,
        vec![
            egui::pos2(70.0, 130.0),
            egui::pos2(70.0, 85.0),
            egui::pos2(85.0, 85.0),
            egui::pos2(85.0, 50.0),
        ]
    );
    // no two lines share a point (the router's no-touch invariant):
    let shapes: Vec<&LineShape> = lines.iter().filter_map(|l| plan.shape_of(l)).collect();
    for a in 0..shapes.len() {
        for b in (a + 1)..shapes.len() {
            for p1 in &shapes[a].points {
                for p2 in &shapes[b].points {
                    assert!(
                        (p1.x - p2.x).abs() > 1e-3 || (p1.y - p2.y).abs() > 1e-3,
                        "lines {} and {} share the point {p1:?}",
                        lines[a].id,
                        lines[b].id
                    );
                }
            }
        }
    }
}

#[test]
fn the_reported_squares_svg_v2_routes_every_line_solid() {
    // The reported squares.svg (the v0.3.2 document): rect 1 (-5..20 ×
    // 70..95), rect 2 (120..145 × 70..95), rect 3 (55..80 × 75..105)
    // between them on the same row, and the three bidirectional pairs
    // (1↔2, 3↔2, 3↔1). The topology is planar (the triangle embeds —
    // zero topological dashes) and an **all-solid grid plan exists**:
    // the 1↔2 detour pair rides two parallel routes over rect 3 — the
    // 2→1 line on the keep-out boundary row 5 above it (y = 70), the
    // 1→2 line one row beyond that (y = 65). The slot-direction
    // search finds it: the base order's ascending 1↔2 gap routes the
    // 1→2 line first, whose over-the-top route plus the 3↔2 line's
    // run island the 2→1 line's stub between them — flipping the
    // gap's run (the 2→1 line first) leaves it the boundary row:
    let squares = [
        sq(1, -5.0, 70.0, INITIAL_SIDE, INITIAL_SIDE),
        sq(2, 120.0, 70.0, INITIAL_SIDE, INITIAL_SIDE),
        sq(3, 55.0, 75.0, INITIAL_SIDE, INITIAL_SIDE),
    ];
    let lines = [
        line(1, 1, 2),
        line(2, 2, 1),
        line(3, 3, 2),
        line(4, 2, 3),
        line(5, 3, 1),
        line(6, 1, 3),
    ];
    let plan = route_all(&squares, &lines);
    let solid_points: [(u32, Vec<egui::Pos2>); 6] = [
        (
            1,
            vec![
                egui::pos2(20.0, 75.0),
                egui::pos2(45.0, 75.0),
                egui::pos2(45.0, 65.0),
                egui::pos2(90.0, 65.0),
                egui::pos2(90.0, 75.0),
                egui::pos2(120.0, 75.0),
            ],
        ), // over the top of rect 3, one row beyond the 2→1 line
        (
            2,
            vec![
                egui::pos2(120.0, 80.0),
                egui::pos2(85.0, 80.0),
                egui::pos2(85.0, 70.0),
                egui::pos2(50.0, 70.0),
                egui::pos2(50.0, 80.0),
                egui::pos2(20.0, 80.0),
            ],
        ), // the keep-out boundary row 5 above rect 3
        (
            3,
            vec![egui::pos2(80.0, 85.0), egui::pos2(120.0, 85.0)],
        ), // straight
        (
            4,
            vec![
                egui::pos2(120.0, 90.0),
                egui::pos2(85.0, 90.0),
                egui::pos2(85.0, 95.0),
                egui::pos2(80.0, 95.0),
            ],
        ),
        (
            5,
            vec![egui::pos2(55.0, 85.0), egui::pos2(20.0, 85.0)],
        ), // straight
        (
            6,
            vec![
                egui::pos2(20.0, 90.0),
                egui::pos2(50.0, 90.0),
                egui::pos2(50.0, 95.0),
                egui::pos2(55.0, 95.0),
            ],
        ),
    ];
    for (id, points) in solid_points {
        let l = lines.iter().find(|l| l.id == id).expect("line");
        let s = plan.shape_of(l).expect("shape");
        assert!(!s.dashed, "line {} routes solid", id);
        assert!(all_on_grid(s), "line {} on the grid", id);
        assert_eq!(s.points, points, "line {}", id);
    }
    // no two lines share a point:
    let shapes: Vec<&LineShape> = lines.iter().filter_map(|l| plan.shape_of(l)).collect();
    for a in 0..shapes.len() {
        for b in (a + 1)..shapes.len() {
            for p1 in &shapes[a].points {
                for p2 in &shapes[b].points {
                    assert!(
                        (p1.x - p2.x).abs() > 1e-3 || (p1.y - p2.y).abs() > 1e-3,
                        "lines {} and {} share the point {p1:?}",
                        lines[a].id,
                        lines[b].id
                    );
                }
            }
        }
    }
}

#[test]
fn the_squares_svg_v2_plan_is_order_independent() {
    // The same document under permuted line ids: the routing order
    // (who gets the grid first) and the slot-direction search are
    // functions of the geometry alone, so the outcome is invariant:
    // **every line solid** under every permutation — the slot order's
    // own id tie-break for the collinear 1↔2 center lines (the two
    // lines' center lines are *identical*, [`crate::topology`]) may
    // swap which line takes which slot, but the search evaluates both
    // within-gap directions either way and finds the all-solid plan:
    let squares = [
        sq(1, -5.0, 70.0, INITIAL_SIDE, INITIAL_SIDE),
        sq(2, 120.0, 70.0, INITIAL_SIDE, INITIAL_SIDE),
        sq(3, 55.0, 75.0, INITIAL_SIDE, INITIAL_SIDE),
    ];
    let perms: [[u32; 6]; 4] = [
        [1, 2, 3, 4, 5, 6], // identity
        [6, 5, 4, 3, 2, 1], // reversed
        [3, 1, 6, 2, 5, 4], // scrambled
        [4, 6, 2, 5, 1, 3], // scrambled again
    ];
    for perm in perms {
        let lines = [
            line(perm[0], 1, 2),
            line(perm[1], 2, 1),
            line(perm[2], 3, 2),
            line(perm[3], 2, 3),
            line(perm[4], 3, 1),
            line(perm[5], 1, 3),
        ];
        let plan = route_all(&squares, &lines);
        for l in &lines {
            let s = plan.shape_of(l).expect("shape");
            assert!(!s.dashed, "ids {:?}: line {} routes solid", perm, l.id);
            assert!(all_on_grid(s), "ids {:?}: line {} on the grid", perm, l.id);
        }
    }
}

#[test]
fn the_reported_squares_svg_v3_routes_every_line_solid() {
    // The reported squares.svg (the v0.3.3 document): rect 1 (10..35 ×
    // 70..95), rect 2 (60..85 × 80..105), rect 3 (110..135 × 65..90)
    // — the zig-zag row with rect 2 sitting below the 3↔1 center
    // lines — and the three bidirectional pairs (2↔3, 3↔1, 1↔2). The
    // all-solid plan: the 3↔1 pair runs over rect 2's keep-out and
    // drops into the pocket between the two keep-outs (rect 1's
    // boundary column x = 40, rect 2's x = 55). The slot-direction
    // search flips the 3↔1 gap: in the base order the upper line's
    // run along the keep-out boundary row (y = 75) plus the 1↔2
    // pair's runs wall the lower line's stub pocket in:
    let squares = [
        sq(1, 10.0, 70.0, INITIAL_SIDE, INITIAL_SIDE),
        sq(2, 60.0, 80.0, INITIAL_SIDE, INITIAL_SIDE),
        sq(3, 110.0, 65.0, INITIAL_SIDE, INITIAL_SIDE),
    ];
    let lines = [
        line(1, 2, 3),
        line(2, 3, 1),
        line(3, 1, 2),
        line(4, 2, 3),
        line(5, 3, 1),
        line(6, 1, 2),
    ];
    let plan = route_all(&squares, &lines);
    let solid_points: [(u32, Vec<egui::Pos2>); 6] = [
        (
            1,
            vec![
                egui::pos2(85.0, 90.0),
                egui::pos2(95.0, 90.0),
                egui::pos2(95.0, 80.0),
                egui::pos2(110.0, 80.0),
            ],
        ),
        (
            2,
            vec![
                egui::pos2(110.0, 70.0),
                egui::pos2(50.0, 70.0),
                egui::pos2(50.0, 75.0),
                egui::pos2(35.0, 75.0),
            ],
        ), // drops into the pocket at x = 50
        (
            3,
            vec![
                egui::pos2(35.0, 85.0),
                egui::pos2(55.0, 85.0),
                egui::pos2(55.0, 90.0),
                egui::pos2(60.0, 90.0),
            ],
        ),
        (
            4,
            vec![
                egui::pos2(85.0, 100.0),
                egui::pos2(105.0, 100.0),
                egui::pos2(105.0, 85.0),
                egui::pos2(110.0, 85.0),
            ],
        ),
        (
            5,
            vec![
                egui::pos2(110.0, 75.0),
                egui::pos2(55.0, 75.0),
                egui::pos2(55.0, 80.0),
                egui::pos2(35.0, 80.0),
            ],
        ), // over rect 2's boundary row, drops at x = 55
        (
            6,
            vec![
                egui::pos2(35.0, 90.0),
                egui::pos2(45.0, 90.0),
                egui::pos2(45.0, 100.0),
                egui::pos2(60.0, 100.0),
            ],
        ),
    ];
    for (id, points) in solid_points {
        let l = lines.iter().find(|l| l.id == id).expect("line");
        let s = plan.shape_of(l).expect("shape");
        assert!(!s.dashed, "line {} routes solid", id);
        assert!(all_on_grid(s), "line {} on the grid", id);
        assert_eq!(s.points, points, "line {}", id);
    }
    // no two lines share a point:
    let shapes: Vec<&LineShape> = lines.iter().filter_map(|l| plan.shape_of(l)).collect();
    for a in 0..shapes.len() {
        for b in (a + 1)..shapes.len() {
            for p1 in &shapes[a].points {
                for p2 in &shapes[b].points {
                    assert!(
                        (p1.x - p2.x).abs() > 1e-3 || (p1.y - p2.y).abs() > 1e-3,
                        "lines {} and {} share the point {p1:?}",
                        lines[a].id,
                        lines[b].id
                    );
                }
            }
        }
    }
}
#[test]
fn the_reported_squares_svg_v5_routes_every_line_solid() {
    // The reported squares.svg (the v0.3.3 document, the three rects
    // back on the row: rect 1 (10..35 × 60..85), rect 2 (65..90 ×
    // 60..85 — extended to height 30 for its two-per-edge lines),
    // rect 3 (115..140 × 70..95)) and the three bidirectional pairs.
    // The all-solid plan needs the **stub guard** (`stub_guard`): an
    // all-solid plan exists (every line on its free bend count), but
    // the 1↔2 line's riser tie-breaks onto its corridor column
    // x = 45 — which runs straight through the 3↔1 upper line's
    // approach cell (45,75) and the 3↔1 lower line's stub mouth
    // (45,80) — and the 3↔1 upper line's descent tie-breaks onto
    // x = 40, stepping onto the 3↔1 lower line's stub crossing
    // (40,80). The guard (above the corridor preference, below a
    // bend) pushes the riser to x = 50, the descent follows to
    // x = 45 (its corridor column is closer there), and the lower
    // 3→1 line runs underneath at x = 40:
    let squares = [
        sq(1, 10.0, 60.0, INITIAL_SIDE, INITIAL_SIDE),
        sq(2, 65.0, 60.0, INITIAL_SIDE, INITIAL_SIDE),
        sq(3, 115.0, 70.0, INITIAL_SIDE, INITIAL_SIDE),
    ];
    let lines = [
        line(1, 1, 2),
        line(2, 2, 3),
        line(3, 3, 1),
        line(4, 1, 2),
        line(5, 2, 3),
        line(6, 3, 1),
    ];
    let plan = route_all(&squares, &lines);
    let solid_points: [(u32, Vec<egui::Pos2>); 6] = [
        (
            1,
            vec![
                egui::pos2(35.0, 65.0),
                egui::pos2(60.0, 65.0),
                egui::pos2(60.0, 70.0),
                egui::pos2(65.0, 70.0),
            ],
        ),
        (
            2,
            vec![
                egui::pos2(90.0, 70.0),
                egui::pos2(110.0, 70.0),
                egui::pos2(110.0, 75.0),
                egui::pos2(115.0, 75.0),
            ],
        ),
        // under rect 2, drops into the pocket at x = 45:
        (
            3,
            vec![
                egui::pos2(115.0, 85.0),
                egui::pos2(95.0, 85.0),
                egui::pos2(95.0, 95.0),
                egui::pos2(45.0, 95.0),
                egui::pos2(45.0, 75.0),
                egui::pos2(35.0, 75.0),
            ],
        ),
        // the riser moved off the corridor column (the stub guard):
        (
            4,
            vec![
                egui::pos2(35.0, 70.0),
                egui::pos2(50.0, 70.0),
                egui::pos2(50.0, 80.0),
                egui::pos2(65.0, 80.0),
            ],
        ),
        (5, vec![egui::pos2(90.0, 80.0), egui::pos2(115.0, 80.0)]), // straight
        // underneath everything, drops at x = 40:
        (
            6,
            vec![
                egui::pos2(115.0, 90.0),
                egui::pos2(100.0, 90.0),
                egui::pos2(100.0, 100.0),
                egui::pos2(40.0, 100.0),
                egui::pos2(40.0, 80.0),
                egui::pos2(35.0, 80.0),
            ],
        ),
    ];
    for (id, points) in solid_points {
        let l = lines.iter().find(|l| l.id == id).expect("line");
        let s = plan.shape_of(l).expect("shape");
        assert!(!s.dashed, "line {} routes solid", id);
        assert!(all_on_grid(s), "line {} on the grid", id);
        assert_eq!(s.points, points, "line {}", id);
    }
    // no two lines share a point:
    let shapes: Vec<&LineShape> = lines.iter().filter_map(|l| plan.shape_of(l)).collect();
    for a in 0..shapes.len() {
        for b in (a + 1)..shapes.len() {
            for p1 in &shapes[a].points {
                for p2 in &shapes[b].points {
                    assert!(
                        (p1.x - p2.x).abs() > 1e-3 || (p1.y - p2.y).abs() > 1e-3,
                        "lines {} and {} share the point {p1:?}",
                        lines[a].id,
                        lines[b].id
                    );
                }
            }
        }
    }
}


#[test]
fn the_checked_in_squares_svg_row_baseline() {
    // The **baseline** of the checked-in squares.svg (step 0.1 of the
    // virtual-line routing plan — see
    // doc/PLAN_VIRTUAL_LINE_ROUTING.md): the three equal rects back on
    // one row — rect 2 (10..35 × 75..100), rect 1 (85..110 × 75..100),
    // rect 3 (155..180 × 75..100) — with the three bidirectional pairs
    // (1↔2, 2↔3, 1↔3). The pin was set by the pre-virtual-line
    // pipeline (3 of the 6 lines dashed — the 2→3 upper, both 1↔3
    // lines); the **virtual-line clamp planning** (the current
    // routing) is equal-or-better and the pin records it: the 2→3 line
    // routes solid over the top (row 70) instead of dashed through
    // rect 1's band, the 1↔2 upper line routes straight (the fan puts
    // its slots in the topology's order), and the 1↔3 pair stays
    // dashed (2 of the 6 lines). This test is updated only when the
    // plan improves further.
    let squares = [
        sq(1, 85.0, 75.0, INITIAL_SIDE, INITIAL_SIDE),
        sq(2, 10.0, 75.0, INITIAL_SIDE, INITIAL_SIDE),
        sq(3, 155.0, 75.0, INITIAL_SIDE, INITIAL_SIDE),
    ];
    let lines = [
        line(1, 1, 2),
        line(2, 2, 3),
        line(3, 3, 1),
        line(4, 1, 2),
        line(5, 2, 3),
        line(6, 1, 3),
    ];
    let plan = route_all(&squares, &lines);
    // rect 1 carries four per-edge lines → extends to height 30:
    assert_eq!(plan.sizes(), &[egui::vec2(25.0, 30.0), egui::vec2(25.0, 25.0), egui::vec2(25.0, 25.0)]);
    let pinned: [(u32, bool, Vec<egui::Pos2>); 6] = [
        (1, false, vec![egui::pos2(85.0, 85.0), egui::pos2(35.0, 85.0)]),
        (
            2,
            false,
            vec![
                egui::pos2(35.0, 80.0),
                egui::pos2(80.0, 80.0),
                egui::pos2(80.0, 70.0),
                egui::pos2(115.0, 70.0),
                egui::pos2(115.0, 80.0),
                egui::pos2(155.0, 80.0),
            ],
        ),
        (3, true, vec![egui::pos2(155.0, 85.0), egui::pos2(110.0, 85.0)]),
        (
            4,
            false,
            vec![
                egui::pos2(85.0, 95.0),
                egui::pos2(50.0, 95.0),
                egui::pos2(50.0, 90.0),
                egui::pos2(35.0, 90.0),
            ],
        ),
        (
            5,
            false,
            vec![
                egui::pos2(35.0, 95.0),
                egui::pos2(45.0, 95.0),
                egui::pos2(45.0, 110.0),
                egui::pos2(120.0, 110.0),
                egui::pos2(120.0, 90.0),
                egui::pos2(155.0, 90.0),
            ],
        ),
        (6, true, vec![egui::pos2(110.0, 95.0), egui::pos2(155.0, 95.0)]),
    ];
    for (id, dashed, points) in pinned {
        let l = lines.iter().find(|l| l.id == id).expect("line");
        let s = plan.shape_of(l).expect("shape");
        assert_eq!(s.dashed, dashed, "line {}", id);
        assert_eq!(s.points, points, "line {}", id);
    }
}


#[test]
fn the_reported_squares_svg_v034_track_assignment_baseline() {
    // The reported squares.svg (the v0.3.4 document): rect 1
    // (100..125 × 35..60), rect 2 (30..55 × 105..130), rect 3
    // (85..110 × 85..110), the three bidirectional pairs. The pin
    // records the plan under the **band-based corridor spacing**: rect
    // 2's right edge carries four per-edge lines (both the 1↔2 and the
    // 2↔3 pair), so the stack counts all of them — one band of four
    // tracks at the connection spacing 5, columns 65/70/75/80 — instead
    // of two per-gap stacks of two at spacing 10 that collided. All 6
    // lines route **solid**, each with 2 bends:
    let squares = [
        sq(1, 100.0, 35.0, 25.0, 25.0),
        sq(2, 30.0, 105.0, 25.0, 25.0),
        sq(3, 85.0, 85.0, 25.0, 25.0),
    ];
    let lines = [
        line(1, 1, 2),
        line(2, 2, 1),
        line(3, 1, 3),
        line(4, 3, 1),
        line(5, 2, 3),
        line(6, 3, 2),
    ];
    let plan = route_all(&squares, &lines);
    assert_eq!(plan.sizes(), &[egui::vec2(30.0, 30.0), egui::vec2(25.0, 25.0), egui::vec2(30.0, 30.0)]);
    let pinned: [(u32, bool, Vec<egui::Pos2>); 6] = [
        (
            1,
            false,
            vec![
                egui::pos2(100.0, 45.0),
                egui::pos2(65.0, 45.0),
                egui::pos2(65.0, 110.0),
                egui::pos2(55.0, 110.0),
            ],
        ),
        (
            2,
            false,
            vec![
                egui::pos2(55.0, 115.0),
                egui::pos2(70.0, 115.0),
                egui::pos2(70.0, 55.0),
                egui::pos2(100.0, 55.0),
            ],
        ),
        (
            3,
            false,
            vec![
                egui::pos2(110.0, 65.0),
                egui::pos2(110.0, 70.0),
                egui::pos2(95.0, 70.0),
                egui::pos2(95.0, 85.0),
            ],
        ),
        (
            4,
            false,
            vec![
                egui::pos2(105.0, 85.0),
                egui::pos2(105.0, 80.0),
                egui::pos2(120.0, 80.0),
                egui::pos2(120.0, 65.0),
            ],
        ),
        (
            5,
            false,
            vec![
                egui::pos2(55.0, 120.0),
                egui::pos2(75.0, 120.0),
                egui::pos2(75.0, 95.0),
                egui::pos2(85.0, 95.0),
            ],
        ),
        (
            6,
            false,
            vec![
                egui::pos2(85.0, 105.0),
                egui::pos2(80.0, 105.0),
                egui::pos2(80.0, 125.0),
                egui::pos2(55.0, 125.0),
            ],
        ),
    ];
    for (id, dashed, points) in pinned {
        let l = lines.iter().find(|l| l.id == id).expect("line");
        let s = plan.shape_of(l).expect("shape");
        assert_eq!(s.dashed, dashed, "line {}", id);
        assert_eq!(s.points, points, "line {}", id);
    }
}



#[test]
fn the_reported_squares_svg_v034_plan_is_order_independent() {
    // The reported layout under permuted line ids: the routing order,
    // the slot-direction search and the repair layer's track
    // assignment (line id only as the tie-break) are functions of the
    // geometry alone, so the outcome is invariant — **every line
    // solid**, each with 2 bends, under every permutation, and the
    // **set of routed polylines** identical to the identity's: which
    // line of a symmetric pair takes the outer track and which the
    // inner may swap (the id tie-break), but the plan as a whole does
    // not:
    let squares = [
        sq(1, 100.0, 35.0, 25.0, 25.0),
        sq(2, 30.0, 105.0, 25.0, 25.0),
        sq(3, 85.0, 85.0, 25.0, 25.0),
    ];
    let conns: [(u32, u32); 6] = [(1, 2), (2, 1), (1, 3), (3, 1), (2, 3), (3, 2)];
    let perms: [[u32; 6]; 4] = [
        [1, 2, 3, 4, 5, 6], // identity
        [6, 5, 4, 3, 2, 1], // reversed
        [3, 1, 6, 2, 5, 4], // scrambled
        [4, 6, 2, 5, 1, 3], // scrambled again
    ];
    let mut identity: Option<Vec<(f32, f32)>> = None;
    for perm in perms {
        let lines: Vec<Line> = conns
            .iter()
            .enumerate()
            .map(|(k, &(f, t))| line(perm[k], f, t))
            .collect();
        let plan = route_all(&squares, &lines);
        let mut pts: Vec<(f32, f32)> = Vec::new();
        for l in &lines {
            let s = plan.shape_of(l).expect("shape");
            assert!(!s.dashed, "ids {:?}: line {} routes solid", perm, l.id);
            assert!(all_on_grid(s), "ids {:?}: line {} on the grid", perm, l.id);
            assert_eq!(bends(s), 2, "ids {:?}: line {} keeps 2 bends", perm, l.id);
            pts.extend(s.points.iter().map(|p| (p.x, p.y)));
        }
        pts.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        match &identity {
            None => identity = Some(pts),
            Some(base) => assert_eq!(
                &pts, base,
                "ids {:?}: the set of routed polylines matches the identity's", perm
            ),
        }
    }
}

#[test]
fn the_reported_squares_svg_v035_track_assignment_baseline() {
    // The reported squares.svg (the v0.3.5 document): rect 1
    // (35..65 × 100..130), rect 2 (40..70 × 45..75), rect 3
    // (105..130 × 40..65), the three bidirectional pairs. Under the
    // derived placement the 1↔3 pair no longer threads the band
    // between the two rectangles: its endpoints derive onto rect 3's
    // **bottom** edge, and the pair routes around the outside in a
    // single bend (line 3 over y = 110 into (115,70), line 4 from
    // (125,70) under y = 120); the 2↔3 pair keeps the band (the
    // columns 85/95, the rows 50/65) and the 1↔2 pair the left
    // stack. Rect 3 carries two lines on its bottom **and** two on
    // its left edge → it extends to 30×30. All 6 lines route
    // **solid**:
    let squares = [
        sq(1, 35.0, 100.0, 25.0, 25.0),
        sq(2, 40.0, 45.0, 25.0, 25.0),
        sq(3, 105.0, 40.0, 25.0, 25.0),
    ];
    let lines = [
        line(1, 1, 2),
        line(2, 2, 1),
        line(3, 1, 3),
        line(4, 3, 1),
        line(5, 2, 3),
        line(6, 3, 2),
    ];
    let plan = route_all(&squares, &lines);
    assert_eq!(plan.sizes(), &[egui::vec2(30.0, 30.0), egui::vec2(30.0, 30.0), egui::vec2(30.0, 30.0)]);
    let pinned: [(u32, bool, Vec<egui::Pos2>); 6] = [
        (
            1,
            false,
            vec![
                egui::pos2(45.0, 100.0),
                egui::pos2(45.0, 85.0),
                egui::pos2(50.0, 85.0),
                egui::pos2(50.0, 75.0),
            ],
        ),
        (
            2,
            false,
            vec![
                egui::pos2(60.0, 75.0),
                egui::pos2(60.0, 95.0),
                egui::pos2(55.0, 95.0),
                egui::pos2(55.0, 100.0),
            ],
        ),
        (
            3,
            false,
            vec![egui::pos2(65.0, 110.0), egui::pos2(115.0, 110.0), egui::pos2(115.0, 70.0)],
        ),
        (
            4,
            false,
            vec![egui::pos2(125.0, 70.0), egui::pos2(125.0, 120.0), egui::pos2(65.0, 120.0)],
        ),
        (
            5,
            false,
            vec![
                egui::pos2(70.0, 55.0),
                egui::pos2(85.0, 55.0),
                egui::pos2(85.0, 50.0),
                egui::pos2(105.0, 50.0),
            ],
        ),
        (
            6,
            false,
            vec![
                egui::pos2(105.0, 60.0),
                egui::pos2(95.0, 60.0),
                egui::pos2(95.0, 65.0),
                egui::pos2(70.0, 65.0),
            ],
        ),
    ];
    for (id, dashed, points) in pinned {
        let l = lines.iter().find(|l| l.id == id).expect("line");
        let s = plan.shape_of(l).expect("shape");
        assert_eq!(s.dashed, dashed, "line {}", id);
        assert_eq!(s.points, points, "line {}", id);
    }
}

#[test]
fn the_reported_squares_svg_v035_plan_is_order_independent() {
    // The v0.3.5 layout under permuted line ids: the routing order,
    // the slot-direction search and the band grouping are functions of
    // the geometry alone (the line id only the collinear tie-break), so
    // the outcome is invariant — **every line solid**, no line with
    // more than 2 bends (the 1↔3 pair derives aligned endpoints and
    // routes with a single bend), under every permutation, and the
    // **set of routed polylines** identical to the identity's (which
    // line of a symmetric pair takes which track may swap via the id
    // tie-break, the plan as a whole does not):
    let squares = [
        sq(1, 35.0, 100.0, 25.0, 25.0),
        sq(2, 40.0, 45.0, 25.0, 25.0),
        sq(3, 105.0, 40.0, 25.0, 25.0),
    ];
    let conns: [(u32, u32); 6] = [(1, 2), (2, 1), (1, 3), (3, 1), (2, 3), (3, 2)];
    let perms: [[u32; 6]; 4] = [
        [1, 2, 3, 4, 5, 6], // identity
        [6, 5, 4, 3, 2, 1], // reversed
        [3, 1, 6, 2, 5, 4], // scrambled
        [4, 6, 2, 5, 1, 3], // scrambled again
    ];
    let mut identity: Option<Vec<(f32, f32)>> = None;
    for perm in perms {
        let lines: Vec<Line> = conns
            .iter()
            .enumerate()
            .map(|(k, &(f, t))| line(perm[k], f, t))
            .collect();
        let plan = route_all(&squares, &lines);
        let mut pts: Vec<(f32, f32)> = Vec::new();
        for l in &lines {
            let s = plan.shape_of(l).expect("shape");
            assert!(!s.dashed, "ids {:?}: line {} routes solid", perm, l.id);
            assert!(all_on_grid(s), "ids {:?}: line {} on the grid", perm, l.id);
            assert!(bends(s) <= 2, "ids {:?}: line {} keeps at most 2 bends", perm, l.id);
            pts.extend(s.points.iter().map(|p| (p.x, p.y)));
        }
        pts.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        match &identity {
            None => identity = Some(pts),
            Some(base) => assert_eq!(
                &pts, base,
                "ids {:?}: the set of routed polylines matches the identity's", perm
            ),
        }
    }
}

#[test]
fn the_elongated_squares_svg_routes_all_solid() {
    // The dashed-3→2 report (the checked-in squares.svg layout): rect
    // 1 (−25..0 × 90..115), rect 2 (−10..80 × 20..45) — the elongated
    // one — and rect 3 (95..120 × 45..70), with the 1↔2 and 1↔3 pairs
    // plus the 2↔3 pair. The false group-level coincident test pinned
    // rect 1's pair to the rectangle's center and the sweep
    // deadlocked, so the document fell back to the topology routing
    // and the 3→2 line routed **dashed**. With the clamp planning the
    // plan resolves and **all 6 lines route solid** (the 2↔3 pair on
    // the single-bend stubs, every other line with 2 bends):
    let squares = [
        sq(1, -25.0, 90.0, 25.0, 25.0),
        sq(2, -10.0, 20.0, 90.0, 25.0),
        sq(3, 95.0, 45.0, 25.0, 25.0),
    ];
    let lines = [
        line(1, 1, 2),
        line(2, 2, 1),
        line(3, 1, 3),
        line(4, 3, 1),
        line(5, 2, 3),
        line(6, 3, 2),
    ];
    let plan = route_all(&squares, &lines);
    // rect 1 carries four per-edge lines → 30×30; rect 2's four →
    // 100×25; rect 3's two → 25×25:
    assert_eq!(
        plan.sizes(),
        &[egui::vec2(30.0, 30.0), egui::vec2(100.0, 25.0), egui::vec2(25.0, 25.0)]
    );
    let pinned: [(u32, Vec<egui::Pos2>); 6] = [
        (
            1,
            vec![
                egui::pos2(-15.0, 90.0),
                egui::pos2(-15.0, 65.0),
                egui::pos2(10.0, 65.0),
                egui::pos2(10.0, 45.0),
            ],
        ),
        (
            2,
            vec![
                egui::pos2(30.0, 45.0),
                egui::pos2(30.0, 75.0),
                egui::pos2(-5.0, 75.0),
                egui::pos2(-5.0, 90.0),
            ],
        ),
        (
            3,
            vec![
                egui::pos2(5.0, 100.0),
                egui::pos2(45.0, 100.0),
                egui::pos2(45.0, 60.0),
                egui::pos2(95.0, 60.0),
            ],
        ),
        (
            4,
            vec![
                egui::pos2(95.0, 65.0),
                egui::pos2(55.0, 65.0),
                egui::pos2(55.0, 110.0),
                egui::pos2(5.0, 110.0),
            ],
        ),
        (
            5,
            vec![egui::pos2(70.0, 45.0), egui::pos2(70.0, 50.0), egui::pos2(95.0, 50.0)],
        ),
        (
            6,
            vec![egui::pos2(95.0, 55.0), egui::pos2(50.0, 55.0), egui::pos2(50.0, 45.0)],
        ),
    ];
    for (id, points) in pinned {
        let l = lines.iter().find(|l| l.id == id).expect("line");
        let s = plan.shape_of(l).expect("shape");
        assert!(!s.dashed, "line {}", id);
        assert_eq!(s.points, points, "line {}", id);
        assert!(all_on_grid(s), "line {} on the grid", id);
    }
}

#[test]
fn the_elongated_squares_svg_plan_is_order_independent() {
    // The elongated layout under permuted line ids: the clamp
    // planning, the slot-direction search and the repair layer are
    // functions of the geometry and the ids alone, so the outcome is
    // invariant — **every line solid** under every permutation, and
    // the **set of routed polylines** identical to the identity's
    // (which line of a symmetric pair takes which track may swap —
    // the id tie-break — but the plan as a whole does not):
    let squares = [
        sq(1, -25.0, 90.0, 25.0, 25.0),
        sq(2, -10.0, 20.0, 90.0, 25.0),
        sq(3, 95.0, 45.0, 25.0, 25.0),
    ];
    let conns: [(u32, u32); 6] = [(1, 2), (2, 1), (1, 3), (3, 1), (2, 3), (3, 2)];
    let perms: [[u32; 6]; 3] = [
        [1, 2, 3, 4, 5, 6], // identity
        [6, 5, 4, 3, 2, 1], // reversed
        [3, 1, 6, 2, 5, 4], // scrambled
    ];
    let mut identity: Option<Vec<(f32, f32)>> = None;
    for perm in perms {
        let lines: Vec<Line> = conns
            .iter()
            .enumerate()
            .map(|(k, &(f, t))| line(perm[k], f, t))
            .collect();
        let plan = route_all(&squares, &lines);
        let mut pts: Vec<(f32, f32)> = Vec::new();
        for l in &lines {
            let s = plan.shape_of(l).expect("shape");
            assert!(!s.dashed, "ids {:?}: line {} routes solid", perm, l.id);
            assert!(all_on_grid(s), "ids {:?}: line {} on the grid", perm, l.id);
            pts.extend(s.points.iter().map(|p| (p.x, p.y)));
        }
        pts.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        match &identity {
            None => identity = Some(pts),
            Some(base) => assert_eq!(
                &pts, base,
                "ids {:?}: the set of routed polylines matches the identity's", perm
            ),
        }
    }
}

#[test]
fn a_routed_line_hard_avoids_a_neighbour_lines_stub_crossing() {
    // The **stub-crossing hard block** (`STUB_GUARD_PENALTY`): another
    // line's stub crossing is a hard block in the search — stepping
    // onto it would mark it occupied and wall the neighbour line in
    // (only weight-1 grazing outside the stub stays soft). The
    // checked-in row exercises it: rect 1's right-edge stub crossing
    // (115, 95) is shared by the lines connection there, and line 5
    // (2→3, under the row) would happily run its last descent down
    // the x=115 column — the hard block pushes the descent out to
    // x=120 (see the baseline pin):
    let squares = [
        sq(1, 85.0, 75.0, INITIAL_SIDE, INITIAL_SIDE),
        sq(2, 10.0, 75.0, INITIAL_SIDE, INITIAL_SIDE),
        sq(3, 155.0, 75.0, INITIAL_SIDE, INITIAL_SIDE),
    ];
    let lines = [
        line(1, 1, 2),
        line(2, 2, 3),
        line(3, 3, 1),
        line(4, 1, 2),
        line(5, 2, 3),
        line(6, 1, 3),
    ];
    let plan = route_all(&squares, &lines);
    let l5 = lines.iter().find(|l| l.id == 5).expect("line 5");
    let s5 = plan.shape_of(l5).expect("shape");
    assert!(!s5.dashed, "line 5 routes");
    // No point of the polyline is the stub crossing (115, 95):
    for p in &s5.points {
        let not_it = (p.x - 115.0).abs() > 1e-3 || (p.y - 95.0).abs() > 1e-3;
        assert!(not_it, "line 5 steps onto the stub crossing at {p:?}");
    }
    // …and no segment of it runs **through** it either (the descent
    // sits at x=120, one column clear):
    let stub = egui::pos2(115.0, 95.0);
    for w in s5.points.windows(2) {
        let (a, b) = (w[0], w[1]);
        let on_seg = (a.x - b.x).abs() < 1e-3 && (stub.x - a.x).abs() < 1e-3 && stub.y >= a.y.min(b.y) && stub.y <= a.y.max(b.y)
            || (a.y - b.y).abs() < 1e-3 && (stub.y - a.y).abs() < 1e-3 && stub.x >= a.x.min(b.x) && stub.x <= a.x.max(b.x);
        assert!(!on_seg, "line 5 runs through the stub crossing");
    }
}

