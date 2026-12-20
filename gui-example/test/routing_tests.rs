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
        if let Some(problem) = rule15_problem(&routed) {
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
/// the edge midpoint). The ports are the routed paths' endpoints (the
/// first point is the `from` port, the last the `to` port); per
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
        for (rect_id, p) in [(l.from, path[0]), (l.to, *path.last().unwrap())] {
            let rect = squares
                .iter()
                .find(|s| s.id == rect_id)
                .expect("the endpoint rectangle exists");
            let (edge, fraction) = edge_fraction_of(rect, p);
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
    let obs = Obstacles {
        rects: &squares,
        routed: &[],
        bends: &[],
    };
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
    let squares = [a, b, c];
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
    // pin the near-optimal lengths the router produces (with the
    // rule-12 re-spacing the connected ports sit on the canonical even
    // fractions of their edges (a lone connected line at the edge
    // midpoint) — L6 gets its facing-edge route, the rect2 bottom edge
    // spreads its three lines at 1/4, 2/4, 3/4, the lone ports on
    // rect2's right and rect3's top sit at their midpoints):
    let caps = [50.1, 34.6, 51.3, 58.1, 42.6, 69.9];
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
    assert_eq!(rule15_problem(&routed), None, "rule 15 violated");
    // Perpendicular exits on both ends (the arrival side: the path
    // reversed — its first point is the arrival port):
    for (l, r) in lines.iter().zip(routed.iter()) {
        let from = squares.iter().find(|s| s.id == l.from).unwrap();
        let to = squares.iter().find(|s| s.id == l.to).unwrap();
        let path = r.path.as_ref().unwrap();
        assert_exits_perpendicular(path, from);
        let mut reversed: Vec<egui::Pos2> = path.clone();
        reversed.reverse();
        assert_exits_perpendicular(&reversed, to);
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
    // A dense bundle on one edge whose canonical placement is genuinely
    // infeasible for two lines (a deterministic fuzz scene): under the
    // hard rule 15 the bundle pins lines 5 and 6's exit runs so tightly
    // (every bend column is fixed by a parallel same-direction bend of a
    // routed line) that no feasible route exists — they fall back to the
    // dashed center-to-center lines (rule 11) and are not obstacles.
    // The convergence step's cycle detection canonicalises the groups;
    // the output holds rule 12 on the connected lines, rule 15 on the
    // routed ones, and is deterministic:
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
        if i == 4 || i == 5 {
            // Lines 5 and 6: unroutable under the hard rule 15 — dashed.
            assert!(r.path.is_none(), "line {} stays the dashed fallback", i + 1);
            continue;
        }
        assert!(r.path.is_some(), "line {} should stay routable", i + 1);
    }
    assert_even_port_spacing(&routed, &lines, &squares);
    assert_eq!(rule15_problem(&routed), None, "rule 15 violated");
    let routed2 = route_all(&squares, &lines);
    assert_eq!(routed, routed2, "not deterministic");
}


// ---------------------------------------------------------------------------
// Rule 15: the parallel spacing survives a same-direction bend
// ---------------------------------------------------------------------------

/// All rule-15 violations of the routed paths: for every pair of bends of
/// the routed lines (possibly the same line) whose incoming runs are
/// parallel, **overlap** along the run and bend in the **same direction**,
/// the distance between the lines after the bend — the distance between
/// their after-runs — must equal the distance before it (the distance
/// between the incoming runs' supporting lines). The exemptions mirror
/// [`rule15_close_ok`]: no shared stretch, after-runs that are not
/// parallel (one line stepped, the other cornered), supporting lines
/// closer than [`LINE_CLEARANCE`], and the collinear case. Returns a
/// description of the first violation found, if any.
fn rule15_problem(routed: &[RoutedLine]) -> Option<String> {
    let mut all: Vec<(u32, Rule15Bend)> = Vec::new();
    for r in routed {
        // An unroutable line is not an obstacle and carries no bends:
        let Some(path) = r.path.as_ref() else { continue };
        all.extend(rule15_bends_of(path).into_iter().map(|b| (r.id, b)));
    }
    for (i, (id_a, q)) in all.iter().enumerate() {
        for (j, (id_b, b)) in all.iter().enumerate() {
            if i == j || q.horiz != b.horiz {
                continue;
            }
            if q.hi.min(b.hi) - q.lo.max(b.lo) < EPS {
                continue; // no shared stretch: not routed parallel together
            }
            if (q.sign > 0.0) != (b.sign > 0.0) {
                continue; // opposite turn directions: exempt
            }
            // The spacing before the bends and the distance after them:
            let before = if q.horiz {
                (q.point.y - b.point.y).abs()
            } else {
                (q.point.x - b.point.x).abs()
            };
            if before < LINE_CLEARANCE - EPS {
                continue; // too close to matter (incl. the collinear case)
            }
            if q.after_horiz != b.after_horiz {
                continue; // one stepped, the other cornered: exempt
            }
            let after = (q.after_offset - b.after_offset).abs();
            if (after - before).abs() >= EPS {
                return Some(format!(
                    "lines {id_a}/{id_b}: bends {:?} / {:?}: spacing {:.3} before, {:.3} after",
                    q.point, b.point, before, after
                ));
            }
        }
    }
    None
}

/// A rule-15 table entry with explicit after-run fields.
fn bend_at(
    point: egui::Pos2,
    horiz: bool,
    lo: f32,
    hi: f32,
    sign: f32,
    after_horiz: bool,
    after_offset: f32,
) -> Rule15Bend {
    Rule15Bend {
        point,
        horiz,
        lo,
        hi,
        sign,
        after_horiz,
        after_offset,
    }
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
fn rule15_allows_staggered_steps_with_the_equal_depth() {
    // Two parallel horizontal runs 10 apart (y 0 and y 10), both turning
    // down (+x into +y: positive sign) and resuming horizontal — a step.
    // The rule reads the distance **after** the step: staggered steps are
    // fine as long as both lines step by the same depth (the after-runs
    // stay 10 apart):
    let down = turn_sign((1.0, 0.0), (0.0, 1.0));
    // q steps at (50, 0) by 4 (after-run at y 4); e steps at (53, 10) —
    // staggered by 3 — by 4 as well (after-run at y 14):
    let q = bend_at(egui::pos2(50.0, 0.0), true, 0.0, 50.0, down, true, 4.0);
    let e = bend_at(egui::pos2(53.0, 10.0), true, 0.0, 53.0, down, true, 14.0);
    assert!(rule15_close_ok(
        q.point, q.horiz, q.lo, q.hi, q.sign, q.after_horiz, q.after_offset, &[e]
    ));
    // e steps by 7 instead: the after-runs sit 17 apart, not 10:
    let e_bad = bend_at(egui::pos2(53.0, 10.0), true, 0.0, 53.0, down, true, 17.0);
    assert!(!rule15_close_ok(
        q.point, q.horiz, q.lo, q.hi, q.sign, q.after_horiz, q.after_offset, &[e_bad]
    ));
    // The exemptions still hold: non-overlapping runs, an opposite turn,
    // a near-collinear pair and a stepped-vs-cornered pair:
    let disjoint = bend_at(egui::pos2(50.0, 10.0), true, 80.0, 130.0, down, true, 14.0);
    assert!(rule15_close_ok(
        q.point, q.horiz, q.lo, q.hi, q.sign, q.after_horiz, q.after_offset, &[disjoint]
    ));
    let opposite = bend_at(egui::pos2(53.0, 10.0), true, 0.0, 53.0, -down, true, 17.0);
    assert!(rule15_close_ok(
        q.point, q.horiz, q.lo, q.hi, q.sign, q.after_horiz, q.after_offset, &[opposite]
    ));
    let close = bend_at(egui::pos2(50.0, 0.5), true, 0.0, 50.0, down, true, 4.0);
    assert!(rule15_close_ok(
        q.point, q.horiz, q.lo, q.hi, q.sign, q.after_horiz, q.after_offset, &[close]
    ));
    let cornered = bend_at(egui::pos2(53.0, 10.0), true, 0.0, 53.0, down, false, 53.0);
    assert!(rule15_close_ok(
        q.point, q.horiz, q.lo, q.hi, q.sign, q.after_horiz, q.after_offset, &[cornered]
    ));
}

#[test]
fn rule15_pins_the_turn_column_of_a_bend_that_never_resumes() {
    // Two parallel horizontal runs 10 apart, both turning down and
    // **staying turned** (the after-run is the vertical segment): the
    // distance after the bend is the offset of the two turn columns —
    // it must equal the spacing, so the columns sit exactly one spacing
    // apart:
    let down = turn_sign((1.0, 0.0), (0.0, 1.0));
    let q = bend_at(egui::pos2(50.0, 0.0), true, 0.0, 50.0, down, false, 50.0);
    let aligned = bend_at(egui::pos2(60.0, 10.0), true, 0.0, 60.0, down, false, 60.0);
    assert!(rule15_close_ok(
        q.point, q.horiz, q.lo, q.hi, q.sign, q.after_horiz, q.after_offset, &[aligned]
    ));
    let shifted = bend_at(egui::pos2(55.0, 10.0), true, 0.0, 55.0, down, false, 55.0);
    assert!(!rule15_close_ok(
        q.point, q.horiz, q.lo, q.hi, q.sign, q.after_horiz, q.after_offset, &[shifted]
    ));
}

#[test]
fn rule15_reads_the_after_run_off_a_complete_path() {
    // A stepped path: the bend at (50, 0) resumes at (50, 10), so its
    // after-run is the horizontal at y 10; the bend at (50, 10) never
    // resumes, so its after-run is the path's last segment — also the
    // horizontal at y 10:
    let stepped = vec![
        egui::pos2(0.0, 0.0),
        egui::pos2(50.0, 0.0),
        egui::pos2(50.0, 10.0),
        egui::pos2(100.0, 10.0),
    ];
    let bends = rule15_bends_of(&stepped);
    assert_eq!(bends.len(), 2);
    assert!(bends[0].after_horiz && (bends[0].after_offset - 10.0).abs() < EPS);
    assert!(bends[1].after_horiz && (bends[1].after_offset - 10.0).abs() < EPS);
    // A parallel stepped path 20 below, stepping by the same depth (the
    // after-runs stay 20 apart): rule-15 clean:
    let same_depth = vec![
        egui::pos2(0.0, 20.0),
        egui::pos2(50.0, 20.0),
        egui::pos2(50.0, 30.0),
        egui::pos2(100.0, 30.0),
    ];
    let obs = Obstacles {
        rects: &[],
        routed: &[],
        bends: &bends,
    };
    assert!(path_rule15_ok(&same_depth, &obs));
    // The same path stepping by 5 instead: the after-runs sit 25 apart,
    // not 20 — flagged:
    let bad_depth = vec![
        egui::pos2(0.0, 20.0),
        egui::pos2(50.0, 20.0),
        egui::pos2(50.0, 25.0),
        egui::pos2(100.0, 25.0),
    ];
    assert!(!path_rule15_ok(&bad_depth, &obs));
    // And the helper over complete routes agrees:
    let routed = vec![
        RoutedLine {
            id: 1,
            path: Some(stepped.clone()),
        },
        RoutedLine {
            id: 2,
            path: Some(same_depth.clone()),
        },
    ];
    assert_eq!(rule15_problem(&routed), None);
    let routed_bad = vec![
        RoutedLine {
            id: 1,
            path: Some(stepped),
        },
        RoutedLine {
            id: 2,
            path: Some(bad_depth),
        },
    ];
    assert!(rule15_problem(&routed_bad).is_some());
}

#[test]
fn parallel_lines_step_around_an_obstacle_and_keep_the_rule_15_spacing() {
    // The user's sketch pattern: two lines from a to b with an obstacle
    // in the corridor — both route around it on the same side, stepping
    // down (or up) in parallel. Whatever the router picks, the lines
    // must stay rule-15 clean (the after-bend distance equals the
    // before-bend distance) and both must route:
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
    assert_eq!(rule15_problem(&routed), None, "the steps keep the spacing");
}



