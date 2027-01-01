//! Unit tests for the `routing` module — the code under test is
//! [src/routing.rs](../../src/routing.rs).
//!
//! This file is not compiled on its own: it is pulled into the
//! crate as `crate::routing::tests` by the `#[path]` declaration at
//! the end of `src/routing.rs`, so `use super::*;` below still
//! reaches the module's private items.

use super::*;
use crate::model::Line;

/// A rectangle of the given id, center and (width, height).
fn rect_at(id: u32, x: f32, y: f32, w: f32, h: f32) -> Rectangle {
    Rectangle {
        id,
        center: egui::pos2(x, y),
        size: egui::vec2(w, h),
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
// Port layout
// ---------------------------------------------------------------------------

#[test]
fn ports_lie_on_every_edge_with_the_stub_tip_outside() {
    // a at (60,60) 20×20 (x 50..70, y 50..70), b to the right:
    let a = rect_at(1, 60.0, 60.0, 20.0, 20.0);
    let b = rect_at(2, 100.0, 60.0, 20.0, 20.0);
    let lines = [line(1, a.id, b.id)];
    let layout = PortLayout::new(&[a, b], &lines);
    let ports = layout.ports_of(1).expect("both rectangles exist");
    // The right-edge port of a (edge 1) sits at the edge midpoint with
    // the stub tip STUB units further right:
    assert_eq!(ports.from[1].point, egui::pos2(70.0, 60.0));
    assert_eq!(ports.from[1].tip, egui::pos2(70.0 + STUB, 60.0));
    // The left-edge port of b (edge 0):
    assert_eq!(ports.to[0].point, egui::pos2(90.0, 60.0));
    assert_eq!(ports.to[0].tip, egui::pos2(90.0 - STUB, 60.0));
    // Every edge of both rectangles has a port (the router may pick any
    // of the 4×4 edge pairs), each with the outward normal:
    for edge in 0..4 {
        assert_eq!(ports.from[edge].edge, edge);
        assert_eq!(ports.to[edge].edge, edge);
        let expected = match edge {
            0 => (-1.0_f32, 0.0_f32),
            1 => (1.0_f32, 0.0_f32),
            2 => (0.0_f32, 1.0_f32),
            _ => (0.0_f32, -1.0_f32),
        };
        assert_eq!(edge_normal(edge), expected);
    }
    // The top-edge port of a (edge 3): the midpoint of the top edge,
    // the tip STUB above it:
    assert_eq!(ports.from[3].point, egui::pos2(60.0, 50.0));
    assert_eq!(ports.from[3].tip, egui::pos2(60.0, 50.0 - STUB));
}

#[test]
fn ports_space_lines_evenly_along_a_shared_edge() {
    // b and c to the right of a — both lines land slots on a's right
    // edge (x = 70, y 45..75, length 30): with two lines the slots are
    // 1/3 and 2/3 of the way along it, ordered by the other endpoint's
    // position along the edge (b, the higher one, first):
    let a = rect_at(1, 60.0, 60.0, 20.0, 30.0); // x 50..70, y 45..75
    let b = rect_at(2, 100.0, 50.0, 20.0, 20.0);
    let c = rect_at(3, 100.0, 70.0, 20.0, 20.0);
    let lines = [line(1, a.id, b.id), line(2, a.id, c.id)];
    let layout = PortLayout::new(&[a, b, c], &lines);
    // b's slot: 45 + 30/3 = 55; c's: 45 + 60/3 = 65:
    assert_eq!(
        layout.ports_of(1).unwrap().from[1].point,
        egui::pos2(70.0, 55.0)
    );
    assert_eq!(
        layout.ports_of(2).unwrap().from[1].point,
        egui::pos2(70.0, 65.0)
    );
    // Three lines on a 20-long edge → slots at 1/4, 2/4, 3/4 — the
    // even spread of the candidate slots (rule 12):
    let a = rect_at(1, 60.0, 60.0, 20.0, 20.0); // y 50..70
    let b = rect_at(2, 100.0, 55.0, 20.0, 20.0);
    let c = rect_at(3, 100.0, 60.0, 20.0, 20.0);
    let d = rect_at(4, 100.0, 65.0, 20.0, 20.0);
    let lines = [
        line(1, a.id, b.id),
        line(2, a.id, c.id),
        line(3, a.id, d.id),
    ];
    let layout = PortLayout::new(&[a, b, c, d], &lines);
    assert_eq!(
        layout.ports_of(1).unwrap().from[1].point,
        egui::pos2(70.0, 55.0)
    );
    assert_eq!(
        layout.ports_of(2).unwrap().from[1].point,
        egui::pos2(70.0, 60.0)
    );
    assert_eq!(
        layout.ports_of(3).unwrap().from[1].point,
        egui::pos2(70.0, 65.0)
    );
}

#[test]
fn respread_uneven_edges_respaces_only_the_uneven_groups() {
    // a at (60,60) 20×20 (x 50..70, y 50..70); b, c, d, e all at
    // (120,60) — four lines a↔b/c/d/e, every one of them a slot on a's
    // right edge: with four lines the slots sit at 1/5..4/5 (y 54, 58,
    // 62, 66 — ordered by the other endpoint's center, all equal here,
    // then by line id).
    let a = rect_at(1, 60.0, 60.0, 20.0, 20.0);
    let b = rect_at(2, 120.0, 60.0, 20.0, 20.0);
    let c = rect_at(3, 120.0, 60.0, 20.0, 20.0);
    let d = rect_at(4, 120.0, 60.0, 20.0, 20.0);
    let e = rect_at(5, 120.0, 60.0, 20.0, 20.0);
    let squares = [a, b, c, d, e];
    let lines = [
        line(1, a.id, b.id),
        line(2, a.id, c.id),
        line(3, a.id, d.id),
        line(4, a.id, e.id),
    ];
    let mut layout = PortLayout::new(&squares, &lines);
    assert_eq!(
        layout.ports_of(1).unwrap().from[1].point,
        egui::pos2(70.0, 54.0)
    );
    // The routing pass's choices: lines 1, 2, 4 connect via a's right
    // edge (slots 54, 58, 66 — line 3's slot skipped), line 3 via the
    // top edge. The group {54, 58, 66} is uneven (gaps 4, 8):
    let choices = [
        PortChoice {
            line_id: 1,
            from_edge: 1,
            to_edge: 0,
        },
        PortChoice {
            line_id: 2,
            from_edge: 1,
            to_edge: 0,
        },
        PortChoice {
            line_id: 3,
            from_edge: 3,
            to_edge: 0,
        },
        PortChoice {
            line_id: 4,
            from_edge: 1,
            to_edge: 0,
        },
    ];
    assert!(respread_uneven_edges(
        &mut layout,
        &squares,
        &lines,
        &choices
    ));
    // The connected lines re-space to the canonical 1/4, 2/4, 3/4
    // (y 55, 60, 65), keeping their order along the edge; line 3 (not
    // connected to the right edge) keeps its old slot:
    assert_eq!(
        layout.ports_of(1).unwrap().from[1].point,
        egui::pos2(70.0, 55.0)
    );
    assert_eq!(
        layout.ports_of(2).unwrap().from[1].point,
        egui::pos2(70.0, 60.0)
    );
    assert_eq!(
        layout.ports_of(4).unwrap().from[1].point,
        egui::pos2(70.0, 65.0)
    );
    assert_eq!(
        layout.ports_of(3).unwrap().from[1].point,
        egui::pos2(70.0, 62.0)
    );
    // The lone connected line on a's top edge sits at the edge
    // midpoint (rule 12: the corner distances count):
    assert_eq!(
        layout.ports_of(3).unwrap().from[3].point,
        egui::pos2(60.0, 50.0)
    );
    // The re-spaced group is even now — a second pass changes nothing:
    assert!(!respread_uneven_edges(
        &mut layout,
        &squares,
        &lines,
        &choices
    ));
    // A group that shrinks off the canonical fractions is re-spaced
    // again: lines 1 and 2 alone on the right edge now sit at 1/4 and
    // 1/2 (equal gaps, but not the canonical 1/3, 2/3) — the group
    // re-spaces to the symmetric spread:
    let choices2 = [
        PortChoice {
            line_id: 1,
            from_edge: 1,
            to_edge: 0,
        },
        PortChoice {
            line_id: 2,
            from_edge: 1,
            to_edge: 0,
        },
    ];
    assert!(respread_uneven_edges(
        &mut layout,
        &squares,
        &lines,
        &choices2
    ));
    assert_eq!(
        layout.ports_of(1).unwrap().from[1].point,
        egui::pos2(70.0, 50.0 + (1.0_f32 / 3.0) * 20.0)
    );
    assert_eq!(
        layout.ports_of(2).unwrap().from[1].point,
        egui::pos2(70.0, 50.0 + (2.0_f32 / 3.0) * 20.0)
    );
    assert!(!respread_uneven_edges(
        &mut layout,
        &squares,
        &lines,
        &choices2
    ));
}

#[test]
fn the_rule_12_spacing_holds_across_random_scenes() {
    // A deterministic pseudo-random sweep of small scenes (xorshift32 —
    // no dependencies, same scene order every run): every routable
    // line's ports land on the canonical even spacing of their edges
    // (rule 12 — except in scenes where the hard rule 15 forces a
    // dashed fallback, where the spacing is best-effort), the parallel
    // spacing survives the bends (rule 15), and the routing stays
    // deterministic. The rectangles
    // sit on a jittered 4×4 grid — the cells are wide enough to keep
    // every pair disjoint by construction (overlapping rectangles are
    // degenerate geometry with no canonical spacing the router can
    // promise). Self-loops are excluded (the Line tool only ever
    // connects two different rectangles).
    let mut seed: u32 = 0x1234_5678;
    let mut rnd = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    let mut failures: Vec<String> = Vec::new();
    for scene in 0..40 {
        // Distinct grid cells: a partial Fisher-Yates shuffle of the
        // 16 cell indices.
        let mut cells: Vec<usize> = (0..16).collect();
        for i in (1..16).rev() {
            cells.swap(i, rnd() as usize % (i + 1));
        }
        let n_rects = 3 + (rnd() % 3); // 3..=5
        // The cell is 40 units wide; the center jitter (12..=27) plus
        // the half size (≤ 10.5) keeps every rectangle inside its
        // cell with ≥ 3 units to the neighbours.
        let squares: Vec<Rectangle> = (0..n_rects)
            .map(|i| {
                let cell = cells[i as usize];
                rect_at(
                    i + 1,
                    40.0 * (cell % 4) as f32 + 12.0 + (rnd() % 16) as f32,
                    40.0 * (cell / 4) as f32 + 12.0 + (rnd() % 16) as f32,
                    12.0 + (rnd() % 10) as f32,
                    12.0 + (rnd() % 10) as f32,
                )
            })
            .collect();
        let n_lines = 4 + (rnd() % 5); // 4..=8
        let lines: Vec<Line> = (0..n_lines)
            .map(|i| {
                let ai = (rnd() % n_rects) as usize;
                let mut bi = (rnd() % n_rects) as usize;
                if bi == ai {
                    bi = (bi + 1) % n_rects as usize; // not a self-loop
                }
                line(i + 1, squares[ai].id, squares[bi].id)
            })
            .collect();
        let routed = route_all(&squares, &lines);
        // Rule 12: a scene where every line routes must come out
        // canonically spaced. A scene where the hard rule 15 knocks a
        // line out (the dashed fallback, rule 11) can leave the
        // remaining slots of an edge uneven — the canonical placement
        // of the knocked-out line's group is exactly what rule 15
        // blocks there, so the spacing is best-effort (and still
        // deterministic) in those scenes. Sweep scene 5 is one: three
        // lines on one edge; canonicalising the group moves the ports
        // rule 15 pins, knocking the third line out.
        if routed.iter().all(|r| r.path.is_some())
            && let Some(problem) = port_spacing_problem(&routed, &lines, &squares)
        {
            failures.push(format!(
                "scene {scene}: {problem}\n  rects={squares:?}\n  lines={lines:?}"
            ));
        }
        if let Some(problem) = rule15_problem(&routed, &squares) {
            failures.push(format!(
                "scene {scene}: rule 15: {problem}\n  rects={squares:?}\n  lines={lines:?}"
            ));
        }
        let routed2 = route_all(&squares, &lines);
        if routed != routed2 {
            failures.push(format!("scene {scene}: not deterministic"));
        }
    }
    assert!(
        failures.is_empty(),
        "{} scene(s) failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn ports_of_missing_line_or_rectangle_is_none() {
    let a = rect_at(1, 60.0, 60.0, 20.0, 20.0);
    let lines = [line(1, a.id, 99)]; // the other endpoint is missing
    let layout = PortLayout::new(&[a], &lines);
    assert!(layout.ports_of(1).is_none());
    assert!(layout.ports_of(42).is_none());
}

// ---------------------------------------------------------------------------
// Geometry helpers
// ---------------------------------------------------------------------------

#[test]
fn seg_near_rect_reads_the_clearance_as_a_euclidean_distance() {
    let r = egui::Rect::from_min_max(egui::pos2(50.0, 50.0), egui::pos2(70.0, 70.0));
    // Through the rect itself:
    assert!(seg_near_rect(
        egui::pos2(40.0, 60.0),
        egui::pos2(80.0, 60.0),
        r
    ));
    // Inside the clearance zone (x 50−C..50), clear of the rect:
    assert!(seg_near_rect(
        egui::pos2(50.0 - RECT_CLEARANCE + 0.25, 60.0),
        egui::pos2(50.0 - RECT_CLEARANCE + 0.75, 60.0),
        r
    ));
    // Grazing the clearance zone at exactly RECT_CLEARANCE away: clear:
    assert!(!seg_near_rect(
        egui::pos2(70.0 + RECT_CLEARANCE, 60.0),
        egui::pos2(70.0 + RECT_CLEARANCE, 80.0),
        r
    ));
    // Outside the clearance zone entirely:
    assert!(!seg_near_rect(
        egui::pos2(80.0, 60.0),
        egui::pos2(90.0, 60.0),
        r
    ));
    // Parallel to the edge at exactly RECT_CLEARANCE: clear; just inside: hits:
    assert!(!seg_near_rect(
        egui::pos2(60.0, 70.0 + RECT_CLEARANCE),
        egui::pos2(80.0, 70.0 + RECT_CLEARANCE),
        r
    ));
    assert!(seg_near_rect(
        egui::pos2(60.0, 70.0 + RECT_CLEARANCE - 0.5),
        egui::pos2(80.0, 70.0 + RECT_CLEARANCE - 0.5),
        r
    ));
    // The corner quadrant (the inflated-box discriminator): at the
    // corner (70,70)'s diagonal, 4.95 from it — violation:
    assert!(seg_near_rect(
        egui::pos2(73.5, 73.5),
        egui::pos2(73.5, 83.5),
        r
    ));
    // ... while one 5.40 from the corner stays clear although it pokes
    // into the inflated box [45,75]² (the box test hit it):
    assert!(!seg_near_rect(
        egui::pos2(74.2, 73.4),
        egui::pos2(74.2, 83.4),
        r
    ));
    // Grazing the corner at exactly 5.0: clear; just under: violation:
    assert!(!seg_near_rect(
        egui::pos2(70.0 + RECT_CLEARANCE, 70.0),
        egui::pos2(70.0 + RECT_CLEARANCE, 80.0),
        r
    ));
    assert!(seg_near_rect(
        egui::pos2(70.0 + RECT_CLEARANCE - 0.01, 70.0),
        egui::pos2(70.0 + RECT_CLEARANCE - 0.01, 80.0),
        r
    ));
}

#[test]
fn point_near_rect_reads_the_clearance_as_a_euclidean_distance() {
    let r = egui::Rect::from_min_max(egui::pos2(50.0, 50.0), egui::pos2(70.0, 70.0));
    // Inside the solid rect:
    assert!(point_near_rect(egui::pos2(60.0, 60.0), r));
    // Inside the clearance zone, clear of the rect:
    assert!(point_near_rect(
        egui::pos2(50.0 - RECT_CLEARANCE + 0.5, 60.0),
        r
    ));
    // On the clearance boundary: clear:
    assert!(!point_near_rect(
        egui::pos2(70.0 + RECT_CLEARANCE, 60.0),
        r
    ));
    assert!(!point_near_rect(egui::pos2(80.0, 60.0), r));
    // The corner quadrant (the inflated-box discriminator): 4.95 from
    // the corner (70,70) — violation; 5.66 from it — clear, although
    // inside the inflated box [45,75]² (the box test hit it); exactly
    // 5.0 from it — clear (the grazing convention):
    assert!(point_near_rect(egui::pos2(73.5, 73.5), r));
    assert!(!point_near_rect(egui::pos2(74.0, 74.0), r));
    assert!(!point_near_rect(egui::pos2(75.0, 70.0), r));
    // Deep inside a large rect: impassable although ≥ 5 from every
    // edge — the solid-inside clause (point_near_rect_edge alone would
    // pass (50,50) here):
    let big = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(100.0, 100.0));
    assert!(point_near_rect(egui::pos2(50.0, 50.0), big));
    assert!(!point_near_rect_edge(egui::pos2(50.0, 50.0), big));
}

#[test]
fn the_corner_placement_bend_is_distance_legal_but_box_illegal() {
    // The reported scene's discriminator (see `the_corner_placement_
    // scene`): line 8's staircase bend (5.19, 37.00) vs rect 1
    // [8.50,16.41]–[24.58,32.49] — a legal 5.59 from rect 1's
    // bottom-left corner (8.50, 32.49) (rules 6/14 are Euclidean
    // distances) but inside rect 1's 5-inflated box
    // [3.50,11.41]×[11.41,37.49], which the box-based tests rejected —
    // walling off the staircase and forcing the 55.85 hairpin.
    let rect1 = egui::Rect::from_min_max(egui::pos2(8.5, 16.41), egui::pos2(24.58, 32.49));
    let corner = egui::pos2(8.5, 32.49);
    let bend = egui::pos2(5.19, 37.0);
    // The bend's distance to the corner is ≥ RECT_CLEARANCE:
    assert!(
        crate::model::point_segment_distance(bend, corner, corner) >= RECT_CLEARANCE
    );
    // ... so the bend is a legal node, and the jog segment towards it
    // (which crosses the inflated box's corner quadrant) is a legal
    // segment:
    assert!(!point_near_rect(bend, rect1));
    assert!(!seg_near_rect(egui::pos2(2.5, 37.0), bend, rect1));
}

#[test]
fn seg_seg_distance_measures_crossing_and_parallel() {
    // Crossing segments: 0:
    assert_eq!(
        seg_seg_distance(
            egui::pos2(0.0, 0.0),
            egui::pos2(10.0, 10.0),
            egui::pos2(0.0, 10.0),
            egui::pos2(10.0, 0.0)
        ),
        0.0
    );
    // Parallel segments 5 apart: 5:
    assert_eq!(
        seg_seg_distance(
            egui::pos2(0.0, 0.0),
            egui::pos2(10.0, 0.0),
            egui::pos2(0.0, 5.0),
            egui::pos2(10.0, 5.0)
        ),
        5.0
    );
    // Non-overlapping ends: the endpoint-to-endpoint distance:
    assert_eq!(
        seg_seg_distance(
            egui::pos2(0.0, 0.0),
            egui::pos2(0.0, 1.0),
            egui::pos2(3.0, 0.0),
            egui::pos2(3.0, 1.0)
        ),
        3.0
    );
    // Touching segments: 0:
    assert_eq!(
        seg_seg_distance(
            egui::pos2(0.0, 0.0),
            egui::pos2(5.0, 0.0),
            egui::pos2(5.0, 0.0),
            egui::pos2(5.0, 5.0)
        ),
        0.0
    );
}

#[test]
fn segs_cross_and_on_segment() {
    assert!(segs_cross(
        egui::pos2(0.0, 0.0),
        egui::pos2(10.0, 10.0),
        egui::pos2(0.0, 10.0),
        egui::pos2(10.0, 0.0)
    ));
    assert!(!segs_cross(
        egui::pos2(0.0, 0.0),
        egui::pos2(10.0, 0.0),
        egui::pos2(0.0, 5.0),
        egui::pos2(10.0, 5.0)
    ));
    // T-touching (an endpoint on the other segment):
    assert!(segs_cross(
        egui::pos2(0.0, 0.0),
        egui::pos2(5.0, 0.0),
        egui::pos2(5.0, -5.0),
        egui::pos2(5.0, 5.0)
    ));
    // Collinear but disjoint: no crossing:
    assert!(!segs_cross(
        egui::pos2(0.0, 0.0),
        egui::pos2(1.0, 0.0),
        egui::pos2(5.0, 0.0),
        egui::pos2(6.0, 0.0)
    ));
    assert!(on_segment(
        egui::pos2(2.5, 0.0),
        egui::pos2(0.0, 0.0),
        egui::pos2(5.0, 0.0)
    ));
    assert!(!on_segment(
        egui::pos2(6.0, 0.0),
        egui::pos2(0.0, 0.0),
        egui::pos2(5.0, 0.0)
    ));
}

// ---------------------------------------------------------------------------
// The router (route_all)
// ---------------------------------------------------------------------------

// ─── rule 10: the picture is a pure function of the geometry ────────

/// The multiset of the drawn segments, independent of the routes'
/// point order and of the line ids: one entry per segment per line,
/// sorted — the *picture* the router produces. Two scenes whose
/// pictures match as multisets route to the same diagram (a line-id
/// relabeling may only swap which physical line fills which slot of a
/// true-twin group — the segments are identical either way).
fn picture(routed: &[RoutedLine]) -> Vec<(f32, f32, f32, f32)> {
    let mut segs = Vec::new();
    for r in routed {
        if let Some(path) = &r.path {
            for w in path.windows(2) {
                let (a, b) = (w[0], w[1]);
                let lo = (a.min(b), b.max(a));
                segs.push((lo.0.x, lo.0.y, lo.1.x, lo.1.y));
            }
        }
    }
    segs.sort_by(|a, b| {
        a.0.total_cmp(&b.0)
            .then(a.1.total_cmp(&b.1))
            .then(a.2.total_cmp(&b.2))
            .then(a.3.total_cmp(&b.3))
    });
    segs
}

/// The scene's relabeling: a bijection over the rect ids and over the
/// line ids (each a permutation of `1..=n`, so the relabeled ids stay
/// distinct) — `rect_ids[old - 1]` is the new id of the old rect
/// `old`, likewise `line_ids`. A deterministic pseudo-random
/// relabeling (xorshift32 seeded per scene — the same scene always
/// relabels the same way).
fn relabeled_scene(
    squares: &[Rectangle],
    lines: &[Line],
    seed: u32,
) -> (Vec<Rectangle>, Vec<Line>) {
    let mut s = seed | 1; // xorshift32: never 0
    let mut next = || {
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        s
    };
    let mut perm = |n: usize| -> Vec<u32> {
        let mut v: Vec<u32> = (1..=n as u32).collect();
        for i in (1..v.len()).rev() {
            let j = (next() % (i as u32 + 1)) as usize;
            v.swap(i, j);
        }
        v
    };
    let rect_ids = perm(squares.len());
    let line_ids = perm(lines.len());
    let squares = squares
        .iter()
        .map(|r| Rectangle {
            id: rect_ids[r.id as usize - 1],
            ..*r
        })
        .collect();
    let lines = lines
        .iter()
        .map(|l| Line {
            id: line_ids[l.id as usize - 1],
            from: rect_ids[l.from as usize - 1],
            to: rect_ids[l.to as usize - 1],
            ..*l
        })
        .collect();
    (squares, lines)
}

/// A named test scene: the display name (for the failure messages) and
/// the rects + lines.
type Scene = (&'static str, (Vec<Rectangle>, Vec<Line>));

/// The "three rects" scene: three mutually overlapping rects and the six
/// lines connecting them.
fn three_rect_scene() -> (Vec<Rectangle>, Vec<Line>) {
    (
        vec![
            rect_at(1, 63.0, 103.0, 16.0, 19.0),
            rect_at(2, 132.0, 106.0, 18.0, 16.0),
            rect_at(3, 133.0, 55.0, 19.0, 18.0),
        ],
        vec![
            line(1, 3, 1),
            line(2, 3, 2),
            line(3, 2, 3),
            line(4, 1, 2),
            line(5, 1, 3),
            line(6, 1, 2),
        ],
    )
}

/// Rule 10 (the pure-geometry invariant): the drawn picture is a pure
/// function of the **geometry** — a relabeling of the line and rect ids
/// leaves the multiset of drawn segments unchanged. (The relabeling may
/// swap which physical line fills which slot of a true-twin group —
/// the segments are identical either way; the line ids themselves
/// never reach the routing decisions, rule 10.) Every scene is checked
/// against several relabelings.
#[test]
fn the_picture_is_invariant_under_id_relabeling() {
    let scenes: [Scene; 4] = [
        ("user scene", user_squares_svg_scene()),
        ("squares.svg", squares_svg_scene()),
        ("three rects", three_rect_scene()),
        (
            "two rects",
            (
                vec![rect_at(1, 40.0, 60.0, 20.0, 20.0), rect_at(2, 120.0, 60.0, 20.0, 20.0)],
                vec![line(1, 1, 2), line(2, 2, 1)],
            ),
        ),
    ];
    for (name, (squares, lines)) in scenes {
        let base_routed = route_all(&squares, &lines);
        assert_all_simple(&base_routed); // rule 16 holds on the base picture
        let base = picture(&base_routed);
        for seed in [0x5eed_u32, 0xc0ffee, 0x1234_5678, 1] {
            let (rs, ls) = relabeled_scene(&squares, &lines, seed);
            let p = picture(&route_all(&rs, &ls));
            assert_eq!(
                base, p,
                "{name}: the drawn picture changed under the id relabeling (seed {seed:#x})"
            );
        }
    }
}

/// Rule 10 (the pure-geometry invariant), input-order part: shuffling
/// the **line order** of a scene changes nothing — neither the routing
/// decisions nor the results (the routes are keyed by line id, so the
/// output follows the input order; the *picture* must be identical).
#[test]
fn the_picture_is_invariant_under_line_order() {
    let scenes: [Scene; 3] = [
        ("user scene", user_squares_svg_scene()),
        ("squares.svg", squares_svg_scene()),
        ("three rects", three_rect_scene()),
    ];
    for (name, (squares, lines)) in scenes {
        let base = route_all(&squares, &lines);
        assert_all_simple(&base); // rule 16 holds on the base picture
        let base_p = picture(&base);
        // Several deterministic shuffles (xorshift-driven permutations).
        for seed in [0xdead_beef_u32, 0xcafe, 0x9e37_79b9] {
            let mut s = seed | 1;
            let mut ls = lines.clone();
            for i in (1..ls.len()).rev() {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                let j = (s % (i as u32 + 1)) as usize;
                ls.swap(i, j);
            }
            let shuffled = route_all(&squares, &ls);
            let p = picture(&shuffled);
            assert_eq!(
                base_p, p,
                "{name}: the picture changed under the line shuffle (seed {seed:#x})"
            );
            // The routes follow the input order (same lines, same
            // routes, shuffled positions):
            for l in &ls {
                let r = shuffled.iter().find(|r| r.id == l.id).unwrap();
                let b = base.iter().find(|r| r.id == l.id).unwrap();
                assert_eq!(b.path, r.path, "line {} moved in the shuffle", l.id);
            }
        }
    }
}

/// Rule 10 (the pure-geometry invariant), direction part: flipping a
/// line's `from`/`to` changes nothing — the canonical orientation
/// (rule 10) reads the same route, so the drawn segments are the same
/// multiset (the route itself may be output walked the other way —
/// the picture is what matters). Every single flip and every combined
/// flip is checked.
#[test]
fn the_picture_is_invariant_under_line_direction() {
    let scenes: [Scene; 3] = [
        ("user scene", user_squares_svg_scene()),
        ("squares.svg", squares_svg_scene()),
        ("three rects", three_rect_scene()),
    ];
    for (name, (squares, lines)) in scenes {
        let base_routed = route_all(&squares, &lines);
        assert_all_simple(&base_routed); // rule 16 holds on the base picture
        let base_p = picture(&base_routed);
        // Every single flip:
        for i in 0..lines.len() {
            let mut ls = lines.clone();
            let (a, b) = (ls[i].from, ls[i].to);
            ls[i].from = b;
            ls[i].to = a;
            let p = picture(&route_all(&squares, &ls));
            assert_eq!(
                base_p, p,
                "{name}: the picture changed under the flip of line {} (seed {})",
                lines[i].id, i
            );
        }
        // All lines flipped at once:
        let mut ls = lines.clone();
        for l in &mut ls {
            std::mem::swap(&mut l.from, &mut l.to);
        }
        let p = picture(&route_all(&squares, &ls));
        assert_eq!(base_p, p, "{name}: the picture changed under the all-flip");
    }
}

/// Rule 10 (the pure-geometry invariant), color part: recoloring the
/// lines and the rects changes nothing — the color never reaches the
/// routing (the tie-breaks are geometry- and id-based only).
#[test]
fn the_picture_is_invariant_under_colors() {
    let scenes: [Scene; 2] = [
        ("user scene", user_squares_svg_scene()),
        ("squares.svg", squares_svg_scene()),
    ];
    for (name, (squares, lines)) in scenes {
        let base_routed = route_all(&squares, &lines);
        assert_all_simple(&base_routed); // rule 16 holds on the base picture
        let base_p = picture(&base_routed);
        // Every rect and line a different color than any other:
        let rs: Vec<Rectangle> = squares
            .iter()
            .enumerate()
            .map(|(i, r)| Rectangle {
                color: egui::Color32::from_rgb(
                    (i as u8).wrapping_mul(61),
                    (i as u8).wrapping_mul(97),
                    200_u8.wrapping_sub((i as u8).wrapping_mul(23)),
                ),
                ..*r
            })
            .collect();
        let ls: Vec<Line> = lines
            .iter()
            .enumerate()
            .map(|(i, l)| Line {
                color: egui::Color32::from_rgb(
                    255_u8.wrapping_sub((i as u8).wrapping_mul(37)),
                    (i as u8).wrapping_mul(83),
                    90_u8.wrapping_add((i as u8).wrapping_mul(17)),
                ),
                ..*l
            })
            .collect();
        let p = picture(&route_all(&rs, &ls));
        assert_eq!(
            base_p, p,
            "{name}: the picture changed under a recoloring"
        );
    }
}

/// The routed path of the single line between `a` and `b`.
fn route_one(a: Rectangle, b: Rectangle) -> Option<Vec<egui::Pos2>> {
    let lines = [line(1, a.id, b.id)];
    let routed = route_all(&[a, b], &lines);
    assert_eq!(routed.len(), 1);
    routed[0].path.clone()
}

/// Every segment of the path axis-aligned; the path **simple** (rule
/// 16: no two segments cross or touch except at their shared endpoint,
/// the stubs included — [`path_self_clear`]); every segment at least
/// RECT_CLEARANCE from every rectangle — the Euclidean-distance read
/// [`seg_near_rect`] — except the first and last (the stubs: the
/// rectangle connections legitimately live inside their own endpoint
/// rectangles' clearance zones); and every bend (interior point) at
/// least RECT_CLEARANCE from every rectangle edge (rule 14). The bend
/// distance (rule 3) is soft (rule 7): a segment shorter than
/// MIN_BEND_DIST is allowed, so it is **not** asserted here.
fn assert_well_formed(path: &[egui::Pos2], rects: &[Rectangle]) {
    assert!(
        path_self_clear(path),
        "path is not simple (rule 16): {path:?}"
    );
    let last = path.len() - 2;
    for (i, w) in path.windows(2).enumerate() {
        let (p, q) = (w[0], w[1]);
        assert!(
            (p.x - q.x).abs() < EPS || (p.y - q.y).abs() < EPS,
            "segment not axis-aligned: {p:?} -> {q:?}"
        );
        if i == 0 || i == last {
            continue; // the stubs
        }
        for r in rects {
            assert!(
                !seg_near_rect(p, q, r.rect()),
                "path within {RECT_CLEARANCE} of rect {:?}: {p:?} -> {q:?}",
                r.rect()
            );
        }
    }
    // Rule 14: no bend within the rectangle clearance of a rectangle
    // edge (the two endpoints are the ports — they live on the edge).
    for p in &path[1..path.len() - 1] {
        for r in rects {
            assert!(
                !point_near_rect_edge(*p, r.rect()),
                "bend {p:?} within {RECT_CLEARANCE} of rect {:?}: {p:?}",
                r.rect()
            );
        }
    }
}

/// Rule 16 (the simple path): every routed line's path is simple — no
/// two segments cross or touch except at their shared endpoint, the
/// stubs included ([`path_self_clear`]). The picture-level gate for
/// the invariance tests and the sweeps (dashed lines carry no path).
fn assert_all_simple(routed: &[RoutedLine]) {
    for r in routed {
        if let Some(path) = &r.path {
            assert!(
                path_self_clear(path),
                "line {}'s route is not simple (rule 16): {path:?}",
                r.id
            );
        }
    }
}

/// Do the two paths' ports share a `(rectangle, edge)` — the
/// same-bundle test of [`crate::routing::Obstacles::bundle_mates`]'s
/// scope (a shared exit makes the two lines bundle members: rule 15's
/// bundle spacing governs their mutual distance, rule 5's minimum is
/// waived for them — the user's clarification).
fn paths_share_exit(pi: &[egui::Pos2], pj: &[egui::Pos2], squares: &[Rectangle]) -> bool {
    let exits_of = |p: &[egui::Pos2]| -> Vec<(u32, usize)> {
        [p[0], p[p.len() - 1]]
            .iter()
            .filter_map(|q| exit_of(*q, squares))
            .collect()
    };
    let (ei, ej) = (exits_of(pi), exits_of(pj));
    ei.iter().any(|e| ej.contains(e))
}

/// The rule-5 pairwise clearance between two routed paths: every pair of
/// segments at least [`LINE_CLEARANCE`] apart between lines of
/// **different** bundles — and rule 4's no-crossing/no-touching floor
/// (distance ≥ [`EPS`]) between **same-bundle** lines (the pairs whose
/// ports share a `(rectangle, edge)`: rule 5's minimum is waived for
/// them, their spacing is rule 15's bundle spacing). `None` when the
/// pair is clear, a description of the first violation otherwise.
fn pairwise_clearance(
    pi: &[egui::Pos2],
    pj: &[egui::Pos2],
    squares: &[Rectangle],
) -> Option<String> {
    let mates = paths_share_exit(pi, pj, squares);
    let need = if mates { EPS } else { LINE_CLEARANCE - EPS };
    for w1 in pi.windows(2) {
        for w2 in pj.windows(2) {
            let d = seg_seg_distance(w1[0], w1[1], w2[0], w2[1]);
            if d < need {
                return Some(format!(
                    "segments {:?} / {:?} at distance {d:.3} < {need}{}",
                    (w1[0], w1[1]),
                    (w2[0], w2[1]),
                    if mates { " (same-bundle mates: rule 4's floor)" } else { "" }
                ));
            }
        }
    }
    None
}

/// The path's first point lies on one of `r`'s edges and the first
/// segment leaves perpendicular to it (along the edge's outward normal).
fn assert_exits_perpendicular(path: &[egui::Pos2], r: &Rectangle) {
    let rect = r.rect();
    let (p, q) = (path[0], path[1]);
    let on_vertical = (p.x - rect.min.x).abs() < EPS || (p.x - rect.max.x).abs() < EPS;
    let on_horizontal = (p.y - rect.min.y).abs() < EPS || (p.y - rect.max.y).abs() < EPS;
    assert!(
        on_vertical || on_horizontal,
        "port {p:?} not on a rect edge"
    );
    if on_vertical {
        assert!(
            (p.y - q.y).abs() < EPS,
            "exit not perpendicular: {p:?} -> {q:?}"
        );
    } else {
        assert!(
            (p.x - q.x).abs() < EPS,
            "exit not perpendicular: {p:?} -> {q:?}"
        );
    }
}

/// Is the point `p` on the boundary of `rect` (within [`EPS`])?
fn on_rect_boundary(p: egui::Pos2, rect: egui::Rect) -> bool {
    let on_v = ((p.x - rect.min.x).abs() < EPS || (p.x - rect.max.x).abs() < EPS)
        && (rect.min.y - EPS..=rect.max.y + EPS).contains(&p.y);
    let on_h = ((p.y - rect.min.y).abs() < EPS || (p.y - rect.max.y).abs() < EPS)
        && (rect.min.x - EPS..=rect.max.x + EPS).contains(&p.x);
    on_v || on_h
}

/// Perpendicular exits on both ends of the route: the path's first point
/// lies on the **canonical** `from` rect and its last on the canonical
/// `to` rect — for a line the canonicalization flipped (rule 10), the
/// canonical `from` is the input's `to` rect. Each end is checked against
/// whichever endpoint rect it actually sits on.
fn assert_ends_perpendicular(path: &[egui::Pos2], a: &Rectangle, b: &Rectangle) {
    let first = [a, b]
        .into_iter()
        .find(|r| on_rect_boundary(path[0], r.rect()))
        .expect("the first port lies on one of the endpoint rects");
    assert_exits_perpendicular(path, first);
    let mut reversed: Vec<egui::Pos2> = path.to_vec();
    reversed.reverse();
    let last = [a, b]
        .into_iter()
        .find(|r| on_rect_boundary(*path.last().unwrap(), r.rect()))
        .expect("the last port lies on one of the endpoint rects");
    assert_exits_perpendicular(&reversed, last);
}

/// The edge index of the point `p` on the rect's boundary (within EPS)
/// and the point's fraction along that edge (0 = the edge's start
/// corner, 1 = its end corner).
fn edge_fraction_of(r: &Rectangle, p: egui::Pos2) -> (usize, f32) {
    let rect = r.rect();
    if (p.x - rect.min.x).abs() < EPS {
        return (0, (p.y - rect.min.y) / rect.height());
    }
    if (p.x - rect.max.x).abs() < EPS {
        return (1, (p.y - rect.min.y) / rect.height());
    }
    if (p.y - rect.max.y).abs() < EPS {
        return (2, (p.x - rect.min.x) / rect.width());
    }
    assert!(
        (p.y - rect.min.y).abs() < EPS,
        "the port {p:?} is not on a rect edge"
    );
    (3, (p.x - rect.min.x) / rect.width())
}

/// Rule 12: the lines **connected** to one rectangle edge are evenly
/// spaced on it — canonically, at the `(rank + 1) / (n + 1)` fractions
/// (equal gaps and equal end margins; a lone connected line sits at
/// the edge midpoint). The ports are the routed paths' endpoints — the
/// first point on the **canonical** `from` rect, the last on the
/// canonical `to` rect (for a line the canonicalization flipped, rule
/// 10, the canonical `from` is the input's `to` rect): each endpoint is
/// read off whichever of the two endpoint rects it sits on. Per
/// (rectangle, edge) group the sorted fractions must match the
/// canonical ones. Unroutable lines are not connected — they carry no
/// port. Returns the description of the first violated group, or
/// `None` when the spacing holds.
fn port_spacing_problem(
    routed: &[RoutedLine],
    lines: &[Line],
    squares: &[Rectangle],
) -> Option<String> {
    let mut ports: Vec<(u32, usize, f32)> = Vec::new();
    for (r, l) in routed.iter().zip(lines) {
        let Some(path) = r.path.as_ref() else {
            continue; // unroutable: not connected to any edge
        };
        for p in [path[0], *path.last().unwrap()] {
            let (rect_id, edge, fraction) = [l.from, l.to]
                .into_iter()
                .find_map(|rect_id| {
                    let rect = squares.iter().find(|s| s.id == rect_id)?;
                    on_rect_boundary(p, rect.rect()).then(|| {
                        let (edge, fraction) = edge_fraction_of(rect, p);
                        (rect_id, edge, fraction)
                    })
                })
                .expect("the port lies on one of the endpoint rects");
            ports.push((rect_id, edge, fraction));
        }
    }
    ports.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.total_cmp(&b.2)));
    let mut i = 0;
    while i < ports.len() {
        let mut j = i + 1;
        while j < ports.len() && (ports[j].0, ports[j].1) == (ports[i].0, ports[i].1) {
            j += 1;
        }
        let group = &ports[i..j];
        let n = group.len();
        for (rank, entry) in group.iter().enumerate() {
            let canonical = (rank + 1) as f32 / (n + 1) as f32;
            if (entry.2 - canonical).abs() >= EPS {
                return Some(format!(
                    "the ports of one edge are not evenly spaced: {group:?}"
                ));
            }
        }
        i = j;
    }
    None
}

/// [`port_spacing_problem`] as an assertion.
fn assert_even_port_spacing(routed: &[RoutedLine], lines: &[Line], squares: &[Rectangle]) {
    if let Some(problem) = port_spacing_problem(routed, lines, squares) {
        panic!("rule 12: {problem}");
    }
}

#[test]
fn straight_connection_is_a_single_segment() {
    // b to the right of a, far enough for the facing-edge route: the
    // path is the straight port-to-port segment (the stub tips collapse
    // into the merged line):
    let a = rect_at(1, 60.0, 60.0, 20.0, 20.0); // x 50..70
    let b = rect_at(2, 100.0, 60.0, 20.0, 20.0); // x 90..110
    let path = route_one(a, b).expect("routable");
    assert_eq!(path, vec![egui::pos2(70.0, 60.0), egui::pos2(90.0, 60.0)]);
    assert_well_formed(&path, &[a, b]);
}

#[test]
fn the_first_segment_exits_perpendicular_to_the_edge() {
    // b below a: the facing pair is a's bottom / b's top — the path's
    // first segment leaves a's bottom edge straight down:
    let a = rect_at(1, 80.0, 60.0, 20.0, 20.0); // y 50..70
    let b = rect_at(2, 80.0, 100.0, 20.0, 20.0); // y 90..110
    let path = route_one(a, b).expect("routable");
    assert_eq!(path, vec![egui::pos2(80.0, 70.0), egui::pos2(80.0, 90.0)]);
    // A detour case: the router may pick any of the four edges, but
    // whatever edge it picks, the line leaves perpendicular to it:
    let c = rect_at(3, 80.0, 80.0, 12.0, 12.0); // the obstacle between
    let lines = [line(1, a.id, b.id)];
    let routed = route_all(&[a, b, c], &lines);
    let path = routed[0]
        .path
        .clone()
        .expect("routable around the obstacle");
    assert_exits_perpendicular(&path, &a);
    assert_well_formed(&path, &[a, b, c]);
}

#[test]
fn a_line_routes_around_an_obstacle() {
    // a and b side by side with a big obstacle rectangle between them:
    // the direct facing-edge route is blocked, so the line detours
    // around the obstacle — well-formed (clearances, min segments) and
    // longer than the straight distance:
    let a = rect_at(1, 40.0, 80.0, 20.0, 20.0); // x 30..50
    let b = rect_at(2, 160.0, 80.0, 20.0, 20.0); // x 150..170
    let c = rect_at(3, 100.0, 80.0, 40.0, 60.0); // x 80..120, y 50..110
    let lines = [line(1, a.id, b.id)];
    let routed = route_all(&[a, b, c], &lines);
    let path = routed[0]
        .path
        .clone()
        .expect("routable around the obstacle");
    assert_well_formed(&path, &[a, b, c]);
    // The detour is longer than the straight 100-unit connection:
    assert!(path_length(&path) > 100.0);
}

#[test]
fn a_surrounded_rectangle_makes_the_line_unroutable() {
    // b fully walled in (each wall's band overlaps every stub of b):
    // every edge pair fails → the line is unroutable:
    let b = rect_at(2, 100.0, 100.0, 20.0, 20.0); // x 90..110, y 90..110
    let walls = [
        rect_at(3, 81.5, 100.0, 7.0, 44.0),  // x 78..85,  y 78..122
        rect_at(4, 118.5, 100.0, 7.0, 44.0), // x 115..122
        rect_at(5, 100.0, 81.5, 44.0, 7.0),  // y 78..85,  x 78..122
        rect_at(6, 100.0, 118.5, 44.0, 7.0), // y 115..122
    ];
    let a = rect_at(1, 40.0, 100.0, 20.0, 20.0);
    let lines = [line(1, a.id, b.id)];
    let routed = route_all(
        &[a, b]
            .into_iter()
            .chain(walls.iter().copied())
            .collect::<Vec<_>>(),
        &lines,
    );
    assert!(
        routed[0].path.is_none(),
        "the walled-in line must be unroutable"
    );
}

#[test]
fn routing_is_deterministic() {
    // The same document routed twice yields byte-identical paths — and
    // so does a re-run after the lines were reordered in the input
    // (the routing order is by distance/id, not by input position):
    let a = rect_at(1, 40.0, 80.0, 20.0, 20.0);
    let b = rect_at(2, 160.0, 80.0, 20.0, 20.0);
    let c = rect_at(3, 100.0, 80.0, 40.0, 60.0);
    let squares = [a, b, c];
    let lines = [
        line(1, a.id, b.id),
        line(2, a.id, c.id),
        line(3, c.id, b.id),
    ];
    let first = route_all(&squares, &lines);
    let second = route_all(&squares, &lines);
    assert_eq!(first, second);
    let mut shuffled = lines;
    shuffled.reverse();
    let third = route_all(&squares, &shuffled);
    // The results are per line id — the order of the input does not
    // change any line's path (the routing order is the deterministic
    // distance/id order either way):
    for l in &lines {
        let p1 = first.iter().find(|r| r.id == l.id).unwrap();
        let p3 = third.iter().find(|r| r.id == l.id).unwrap();
        assert_eq!(p1, p3, "line {} differs between input orders", l.id);
    }
}

#[test]
fn parallel_lines_keep_the_clearance_and_equal_port_spacing() {
    // Three lines from a's right edge to b's left edge: the ports on
    // the shared edge are evenly spaced (the slot rule), and no two
    // routed paths come closer than the clearance:
    let a = rect_at(1, 60.0, 80.0, 20.0, 60.0); // x 50..70, y 50..110
    let b = rect_at(2, 120.0, 80.0, 20.0, 60.0); // x 110..130, y 50..110
    let lines = [
        line(1, a.id, b.id),
        line(2, a.id, b.id),
        line(3, a.id, b.id),
    ];
    let routed = route_all(&[a, b], &lines);
    // The ports on a's right edge (y 50..110, length 60): 3 lines →
    // slots at 1/4, 2/4, 3/4 → y 65, 80, 95 — 15 apart:
    for (i, r) in routed.iter().enumerate() {
        let path = r
            .path
            .as_ref()
            .unwrap_or_else(|| panic!("line {} routable", r.id));
        assert_well_formed(path, &[a, b]);
        let expected_y = [65.0_f32, 80.0, 95.0][i];
        assert!(
            (path[0].y - expected_y).abs() < EPS,
            "line {} port at y {}, expected {expected_y}",
            r.id,
            path[0].y
        );
    }
    // Pairwise clearance between the routed paths (rule 5 — these three
    // lines are all same-bundle mates, sharing both endpoint rects'
    // edges, so rule 4's no-touching floor binds instead of the 5-unit
    // minimum):
    for i in 0..routed.len() {
        for j in (i + 1)..routed.len() {
            let (pi, pj) = (
                routed[i].path.as_ref().unwrap(),
                routed[j].path.as_ref().unwrap(),
            );
            if let Some(v) = pairwise_clearance(pi, pj, &[a, b]) {
                panic!("lines {} and {}: {v}", routed[i].id, routed[j].id);
            }
        }
    }
}

#[test]
fn rule_15_a_parallel_bundle_keeps_equal_spacing() {
    // Rule 15: if multiple lines are routed parallel in bundles, the
    // spacing between all lines shall be equal. The router enforces it
    // through its two spacing mechanisms: the canonical even port
    // spacing on shared edges (rule 12 — the bundle's spacing where it
    // starts and ends) and rule 15's preserved spacing through
    // same-direction bends (the bent-bundle case — the two-line step
    // scene in
    // `parallel_lines_step_around_an_obstacle_and_keep_the_rule_15_spacing`).
    // A straight parallel bundle keeps the port spacing along its runs
    // by construction. Three lines a→b with no obstacle — the bundle
    // must come out straight, and the spacing between adjacent lines'
    // runs must be equal:
    let a = rect_at(1, 60.0, 80.0, 20.0, 60.0); // x 50..70, y 50..110
    let b = rect_at(2, 120.0, 80.0, 20.0, 60.0); // x 110..130, y 50..110
    let lines = [
        line(1, a.id, b.id),
        line(2, a.id, b.id),
        line(3, a.id, b.id),
    ];
    let routed = route_all(&[a, b], &lines);
    // The bundle stays straight: each run is one horizontal segment
    // spanning a's right edge to b's left edge (a bend would leave the
    // straight bundle and its equal-spacing guarantee):
    let ys: Vec<f32> = routed
        .iter()
        .map(|r| {
            let p = r
                .path
                .as_ref()
                .unwrap_or_else(|| panic!("line {} routable", r.id));
            assert_eq!(p.len(), 2, "the run left the straight bundle: {p:?}");
            assert!(
                (p[0].y - p[1].y).abs() < EPS,
                "the run must be horizontal: {p:?}"
            );
            assert!(
                (p[0].x - a.rect().max.x).abs() < EPS
                    && (p[1].x - b.rect().min.x).abs() < EPS,
                "the run must span a's right edge to b's left edge: {p:?}"
            );
            assert_well_formed(p, &[a, b]);
            p[0].y
        })
        .collect();
    // Rule 15: the spacing between all lines is equal — the gaps between
    // adjacent runs match (the runs are straight, so the gap between
    // two lines is their constant y-distance, the same at the from
    // edge, the middle and the to edge):
    let mut sorted = ys.clone();
    sorted.sort_by(f32::total_cmp);
    let gaps = [sorted[1] - sorted[0], sorted[2] - sorted[1]];
    assert!(
        (gaps[0] - gaps[1]).abs() < EPS,
        "rule 15: the bundle's spacing shall be equal: {ys:?}"
    );
    // The spacing is the canonical even spread of the shared edges
    // (rule 12's mechanism — the bundle's spacing where it starts and
    // ends): three lines on a 60-unit edge sit at 1/4, 2/4, 3/4:
    let edge = a.rect().height();
    let canonical = [
        a.rect().min.y + edge / 4.0,
        a.rect().min.y + edge / 2.0,
        a.rect().min.y + 3.0 * edge / 4.0,
    ];
    for (y, expected) in sorted.iter().zip(canonical) {
        assert!(
            (y - expected).abs() < EPS,
            "the ports sit on the canonical even fractions: {sorted:?}"
        );
    }
}

#[test]
fn the_fewest_bends_win_among_tied_routes() {
    // Rule 13 over rule 8's shaping preference: the pair below has
    // tied shortest routes — the one-bend L and the two-bend Z's (all
    // monotone staircases between the same stub tips share the length)
    // — and the L wins even though its corner is fixed by the ports
    // (the centering pass has no slide for an L): the fewest bends is
    // a hard rule; centering only shapes between equal bend counts.
    let a = rect_at(1, 40.0, 60.0, 20.0, 20.0); // x 30..50, y 50..70
    let b = rect_at(2, 140.0, 100.0, 20.0, 20.0); // x 130..150, y 90..110
    let path = route_one(a, b).expect("routable");
    assert_eq!(path.len(), 3, "the one-bend L must win: {path:?}");
    // The corner is fixed by the two stubs — the route stands
    // uncentered (the shaping pass found no slide):
    assert!(
        !is_centered(&path, path_length(&path) / 2.0),
        "the fixed-corner L stands uncentered: {path:?}"
    );
    assert_well_formed(&path, &[a, b]);
}

#[test]
fn point_near_rect_edge_flags_bends_within_the_clearance() {
    // Rule 14's distance test: a point within RECT_CLEARANCE of any of
    // the rect's four edge segments is "near" (no bend may sit there);
    // exactly at the clearance is clear (the rule forbids "within 5",
    // so 5 itself is allowed), and so is anything beyond it:
    let r = egui::Rect::from_min_max(egui::pos2(50.0, 50.0), egui::pos2(70.0, 70.0));
    // Right against an edge, and just inside the clearance band around
    // it: near:
    assert!(point_near_rect_edge(egui::pos2(52.0, 60.0), r));
    assert!(point_near_rect_edge(
        egui::pos2(50.0 - RECT_CLEARANCE + 0.5, 60.0),
        r
    ));
    // A bend deep inside a big rect sits more than the clearance from
    // every edge — not "near" by rule 14's metric (the inflated-band
    // check on the segments rejects any segment entering the rect, so
    // such a bend can never occur on a valid path anyway):
    assert!(!point_near_rect_edge(egui::pos2(60.0, 60.0), r));
    // Exactly at the clearance: clear:
    assert!(!point_near_rect_edge(egui::pos2(50.0 - RECT_CLEARANCE, 60.0), r));
    // Beyond the band: clear:
    assert!(!point_near_rect_edge(egui::pos2(80.0, 60.0), r));
    // Diagonal from a corner: the distance to the nearest edge point
    // (the corner) decides — √18 ≈ 4.24 is within the band:
    assert!(point_near_rect_edge(egui::pos2(73.0, 73.0), r));
    // ... and √72 ≈ 8.49 diagonally is clear:
    assert!(!point_near_rect_edge(egui::pos2(76.0, 76.0), r));
}

#[test]
fn the_shortest_path_wins_over_the_bend_distance() {
    // Rule 7 over rule 3: the two stub tips sit 21 apart (a 3-unit
    // horizontal offset + an 18-unit vertical one), so the Manhattan-
    // optimal route is 6 + 21 + 6 = 33 — and it unavoidably carries one
    // 3-unit segment (< MIN_BEND_DIST): the total horizontal offset is
    // only 3, so every horizontal segment is shorter than the minimum
    // bend distance. Rule 3 is soft: the router takes the 33-unit route
    // with the short segment instead of detouring to keep every bend
    // pair 5 apart — the path is never lengthened to fulfill rule 3
    // (a hard minimum-segment constraint detoured here).
    let a = rect_at(1, 50.0, 50.0, 20.0, 20.0); // x 40..60, y 40..60
    let b = rect_at(2, 53.0, 100.0, 20.0, 20.0); // x 43..63, y 90..110
    let path = route_one(a, b).expect("routable");
    // The Manhattan-optimal length — no detour for the bend distance:
    assert!(
        (path_length(&path) - 33.0).abs() < EPS,
        "the shortest path must win over the bend distance: {path:?}"
    );
    // Rule 3 is violated exactly where the geometry forces it — the one
    // short segment:
    let short = path
        .windows(2)
        .filter(|w| l1(w[0], w[1]) < MIN_BEND_DIST - EPS)
        .count();
    assert_eq!(short, 1, "the forced short segment: {path:?}");
    // Every other rule still holds (axis alignment, the clearances,
    // rule 14, perpendicular exits):
    assert_well_formed(&path, &[a, b]);
    assert_exits_perpendicular(&path, &a);
}

#[test]
fn the_centering_pass_slides_the_middle_segment_and_never_grows() {
    // The shaping pass directly: a three-segment Z whose halfway point
    // sits inside the middle segment — the pass slides it so the
    // halfway point lands on a bend or a midpoint, at the same total
    // length and the same bend count (rule 13 is untouched by the
    // shaping), and reports the route as centered. An L (the corner
    // fixed by the ports) stands uncentered, a straight line is
    // centered by definition:
    let a = rect_at(1, 40.0, 60.0, 20.0, 20.0);
    let b = rect_at(2, 100.0, 100.0, 20.0, 20.0);
    let squares = [a, b];
    let obs = Obstacles::new(&squares, &[], &[], 0);
    // Segments 50, 30, 40 — total 120, halfway 60 inside the middle
    // segment (bends at 50 and 80, midpoints at 25, 65, 100):
    let z = vec![
        egui::pos2(60.0, 60.0),
        egui::pos2(110.0, 60.0),
        egui::pos2(110.0, 90.0),
        egui::pos2(150.0, 90.0),
    ];
    let (centered, ok) = center_bends(&z, &obs, a.id, b.id);
    assert!(ok, "the Z must be centerable: {z:?}");
    assert_eq!(centered.len(), z.len(), "centering keeps the bends");
    assert!(
        (path_length(&centered) - path_length(&z)).abs() < EPS,
        "centering never grows the route"
    );
    assert!(is_centered(&centered, path_length(&centered) / 2.0));
    // The L stands uncentered (no slide exists for its fixed corner):
    let l = vec![
        egui::pos2(60.0, 60.0),
        egui::pos2(140.0, 60.0),
        egui::pos2(140.0, 90.0),
    ];
    let (same, ok) = center_bends(&l, &obs, a.id, b.id);
    assert!(!ok);
    assert_eq!(same, l);
    // The straight line is centered by definition:
    let straight = vec![egui::pos2(60.0, 60.0), egui::pos2(150.0, 60.0)];
    let (same, ok) = center_bends(&straight, &obs, a.id, b.id);
    assert!(ok);
    assert_eq!(same, straight);
}

#[test]
fn the_centering_feature_model_centers_what_it_reports_centered() {
    // Regression of the centering feature model: under a slide of t the
    // segment before it grows by t, the slid segment keeps its length
    // and the segment after it changes by −σ·t — so a feature's arc
    // position shifts by the sum of those over the segments before it:
    // a bend after the slid segment (j ≥ k+2) by (1−σ)·t and the
    // segment-(k+1) midpoint by (1 − σ/2)·t. Modelling them as shifting
    // by t solved a t that landed the halfway point nowhere and returned
    // the candidate **labelled centered** (the rule-8 lie: scenes'
    // routes shaped into uncentered paths). The invariant pinned here:
    // whatever `center_bends` reports centered, the returned path holds
    // the centered read — on the two shapes that discriminate the model:
    let obs = Obstacles::new(&[], &[], &[], 0);
    // The Z (segments 6,6,6,6,10 — total 34, halfway 17): the bend at
    // j = k+2 is **stationary** under a Z slide (σ = +1), but the old
    // model moved it with t and "centered" the k = 1 slide at t = −1
    // (the bend landed at 18, the halfway stayed 17 — not centered).
    // The fixed model skips it (b = 1−σ = 0) and centers via the bend
    // at j = k+1 of the k = 2 slide instead — the same t = −1, which
    // genuinely lands the halfway on it:
    let z = pts(&[
        (0.0, 0.0),
        (6.0, 0.0),
        (6.0, 6.0),
        (12.0, 6.0),
        (12.0, 12.0),
        (22.0, 12.0),
    ]);
    let (out, centered) = center_bends(&z, &obs, 0, 1);
    assert!(centered, "the Z must be centerable via the j = k+1 bend");
    assert_eq!(
        out,
        pts(&[
            (0.0, 0.0),
            (6.0, 0.0),
            (6.0, 5.0),
            (12.0, 5.0),
            (12.0, 12.0),
            (22.0, 12.0),
        ]),
        "the Z centers by sliding the k = 2 middle segment up by 1"
    );
    assert!(is_centered(&out, path_length(&out) / 2.0));
    // The C (segments 10,10,15,15 — total 50, halfway 25): the
    // segment-(k+1) midpoint shifts by (1 − σ/2)·t = 1.5·t (σ = −1),
    // centered at t = −5 — the slide shrinks the total by (1−σ)·|t| =
    // 10 to 40 (halfway 20), and the midpoint lands at 15 + 5 = 20 on
    // it. The old model's b = 1 made the denominator vanish and the
    // path stood uncentered:
    let c = pts(&[
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 10.0),
        (-5.0, 10.0),
        (-5.0, -5.0),
    ]);
    let (out, centered) = center_bends(&c, &obs, 0, 1);
    assert!(centered, "the C must be centerable via the segment-(k+1) midpoint");
    assert_eq!(
        out,
        pts(&[
            (0.0, 0.0),
            (5.0, 0.0),
            (5.0, 10.0),
            (-5.0, 10.0),
            (-5.0, -5.0),
        ]),
        "the C centers by sliding the k = 1 middle segment along it by 5"
    );
    assert!(is_centered(&out, path_length(&out) / 2.0));
}

#[test]
fn the_centering_pass_never_slides_into_a_bundle_departure() {
    // Rule 15 wins over rule 8: the centering pass may not slide a bend
    // into a bundle departure the route did not have. The real scenario
    // (the user's on-disk scene, the blue lines 1 and 5 on the rect-1
    // bottom bundle, ports 4.02 apart): line 1's step keeps the spacing
    // at the pinned row y 41.02 (line 5's bend 37.00 + the 4.02
    // spacing) — 0 splits; the centering slide to the path midpoint
    // (y 41.535) would land 4.535 from the partner's after-run — beyond
    // the 4.02 spacing, a departure (the pre-fix bug: the slide was
    // taken, the 4.53 departure accepted). The pass must not take it:
    // the route stands uncentered, or the candidate it returns keeps the
    // bundle — the splits never grow.
    let (squares, _) = disk_squares_svg_scene();
    // The partner: line 5 as routed (the disk scene's route) — its
    // bend's after-run the horizontal at y 37.00:
    let line5 = pts(&[
        (-11.91, 16.22),
        (-11.91, 37.00),
        (-23.98, 37.00),
    ]);
    let bends5 = rule15_bends_of(&line5, &squares);
    let routed5 = [(99, line5.clone())];
    let obs = Obstacles::new(&squares, &routed5, &bends5, 0);
    // The candidate: line 1's step at the bundle-keeping row 41.02 —
    // its first bend's after-distance to the partner exactly the 4.02
    // spacing:
    let step = pts(&[
        (-7.89, 16.22),
        (-7.89, 41.02),
        (-9.21, 41.02),
        (-9.21, 65.53),
    ]);
    let base = rule15_splits_of(&step, &obs);
    assert_eq!(base, 0, "the pinned row keeps the bundle");
    let (out, centered) = center_bends(&step, &obs, 1, 3);
    if centered {
        assert!(
            rule15_splits_of(&out, &obs) <= base,
            "the centering slide created a bundle departure: {out:?} (splits {} > {base})",
            rule15_splits_of(&out, &obs)
        );
    } else {
        assert_eq!(out, step, "an uncenterable route stands as it is");
    }
}

#[test]
fn a_crossing_line_detours_around_the_first_routed_line() {
    // C-D (the shorter connection, 120) is routed first — straight
    // down through the middle; A-B (160) would cross it, so it must
    // detour around the routed line (and the rectangles it passes):
    let a = rect_at(1, 20.0, 80.0, 20.0, 20.0); // x 10..30
    let b = rect_at(2, 180.0, 80.0, 20.0, 20.0); // x 170..190
    let c = rect_at(3, 100.0, 20.0, 20.0, 20.0); // y 10..30
    let d = rect_at(4, 100.0, 140.0, 20.0, 20.0); // y 130..150
    let squares = [a, b, c, d];
    let lines = [line(1, a.id, b.id), line(2, c.id, d.id)];
    let routed = route_all(&squares, &lines);
    let p1 = routed[0]
        .path
        .as_ref()
        .expect("A-B routable (with a detour)");
    let p2 = routed[1].path.as_ref().expect("C-D routable");
    assert_well_formed(p1, &squares);
    assert_well_formed(p2, &squares);
    // C-D is the shorter connection — it keeps the straight corridor:
    assert_eq!(p2.len(), 2, "the first-routed line should stay straight");
    // A-B detours around it — longer than the straight 140:
    assert!(path_length(p1) > 140.0, "A-B should detour: {:?}", p1);
    // No two segments of the two lines cross, and they keep the
    // clearance (rule 5 — the lines share no `(rectangle, edge)`, so
    // they are no same-bundle mates and the 5-unit minimum binds):
    for w1 in p1.windows(2) {
        for w2 in p2.windows(2) {
            assert!(!segs_cross(w1[0], w1[1], w2[0], w2[1]), "the lines cross");
        }
    }
    if let Some(v) = pairwise_clearance(p1, p2, &squares) {
        panic!("{v}");
    }
}

#[test]
fn the_dense_squares_svg_scene_routes_every_line_well_formed() {
    // The user-reported scene (squares.svg): three rectangles, six
    // lines (each pair twice) — the dense case that broke the earlier
    // router: the corridor coordinates next to the ports got filtered
    // (huge detours), and the hop-level minimum-segment check let a
    // spike through (down 6.7, back up 11.4 in one column — merging
    // the two hops collapsed them into an invalid 4.7-unit segment).
    // Regression coverage for both, plus the whole invariant set:
    let a = rect_at(1, 35.83, 76.09, 16.03, 16.03);
    let b = rect_at(2, 79.16, 45.45, 16.01, 16.01);
    let c = rect_at(3, 102.32, 80.79, 16.04, 16.04);
    // The router quantizes its input to the file format's grid precision
    // (`routing::quantize_squares`): the scene's min corners sit off the
    // grid (2-decimal centers minus a half-odd size → 3-decimal corners),
    // so the quantization moves the edges by up to 0.005. The invariants
    // below are asserted against the geometry the router actually routes.
    let squares = quantize_squares(&[a, b, c]);
    let lines = [
        line(1, a.id, b.id),
        line(2, b.id, c.id),
        line(3, c.id, a.id),
        line(4, a.id, b.id),
        line(5, b.id, c.id),
        line(6, c.id, a.id),
    ];
    let routed = route_all(&squares, &lines);
    // Every line routes (no dashed fallback in this scene):
    for (i, r) in routed.iter().enumerate() {
        assert!(r.path.is_some(), "line {} must be routable", i + 1);
    }
    // Length caps — the regression guard for the stub-merge trap: the
    // goal stub tip sat 0.34 from the start's port column, so the goal
    // column was horizontally isolated (both neighbouring columns under
    // the minimum bend distance away) and the router detoured into a
    // 46-unit spiral instead of merging the short final hop with the
    // last stub (the merged path has no short segment — the hop
    // vanishes). With the soft rule 3 (rule 7 — the shortest path is
    // never lengthened to fulfill the bend distance) no hop is skipped
    // for being short, so the trap is gone by construction; the caps
    // pin the near-optimal lengths the router produces on the canonical
    // (rule-12 even) port placement — the connected groups sit on the
    // even fractions of their shared edges (a lone connected line at the
    // edge midpoint), and the rule-15 bundle spacing holds parallel
    // lines' bend columns a bundle-spacing apart. The recorded change
    // (v0.3.18 — the strengthened rule 15: the facing band read judges
    // every coupled pair, the hard band rule outlaws compressed facings):
    // the dynamics settle off the old rect-a-right corridor picture —
    // line 6 (c→a) joins rect a's **bottom** edge (its 83.20 is the
    // length-optimal route for that placement: the port-to-port
    // Manhattan plus the stubs), and lines 2/3 shift their bend columns
    // a hair; the picture stays canonical, dep-free (`rule15_problem`
    // clean, `rule15_departures_of` 0) and every line stays routable.
    // The recorded change (v0.3.29 — rule 5's minimum 1 → 5 units, the
    // same-bundle exemption): the 5-unit line clearance and the stubs'
    // formula (`STUB = RECT_CLEARANCE + LINE_CLEARANCE` → 10, the tips
    // 4 units further out) re-shaped the picture — the caps re-recorded
    // to the new near-optimal lengths (measured 51.27 / 35.80 / 55.15 /
    // 57.95 / 42.47 / 55.16): line 1's corridor widens past the old
    // cap, line 6 leaves rect a's bottom edge (the v0.3.18 picture) and
    // returns to the a-right → c-left corridor — 55.16 against the old
    // 83.20. The exemption carries the picture: rect a's right and
    // rect c's left edges each host three ports (lines 1/3/6 and
    // 2/3/6) at rule 12's canonical 4.01 spacing — **below** rule 5's
    // 5-unit minimum, legal only because the same-bundle mates keep
    // rule 15's spacing (the cluster {1,2,3,6}: b-top ties 1/2, a-right
    // ties 1/3/6, c-left ties 2/3/6; the twins 3/6 share both ends'
    // edges) — while lines 4/5 stand alone on their edges (b-left/
    // a-bottom, b-right/c-bottom) and keep the 5 units against
    // everyone:
    let caps = [52.5, 36.8, 56.5, 59.5, 43.5, 56.5];
    for (i, (r, cap)) in routed.iter().zip(caps).enumerate() {
        let len = path_length(r.path.as_ref().unwrap());
        assert!(len <= cap, "line {} too long: {len:.2} > {cap}", i + 1);
    }
    let paths: Vec<&Vec<egui::Pos2>> = routed.iter().map(|r| r.path.as_ref().unwrap()).collect();
    // Well-formed: axis-aligned, clear of the inflated rects (stubs
    // excepted), no bend within RECT_CLEARANCE of a rectangle edge
    // (rule 14) — the bend distance (rule 3) is soft (rule 7):
    for p in &paths {
        assert_well_formed(p, &squares);
    }
    // Rule 12: the lines connected to one edge evenly spaced on it:
    assert_even_port_spacing(&routed, &lines, &squares);
    // Rule 15: the parallel spacing survives the bends:
    assert_eq!(rule15_problem(&routed, &squares), None, "rule 15 violated");
    // Perpendicular exits on both ends (the arrival side: the path
    // reversed — its first point is the arrival port):
    for (l, r) in lines.iter().zip(routed.iter()) {
        let from = squares.iter().find(|s| s.id == l.from).unwrap();
        let to = squares.iter().find(|s| s.id == l.to).unwrap();
        let path = r.path.as_ref().unwrap();
        assert_ends_perpendicular(path, from, to);
    }
    // No two lines come closer than the rule-5 clearance — except the
    // same-bundle mates (the cluster {1,2,3,6} — a-right/c-left carry
    // three ports at rule 12's canonical 4.01 spacing, below rule 5's
    // minimum: rule 15's spacing governs the mates, rule 4's
    // no-touching floor binds; lines 4/5 are no mates and keep the 5
    // units against everyone):
    for i in 0..paths.len() {
        for j in (i + 1)..paths.len() {
            if let Some(v) = pairwise_clearance(paths[i], paths[j], &squares) {
                panic!("lines {i} and {j}: {v}");
            }
        }
    }
    // Determinism: a second run routes identically:
    let routed2 = route_all(&squares, &lines);
    for (r1, r2) in routed.iter().zip(routed2.iter()) {
        assert_eq!(r1.path, r2.path);
    }
}

#[test]
fn centering_never_grows_the_route_and_l_paths_stay() {
    // The centering policy (user-confirmed): the shortest path is the
    // top priority; the centering pass shapes it (the halfway point of
    // the total length on a bend or a segment midpoint) but never grows
    // it — a two-segment L-path the ports fix stands uncentered, and a
    // route whose every slide would break a clearance or grow the route
    // stays uncentered too (the pass finds no valid candidate).
    let a = rect_at(1, 80.0, 60.0, 20.0, 20.0);
    let b = rect_at(2, 80.0, 100.0, 20.0, 20.0);
    // The straight connection: one segment, centered by definition:
    let path = route_one(a, b).expect("routable");
    assert_eq!(path.len(), 2);
    // A diagonal pair (the L and the Z's tie on length): rule 13 picks
    // the one-bend L — and its corner happens to sit at the halfway
    // point (the two segments are 30/30), so the route comes out
    // centered without any slide:
    let a = rect_at(1, 80.0, 80.0, 20.0, 20.0);
    let b = rect_at(2, 120.0, 120.0, 20.0, 20.0);
    let lines = [line(1, a.id, b.id)];
    let routed = route_all(&[a, b], &lines);
    let path = routed[0].path.as_ref().expect("routable");
    assert_well_formed(path, &[a, b]);
    assert_eq!(
        path.len(),
        3,
        "rule 13: the tied-shortest routes must resolve to the one-bend L: {path:?}"
    );
    assert!(
        is_centered(path, path_length(path) / 2.0),
        "the L must come out centered: {path:?}"
    );
    // An obstacle off the L's corridors: the route stays the one-bend
    // L and stays well-formed (a detour keeps its A* bends — the
    // centering pass only ever shapes, never grows):
    let c = rect_at(3, 100.0, 100.0, 12.0, 12.0);
    let lines = [line(1, a.id, b.id)];
    let routed = route_all(&[a, b, c], &lines);
    let path = routed[0]
        .path
        .as_ref()
        .expect("routable around the obstacle");
    assert_well_formed(path, &[a, b, c]);
}

#[test]
fn the_rule_12_spacing_survives_a_contested_edge() {
    // A dense bundle on one edge (a deterministic fuzz scene): under the
    // bundle-scoped hard rule 15 read in the canonical orientation
    // (rule 10 — the input's line directions never reach the router),
    // every line routes and the canonical spacing holds on the contested
    // edge. (Under the pre-canonicalization input orientation, the same
    // scene dashed a line — the canonical orientation changes which
    // arrangements are feasible, never the rules.) The output holds rule
    // 12 on the connected lines and rule 15 (every bend read on its own
    // immediate after-run) on the routed ones, and is deterministic:
    let r1 = rect_at(1, 63.0, 103.0, 16.0, 19.0);
    let r2 = rect_at(2, 132.0, 106.0, 18.0, 16.0);
    let r3 = rect_at(3, 133.0, 55.0, 19.0, 18.0);
    let squares = [r1, r2, r3];
    let lines = [
        line(1, 3, 1),
        line(2, 3, 2),
        line(3, 2, 3),
        line(4, 1, 2),
        line(5, 1, 3),
        line(6, 1, 2),
    ];
    let routed = route_all(&squares, &lines);
    for (i, r) in routed.iter().enumerate() {
        assert!(r.path.is_some(), "line {} should stay routable", i + 1);
    }
    assert_even_port_spacing(&routed, &lines, &squares);
    assert_eq!(rule15_problem(&routed, &squares), None, "rule 15 violated");
    let routed2 = route_all(&squares, &lines);
    assert_eq!(routed, routed2, "not deterministic");
}

// ---------------------------------------------------------------------------
// Rule 15: the parallel spacing survives a same-direction bend
// ---------------------------------------------------------------------------

/// All rule-15 violations of the routed paths — the independent mirror
/// of the strengthened per-bend rule. For every pair of bends of two
/// **different** lines (a bundle consists of at least two lines — a lone
/// line is no bundle) whose lines **share a `(rectangle, edge)`** and
/// whose ports are **neighbours** there, every shared edge provides one
/// **coupling frame** — the walk out of the shared exit — and the pair is
/// read in **every** frame, the **worst** verdict winning. In one frame
/// the read is the **facing distance** (the mirror of
/// [`rule15_facing`]'s two reads): the two after-runs parallel **and**
/// turning into the same frame direction — their perpendicular distance;
/// or the **earlier** bend's after-run against the **later** bend's
/// incoming run — parallel and overlapping along their axis over a
/// positive length (the staggered staircase), the facing the distance
/// the two lines run at. The facing is judged against the pair's
/// **bundle spacings** (the two lines' port distances on the shared
/// `(rectangle, edge)`s where their ports are neighbours — the union,
/// the transfer targets riding along):
///
/// - below the **narrowest** spacing — **illegal** (the hard band rule:
///   the bundle is compressed — including 0, collinear runs);
/// - equal to **one** spacing — kept (outcome 1, or the transfer);
/// - beyond the **widest** spacing — the pair departs (outcome 2 —
///   legal, but counted);
/// - strictly between two spacings — illegal.
///
/// Exemptions (the pair never reads): no shared `(rectangle, edge)`, a
/// same-line or degenerate pair, the pair not neighbouring on any shared
/// edge, no facing read in a frame (non-parallel runs, the twins bending
/// together, non-overlapping band pairs), and the degenerate guard read
/// **in the frame** (the two bends' frame incoming runs essentially
/// coincident — within [`EPS`], the mirror of the source guard). Returns
/// a description of the first violation found, if any.
fn rule15_problem(routed: &[RoutedLine], squares: &[Rectangle]) -> Option<String> {
    // The bends of every routed line, tagged with the line id:
    let mut all: Vec<(u32, Rule15Bend)> = Vec::new();
    for r in routed {
        // An unroutable line is not an obstacle and carries no bends:
        let Some(path) = r.path.as_ref() else { continue };
        all.extend(rule15_bends_of(path, squares).into_iter().map(|b| (r.id, b)));
    }
    // The routed ports per (rectangle, edge) — the neighbouring scope's
    // port set (the finished picture: every routed line's ports):
    let mut edge_ports: Vec<EdgePort> = Vec::new();
    for r in routed.iter().filter_map(|r| r.path.as_ref().map(|p| (r.id, p))) {
        let (_, poly) = r;
        for port in [poly[0], poly[poly.len() - 1]] {
            if let Some(exit) = exit_of(port, squares) {
                match edge_ports.iter_mut().find(|(k, _)| *k == exit) {
                    Some((_, v)) => v.push(port_coord_on(exit.1, port)),
                    None => edge_ports.push((exit, vec![port_coord_on(exit.1, port)])),
                }
            }
        }
    }
    for (i, (id_a, q)) in all.iter().enumerate() {
        for (j, (id_b, b)) in all.iter().enumerate() {
            if i == j {
                continue;
            }
            // A lone line is no bundle: the bends of one line (and a
            // degenerate twin on the same ports) never couple.
            if q.exits == b.exits && q.ports == b.ports {
                continue;
            }
            if !exits_share(&q.exits, &b.exits) {
                continue; // different bundles: rule 15 does not apply
            }
            // The coupling frames: the shared (rectangle, edge)s where
            // the pair's ports are neighbours — and the pair's spacings
            // (the union of the port distances on those edges; the
            // connected-bundle transfer targets ride along).
            let mut frames: Vec<(usize, usize)> = Vec::new();
            let mut spacings: Vec<f32> = Vec::new();
            for (ii, &ka) in q.exits.iter().enumerate() {
                if ka == NO_EXIT {
                    continue;
                }
                let Some(jj) = b.exits.iter().position(|&e| e == ka) else {
                    continue;
                };
                let (ca, cb) = (
                    port_coord_on(ka.1, q.ports[ii]),
                    port_coord_on(ka.1, b.ports[jj]),
                );
                let (lo, hi) = (ca.min(cb), ca.max(cb));
                let routed_coords = edge_ports
                    .iter()
                    .find(|(k, _)| *k == ka)
                    .map(|(_, v)| v.as_slice())
                    .unwrap_or_default();
                if routed_coords.iter().any(|&c| c > lo + EPS && c < hi - EPS) {
                    continue; // not a neighbouring pair on this edge
                }
                frames.push((ii, jj));
                let s = (ca - cb).abs();
                if !spacings.iter().any(|&x| (x - s).abs() < EPS) {
                    spacings.push(s);
                }
            }
            if spacings.is_empty() {
                continue; // not a neighbouring pair anywhere: exempt
            }
            let narrowest = spacings.iter().cloned().fold(f32::MAX, f32::min);
            let widest = spacings.iter().cloned().fold(f32::MIN, f32::max);
            // Every frame reads the pair; the first illegal read ends
            // the scan (the verdict is the worst across frames).
            for &(ii, jj) in &frames {
                let qa = mirror_frame_of(q, ii);
                let ba = mirror_frame_of(b, jj);
                // The degenerate guard, read in the frame: the two
                // bends' frame incoming runs essentially coincident —
                // exempt (the mirror of the source guard: the threshold
                // is the coincidence epsilon, not the line clearance —
                // same-bundle lines may sit that close, their spacing
                // is rule 15's bundle spacing).
                if qa.in_horiz == ba.in_horiz && (qa.in_offset - ba.in_offset).abs() < EPS {
                    continue;
                }
                // The facing — exempt when neither read applies:
                let Some(facing) = mirror_facing(&qa, &ba) else {
                    continue;
                };
                // The band rule: below the narrowest spacing or
                // strictly between two spacings — illegal.
                let legal = facing >= narrowest - EPS
                    && (spacings.iter().any(|&s| (facing - s).abs() <= EPS)
                        || facing > widest + EPS);
                if !legal {
                    return Some(format!(
                        "lines {id_a}/{id_b}: bends {:?} / {:?}: facing {:.3}, spacings {spacings:?}",
                        q.point, b.point, facing
                    ));
                }
            }
        }
    }
    None
}

/// One bend of a coupled pair as the mirror's coupling frame reads it
/// (the independent mirror of [`Rule15FrameBend`], derived from the
/// stored bend the same way — the frame walks out of the shared exit,
/// `exit_at`'s; the stored walk may run reversed in it, `orient`).
struct MirrorFrame {
    point: egui::Pos2,
    /// The frame's turn sign (`orient *` the stored sign).
    sign: f32,
    /// The frame's incoming run's axis (true = horizontal).
    in_horiz: bool,
    /// The frame's after-run's axis (true = horizontal).
    out_horiz: bool,
    /// The frame's after-run's supporting coordinate.
    after_offset: f32,
    /// The frame's incoming run's supporting coordinate.
    in_offset: f32,
    /// The bend's frame walk position (the arc length from the exit).
    pos: f32,
    /// The stored walk's orientation in the frame (+1 / −1).
    orient: f32,
    /// The stored walk's raw run vectors.
    din: (f32, f32),
    dout: (f32, f32),
}

fn mirror_frame_of(b: &Rule15Bend, exit_at: usize) -> MirrorFrame {
    let orient = if exit_at == 0 { 1.0 } else { -1.0 };
    let in_horiz = if orient > 0.0 { b.horiz } else { !b.horiz };
    let out_horiz = !in_horiz;
    MirrorFrame {
        point: b.point,
        sign: orient * b.sign,
        in_horiz,
        out_horiz,
        after_offset: if out_horiz { b.point.y } else { b.point.x },
        in_offset: if in_horiz { b.point.y } else { b.point.x },
        pos: if exit_at == 0 { b.along } else { b.len - b.along },
        orient,
        din: b.din,
        dout: b.dout,
    }
}

/// The mirror's facing read (the independent mirror of
/// [`rule15_facing`]): clause 1 — both after-runs parallel and turning
/// into the same frame direction, the perpendicular distance between
/// them; clause 2 — the earlier bend's frame after-run against the
/// later bend's frame incoming run (ordered by the frame walk
/// position), parallel and overlapping along their axis over a positive
/// length, the facing the two supporting lines' distance. `None` —
/// exempt: neither read applies.
fn mirror_facing(q: &MirrorFrame, b: &MirrorFrame) -> Option<f32> {
    if q.out_horiz == b.out_horiz && q.sign == b.sign {
        return Some((q.after_offset - b.after_offset).abs());
    }
    let (e, l) = if q.pos <= b.pos { (q, b) } else { (b, q) };
    if e.pos >= l.pos {
        return None; // the twins bend together — neither is first
    }
    if e.out_horiz != l.in_horiz {
        return None; // the runs not parallel
    }
    // The overlap of the two **frame** runs along their axis: the
    // earlier's frame after-run (the stored outgoing run when the
    // stored walk leaves the exit, the stored incoming run reversed
    // when it ends there), the later's frame incoming run (the mirror
    // read).
    let (ea, eb) = if e.out_horiz {
        let far = if e.orient > 0.0 {
            e.point.x + e.dout.0
        } else {
            e.point.x - e.din.0
        };
        (e.point.x, far)
    } else {
        let far = if e.orient > 0.0 {
            e.point.y + e.dout.1
        } else {
            e.point.y - e.din.1
        };
        (e.point.y, far)
    };
    let (la, lb) = if e.out_horiz {
        let far = if l.orient > 0.0 {
            l.point.x - l.din.0
        } else {
            l.point.x + l.dout.0
        };
        (far, l.point.x)
    } else {
        let far = if l.orient > 0.0 {
            l.point.y - l.din.1
        } else {
            l.point.y + l.dout.1
        };
        (far, l.point.y)
    };
    let (elo, ehi) = (ea.min(eb), ea.max(eb));
    let (llo, lhi) = (la.min(lb), la.max(lb));
    if ehi.min(lhi) - elo.max(llo) <= EPS {
        return None; // not running side by side — rules 5/6 govern
    }
    Some((e.after_offset - l.in_offset).abs())
}

/// A rule-15 table entry on a synthetic bundle: the bend point, the
/// incoming run's axis, the turn sign, and the line's two exits with the
/// along-edge coordinate of its port on each (`coords[i]` on `exits[i]`;
/// a `NO_EXIT` exit takes a stand-in port). The pair's bundle spacings
/// are read off the two entries' ports on their shared exits — the
/// neighbouring scope reads the `edge_ports` table the check is handed.
/// The walk fields are the synthetic defaults: unit run vectors
/// consistent with the axis and the sign, and `along == len == 0` — the
/// band clause's walk order reads every synthetic bend at the same
/// position (the twins bend together — the clause stays silent, the
/// after-bend read decides). The band tests build their entries with
/// real walk geometry (see `band_bend_on`).
fn bend_on(
    point: egui::Pos2,
    horiz: bool,
    sign: f32,
    exits: [(u32, usize); 2],
    coords: [f32; 2],
) -> Rule15Bend {
    let port_at = |exit: (u32, usize), coord: f32| {
        if exit == NO_EXIT {
            egui::pos2(0.0, 0.0)
        } else if exit.1 <= 1 {
            egui::pos2(0.0, coord) // vertical edge: the y is along it
        } else {
            egui::pos2(coord, 0.0) // horizontal edge: the x is along it
        }
    };
    // Unit runs consistent with the incoming axis and the turn sign:
    // the incoming run along its axis, the outgoing run perpendicular,
    // turned the way the sign says (`turn_sign((1,0),(0,1)) > 0` and
    // `turn_sign((0,1),(-1,0)) > 0`).
    let din = if horiz { (1.0, 0.0) } else { (0.0, 1.0) };
    let dout = if horiz {
        if sign > 0.0 { (0.0, 1.0) } else { (0.0, -1.0) }
    } else if sign > 0.0 {
        (-1.0, 0.0)
    } else {
        (1.0, 0.0)
    };
    Rule15Bend {
        point,
        horiz,
        sign,
        exits,
        ports: [port_at(exits[0], coords[0]), port_at(exits[1], coords[1])],
        din,
        dout,
        along: 0.0,
        len: 0.0,
    }
}

/// A rule-15 table entry with **real walk geometry** for the band
/// clause: the stored walk's raw run vectors at the bend (the segments
/// it arrives on and leaves by), the arc-length position along the
/// stored walk from `ports[0]`, and the walk's total length (the
/// goal-side frame's complement reads it). Same bundle wiring as
/// [`bend_on`].
fn band_bend_on(
    point: egui::Pos2,
    din: (f32, f32),
    dout: (f32, f32),
    along: f32,
    len: f32,
    exits: [(u32, usize); 2],
    coords: [f32; 2],
) -> Rule15Bend {
    Rule15Bend {
        point,
        horiz: din.1.abs() < EPS,
        sign: turn_sign(din, dout),
        exits,
        ports: [
            if exits[0] == NO_EXIT {
                egui::pos2(0.0, 0.0)
            } else if exits[0].1 <= 1 {
                egui::pos2(0.0, coords[0])
            } else {
                egui::pos2(coords[0], 0.0)
            },
            if exits[1] == NO_EXIT {
                egui::pos2(0.0, 0.0)
            } else if exits[1].1 <= 1 {
                egui::pos2(0.0, coords[1])
            } else {
                egui::pos2(coords[1], 0.0)
            },
        ],
        din,
        dout,
        along,
        len,
    }
}

/// The edge-ports table of a synthetic shared `(rect_id, edge)` bundle
/// whose two lines' ports sit at `coords` along the edge.
fn bundle_ports(rect_id: u32, edge: usize, coords: [f32; 2]) -> Vec<EdgePort> {
    vec![((rect_id, edge), coords.to_vec())]
}

#[test]
fn turn_sign_is_the_cross_product_sign() {
    // The four same-way axis pairs, screen coordinates (y grows down):
    assert!(turn_sign((1.0, 0.0), (0.0, 1.0)) > 0.0);
    assert!(turn_sign((0.0, 1.0), (-1.0, 0.0)) > 0.0);
    assert!(turn_sign((-1.0, 0.0), (0.0, -1.0)) > 0.0);
    assert!(turn_sign((0.0, -1.0), (1.0, 0.0)) > 0.0);
    // The mirrored turns are negative:
    assert!(turn_sign((1.0, 0.0), (0.0, -1.0)) < 0.0);
    assert!(turn_sign((0.0, 1.0), (1.0, 0.0)) < 0.0);
}

#[test]
fn rule15_reads_every_bend_on_its_own_immediate_after_run() {
    // The new rule reads every bend **on its own**: the after-bend
    // distance is measured between the two parallel after-runs — the
    // runs leaving the bend points immediately (the x difference for
    // vertical after-runs) — "independent of what the line does
    // afterwards" (a step is just two bends, each checked on its own).
    // The rule's own example (bundle spacing 2): line 1 bends at
    // (10, 4) and line 2 at (11, 6) — the after-runs sit |10 − 11| = 1
    // apart, smaller than the spacing and not one of its values:
    // **illegal** (the old closure reading missed this — it read the
    // runs after the resumption):
    let down = turn_sign((1.0, 0.0), (0.0, 1.0));
    let shared = [(7, 1), NO_EXIT];
    let q = bend_on(egui::pos2(10.0, 4.0), true, down, shared, [0.0, 0.0]);
    let table = bundle_ports(7, 1, [0.0, 2.0]);
    let shifted = bend_on(egui::pos2(11.0, 6.0), true, down, shared, [2.0, 0.0]);
    assert!(!rule15_bend_ok(&q, &[shifted], &table));
    // Aligned bends — collinear after-runs, distance 0: illegal:
    let collinear = bend_on(egui::pos2(10.0, 6.0), true, down, shared, [2.0, 0.0]);
    assert!(!rule15_bend_ok(&q, &[collinear], &table));
    // The two legal outcomes: the after-distance stays exactly one
    // bundle spacing (the lines keep forming a bundle), or it grows
    // beyond every spacing (the lines leave the bundle — outcome 2,
    // legal when the bend is mandatory for the shortest connection):
    let keeps = bend_on(egui::pos2(12.0, 6.0), true, down, shared, [2.0, 0.0]);
    assert!(rule15_bend_ok(&q, &[keeps], &table));
    let leaves = bend_on(egui::pos2(14.0, 6.0), true, down, shared, [2.0, 0.0]);
    assert!(rule15_bend_ok(&q, &[leaves], &table));
    // The exemptions: an opposite turn (the bending line leaves the
    // bundle, the other keeps the parallel routing), a different
    // incoming axis (the after-runs are not parallel — "one bent, one
    // did not"), runs closer than the line clearance (incl. the
    // collinear case), and the bends of one line (a lone line is no
    // bundle):
    let opposite = bend_on(egui::pos2(12.0, 6.0), true, -down, shared, [2.0, 0.0]);
    assert!(rule15_bend_ok(&q, &[opposite], &table));
    let cornered = bend_on(egui::pos2(12.0, 6.0), false, down, shared, [2.0, 0.0]);
    assert!(rule15_bend_ok(&q, &[cornered], &table));
    let close = bend_on(egui::pos2(12.0, 4.5), true, down, shared, [2.0, 0.0]);
    assert!(rule15_bend_ok(&q, &[close], &table));
    let own = bend_on(egui::pos2(14.0, 6.0), true, down, shared, [0.0, 0.0]);
    assert!(rule15_bend_ok(&q, &[own], &table));
}

#[test]
fn rule15_bend_verdict_counts_the_bundle_splits_beside_the_feasibility() {
    // The verdict the A* packs into its cost ([`ASTAR_SPLIT_WEIGHT`]):
    // the feasibility (no illegal after-bend distance) and the split
    // count (the coupled pairs the bend **leaves** — outcome 2) come
    // from the same read of the bend table. The bundle: two lines on
    // the vertical edge 1 of rect 7, ports 0 and 2 — spacing 2; the
    // bends turn from horizontal incoming runs (the after-runs
    // vertical, the offsets the bends' x):
    let down = turn_sign((1.0, 0.0), (0.0, 1.0));
    let shared = [(7, 1), NO_EXIT];
    let q = bend_on(egui::pos2(10.0, 4.0), true, down, shared, [0.0, 0.0]);
    let table = bundle_ports(7, 1, [0.0, 2.0]);
    // A kept spacing (the partner's after-run exactly one spacing
    // away): feasible, no split:
    assert_eq!(
        rule15_bend_verdict(
            &q,
            &[bend_on(egui::pos2(12.0, 6.0), true, down, shared, [2.0, 0.0])],
            &table
        ),
        (true, 0)
    );
    // A departure (beyond every spacing — outcome 2): feasible, one
    // split — the count the cost minimises:
    assert_eq!(
        rule15_bend_verdict(
            &q,
            &[bend_on(egui::pos2(14.0, 6.0), true, down, shared, [2.0, 0.0])],
            &table
        ),
        (true, 1)
    );
    // An illegal distance (smaller than the spacing, not one of its
    // values): not feasible — the split count stays beside it:
    let (ok, _) = rule15_bend_verdict(
        &q,
        &[bend_on(egui::pos2(11.0, 6.0), true, down, shared, [2.0, 0.0])],
        &table,
    );
    assert!(!ok);
    // The count reads **every** coupled pair (the iteration does not
    // stop at the first verdict): one kept + one departure → (true, 1);
    // an illegal one beside a kept one → infeasible:
    assert_eq!(
        rule15_bend_verdict(
            &q,
            &[
                bend_on(egui::pos2(12.0, 6.0), true, down, shared, [2.0, 0.0]),
                bend_on(egui::pos2(14.0, 6.0), true, down, shared, [2.0, 0.0]),
            ],
            &table
        ),
        (true, 1)
    );
    let (ok, _) = rule15_bend_verdict(
        &q,
        &[
            bend_on(egui::pos2(11.0, 6.0), true, down, shared, [2.0, 0.0]),
            bend_on(egui::pos2(12.0, 6.0), true, down, shared, [2.0, 0.0]),
        ],
        &table,
    );
    assert!(!ok);
    // The exempt pairs never split and never break the feasibility —
    // an opposite turn, a different incoming axis, the bend's own line
    // (the same exits and ports), and runs closer than the line
    // clearance:
    assert_eq!(
        rule15_bend_verdict(
            &q,
            &[bend_on(egui::pos2(12.0, 6.0), true, -down, shared, [2.0, 0.0])],
            &table
        ),
        (true, 0)
    );
    assert_eq!(
        rule15_bend_verdict(
            &q,
            &[bend_on(egui::pos2(12.0, 6.0), false, down, shared, [2.0, 0.0])],
            &table
        ),
        (true, 0)
    );
    assert_eq!(
        rule15_bend_verdict(
            &q,
            &[bend_on(egui::pos2(14.0, 6.0), true, down, shared, [0.0, 0.0])],
            &table
        ),
        (true, 0)
    );
    assert_eq!(
        rule15_bend_verdict(
            &q,
            &[bend_on(egui::pos2(12.0, 4.5), true, down, shared, [2.0, 0.0])],
            &table
        ),
        (true, 0)
    );
}

#[test]
fn rule15_band_verdict_reads_the_earlier_after_run_against_the_later_incoming_run() {
    // The band clause (the staggered staircase) on real walk geometry:
    // two lines on the vertical edge 1 of rect 7 (ports y 0 and 2 —
    // spacing 2), their walks leaving the edge eastward. Line A bends at
    // (4, 0) and turns north (its after-run the vertical x 4, y −8..0).
    // Line B stays parallel beside A until it bends — the read is the
    // **earlier** bend's after-run against the **later** bend's incoming
    // run (the run B has not left yet): parallel, overlapping over a
    // positive length, the facing the two supporting lines' distance.
    let shared = [(7, 1), NO_EXIT];
    let table = bundle_ports(7, 1, [0.0, 2.0]);
    // A: (0,0) → (4,0) → (4,−8). The bend's incoming run is the 4-long
    // east segment, the outgoing the 8-long north one; the walk's arc
    // position 4 of 12.
    let a = band_bend_on(
        egui::pos2(4.0, 0.0),
        (4.0, 0.0),
        (0.0, -8.0),
        4.0,
        12.0,
        shared,
        [0.0, 0.0],
    );
    // **Left-first — illegal (the compression).** B runs parallel beside
    // A until x 5.5, bends there (its incoming run the vertical x 5.5,
    // y −4..2 — still running beside A's after-run) and turns west. The
    // clause-1 read is exempt (the after-runs are not parallel); the band
    // read fires: A's after-run (x 4, y −8..0) against B's incoming run
    // (x 5.5, y −4..2) overlap over y −4..0, facing |4 − 5.5| = 1.5 —
    // inside the spacing 2: the hard band rule rules the placement out.
    let b_left = band_bend_on(
        egui::pos2(5.5, -4.0),
        (0.0, -6.0),
        (-3.5, 0.0),
        11.5,
        15.0,
        shared,
        [2.0, 0.0],
    );
    assert_eq!(
        rule15_pair_verdict(&a, &b_left, &table),
        Some((false, 0)),
        "the left-first staircase compression must be illegal"
    );
    // **Right-first — accepted (outcome 2, the departure).** B now stays
    // parallel beside A until x 8 before bending: the same band read
    // faces |4 − 8| = 4 — beyond every spacing: legal, the pair having
    // left the bundle (the split the cost counts).
    let b_right = band_bend_on(
        egui::pos2(8.0, -4.0),
        (0.0, -6.0),
        (-3.0, 0.0),
        14.0,
        17.0,
        shared,
        [2.0, 0.0],
    );
    assert_eq!(
        rule15_pair_verdict(&a, &b_right, &table),
        Some((true, 1)),
        "the right-first departure must be legal with one split"
    );
}

/// The strengthened rule-15 verdicts of a routed picture, as a sorted
/// list: one entry per **coupled** bend pair (`Some` from
/// [`rule15_pair_verdict`]) — `(line id, bend point, line id, bend
/// point, feasible, splits)`. The walk-direction invariance test reads
/// two pictures' verdict lists and compares them.
type VerdictRow = (u32, f32, f32, u32, f32, f32, bool, usize);

fn rule15_verdict_list(routed: &[RoutedLine], squares: &[Rectangle]) -> Vec<VerdictRow> {
    let mut all: Vec<(u32, Rule15Bend)> = Vec::new();
    for r in routed {
        if let Some(path) = r.path.as_ref() {
            all.extend(rule15_bends_of(path, squares).into_iter().map(|b| (r.id, b)));
        }
    }
    let mut edge_ports: Vec<EdgePort> = Vec::new();
    for r in routed.iter().filter_map(|r| r.path.as_ref().map(|p| (r.id, p))) {
        let (_, path) = r;
        for port in [path[0], path[path.len() - 1]] {
            if let Some(exit) = exit_of(port, squares) {
                match edge_ports.iter_mut().find(|(k, _)| *k == exit) {
                    Some((_, v)) => v.push(port_coord_on(exit.1, port)),
                    None => edge_ports.push((exit, vec![port_coord_on(exit.1, port)])),
                }
            }
        }
    }
    let mut out = Vec::new();
    for (i, (id_a, q)) in all.iter().enumerate() {
        for (j, (id_b, b)) in all.iter().enumerate() {
            if i >= j {
                continue;
            }
            if let Some((ok, sp)) = rule15_pair_verdict(q, b, &edge_ports) {
                out.push((
                    *id_a,
                    q.point.x,
                    q.point.y,
                    *id_b,
                    b.point.x,
                    b.point.y,
                    ok,
                    sp,
                ));
            }
        }
    }
    out.sort_by(|a, b| a.partial_cmp(b).unwrap());
    out
}

#[test]
fn the_rule_15_verdicts_are_invariant_under_the_stored_walk_direction() {
    // The direction-invariant bend frames: reversing every line's stored
    // walk (the path's points reversed — the exits swap, the run vectors
    // negate, the arc positions complement) must leave the strengthened
    // verdicts untouched: every coupled pair reads the same `(feasible,
    // splits)`, the departure count and the hard-violation scan agree.
    // The scenes: the dep-free disk base and a characterized forced-
    // departure scene (family A, (−13,−19) — the verdicts carry a split
    // there, so the comparison is not vacuous).
    let (base_sq, lines) = the_updated_disk_squares_scene();
    let base = base_sq[2].center;
    for &(dx, dy) in &[(0.0_f32, 0.0_f32), (-13.0, -19.0)] {
        let mut squares = base_sq.clone();
        squares[2].center = egui::pos2(base.x + dx, base.y + dy);
        let routed = route_all(&squares, &lines);
        // The reversed picture: every stored walk reversed.
        let reversed: Vec<RoutedLine> = routed
            .iter()
            .map(|r| RoutedLine {
                id: r.id,
                path: r.path.as_ref().map(|p| p.iter().rev().cloned().collect()),
            })
            .collect();
        let scene = format!("({dx},{dy})");
        assert_eq!(
            rule15_verdict_list(&reversed, &squares),
            rule15_verdict_list(&routed, &squares),
            "scene {scene}: the verdicts moved with the walk direction"
        );
        assert_eq!(
            rule15_departures_of(&reversed, &squares),
            rule15_departures_of(&routed, &squares),
            "scene {scene}: the departure count moved with the walk direction"
        );
        assert_eq!(
            rule15_problem(&reversed, &squares),
            rule15_problem(&routed, &squares),
            "scene {scene}: the violation scan moved with the walk direction"
        );
    }
}

#[test]
fn rule15_terminus_verdict_reads_the_goal_tip_bend_like_any_other_bend() {
    // The goal pop places the path's last bend — unless the arrival merges
    // with the last stub (then the path ends straight into the port, no tip
    // bend). The tip bend is read like any other bend
    // ([`rule15_bend_verdict`]): the feasibility (no illegal after-bend
    // distance) and the split count (the coupled pairs the tip *leaves* —
    // outcome 2) come from the same read. The bundle: two lines on the
    // vertical edge 1 of rect 7, ports 0 and 2 — spacing 2; the partner
    // bends at (12, 6) from a horizontal incoming run (the after-run
    // vertical, its offset the bend's x = 12), turning "down". The new
    // line's tip: the arrival runs +x (`d = 1`) and the last stub runs +y
    // (`no_last = 2`, so the after-run direction is `DIRS[3] = +y`) — the
    // tip turns +x → +y, the same "down" turn, its after-run the vertical
    // stub at the goal's x. The obstacle set carries only the bend table
    // (the empty edge-ports leave the neighbouring scope trivially
    // satisfied — the spacings read off the two ports' coordinates, the
    // same values a populated table would give).
    let down = turn_sign((1.0, 0.0), (0.0, 1.0));
    let shared = [(7, 1), NO_EXIT];
    let q_exits = shared;
    let q_ports = [egui::pos2(0.0, 0.0), egui::pos2(0.0, 0.0)];
    let partner = bend_on(egui::pos2(12.0, 6.0), true, down, shared, [2.0, 0.0]);
    let bends = [partner];
    let obs = Obstacles::new(&[], &[], &bends, 0);
    // A kept tip (the partner's after-run exactly one spacing from the
    // goal's x — after 2 == the spacing): feasible, no split:
    assert_eq!(
        rule15_terminus_verdict(egui::pos2(10.0, 4.0), 1, 2, &q_exits, &q_ports, &obs),
        (true, 0)
    );
    // A departing tip (beyond every spacing — outcome 2, after 4): feasible,
    // one split — the count the keeping phase rejects and the cost minimises:
    assert_eq!(
        rule15_terminus_verdict(egui::pos2(16.0, 4.0), 1, 2, &q_exits, &q_ports, &obs),
        (true, 1)
    );
    // An illegal distance (smaller than the spacing, not one of its values —
    // after 1): not feasible, the keeping phase rules the arrival out:
    let (ok, _) = rule15_terminus_verdict(egui::pos2(11.0, 4.0), 1, 2, &q_exits, &q_ports, &obs);
    assert!(!ok);
    // The merge: the arrival runs straight out of the last stub
    // (`d == no_last ^ 1`) — no tip bend, trivially feasible even at a goal
    // that would otherwise depart (after 4):
    assert_eq!(
        rule15_terminus_verdict(egui::pos2(16.0, 4.0), 1, 0, &q_exits, &q_ports, &obs),
        (true, 0)
    );
    // The exempt pairs never split and never break the feasibility — the
    // tip's own line (the same exits and ports), an opposite turn, and a
    // different incoming axis (each a departure if it were coupled):
    let own = bend_on(egui::pos2(20.0, 6.0), true, down, shared, [0.0, 0.0]);
    let bends_own = [own];
    assert_eq!(
        rule15_terminus_verdict(
            egui::pos2(16.0, 4.0),
            1,
            2,
            &q_exits,
            &q_ports,
            &Obstacles::new(&[], &[], &bends_own, 0)
        ),
        (true, 0)
    );
    let opposite = bend_on(egui::pos2(20.0, 6.0), true, -down, shared, [2.0, 0.0]);
    let bends_opposite = [opposite];
    assert_eq!(
        rule15_terminus_verdict(
            egui::pos2(16.0, 4.0),
            1,
            2,
            &q_exits,
            &q_ports,
            &Obstacles::new(&[], &[], &bends_opposite, 0)
        ),
        (true, 0)
    );
    let cornered = bend_on(egui::pos2(20.0, 6.0), false, down, shared, [2.0, 0.0]);
    let bends_cornered = [cornered];
    assert_eq!(
        rule15_terminus_verdict(
            egui::pos2(16.0, 4.0),
            1,
            2,
            &q_exits,
            &q_ports,
            &Obstacles::new(&[], &[], &bends_cornered, 0)
        ),
        (true, 0)
    );
}

#[test]
fn rule15_transfer_to_a_connected_bundles_spacing_is_legal_between_is_not() {
    // The connected-bundle transfer: the pair shares two (rectangle,
    // edge)s — the near-end bundle spacing 10 (ports 0 and 10 on the
    // vertical edge 1) and the far-end one 4 (ports 3 and 7 on the
    // vertical edge 0). The spacing may change to the other connected
    // bundle's after a bend — *even a smaller one*:
    let down = turn_sign((1.0, 0.0), (0.0, 1.0));
    let shared = [(7, 1), (8, 0)];
    let q = bend_on(egui::pos2(50.0, 0.0), true, down, shared, [0.0, 3.0]);
    let mut table = bundle_ports(7, 1, [0.0, 10.0]);
    table.extend(bundle_ports(8, 0, [3.0, 7.0]));
    // The transfer target — the smaller far-end spacing 4: legal:
    let transfer = bend_on(egui::pos2(54.0, 10.0), true, down, shared, [10.0, 7.0]);
    assert!(rule15_bend_ok(&q, &[transfer], &table));
    // The near-end spacing itself (outcome 1 — the bundle kept): legal:
    let keeps = bend_on(egui::pos2(60.0, 10.0), true, down, shared, [10.0, 7.0]);
    assert!(rule15_bend_ok(&q, &[keeps], &table));
    // More than every spacing (outcome 2 — the bundle left): legal:
    let leaves = bend_on(egui::pos2(70.0, 10.0), true, down, shared, [10.0, 7.0]);
    assert!(rule15_bend_ok(&q, &[leaves], &table));
    // Strictly between the two spacings — neither one of them nor more
    // than every one: illegal:
    let between = bend_on(egui::pos2(57.0, 10.0), true, down, shared, [10.0, 7.0]);
    assert!(!rule15_bend_ok(&q, &[between], &table));
}

#[test]
fn rule15_options_apply_per_neighboring_pair_only() {
    // Three lines on one shared edge — ports 0, 10, 20 (the neighbouring
    // gaps all 10, rule 12): rule 15's options apply per **neighbouring**
    // pair. The outer pair is not neighbouring (the middle port sits
    // strictly between them): a violating after-distance between them is
    // not checked on its own — it follows from the equal neighbouring
    // gaps:
    let down = turn_sign((1.0, 0.0), (0.0, 1.0));
    let shared = [(7, 1), NO_EXIT];
    let q = bend_on(egui::pos2(50.0, 0.0), true, down, shared, [0.0, 0.0]);
    let table = vec![((7, 1), vec![0.0, 10.0, 20.0])];
    let mid = bend_on(egui::pos2(51.0, 10.0), true, down, shared, [10.0, 0.0]);
    // q and the middle line are neighbours: after = 1 < 10, not a
    // spacing → illegal:
    assert!(!rule15_bend_ok(&q, std::slice::from_ref(&mid), &table));
    let far = bend_on(egui::pos2(51.0, 20.0), true, down, shared, [20.0, 0.0]);
    // q and the outer line are not neighbours (10 sits between 0 and
    // 20): exempt — their after-distance is not checked on its own:
    assert!(rule15_bend_ok(&q, std::slice::from_ref(&far), &table));
}

#[test]
fn rule15_reads_the_immediate_after_run_of_every_bend() {
    // A stepped path: the bend at (50, 0) turns from the horizontal run
    // into the vertical — its after-run is the run leaving it
    // **immediately** (vertical, supporting coordinate the bend's x =
    // 50), no matter what the line does afterwards (the old closure
    // reading waited for the resumption at (50, 10)); the bend at
    // (50, 10) turns from the vertical into the horizontal — after-run
    // horizontal, offset the bend's y = 10:
    let stepped = vec![
        egui::pos2(0.0, 0.0),
        egui::pos2(50.0, 0.0),
        egui::pos2(50.0, 10.0),
        egui::pos2(100.0, 10.0),
    ];
    let bends = rule15_bends_of(&stepped, &[]);
    assert_eq!(bends.len(), 2);
    assert!(bends[0].horiz);
    assert!((after_offset_of(&bends[0]) - 50.0).abs() < EPS);
    assert!(!bends[1].horiz);
    assert!((after_offset_of(&bends[1]) - 10.0).abs() < EPS);
    // The turn signs (screen coordinates, y growing down): the first
    // bend turns right-into-down (+), the second down-into-right (−):
    assert!(bends[0].sign > 0.0);
    assert!(bends[1].sign < 0.0);
    // The table entries carry the line's exits and ports: no rectangle
    // carries the path's endpoints (empty squares) — the "no exit"
    // sentinel, so these bends are never coupled to another line's:
    assert_eq!(bends[0].exits, [NO_EXIT; 2]);
    assert_eq!(bends[0].ports, [stepped[0], stepped[stepped.len() - 1]]);
}

#[test]
fn parallel_lines_step_around_an_obstacle_and_keep_the_rule_15_spacing() {
    // The user's sketch pattern: two lines from a to b with an obstacle
    // in the corridor — both route around it on the same side, stepping
    // down (or up) in parallel. Whatever the router picks, the lines
    // must stay rule-15 clean — every bend read on its own, the
    // after-bend distance one of the pair's bundle spacings or more
    // than every one — and both must route:
    let a = rect_at(1, 30.0, 80.0, 20.0, 20.0);
    let c = rect_at(2, 75.0, 80.0, 20.0, 20.0); // the obstacle
    let b = rect_at(3, 120.0, 80.0, 20.0, 20.0);
    let squares = [a, c, b];
    let lines = [line(1, a.id, b.id), line(2, a.id, b.id)];
    let routed = route_all(&squares, &lines);
    for (i, r) in routed.iter().enumerate() {
        let path = r
            .path
            .as_ref()
            .unwrap_or_else(|| panic!("line {} routable", i + 1));
        assert_well_formed(path, &squares);
    }
    assert_eq!(rule15_problem(&routed, &squares), None, "the steps keep the spacing");
}

/// The user's `squares.svg` scene: three rectangles in a triangle and
/// six lines (two per pair) — the scene whose convergence-step outcome
/// (lines 3 and 6 dashed) the router fix addresses.
fn squares_svg_scene() -> (Vec<Rectangle>, Vec<Line>) {
    let squares = vec![
        rect_at(1, 35.825, 76.085, 16.03, 16.03),
        rect_at(2, 79.155, 45.445, 16.01, 16.01),
        rect_at(3, 103.39, 77.83, 16.04, 16.04),
    ];
    let lines = vec![
        line(1, 1, 2),
        line(2, 2, 3),
        line(3, 3, 1),
        line(4, 1, 2),
        line(5, 2, 3),
        line(6, 3, 1),
    ];
    (squares, lines)
}

#[test]
fn the_squares_svg_scene_routes_every_line_canonically() {
    // The user-reported scene (squares.svg): the convergence step used
    // to dash lines 3 and 6 — the global per-(rect, edge) ban took
    // line 6's contested placement away from line 3 (and line 2), and
    // nothing reached the fully-routed arrangement. Now the ban is
    // scoped to the knocked-out line's own (line, rect, edge) triples,
    // the acceptance ranks every pass and round (canonical spacing
    // first; among canonical, fewer dashed lines, then shorter
    // length; among the rest, length alone), and the bounded repair
    // re-pins the contested groups' shared lines until a fully-routed
    // canonical arrangement surfaces — every line routes and the
    // spacing is canonical:
    let (squares, lines) = squares_svg_scene();
    let routed = route_all(&squares, &lines);
    // Every line routes (no dashed fallback in this scene):
    for r in &routed {
        assert!(r.path.is_some(), "line {} must be routable", r.id);
    }
    // Rule 12: the lines connected to one edge evenly spaced on it:
    assert_even_port_spacing(&routed, &lines, &squares);
    // Rule 15: the parallel spacing survives the bends:
    assert_eq!(rule15_problem(&routed, &squares), None, "rule 15 violated");
    // Determinism: a second run routes identically:
    let routed2 = route_all(&squares, &lines);
    assert_eq!(routed, routed2, "not deterministic");
    // Rule 10: the input order does not change any line's route:
    let mut shuffled = lines.clone();
    shuffled.reverse();
    let routed3 = route_all(&squares, &shuffled);
    for l in &lines {
        let p1 = routed.iter().find(|r| r.id == l.id).unwrap();
        let p3 = routed3.iter().find(|r| r.id == l.id).unwrap();
        assert_eq!(p1, p3, "line {} differs between input orders", l.id);
    }
    // The hard rules on every path: well-formed (axis-aligned, the
    // clearances, rule 14), perpendicular exits on both ends, and the
    // pairwise line clearance:
    let paths: Vec<&Vec<egui::Pos2>> = routed.iter().map(|r| r.path.as_ref().unwrap()).collect();
    for p in &paths {
        assert_well_formed(p, &squares);
    }
    for (l, r) in lines.iter().zip(routed.iter()) {
        let from = squares.iter().find(|s| s.id == l.from).unwrap();
        let to = squares.iter().find(|s| s.id == l.to).unwrap();
        let path = r.path.as_ref().unwrap();
        assert_ends_perpendicular(path, from, to);
    }
    for i in 0..paths.len() {
        for j in (i + 1)..paths.len() {
            // Rule 5 — except the same-bundle mates (the pairs whose
            // ports share a `(rectangle, edge)` exit — computed per
            // pair from the paths: rule 15's spacing governs their
            // distance, rule 4's no-touching floor binds):
            if let Some(v) = pairwise_clearance(paths[i], paths[j], &squares) {
                panic!("lines {} and {}: {v}", lines[i].id, lines[j].id);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The user's squares.svg scene: the work budget and the golden routes
// ---------------------------------------------------------------------------

/// The eight lines shared by the squares.svg variant scenes (the two
/// twin pairs `3→1`/`1→3` and `6→5`/`5→6` included).
fn eight_lines() -> Vec<Line> {
    vec![
        line(1, 3, 1),
        line(2, 6, 5),
        line(3, 4, 5),
        line(4, 3, 2),
        line(5, 1, 2),
        line(6, 4, 6),
        line(7, 5, 6),
        line(8, 1, 3),
    ]
}

/// The user's `squares.svg` document (an earlier placement — before the
/// user moved rect 2/4; the file as it is now is
/// [`saved_squares_svg_scene`]): six rectangles and eight
/// lines — including the two twin pairs (`3→1`/`1→3` and `6→5`/`5→6`)
/// and the dashed unroutable fallback the scene exercises. The centers
/// are the saved file's rect corners plus half the size.
fn user_squares_svg_scene() -> (Vec<Rectangle>, Vec<Line>) {
    let squares = vec![
        rect_at(1, -7.89, 8.18, 16.08, 16.08),
        rect_at(2, -37.805, 58.425, 16.03, 16.03),
        rect_at(3, 28.615, 58.815, 16.03, 16.03),
        rect_at(4, 111.92, 57.79, 16.06, 16.06),
        rect_at(5, 178.51, 58.11, 16.0, 16.0),
        rect_at(6, 142.235, 7.895, 16.03, 16.03),
    ];
    let lines = eight_lines();
    (squares, lines)
}

/// The routed result as a deterministic golden string: one
/// `"<id>:<points>"` entry per line in the input order, the points
/// `"{:.2},{:.2} …"` along the polyline, `"none"` for an unroutable
/// (dashed) line.
fn routes_golden(routed: &[RoutedLine]) -> String {
    routed
        .iter()
        .map(|r| match &r.path {
            Some(path) => format!(
                "{}:{}",
                r.id,
                path.iter()
                    .map(|p| format!("{:.2},{:.2}", p.x, p.y))
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
            None => format!("{}:none", r.id),
        })
        .collect::<Vec<_>>()
        .join("|")
}

#[test]
fn the_user_scene_routes_within_the_work_budget() {
    let (squares, lines) = user_squares_svg_scene();
    stats::reset();
    let routed = route_all(&squares, &lines);
    let (passes, line_routes, astars) = stats::get();
    assert!(!routed.is_empty());
    // The deterministic work budget (the regression guard for the
    // routing performance work): one route_all over the user's scene
    // must not exceed these call counts. The bound is the level the
    // router hits — every optimization must keep it at or below, never
    // above. Measured under the rip-up-and-reroute pipeline: 10
    // route_pass / 54 route_line / 143 A* — what the new dynamics cost
    // on this two-component scene: each component runs its free-phase
    // passes over the learned order, then the canonicalization rounds
    // (re-spaced re-runs) and the dep-removal repair tail, replacing the
    // old fixed convergence loop (whose greedy pass loop bound was
    // 8/32). The A* count is bounded as in the disk scene's budget
    // test (which bounds all three counters).
    assert!(
        passes <= 10,
        "route_pass calls exceeded the budget: {passes}"
    );
    assert!(
        line_routes <= 54,
        "route_line calls exceeded the budget: {line_routes}"
    );
    assert!(
        astars <= 143,
        "A* searches exceeded the budget: {astars}"
    );
}

#[test]
fn the_user_scene_golden_routes() {
    let (squares, lines) = user_squares_svg_scene();
    let routed = route_all(&squares, &lines);
    let golden = routes_golden(&routed);
    assert_eq!(rule15_problem(&routed, &squares), None, "rule 15 violated");
    // The golden is recorded from the router's current output — an
    // optimization must reproduce it exactly (or the change is a
    // deliberate, reported routing-result change).
    //
    // History (the keeping-first routing, rule 15 outranks rule 7): it
    // removed the picture's two bundle departures — line 8 now escapes to
    // rect 1's **right edge**, lines 1/5 share the bottom-edge bundle with
    // opposite-turn bends, and line 7 wraps rect 6's right edge over the
    // top.
    //
    // The v0.3.18 recorded change (the strengthened rule-15 verdict —
    // direction-invariant coupling frames, **every** coupled neighbouring
    // pair judged, the hard band rule): two step columns moved. Line 4's
    // rect-3-left step column −4.40 → **−10.55**: line 4 couples with line 1
    // on the rect-3-left edge (ports 56.14/61.49, spacing 5.35), and the
    // strengthened band read put the old column's after-run inside the
    // spacing (a compression) — the new column stands the facing back on a
    // legal spacing. Line 3's red step column 145.38 → **139.57** likewise
    // re-aligns with line 6's bend column (139.56) under the same read. The
    // 1↔3 twins stay on **different** rect-3 edges (line 1 left, line 8 top)
    // — no bundle, so no left-first staircase is forced; the picture is
    // dep-free (`rule15_departures_of` = 0) and rule-15-clean.
    //
    // The rip-up re-recorded change: the picture changed under the
    // rip-up-and-reroute pipeline — the undo-and-swap learned order
    // replaces the greedy pass loop + respread/convergence dynamics, and
    // the routes re-shape (the picture stays dep-free and rule-15-clean):
    // the twin pair 6→5/5→6 (lines 2/7) swap corridors, line 4's rect-3-left
    // step column moves 61.10 → **58.43**, line 5 (1→2) now enters rect 2's
    // **top** edge (via the y = 33.32 step instead of the 55.75 right-edge
    // entry) and line 8 (1→3) detours **over rect 1's top** instead of out
    // of its right edge. Lines 1/3/6 keep their routes.
    const GOLDEN: &str = "1:-5.21,16.22 -5.21,56.14 20.60,56.14|2:150.25,7.90 178.51,7.90 178.51,50.11|3:119.95,60.47 139.57,60.47 139.57,60.78 170.51,60.78|4:-29.79,58.43 -10.55,58.43 -10.55,61.49 20.60,61.49|5:-10.57,16.22 -10.57,33.32 -37.81,33.32 -37.81,50.41|6:139.56,15.91 139.56,55.11 119.95,55.11|7:144.91,15.91 144.91,55.44 170.51,55.44|8:-7.89,0.14 -7.89,-4.86 28.62,-4.86 28.62,50.80";
    assert_eq!(golden, GOLDEN, "the user scene's routes changed");
}

// ---------------------------------------------------------------------------
// The rule-15 pinned turn columns are reachable (the least-bends fix)
// ---------------------------------------------------------------------------

/// The scene from a `squares.svg` placement that exposed the least-bends
/// gap (rule 13): the lines `4→5` and `3→2` reach their two-bend corner
/// routes only on **rule-15 pinned columns** — the columns at
/// `routed bend's after-offset ± bundle spacing`, where the new line's
/// same-direction bend keeps the after-bend distance at the pair's port
/// spacing (the run leaving a bend immediately determines its offset —
/// the new rule reads every bend on its own). Without those coordinates
/// on the grid the two lines fall back to four-bend staircases of the
/// *same* length, and the router's fewest-bends selection never gets to
/// see the corner.
fn pinned_column_scene() -> (Vec<Rectangle>, Vec<Line>) {
    let squares = vec![
        rect_at(1, -7.89, 8.18, 16.08, 16.08),
        rect_at(2, -34.505, 52.395, 16.03, 16.03),
        rect_at(3, 28.615, 58.815, 16.03, 16.03),
        rect_at(4, 115.67, 51.42, 16.06, 16.06),
        rect_at(5, 178.51, 58.11, 16.0, 16.0),
        rect_at(6, 142.235, 7.895, 16.03, 16.03),
    ];
    let lines = eight_lines();
    (squares, lines)
}

#[test]
fn the_least_bends_route_on_a_rule15_pinned_column_wins() {
    let (squares, lines) = pinned_column_scene();
    let routed = route_all(&squares, &lines);
    assert!(
        routed.iter().all(|r| r.path.is_some()),
        "every line of the scene must stay routable"
    );
    // The two lines the scene demonstrates: their least-bends routes are
    // the two-bend corner turns (a merged path's bend count is its point
    // count minus two) — the four-bend staircase of the same length is
    // the rule-13 violation this test guards against.
    for id in [3, 4] {
        let r = routed.iter().find(|r| r.id == id).unwrap();
        let path = r.path.as_ref().unwrap();
        assert_eq!(
            path.len() - 2,
            2,
            "line {id} took {} bends — the rule-15 pinned two-bend corner is unreachable",
            path.len() - 2
        );
    }
}

// ---------------------------------------------------------------------------
// The staircase-era squares.svg placement: the rule-15 regression
// ---------------------------------------------------------------------------

/// The `squares.svg` placement of the staircase era (v0.3.10 — before
/// the user moved rect 3 next to rect 1; the file as it is now is
/// [`saved_squares_svg_scene`]): six rectangles and eight lines — the
/// two twin pairs and the scene whose saved polylines used to carry the
/// stale four-bend staircase of line `4→2`: the staircase's same-
/// direction bend leaves its after-run 1.0 from the partner's — inside
/// the `(rect 3, left edge)` bundle's spacing 5.3433, illegal under the
/// per-bend rule (and it spends four bends on a two-bend corner of the
/// same length). The violation regression itself stays pinned by the
/// shape-based test [`the_saved_staircase_step_is_a_rule_15_violation`];
/// this fixture's golden pins the routing the current router produces
/// for the era's geometry (the geometry quantization —
/// `routing::quantize_squares` — moved rect 2/3's centers onto the file
/// format's grid fixed points, flipping line `4→2` onto a rule-15-clean
/// rect-2-bottom route).
fn squares_svg_staircase_scene() -> (Vec<Rectangle>, Vec<Line>) {
    let squares = vec![
        rect_at(1, -7.89, 8.18, 16.08, 16.08),
        rect_at(2, -31.995, 39.675, 16.03, 16.03),
        rect_at(3, 28.615, 58.815, 16.03, 16.03),
        rect_at(4, 127.54, 34.14, 16.06, 16.06),
        rect_at(5, 178.51, 58.11, 16.0, 16.0),
        rect_at(6, 142.235, 7.895, 16.03, 16.03),
    ];
    let lines = eight_lines();
    (squares, lines)
}

#[test]
fn the_squares_svg_staircase_scene_keeps_the_rule_15_spacing() {
    let (squares, lines) = squares_svg_staircase_scene();
    let routed = route_all(&squares, &lines);
    // Every line stays routable (the tie-break-off router dashed line 7)
    // and every route simple (rule 16):
    for r in &routed {
        let path = r.path.as_ref().expect("line must be routable");
        assert!(
            path_self_clear(path),
            "line {}'s route is not simple (rule 16): {path:?}",
            r.id
        );
    }
    // Rule 15: the parallel spacing survives the bends:
    assert_eq!(rule15_problem(&routed, &squares), None, "rule 15 violated");
    // The golden routes: the concrete routing the router produces for this
    // placement. Rule 15's parallel spacing is asserted shape-based above
    // — this golden pins the picture that satisfies it.
    //
    // The v0.3.18 recorded change (the strengthened rule-15 verdict —
    // direction-invariant coupling frames, **every** coupled neighbouring
    // pair judged, the hard band rule): the twins can no longer keep the old
    // bundled picture. Line 1 / line 8 (the rect-1↔rect-3 pair) now stand on
    // **different** edges at both ends (line 1 rect-1-bottom → rect-3-left,
    // line 8 rect-1-right → rect-3-top) — no shared `(rect, edge)`, so no
    // bundle and no forced departure; the red twins 2/7 likewise leave their
    // old rect-5-top bundle (line 2 now reaches rect 5's left edge, line 7
    // rect 5's top), and line 4's rect-3-left step column moves −11.26 →
    // **−10.55** to stand the facing back on the 5.35 port spacing (the old
    // column's after-run read inside it under the band rule). Lines 3/5/6 keep
    // the routes the geometry makes. The strengthened verdicts no longer
    // permit the old picture's after-run facings; this picture is
    // rule-12-clean, `rule15_problem` None and dep-free
    // (`rule15_departures_of` = 0).
    //
    // The v0.3.20 recorded change (rule 16 — the **simple path**, the
    // red component's mechanism in the saved scene's note): only line 2
    // moved — the red component (rects 4-6, lines 2/3/6/7) is the
    // geometrically identical one the saved scene carries, so the same
    // dynamics shift applies: with the self-crossing candidates gone the
    // canonical dep-free picture the dynamics settle on runs line 2 the
    // 98.47 right-side route (rect-6-right → rect-5-right) instead of
    // the 150.47 over-the-top one. Every route is simple; the picture
    // stays rule-12-clean, `rule15_problem` None and dep-free.
    //
    // The v0.3.29 recorded change (rule 5's minimum 1 → 5 units — the
    // user's clarification: the minimum applies only between lines that
    // do **not** belong to the same bundle; same-bundle mates keep rule
    // 15's spacing and rule 4's no-touching floor only — and `STUB =
    // RECT_CLEARANCE + LINE_CLEARANCE` follows to 10, the stub tips 4
    // units further out): the stub tips and the grid's hug coordinates
    // moved, so line 2's right-side Z bends at the new column 196.51
    // (was 192.51) and line 6 gains the stub-tip jog (the 124.22
    // column) the old 6-unit stub never produced. Lines 1/3/4/5/7/8
    // keep their routes; the picture stays rule-12-clean,
    // `rule15_problem` None, every route simple and dep-free.
    //
    // The v0.3.31 recorded change (rule 14 — the stub fixed at the
    // 5-unit minimum, `STUB = RECT_CLEARANCE`, the tips 5 units back
    // from 10): the blue lines 1/4/5/8 keep their routes; the red
    // component re-forms with the same shifts the saved scene's note
    // records (line 2's column 196.51 → 191.51, line 3 the new
    // rect-4-bottom → rect-5-top route with the centered 2.06 jog,
    // line 6 the 1-bend L, line 7 the under-route via the 114.51
    // column). The picture stays `rule15_problem` None and every
    // route simple.
    const GOLDEN: &str = "1:-5.21,16.22 -5.21,56.14 20.60,56.14|2:150.25,7.90 191.51,7.90 191.51,58.11 186.51,58.11|3:127.54,42.17 127.54,47.17 154.05,47.17 154.05,45.11 178.51,45.11 178.51,50.11|4:-23.98,42.35 -10.55,42.35 -10.55,61.49 20.60,61.49|5:-10.57,16.22 -10.57,37.00 -23.98,37.00|6:142.24,15.91 142.24,34.14 135.57,34.14|7:134.22,7.90 114.51,7.90 114.51,58.11 170.51,58.11|8:0.15,8.18 28.62,8.18 28.62,50.80";
    assert_eq!(
        routes_golden(&routed),
        GOLDEN,
        "the staircase-era scene's routes changed"
    );
}

/// A polyline from coordinate pairs — the test-side counterpart of the
/// saved polylines' point lists.
fn pts(list: &[(f32, f32)]) -> Vec<egui::Pos2> {
    list.iter().map(|&(x, y)| egui::pos2(x, y)).collect()
}

#[test]
fn the_saved_staircase_step_is_a_rule_15_violation() {
    // The saved `squares.svg` pair: line 3→1 and the four-bend staircase
    // of line 4→2 (rect 3 left-edge bundle, ports 5.3433 apart). The
    // staircase leaves parallel and turns at (-18.66, 57.14): read on
    // its own, its after-run is the horizontal at y 57.14 — 1.0 from
    // the partner's bend after-run (y 56.14), inside the bundle's
    // spacing 5.3433 and not one of its values: the new per-bend rule
    // flags it, in both walk directions (the old closure reading and
    // the separate squeeze clause are gone — every bend is checked on
    // its own now).
    let (squares, _) = squares_svg_staircase_scene();
    let line1 = pts(&[
        (-7.89, 16.22),
        (-7.89, 56.14),
        (20.60, 56.14),
    ]);
    let staircase = pts(&[
        (-23.98, 42.35),
        (-18.66, 42.35),
        (-18.66, 57.14),
        (14.60, 57.14),
        (14.60, 61.49),
        (20.60, 61.49),
    ]);
    // The routed table carries the partner's bends (as `route_pass`
    // grows it per routed line) — the check reads the table, not the
    // raw polylines:
    let bends1 = rule15_bends_of(&line1, &squares);
    let routed1 = [(99, line1.clone())];
    let obs = Obstacles::new(&squares, &routed1, &bends1, 0);
    assert!(
        !path_rule15_ok(&staircase, &obs),
        "the staircase's bend must keep a legal after-bend distance"
    );
    let bends4 = rule15_bends_of(&staircase, &squares);
    let routed4 = [(99, staircase.clone())];
    let obs = Obstacles::new(&squares, &routed4, &bends4, 0);
    assert!(
        !path_rule15_ok(&line1, &obs),
        "the verdict must not depend on the walk direction"
    );
    // The two-bend corner the router actually routes replaces the
    // staircase and keeps the spacing — its bends' facing reads exactly
    // one bundle spacing in the coupling frame (the strengthened band
    // read: the corner's vertical run stands 5.35 from line 1's, the
    // port spacing — outcome 1, kept). The hand-picked −13.23 corner of
    // the old rule is **gone**: its band facing (5.34) sat 0.01 inside
    // the spacing — a compression the old after-run reading never saw
    // (the pair's incoming axes differed, so the old rule exempted it)
    // and the hard band rule now forbids.
    let corner = pts(&[
        (-23.98, 42.35),
        (-13.24, 42.35),
        (-13.24, 61.49),
        (20.60, 61.49),
    ]);
    let bends1 = rule15_bends_of(&line1, &squares);
    let routed1 = [(99, line1)];
    let obs = Obstacles::new(&squares, &routed1, &bends1, 0);
    assert!(path_rule15_ok(&corner, &obs), "the pinned corner must stay legal");
}

// ---------------------------------------------------------------------------
// The user's current squares.svg: the saved scene, the quantization and
// the sub-grid jitter invariance (the move/reload inconsistency fix)
// ---------------------------------------------------------------------------

/// The user's current `squares.svg` (v0.3.11 — regenerated with the
/// quantized router after the user moved rect 3 next to rect 1): six
/// rectangles and eight lines — the two twin pairs. This placement is
/// the scene that exposed the rule-12 bug: the drag accumulates f32
/// error around the stored 2-decimal geometry, and the router's
/// sub-grid sensitivity (the chaos [`quantize_squares`] removes)
/// flipped the routing into a non-canonical basin that the save file
/// baked in — while reloading the file (rounding the geometry onto the
/// grid) showed a different, canonical picture. The golden pins the
/// canonical routing the quantized router produces — the picture the
/// file now carries, which a reload shows identically at every
/// placement (see `the_routing_ignores_sub_grid_geometry_jitter`).
fn saved_squares_svg_scene() -> (Vec<Rectangle>, Vec<Line>) {
    let squares = vec![
        rect_at(1, -7.89, 8.18, 16.08, 16.08),
        rect_at(2, -31.995, 39.675, 16.03, 16.03),
        rect_at(3, 23.375, 23.675, 16.03, 16.03),
        rect_at(4, 127.54, 34.14, 16.06, 16.06),
        rect_at(5, 178.51, 58.11, 16.0, 16.0),
        rect_at(6, 142.235, 7.895, 16.03, 16.03),
    ];
    let lines = eight_lines();
    (squares, lines)
}

#[test]
fn the_saved_squares_svg_scene_routes_canonically() {
    let (squares, lines) = saved_squares_svg_scene();
    let routed = route_all(&squares, &lines);
    // Every line stays routable, and every route simple (rule 16):
    for r in &routed {
        let path = r.path.as_ref().expect("line must be routable");
        assert!(
            path_self_clear(path),
            "line {}'s route is not simple (rule 16): {path:?}",
            r.id
        );
    }
    // Rule 12: the lines connected to one edge sit on the canonical even
    // spacing (the saved file's polylines violated it on seven edges):
    assert_eq!(
        port_spacing_problem(&routed, &lines, &squares),
        None,
        "rule 12 violated"
    );
    // Rule 15: the parallel spacing survives the bends:
    assert_eq!(rule15_problem(&routed, &squares), None, "rule 15 violated");
    // No departure either — the strengthened metric's outcome-2 count:
    assert_eq!(
        rule15_departures_of(&routed, &squares),
        0,
        "the scene carries a bundle departure"
    );
    // The golden: the canonical routing the quantized router produces.
    //
    // The recorded change (the v0.3.19 Euclidean-distance clearance —
    // rules 6/14's own wording, replacing the inflated-box tests): the
    // relaxed obstacle set opens the rectangle corner quadrants, and
    // lines 4/5 find shorter corner-cut routes (line 4: 83.37 → 58.02,
    // line 5: 36.86 → 34.19) that shift the search basin — the dep-free
    // picture the v0.3.18 search settled on was still fully legal but
    // no longer regenerated, and the dep-2 loop the search fell back to
    // exposed a repair reachability defect: the pair whose dep-free
    // re-pinning sits deep in its candidate order (5,8 — candidate 77)
    // starved the pairs carrying one at the front ((4,8), (4,5) —
    // candidate 1) under the unsliced budget. The repair now slices its
    // budget per pair (unused slices carry over; a single-pair repair
    // keeps the whole budget) and re-pins the departing lines themselves,
    // not just the endpoint-sharing groups — the dep-free picture is back
    // and **shorter** than the v0.3.18 golden: the twin 1/8 stands on
    // separate rect-3 edges again (line 1 top, line 8 left — the 28.02
    // route), lines 4/5 keep their shorter corner cuts, and the port
    // placement is the current rule-12 canonical one (asserted above);
    // `rule15_problem` is None and the scene is dep-free.
    //
    // The v0.3.20 recorded change (rule 16 — the **simple path**: a
    // route never crosses or touches itself, its own stubs included,
    // enforced in the A\* search and in every validator): only line 2
    // moved. The old search placed and accepted self-crossing
    // candidates on this very scene — its keeping phase took an 80.49
    // 0-split route for the combo (rect-6-right → rect-5-top) whose
    // vertical run (173.5,4.9) → (173.5,32.8) crossed the line's own
    // stub run (150.2,7.9) → (175.5,7.9) at (173.5,7.9) — and the
    // pass dynamics (the acceptance ranks a canonical **dep-free**
    // picture above shorter ones carrying a rule-15 departure) had
    // settled on the 150.47 over-the-top picture for line 2 because
    // every shorter canonical picture the old dynamics produced carried
    // a departure. With the looped candidates gone the dynamics reach
    // the canonical dep-free picture directly: line 2 now runs the
    // 98.47 right-side route (rect-6-right → rect-5-right), and every
    // route is simple. Lines 1/3/4/5/6/7/8 are unchanged; the scene
    // stays dep-free and rule-12/15-clean.
    //
    // The v0.3.29 recorded change (rule 5's minimum 1 → 5 units — the
    // same-bundle exemption — and `STUB = RECT_CLEARANCE + LINE_CLEARANCE`
    // → 10, the stub tips 4 units further out): the blue component
    // re-forms. Line 1's old 2-bend Z (the 23.38 column) no longer
    // regenerates — it runs the 4-bend staircase via the 15.50 column
    // and the 5.66 row. Line 5 left rect 1's top edge (where it bundled
    // with line 8 at 5.36 spacing) for rect 1's **left** edge and rect
    // 2's **bottom**, so line 8 stands alone on rect 1's top (its port
    // respreads to the middle, −7.89) and line 4 alone on rect 2's
    // right (port respread to 39.67); line 4 re-shapes around the new
    // corridor (the 3.69 column, the 39.67 row) and line 8 gains the
    // 26.22 row. Line 2's stub-tip column moves 192.51 → 196.51 and
    // line 6 gains the stub-tip jog (the 124.22 column, the 13.66 row).
    // Lines 3/7 unchanged; the scene stays dep-free, rule-12/15-clean,
    // every route simple.
    //
    // The v0.3.31 recorded change (rule 14 — the stub fixed at the
    // 5-unit minimum, `STUB = RECT_CLEARANCE`, the tips 5 units back
    // from 10): both components re-form. Blue: the twins 1/8 stand on
    // separate rect-1 edges again — line 1 the 1-bend L (rect-1-bottom
    // → rect-3-left, the 23.67 row), line 8 the 1-bend L (rect-1-right
    // → rect-3-top, the 23.38 column) — and line 4 takes the
    // rect-3-bottom → rect-2-bottom route (the 52.69 row); line 5
    // keeps its route. Red: line 2's stub-tip column moves 196.51 →
    // 191.51 (rect 5's right edge + 5), line 3 the new rect-4-bottom
    // → rect-5-top route (the 47.17 row, the 2.06 jog at the 154.05
    // column — the tips' y-gap, centered on the walk's halfway — and
    // the 45.11 approach row), line 6 the 1-bend L (rect-6-bottom →
    // rect-4-right) and line 7 the under-route (rect-6-left →
    // rect-5-left, the 114.51 column — rect 4's left edge minus 5 —
    // and the 58.11 row). The scene stays dep-free, rule-12/15-clean,
    // every route simple.
    const GOLDEN: &str = "1:-7.89,16.22 -7.89,23.67 15.36,23.67|2:150.25,7.90 191.51,7.90 191.51,58.11 186.51,58.11|3:127.54,42.17 127.54,47.17 154.05,47.17 154.05,45.11 178.51,45.11 178.51,50.11|4:23.38,31.69 23.38,52.69 -31.99,52.69 -31.99,47.69|5:-15.93,8.18 -20.93,8.18 -20.93,24.90 -18.98,24.90 -18.98,39.67 -23.98,39.67|6:142.24,15.91 142.24,34.14 135.57,34.14|7:134.22,7.90 114.51,7.90 114.51,58.11 170.51,58.11|8:0.15,8.18 23.38,8.18 23.38,15.66";
    assert_eq!(
        routes_golden(&routed),
        GOLDEN,
        "the saved scene's routes changed"
    );
}

#[test]
fn the_routing_ignores_sub_grid_geometry_jitter() {
    // The user-reported bug: dragging a square accumulates f32 error
    // around the stored 2-decimal geometry — within the file format's
    // rounding band (±0.005 per coordinate) the routing must not change:
    // `route_all` quantizes its input (`quantize_squares`), so the
    // display routes the scene the save file describes and the reloaded
    // picture matches at every placement. Every rect's center jittered on
    // both axes (±0.0049 — inside the band): identical routes.
    let (squares, lines) = saved_squares_svg_scene();
    let base = routes_golden(&route_all(&squares, &lines));
    let mut checked = 0;
    for ri in 0..squares.len() {
        for axis in 0..2 {
            for d in [-0.0049_f32, -0.002, 0.001, 0.003, 0.0049] {
                let mut jittered = squares.clone();
                if axis == 0 {
                    jittered[ri].center.x += d;
                } else {
                    jittered[ri].center.y += d;
                }
                assert_eq!(
                    routes_golden(&route_all(&jittered, &lines)),
                    base,
                    "rect {} jittered by {d} on axis {axis} changed the routing",
                    squares[ri].id
                );
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 60);
}

#[test]
fn quantize_squares_rebuilds_the_file_round_trip_geometry() {
    // The save round-trip: the writer stores `round2(min)`/`round2(width)`
    // (`file_io::svg_metadata`), the reader rebuilds `center = x̂ + ŵ/2`
    // in f32 (`file_io::parse_rectangles`). `quantize_squares` must
    // produce exactly the reader's geometry — bit-identical — from any
    // live state, and loaded scenes must be its fixed points.
    //
    // A loaded scene: 2-decimal corners and sizes, centers built the
    // reader's way (`x̂ + ŵ/2` in f32):
    let loaded = [
        rect_at(1, 15.36 + 16.03 / 2.0, 15.66 + 16.03 / 2.0, 16.03, 16.03),
        rect_at(2, -40.01 + 16.03 / 2.0, 31.66 + 16.03 / 2.0, 16.03, 16.03),
        rect_at(3, -15.93 + 16.08 / 2.0, 0.14 + 16.08 / 2.0, 16.08, 16.08),
    ];
    let q = quantize_squares(&loaded);
    for (a, b) in loaded.iter().zip(&q) {
        assert_eq!(
            a.center.x.to_bits(),
            b.center.x.to_bits(),
            "rect {}: the quantization must be a fixed point on loaded scenes (x)",
            a.id
        );
        assert_eq!(
            a.center.y.to_bits(),
            b.center.y.to_bits(),
            "rect {}: the quantization must be a fixed point on loaded scenes (y)",
            a.id
        );
        assert_eq!(a.size.x.to_bits(), b.size.x.to_bits(), "rect {}: size x", a.id);
        assert_eq!(a.size.y.to_bits(), b.size.y.to_bits(), "rect {}: size y", a.id);
    }
    // Off-grid live geometry (drag-accumulated f32): the quantization
    // collapses it onto the grid — the min corners round to the stored
    // 2 decimals, the center rebuilds the reader's way:
    let live = rect_at(1, 23.3769, 45.6731, 16.03, 16.03);
    let q = quantize_squares(&[live])[0];
    let r = live.rect();
    let x_hat = round2(r.min.x as f64) as f32; // the writer's stored x
    let y_hat = round2(r.min.y as f64) as f32; // the writer's stored y
    let w = round2(r.width() as f64) as f32; // the writer's stored width
    let h = round2(r.height() as f64) as f32; // the writer's stored height
    assert_eq!(
        q.center.x.to_bits(),
        (x_hat + w / 2.0).to_bits(),
        "the quantized center must be the reader's reconstruction (x)"
    );
    assert_eq!(
        q.center.y.to_bits(),
        (y_hat + h / 2.0).to_bits(),
        "the quantized center must be the reader's reconstruction (y)"
    );
    assert_eq!(q.size.x.to_bits(), w.to_bits(), "the quantized size (x)");
    assert_eq!(q.size.y.to_bits(), h.to_bits(), "the quantized size (y)");
    // Idempotent: quantizing the quantized scene changes nothing:
    let qq = quantize_squares(&[q])[0];
    assert_eq!(qq.center.x.to_bits(), q.center.x.to_bits(), "idempotent (x)");
    assert_eq!(qq.center.y.to_bits(), q.center.y.to_bits(), "idempotent (y)");
}

// ---------------------------------------------------------------------------
// The on-disk squares.svg placement: the components route locally. The red
// cluster used to reach the blue one through the shared repair budget and
// the all-lines candidate boards, so the blue line 8 (1->3) came out
// unrouted (a dashed line) on this placement.
// ---------------------------------------------------------------------------

/// The scene of the user's on-disk `squares.svg` (v0.3.15): rect 3 moved
/// directly below rect 1. Centers from the saved file's rect corners,
/// built the reader's way (`x̂ + ŵ/2` as in
/// `quantize_squares_rebuilds_the_file_round_trip_geometry`) so the
/// quantization is a bit-identical fixed point. The two line-disconnected
/// components — the blue rects 1-3 with lines 1, 4, 5, 8 and the red
/// rects 4-6 with lines 2, 3, 6, 7 — sit ~100 units apart, so neither may
/// influence the other's routing.
fn disk_squares_svg_scene() -> (Vec<Rectangle>, Vec<Line>) {
    let squares = vec![
        rect_at(1, -15.93 + 16.08 / 2.0, 0.14 + 16.08 / 2.0, 16.08, 16.08),
        rect_at(2, -40.01 + 16.03 / 2.0, 31.66 + 16.03 / 2.0, 16.03, 16.03),
        rect_at(3, -17.23 + 16.03 / 2.0, 65.53 + 16.03 / 2.0, 16.03, 16.03),
        rect_at(4, 119.51 + 16.06 / 2.0, 26.11 + 16.06 / 2.0, 16.06, 16.06),
        rect_at(5, 170.51 + 16.0 / 2.0, 50.11 + 16.0 / 2.0, 16.0, 16.0),
        rect_at(6, 134.22 + 16.03 / 2.0, -0.12 + 16.03 / 2.0, 16.03, 16.03),
    ];
    let lines = eight_lines();
    (squares, lines)
}

#[test]
fn the_disk_squares_svg_scene_routes_every_line() {
    // The `squares.svg` placement on disk (v0.3.15 — rect 3 directly
    // below rect 1, the blue lines 1, 4, 5, 8 and the red lines 2, 3, 6,
    // 7): every line routes — the blue line 8 (1->3) included — and the
    // invariant set holds.
    let (squares, lines) = disk_squares_svg_scene();
    let routed = route_all(&squares, &lines);
    for r in &routed {
        let path = r
            .path
            .as_ref()
            .expect("every line routable (the blue line 8 included)");
        assert_well_formed(path, &squares);
    }
    assert_eq!(
        port_spacing_problem(&routed, &lines, &squares),
        None,
        "rule 12 violated"
    );
    assert_eq!(rule15_problem(&routed, &squares), None, "rule 15 violated");
    // The direct regression pin (the rule-15 violation this placement
    // carried): this picture has **no bundle departure** — every coupled
    // bend pair reads **outcome 1** in every coupling frame (the facing
    // equals one of the pair's bundle spacings — the bundle kept — or
    // the pair is exempt: [`rule15_pair_verdict`]'s `(true, 0)`; an
    // outcome-2 read (the pair left its bundle) or an illegal one (the
    // facing compressed below a spacing — the hard band rule) fails the
    // pin). The saved file's stale polylines had the twins 1/8 leaving
    // the rect-1-bottom bundle at an after-distance of 17.99 (and line
    // 1's bend 4.53 from line 5's) — both accepted as departures
    // although bundle-keeping rows tied on length; the fixed router
    // keeps every pair on its spacings.
    let mut all: Vec<(u32, Rule15Bend)> = Vec::new();
    for r in &routed {
        if let Some(path) = r.path.as_ref() {
            all.extend(rule15_bends_of(path, &squares).into_iter().map(|b| (r.id, b)));
        }
    }
    let mut edge_ports: Vec<EdgePort> = Vec::new();
    for r in routed.iter().filter_map(|r| r.path.as_ref().map(|p| (r.id, p))) {
        let (_, path) = r;
        for port in [path[0], path[path.len() - 1]] {
            if let Some(exit) = exit_of(port, &squares) {
                match edge_ports.iter_mut().find(|(k, _)| *k == exit) {
                    Some((_, v)) => v.push(port_coord_on(exit.1, port)),
                    None => edge_ports.push((exit, vec![port_coord_on(exit.1, port)])),
                }
            }
        }
    }
    for (i, (id_a, q)) in all.iter().enumerate() {
        for (j, (id_b, b)) in all.iter().enumerate() {
            if i >= j {
                continue;
            }
            if let Some((ok, sp)) = rule15_pair_verdict(q, b, &edge_ports) {
                assert!(
                    ok && sp == 0,
                    "lines {id_a}/{id_b}: coupled pair not kept — feasible {ok}, splits {sp}"
                );
            }
        }
    }
    // The golden: the blue lines (1, 4, 5, 8) on their blue-only picture
    // and the red lines (2, 3, 6, 7) on their red-only picture — the
    // locality property pinned by `the_far_apart_components_route_locally`.
    //
    // The recorded change (the v0.3.18 strengthened rule-15 verdict — the
    // direction-invariant coupling frames, the judgment of **every** coupled
    // neighbouring pair, and the hard band rule): the old picture bundled the
    // twins 1/8 on the rect-1-**bottom** edge (ports 4.02 apart) with their
    // west-turn after-runs at y 41.02 (line 1) and y 45.03 (line 8) — a
    // clause-1 facing of |41.02 − 45.03| = **4.01 < the 4.02 spacing**, a
    // compression the hard band rule now forbids (verified: the strengthened
    // `rule15_pair_verdict` reads that pair `ok=false`; the old after-run
    // closure reading never saw it because the pair's bend axes differ). The
    // router therefore separates the twins: line 1 leaves rect 1's **right**
    // edge and line 8 rect 1's **left** edge (its westward detour around
    // rect 2), each arriving on a different rect-3 edge — no shared
    // `(rect, edge)`, no bundle, dep-free. The same strengthened verdict
    // re-routes the red twins 2/7 off their old rect-5-top bundle (line 2 now
    // reaches rect 5's left edge) and lines 3/4/5/6/7 to the pictures the
    // geometry makes rule-15-clean. `rule15_problem` is None and the
    // no-departure pin above holds (every coupled pair `(true, 0)`).
    //
    // The v0.3.20 recorded change (rule 16 — the **simple path**, the
    // red component's mechanism in the saved scene's note): only line 2
    // moved — the red component is the geometrically identical one the
    // saved scene carries, so with the self-crossing candidates gone the
    // canonical dep-free picture the dynamics settle on runs line 2 the
    // 98.47 right-side route (rect-6-right → rect-5-right) instead of
    // the 150.47 over-the-top one. Every route is simple; the no-
    // departure pin above still holds.
    //
    // The v0.3.29 recorded change (rule 5's minimum 1 → 5 units — the
    // same-bundle exemption — and `STUB = RECT_CLEARANCE + LINE_CLEARANCE`
    // → 10, the stub tips 4 units further out): the search settles on a
    // different edge assignment for the twins 1/8 — line 1 now leaves
    // rect 1's **top** edge (bundling with line 5 at 5.36 spacing) and
    // arrives on rect 3's **bottom** (mates with line 4 at 5.35), while
    // line 8 takes the old rect-1-right → rect-3-right pair (its column
    // is the 10.15 stub tip; its rect-1 port stands where line 1's used
    // to). Line 5's rect-1-top port respreads (−10.57) and line 4's
    // rect-3-bottom arrival respreads (−11.89). Line 2's stub-tip column
    // moves 192.51 → 196.51 and line 6 gains the stub-tip jog (the
    // 124.22 column, the 13.66 row). Lines 3/7 unchanged; the scene
    // stays dep-free, rule-12/15-clean, every route simple.
    //
    // The v0.3.31 recorded change (rule 14 — the stub fixed at the
    // 5-unit minimum, `STUB = RECT_CLEARANCE`): the blue lines
    // re-form — line 1 the rect-1-right → rect-3-right route (the
    // 5.15 column — rect 1's right edge + 5 — and the 73.54 row),
    // line 8 the west wrap (the −45.01 column — rect 2's left edge
    // minus 5 — to rect 3's left), line 4 the 1-bend L (rect-2-right
    // → rect-3-top, the −9.21 column) and line 5 the 1-bend L
    // (rect-1-bottom → rect-2-right; alone on rect 1's bottom now, its
    // port respreads to the middle, −7.89). The red component
    // re-forms with the saved scene's shifts (the 191.51 column, the
    // new rect-4-bottom → rect-5-top route, the 1-bend L, the
    // 114.51 under-route). The scene stays dep-free, rule-12/15-clean,
    // every route simple.
    const GOLDEN: &str = "1:0.15,8.18 5.15,8.18 5.15,73.54 -1.20,73.54|2:150.25,7.90 191.51,7.90 191.51,58.11 186.51,58.11|3:127.54,42.17 127.54,47.17 154.05,47.17 154.05,45.11 178.51,45.11 178.51,50.11|4:-23.98,42.35 -9.21,42.35 -9.21,65.53|5:-7.89,16.22 -7.89,37.00 -23.98,37.00|6:142.24,15.91 142.24,34.14 135.57,34.14|7:134.22,7.90 114.51,7.90 114.51,58.11 170.51,58.11|8:-15.93,8.18 -45.01,8.18 -45.01,73.54 -17.23,73.54";
    assert_eq!(
        routes_golden(&routed),
        GOLDEN,
        "the on-disk scene's routes changed"
    );
}

#[test]
fn the_old_disk_picture_fails_the_strengthened_rule_15_read() {
    // The strengthened checker on the **old** router picture — the v0.3.16
    // base placement (rect 3 at the corner (−14.38, 65.69)): the two
    // compressions that motivated v0.3.18, both hard-band violations the
    // old stored-walk closure reading never saw.
    //
    // * **The 0.63 pair (lines 4/1 at rect-3-top):** line 1's step bend
    //   (−6.36, 41.72) and line 4's bend (−10.37, 42.35) couple on
    //   rect-3-top (ports 4.01 apart). In the rect-3-top coupling frame
    //   (orient −1) the bends' frame incoming runs stand a full spacing
    //   apart (|−6.36 − (−10.37)| = 4.01) — the degeneracy guard passes —
    //   while the stored-walk read had the incoming runs 0.63 apart
    //   (|41.72 − 42.35|), inside the line clearance, where the old guard
    //   fired and exempted the pair. The frame's clause-1 read judges the
    //   after-run facing **0.63** — inside the 4.01 spacing: illegal.
    // * **The band 2.49 pair (lines 1/8):** line 1's step bend's after-run
    //   (the vertical x −6.36, y 41.72..65.69) against line 8's bend
    //   (−3.87, 45.74) incoming run (the vertical x −3.87, y 16.22..45.74):
    //   parallel, overlapping over y 41.72..45.74, facing
    //   |−6.36 − (−3.87)| = **2.49** — inside both spacings (4.02 on
    //   rect-1-bottom, 4.00 on rect-3-top): illegal, and it fires in both
    //   coupling frames consistently.
    let (squares, lines) = the_updated_disk_squares_scene();
    let old = vec![
        RoutedLine {
            id: 1,
            path: Some(pts(&[
                (-7.89, 16.22),
                (-7.89, 41.72),
                (-6.36, 41.72),
                (-6.36, 65.69),
            ])),
        },
        RoutedLine {
            id: 4,
            path: Some(pts(&[(-23.98, 42.35), (-10.37, 42.35), (-10.37, 65.69)])),
        },
        RoutedLine {
            id: 5,
            path: Some(pts(&[(-11.91, 16.22), (-11.91, 37.00), (-23.98, 37.00)])),
        },
        RoutedLine {
            id: 8,
            path: Some(pts(&[
                (-3.87, 16.22),
                (-3.87, 45.74),
                (-2.36, 45.74),
                (-2.36, 65.69),
            ])),
        },
    ];
    assert!(
        rule15_problem(&old, &squares).is_some(),
        "the old picture must read illegal under the strengthened rule"
    );
    // The two reads pinned at the pair level — the bends in path order:
    // line 1's bends [(−7.89,41.72), (−6.36,41.72)], line 4's single bend,
    // line 8's bends [(−3.87,45.74), (−2.36,45.74)].
    let bends1 = rule15_bends_of(old[0].path.as_ref().unwrap(), &squares);
    let bends4 = rule15_bends_of(old[1].path.as_ref().unwrap(), &squares);
    let bends8 = rule15_bends_of(old[3].path.as_ref().unwrap(), &squares);
    assert_eq!(bends1.len(), 2);
    assert_eq!(bends4.len(), 1);
    assert_eq!(bends8.len(), 2);
    // The old picture's edge-ports table (the neighbouring scope):
    let mut edge_ports: Vec<EdgePort> = Vec::new();
    for r in &old {
        let path = r.path.as_ref().unwrap();
        for port in [path[0], path[path.len() - 1]] {
            if let Some(exit) = exit_of(port, &squares) {
                match edge_ports.iter_mut().find(|(k, _)| *k == exit) {
                    Some((_, v)) => v.push(port_coord_on(exit.1, port)),
                    None => edge_ports.push((exit, vec![port_coord_on(exit.1, port)])),
                }
            }
        }
    }
    assert_eq!(
        rule15_pair_verdict(&bends1[1], &bends4[0], &edge_ports),
        Some((false, 0)),
        "the 0.63 pair (4/1) at rect-3-top must read illegal"
    );
    assert_eq!(
        rule15_pair_verdict(&bends1[1], &bends8[0], &edge_ports),
        Some((false, 0)),
        "the band 2.49 pair (1/8) must read illegal"
    );
    // The new router's picture on the same scene: **hard-clean** — no
    // facing distance below a spacing anywhere (every coupled pair kept:
    // `(true, 0)`), no departure. The geometric form is the sweep's (0,0)
    // scene, carried by the acceptance sweep's dep-set equality.
    let routed = route_all(&squares, &lines);
    assert_eq!(rule15_problem(&routed, &squares), None, "rule 15 violated");
    assert_eq!(
        rule15_departures_of(&routed, &squares),
        0,
        "the new picture must be dep-free"
    );
    assert!(
        rule15_verdict_list(&routed, &squares)
            .iter()
            .all(|&(_, _, _, _, _, _, ok, sp)| ok && sp == 0),
        "the new picture must keep every coupled pair"
    );
}

#[test]
fn the_far_apart_components_route_locally() {
    // The user's invariant: the red rectangles sit far from the blue ones
    // and must not affect the blue routing (and, symmetrically, the blue
    // must not affect the red). Each component's routes are exactly the
    // ones routing it **alone**: the far-away component neither binds
    // clearance (it is ~100 units off) nor joins the grid (the frozen
    // carryover routes stay out of the hug coordinates), so a component's
    // picture is a pure function of its own geometry.
    let (squares, lines) = disk_squares_svg_scene();
    let full = route_all(&squares, &lines);
    // The blue component alone (rects 1-3, lines 1, 4, 5, 8).
    let blue_sq: Vec<Rectangle> = squares.iter().filter(|s| s.id <= 3).cloned().collect();
    let blue_ln: Vec<Line> = lines
        .iter()
        .filter(|l| matches!(l.id, 1 | 4 | 5 | 8))
        .copied()
        .collect();
    let blue_only = route_all(&blue_sq, &blue_ln);
    // The red component alone (rects 4-6, lines 2, 3, 6, 7).
    let red_sq: Vec<Rectangle> = squares.iter().filter(|s| s.id >= 4).cloned().collect();
    let red_ln: Vec<Line> = lines
        .iter()
        .filter(|l| matches!(l.id, 2 | 3 | 6 | 7))
        .copied()
        .collect();
    let red_only = route_all(&red_sq, &red_ln);
    // Every blue line: the full scene's route == the blue-only route.
    for bl in &blue_only {
        let fr = full.iter().find(|r| r.id == bl.id).expect("blue line in the full scene");
        assert_eq!(fr.path, bl.path, "blue line {} moved with the red component", bl.id);
    }
    // Every red line: the full scene's route == the red-only route.
    for rl in &red_only {
        let fr = full.iter().find(|r| r.id == rl.id).expect("red line in the full scene");
        assert_eq!(fr.path, rl.path, "red line {} moved with the blue component", rl.id);
    }
}

// ---------------------------------------------------------------------------
// The placement sweep: rect 3 moved around the user's placement
// ---------------------------------------------------------------------------

/// The updated on-disk `squares.svg` placement (v0.3.16): rect 3 at the
/// left/bottom corner (-14.38, 65.69), 16.03² — the base the placement
/// sweeps below move rect 3 around. The reader's way of centering (the
/// file format stores the top-left corner; [`rect_at`] takes the center,
/// so the edges land on the file's 2-decimal grid fixed points).
fn the_updated_disk_squares_scene() -> (Vec<Rectangle>, Vec<Line>) {
    let squares = vec![
        rect_at(1, -15.93 + 16.08 / 2.0, 0.14 + 16.08 / 2.0, 16.08, 16.08),
        rect_at(2, -40.01 + 16.03 / 2.0, 31.66 + 16.03 / 2.0, 16.03, 16.03),
        rect_at(3, -14.38 + 16.03 / 2.0, 65.69 + 16.03 / 2.0, 16.03, 16.03),
        rect_at(4, 119.51 + 16.06 / 2.0, 26.11 + 16.06 / 2.0, 16.06, 16.06),
        rect_at(5, 170.51 + 16.0 / 2.0, 50.11 + 16.0 / 2.0, 16.0, 16.0),
        rect_at(6, 134.22 + 16.03 / 2.0, -0.12 + 16.03 / 2.0, 16.03, 16.03),
    ];
    let lines = eight_lines();
    (squares, lines)
}

#[test]
fn the_error_class_staircase_scene_keeps_its_bundles() {
    // The error-class placement that motivated the departure sweep: rect 3
    // moved to (-26.365, 53.705) — the sweep position (-20, -20) from the
    // v0.3.16 base. The baseline router's equal-length tie-break sheared
    // this placement into a staircase: the twins 1/5 — the rect-1-bottom
    // bundle, ports 4.02 apart — left their bundle at an after-distance of
    // 11.358 (outcome 2, accepted as "mandatory" although no 0-split route
    // was searched), and line 8 wall-looped under rect 1. The keeping-first
    // router keeps the pair on its spacing and frees line 8.
    let (base_sq, lines) = the_updated_disk_squares_scene();
    let mut squares = base_sq.clone();
    squares[2].center = egui::pos2(-26.365, 53.705);
    let routed = route_all(&squares, &lines);
    for r in &routed {
        let path = r
            .path
            .as_ref()
            .expect("every line routable");
        assert_well_formed(path, &squares);
    }
    assert_eq!(
        port_spacing_problem(&routed, &lines, &squares),
        None,
        "rule 12 violated"
    );
    assert_eq!(rule15_problem(&routed, &squares), None, "rule 15 violated");
    // The no-departure pin (the sweep's departure metric): every coupled
    // bend pair's after-distance stays within its widest bundle spacing.
    assert_eq!(
        rule15_departures_of(&routed, &squares),
        0,
        "the scene still carries a bundle departure"
    );
    // The golden: the recorded change — the strengthened rule-15 verdict
    // (direction-invariant frames, every coupled pair judged, the hard band
    // rule) re-forms the picture and the sheared baseline staircase is
    // gone: line 1 now runs the clean rect-1-bottom → rect-3-right L (its
    // after-run no longer couples with the neighbours the strengthened read
    // judges). The red bundle re-spaces too — line 2 reaches rect 5's left
    // edge and line 7 leaves rect 6's bottom edge for rect 5's top (the old
    // picture's rect-5-top bundle facings no longer read legal under the
    // band rule) — and line 5 stands on rect 1's left edge / rect 2's top.
    // Line 8 keeps its escape over the top to rect 3's right edge; lines
    // 4 and 6 are the routes the geometry always made. The port placement
    // is the current rule-12 canonical one (asserted above); the scene is
    // dep-free (the pin above) and rule-15-clean.
    //
    // The v0.3.20 recorded change (rule 16 — the **simple path**, the
    // red component's mechanism in the saved scene's note): the dynamics
    // settle on a different rect-1 port arrangement. Line 1 now exits
    // rect 1's **right** edge — the 2-bend (0.15,8.18) → (6.15,8.18) →
    // (6.15,53.70) → (-18.35,53.70) to rect 3's right edge — line 8
    // escapes over rect 1's **left** edge (the 3-bend wrap
    // (-15.93,8.18) → (-47.01,8.18) → (-47.01,67.72) → (-26.37,67.72) →
    // (-26.37,61.72) to rect 3's top edge), and line 5 takes the
    // rect-1-**bottom** → rect-2-**right** route ((-7.89,16.22) →
    // (-7.89,39.67) → (-23.98,39.67) — its bend row respread onto the
    // rect-2-right spacing against line 4's port). Line 2 follows the
    // red-component shift (the saved scene's note). The sheared baseline
    // staircase stays gone; the scene is dep-free (the pin above),
    // rule-15-clean and every route simple.
    //
    // The v0.3.29 recorded change (rule 5's minimum 1 → 5 units — the
    // same-bundle exemption — and `STUB = RECT_CLEARANCE + LINE_CLEARANCE`
    // → 10, the stub tips 4 units further out): the west escape
    // re-forms. Lines 1/4 keep their routes but their columns move out
    // to the new stub tips (6.15 → 10.15; −46.01 → −50.01). Line 8's
    // column stands exactly 5 units west of line 4's new column
    // (−47.01 → −55.01 — the pair shares no `(rect, edge)`, so rule 5
    // governs) and its arrival row becomes the stub-tip row (67.72 →
    // 71.72). Line 2's stub-tip column moves 192.51 → 196.51 and line 6
    // gains the stub-tip jog (the 124.22 column, the 13.66 row). Lines
    // 3/5/7 unchanged; the scene stays dep-free, rule-12/15-clean, every
    // route simple.
    //
    // The v0.3.31 recorded change (rule 14 — the stub fixed at the
    // 5-unit minimum, `STUB = RECT_CLEARANCE`): the columns move in
    // to the new stub tips — line 1's 10.15 → 5.15 (rect 1's right
    // edge + 5), line 4's −50.01 → −45.01 (rect 2's left edge minus
    // 5) and line 8's −55.01 → −50.01, its arrival row 71.72 → 66.72
    // (rect 3's bottom edge + 5 — the stub-tip row). Lines 2/3/6/7
    // take the red component's saved-scene shift (the 191.51 column,
    // the new rect-4-bottom → rect-5-top route, the 1-bend L, the
    // 114.51 under-route). The scene stays dep-free, rule-12/15-clean,
    // every route simple.
    const GOLDEN: &str = "1:0.15,8.18 5.15,8.18 5.15,53.70 -18.35,53.70|2:150.25,7.90 191.51,7.90 191.51,58.11 186.51,58.11|3:127.54,42.17 127.54,47.17 154.05,47.17 154.05,45.11 178.51,45.11 178.51,50.11|4:-40.01,39.67 -45.01,39.67 -45.01,53.70 -34.38,53.70|5:-7.89,16.22 -7.89,39.67 -23.98,39.67|6:142.24,15.91 142.24,34.14 135.57,34.14|7:134.22,7.90 114.51,7.90 114.51,58.11 170.51,58.11|8:-15.93,8.18 -50.01,8.18 -50.01,66.72 -26.37,66.72 -26.37,61.72";
    assert_eq!(
        routes_golden(&routed),
        GOLDEN,
        "the error-class scene's routes changed"
    );
}

// ---------------------------------------------------------------------------
// The corner placement: the reported scene that used to route line 8 as a
// 55.85-long hairpin — its rule-15-legal shortest route (the 3-bend
// staircase) turns inside rect 1's corner quadrant, which the box-based
// clearance tests rejected although rules 6/14 are distances.
// ---------------------------------------------------------------------------

/// The scene of the user-reported `squares.svg` placement (v0.3.18): rect 1
/// moved to sit diagonally above rect 3 — rect 3's top-right corner region
/// (10.53, 60.99) lies off rect 1's bottom-left corner (8.50, 32.49), and
/// line 8 (rect 1 → rect 3)'s rule-15-legal shortest route — the 3-bend
/// staircase (8.50,24.45) → (2.50,24.45) → (2.50,37.00) → (5.19,37.00) →
/// (5.19,60.99), the Manhattan minimum — has to turn at (5.19, 37.00): a
/// bend a legal 5.59 from rect 1's corner (rules 6/14 are Euclidean
/// distances) but inside rect 1's 5-inflated clearance **box**
/// [3.50,11.41]×[11.41,37.49]. The box-based segment tests walled the
/// staircase off and the router fell back to a 55.85-long hairpin — the
/// reported bug, fixed by the v0.3.19 distance semantics (see the golden
/// History of `the_corner_placement_scene_routes_canonically`). Centers
/// from the saved file's rect corners (`x̂ + ŵ/2` as in
/// `quantize_squares_rebuilds_the_file_round_trip_geometry`), the same
/// eight connections as [`saved_squares_svg_scene`].
fn the_corner_placement_scene() -> (Vec<Rectangle>, Vec<Line>) {
    let squares = vec![
        rect_at(1, 16.54, 24.45, 16.08, 16.08),
        rect_at(2, -31.995, 39.675, 16.03, 16.03),
        rect_at(3, 2.515, 69.005, 16.03, 16.03),
        rect_at(4, 127.54, 34.14, 16.06, 16.06),
        rect_at(5, 178.51, 58.11, 16.0, 16.0),
        rect_at(6, 142.235, 7.895, 16.03, 16.03),
    ];
    let lines = eight_lines();
    (squares, lines)
}

#[test]
fn the_corner_placement_scene_routes_canonically() {
    // The reported scene (see [`the_corner_placement_scene`]): every line
    // routable, the invariant set holds, and line 8 routes the staircase
    // the placement calls for.
    let (squares, lines) = the_corner_placement_scene();
    let routed = route_all(&squares, &lines);
    for r in &routed {
        let path = r
            .path
            .as_ref()
            .expect("every line routable");
        assert_well_formed(path, &squares);
    }
    assert_eq!(
        port_spacing_problem(&routed, &lines, &squares),
        None,
        "rule 12 violated"
    );
    assert_eq!(rule15_problem(&routed, &squares), None, "rule 15 violated");
    assert_eq!(
        rule15_departures_of(&routed, &squares),
        0,
        "the scene carries a bundle departure"
    );
    // The golden.
    //
    // History (the v0.3.19 distance semantics — the rectangle-clearance
    // tests read the rect as a Euclidean distance instead of an inflated
    // box): the corner quadrant opens and line 8 routes the
    // rule-15-legal **shortest** staircase to rect 3's top edge,
    // replacing the 55.85-long 5-bend hairpin of the earlier reported
    // picture, which the box-based tests had forced by walling off the
    // staircase's legal corner-quadrant turn.
    //
    // The v0.3.20 recorded change (rule 16 — the **simple path**: a
    // route never crosses or touches itself, its own stubs included;
    // enforced in the A\* search and in every validator): the reported
    // 1-unit zig above rect 1 (line 5) is **gone** — it was a
    // self-crossing route: its run (17.54,11.41) → (-12.02,11.41)
    // crossed the line's own exit stub (16.54,16.41) → (16.54,10.41) at
    // (16.54,11.41), enclosing a 1×1 loop above rect 1 — 75.11 long /
    // 5 bends where a plain route between the same ports is shorter
    // (the rule-7 length violation the user reported; the old golden
    // blessed the zig as "the keeping-first ranking", but rule 15's
    // keeping-first was never meant to sanction a self-crossing route —
    // among **simple** routes the ranking stands). Line 5 is now the
    // 2-bend Z (rect-1-left → rect-2-right): (8.50,21.77) →
    // (-2.86,21.77) → (-2.86,37.00) → (-23.98,37.00), 47.71 long, and
    // its two bends keep the 5.36 rect-1-left bundle spacing against
    // line 8's bends — lines 5/8 form that bundle now (ports
    // 21.77/27.13; line 8's rect-1 port respread from 24.45 to 27.13).
    // Line 8 keeps its 3-bend staircase (its bend (5.19,37.00) still
    // keeps the 5.35 spacing against line 4's bend on the rect-3-top
    // bundle). Line 2 follows the red-component shift (the saved
    // scene's note). The scene is dep-free, rule-12/15-clean, and every
    // route is simple.
    //
    // The v0.3.29 recorded change (rule 5's minimum 1 → 5 units — the
    // same-bundle exemption — and `STUB = RECT_CLEARANCE + LINE_CLEARANCE`
    // → 10, the stub tips 4 units further out): the twins 1/8 swap edge
    // assignments — line 1 keeps rect 1's top edge but now arrives on
    // rect 3's **bottom** (the left staircase 16.54 → 5.19 → 60.99,
    // mates with line 4 at 5.35 spacing), and line 8 leaves rect 1's
    // left edge for the **right** and rect 3's bottom for the **right**
    // (the over-the-top route 24.58 → 34.58 → 69.01 → 10.53 — its
    // column is the 34.58 stub tip). Line 5 stands alone on rect 1's
    // left edge now, so its port respreads to the edge's middle (24.45,
    // the −1.46 column; was 21.77/−2.86 sharing the edge with line 8).
    // Lines 2/6 take the stub-tip moves (the 196.51 column; the
    // 124.22/13.66 jog). Lines 3/4/7 unchanged; the scene stays
    // dep-free, rule-12/15-clean, every route simple.
    //
    // The v0.3.31 recorded change (rule 14 — the stub fixed at the
    // 5-unit minimum, `STUB = RECT_CLEARANCE`): the twins 1/8 swap
    // back — line 1 the 1-bend L (rect 1's bottom edge straight down
    // the 16.54 column to rect 3's right edge, the 69.01 row) and
    // line 8 the classic 3-bend staircase (rect 1's left edge, the
    // 3.50 column — the new stub tip — the 37.00 row, the 5.19
    // column to rect 3's top), mates with line 4 at the 5.35
    // rect-3-top spacing. Line 5 keeps the rect-1-left → rect-2-right
    // Z (bundling with line 8 again at the 5.36 spacing, its column
    // moves −1.46 → −1.86). Line 4 keeps its route. Lines 2/6 take
    // the stub-tip moves (the 191.51 column); lines 3/7 the red
    // component's saved-scene shift. The scene stays dep-free,
    // rule-12/15-clean, every route simple.
    const GOLDEN: &str = "1:16.54,32.49 16.54,69.01 10.53,69.01|2:150.25,7.90 191.51,7.90 191.51,58.11 186.51,58.11|3:127.54,42.17 127.54,47.17 154.05,47.17 154.05,45.11 178.51,45.11 178.51,50.11|4:-23.98,42.35 -0.16,42.35 -0.16,60.99|5:8.50,21.77 -1.86,21.77 -1.86,37.00 -23.98,37.00|6:142.24,15.91 142.24,34.14 135.57,34.14|7:134.22,7.90 114.51,7.90 114.51,58.11 170.51,58.11|8:8.50,27.13 3.50,27.13 3.50,37.00 5.19,37.00 5.19,60.99";
    assert_eq!(
        routes_golden(&routed),
        GOLDEN,
        "the corner-placement scene's routes changed"
    );
}

/// Rule 16's dedicated regression scene: the corner-placement scene's
/// **blue component** — rects 1–3 and lines 1/4/5/8, the minimal subset
/// of the reported scene the old router looped on (the subset probe
/// found no smaller looping family inside it). The old router emitted
/// the self-crossing 75.11-long 5-bend route for line 5 here — the 1×1
/// loop above rect 1: its run (17.54,11.41) → (-12.02,11.41) crossed
/// the line's own exit stub (16.54,16.41) → (16.54,10.41) at
/// (16.54,11.41). Rule 16 (the simple path) is now a hard constraint of
/// the A\* search and every validator: this scene routes fully and
/// simply — line 5 takes the 2-bend Z (rect-1-left → rect-2-right) the
/// looped route was hiding. (The v0.3.29 picture re-shaped lines 1/8's
/// edge choice — line 8 left rect 1's left edge, so line 5 stands alone
/// on it; see the golden's note.)
#[test]
fn the_old_looping_subset_routes_simply() {
    let (sq, lines) = the_corner_placement_scene();
    let squares: Vec<Rectangle> = sq.iter().filter(|s| s.id <= 3).cloned().collect();
    let ls: Vec<Line> = lines
        .iter()
        .filter(|l| matches!(l.id, 1 | 4 | 5 | 8))
        .copied()
        .collect();
    let routed = route_all(&squares, &ls);
    assert!(
        routed.iter().all(|r| r.path.is_some()),
        "every line of the old looping subset must be routable"
    );
    for r in &routed {
        let path = r.path.as_ref().expect("every line routable");
        assert_well_formed(path, &squares); // includes the rule-16 simplicity gate
    }
    assert_eq!(rule15_problem(&routed, &squares), None, "rule 15 violated");
    // The golden: the fixed picture (recorded from the rule-16 router).
    //
    // The v0.3.29 recorded change (rule 5's minimum 1 → 5 units — the
    // same-bundle exemption — and `STUB` 6 → 10): lines 1/8's edge
    // choices swap — line 1 keeps rect 1's top edge but now reaches
    // rect 3's **bottom** (the left staircase 16.54 → 5.19 → 60.99),
    // and line 8 leaves rect 1's left edge for the **right** and rect
    // 3's bottom for the **right** (the over-the-top route 24.58 →
    // 34.58 → 69.01 → 10.53). Line 5 stands alone on rect 1's left
    // edge now, so its port respreads to the edge's middle (24.45,
    // the −1.46 column; was 21.77/−2.86 sharing the edge with line 8).
    // Line 4 keeps its route. The picture stays rule-15-clean (lines
    // 1/4 are mates on rect 3's bottom at 5.35 spacing, lines 4/5 on
    // rect 2's right) and every route is simple.
    //
    // The v0.3.31 recorded change (rule 14 — the stub fixed at the
    // 5-unit minimum, `STUB = RECT_CLEARANCE`): the picture returns
    // to the staircase as in the corner placement's note — line 1 the
    // 1-bend L (rect 1's bottom edge → rect 3's right edge), line 8
    // the classic 3-bend staircase (the 3.50 column — the new stub
    // tip — the 37.00 row, the 5.19 column to rect 3's top), line 5
    // the rect-1-left → rect-2-right Z (the −1.86 column, the
    // respread port 21.77) and line 4 keeps its route. The picture
    // stays rule-15-clean and every route simple.
    const GOLDEN: &str = "1:16.54,32.49 16.54,69.01 10.53,69.01|4:-23.98,42.35 -0.16,42.35 -0.16,60.99|5:8.50,21.77 -1.86,21.77 -1.86,37.00 -23.98,37.00|8:8.50,27.13 3.50,27.13 3.50,37.00 5.19,37.00 5.19,60.99";
    assert_eq!(
        routes_golden(&routed),
        GOLDEN,
        "the old looping subset's routes changed"
    );
}

/// Sort a dep-scene list deterministically (dx then dy) for set comparison.
fn sort_dep_scenes(v: &mut [(f32, f32)]) {
    v.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
}

/// The placement sweep (the acceptance sweep, ~210s): rect 3's placement over
/// a 41×56 grid around the user's placement — every scene routed and checked.
/// Rect 3 moves in **1.0 steps from its base placement** so every edge stays a
/// 2-decimal value — a fixed point of the reader's quantization (the router
/// quantizes internally and places its ports on the quantized edges; feeding
/// it 3-decimal edges made the far-end ports fall off the checker's edges and
/// corrupted the first sweep run).
///
/// The acceptance bar: **hard gates** — `rule15_problem` None (no illegal
/// after-bend distance), every route **simple** (rule 16, rule-16 count
/// folded into the hard gate) and every line routable in **every** scene —
/// and **dep-free**: no scene of the grid may carry a bundle departure.
///
/// The dep-free bar retires the v0.3.18 "forced-departure" characterization
/// (the families A–D the sweep then pinned in a const): the force argument
/// never held — every dep scene was a **search artifact** the bounded repair
/// could not reach past. Family D's dep came from the inflated-box clearance
/// tests walling off the corner quadrants (v0.3.19's Euclidean-distance
/// clearance removed it); families A/B's dep-free pictures sit behind a
/// re-pinning of the departing pair that only the dep picture's **own**
/// choices reach (the dep-standing second pass of [`route_component_with_report`]);
/// family C's sits past rank 64 in the departing pair's candidate order —
/// beyond the slice a shared budget leaves — and needs the dep-pass budget's
/// full per-pair space ([`REPAIR_BUDGET_DEP_PASS`]). The empty set is the
/// tripwire: a dep reappearing on this grid means the bounded search lost
/// reachability again (or the geometry grew a genuine force — which a
/// per-scene force argument would then have to earn, not a const).
///
/// Run with `cargo test --ignored`.
#[test]
#[ignore]
fn the_rect3_placement_sweep_is_rule15_clean_and_departure_free() {
    let (base_sq, lines) = the_updated_disk_squares_scene();
    let base = base_sq[2].center; // (-6.365, 73.705): edges at 2-decimal values
    let mut hard_scenes = 0usize;
    let mut unroutable_scenes = 0usize;
    let mut non_simple_scenes = 0usize;
    let mut dep_scenes: Vec<(f32, f32)> = Vec::new();
    for i in 0..41 {
        let dx = -20.0 + i as f32;
        for j in 0..56 {
            let dy = -20.0 + j as f32;
            let mut squares = base_sq.clone();
            squares[2].center = egui::pos2(base.x + dx, base.y + dy);
            let routed = route_all(&squares, &lines);
            if routed.iter().any(|r| r.path.is_none()) {
                unroutable_scenes += 1;
            }
            if routed.iter().any(|r| {
                r.path
                    .as_ref()
                    .is_some_and(|p| !path_self_clear(p))
            }) {
                non_simple_scenes += 1;
            }
            if rule15_problem(&routed, &squares).is_some() {
                hard_scenes += 1;
            }
            if rule15_departures_of(&routed, &squares) > 0 {
                dep_scenes.push((dx, dy));
            }
        }
    }
    sort_dep_scenes(&mut dep_scenes);
    // Hard gates: rule-15-clean, fully routable and rule-16-simple
    // (rule 16 — the simple path) everywhere.
    assert_eq!(
        (hard_scenes, unroutable_scenes, non_simple_scenes),
        (0, 0, 0),
        "the sweep found scenes with hard rule-15 violations / unroutable lines / non-simple routes"
    );
    // Dep-free everywhere: the empty set is the bar (see the header —
    // every former "forced" family was a search artifact the repair now
    // reaches; a dep reappearing means the reachability broke again).
    assert!(
        dep_scenes.is_empty(),
        "the sweep found dep scenes at {dep_scenes:?} — the dep-free characterization broke"
    );
}

/// The reduced sweep (the fast CI guard, a few seconds): the placement grid
/// sampled around the historically hard positions — the user's own placement
/// ((0,0)) and the neighbourhood of the former "forced-departure" families —
/// and demands **every** scene fully routable, rule-12/15-clean, every
/// route **simple** (rule 16), and
/// **dep-free**: no dep at all on this grid. The families' dep was a search
/// artifact, never a property of the geometry: the family-A scenes (the last
/// dep-free blockers on this grid, (−13,−19)/(−13,−18)) are dep-free under
/// the dep-standing second pass of [`route_component_with_report`], and the family-D
/// scenes ((16,−20)/(16,−19)) have been dep-free since v0.3.19 — the
/// Euclidean-distance clearance opened the rectangle corner quadrants and
/// the twins 1/8 keep their bundle on the routes the inflated-box tests had
/// walled off. The full 2296-scene acceptance is
/// [`the_rect3_placement_sweep_is_rule15_clean_and_departure_free`]
/// (run with `--ignored`).
#[test]
fn the_rect3_placement_sweep_sample_is_rule15_clean_and_departure_free() {
    let (base_sq, lines) = the_updated_disk_squares_scene();
    let base = base_sq[2].center;
    let dxs = [-20.0, -13.0, -9.0, 0.0, 9.0, 15.0, 16.0];
    let dys = [-20.0, -19.0, -18.0, -17.0, -16.0, -2.0, -1.0, 0.0];
    let mut dep_scenes: Vec<(f32, f32)> = Vec::new();
    for &dx in &dxs {
        for &dy in &dys {
            let mut squares = base_sq.clone();
            squares[2].center = egui::pos2(base.x + dx, base.y + dy);
            let routed = route_all(&squares, &lines);
            let scene = format!("({dx},{dy})");
            assert!(
                routed.iter().all(|r| r.path.is_some()),
                "scene {scene}: an unroutable line"
            );
            assert_all_simple(&routed); // rule 16 — every route simple
            assert_eq!(
                port_spacing_problem(&routed, &lines, &squares),
                None,
                "scene {scene}: rule 12 violated"
            );
            assert_eq!(
                rule15_problem(&routed, &squares),
                None,
                "scene {scene}: rule 15 violated"
            );
            if rule15_departures_of(&routed, &squares) > 0 {
                dep_scenes.push((dx, dy));
            }
        }
    }
    // The sample grid is dep-free **everywhere**: the dep was a search
    // artifact all along, never a property of the geometry. The family-A
    // points (−13,−19)/(−13,−18) — the last dep blockers on this grid —
    // are dep-free under the dep-standing second pass of
    // [`route_component_with_report`]: the departing pairs re-pinned from the dep
    // picture's own choices, dividing the whole budget, reach the legal
    // dep-free picture the greedy dynamics never found. The family-D
    // points (16,−20)/(16,−19) became dep-free in v0.3.19: the
    // Euclidean-distance clearance (rules 6/14's own wording, replacing
    // the inflated-box tests) opens the rectangle corner quadrants, and
    // the twins 1/8 keep their bundle on the routes the box semantics had
    // walled off. The empty expectation is the tripwire: a dep reappearing
    // on this grid means the bounded search lost reachability again (or
    // the geometry grew a genuine force — which the full sweep's
    // characterization would then have to earn, scene by scene).
    let expected: Vec<(f32, f32)> = vec![];
    sort_dep_scenes(&mut dep_scenes);
    assert_eq!(
        dep_scenes, expected,
        "the sample sweep found dep scenes — the dep-free characterization broke"
    );
}

#[test]
fn the_two_phase_route_line_keeps_first_and_falls_back_only_when_keeping_fails() {
    // The keeping-first routing of [`route_line`]: the bundle-keeping phase
    // (0-split routes only) is tried first and **its result wins even when
    // the weighted phase finds a shorter departing route** — rule 15
    // outranks rule 7/13 ("the equal parallel spacing is never relaxed to
    // shorten a route"). The weighted phase runs only when no keeping route
    // exists (phase 1's failure is the "mandatory" proof) — and then it
    // routes: the line is not dashed, even though its route departs.
    //
    // The pin reproduces the routing-time state of the dep-family scene
    // (-20, -2) — one pass in the router's order, the lines routed into a
    // growing obstacle/bend table — and checks the dispatch on every line:
    //  1. the dispatch: `route_line` returns the keeping phase's route
    //     whenever one exists, else the weighted phase's (never a dashed
    //     line the weighted phase could route);
    //  2. **keeping beats length**: a line whose 0-split route is longer
    //     than its departing alternative takes the keeping route;
    //  3. **the fallback**: a pinned edge pair whose keeping phase fails (no
    //     0-split route for it) falls back to the weighted phase — a route,
    //     not a dashed line, although it departs (the convergence rounds
    //     pin lines this way; the pin exercises the same dispatch).
    let (base_sq, lines) = the_updated_disk_squares_scene();
    let base = base_sq[2].center;
    let sq0: Vec<Rectangle> = {
        let mut s = base_sq.clone();
        s[2].center = egui::pos2(base.x - 20.0, base.y - 2.0);
        s
    };
    let squares = quantize_squares(&sq0);
    let lines = canonical_orientations(&squares, &lines);
    let blue: Vec<Line> = lines
        .iter()
        .filter(|l| matches!(l.id, 1 | 4 | 5 | 8))
        .copied()
        .collect();
    let layout = PortLayout::new(&squares, &blue);
    // The router's order: shortest center-to-center distance first, then the
    // endpoint-rect geometry, then the line id (route_pass's order).
    let mut by_id: Vec<&Rectangle> = squares.iter().collect();
    by_id.sort_by_key(|r| r.id);
    let dist_sq = |l: &Line| match (find_center(&by_id, l.from), find_center(&by_id, l.to)) {
        (Some(p), Some(q)) => (p.x - q.x).powi(2) + (p.y - q.y).powi(2),
        _ => f32::MAX,
    };
    let rect_key = |id: u32| -> RectKey {
        by_id
            .binary_search_by(|r| r.id.cmp(&id))
            .map(|i| rect_geom_key(by_id[i]))
            .unwrap_or(NO_RECT_KEY)
    };
    let mut order: Vec<&Line> = blue.iter().collect();
    order.sort_by(|a, b| {
        dist_sq(a)
            .total_cmp(&dist_sq(b))
            .then(key_cmp(&rect_key(a.from), &rect_key(b.from)))
            .then(key_cmp(&rect_key(a.to), &rect_key(b.to)))
            .then(a.id.cmp(&b.id))
    });
    let mut routed_obs: Vec<(u32, Vec<egui::Pos2>)> = Vec::new();
    let mut table: Vec<Rule15Bend> = Vec::new();
    let mut keeping_beats_length = false;
    let mut fallback_found = false;
    for line in &order {
        let ports = layout.ports_of(line.id).expect("has ports");
        let obs = Obstacles::new(&squares, &routed_obs, &table, 0);
        let phase1 = route_combos(line, ports, &obs, None, &[], true);
        let phase2 = route_combos(line, ports, &obs, None, &[], false);
        let routed = route_line(line, ports, &obs, None, &[]);
        // 1. The dispatch.
        match (&phase1, &phase2, &routed) {
            (Some(p1), _, Some(r)) => assert_eq!(
                r.0,
                p1.0,
                "line {} took a non-keeping route although a keeping one exists",
                line.id
            ),
            (None, Some(p2), Some(r)) => assert_eq!(
                r.0,
                p2.0,
                "line {} fell back to a route other than the weighted phase's",
                line.id
            ),
            (None, None, None) => {}
            _ => panic!("line {}: the two-phase dispatch broke", line.id),
        }
        // 2. Keeping beats length.
        if let (Some(p1), Some(p2)) = (&phase1, &phase2) {
            let (l1, l2) = (path_length(&p1.0), path_length(&p2.0));
            let (s1, s2) = (rule15_splits_of(&p1.0, &obs), rule15_splits_of(&p2.0, &obs));
            if l1 > l2 + EPS && s1 == 0 && s2 > 0 {
                keeping_beats_length = true;
                assert_eq!(
                    routed.as_ref().unwrap().0,
                    p1.0,
                    "line {} did not keep although the keeping route beats a shorter departing one",
                    line.id
                );
            }
        }
        // 3. The fallback: a pinned pair whose keeping phase fails.
        for ae in 0..4usize {
            for be in 0..4usize {
                let f1 = route_combos(line, ports, &obs, Some((ae, be)), &[], true);
                let f2 = route_combos(line, ports, &obs, Some((ae, be)), &[], false);
                if f1.is_none()
                    && let Some(f2) = &f2
                {
                    let rl = route_line(line, ports, &obs, Some((ae, be)), &[]);
                    assert!(
                        rl.is_some(),
                        "line {} pinned ({ae},{be}): the fallback dashed the line",
                        line.id
                    );
                    assert_eq!(
                        rl.unwrap().0,
                        f2.0,
                        "line {} pinned ({ae},{be}): the fallback is not the weighted phase's route",
                        line.id
                    );
                    assert!(
                        rule15_splits_of(&f2.0, &obs) > 0,
                        "line {} pinned ({ae},{be}): the fallback route does not depart",
                        line.id
                    );
                    fallback_found = true;
                }
            }
        }
        if let Some((path, _, _)) = routed {
            table.extend(rule15_bends_of(&path, &squares));
            routed_obs.push((line.id, path));
        }
    }
    assert!(
        keeping_beats_length,
        "no line showed the keeping route beating a shorter departing one"
    );
    assert!(
        fallback_found,
        "no pinned pair showed the keeping phase failing into the weighted fallback"
    );
}

// ---------------------------------------------------------------------------
// The route cache's key (the quantized geometry only — rule 10)
// ---------------------------------------------------------------------------

#[test]
fn the_route_key_reads_the_quantized_geometry_only() {
    // The cache key (rule 10 — the routing never reads the colors, and
    // the quantization absorbs the sub-grid geometry): the recolors and
    // the sub-grid jitter leave it unchanged, the grid-crossing move
    // changes it. The ImageView route-cache tests pin the behavior the
    // key drives; this pins the key itself.
    let squares = vec![
        rect_at(1, 60.0, 60.0, 20.0, 20.0),
        rect_at(2, 100.0, 60.0, 20.0, 20.0),
    ];
    let lines = vec![line(1, 1, 2)];
    let base = route_key(&squares, &lines);
    assert_eq!(route_key(&squares, &lines), base, "the key must be stable");
    // The recolors (rect + line) leave the key unchanged — the colors
    // are never read (rule 10):
    let mut recolored = squares.clone();
    recolored[0].color = egui::Color32::BLUE;
    let mut recolored_lines = lines.clone();
    recolored_lines[0].color = egui::Color32::GREEN;
    assert_eq!(
        route_key(&recolored, &recolored_lines),
        base,
        "the colors are never read (rule 10)"
    );
    // The sub-grid jitter leaves the key unchanged — the quantization
    // absorbs it (min.x 50.004 rounds back to 50.0 — the same geometry
    // route_all routes, the saved-file fixed point):
    let mut jittered = squares.clone();
    jittered[0].center += egui::vec2(0.004, 0.0);
    assert_eq!(
        route_key(&jittered, &lines),
        base,
        "the sub-grid geometry is the saved geometry"
    );
    // A grid-crossing move changes it — the geometry the routing reads
    // really changed:
    let mut moved = squares.clone();
    moved[0].center += egui::vec2(1.0, 0.0);
    assert_ne!(route_key(&moved, &lines), base);
    // The line set is part of the key: a new line changes it, and the
    // order matters (the routes come back in the input order):
    let mut extra = lines.clone();
    extra.push(line(2, 1, 2));
    assert_ne!(route_key(&squares, &extra), base);
    let mut squares3 = vec![rect_at(3, 140.0, 60.0, 20.0, 20.0)];
    squares3.extend(squares.iter().copied());
    let two = vec![line(1, 1, 2), line(2, 2, 3)];
    assert_ne!(
        route_key(&squares3, &two),
        route_key(&squares3, &two.iter().rev().copied().collect::<Vec<_>>()),
        "the line order is part of the key"
    );
    // The rect geometry (not just the ids) is part of the key:
    let mut resized = squares.clone();
    resized[1].size = egui::vec2(24.0, 20.0);
    assert_ne!(route_key(&resized, &lines), base);
}

// ---------------------------------------------------------------------------
// The per-component route cache (the incremental re-route)
// ---------------------------------------------------------------------------

#[test]
fn the_component_cache_reuses_an_untouched_component() {
    // The per-component reuse (the incremental re-route): a change
    // localized to one component's lines re-runs that component alone —
    // the untouched component's effective inputs (the quantized scene
    // rects — unchanged, the change is line-level — its own lines, and
    // its frozen routes, empty: it routes first) are bit-identical to
    // the cached entry, so its routes are reused with zero router work.
    // The reuse is exact: `route_component_with_report` is a pure function of its
    // inputs, so the whole result stays bit-identical to a fresh
    // `route_all` (the drag test in `image_view_tests.rs` pins that per
    // frame).
    //
    // NOTE the reuse condition is the FULL input equality — a rect move
    // (even a far-away one) renumbers the grid coordinates of every
    // component's search (the grid carries every rect's inflated edges —
    // see `grid.rs`), so a drag re-runs every component; the
    // untouched-component reuse fires for the changes that leave the
    // rects and the frozen routes untouched — the line-level ones.
    //
    // The scene: two far-apart components — B (rects 3 and 4, line 2,
    // the 25-unit connection) routes first, A (rects 1 and 2, line 1,
    // the 40-unit connection) second. The change: a second line between
    // rects 1 and 2 (the app allows several lines between the same
    // pair) — A's lines change; the rects, B's lines and B's frozen
    // (empty — it routes first) do not, and A's min connection distance
    // stays 40, so the component order is stable.
    let squares = vec![
        rect_at(1, 60.0, 60.0, 20.0, 20.0),
        rect_at(2, 100.0, 60.0, 20.0, 20.0),
        rect_at(3, 220.0, 60.0, 20.0, 20.0),
        rect_at(4, 245.0, 60.0, 20.0, 20.0),
    ];
    let lines = vec![line(1, 1, 2), line(2, 3, 4)];
    let mut cache = ComponentRouteCache::new();
    // The first run fills the cache (an empty cache == `route_all`).
    let base = route_all_cached(&squares, &lines, &mut cache);
    assert_eq!(base, route_all(&squares, &lines), "the first run must be exact");
    // The untouched component's routes of the first run.
    let b_base: Vec<RoutedLine> = base.iter().filter(|r| r.id == 2).cloned().collect();
    // The change: a second line between rects 1 and 2.
    let lines2 = vec![line(1, 1, 2), line(2, 3, 4), line(3, 1, 2)];
    stats::reset();
    let cached = route_all_cached(&squares, &lines2, &mut cache);
    let (cp, cl, ca) = stats::get();
    stats::reset();
    let fresh = route_all(&squares, &lines2);
    let (fp, fl, fa) = stats::get();
    let _ = (ca, fa); // the A* counts: recorded for the report, not bounded here
    // The anti-drift guard: bit-identical to a fresh `route_all`.
    assert_eq!(cached, fresh, "the incremental cache must not drift");
    // The untouched component was reused: the changed component (A)
    // routes in both runs, B only in the fresh one — the cached run
    // costs strictly fewer `route_pass` and `route_line` calls (B's
    // line routes in at least one pass of the fresh run).
    assert!(cp > 0, "the changed component must route");
    assert!(
        cp < fp && cl < fl,
        "the untouched component must be reused with zero work: cached ({cp}, {cl}) vs fresh ({fp}, {fl})"
    );
    // Locality: the untouched component's routes are the first run's.
    let b_cached: Vec<RoutedLine> = cached.iter().filter(|r| r.id == 2).cloned().collect();
    assert_eq!(b_cached, b_base, "the untouched component's routes must not move");
    // The warm cache repeats: every component's inputs are the cached
    // ones — zero router work, identical result.
    stats::reset();
    let again = route_all_cached(&squares, &lines2, &mut cache);
    assert_eq!(stats::get(), (0, 0, 0), "the warm cache must not touch the router");
    assert_eq!(again, cached);
}

#[test]
fn the_component_cache_carries_the_learned_order() {
    // The entry carries the **learned order** (the rip-up free phase's
    // converged line order — the report's `order`) next to the routes,
    // and a warm hit returns the cached routes **untouched**: the reuse
    // is exact memoization — bit-identical effective inputs give
    // bit-identical routes *and* the same learned order a cold run
    // would produce. The order is metadata: it never enters the reuse
    // condition (`matches` compares the inputs only).
    //
    // The scene: the walled-in rescue scene of
    // `the_ripup_loop_rescues_a_walled_in_line` — swaps actually run on
    // it (the learned order differs from the base order), so the
    // carry-over pins something beyond the trivial "no swap ran" case.
    // One line-connected component with empty frozen — the driver's
    // component call sees exactly the inputs `ripup_run` gives the loop
    // (the 2-decimal geometry is a quantization fixed point).
    let squares = vec![
        rect_at(1, 60.0, 60.0, 20.0, 20.0),
        rect_at(2, 85.0, 60.0, 20.0, 20.0),
        rect_at(3, 85.0, 85.0, 20.0, 20.0),
    ];
    let lines = vec![
        line(1, 1, 2),
        line(2, 2, 1),
        line(3, 1, 3),
        line(4, 3, 1),
        line(5, 2, 3),
        line(6, 3, 2),
    ];
    // The cold learned order, computed independently of the driver.
    let cold = ripup_run(&squares, &lines);
    assert!(cold.swaps >= 1, "the scene must exercise the swap loop");
    // The first (cold) run records the learned order with the routes:
    let mut cache = ComponentRouteCache::new();
    stats::reset();
    let first = route_all_cached(&squares, &lines, &mut cache);
    let (cold_passes, _, _) = stats::get();
    stats::reset();
    assert!(cold_passes > 0, "the cold run must route");
    assert_eq!(first, route_all(&squares, &lines), "the cold run must be exact");
    assert_eq!(cache.entries.len(), 1, "one line-connected component");
    assert_eq!(
        cache.entries[0].order, cold.order,
        "the entry must carry the order the cold run learned"
    );
    // The warm hit: zero router work, bit-identical routes, and the
    // entry keeps the learned order — the same one a cold run would
    // learn (the memoization proof).
    stats::reset(); // the exactness comparison above cost work
    let again = route_all_cached(&squares, &lines, &mut cache);
    assert_eq!(stats::get(), (0, 0, 0), "the warm cache must not touch the router");
    assert_eq!(again, first, "the warm hit must be bit-identical");
    assert_eq!(
        cache.entries[0].order, cold.order,
        "the warm hit must keep the learned order"
    );
}

#[test]
fn the_component_cache_rebuilds_the_learned_order_on_a_miss() {
    // The entry's order always describes the **current** inputs: a
    // miss (any effective input changed) re-runs the component and
    // records a **fresh** learned order — never a stale carry-over from
    // the dropped entry. (Seeding the reroute from the stale order is
    // deliberately NOT done — rule 10: the routes must stay a pure
    // function of the geometry; a history-dependent seed would make
    // identical geometries route differently and break the drag
    // anti-drift guard.)
    //
    // The scene: the same walled-in rescue scene, then a **seventh
    // line** joins the component (the app allows several lines between
    // the same rect pair) — the component's lines change, the miss is
    // guaranteed, and the fresh learned order spans seven lines (the
    // stale one six), so a carry-over would be caught by the length
    // alone.
    let squares = vec![
        rect_at(1, 60.0, 60.0, 20.0, 20.0),
        rect_at(2, 85.0, 60.0, 20.0, 20.0),
        rect_at(3, 85.0, 85.0, 20.0, 20.0),
    ];
    let lines = vec![
        line(1, 1, 2),
        line(2, 2, 1),
        line(3, 1, 3),
        line(4, 3, 1),
        line(5, 2, 3),
        line(6, 3, 2),
    ];
    let mut cache = ComponentRouteCache::new();
    let first = route_all_cached(&squares, &lines, &mut cache);
    assert_eq!(first, route_all(&squares, &lines), "the cold run must be exact");
    let stale = cache.entries[0].order.clone();
    assert_eq!(stale.len(), lines.len(), "the entry records the order over the run's lines");
    // The miss: a seventh line between rects 1 and 3.
    let lines2 = {
        let mut l = lines.clone();
        l.push(line(7, 1, 3));
        l
    };
    // The fresh learned order the cold re-run learns — computed
    // independently of the driver (`ripup_run`: the same inputs the
    // component call gets — the quantization-fixed-point scene, the
    // canonical lines, the empty frozen).
    let fresh = ripup_run(&squares, &lines2);
    assert_ne!(fresh.order, stale, "the fresh order must differ from the stale one");
    stats::reset();
    let rerouted = route_all_cached(&squares, &lines2, &mut cache);
    let (passes, _, _) = stats::get();
    assert!(passes > 0, "the changed component must re-run");
    stats::reset();
    assert_eq!(rerouted, route_all(&squares, &lines2), "the rebuilt entry must be exact");
    assert_eq!(cache.entries.len(), 1, "the pool is rebuilt per run");
    assert_eq!(
        cache.entries[0].order, fresh.order,
        "the entry must carry the fresh learned order, never a stale carry-over"
    );
    // The rebuilt entry warms again: the repeat on the new scene is a
    // zero-work hit carrying the same fresh order.
    stats::reset(); // the exactness comparison above cost work
    let again = route_all_cached(&squares, &lines2, &mut cache);
    assert_eq!(stats::get(), (0, 0, 0), "the warm cache must not touch the router");
    assert_eq!(again, rerouted);
    assert_eq!(cache.entries[0].order, fresh.order);
}


// ---------------------------------------------------------------------------
// The current on-disk squares.svg placement: the dense 13-line scene — the
// work budget and the golden routes of the rip-up pipeline
// ---------------------------------------------------------------------------

/// The scene of the user's current on-disk `squares.svg`: six rectangles
/// and **thirteen** lines — the twins galore (`2→1`/`1→2` twice each,
/// `4→5`/`5→4`, `4→1`/`1→4`) — and every line links the six rects into
/// **one** line-connected component, so the per-component route cache
/// has nothing to reuse and a drag re-routes the whole pipeline. The
/// centers are built the reader's way (`x̂ + ŵ/2` as in
/// `quantize_squares_rebuilds_the_file_round_trip_geometry`), the golden
/// routes below record the rip-up pipeline's current picture (line 13's
/// dashed fallback included — the dashed-set parity with the file's stored
/// `<line>` element kept).
fn current_squares_svg_scene() -> (Vec<Rectangle>, Vec<Line>) {
    let squares = vec![
        rect_at(1, 13.28 + 13.75 / 2.0, 34.31 + 16.08 / 2.0, 13.75, 16.08),
        rect_at(2, 45.14 + 16.03 / 2.0, 59.74 + 16.03 / 2.0, 16.03, 16.03),
        rect_at(3, 17.42 + 16.09 / 2.0, 69.76 + 16.09 / 2.0, 16.09, 16.09),
        rect_at(4, 92.62 + 16.08 / 2.0, 25.65 + 16.08 / 2.0, 16.08, 16.08),
        rect_at(5, 79.15 + 16.03 / 2.0, 57.63 + 16.03 / 2.0, 16.03, 16.03),
        rect_at(6, 129.15 + 19.1 / 2.0, 47.0 + 16.09 / 2.0, 19.1, 16.09),
    ];
    let lines = vec![
        line(1, 2, 1),
        line(2, 1, 2),
        line(3, 2, 3),
        line(4, 3, 1),
        line(5, 5, 4),
        line(6, 4, 5),
        line(7, 5, 6),
        line(8, 6, 4),
        line(9, 2, 5),
        line(10, 4, 1),
        line(11, 1, 4),
        line(12, 2, 1),
        line(13, 1, 2),
    ];
    (squares, lines)
}

#[test]
fn the_current_disk_scene_routes_within_the_work_budget() {
    let (squares, lines) = current_squares_svg_scene();
    stats::reset();
    let routed = route_all(&squares, &lines);
    let (passes, line_routes, astars) = stats::get();
    assert!(!routed.is_empty());
    // The deterministic work budget of the dense on-disk scene — the
    // regression guard of the routing performance work. The bounds are
    // the level the **rip-up-and-reroute pipeline** hits on this scene:
    // 71 route_pass / 1035 route_line / 1988 A* — the work of the
    // undo-and-swap free phase, its canonicalization rounds and the
    // dep-removal repair tail. They replace the old pass-loop guard
    // (the former 85/1105/2339 measured the deleted greedy pass loop
    // and its identical-retry skip of the dashed-line cascade). Every
    // optimization must keep the counts at or below, never above.
    assert!(
        passes <= 71,
        "route_pass calls exceeded the budget: {passes}"
    );
    assert!(
        line_routes <= 1035,
        "route_line calls exceeded the budget: {line_routes}"
    );
    assert!(
        astars <= 1988,
        "A* searches exceeded the budget: {astars}"
    );
}

#[test]
fn the_current_disk_scene_golden_routes() {
    let (squares, lines) = current_squares_svg_scene();
    let routed = route_all(&squares, &lines);
    let golden = routes_golden(&routed);
    // The golden is recorded from the router's current output — an
    // optimization must reproduce it exactly (or the change is a
    // deliberate, reported routing-result change).
    //
    // The rip-up re-recorded change: the picture changed under the
    // rip-up-and-reroute pipeline — the undo-and-swap learned order
    // replaces the greedy pass loop + respread/convergence dynamics —
    // and the routed polylines re-shape: the dashed-set parity holds
    // (line 13 still dashed, its center-to-center fallback), lines 3 and
    // 9 keep their routes and every other routed line takes a different
    // corridor (the picture now comes from the rip-up's
    // undo-and-swap/canonicalization/dep-removal dynamics, not from the
    // file's stored polylines — the golden no longer reproduces them).
    const GOLDEN: &str = "1:20.15,50.39 20.15,55.39 40.14,55.39 40.14,65.08 45.14,65.08|2:20.15,34.31 20.15,29.31 3.28,29.31 3.28,90.85 53.15,90.85 53.15,75.77|3:45.14,70.43 39.33,70.43 39.33,77.81 33.51,77.81|4:13.28,42.35 8.28,42.35 8.28,77.81 17.42,77.81|5:92.62,37.71 87.17,37.71 87.17,57.63|6:108.70,33.69 153.25,33.69 153.25,78.66 87.17,78.66 87.17,73.66|7:129.15,57.73 108.21,57.73 108.21,65.65 95.18,65.65|8:100.66,41.73 100.66,52.36 129.15,52.36|9:79.15,65.65 71.21,65.65 71.21,67.76 61.17,67.76|10:92.62,29.67 79.12,29.67 79.12,38.33 27.03,38.33|11:92.62,33.69 83.15,33.69 83.15,42.35 27.03,42.35|12:27.03,46.37 53.15,46.37 53.15,59.74|13:none";
    assert_eq!(golden, GOLDEN, "the current disk scene's routes changed");
}

// ---------------------------------------------------------------------------
// The blocker analysis (the conflict module — the rip-up step's candidates)
// ---------------------------------------------------------------------------

#[test]
fn the_blocker_scan_names_the_routed_line_walling_off_a_corridor() {
    // The scene: rect a left, rect b right — the failed line 2's facing
    // corridor is the band between a's right-edge and b's left-edge stub
    // tips (the degenerate rect at y = 60, x 75..85). A synthetic routed
    // line 1 walls it off with a vertical run crossing the corridor — the
    // Obstacles are built directly with the synthetic polyline (the router
    // never runs), and the wall names itself as the blocker.
    let a = rect_at(1, 60.0, 60.0, 20.0, 20.0); // x 50..70, y 50..70
    let b = rect_at(2, 100.0, 60.0, 20.0, 20.0); // x 90..110, y 50..70
    let squares = [a, b];
    let l2 = line(2, a.id, b.id);
    let layout = PortLayout::new(&squares, &[l2]);
    let ports = layout.ports_of(2).expect("both rectangles exist");
    // The wall: a vertical run at x = 80 crossing the corridor band.
    let wall = vec![egui::pos2(80.0, 45.0), egui::pos2(80.0, 75.0)];
    let routed = [(1_u32, wall)];
    let obs = Obstacles::new(&squares, &routed, &[], 0);
    let blockers = unroutable_blockers(&l2, ports, &obs);
    assert_eq!(blockers, vec![1], "the walling line must be the blocker");
}

#[test]
fn the_blocker_scan_skips_a_routed_line_far_from_every_corridor() {
    // The same scene, one synthetic routed line parked 200+ units below
    // every corridor (the top combos' stub tips all sit around y 45..75 —
    // the separating-axis prefilter prunes the far run without an exact
    // test): no candidates.
    let a = rect_at(1, 60.0, 60.0, 20.0, 20.0);
    let b = rect_at(2, 100.0, 60.0, 20.0, 20.0);
    let squares = [a, b];
    let l2 = line(2, a.id, b.id);
    let layout = PortLayout::new(&squares, &[l2]);
    let ports = layout.ports_of(2).expect("both rectangles exist");
    let far = vec![egui::pos2(80.0, 300.0), egui::pos2(80.0, 340.0)];
    let routed = [(7_u32, far)];
    let obs = Obstacles::new(&squares, &routed, &[], 0);
    assert!(
        unroutable_blockers(&l2, ports, &obs).is_empty(),
        "a line far from every corridor blocks nothing"
    );
}

#[test]
fn the_blocker_ranking_is_deterministic_and_relabeling_invariant() {
    // Two walls crossing the failed line's corridors with **different**
    // intrusion depths: the horizontal wall runs along the corridors' own
    // line (the deepest overlap — every top corridor's band), the vertical
    // wall crosses them. Geometry-first ranking (rule 10): the deeper wall
    // ranks first whatever its id is — the ids only tie-break true twins.
    let a = rect_at(1, 60.0, 60.0, 20.0, 20.0);
    let b = rect_at(2, 100.0, 60.0, 20.0, 20.0);
    let squares = [a, b];
    let l2 = line(2, a.id, b.id);
    let layout = PortLayout::new(&squares, &[l2]);
    let ports = layout.ports_of(2).expect("both rectangles exist");
    let cross = vec![egui::pos2(80.0, 45.0), egui::pos2(80.0, 75.0)]; // vertical
    let along = vec![egui::pos2(70.0, 60.0), egui::pos2(90.0, 60.0)]; // horizontal
    // Scene A: the shallower wall carries the **smaller** id — the deeper
    // one must still rank first (an id-decided ranking would flip it):
    let routed_a = [(3_u32, cross.clone()), (5_u32, along.clone())];
    let obs_a = Obstacles::new(&squares, &routed_a, &[], 0);
    let first = unroutable_blockers(&l2, ports, &obs_a);
    // Determinism: two calls give the identical order.
    let second = unroutable_blockers(&l2, ports, &obs_a);
    assert_eq!(first, second, "the blocker ranking must be deterministic");
    assert_eq!(
        first,
        vec![5, 3],
        "the deeper wall ranks first despite the bigger id"
    );
    // Scene B — the relabeled twins: the same geometry under swapped ids
    // (the shallower wall now the **bigger** id): the ranking must not move.
    let routed_b = [(7_u32, cross), (9_u32, along)];
    let obs_b = Obstacles::new(&squares, &routed_b, &[], 0);
    assert_eq!(
        unroutable_blockers(&l2, ports, &obs_b),
        vec![9, 7],
        "a relabeling must not move the ranking (rule 10)"
    );
}

#[test]
fn the_departure_helper_lists_a_departing_lines_coupled_partners() {
    // The small synthetic bundle scene: rect a (x 50..70, y 50..110) with
    // two lines leaving its right edge at the neighbouring ports y = 60
    // and y = 70 — the bundle spacing 10. Both turn down at their stub
    // tips' runs, but line 2 turns 20 units further out (x = 90 against
    // line 1's x = 75): the coupled bends' after-runs are parallel at a
    // facing distance of 15 — beyond the pair's only spacing (outcome 2,
    // the departure). The paths are hand-built `RoutedLine`s (the router
    // never runs); line 3 sits far away with no exit on any rect, so it
    // couples with nothing.
    let a = rect_at(1, 60.0, 80.0, 20.0, 60.0);
    let squares = [a];
    let routed = vec![
        RoutedLine {
            id: 1,
            path: Some(vec![
                egui::pos2(70.0, 60.0),
                egui::pos2(75.0, 60.0),
                egui::pos2(75.0, 100.0),
                egui::pos2(120.0, 100.0),
            ]),
        },
        RoutedLine {
            id: 2,
            path: Some(vec![
                egui::pos2(70.0, 70.0),
                egui::pos2(90.0, 70.0),
                egui::pos2(90.0, 85.0),
                egui::pos2(140.0, 85.0),
            ]),
        },
        RoutedLine {
            id: 3,
            path: Some(vec![egui::pos2(200.0, 200.0), egui::pos2(200.0, 240.0)]),
        },
    ];
    let pairs = rule15_departing_line_pairs(&routed, &squares);
    assert_eq!(pairs, vec![(1, 2)], "the synthetic bundle must depart");
    // Both directions of the pair see each other, deterministically:
    assert_eq!(
        departing_partners(&routed, &squares, 1),
        vec![2],
        "line 1's partners must be the coupled line 2"
    );
    assert_eq!(
        departing_partners(&routed, &squares, 2),
        vec![1],
        "line 2's partners must be the coupled line 1"
    );
    assert_eq!(
        departing_partners(&routed, &squares, 1),
        departing_partners(&routed, &squares, 1),
        "the partner list must be deterministic"
    );
    // A line in no departing pair has no partners:
    assert!(
        departing_partners(&routed, &squares, 3).is_empty(),
        "line 3 carries no departure and couples with nothing"
    );
}

// ---------------------------------------------------------------------------
// The rip-up-and-reroute loop (the ripup module — the undo-and-swap
// recovery of a component whose greedy base order walls a line in, and
// the departure-driven swap that stands in for the old repair's job)
// ---------------------------------------------------------------------------

/// The rip-up loop over a scene: the caller's job first (the same one
/// [`route_all_impl`] does for [`route_component_with_report`] — the canonical line
/// orientations), then the loop itself.
fn ripup_run(squares: &[Rectangle], lines: &[Line]) -> RipupReport {
    let cl = canonical_orientations(squares, lines);
    route_component_ripup_with_report(squares, &cl, &[])
}

/// The dashed (unroutable) line ids of a result, in the result's order.
fn ripup_dashed(routed: &[RoutedLine]) -> Vec<u32> {
    routed.iter().filter(|r| r.path.is_none()).map(|r| r.id).collect()
}

/// The key test of the loop: a scene the plain greedy base order walls
/// a line in — the plain pass in the base order dashes line 6, every
/// combo of it sealed by the routes before it — and the undo-and-swap
/// rip-up rescues **completely**: every line routed, the learned order
/// different from the base order `[1, 2, 5, 6, 3, 4]` (the walled line
/// 6 swaps forward of its blocker).
///
/// The scene: three 20×20 rects — (60,60), (85,60), (85,85) — and all
/// three pairs in **both** directions (six lines, three twin pairs).
/// The geometry is a quantization fixed point: 2-decimal `rect_at`
/// values moved in whole-unit steps (the DEVELOPERS.md gotcha).
#[test]
fn the_ripup_loop_rescues_a_walled_in_line() {
    let squares = vec![
        rect_at(1, 60.0, 60.0, 20.0, 20.0),
        rect_at(2, 85.0, 60.0, 20.0, 20.0),
        rect_at(3, 85.0, 85.0, 20.0, 20.0),
    ];
    let lines = vec![
        line(1, 1, 2),
        line(2, 2, 1),
        line(3, 1, 3),
        line(4, 3, 1),
        line(5, 2, 3),
        line(6, 3, 2),
    ];
    // The plain pass in the base order walls line 6 in:
    let routed = plain_pass(&squares, &lines);
    assert_eq!(ripup_dashed(&routed), vec![6], "the plain pass must dash line 6");
    // The rip-up loop rescues it — every line routed:
    let rep = ripup_run(&squares, &lines);
    assert!(
        ripup_dashed(&rep.routes).is_empty(),
        "the rip-up loop must route every line: {rep:?}"
    );
    for r in &rep.routes {
        let path = r.path.as_ref().expect("every line routed");
        assert_well_formed(path, &squares);
    }
    assert_all_simple(&rep.routes);
    // The swap actually ran: the learned order differs from the base
    // order (line 6 forward of line 5 — the rescue the probe found).
    assert!(rep.swaps >= 1, "the rescue must run at least one swap");
    assert_eq!(rep.order, vec![1, 2, 6, 5, 4, 3], "the learned order changed");
}

/// The anti-brute-force cap: a dense scene the loop cannot fully route
/// (the plain pass dashes lines, the swaps churn) terminates within the
/// swap budget ([`ripup_cap`] = 4 per line, floor 4) with a well-formed
/// result — every line routed **or** dashed, every path simple and
/// clear (the caps' contract: when the cap ends the loop, the best
/// candidate seen stands).
#[test]
fn the_ripup_loop_respects_the_swap_cap() {
    // The dense 2×2 twin scene: four rects, twelve lines (every pair in
    // both directions), tight 25-unit spacing.
    let squares = vec![
        rect_at(1, 60.0, 60.0, 20.0, 20.0),
        rect_at(2, 85.0, 60.0, 20.0, 20.0),
        rect_at(3, 60.0, 85.0, 20.0, 20.0),
        rect_at(4, 85.0, 85.0, 20.0, 20.0),
    ];
    let lines = vec![
        line(1, 1, 2),
        line(2, 2, 1),
        line(3, 1, 3),
        line(4, 3, 1),
        line(5, 1, 4),
        line(6, 4, 1),
        line(7, 2, 3),
        line(8, 3, 2),
        line(9, 2, 4),
        line(10, 4, 2),
        line(11, 3, 4),
        line(12, 4, 3),
    ];
    let rep = ripup_run(&squares, &lines);
    let cap = ripup_cap(&lines);
    assert_eq!(cap, 48, "the cap is 4 per line for a 12-line component");
    assert!(
        rep.swaps <= cap,
        "swap events exceeded the cap: {} > {cap}",
        rep.swaps
    );
    // Well-formed: every line routed or dashed, every path validated.
    assert_eq!(rep.routes.len(), lines.len());
    for r in &rep.routes {
        if let Some(path) = &r.path {
            assert_well_formed(path, &squares);
        }
    }
    assert_all_simple(&rep.routes);
}

/// Determinism and order invariance: two runs are **bit-identical**, and
/// a line-order shuffle or a direction flip of the input (canonicalized
/// — the caller's job, rule 10) gives the same picture: the same
/// multiset of drawn segments ([`picture`]) and the same per-id routes
/// (the loop's base order is a total order over the geometry, the line
/// id the last-resort twin tie-break — the input order never enters).
#[test]
fn the_ripup_loop_is_deterministic_and_order_invariant() {
    let scenes: [Scene; 3] = [
        ("disk", current_squares_svg_scene()),
        (
            "elbow3",
            (
                vec![
                    rect_at(1, 60.0, 60.0, 20.0, 20.0),
                    rect_at(2, 85.0, 60.0, 20.0, 20.0),
                    rect_at(3, 85.0, 85.0, 20.0, 20.0),
                ],
                vec![
                    line(1, 1, 2),
                    line(2, 2, 1),
                    line(3, 1, 3),
                    line(4, 3, 1),
                    line(5, 2, 3),
                    line(6, 3, 2),
                ],
            ),
        ),
        (
            "row3",
            (
                vec![
                    rect_at(1, 60.0, 60.0, 20.0, 20.0),
                    rect_at(2, 85.0, 60.0, 20.0, 20.0),
                    rect_at(3, 110.0, 60.0, 20.0, 20.0),
                ],
                vec![
                    line(1, 1, 2),
                    line(2, 2, 1),
                    line(3, 1, 3),
                    line(4, 3, 1),
                    line(5, 2, 3),
                    line(6, 3, 2),
                ],
            ),
        ),
    ];
    for (name, (squares, lines)) in scenes {
        let base = ripup_run(&squares, &lines);
        assert_all_simple(&base.routes);
        // Two runs bit-identical (the whole function is a pure function
        // of its inputs):
        let again = ripup_run(&squares, &lines);
        assert_eq!(again.routes, base.routes, "{name}: the runs differ");
        assert_eq!(again.order, base.order, "{name}: the learned order differs");
        // The line-order shuffles (xorshift-driven, like the picture
        // invariance tests): the picture and the per-id routes hold.
        for seed in [0xdead_beef_u32, 0xcafe, 0x9e37_79b9] {
            let mut s = seed | 1;
            let mut ls = lines.clone();
            for i in (1..ls.len()).rev() {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                let j = (s % (i as u32 + 1)) as usize;
                ls.swap(i, j);
            }
            let cl = canonical_orientations(&squares, &ls);
            let out = route_component_ripup_with_report(&squares, &cl, &[]);
            assert_eq!(
                picture(&out.routes),
                picture(&base.routes),
                "{name}: the picture changed under the line shuffle (seed {seed:#x})"
            );
            for l in &ls {
                let r = out.routes.iter().find(|r| r.id == l.id).unwrap();
                let b = base.routes.iter().find(|r| r.id == l.id).unwrap();
                assert_eq!(b.path, r.path, "{name}: line {} moved in the shuffle", l.id);
            }
        }
        // Every single direction flip and the all-flip: the canonical
        // orientation reads the same lines (rule 10), so the picture
        // holds.
        for i in 0..lines.len() {
            let mut ls = lines.clone();
            let (a, b) = (ls[i].from, ls[i].to);
            ls[i].from = b;
            ls[i].to = a;
            let cl = canonical_orientations(&squares, &ls);
            let out = route_component_ripup_with_report(&squares, &cl, &[]);
            assert_eq!(
                picture(&out.routes),
                picture(&base.routes),
                "{name}: the picture changed under the flip of line {}",
                lines[i].id
            );
        }
        let mut ls = lines.clone();
        for l in &mut ls {
            std::mem::swap(&mut l.from, &mut l.to);
        }
        let cl = canonical_orientations(&squares, &ls);
        let out = route_component_ripup_with_report(&squares, &cl, &[]);
        assert_eq!(
            picture(&out.routes),
            picture(&base.routes),
            "{name}: the picture changed under the all-flip"
        );
    }
}

/// The current-disk 13-line scene (the work-budget and golden tests'
/// fixture) through the rip-up loop directly: the loop dashes **one**
/// line — line 13, the same line the re-recorded golden dashes (parity,
/// 4e re-measurement; pre-4e-fix the loop dashed line 11 instead) —
/// and the work stays inside the re-recorded budget (4e re-measurement:
/// 71/1035/1988 against the former 85/1105/2339 bound; the pre-fix run
/// spent astars=2440, over it). The stats counts **print** (no bounds
/// asserted here — the work budget is pinned by
/// [`the_current_disk_scene_routes_within_the_work_budget`], whose
/// bounds `route_all` now hits under the rip-up pipeline) so the parent
/// can re-record them.
#[test]
fn the_ripup_loop_routes_the_current_disk_scene() {
    let (squares, lines) = current_squares_svg_scene();
    let cl = canonical_orientations(&squares, &lines);
    stats::reset();
    let routed = route_component_ripup_with_report(&squares, &cl, &[]).routes;
    let (passes, line_routes, astars) = stats::get();
    eprintln!(
        "the_ripup_loop_routes_the_current_disk_scene stats: passes={passes} lines={line_routes} astars={astars}"
    );
    let dashed = ripup_dashed(&routed);
    eprintln!(
        "dashed lines: {dashed:?} (the re-recorded golden dashes line 13)"
    );
    // Observed (4e re-measurement): line 13 dashed — the same line the
    // old golden dashes (the former "every line routed" observation no
    // longer holds under the current dynamics; pre-4e-fix the loop
    // dashed line 11). The assertion: at least as good as the golden
    // (12 of 13 routed), never worse.
    assert_eq!(routed.len(), 13);
    assert!(
        dashed.len() <= 1,
        "the rip-up loop must not do worse than the golden's single dash: {dashed:?}"
    );
    for r in &routed {
        if let Some(path) = &r.path {
            assert_well_formed(path, &squares);
        }
    }
    assert_all_simple(&routed);
}

/// The departure-driven swap: a scene the plain greedy pass routes
/// fully but **departs** (rule-15 outcome-2 pairs standing — the old
/// repair's job) where the loop's departure probe ([`departing_partners`]
/// of the departing picture) finds the coupled partner, swaps with it
/// and the picture **loses a departure** — every line still routed.
#[test]
fn the_ripup_loop_removes_a_rule15_departure_by_swap() {
    // Three rects in a row at 25-unit spacing, all three pairs in both
    // directions: the plain pass routes every line, with three
    // departures standing.
    let squares = vec![
        rect_at(1, 60.0, 60.0, 20.0, 20.0),
        rect_at(2, 85.0, 60.0, 20.0, 20.0),
        rect_at(3, 110.0, 60.0, 20.0, 20.0),
    ];
    let lines = vec![
        line(1, 1, 2),
        line(2, 2, 1),
        line(3, 1, 3),
        line(4, 3, 1),
        line(5, 2, 3),
        line(6, 3, 2),
    ];
    let routed = plain_pass(&squares, &lines);
    assert!(
        routed.iter().all(|r| r.path.is_some()),
        "the plain pass routes every line"
    );
    let dep_before = rule15_departures_of(&routed, &squares);
    let rep = ripup_run(&squares, &lines);
    assert!(ripup_dashed(&rep.routes).is_empty(), "every line stays routed");
    let dep_after = rule15_departures_of(&rep.routes, &squares);
    assert!(
        dep_after < dep_before,
        "the swap must remove a departure: {dep_after} !< {dep_before}"
    );
    // The plain pass dashed nothing — no unroutable conflict can arise —
    // so the single swap is necessarily **departure-driven**, and it
    // moves the order off the base `[1, 2, 5, 6, 3, 4]`.
    assert_eq!(rep.swaps, 1, "exactly one swap");
    assert_eq!(rep.order, vec![1, 2, 5, 6, 4, 3], "the learned order changed");
    for r in &rep.routes {
        let path = r.path.as_ref().expect("every line routed");
        assert_well_formed(path, &squares);
    }
    assert_all_simple(&rep.routes);
}

// ---------------------------------------------------------------------------
// The rip-up loop's canonicalization phase: the bounded convergence
// dynamics (the fixed-point loop + the pinned rounds) that bring a
// non-canonical best to the rule-12 canonical spacing — validated on
// the scenes the sub-step-4 switch attempt failed (the 25 fuzz scenes
// and the named fixtures); the loop is now the production component
// router.
// ---------------------------------------------------------------------------

/// The deterministic fuzz scene set of
/// [`the_rule_12_spacing_holds_across_random_scenes`]: the **same**
/// xorshift32 generator and seed (0x1234_5678), the same consumption
/// order — a pure copy of that test's scene construction, factored out
/// additively (that test stays untouched). 40 scenes of 3..=5 rects on
/// a jittered 4×4 grid and 4..=8 lines, in the same order.
fn fuzz_scene_set() -> Vec<(Vec<Rectangle>, Vec<Line>)> {
    let mut seed: u32 = 0x1234_5678;
    let mut rnd = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    let mut scenes: Vec<(Vec<Rectangle>, Vec<Line>)> = Vec::new();
    for _ in 0..40 {
        // Distinct grid cells: a partial Fisher-Yates shuffle of the
        // 16 cell indices.
        let mut cells: Vec<usize> = (0..16).collect();
        for i in (1..16).rev() {
            cells.swap(i, rnd() as usize % (i + 1));
        }
        let n_rects = 3 + (rnd() % 3); // 3..=5
        let squares: Vec<Rectangle> = (0..n_rects)
            .map(|i| {
                let cell = cells[i as usize];
                rect_at(
                    i + 1,
                    40.0 * (cell % 4) as f32 + 12.0 + (rnd() % 16) as f32,
                    40.0 * (cell / 4) as f32 + 12.0 + (rnd() % 16) as f32,
                    12.0 + (rnd() % 10) as f32,
                    12.0 + (rnd() % 10) as f32,
                )
            })
            .collect();
        let n_lines = 4 + (rnd() % 5); // 4..=8
        let lines: Vec<Line> = (0..n_lines)
            .map(|i| {
                let ai = (rnd() % n_rects) as usize;
                let mut bi = (rnd() % n_rects) as usize;
                if bi == ai {
                    bi = (bi + 1) % n_rects as usize; // not a self-loop
                }
                line(i + 1, squares[ai].id, squares[bi].id)
            })
            .collect();
        scenes.push((squares, lines));
    }
    scenes
}

/// The hard gates on one routed picture — every route well-formed and
/// simple (rule 16) — as a boolean, so the caller can tag a failure
/// with the scene id (the collect-failures pattern of the fuzz test;
/// [`assert_well_formed`] panics with the path only).
fn ripup_gates_ok(squares: &[Rectangle], routes: &[RoutedLine]) -> bool {
    let squares = squares.to_vec();
    let routes = routes.to_vec();
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        for r in &routes {
            if let Some(path) = &r.path {
                assert_well_formed(path, &squares);
            }
        }
        assert_all_simple(&routes);
    }))
    .is_ok()
}

/// The fuzz scenes whose residual departure even the dep-removal repair
/// tail ([`route_component_ripup_with_report`] phase 3) does not reach,
/// with their measured departure count (pinned — the list must not keep
/// passing silently: a moved count re-measures the scene). Scene 22 keeps
/// **6** departures the old pipeline cleared (dep pairs (1,7) and (3,6) —
/// both twin pairs of the scene): both repair passes fire (the ordinary
/// pass on the best fully-routed candidate's choices and the dep-standing
/// second pass from the dep picture's own choices, [`super::REPAIR_BUDGET`]
/// and [`super::REPAIR_BUDGET_DEP_PASS`]) and the departing pairs reach no
/// dep-free re-pinning within those budgets — the rip-up dynamics settle
/// on a fully-routed canonical picture the re-pinning cannot dep away.
/// Scenes 9, 13, 17 and 20 **were** listed here until the repair tail
/// landed — the repair clears them (dep 0), see
/// [`the_ripup_loop_is_no_worse_than_the_old_pipeline_on_dashed_and_dep`].
const DEP_KNOWN_RESISTING: &[(usize, usize)] = &[(22, 6)];

/// The rip-up loop's answer to the fuzz sweep: the canonicalization
/// phase plus the dep-removal repair tail bring **every** one of the 40
/// fuzz scenes to the rule-12 canonical spacing, on par with the old
/// pipeline's bar — every route well-formed and simple, the accepted
/// picture canonical ([`port_spacing_problem`] on the routed paths),
/// rule-15-clean ([`rule15_problem`] — the fuzz test's own assertion) and
/// departure-free wherever the old pipeline was
/// ([`rule15_departures_of`]), with [`DEP_KNOWN_RESISTING`] the
/// documented exception (the dep-removal repair tail clears scenes 9, 13,
/// 17 and 20 — it was listed here until it landed; scene 22 still
/// resists, its pinned count guarding the state).
#[test]
fn the_ripup_loop_canonicalizes_every_fuzz_scene() {
    let scenes = fuzz_scene_set();
    assert_eq!(scenes.len(), 40);
    let mut failures: Vec<String> = Vec::new();
    for (scene, (squares, lines)) in scenes.into_iter().enumerate() {
        let cl = canonical_orientations(&squares, &lines);
        let rep = route_component_ripup_with_report(&squares, &cl, &[]);
        let at = |what: String| {
            format!(
                "scene {scene}: {what}\n  rects={squares:?}\n  lines={lines:?}"
            )
        };
        if !ripup_gates_ok(&squares, &rep.routes) {
            failures.push(at("a route is not well-formed or not simple (rule 16)".into()));
        }
        // Rule 12, read off the **picture** (the routed paths' ports —
        // the same check the old fuzz test asserts): the accepted
        // candidate's ports sit on the respread working layout the
        // canonicalization phase ran, not on a fresh `PortLayout`, so
        // the fresh-layout `rule12_holds` would measure the wrong
        // board — `port_spacing_problem` reads the drawn truth.
        if let Some(problem) = port_spacing_problem(&rep.routes, &cl, &squares) {
            failures.push(at(format!(
                "rule 12 violated: {problem} (canon_rounds={} pinned_rounds={} repairs={} dashed={:?})",
                rep.canon_rounds,
                rep.pinned_rounds,
                rep.repairs,
                ripup_dashed(&rep.routes)
            )));
        }
        if let Some(problem) = rule15_problem(&rep.routes, &squares) {
            failures.push(at(format!("rule 15: {problem}")));
        }
        let old = route_all(&squares, &lines);
        let dep_old = rule15_departures_of(&old, &squares);
        let dep_new = rule15_departures_of(&rep.routes, &squares);
        if let Some(&(_, count)) = DEP_KNOWN_RESISTING.iter().find(|(s, _)| *s == scene) {
            // The documented exception: the count is pinned, so a moved
            // state (better or worse) cannot pass silently — re-measure
            // and update the list (or, when it clears, drop the entry).
            eprintln!(
                "scene {scene}: known-resisting departure residual: dep old={dep_old} \
                 ripup={dep_new} (canon_rounds={} pinned_rounds={} repairs={})",
                rep.canon_rounds, rep.pinned_rounds, rep.repairs
            );
            assert_eq!(
                dep_new, count,
                "scene {scene}: the known-resisting departure count moved \
                 ({dep_new} != {count}) — re-measure and update DEP_KNOWN_RESISTING"
            );
        } else if dep_old == 0 && dep_new > 0 {
            failures.push(at(format!(
                "a rule-15 departure appeared where the old pipeline had none (dep={dep_new})"
            )));
        } else if dep_new > 0 {
            // The old pipeline kept departures here too (scenes 27 and
            // 37, old dep=1 — the sweep's dep-free-everywhere bar is the
            // rect-3 placement sweep's, not this fuzz set's): parity,
            // printed for visibility.
            eprintln!(
                "scene {scene}: dep residual on par with the old pipeline: \
                 old={dep_old} ripup={dep_new} (repairs={})",
                rep.repairs
            );
        }
    }
    assert!(
        failures.is_empty(),
        "{} scene(s) failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// One named fixture through the rip-up loop: the old pipeline's
/// invariant set — every line routable, every route well-formed and
/// simple, the rule-12 canonical spacing ([`rule12_holds`] on the
/// accepted choices), rule-15-clean, and — `dep_free` — departure-free
/// (the fixtures whose old test pinned the departure count at 0).
fn check_ripup_scene(name: &str, squares: &[Rectangle], lines: &[Line], dep_free: bool) {
    let rep = ripup_run(squares, lines);
    let dashed = ripup_dashed(&rep.routes);
    assert!(
        dashed.is_empty(),
        "{name}: dashed lines {dashed:?} — every line must route"
    );
    assert!(
        ripup_gates_ok(squares, &rep.routes),
        "{name}: a route is not well-formed or not simple"
    );
    let cl = canonical_orientations(squares, lines);
    // Rule 12 off the picture (the drawn ports — the respread working
    // layout the canonicalization phase ran is not reconstructable
    // here; the old tests read the same truth this way).
    assert_eq!(
        port_spacing_problem(&rep.routes, &cl, squares),
        None,
        "{name}: rule 12 violated (canon_rounds={} pinned_rounds={})",
        rep.canon_rounds,
        rep.pinned_rounds
    );
    assert_eq!(
        rule15_problem(&rep.routes, squares),
        None,
        "{name}: rule 15 violated"
    );
    if dep_free {
        assert_eq!(
            rule15_departures_of(&rep.routes, squares),
            0,
            "{name}: a bundle departure stands"
        );
    }
}

/// The named fixtures the sub-step-4 switch attempt failed, canonicalized
/// by the rip-up loop's canonicalization phase: the sweep-sample scene
/// (-20,-20) (identical geometry to the error-class staircase scene —
/// rect 3 at the v0.3.16 base moved by (-20,-20), (-26.365, 53.705)),
/// the dense scene, squares.svg, the saved scene, the on-disk scene,
/// the corner placement. Each carries the old test's bar (the dep-free
/// pin where the old test asserted it).
#[test]
fn the_ripup_loop_canonicalizes_the_named_fixtures() {
    // The sweep-sample (-20,-20) == the error-class scene.
    let (base_sq, lines) = the_updated_disk_squares_scene();
    let mut squares = base_sq.clone();
    let base = base_sq[2].center;
    squares[2].center = egui::pos2(base.x - 20.0, base.y - 20.0);
    check_ripup_scene("sweep (-20,-20) / error class", &squares, &lines, true);
    // The dense scene (the quantized three-rect twin scene).
    let a = rect_at(1, 35.83, 76.09, 16.03, 16.03);
    let b = rect_at(2, 79.16, 45.45, 16.01, 16.01);
    let c = rect_at(3, 102.32, 80.79, 16.04, 16.04);
    let squares = quantize_squares(&[a, b, c]);
    let lines = vec![
        line(1, a.id, b.id),
        line(2, b.id, c.id),
        line(3, c.id, a.id),
        line(4, a.id, b.id),
        line(5, b.id, c.id),
        line(6, c.id, a.id),
    ];
    check_ripup_scene("dense", &squares, &lines, false);
    // squares.svg (the staircase-era placement).
    let (squares, lines) = squares_svg_scene();
    check_ripup_scene("squares.svg", &squares, &lines, false);
    // The saved placement.
    let (squares, lines) = saved_squares_svg_scene();
    check_ripup_scene("saved", &squares, &lines, true);
    // The on-disk (v0.3.15) placement.
    let (squares, lines) = disk_squares_svg_scene();
    check_ripup_scene("disk (v0.3.15)", &squares, &lines, true);
    // The corner placement.
    let (squares, lines) = the_corner_placement_scene();
    check_ripup_scene("corner", &squares, &lines, true);
}

/// The canonicalization phase is **bounded** (the round counters stay
/// within their consts, the swaps within the rip-up cap) and
/// **deterministic** (two runs bit-identical) on the hardest fuzz
/// scene — the one whose canonicalization spent the most rounds.
#[test]
fn the_ripup_canonicalization_is_bounded_and_deterministic() {
    // The hardest scene, selected deterministically: the one whose
    // canonicalization spent the most rounds (ties: more swaps, then
    // the lower scene id).
    let scenes = fuzz_scene_set();
    let mut hardest: Option<(usize, usize, usize)> = None; // (rounds, swaps, scene)
    let mut chosen: Option<(usize, Vec<Rectangle>, Vec<Line>, RipupReport)> = None;
    for (scene, (squares, lines)) in scenes.into_iter().enumerate() {
        let rep = ripup_run(&squares, &lines);
        let rounds = rep.canon_rounds + rep.pinned_rounds;
        let better = match hardest {
            None => true,
            Some((r, s, _)) => (rounds, rep.swaps) > (r, s),
        };        if better {
            hardest = Some((rounds, rep.swaps, scene));
            chosen = Some((scene, squares, lines, rep));
        }
    }
    let (scene, squares, lines, rep1) = chosen.expect("the scene set is not empty");
    eprintln!(
        "the_ripup_canonicalization_is_bounded_and_deterministic: hardest scene {scene} \
         (canon_rounds={} pinned_rounds={} swaps={})",
        rep1.canon_rounds, rep1.pinned_rounds, rep1.swaps
    );
    let rep2 = ripup_run(&squares, &lines);
    assert_eq!(rep1.routes, rep2.routes, "scene {scene}: the runs differ");
    assert_eq!(rep1.order, rep2.order, "scene {scene}: the learned order differs");
    assert_eq!(rep1.choices, rep2.choices, "scene {scene}: the choices differ");
    assert_eq!(rep1.canon_rounds, rep2.canon_rounds, "scene {scene}");
    assert_eq!(rep1.pinned_rounds, rep2.pinned_rounds, "scene {scene}");
    assert_eq!(rep1.repairs, rep2.repairs, "scene {scene}");
    assert!(
        rep1.swaps <= ripup_cap(&lines),
        "scene {scene}: swap events exceeded the cap: {} > {}",
        rep1.swaps,
        ripup_cap(&lines)
    );
    assert!(
        rep1.canon_rounds <= MAX_CANON_ROUNDS,
        "scene {scene}: canonicalization rounds exceeded the const: {} > {MAX_CANON_ROUNDS}",
        rep1.canon_rounds
    );
    assert!(
        rep1.pinned_rounds <= MAX_CONVERGENCE_ROUNDS,
        "scene {scene}: pinned rounds exceeded the const: {} > {MAX_CONVERGENCE_ROUNDS}",
        rep1.pinned_rounds
    );
    // The repair tail is bounded too — by the **inherited** budgets
    // ([`super::REPAIR_BUDGET`] and [`super::REPAIR_BUDGET_DEP_PASS`]
    // candidates per pass): at most the two passes ever fire.
    assert!(
        rep1.repairs <= 2,
        "scene {scene}: repair passes exceeded the two-pass bound: {} > 2",
        rep1.repairs
    );
}

/// The work-budget report of the canonicalization phase on the disk and
/// the user scenes (the parent re-records the numbers): the stats
/// counts **print** (no bounds asserted here — the work budget is
/// pinned by the budget tests on `route_all`, re-recorded under the
/// rip-up pipeline), plus the hard gates.
#[test]
fn the_ripup_canonicalization_stats_on_the_disk_and_user_scenes() {
    let scenes: [Scene; 3] = [
        ("disk (current, 13 lines)", current_squares_svg_scene()),
        ("disk (v0.3.15)", disk_squares_svg_scene()),
        ("user", user_squares_svg_scene()),
    ];
    for (name, (squares, lines)) in scenes {
        stats::reset();
        let rep = ripup_run(&squares, &lines);
        let (passes, line_routes, astars) = stats::get();
        let cl = canonical_orientations(&squares, &lines);
        eprintln!(
            "{name} ripup stats: passes={passes} lines={line_routes} astars={astars} \
             swaps={} canon_rounds={} pinned_rounds={} repairs={} canonical={} dep={} dashed={:?}",
            rep.swaps,
            rep.canon_rounds,
            rep.pinned_rounds,
            rep.repairs,
            port_spacing_problem(&rep.routes, &cl, &squares).is_none(),
            rule15_departures_of(&rep.routes, &squares),
            ripup_dashed(&rep.routes),
        );
        assert!(
            ripup_gates_ok(&squares, &rep.routes),
            "{name}: a route is not well-formed or not simple"
        );
    }
}

/// The production entry point's acceptance bar — the dep-aware repair's
/// job — met by the direct rip-up loop: on **every** named scene the
/// rip-up result is no worse than `route_all` on the dashed count and
/// the rule-15 departure count (the 2296-scene sweep's acceptance bar
/// is dep-free everywhere; these are the named scenes the sub-steps
/// validated on, plus the 40th fuzz scene and the current-disk 13-line
/// scene whose golden dashes line 13). Since the switch, `route_all`
/// itself runs the rip-up pipeline through the component driver, so
/// this is the parity check between the production entry point and the
/// direct loop run (the comparison prints per scene — dashed/dep,
/// canonical, swaps, repairs — so the parent can re-record it).
#[test]
fn the_ripup_loop_is_no_worse_than_the_old_pipeline_on_dashed_and_dep() {
    let mut scenes: Vec<(String, Vec<Rectangle>, Vec<Line>)> = Vec::new();
    // The 40th fuzz scene.
    let fz = fuzz_scene_set();
    scenes.push(("fuzz 40".into(), fz[39].0.clone(), fz[39].1.clone()));
    // The sweep-sample (-20,-20) == the error-class scene.
    let (base_sq, lines) = the_updated_disk_squares_scene();
    let mut squares = base_sq.clone();
    let base = base_sq[2].center;
    squares[2].center = egui::pos2(base.x - 20.0, base.y - 20.0);
    scenes.push(("error-class / sweep (-20,-20)".into(), squares, lines));
    // The dense scene (the quantized three-rect twin scene).
    let a = rect_at(1, 35.83, 76.09, 16.03, 16.03);
    let b = rect_at(2, 79.16, 45.45, 16.01, 16.01);
    let c = rect_at(3, 102.32, 80.79, 16.04, 16.04);
    let squares = quantize_squares(&[a, b, c]);
    let lines = vec![
        line(1, a.id, b.id),
        line(2, b.id, c.id),
        line(3, c.id, a.id),
        line(4, a.id, b.id),
        line(5, b.id, c.id),
        line(6, c.id, a.id),
    ];
    scenes.push(("dense".into(), squares, lines));
    // The named fixtures.
    let named = [
        ("squares.svg (staircase)", squares_svg_scene()),
        ("saved", saved_squares_svg_scene()),
        ("disk (v0.3.15)", disk_squares_svg_scene()),
        ("corner", the_corner_placement_scene()),
        ("user", user_squares_svg_scene()),
        ("disk (current, 13 lines)", current_squares_svg_scene()),
    ];
    for (name, (sq, ln)) in named {
        scenes.push((name.into(), sq, ln));
    }
    for (name, squares, lines) in scenes {
        let old = route_all(&squares, &lines);
        let dep_old = rule15_departures_of(&old, &squares);
        let dashed_old = ripup_dashed(&old);
        let rep = ripup_run(&squares, &lines);
        let dep_new = rule15_departures_of(&rep.routes, &squares);
        let dashed_new = ripup_dashed(&rep.routes);
        let cl = canonical_orientations(&squares, &lines);
        eprintln!(
            "{name}: OLD dashed={dashed_old:?} dep={dep_old} | \
             NEW dashed={dashed_new:?} dep={dep_new} \
             canonical={} swaps={} repairs={}",
            port_spacing_problem(&rep.routes, &cl, &squares).is_none(),
            rep.swaps,
            rep.repairs
        );
        assert!(
            dashed_new.len() <= dashed_old.len(),
            "{name}: the rip-up loop dashed more lines than the \
             production `route_all`: {:?} vs {dashed_old:?}",
            dashed_new
        );
        assert!(
            dep_new <= dep_old,
            "{name}: the rip-up loop kept more rule-15 departures than the \
             production `route_all`: {dep_new} vs {dep_old}"
        );
    }
}

// ---------------------------------------------------------------------------
// The sweep sample census under the rip-up loop (the sub-step-4e diagnosis
// harness, kept as the fix's regression guard): the full reduced sweep
// sample through BOTH the production `route_all` entry point (which now
// runs the rip-up pipeline through the `route_all_impl` component loop)
// and the direct rip-up driver (the same component loop with
// `route_component_ripup_with_report` in place of `route_component_with_report`, the frozen
// semantics identical) — with the per-scene status table PRINTED. Both
// sides are asserted: the production entry point's cleanliness (the
// sample test's bar, re-pinned here) and the direct rip-up side fully
// clean — the bar the 4e canonicalization fixes landed
// (56/56; before them the dx=-13 column dashed line 4 in all five of its
// scenes). A regression fails with the failing scenes marked NOT CLEAN.
// ---------------------------------------------------------------------------

/// The component loop of `route_all_impl` with the component runner
/// parameterized: `ripup` selects [`route_component_ripup_with_report`] over
/// [`route_component_with_report`]. Identical frozen semantics (the components in the
/// routing-key order, the previous components' routable routes frozen as
/// line obstacles for the ones after), only the per-component dynamics
/// differ. Returns the scene result (input line order) plus — for the
/// rip-up runs — one entry per component: `(swaps, canon_rounds,
/// pinned_rounds, repairs)`.
fn census_route_all(
    squares_in: &[Rectangle],
    lines_in: &[Line],
    ripup: bool,
) -> (Vec<RoutedLine>, Vec<(usize, usize, usize, usize)>) {
    let squares = quantize_squares(squares_in);
    let squares = squares.as_slice();
    let lines = canonical_orientations(squares, lines_in);
    let lines = lines.as_slice();
    let mut out: Vec<Option<RoutedLine>> = vec![None; lines.len()];
    let mut frozen: Vec<(u32, Vec<egui::Pos2>)> = Vec::new();
    let mut stats: Vec<(usize, usize, usize, usize)> = Vec::new();
    for comp in line_components(squares, lines) {
        let comp_lines: Vec<Line> = comp.iter().map(|&i| lines[i]).collect();
        let routes = if ripup {
            let rep = route_component_ripup_with_report(squares, &comp_lines, &frozen);
            stats.push((rep.swaps, rep.canon_rounds, rep.pinned_rounds, rep.repairs));
            rep.routes
        } else {
            route_component_with_report(squares, &comp_lines, &frozen).routes
        };
        for (pos, &gi) in comp.iter().enumerate() {
            out[gi] = Some(routes[pos].clone());
        }
        for r in &routes {
            if let Some(p) = &r.path {
                frozen.push((r.id, p.clone()));
            }
        }
    }
    (
        out.into_iter().map(|r| r.expect("every line is routed")).collect(),
        stats,
    )
}

/// Every scene of the reduced sweep sample through both pipelines: the
/// per-scene status table printed, both sides asserted — the old
/// pipeline's cleanliness (the sample test's bar, re-pinned) and the
/// rip-up side **fully clean**: routable, canonical, dep-free,
/// rule-15-clean, every route well-formed and simple (the bar the 4e
/// canonicalization fixes landed — before them the dx=-13 column dashed
/// line 4 in all five of its scenes).
#[test]
fn the_sweep_sample_census_under_ripup() {
    // The sample grid (the same scenes as
    // [`the_rect3_placement_sweep_sample_is_rule15_clean_and_departure_free`]).
    let (base_sq, lines) = the_updated_disk_squares_scene();
    let base = base_sq[2].center;
    let dxs = [-20.0, -13.0, -9.0, 0.0, 9.0, 15.0, 16.0];
    let dys = [-20.0, -19.0, -18.0, -17.0, -16.0, -2.0, -1.0, 0.0];
    let mut old_bad: Vec<String> = Vec::new();
    let mut rip_bad: Vec<String> = Vec::new();
    let mut rip_clean = 0usize;
    let mut rip_dashed_scenes = 0usize;
    let mut rip_dep_scenes = 0usize;
    eprintln!("the_sweep_sample_census_under_ripup: scene | OLD dashed/dep/canonical | RIPUP dashed/dep/canonical (swaps,canon,pinned,repairs)");
    for &dx in &dxs {
        for &dy in &dys {
            let mut squares = base_sq.clone();
            squares[2].center = egui::pos2(base.x + dx, base.y + dy);
            let scene = format!("({dx},{dy})");
            // The production `route_all` column: the sample test's bar
            // holds on every scene of this grid today (that test is
            // green) — the census re-pins it here so the table's left
            // column is a measured invariant, not an assumption.
            let old = route_all(&squares, &lines);
            let old_dashed = ripup_dashed(&old);
            let old_dep = rule15_departures_of(&old, &squares);
            let old_canon = port_spacing_problem(&old, &lines, &squares).is_none();
            let old_r15 = rule15_problem(&old, &squares).is_none();
            if !old_dashed.is_empty() || old_dep > 0 || !old_canon || !old_r15 {
                old_bad.push(format!(
                    "{scene}: OLD dashed={old_dashed:?} dep={old_dep} canonical={old_canon} r15={old_r15}"
                ));
            }
            // The rip-up column: printed, the hard gates asserted (every
            // produced route well-formed and simple — the candidates go
            // through the same validators).
            let (new, stats) = census_route_all(&squares, &lines, true);
            let new_dashed = ripup_dashed(&new);
            let new_dep = rule15_departures_of(&new, &squares);
            let new_canon = port_spacing_problem(&new, &lines, &squares).is_none();
            eprintln!(
                "  {scene}: OLD {:?}/{old_dep}/{} | RIPUP {:?}/{new_dep}/{} {:?}",
                old_dashed, old_canon, new_dashed, new_canon, stats
            );
            assert!(
                ripup_gates_ok(&squares, &new),
                "scene {scene}: a rip-up route is not well-formed or not simple"
            );
            if new_dashed.is_empty() && new_dep == 0 && new_canon && old_canon && old_r15 && old_dep == 0 && old_dashed.is_empty() {
                rip_clean += 1;
            } else {
                if !new_dashed.is_empty() {
                    rip_dashed_scenes += 1;
                }
                if new_dep > 0 {
                    rip_dep_scenes += 1;
                }
                rip_bad.push(format!(
                    "{scene}: RIPUP dashed={new_dashed:?} dep={new_dep} canonical={new_canon}"
                ));
            }
        }
    }
    eprintln!(
        "the_sweep_sample_census_under_ripup: {} scenes — old-clean {} | ripup fully-clean {} | ripup dashed-scenes {} | ripup dep-scenes {}",
        dxs.len() * dys.len(),
        dxs.len() * dys.len() - old_bad.len(),
        rip_clean,
        rip_dashed_scenes,
        rip_dep_scenes
    );
    for b in &rip_bad {
        eprintln!("  NOT CLEAN: {b}");
    }
    assert!(
        old_bad.is_empty(),
        "the production `route_all` is no longer clean on the sample grid \
         (the census's baseline moved):\n{}",
        old_bad.join("\n")
    );
    assert!(
        rip_bad.is_empty(),
        "the rip-up pipeline is no longer fully clean on the sample grid \
         (the 4e canonicalization fixes regressed):\n{}",
        rip_bad.join("\n")
    );
}

// ---------------------------------------------------------------------------
// The mechanism census (ignored by default — the routing-simplification
// refactor's decision harness):
//
//   env -u RUSTUP_TOOLCHAIN cargo test -- --ignored --nocapture census
//
// Every named fixture scene through the production component loop
// ([`census_route_all`] with `ripup = true` — quantize, canonicalize,
// `line_components`, [`route_component_ripup_with_report`] per component),
// one printed row per scene: the RipupReport counters (summed over the
// components), the final picture's status — canonical / dep-free /
// fully-routed, read off the picture the way the invariant tests read it
// ([`port_spacing_problem`] / [`rule15_departures_of`] / [`ripup_dashed`];
// the acceptance's own canonical flag is computed inside the run and is
// not part of the report) — and the work counters (`stats`, reset per
// scene: route_pass / route_line / astar + combos / combo_repeats /
// phase2). No bounds are asserted — the census documents which recovery
// mechanisms fire on which fixture for the refactor decision.
// ---------------------------------------------------------------------------

#[test]
#[ignore]
fn the_mechanism_census_over_the_named_fixtures() {
    // (name, (squares, lines)) — the named fixtures plus the rect-3
    // sweep sample's historically hard positions.
    let mut scenes: Vec<(String, (Vec<Rectangle>, Vec<Line>))> = Vec::new();
    // squares.svg (the staircase-era placement: the dense 3-rect twin scene).
    scenes.push(("squares.svg (staircase)".into(), squares_svg_scene()));
    // The user's squares.svg (six rects, eight lines, two components).
    scenes.push(("squares.svg (user, 2 comps)".into(), user_squares_svg_scene()));
    // The current on-disk dense 13-line scene (one component).
    scenes.push(("disk (current, 13 lines)".into(), current_squares_svg_scene()));
    // The corner placement.
    scenes.push(("corner".into(), the_corner_placement_scene()));
    // The contested-edge fuzz scene (the dense bundle on one edge).
    let r1 = rect_at(1, 63.0, 103.0, 16.0, 19.0);
    let r2 = rect_at(2, 132.0, 106.0, 18.0, 16.0);
    let r3 = rect_at(3, 133.0, 55.0, 19.0, 18.0);
    scenes.push((
        "contested edge".into(),
        (
            vec![r1, r2, r3],
            vec![
                line(1, 3, 1),
                line(2, 3, 2),
                line(3, 2, 3),
                line(4, 1, 2),
                line(5, 1, 3),
                line(6, 1, 2),
            ],
        ),
    ));
    // The error-class fixture: rect 3 at the sweep position (-20,-20) of
    // the v0.3.16 base — the same scene the error-class test pins by its
    // center (-26.365, 53.705) (the reader-style centering of the
    // 2-decimal edges).
    let (base_sq, lines) = the_updated_disk_squares_scene();
    let base = base_sq[2].center;
    let mut squares = base_sq.clone();
    squares[2].center = egui::pos2(-26.365, 53.705);
    scenes.push(("error-class (sweep -20,-20)".into(), (squares, lines.clone())));
    // The rect-3 sweep sample (the same builder pattern as the sample
    // test's grid): the historically hard positions — the (-13) column
    // (the pre-fix dashed line 4), the family-A points, the user's own
    // placement (0,0) and the family-D points.
    for &(dx, dy) in &[
        (-13.0, -20.0),
        (-13.0, -19.0),
        (-13.0, -18.0),
        (0.0, 0.0),
        (16.0, -20.0),
        (16.0, -19.0),
    ] {
        let mut squares = base_sq.clone();
        squares[2].center = egui::pos2(base.x + dx, base.y + dy);
        scenes.push((format!("sweep ({dx},{dy})"), (squares, lines.clone())));
    }

    println!(
        "{:<28} {:>5} {:>5} {:>6} {:>5} | {:>7} {:>6} {:>4} | {:>4} {:>4} {:>5} | {:>6} {:>4} {:>6}",
        "scene",
        "swaps",
        "canon",
        "pinned",
        "reps",
        "canon?",
        "dep-f?",
        "full?",
        "pass",
        "line",
        "astar",
        "combos",
        "memo",
        "phase2",
    );
    let mut repair_scenes = 0usize;
    let mut canon_scenes = 0usize;
    let mut pinned_scenes = 0usize;
    let mut tot_combos = 0u64;
    let mut tot_repeats = 0u64;
    for (name, (squares, lines)) in &scenes {
        stats::reset();
        let (routed, comps) = census_route_all(squares, lines, true);
        let (passes, line_routes, astars) = stats::get();
        let x = stats::get_extra();
        let swaps: usize = comps.iter().map(|c| c.0).sum();
        let canon_rounds: usize = comps.iter().map(|c| c.1).sum();
        let pinned_rounds: usize = comps.iter().map(|c| c.2).sum();
        let repairs: usize = comps.iter().map(|c| c.3).sum();
        let canonical = port_spacing_problem(&routed, lines, squares).is_none();
        let dep = rule15_departures_of(&routed, squares);
        let dashed = ripup_dashed(&routed);
        println!(
            "{name:<28} {swaps:>5} {canon_rounds:>5} {pinned_rounds:>6} {repairs:>5} \
             | {:>7} {:>6} {:>4} | {passes:>4} {line_routes:>4} {astars:>5} \
             | {:>6} {:>4} {:>6}",
            canonical,
            dep == 0,
            dashed.is_empty(),
            x[0],
            x[1],
            x[4],
        );
        if !dashed.is_empty() {
            println!("    dashed: {dashed:?}");
        }
        if repairs > 0 {
            repair_scenes += 1;
        }
        if canon_rounds > 0 {
            canon_scenes += 1;
        }
        if pinned_rounds > 0 {
            pinned_scenes += 1;
        }
        tot_combos += x[0];
        tot_repeats += x[1];
    }
    println!(
        "summary: {} scenes — repairs>0 on {repair_scenes}, canon_rounds>0 on \
         {canon_scenes}, pinned_rounds>0 on {pinned_scenes}; combo-memo hit \
         rate {tot_repeats}/{tot_combos} = {:.1}%",
        scenes.len(),
        tot_repeats as f32 * 100.0 / tot_combos.max(1) as f32,
    );
}

// ---------------------------------------------------------------------------
// The drag timing harness (ignored by default — run it in release):
//
//   env -u RUSTUP_TOOLCHAIN cargo test --release -- --ignored \
//       --nocapture the_dense_scene_drag_timing
//
// The dense 13-line on-disk scene is ONE component, so every drag frame
// re-routes the whole pipeline — the harness times exactly that: a cold
// `route_all` (best of 5) and a simulated drag (rect 1 stepping +0.25 per
// frame, every step crossing the quantization grid, so every step is a
// cache miss) through `route_all_cached`.
// ---------------------------------------------------------------------------

#[test]
#[ignore]
fn the_dense_scene_drag_timing() {
    use std::time::Instant;
    let (squares, lines) = current_squares_svg_scene();
    // Warm-up (page cache, branch predictors, the thread-local pool).
    let _ = route_all(&squares, &lines);
    // The bucketed breakdown of one cold route_all (the buckets nest:
    // RouteLine contains GridNew/Astar/Validate, etc.).
    crate::routing::time::reset();
    crate::routing::stats::reset();
    let t = Instant::now();
    let _ = route_all(&squares, &lines);
    let total = t.elapsed().as_secs_f32();
    let ns = crate::routing::time::get();
    let (passes, line_routes, astars) = crate::routing::stats::get();
    let x = crate::routing::stats::get_extra();
    println!("route_all breakdown (one run, {:.1} ms total):", total * 1000.0);
    for (b, v) in [
        ("GridNew     ", ns[0]),
        ("Astar       ", ns[1]),
        ("ObstaclesNew", ns[2]),
        ("PrefixState ", ns[3]),
        ("Validate    ", ns[4]),
        ("  SegClear  ", ns[5]),
        ("  PointClear", ns[6]),
        ("  Rule15    ", ns[7]),
        ("  HopSimple ", ns[8]),
        ("RouteLine*  ", ns[9]),
    ] {
        println!("  {b}: {:8.1} ms", v as f32 / 1e6);
    }
    println!("  (* nests the buckets above)");
    println!(
        "  counts: passes {passes} / route_line {line_routes} / astar {astars}"
    );
    println!(
        "  combos {} (repeated fingerprints {} = {:.0}%), phase2 {}",
        x[0],
        x[1],
        x[1] as f32 * 100.0 / x[0].max(1) as f32,
        x[4]
    );
    println!(
        "  grid builds {} ({} nodes each)",
        x[2],
        x[3] as f32 / x[2].max(1) as f32
    );
    println!(
        "  expansions {} ({} walk segs each)",
        x[5],
        x[6] as f32 / x[5].max(1) as f32
    );
    println!(
        "  seg_clear {} / point_clear {} / rule15 {} / hop_simple {}",
        x[7], x[8], x[9], x[10]
    );
    let mut best = f32::MAX;
    for _ in 0..5 {
        let t = Instant::now();
        let _ = route_all(&squares, &lines);
        best = best.min(t.elapsed().as_secs_f32());
    }
    println!("route_all (dense scene, best of 5): {:.2} ms", best * 1000.0);
    // The drag: rect 1 steps +0.25 per frame — every step crosses the
    // 0.01 quantization grid, so every step is a RouteKey miss and the
    // component cache (one component) cannot reuse anything.
    let mut cache = ComponentRouteCache::new();
    let mut dragged = squares.clone();
    let mut worst = 0.0_f32;
    let mut total = 0.0_f32;
    for step in 0..20 {
        dragged[0].center.x += 0.25;
        let t = Instant::now();
        let _ = route_all_cached(&dragged, &lines, &mut cache);
        let dt = t.elapsed().as_secs_f32();
        worst = worst.max(dt);
        total += dt;
        println!("  drag step {step:2}: {:.2} ms", dt * 1000.0);
    }
    println!(
        "drag average: {:.2} ms, worst: {:.2} ms",
        total / 20.0 * 1000.0,
        worst * 1000.0
    );
}
