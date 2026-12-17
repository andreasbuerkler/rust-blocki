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
//! spaced connection points (with the extension that makes the equal
//! spacing land on the grid), the automatic rectangle extension
//! ([`effective_sizes`]), the crossing/overlap exclusion between two
//! routed lines, the edge-alternative search (a badly-routed line may
//! reconnect to perpendicular edges — and the plan carries the sizes
//! of its final assignment), and the dashed fallback for the
//! unroutable cases.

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
    // point of c (the crossing exactly 5 away is the closest one
    // allowed):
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
    // The U-shape around c used to cost 4 bends — the edge-alternative
    // search now reconnects both endpoints to their rectangle's
    // **top** edge (perpendicular to the facing right/left edges): the
    // route runs along the row y = -5 — exactly CLEARANCE above c —
    // with 2 bends:
    assert_eq!(bends(&shape), 2);
    assert!(all_on_grid(&shape));
}

#[test]
fn an_edge_swap_leaves_the_corridor_stack_and_reverts_the_extension() {
    // Two lines between the same facing pair (a's right, b's left),
    // with the blocker c (50..75 × 0..25) in the gap: both lines
    // detour around c with 4 bends each, and both rectangles extend
    // to height 30 (two lines on the facing edges — the equal-spacing
    // extension). The edge-alternative search reconnects line 1 to
    // a's and b's **top** edges — 2 bends along the row y = -5 (the
    // vertical stubs make the detour cheap); line 1 **leaves the
    // corridor stack** (a swapped line cannot ride the facing gap's
    // stack), so line 2 re-stacks **alone** on the facing edges
    // (connection points at the middle, y = 15) and still detours
    // below c with its 4 bends (the horizontal stubs force the extra
    // direction changes) — and with one line gone from each facing
    // edge, the extension **reverts** to the base sizes: the plan
    // carries the sizes of its *final* assignment (not the baseline
    // count):
    let a = sq(1, 0.0, 0.0, INITIAL_SIDE, INITIAL_SIDE);
    let b = sq(2, 100.0, 0.0, INITIAL_SIDE, INITIAL_SIDE);
    let c = sq(3, 50.0, 0.0, INITIAL_SIDE, INITIAL_SIDE);
    let squares = [a, b, c];
    let l1 = line(1, 1, 2);
    let l2 = line(2, 2, 1);
    // the baseline (facing edges, two lines each) extends both
    // rectangles to height 30:
    let base_sizes = effective_sizes(&squares, &[l1, l2]);
    assert_eq!(
        base_sizes,
        vec![egui::vec2(25.0, 30.0), egui::vec2(25.0, 30.0), egui::vec2(25.0, 25.0)]
    );
    let plan = route_all(&squares, &[l1, l2]);
    // the plan carries the sizes of the **final** assignment: line 1
    // swapped off the facing edges (top only, one line — no extension
    // needed), line 2 alone on each facing edge (no extension):
    assert_eq!(
        plan.sizes(),
        &[
            egui::vec2(25.0, 25.0),
            egui::vec2(25.0, 25.0),
            egui::vec2(25.0, 25.0)
        ]
    );
    let s1 = plan.shape_of(&l1).expect("line 1 routes");
    let s2 = plan.shape_of(&l2).expect("line 2 routes");
    assert!(!s1.dashed && !s2.dashed);
    // line 1 rides the top edges (perpendicular to the facing
    // right/left edges — never the opposite ones):
    assert_eq!(s1.points[0].y, 0.0);
    assert_eq!(*s1.points.last().unwrap(), egui::pos2(115.0, 0.0));
    assert_eq!(bends(&s1), 2);
    // line 2 keeps the facing edges (alone now — the middle
    // connection points; it runs b → a, so it starts on b's left
    // edge) and detours below c:
    assert_eq!(s2.points[0], egui::pos2(100.0, 15.0));
    assert_eq!(*s2.points.last().unwrap(), egui::pos2(25.0, 15.0));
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
    // every line routes with its least bends (2), all on the grid, all
    // solid:
    for l in &lines {
        let s = plan.shape_of(l).expect("every line routes");
        assert!(!s.dashed, "line {} stays solid", l.id);
        assert_eq!(bends(s), 2, "line {} keeps its least bends", l.id);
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
            egui::pos2(115.0, 120.0),
            egui::pos2(115.0, 65.0),
            egui::pos2(160.0, 65.0),
        ],
        "line 6 routes straight through, riser hugging the stack"
    );
    let l7 = plan.shape_of(&lines[6]).expect("line 7 routes");
    assert_eq!(
        l7.points,
        vec![
            egui::pos2(45.0, 25.0),
            egui::pos2(60.0, 25.0),
            egui::pos2(60.0, 45.0),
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
