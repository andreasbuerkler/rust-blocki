//! Unit tests for the `trackplan` module — the code under test is
//! [src/trackplan.rs](../../src/trackplan.rs).
//!
//! This file is not compiled on its own: it is pulled into the crate
//! as `crate::trackplan::tests` by the `#[path]` declaration at the end
//! of `src/trackplan.rs`, so `use super::*;` below still reaches the
//! module's private items.
//!
//! The tests pin the allocation rules end to end (through [`predict`],
//! the pipeline the router runs): the outward track enumeration from
//! the canonical edge, the slot order within a shared edge, the
//! stub-mouth and leg-span exclusions, the straight-line case, the
//! disjoint-span sharing, the no-track fall-through and the order
//! independence of the assignment.

use super::*;

/// The reported squares.svg (v0.3.4) as track-planning inputs: the
/// three effective rects and the six gap lines with the canonical data
/// the router's conversion computes — rect 1 (100..130 × 35..65), rect
/// 2 (30..55 × 105..130), rect 3 (85..115 × 85..115).
fn reported_inputs() -> (Vec<egui::Rect>, Vec<GapLine>, Vec<StubMouth>) {
    let rects = vec![
        egui::Rect::from_min_size(egui::pos2(100.0, 35.0), egui::vec2(30.0, 30.0)),
        egui::Rect::from_min_size(egui::pos2(30.0, 105.0), egui::vec2(25.0, 25.0)),
        egui::Rect::from_min_size(egui::pos2(85.0, 85.0), egui::vec2(30.0, 30.0)),
    ];
    let gap = |id: u32,
              canon_end: (f32, f32, usize),
              canon_coord: f32,
              vertical: bool,
              canon_axis: f32,
              outward: f32,
              far_axis: f32,
              ideal: Option<f32>,
              from_pos: (f32, f32),
              from_stub: (f32, f32),
              to_pos: (f32, f32),
              to_stub: (f32, f32)| GapLine {
        id,
        canon_end,
        canon_coord,
        vertical,
        canon_axis,
        outward,
        far_axis,
        ideal,
        from_pos: egui::pos2(from_pos.0, from_pos.1),
        from_stub: stub(egui::pos2(from_stub.0, from_stub.1)).unwrap(),
        to_pos: egui::pos2(to_pos.0, to_pos.1),
        to_stub: stub(egui::pos2(to_stub.0, to_stub.1)).unwrap(),
    };
    let r2right = (30.0, 105.0, 1usize);
    let r3top = (85.0, 85.0, 2usize);
    // The corridor lines the pipeline's `corridor_targets` computes for
    // this layout (the gap stacks: the 1↔2 pair on the columns 75/85,
    // the 2↔3 pair on 65/75, the 1↔3 pair on the rows 70/80):
    let gap_lines = vec![
        // 1→2: rect 1's left edge → rect 2's right edge:
        gap(1, r2right, 110.0, true, 55.0, 1.0, 100.0, Some(75.0), (100.0, 45.0), (95.0, 45.0), (55.0, 110.0), (60.0, 110.0)),
        // 2→1: rect 2's right edge → rect 1's left edge:
        gap(2, r2right, 115.0, true, 55.0, 1.0, 100.0, Some(85.0), (55.0, 115.0), (60.0, 115.0), (100.0, 55.0), (95.0, 55.0)),
        // 1→3: rect 1's bottom edge → rect 3's top edge:
        gap(3, r3top, 95.0, false, 85.0, -1.0, 65.0, Some(70.0), (110.0, 65.0), (110.0, 70.0), (95.0, 85.0), (95.0, 80.0)),
        // 3→1: rect 3's top edge → rect 1's bottom edge:
        gap(4, r3top, 105.0, false, 85.0, -1.0, 65.0, Some(80.0), (105.0, 85.0), (105.0, 80.0), (120.0, 65.0), (120.0, 70.0)),
        // 2→3: rect 2's right edge → rect 3's left edge:
        gap(5, r2right, 120.0, true, 55.0, 1.0, 85.0, Some(65.0), (55.0, 120.0), (60.0, 120.0), (85.0, 95.0), (80.0, 95.0)),
        // 3→2: rect 3's left edge → rect 2's right edge:
        gap(6, r2right, 125.0, true, 55.0, 1.0, 85.0, Some(75.0), (85.0, 105.0), (80.0, 105.0), (55.0, 125.0), (60.0, 125.0)),
    ];
    let mouths: Vec<StubMouth> = gap_lines
        .iter()
        .flat_map(|g| {
            [(g.from_stub, g.id), (g.to_stub, g.id)]
                .into_iter()
                .map(|(node, line)| StubMouth { node, line })
        })
        .collect();
    (rects, gap_lines, mouths)
}

/// A stub crossing's grid node (the on-grid position check).
fn stub(p: egui::Pos2) -> Option<usize> {
    stub_node(p)
}

#[test]
fn the_reported_layout_assigns_the_nested_tracks() {
    // The reported squares.svg: the four lines on rect 2's right edge
    // take the tracks x = 60/65/70/75 **in their slot order** (the
    // nesting the greedy search could never find — every order walls a
    // stub in), skipping x = 80 (rect 3's stub mouths) and x ≥ 85 (its
    // keep-out); the 1↔3 pair takes the rows 75 (the row 80 carries
    // the 3→1 line's stub mouth inside its span) and 80. All six lines
    // predicted, each with the least bends (2, none straight):
    let (rects, gap_lines, mouths) = reported_inputs();
    let (shapes, _grid) = predict(&rects, &gap_lines, &mouths);
    assert_eq!(shapes.len(), 6, "every gap line must be predicted");
    let expected: [(u32, Vec<egui::Pos2>); 6] = [
        (1, vec![egui::pos2(100.0, 45.0), egui::pos2(60.0, 45.0), egui::pos2(60.0, 110.0), egui::pos2(55.0, 110.0)]),
        (2, vec![egui::pos2(55.0, 115.0), egui::pos2(65.0, 115.0), egui::pos2(65.0, 55.0), egui::pos2(100.0, 55.0)]),
        (3, vec![egui::pos2(110.0, 65.0), egui::pos2(110.0, 75.0), egui::pos2(95.0, 75.0), egui::pos2(95.0, 85.0)]),
        (4, vec![egui::pos2(105.0, 85.0), egui::pos2(105.0, 80.0), egui::pos2(120.0, 80.0), egui::pos2(120.0, 65.0)]),
        (5, vec![egui::pos2(55.0, 120.0), egui::pos2(70.0, 120.0), egui::pos2(70.0, 95.0), egui::pos2(85.0, 95.0)]),
        (6, vec![egui::pos2(85.0, 105.0), egui::pos2(75.0, 105.0), egui::pos2(75.0, 125.0), egui::pos2(55.0, 125.0)]),
    ];
    for (id, points) in expected {
        let s = shapes.get(&id).unwrap_or_else(|| panic!("line {id}"));
        assert!(!s.dashed, "line {id}");
        assert_eq!(s.points, points, "line {id}");
    }
}

#[test]
fn the_prediction_is_order_independent() {
    // The assignment is a function of the geometry alone: the reversed
    // input predicts the same shapes (the sort key carries the order):
    let (rects, gap_lines, mouths) = reported_inputs();
    let mut reversed = gap_lines.clone();
    reversed.reverse();
    let (a, _grid_a) = predict(&rects, &gap_lines, &mouths);
    let (b, _grid_b) = predict(&rects, &reversed, &mouths);
    assert_eq!(a.len(), b.len());
    for (id, s) in &a {
        let t = b.get(id).unwrap_or_else(|| panic!("line {id}"));
        assert_eq!(&s.points, &t.points, "line {id}");
        assert_eq!(s.dashed, t.dashed, "line {id}");
    }
}

#[test]
fn disjoint_leg_spans_share_a_track() {
    // The two-lines-only variant of the reported layout (the 1→2 and
    // the 3→2 line, the latter's span [115,125] disjoint from the
    // 1→2 line's [45,110]): both lines aim for their corridor line
    // (the column x = 75 — the centered stack's position in the 55..100
    // gap) and **share** the track — the sharing is allowed where the
    // spans cannot reach the same crossing:
    let (rects, mut gap_lines, _mouths) = reported_inputs();
    gap_lines.retain(|g| g.id == 1 || g.id == 6);
    // The 3→2 line's from-end moves down (the span [115,125] becomes
    // disjoint from the 1→2 line's [45,110]):
    if let Some(g) = gap_lines.iter_mut().find(|g| g.id == 6) {
        g.from_pos = egui::pos2(85.0, 115.0);
        g.from_stub = stub(egui::pos2(80.0, 115.0)).unwrap();
    }
    let mouths: Vec<StubMouth> = gap_lines
        .iter()
        .flat_map(|g| [(g.from_stub, g.id), (g.to_stub, g.id)].into_iter().map(|(node, line)| StubMouth { node, line }))
        .collect();
    let (shapes, _grid) = predict(&rects, &gap_lines, &mouths);
    assert_eq!(shapes.len(), 2);
    let s1 = shapes.get(&1).expect("line 1");
    let s6 = shapes.get(&6).expect("line 6");
    assert!(!s1.dashed && !s6.dashed);
    // The bend column is 75 for both — one shared track:
    assert_eq!(
        s1.points,
        vec![
            egui::pos2(100.0, 45.0),
            egui::pos2(75.0, 45.0),
            egui::pos2(75.0, 110.0),
            egui::pos2(55.0, 110.0),
        ]
    );
    assert_eq!(
        s6.points,
        vec![
            egui::pos2(85.0, 115.0),
            egui::pos2(75.0, 115.0),
            egui::pos2(75.0, 125.0),
            egui::pos2(55.0, 125.0),
        ]
    );
}

#[test]
fn a_straight_line_is_predicted_without_a_track() {
    // Two rects on one row, one line each edge: the stubs align — the
    // line runs straight between them (0 bends):
    let rects = vec![
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(30.0, 30.0)),
        egui::Rect::from_min_size(egui::pos2(100.0, 0.0), egui::vec2(30.0, 30.0)),
    ];
    let gap_lines = vec![GapLine {
        id: 1,
        canon_end: (0.0, 0.0, 1),
        canon_coord: 15.0,
        vertical: true,
        canon_axis: 30.0,
        outward: 1.0,
        far_axis: 100.0,
        ideal: Some(65.0),
        from_pos: egui::pos2(30.0, 15.0),
        from_stub: stub(egui::pos2(35.0, 15.0)).unwrap(),
        to_pos: egui::pos2(100.0, 15.0),
        to_stub: stub(egui::pos2(95.0, 15.0)).unwrap(),
    }];
    let mouths = vec![
        StubMouth { node: gap_lines[0].from_stub, line: 1 },
        StubMouth { node: gap_lines[0].to_stub, line: 1 },
    ];
    let (shapes, _grid) = predict(&rects, &gap_lines, &mouths);
    assert_eq!(shapes.len(), 1);
    let s = shapes.get(&1).unwrap();
    assert!(!s.dashed);
    assert_eq!(s.points, vec![egui::pos2(30.0, 15.0), egui::pos2(100.0, 15.0)]);
}

#[test]
fn a_blocked_band_falls_through_to_the_search() {
    // The narrow gap whose every candidate column lies inside the
    // blocker's keep-out: no track validates — the line is left out of
    // the prediction (the router's A* pass takes it from there):
    let rects = vec![
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(30.0, 30.0)),
        egui::Rect::from_min_size(egui::pos2(45.0, 10.0), egui::vec2(30.0, 30.0)),
        // The blocker filling the band (its keep-out covers x 25..60):
        egui::Rect::from_min_size(egui::pos2(30.0, 0.0), egui::vec2(25.0, 25.0)),
    ];
    let gap_lines = vec![GapLine {
        id: 1,
        canon_end: (0.0, 0.0, 1),
        canon_coord: 15.0,
        vertical: true,
        canon_axis: 30.0,
        outward: 1.0,
        far_axis: 45.0,
        ideal: Some(40.0),
        from_pos: egui::pos2(30.0, 15.0),
        from_stub: stub(egui::pos2(35.0, 15.0)).unwrap(),
        to_pos: egui::pos2(45.0, 25.0),
        to_stub: stub(egui::pos2(40.0, 25.0)).unwrap(),
    }];
    let mouths = vec![
        StubMouth { node: gap_lines[0].from_stub, line: 1 },
        StubMouth { node: gap_lines[0].to_stub, line: 1 },
    ];
    let (shapes, _grid) = predict(&rects, &gap_lines, &mouths);
    assert!(shapes.is_empty(), "no feasible track — the line falls through");
}

#[test]
fn the_stub_mouth_exclusion_skips_the_walling_track() {
    // The 2→1 line of the reported layout: its first candidate column
    // x = 60 carries the 1→2 line's stub mouth (60,110) **inside its
    // leg span** [55,115] — a leg through it would wall that stub in —
    // so the line takes x = 65 instead (the pin above records the
    // whole nesting; this test pins the exclusion itself):
    let (rects, gap_lines, mouths) = reported_inputs();
    let (shapes, _grid) = predict(&rects, &gap_lines, &mouths);
    let s = shapes.get(&2).expect("line 2");
    // The bend column is 65, not 60:
    assert!(
        s.points
            .windows(2)
            .any(|w| w[0].x == 65.0 && w[1].x == 65.0),
        "the 2→1 line must bend on x = 65, got {:?}",
        s.points
    );
}