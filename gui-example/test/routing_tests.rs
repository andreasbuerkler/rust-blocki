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
        if routed.iter().all(|r| r.path.is_some()) {
            if let Some(problem) = port_spacing_problem(&routed, &lines, &squares) {
                failures.push(format!(
                    "scene {scene}: {problem}\n  rects={squares:?}\n  lines={lines:?}"
                ));
            }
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
fn seg_hits_rect_inflates_and_grazes() {
    let r = egui::Rect::from_min_max(egui::pos2(50.0, 50.0), egui::pos2(70.0, 70.0));
    // Through the rect itself:
    assert!(seg_hits_rect(
        egui::pos2(40.0, 60.0),
        egui::pos2(80.0, 60.0),
        r,
        RECT_CLEARANCE
    ));
    // Inside the inflated band (x 50−C..50), clear of the rect:
    assert!(seg_hits_rect(
        egui::pos2(50.0 - RECT_CLEARANCE + 0.25, 60.0),
        egui::pos2(50.0 - RECT_CLEARANCE + 0.75, 60.0),
        r,
        RECT_CLEARANCE
    ));
    // Grazing the inflated boundary at exactly RECT_CLEARANCE away: clear:
    assert!(!seg_hits_rect(
        egui::pos2(70.0 + RECT_CLEARANCE, 60.0),
        egui::pos2(70.0 + RECT_CLEARANCE, 80.0),
        r,
        RECT_CLEARANCE
    ));
    // Outside the inflated band entirely:
    assert!(!seg_hits_rect(
        egui::pos2(80.0, 60.0),
        egui::pos2(90.0, 60.0),
        r,
        RECT_CLEARANCE
    ));
    // Parallel to the edge at exactly RECT_CLEARANCE: clear; just inside: hits:
    assert!(!seg_hits_rect(
        egui::pos2(60.0, 70.0 + RECT_CLEARANCE),
        egui::pos2(80.0, 70.0 + RECT_CLEARANCE),
        r,
        RECT_CLEARANCE
    ));
    assert!(seg_hits_rect(
        egui::pos2(60.0, 70.0 + RECT_CLEARANCE - 0.5),
        egui::pos2(80.0, 70.0 + RECT_CLEARANCE - 0.5),
        r,
        RECT_CLEARANCE
    ));
}

#[test]
fn point_hits_rect_inflates() {
    let r = egui::Rect::from_min_max(egui::pos2(50.0, 50.0), egui::pos2(70.0, 70.0));
    assert!(point_hits_rect(egui::pos2(60.0, 60.0), r, RECT_CLEARANCE));
    // Inside the inflated band, clear of the rect:
    assert!(point_hits_rect(
        egui::pos2(50.0 - RECT_CLEARANCE + 0.5, 60.0),
        r,
        RECT_CLEARANCE
    ));
    // On the inflated boundary: outside:
    assert!(!point_hits_rect(
        egui::pos2(70.0 + RECT_CLEARANCE, 60.0),
        r,
        RECT_CLEARANCE
    ));
    assert!(!point_hits_rect(egui::pos2(80.0, 60.0), r, RECT_CLEARANCE));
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

/// The routed path of the single line between `a` and `b`.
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

/// Rule 10 (the pure-geometry invariant): the drawn picture is a pure
/// function of the **geometry** — a relabeling of the line and rect ids
/// leaves the multiset of drawn segments unchanged. (The relabeling may
/// swap which physical line fills which slot of a true-twin group —
/// the segments are identical either way; the line ids themselves
/// never reach the routing decisions, rule 10.) Every scene is checked
/// against several relabelings.
#[test]
fn the_picture_is_invariant_under_id_relabeling() {
    let scenes: [(&str, (Vec<Rectangle>, Vec<Line>)); 4] = [
        ("user scene", user_squares_svg_scene()),
        ("squares.svg", squares_svg_scene()),
        (
            "three rects",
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
            ),
        ),
        (
            "two rects",
            (
                vec![rect_at(1, 40.0, 60.0, 20.0, 20.0), rect_at(2, 120.0, 60.0, 20.0, 20.0)],
                vec![line(1, 1, 2), line(2, 2, 1)],
            ),
        ),
    ];
    for (name, (squares, lines)) in scenes {
        let base = picture(&route_all(&squares, &lines));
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
    let scenes: [(&str, (Vec<Rectangle>, Vec<Line>)); 3] = [
        ("user scene", user_squares_svg_scene()),
        ("squares.svg", squares_svg_scene()),
        (
            "three rects",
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
            ),
        ),
    ];
    for (name, (squares, lines)) in scenes {
        let base = route_all(&squares, &lines);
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
    let scenes: [(&str, (Vec<Rectangle>, Vec<Line>)); 3] = [
        ("user scene", user_squares_svg_scene()),
        ("squares.svg", squares_svg_scene()),
        (
            "three rects",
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
            ),
        ),
    ];
    for (name, (squares, lines)) in scenes {
        let base_p = picture(&route_all(&squares, &lines));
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
    let scenes: [(&str, (Vec<Rectangle>, Vec<Line>)); 2] = [
        ("user scene", user_squares_svg_scene()),
        ("squares.svg", squares_svg_scene()),
    ];
    for (name, (squares, lines)) in scenes {
        let base_p = picture(&route_all(&squares, &lines));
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

fn route_one(a: Rectangle, b: Rectangle) -> Option<Vec<egui::Pos2>> {
    let lines = [line(1, a.id, b.id)];
    let routed = route_all(&[a, b], &lines);
    assert_eq!(routed.len(), 1);
    routed[0].path.clone()
}

/// Every segment of the path axis-aligned; every segment clear of every
/// rectangle's inflated band — except the first and last (the stubs: the
/// rectangle connections legitimately live inside their own endpoint
/// rectangles' bands); and every bend (interior point) at least
/// RECT_CLEARANCE from every rectangle edge (rule 14). The bend distance
/// (rule 3) is soft (rule 7): a segment shorter than MIN_BEND_DIST is
/// allowed, so it is **not** asserted here.
fn assert_well_formed(path: &[egui::Pos2], rects: &[Rectangle]) {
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
                !seg_hits_rect(p, q, r.rect(), RECT_CLEARANCE),
                "path crosses the inflated rect {:?}: {p:?} -> {q:?}",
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
    // Pairwise clearance between the routed paths:
    for i in 0..routed.len() {
        for j in (i + 1)..routed.len() {
            let (pi, pj) = (
                routed[i].path.as_ref().unwrap(),
                routed[j].path.as_ref().unwrap(),
            );
            for wi in pi.windows(2) {
                for wj in pj.windows(2) {
                    assert!(
                        seg_seg_distance(wi[0], wi[1], wj[0], wj[1]) >= LINE_CLEARANCE - EPS,
                        "lines {} and {} come closer than the clearance",
                        routed[i].id,
                        routed[j].id
                    );
                }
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
    // clearance:
    for w1 in p1.windows(2) {
        for w2 in p2.windows(2) {
            assert!(!segs_cross(w1[0], w1[1], w2[0], w2[1]), "the lines cross");
            assert!(
                seg_seg_distance(w1[0], w1[1], w2[0], w2[1]) >= LINE_CLEARANCE - EPS,
                "the lines come closer than the clearance"
            );
        }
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
    // lines' bend columns a bundle-spacing apart:
    let caps = [50.1, 34.6, 53.6, 58.1, 42.6, 54.4];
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
    // No two lines cross or come closer than the clearance:
    for i in 0..paths.len() {
        for j in (i + 1)..paths.len() {
            for w1 in paths[i].windows(2) {
                for w2 in paths[j].windows(2) {
                    let d = seg_seg_distance(w1[0], w1[1], w2[0], w2[1]);
                    assert!(
                        d >= LINE_CLEARANCE - EPS,
                        "lines {i} and {j} come closer than the clearance: {d:.3}"
                    );
                }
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
/// of the new per-bend rule. For every pair of bends of two **different**
/// lines (a bundle consists of at least two lines — a lone line is no
/// bundle) whose lines **share a `(rectangle, edge)`** and whose bends run
/// parallel (same incoming axis) and turn in the **same direction**, every
/// bend is read **on its own** (the new rule: "it applies to every bend,
/// independent of what the line does afterwards"): the distance between
/// the two parallel **after-runs** — the runs leaving the bend points
/// immediately (the x difference for vertical after-runs, the y difference
/// for horizontal ones) — must be exactly one of the pair's **bundle
/// spacings** or **more than every** bundle spacing (outcome 2 — the
/// lines leave the bundle). The pair's spacings are the two lines' port
/// distances on the shared `(rectangle, edge)`s where their ports are
/// **neighbours** (no other routed port of the edge sits strictly between
/// them — rule 15's options apply per neighbouring pair); the smaller-
/// than-spacing case (including 0, collinear after-runs) is illegal
/// except as a connected-bundle transfer — the spacings set already
/// covers the transfer targets. The exemptions mirror
/// [`rule15_pair_spacings`]: no shared `(rectangle, edge)`, a same-line
/// or degenerate pair, different incoming axes, opposite turn directions,
/// the pair not neighbouring on any shared edge, and the degenerate
/// guard (the bends' parallel runs closer than [`LINE_CLEARANCE`], incl.
/// the collinear case). Returns a description of the first violation
/// found, if any.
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
    let mut edge_ports: Vec<((u32, usize), Vec<f32>)> = Vec::new();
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
            if q.horiz != b.horiz {
                continue; // not routed parallel together
            }
            if (q.sign > 0.0) != (b.sign > 0.0) {
                continue; // opposite turn directions: exempt
            }
            // The degenerate guard: the distance between the two bends'
            // parallel incoming runs (the bends sit on them):
            let before = if q.horiz {
                (q.point.y - b.point.y).abs()
            } else {
                (q.point.x - b.point.x).abs()
            };
            if before < LINE_CLEARANCE - EPS {
                continue; // too close to matter (incl. the collinear case)
            }
            // The pair's spacings: the port distances on the shared
            // (rectangle, edge)s where the pair's ports are neighbours:
            let mut spacings: Vec<f32> = Vec::new();
            for &ka in q.exits.iter() {
                if ka == NO_EXIT || !b.exits.contains(&ka) {
                    continue;
                }
                let (Some(pa), Some(pb)) = (
                    q.exits
                        .iter()
                        .position(|&e| e == ka)
                        .map(|ix| q.ports[ix]),
                    b.exits
                        .iter()
                        .position(|&e| e == ka)
                        .map(|ix| b.ports[ix]),
                ) else {
                    continue;
                };
                let (ca, cb) = (port_coord_on(ka.1, pa), port_coord_on(ka.1, pb));
                let (lo, hi) = (ca.min(cb), ca.max(cb));
                let routed_coords = edge_ports
                    .iter()
                    .find(|(k, _)| *k == ka)
                    .map(|(_, v)| v.as_slice())
                    .unwrap_or_default();
                if routed_coords
                    .iter()
                    .any(|&c| c > lo + EPS && c < hi - EPS)
                {
                    continue; // not a neighbouring pair on this edge
                }
                let s = (ca - cb).abs();
                if !spacings.iter().any(|&x| (x - s).abs() < EPS) {
                    spacings.push(s);
                }
            }
            if spacings.is_empty() {
                continue; // not a neighbouring pair anywhere: exempt
            }
            // The after-bend distance: between the two parallel
            // after-runs, read off the bend points immediately (the x
            // of a vertical after-run's supporting line, the y of a
            // horizontal one):
            let after = (if q.horiz { q.point.x } else { q.point.y }
                - if b.horiz { b.point.x } else { b.point.y })
                .abs();
            let widest = spacings.iter().cloned().fold(f32::MIN, f32::max);
            let legal = spacings.iter().any(|&s| (after - s).abs() <= EPS)
                || after > widest + EPS;
            if !legal {
                return Some(format!(
                    "lines {id_a}/{id_b}: bends {:?} / {:?}: after {:.3}, spacings {spacings:?}",
                    q.point, b.point, after
                ));
            }
        }
    }
    None
}

/// A rule-15 table entry on a synthetic bundle: the bend point, the
/// incoming run's axis, the turn sign, and the line's two exits with the
/// along-edge coordinate of its port on each (`coords[i]` on `exits[i]`;
/// a `NO_EXIT` exit takes a stand-in port). The pair's bundle spacings
/// are read off the two entries' ports on their shared exits — the
/// neighbouring scope reads the `edge_ports` table the check is handed.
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
    Rule15Bend {
        point,
        horiz,
        sign,
        exits,
        ports: [port_at(exits[0], coords[0]), port_at(exits[1], coords[1])],
    }
}

/// The edge-ports table of a synthetic shared `(rect_id, edge)` bundle
/// whose two lines' ports sit at `coords` along the edge.
fn bundle_ports(rect_id: u32, edge: usize, coords: [f32; 2]) -> Vec<((u32, usize), Vec<f32>)> {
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
            for w1 in paths[i].windows(2) {
                for w2 in paths[j].windows(2) {
                    let d = seg_seg_distance(w1[0], w1[1], w2[0], w2[1]);
                    assert!(
                        d >= LINE_CLEARANCE - EPS,
                        "lines {} and {} come closer than the clearance: {d:.3}",
                        lines[i].id,
                        lines[j].id
                    );
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The user's squares.svg scene: the work budget and the golden routes
// ---------------------------------------------------------------------------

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
    let lines = vec![
        line(1, 3, 1),
        line(2, 6, 5),
        line(3, 4, 5),
        line(4, 3, 2),
        line(5, 1, 2),
        line(6, 4, 6),
        line(7, 5, 6),
        line(8, 1, 3),
    ];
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
    // above. The component split (each line-connected component runs
    // its own convergence sequence) doubles the route_pass count for
    // this two-component scene — 4 passes per component, 8 total —
    // while the route_line count stays put: each pass routes half the
    // lines, but there are twice as many passes (4 lines x 8 passes =
    // 8 lines x 4 passes = 32).
    assert!(
        passes <= 8,
        "route_pass calls exceeded the budget: {passes}"
    );
    assert!(
        line_routes <= 32,
        "route_line calls exceeded the budget: {line_routes}"
    );
    let _ = astars; // recorded for the report, not yet bounded
}

#[test]
fn the_user_scene_golden_routes() {
    let (squares, lines) = user_squares_svg_scene();
    let routed = route_all(&squares, &lines);
    let golden = routes_golden(&routed);
    assert_eq!(rule15_problem(&routed, &squares), None, "rule 15 violated");
    // The golden is recorded from the router's current output — an
    // optimization must reproduce it exactly (or the change is a
    // deliberate, reported routing-result change). The recorded change:
    // the new per-bend rule 15 — line 4's turn column moved -4.79 →
    // -4.40 back onto the pre-quantization column (the old column was a
    // tie-break flip of the quantization era; under the new pinning and
    // legality the tie-break lands on -4.40 again, and line 4's bend
    // keeps the 5.35 of the rect-3-left bundle at its after-run).
    const GOLDEN: &str = "1:-7.89,16.22 -7.89,56.14 20.60,56.14|2:142.24,15.91 142.24,55.44 170.51,55.44|3:119.95,60.47 145.38,60.47 145.38,60.78 170.51,60.78|4:-29.79,61.10 -4.40,61.10 -4.40,61.49 20.60,61.49|5:-11.91,16.22 -11.91,55.75 -29.79,55.75|6:138.23,15.91 138.23,55.11 119.95,55.11|7:146.24,15.91 146.24,33.01 178.51,33.01 178.51,50.11|8:-3.87,16.22 -3.87,33.51 28.62,33.51 28.62,50.80";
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
    let lines = vec![
        line(1, 3, 1),
        line(2, 6, 5),
        line(3, 4, 5),
        line(4, 3, 2),
        line(5, 1, 2),
        line(6, 4, 6),
        line(7, 5, 6),
        line(8, 1, 3),
    ];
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
    let lines = vec![
        line(1, 3, 1),
        line(2, 6, 5),
        line(3, 4, 5),
        line(4, 3, 2),
        line(5, 1, 2),
        line(6, 4, 6),
        line(7, 5, 6),
        line(8, 1, 3),
    ];
    (squares, lines)
}

#[test]
fn the_squares_svg_staircase_scene_keeps_the_rule_15_spacing() {
    let (squares, lines) = squares_svg_staircase_scene();
    let routed = route_all(&squares, &lines);
    // Every line stays routable (the tie-break-off router dashed line 7):
    for r in &routed {
        assert!(r.path.is_some(), "line {} must be routable", r.id);
    }
    // Rule 15: the parallel spacing survives the bends:
    assert_eq!(rule15_problem(&routed, &squares), None, "rule 15 violated");
    // The golden routes: the concrete routing the router produces for this
    // placement. Rule 15's parallel spacing is asserted shape-based above
    // — this golden pins the picture that satisfies it. Lines 1 and 8,
    // the parallel pair between rect 1 and rect 3, leave rect 1's top edge
    // on canonical ports and reach rect 3; line 4 leaves rect 2's right
    // edge and reaches rect 3's left edge; line 5 leaves rect 1's top edge
    // and reaches rect 2's right edge.
    const GOLDEN: &str = "1:-7.89,16.22 -7.89,56.14 20.60,56.14|2:150.25,7.90 178.51,7.90 178.51,50.11|3:135.57,34.14 174.51,34.14 174.51,50.11|4:-23.98,42.35 -11.26,42.35 -11.26,61.49 20.60,61.49|5:-11.91,16.22 -11.91,37.00 -23.98,37.00|6:134.22,7.90 127.54,7.90 127.54,26.11|7:142.24,-0.12 142.24,-6.12 182.51,-6.12 182.51,50.11|8:-3.87,16.22 -3.87,33.51 28.62,33.51 28.62,50.80";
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
    // staircase and keeps the spacing — its bend's after-run sits
    // exactly one bundle spacing from the partner's: no violation.
    let corner = pts(&[
        (-23.98, 42.35),
        (-13.23, 42.35),
        (-13.23, 61.49),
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
    let lines = vec![
        line(1, 3, 1),
        line(2, 6, 5),
        line(3, 4, 5),
        line(4, 3, 2),
        line(5, 1, 2),
        line(6, 4, 6),
        line(7, 5, 6),
        line(8, 1, 3),
    ];
    (squares, lines)
}

#[test]
fn the_saved_squares_svg_scene_routes_canonically() {
    let (squares, lines) = saved_squares_svg_scene();
    let routed = route_all(&squares, &lines);
    // Every line stays routable:
    for r in &routed {
        assert!(r.path.is_some(), "line {} must be routable", r.id);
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
    // The golden: the canonical routing the quantized router produces.
    const GOLDEN: &str = "1:0.15,8.18 7.75,8.18 7.75,19.67 15.36,19.67|2:150.25,7.90 178.51,7.90 178.51,50.11|3:135.57,34.14 174.51,34.14 174.51,50.11|4:15.36,27.68 3.02,27.68 3.02,42.35 -23.98,42.35|5:-10.57,16.22 -10.57,37.00 -23.98,37.00|6:134.22,7.90 127.54,7.90 127.54,26.11|7:142.24,-0.12 142.24,-6.12 182.51,-6.12 182.51,50.11|8:-5.21,16.22 -5.21,23.67 15.36,23.67";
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

/// The scene of the user's on-disk `squares.svg` (v0.3.11): rect 3 moved
/// directly below rect 1. Centers from the saved file's rect corners. The
/// two line-disconnected components — the blue rects 1-3 with lines 1, 4,
/// 5, 8 and the red rects 4-6 with lines 2, 3, 6, 7 — sit ~100 units
/// apart, so neither may influence the other's routing.
fn disk_squares_svg_scene() -> (Vec<Rectangle>, Vec<Line>) {
    let squares = vec![
        rect_at(1, -7.89, 8.18, 16.08, 16.08),
        rect_at(2, -31.995, 39.675, 16.03, 16.03),
        rect_at(3, -16.375, 81.915, 16.03, 16.03),
        rect_at(4, 127.54, 34.14, 16.06, 16.06),
        rect_at(5, 178.51, 58.11, 16.0, 16.0),
        rect_at(6, 142.235, 7.895, 16.03, 16.03),
    ];
    let lines = vec![
        line(1, 3, 1),
        line(2, 6, 5),
        line(3, 4, 5),
        line(4, 3, 2),
        line(5, 1, 2),
        line(6, 4, 6),
        line(7, 5, 6),
        line(8, 1, 3),
    ];
    (squares, lines)
}

#[test]
fn the_disk_squares_svg_scene_routes_every_line() {
    // The `squares.svg` placement on disk (rect 3 below-left of rect 1,
    // the blue lines 1, 4, 5, 8 and the red lines 2, 3, 6, 7): every
    // line routes — the blue line 8 (1->3) included — and the invariant
    // set holds.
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
    // The golden: the blue lines (1, 4, 5, 8) on their blue-only picture
    // and the red lines (2, 3, 6, 7) on their red-only picture — the
    // locality property pinned by `the_far_apart_components_route_locally`.
    // The recorded change (the new per-bend rule 15): the blue picture
    // re-spreads over rect 3 — lines 1 and 8 now take two-bend rect-3-top
    // routes (previously four-bend rect-3-right staircases, shorter and
    // bend-free under the new legality), rect 3's top edge carries all
    // three lines at the canonical spacing, and line 4 re-routes with
    // three bends: its old one-bend target column is line 1's port now,
    // and its own top-edge port (-20.38) sits 3.60 from its rect-2 port —
    // inside MIN_BEND_DIST — so the route steps around the stub.
    const GOLDEN: &str = "1:-7.89,16.22 -7.89,49.30 -16.38,49.30 -16.38,73.90|2:150.25,7.90 178.51,7.90 178.51,50.11|3:135.57,34.14 174.51,34.14 174.51,50.11|4:-23.98,42.35 -17.98,42.35 -17.98,56.32 -20.38,56.32 -20.38,73.90|5:-11.91,16.22 -11.91,37.00 -23.98,37.00|6:134.22,7.90 127.54,7.90 127.54,26.11|7:142.24,-0.12 142.24,-6.12 182.51,-6.12 182.51,50.11|8:-3.87,16.22 -3.87,67.90 -12.37,67.90 -12.37,73.90";
    assert_eq!(
        routes_golden(&routed),
        GOLDEN,
        "the on-disk scene's routes changed"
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
