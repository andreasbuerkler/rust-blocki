//! Unit tests for the `model` module — the code under test is
//! [src/model.rs](../../src/model.rs).
//!
//! This file is not compiled on its own: it is pulled into the
//! crate as `crate::model::tests` by the `#[path]` declaration at
//! the end of `src/model.rs`, so `use super::*;` below still
//! reaches the module's private items.

use super::*;

pub(crate) fn sample_rectangle(id: u32) -> Rectangle {
    Rectangle {
        id,
        center: egui::pos2(80.0, 80.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    }
}

/// A rectangle of the given id, center and (width, height) — the
/// `line_endpoints` tests need distinct centers and, for the wide-rect
/// case, an independent width.
fn rect_at(id: u32, x: f32, y: f32, w: f32, h: f32) -> Rectangle {
    Rectangle {
        id,
        center: egui::pos2(x, y),
        size: egui::vec2(w, h),
        color: egui::Color32::from_rgb(255, 122, 89),
    }
}

/// The endpoints of the single line between `a` and `b` (direction as
/// given) — a one-line document: the line takes the first free slot of
/// the [`LINE_OFFSET_STEP`] lattice (the smallest `|t|`, the negative
/// side winning ties), i.e. it sits one step off the center line, on
/// the perpendicular chords inside both rectangles.
fn single_line_endpoints(a: Rectangle, b: Rectangle) -> (egui::Pos2, egui::Pos2) {
    let squares = [a, b];
    let line = Line {
        id: 1,
        from: a.id,
        to: b.id,
        color: egui::Color32::from_rgb(214, 214, 214),
    };
    let lines = [line];
    LineEndpointLayout::new(&squares, &lines)
        .endpoints_of(&line)
        .expect("both rectangles exist")
}

/// A line with the given id between the rectangle ids `from`/`to`.
fn line_between(id: u32, from: u32, to: u32) -> Line {
    Line {
        id,
        from,
        to,
        color: egui::Color32::from_rgb(214, 214, 214),
    }
}

/// The perpendicular offsets `t` of a resolved endpoint pair: the
/// signed distance of each endpoint from its rectangle's center along
/// the pair's perpendicular (both endpoints carry the same `t` — the
/// segment is parallel to the center line).
fn offset_of(
    layout: &LineEndpointLayout,
    line: &Line,
    from: &Rectangle,
    to: &Rectangle,
) -> (f32, f32) {
    let (p1, p2) = layout.endpoints_of(line).expect("both rectangles exist");
    let d = egui::vec2(to.center.x - from.center.x, to.center.y - from.center.y);
    let len = d.length();
    let perp = egui::vec2(-d.y / len, d.x / len);
    (
        (p1 - from.center).dot(perp),
        (p2 - to.center).dot(perp),
    )
}

#[test]
fn single_lines_route_parallel_one_step_off_the_center_line() {
    // b to the right of a (horizontal center line): the line is
    // parallel to it, one lattice step above it (the negative side
    // wins the |t| tie) — the anchors sit on the perpendicular chords
    // inside both rectangles (at each center), not on facing edges:
    let a = rect_at(1, 60.0, 60.0, 20.0, 20.0);
    let b = rect_at(2, 100.0, 60.0, 20.0, 20.0);
    assert_eq!(
        single_line_endpoints(a, b),
        (egui::pos2(60.0, 58.0), egui::pos2(100.0, 58.0))
    );
    // reversed — the same drawn segment endpoints, swapped (the frame
    // is id-ordered, so the offset side is consistent):
    assert_eq!(
        single_line_endpoints(b, a),
        (egui::pos2(100.0, 58.0), egui::pos2(60.0, 58.0))
    );
    // b below a (vertical center line): the perpendicular is
    // horizontal — t = −2 along perp = (−1, 0) moves the line +2 in x:
    let a = rect_at(1, 80.0, 60.0, 20.0, 20.0);
    let b = rect_at(2, 80.0, 100.0, 20.0, 20.0);
    assert_eq!(
        single_line_endpoints(a, b),
        (egui::pos2(82.0, 60.0), egui::pos2(82.0, 100.0))
    );
    // a 45° diagonal pair: the line is parallel to the center line,
    // one step (≈1.41 per axis) off it — never on it:
    let a = rect_at(1, 80.0, 80.0, 20.0, 20.0);
    let b = rect_at(2, 120.0, 120.0, 20.0, 20.0);
    let (p1, p2) = single_line_endpoints(a, b);
    let step = LINE_OFFSET_STEP / 2.0_f32.sqrt();
    assert!((p1.x - (80.0 + step)).abs() < 1e-3);
    assert!((p1.y - (80.0 - step)).abs() < 1e-3);
    assert!((p2.x - (120.0 + step)).abs() < 1e-3);
    assert!((p2.y - (120.0 - step)).abs() < 1e-3);
    // a wide rectangle: the anchors still sit on the chord through the
    // center (at the center x), not on an edge midpoint:
    let a = rect_at(1, 40.0, 80.0, 30.0, 20.0);
    let b = rect_at(2, 100.0, 80.0, 20.0, 20.0);
    assert_eq!(
        single_line_endpoints(a, b),
        (egui::pos2(40.0, 78.0), egui::pos2(100.0, 78.0))
    );
}

#[test]
fn several_lines_between_a_pair_take_distinct_lattice_slots() {
    // Three lines between the same pair: the slots are the lattice
    // offsets in the search order (smallest |t| first, the negative
    // side winning ties) — −2, +2, −4 — so no two lines overlap and
    // none sits on the center line:
    let a = rect_at(1, 60.0, 60.0, 20.0, 20.0);
    let b = rect_at(2, 100.0, 60.0, 20.0, 20.0);
    let squares = [a, b];
    let lines = [
        line_between(1, 1, 2),
        line_between(2, 1, 2),
        line_between(3, 1, 2),
    ];
    let layout = LineEndpointLayout::new(&squares, &lines);
    let mut offsets = Vec::new();
    for line in &lines {
        assert!(layout.routable_of(line));
        let (t1, t2) = offset_of(&layout, line, &a, &b);
        // Both endpoints carry the same offset — the segment is
        // parallel to the center line:
        assert!((t1 - t2).abs() < 1e-3);
        offsets.push(t1);
    }
    for (i, x) in offsets.iter().enumerate() {
        for y in offsets.iter().skip(i + 1) {
            assert!((x - y).abs() >= LINE_OFFSET_STEP - 1e-3, "slots must not overlap");
        }
        assert!(x.abs() >= LINE_OFFSET_STEP - 1e-3, "no line on the center line");
    }
    // The exact deterministic slots:
    assert!((offsets[0] - -2.0).abs() < 1e-3);
    assert!((offsets[1] - 2.0).abs() < 1e-3);
    assert!((offsets[2] - -4.0).abs() < 1e-3);
}

#[test]
fn anchors_stay_on_the_chords_and_the_excess_is_unroutable() {
    // Two 4×4 rectangles: the perpendicular chord through each center
    // is 4 units long (half-length 2 = one lattice step), so exactly
    // two slots (±2) fit — the anchors sit on the rectangles' edges —
    // and a third line has no feasible offset: it is unroutable and
    // falls back to the center line between the two centers.
    let a = rect_at(1, 30.0, 80.0, 4.0, 4.0);
    let b = rect_at(2, 60.0, 80.0, 4.0, 4.0);
    let squares = [a, b];
    let lines = [
        line_between(1, 1, 2),
        line_between(2, 1, 2),
        line_between(3, 1, 2),
    ];
    let layout = LineEndpointLayout::new(&squares, &lines);
    assert!(layout.routable_of(&lines[0]) && layout.routable_of(&lines[1]));
    assert!(!layout.routable_of(&lines[2]));
    assert_eq!(
        layout.endpoints_of(&lines[0]),
        Some((egui::pos2(30.0, 78.0), egui::pos2(60.0, 78.0)))
    );
    assert_eq!(
        layout.endpoints_of(&lines[1]),
        Some((egui::pos2(30.0, 82.0), egui::pos2(60.0, 82.0)))
    );
    // The unroutable fallback: the two rectangle centers:
    assert_eq!(
        layout.endpoints_of(&lines[2]),
        Some((egui::pos2(30.0, 80.0), egui::pos2(60.0, 80.0)))
    );
    // Coinciding centers: no center line — unroutable, same fallback:
    let a = rect_at(1, 80.0, 80.0, 20.0, 20.0);
    let b = rect_at(2, 80.0, 80.0, 20.0, 20.0);
    let line = line_between(1, 1, 2);
    let layout = LineEndpointLayout::new(&[a, b], &[line]);
    assert!(!layout.routable_of(&line));
    assert_eq!(
        layout.endpoints_of(&line),
        Some((egui::pos2(80.0, 80.0), egui::pos2(80.0, 80.0)))
    );
}

#[test]
fn routing_never_crosses_outside_the_rectangles() {
    // A mockup-like scene (routing3.png): four rectangles with a
    // horizontal, a long diagonal and two more connections — every
    // resolved routable line must satisfy the invariants: parallel to
    // its center line, anchored inside both rectangles, distinct slots
    // per pair, and no two lines crossing outside a rectangle.
    let r1 = rect_at(1, 40.0, 40.0, 20.0, 20.0);
    let r2 = rect_at(2, 140.0, 40.0, 20.0, 20.0);
    let r3 = rect_at(3, 90.0, 90.0, 20.0, 20.0);
    let r4 = rect_at(4, 140.0, 140.0, 20.0, 20.0);
    let squares = [r1, r2, r3, r4];
    let lines = [
        line_between(1, 1, 2),
        line_between(2, 1, 4),
        line_between(3, 3, 4),
        line_between(4, 2, 4),
    ];
    let layout = LineEndpointLayout::new(&squares, &lines);
    let by_id = |id: u32| squares.iter().find(|s| s.id == id).copied().expect("fixture");
    let routable: Vec<&Line> = lines.iter().filter(|l| layout.routable_of(l)).collect();
    assert!(!routable.is_empty(), "the scene must route at least one line");
    // Per line: parallel (one offset on both ends), anchored inside
    // both rectangles, and off the center line:
    for line in &routable {
        let (p1, p2) = layout.endpoints_of(line).unwrap();
        let a = by_id(line.from);
        let b = by_id(line.to);
        let (t1, t2) = offset_of(&layout, line, &a, &b);
        assert!((t1 - t2).abs() < 1e-3, "the segment must be parallel to the center line");
        assert!(t1.abs() >= LINE_OFFSET_STEP - 1e-3, "no line on the center line");
        assert!(
            a.rect().expand(1e-3).contains(p1),
            "the first anchor must sit inside its rectangle"
        );
        assert!(
            b.rect().expand(1e-3).contains(p2),
            "the second anchor must sit inside its rectangle"
        );
    }
    // Pairwise: no crossing outside the rectangles:
    for (i, l1) in routable.iter().enumerate() {
        for l2 in routable.iter().skip(i + 1) {
            if (l1.from == l2.from && l1.to == l2.to) || (l1.from == l2.to && l1.to == l2.from) {
                continue; // same pair — parallel, checked via the slots
            }
            let (a1, b1) = layout.endpoints_of(l1).unwrap();
            let (a2, b2) = layout.endpoints_of(l2).unwrap();
            if let Some(x) = segments_intersect(a1, b1, a2, b2) {
                assert!(
                    squares.iter().any(|sq| point_in_rect(x, sq.rect())),
                    "lines {} and {} cross outside every rectangle at ({}, {})",
                    l1.id,
                    l2.id,
                    x.x,
                    x.y
                );
            }
        }
    }
}

#[test]
fn rule9_pushes_the_anchor_to_the_other_side_of_the_crossing() {
    // line 1 (ids 1–2) routes one step *below* its horizontal center
    // line: the segment (20, 49)–(80, 49), passing through rectangle
    // 3 (both of its anchors sit outside rect 3, so it truly *passes*
    // the rectangle and counts for rule 9). line 2 (ids 3–4) is the
    // 45° pair (50, 50) → (90, 10): its chord inside rectangle 3 runs
    // through (50, 50) at 45°, and line 1 crosses it at (49, 49) —
    // chord parameter s = −√2 ≈ −1.41, less than one lattice step from
    // the center. Rule 9 therefore forbids every anchor on the
    // negative side of line 2's center line (|t| > 1.41) — *including*
    // the −2 slot, which would otherwise win the search: it crosses
    // nothing (line 1 sits above its whole segment, cost 0), while
    // every positive slot crosses line 1 once, inside rect 3 (allowed,
    // cost 1). Rule 9 is the only thing that keeps line 2 off the
    // cheaper −2 slot and pushes it to +2:
    let r1 = rect_at(1, 20.0, 51.0, 20.0, 20.0);
    let r2 = rect_at(2, 80.0, 51.0, 4.0, 4.0);
    let r3 = rect_at(3, 50.0, 50.0, 20.0, 20.0);
    let r4 = rect_at(4, 90.0, 10.0, 20.0, 20.0);
    let squares = [r1, r2, r3, r4];
    let lines = [line_between(1, 1, 2), line_between(2, 3, 4)];
    let layout = LineEndpointLayout::new(&squares, &lines);
    // line 1: the horizontal slot at y = 49:
    assert_eq!(
        layout.endpoints_of(&lines[0]),
        Some((egui::pos2(20.0, 49.0), egui::pos2(80.0, 49.0)))
    );
    // line 2: routable, on the POSITIVE side of its center line —
    // the anchors (50, 50) + 2·(0.7071, 0.7071) and (90, 10) +
    // the same offset:
    assert!(layout.routable_of(&lines[1]));
    let (p1, p2) = layout.endpoints_of(&lines[1]).expect("both rectangles exist");
    let step = 2.0_f32 / 2.0_f32.sqrt();
    assert!(
        (p1.x - (50.0 + step)).abs() < 1e-3,
        "rule 9 must forbid the cheaper -2 slot: {p1:?}"
    );
    assert!((p1.y - (50.0 + step)).abs() < 1e-3);
    assert!((p2.x - (90.0 + step)).abs() < 1e-3);
    assert!((p2.y - (10.0 + step)).abs() < 1e-3);
}

#[test]
fn rule9_ignores_a_blocker_anchored_inside_the_rectangle() {
    // The rule-9 refinement (user-confirmed): a gate crossing only
    // counts when the crossing line truly *passes* the rectangle — a
    // line that starts or ends inside it is anchored on one of its
    // chords and crosses the other chords right near its own anchor;
    // that is an artifact of the local anchor geometry, not passing
    // traffic. Rect 2 (4×4 at (81, 80)) sits entirely inside rect 3,
    // so line 1's second anchor (81, 78) lies inside rect 3: line 1
    // crosses rect 3's chord at s = −√2 ≈ −1.41, but as an *anchored*
    // line it no longer blocks rule 9. line 2 (ids 3–4) therefore
    // keeps the −2 slot — the one the unrefined rule 9 pushed it to
    // +2 — and wins the tie on the ascending-t order (both slots cost
    // 0: line 1 stops short of the −2 segment):
    let r1 = rect_at(1, 40.0, 80.0, 20.0, 20.0);
    let r2 = rect_at(2, 81.0, 80.0, 4.0, 4.0);
    let r3 = rect_at(3, 80.0, 79.0, 20.0, 20.0);
    let r4 = rect_at(4, 120.0, 119.0, 20.0, 20.0);
    let squares = [r1, r2, r3, r4];
    let lines = [line_between(1, 1, 2), line_between(2, 3, 4)];
    let layout = LineEndpointLayout::new(&squares, &lines);
    // line 1: unchanged — (81, 78) is its own rectangle's anchor:
    assert_eq!(
        layout.endpoints_of(&lines[0]),
        Some((egui::pos2(40.0, 78.0), egui::pos2(81.0, 78.0)))
    );
    // line 2: routable on the NEGATIVE side — the anchored blocker
    // does not forbid it:
    assert!(layout.routable_of(&lines[1]));
    let (p1, p2) = layout.endpoints_of(&lines[1]).expect("both rectangles exist");
    let step = 2.0_f32 / 2.0_f32.sqrt();
    assert!(
        (p1.x - (80.0 + step)).abs() < 1e-3,
        "the anchored blocker must not forbid the -2 slot: {p1:?}"
    );
    assert!((p1.y - (79.0 - step)).abs() < 1e-3);
    assert!((p2.x - (120.0 + step)).abs() < 1e-3);
    assert!((p2.y - (119.0 - step)).abs() < 1e-3);
}

#[test]
fn rule9_refinement_routes_the_original_square_scene() {
    // The scene from squares.svg — the file that motivated the rule-9
    // refinement: four rectangles, ten lines (two rose pairs, the blue
    // pair {3, 4}, the mint pair {1, 3}). Under the unrefined rule 9
    // the blue line 3→4 was unroutable (dashed, center to center),
    // because the rose lines' *anchors* inside rect 3 / rect 4 blocked
    // every slot on both chords. With the refinement all ten lines
    // route; the blue line takes the +6 slot on pair {3, 4}. The mint
    // pair shifts one lattice step outward as a side effect: line 8's
    // newly routed +6 segment now crosses line 9's old −4 slot inside
    // rect 3 (allowed, but one crossing), and the reverse rule 9
    // rejects −4 as well (that crossing lands at s ≈ +4.15, beyond
    // line 8's +6 anchor) — the clean −6 slot wins. Expected
    // endpoints, tolerance 0.05 (the values come from the 64-bit
    // replica; the router runs in f32):
    let squares = [
        rect_at(1, 37.465, 56.965, 16.01, 16.01),
        rect_at(2, 36.49, 122.29, 16.1, 16.1),
        rect_at(3, 100.52, 110.89, 16.04, 16.04),
        rect_at(4, 57.855, 91.875, 16.09, 16.09),
    ];
    let lines = [
        line_between(1, 1, 2),
        line_between(2, 2, 3),
        line_between(3, 3, 2),
        line_between(4, 2, 1),
        line_between(5, 1, 4),
        line_between(6, 4, 1),
        line_between(7, 4, 3),
        line_between(8, 3, 4),
        line_between(9, 1, 3),
        line_between(10, 3, 1),
    ];
    let expected = [
        ((39.46_f32, 56.99), (38.49, 122.32)),
        ((36.84, 124.26), (100.87, 112.86)),
        ((101.22, 114.83), (37.19, 126.23)),
        ((34.49, 122.26), (35.47, 56.94)),
        ((39.19, 55.96), (59.58, 90.87)),
        ((61.31, 89.86), (40.92, 54.95)),
        ((57.04, 93.70), (99.71, 112.72)),
        ((102.96, 105.41), (60.30, 86.39)),
        ((41.36, 52.41), (104.42, 106.33)),
        ((105.72, 104.81), (42.66, 50.89)),
    ];
    let layout = LineEndpointLayout::new(&squares, &lines);
    for (line, (e1, e2)) in lines.iter().zip(expected) {
        assert!(
            layout.routable_of(line),
            "line {} must route (no dashed fallback)",
            line.id
        );
        let (p1, p2) = layout.endpoints_of(line).expect("both rectangles exist");
        assert!(
            (p1.x - e1.0).abs() < 0.05 && (p1.y - e1.1).abs() < 0.05,
            "line {} first anchor: expected ({}, {}), got ({}, {})",
            line.id,
            e1.0,
            e1.1,
            p1.x,
            p1.y
        );
        assert!(
            (p2.x - e2.0).abs() < 0.05 && (p2.y - e2.1).abs() < 0.05,
            "line {} second anchor: expected ({}, {}), got ({}, {})",
            line.id,
            e2.0,
            e2.1,
            p2.x,
            p2.y
        );
    }
}

#[test]
fn rule9_conflict_is_the_anchor_beyond_the_crossing() {
    // A crossing forbids anchors between it and the rectangle's edge:
    // an anchor conflicts when it shares the crossing's sign and sits
    // farther from the center:
    assert!(rule9_conflict(4.0, 2.0)); // |4| > |2|, same sign
    assert!(rule9_conflict(-4.0, -2.0));
    assert!(!rule9_conflict(2.0, 2.0)); // equal — the crossing sits at the anchor
    assert!(!rule9_conflict(1.0, 2.0)); // the anchor is on the center side
    assert!(!rule9_conflict(-4.0, 2.0)); // opposite sides — never a conflict
    assert!(!rule9_conflict(4.0, -2.0));
    // A crossing at the center conflicts with every anchor:
    assert!(rule9_conflict(2.0, 0.0));
    assert!(rule9_conflict(-2.0, 0.0));
    assert!(!rule9_conflict(0.0, 0.0));
}

#[test]
fn chord_crossing_finds_the_chord_parameter_or_none() {
    // A 20×20 rectangle at (80,80); the chord: horizontal through the
    // center (perp = (1,0), dir = (0,1)), half-length 10 (x 70..90):
    let sq = rect_at(1, 80.0, 80.0, 20.0, 20.0);
    let (perp, dir) = (egui::vec2(1.0, 0.0), egui::vec2(0.0, 1.0));
    // A horizontal segment through the center → s = 0:
    assert_eq!(
        chord_crossing(&sq, perp, dir, egui::pos2(60.0, 80.0), egui::pos2(100.0, 80.0), 10.0),
        Some(0.0)
    );
    // A vertical segment at x = 85 crossing the chord → s = 5:
    assert_eq!(
        chord_crossing(&sq, perp, dir, egui::pos2(85.0, 70.0), egui::pos2(85.0, 90.0), 10.0),
        Some(5.0)
    );
    // A vertical segment at x = 95 — off the chord (cropped at the
    // edge):
    assert_eq!(
        chord_crossing(&sq, perp, dir, egui::pos2(95.0, 70.0), egui::pos2(95.0, 90.0), 10.0),
        None
    );
    // A segment that never reaches the chord's line:
    assert_eq!(
        chord_crossing(&sq, perp, dir, egui::pos2(60.0, 60.0), egui::pos2(70.0, 60.0), 10.0),
        None
    );
    // A segment crossing the chord's line outside its own extent:
    assert_eq!(
        chord_crossing(&sq, perp, dir, egui::pos2(60.0, 70.0), egui::pos2(75.0, 70.0), 10.0),
        None
    );
    // Parallel and on the chord's line itself → the midpoint counts:
    assert_eq!(
        chord_crossing(&sq, perp, dir, egui::pos2(70.0, 80.0), egui::pos2(90.0, 80.0), 10.0),
        Some(0.0)
    );
}

#[test]
fn chord_half_is_the_crop_at_the_rectangle_edge() {
    // Axis-aligned directions reach the edge at half the side; a
    // diagonal reaches it farther (the corner):
    let sq = rect_at(1, 80.0, 80.0, 20.0, 20.0);
    assert!((chord_half(&sq, egui::vec2(0.0, 1.0)) - 10.0).abs() < 1e-4);
    assert!((chord_half(&sq, egui::vec2(1.0, 0.0)) - 10.0).abs() < 1e-4);
    let diag = 1.0_f32 / 2.0_f32.sqrt();
    assert!((chord_half(&sq, egui::vec2(diag, diag)) - 10.0 * 2.0_f32.sqrt()).abs() < 1e-3);
    // A wide rectangle: the horizontal chord still stops at the
    // short side:
    let wide = rect_at(1, 80.0, 80.0, 40.0, 10.0);
    assert!((chord_half(&wide, egui::vec2(0.0, 1.0)) - 5.0).abs() < 1e-4);
}

#[test]
fn segments_intersect_find_the_crossing_point() {
    // An X: the diagonals of a 10×10 square cross at the center:
    let x = segments_intersect(
        egui::pos2(0.0, 0.0),
        egui::pos2(10.0, 10.0),
        egui::pos2(0.0, 10.0),
        egui::pos2(10.0, 0.0),
    )
    .expect("the diagonals cross");
    assert!((x - egui::pos2(5.0, 5.0)).length() < 1e-4);
    // Parallel → no crossing:
    assert!(segments_intersect(
        egui::pos2(0.0, 0.0),
        egui::pos2(10.0, 0.0),
        egui::pos2(0.0, 5.0),
        egui::pos2(10.0, 5.0)
    )
    .is_none());
    // Disjoint (the crossing falls outside both segments):
    assert!(segments_intersect(
        egui::pos2(0.0, 0.0),
        egui::pos2(10.0, 0.0),
        egui::pos2(20.0, -10.0),
        egui::pos2(20.0, 10.0)
    )
    .is_none());
}
#[test]
fn hit_edges_center_edge() {
    let rect = egui::Rect::from_min_max(egui::pos2(100.0, 100.0), egui::pos2(140.0, 140.0));
    let band = egui::vec2(6.0_f32, 6.0_f32);
    // outside the square → no edges at all:
    assert_eq!(hit_edges(rect, egui::pos2(99.0, 120.0), band), None);
    assert_eq!(hit_edges(rect, egui::pos2(141.0, 120.0), band), None);
    // inside, away from the edges → center (move):
    assert_eq!(
        hit_edges(rect, egui::pos2(120.0, 120.0), band),
        Some(Edges::NONE)
    );
    assert_eq!(
        hit_edges(rect, egui::pos2(115.0, 120.0), band),
        Some(Edges::NONE)
    );
    // an edge band → resize that edge:
    assert_eq!(
        hit_edges(rect, egui::pos2(101.0, 120.0), band),
        Some(Edges {
            left: true,
            ..Edges::NONE
        })
    ); // left
    assert_eq!(
        hit_edges(rect, egui::pos2(139.0, 120.0), band),
        Some(Edges {
            right: true,
            ..Edges::NONE
        })
    ); // right
    assert_eq!(
        hit_edges(rect, egui::pos2(120.0, 101.0), band),
        Some(Edges {
            top: true,
            ..Edges::NONE
        })
    ); // top
    assert_eq!(
        hit_edges(rect, egui::pos2(120.0, 139.0), band),
        Some(Edges {
            bottom: true,
            ..Edges::NONE
        })
    ); // bottom
    // the band boundary itself counts as the edge:
    assert_eq!(
        hit_edges(rect, egui::pos2(106.0, 120.0), band),
        Some(Edges {
            left: true,
            ..Edges::NONE
        })
    );
    // a corner is both of its edges:
    assert_eq!(
        hit_edges(rect, egui::pos2(101.0, 101.0), band),
        Some(Edges {
            left: true,
            top: true,
            ..Edges::NONE
        })
    );
    assert_eq!(
        hit_edges(rect, egui::pos2(139.0, 139.0), band),
        Some(Edges {
            right: true,
            bottom: true,
            ..Edges::NONE
        })
    );
    // a 40×20 rectangle: the band caps per axis (6 px left/right,
    // 5 px top/bottom) — a point within 6 px horizontally but 5+ px
    // vertically is still the left/right edge:
    let rrect = egui::Rect::from_min_max(egui::pos2(100.0, 110.0), egui::pos2(140.0, 130.0));
    let rband = egui::vec2(6.0_f32, 5.0_f32);
    assert_eq!(
        hit_edges(rrect, egui::pos2(120.0, 120.0), rband),
        Some(Edges::NONE)
    );
    assert_eq!(
        hit_edges(rrect, egui::pos2(105.5, 120.0), rband),
        Some(Edges {
            left: true,
            ..Edges::NONE
        })
    );
    assert_eq!(
        hit_edges(rrect, egui::pos2(134.5, 120.0), rband),
        Some(Edges {
            right: true,
            ..Edges::NONE
        })
    );
    assert_eq!(
        hit_edges(rrect, egui::pos2(120.0, 115.0), rband),
        Some(Edges {
            top: true,
            ..Edges::NONE
        })
    );
    assert_eq!(
        hit_edges(rrect, egui::pos2(120.0, 125.0), rband),
        Some(Edges {
            bottom: true,
            ..Edges::NONE
        })
    );
    assert_eq!(
        hit_edges(rrect, egui::pos2(105.5, 115.0), rband),
        Some(Edges {
            left: true,
            top: true,
            ..Edges::NONE
        })
    );
}

#[test]
fn frontmost_hit_picks_the_topmost_square_and_edges() {
    // view = the 160×160 canvas over the default 408×408 image
    // (2.55 px per SVG unit):
    let view = egui::Rect::from_min_size(
        egui::pos2(0.0_f32, 0.0_f32),
        egui::vec2(160.0_f32, 160.0_f32),
    );
    let img = egui::Rect::from_min_max(egui::pos2(10.0, 48.0), egui::pos2(418.0, 456.0));
    // sq1 (center 80,80, 20×20) → screen (188.5,226.5)–(239.5,277.5),
    // outline band 6 px (51·0.25 > 6):
    let sq1 = sample_rectangle(1);
    assert_eq!(
        frontmost_hit(view, &[sq1], egui::pos2(214.0, 252.0), img),
        Some(RectangleHint {
            id: 1,
            edges: Edges::NONE
        })
    );
    assert_eq!(
        frontmost_hit(view, &[sq1], egui::pos2(192.0, 252.0), img),
        Some(RectangleHint {
            id: 1,
            edges: Edges {
                left: true,
                ..Edges::NONE
            }
        })
    );
    assert_eq!(
        frontmost_hit(view, &[sq1], egui::pos2(214.0, 230.0), img),
        Some(RectangleHint {
            id: 1,
            edges: Edges {
                top: true,
                ..Edges::NONE
            }
        })
    );
    assert_eq!(
        frontmost_hit(view, &[sq1], egui::pos2(192.0, 230.0), img),
        Some(RectangleHint {
            id: 1,
            edges: Edges {
                left: true,
                top: true,
                ..Edges::NONE
            }
        })
    );
    // outside the square → no hit at all:
    assert_eq!(
        frontmost_hit(view, &[sq1], egui::pos2(250.0, 252.0), img),
        None
    );
    // a small square (center 40,40, 8×8) → screen (101.8,139.8)–
    // (122.2,160.2): the band is capped at ¼ of its on-screen size
    // (5.1 px, not 6), so (107.0,150.0) is still the center — without
    // the cap it would be the left outline band:
    let small = Rectangle {
        id: 2,
        center: egui::pos2(40.0, 40.0),
        size: egui::vec2(8.0, 8.0),
        color: egui::Color32::from_rgb(94, 225, 145),
    };
    assert_eq!(
        frontmost_hit(view, &[small], egui::pos2(107.0, 150.0), img),
        Some(RectangleHint {
            id: 2,
            edges: Edges::NONE
        })
    );
    assert_eq!(
        frontmost_hit(view, &[small], egui::pos2(104.0, 150.0), img),
        Some(RectangleHint {
            id: 2,
            edges: Edges {
                left: true,
                ..Edges::NONE
            }
        })
    );
    // two overlapping squares (sq3 painted over sq1): the frontmost
    // (last in document order) one wins wherever both cover the
    // pointer, and it is the only one hit where they do not — sq3
    // (center 90,90, 20×20) → screen (214,252)–(265,303):
    let sq3 = Rectangle {
        id: 3,
        center: egui::pos2(90.0, 90.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(125, 185, 255),
    };
    let both = [sq1, sq3];
    // (230,260) is inside both → the frontmost sq3 is reported (its
    // own edges):
    assert_eq!(
        frontmost_hit(view, &both, egui::pos2(230.0, 260.0), img),
        Some(RectangleHint {
            id: 3,
            edges: Edges::NONE
        })
    );
    // (260,260) is only over sq3, near its right edge:
    assert_eq!(
        frontmost_hit(view, &both, egui::pos2(260.0, 260.0), img),
        Some(RectangleHint {
            id: 3,
            edges: Edges {
                right: true,
                ..Edges::NONE
            }
        })
    );
    // (200,250) is only over sq1 (sq3 does not cover it):
    assert_eq!(
        frontmost_hit(view, &both, egui::pos2(200.0, 250.0), img),
        Some(RectangleHint {
            id: 1,
            edges: Edges::NONE
        })
    );
}

#[test]
fn frontmost_hit_ignores_positions_outside_the_image_rect() {
    // A square bigger than the current view projects past the image
    // rect — its on-screen rect then also covers the button row and
    // the margins. View (0,0) 20×20 over the 40×40 image (2 px per
    // SVG unit); a 20×20 square centered at (0,0) → SVG rect
    // (−10,−10)–(10,10) → screen (−10,28)–(30,68), reaching up into
    // the button-row band (y < 48):
    let view =
        egui::Rect::from_min_size(egui::pos2(0.0_f32, 0.0_f32), egui::vec2(20.0_f32, 20.0_f32));
    let img = egui::Rect::from_min_max(egui::pos2(10.0, 48.0), egui::pos2(50.0, 88.0));
    let big = Rectangle {
        id: 1,
        center: egui::pos2(0.0, 0.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    };
    // (15, 30): over the button-row band, inside the square's
    // on-screen rect, outside the image rect → no hit (without the
    // guard it would be a top-edge resize grab):
    assert_eq!(
        frontmost_hit(view, &[big], egui::pos2(15.0, 30.0), img),
        None
    );
    // (15, 50): inside the image rect and the square → hits:
    assert_eq!(
        frontmost_hit(view, &[big], egui::pos2(15.0, 50.0), img),
        Some(RectangleHint {
            id: 1,
            edges: Edges::NONE
        })
    );
}

#[test]
fn screen_to_svg_maps_the_image_into_the_view() {
    // f32 rounding: compare with a tolerance, not `assert_eq`:
    let near = |a: egui::Pos2, b: egui::Pos2| a.distance(b) < 1e-3_f32;
    // A 408×408 image over the 160×160 canvas (scale
    // 160/408): the image corners and center map to the view corners
    // and center:
    let view = egui::Rect::from_min_size(
        egui::pos2(0.0_f32, 0.0_f32),
        egui::vec2(160.0_f32, 160.0_f32),
    );
    let img = egui::Rect::from_min_max(egui::pos2(10.0, 48.0), egui::pos2(418.0, 456.0));
    assert!(near(
        screen_to_svg(view, img, egui::pos2(10.0, 48.0)),
        egui::pos2(0.0, 0.0)
    ));
    assert!(near(
        screen_to_svg(view, img, egui::pos2(418.0, 456.0)),
        egui::pos2(160.0, 160.0)
    ));
    assert!(near(
        screen_to_svg(view, img, egui::pos2(214.0, 252.0)),
        egui::pos2(80.0, 80.0)
    ));
    // A panned/zoomed view over a 200×200 image at the origin (2 px
    // per SVG unit): the screen center of the image maps into the
    // middle of the view:
    let view = egui::Rect::from_min_size(
        egui::pos2(10.0_f32, 20.0_f32),
        egui::vec2(80.0_f32, 80.0_f32),
    );
    let img = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(200.0, 200.0));
    assert!(near(
        screen_to_svg(view, img, egui::pos2(100.0, 100.0)),
        egui::pos2(50.0, 60.0)
    ));
    // The inverse of `sq_screen_rect`: the screen center of a square
    // maps back to its SVG center:
    let view = egui::Rect::from_min_size(
        egui::pos2(5.0_f32, 8.0_f32),
        egui::vec2(100.0_f32, 50.0_f32),
    );
    let img = egui::Rect::from_min_max(egui::pos2(10.0, 10.0), egui::pos2(410.0, 210.0));
    let sq = sample_rectangle(1); // center (80,80)
    assert!(near(
        screen_to_svg(view, img, sq_screen_rect(view, &sq, img).center()),
        egui::pos2(80.0, 80.0)
    ));
}

#[test]
fn anchor_and_dir_pick() {
    let sq = sample_rectangle(1); // center (80,80), 20×20 → x 70..90, y 70..90
    // grab on the left edge → the right side stays fixed (dir −1);
    // the grab point is on the center line vertically → the bottom
    // side (min_y, dir +1):
    let (anchor, dir) = anchor_and_dir(&sq, egui::pos2(72.0, 80.0));
    assert_eq!(anchor, egui::pos2(90.0, 70.0));
    assert_eq!(dir, egui::vec2(-1.0, 1.0));
    // grab on the top edge → the bottom side stays fixed (dir −1):
    let (anchor, dir) = anchor_and_dir(&sq, egui::pos2(80.0, 72.0));
    assert_eq!(anchor, egui::pos2(70.0, 90.0));
    assert_eq!(dir, egui::vec2(1.0, -1.0));
    // grab on the bottom-left corner → the top-right side stays fixed:
    let (anchor, dir) = anchor_and_dir(&sq, egui::pos2(71.0, 89.0));
    assert_eq!(anchor, egui::pos2(90.0, 70.0));
    assert_eq!(dir, egui::vec2(-1.0, 1.0));
    // grab on the top-right corner → the bottom-left side stays fixed:
    let (anchor, dir) = anchor_and_dir(&sq, egui::pos2(89.0, 71.0));
    assert_eq!(anchor, egui::pos2(70.0, 90.0));
    assert_eq!(dir, egui::vec2(1.0, -1.0));
}

#[test]
fn resize_square_edge_and_corner() {
    let mut sq = sample_rectangle(1); // center (80,80), 20×20 → x 70..90, y 70..90
    // left edge (the right side x=90 stays fixed, dir −1), grow to x=50:
    // the width becomes 40, the height stays 20:
    resize_square(
        &mut sq,
        egui::pos2(90.0, 70.0),
        egui::vec2(-1.0, 1.0),
        Edges {
            left: true,
            ..Edges::NONE
        },
        egui::pos2(50.0, 80.0),
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
    );
    assert_eq!(sq.center, egui::pos2(70.0, 80.0));
    assert_eq!(sq.size, egui::vec2(40.0, 20.0));
    // shrinking is clamped to MIN_SIDE (width only — an edge drag
    // leaves the other axis untouched):
    resize_square(
        &mut sq,
        egui::pos2(90.0, 70.0),
        egui::vec2(-1.0, 1.0),
        Edges {
            left: true,
            ..Edges::NONE
        },
        egui::pos2(88.0, 80.0),
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
    );
    assert_eq!(sq.center, egui::pos2(88.0, 80.0));
    assert_eq!(sq.size, egui::vec2(MIN_SIDE, 20.0));
    // top edge of a fresh square (the bottom side y=90 stays fixed,
    // dir −1), grow upward to y=40: the height becomes 50, the width
    // stays 20 — an edge drag resizes one axis only:
    let mut sq = sample_rectangle(2);
    resize_square(
        &mut sq,
        egui::pos2(70.0, 90.0),
        egui::vec2(1.0, -1.0),
        Edges {
            top: true,
            ..Edges::NONE
        },
        egui::pos2(80.0, 40.0),
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
    );
    assert_eq!(sq.center, egui::pos2(80.0, 65.0));
    assert_eq!(sq.size, egui::vec2(20.0, 50.0));
    // a corner grab resizes both axes independently (a square becomes
    // a rectangle): anchor at the bottom-right corner (90,90),
    // dir (−1,−1), grab to (60,50):
    let mut sq = sample_rectangle(3);
    resize_square(
        &mut sq,
        egui::pos2(90.0, 90.0),
        egui::vec2(-1.0, -1.0),
        Edges {
            left: true,
            top: true,
            ..Edges::NONE
        },
        egui::pos2(60.0, 50.0),
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
    );
    assert_eq!(sq.center, egui::pos2(75.0, 70.0));
    assert_eq!(sq.size, egui::vec2(30.0, 40.0));
    // the view edge limits the growth (view = the 160×160 canvas
    // here; bottom edge y=110, dir +1):
    let mut sq = Rectangle {
        id: 4,
        center: egui::pos2(80.0, 100.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    };
    resize_square(
        &mut sq,
        egui::pos2(70.0, 110.0),
        egui::vec2(1.0, 1.0),
        Edges {
            bottom: true,
            ..Edges::NONE
        },
        egui::pos2(80.0, 300.0),
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
    );
    assert_eq!(sq.center, egui::pos2(80.0, 135.0));
    assert_eq!(sq.size, egui::vec2(20.0, 50.0));
    // extending away from the canvas is limited by the anchor itself
    // (left edge x=80, anchor at x=100, dir −1):
    let mut sq = Rectangle {
        id: 5,
        center: egui::pos2(90.0, 80.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    };
    resize_square(
        &mut sq,
        egui::pos2(100.0, 70.0),
        egui::vec2(-1.0, 1.0),
        Edges {
            left: true,
            ..Edges::NONE
        },
        egui::pos2(20.0, 80.0),
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
    );
    assert_eq!(sq.center, egui::pos2(60.0, 80.0));
    assert_eq!(sq.size, egui::vec2(80.0, 20.0));
    // zoomed-out view (640×640): the limit follows the view, not the
    // 160×160 canvas. Rectangle at (300,300), 20×20 → x 290..310;
    // right-edge grab → anchor at the left side (290), dir +1, grab
    // to x = 500 → width 210 (the old canvas limit would have been
    // 160 − 290 < 0 and broken this):
    let mut sq = Rectangle {
        id: 6,
        center: egui::pos2(300.0, 300.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    };
    resize_square(
        &mut sq,
        egui::pos2(290.0, 290.0),
        egui::vec2(1.0, 1.0),
        Edges {
            right: true,
            ..Edges::NONE
        },
        egui::pos2(500.0, 300.0),
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 640.0)),
    );
    assert_eq!(sq.center, egui::pos2(395.0, 300.0));
    assert_eq!(sq.size, egui::vec2(210.0, 20.0));
    // and the growth is capped at the opposite view edge (grab to
    // x = 700 → width capped at 640 − 290 = 350, flush with the
    // edge):
    resize_square(
        &mut sq,
        egui::pos2(290.0, 290.0),
        egui::vec2(1.0, 1.0),
        Edges {
            right: true,
            ..Edges::NONE
        },
        egui::pos2(700.0, 300.0),
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 640.0)),
    );
    assert_eq!(sq.center, egui::pos2(465.0, 300.0));
    assert_eq!(sq.size, egui::vec2(350.0, 20.0));
}

#[test]
fn resize_keeps_min_side_when_the_view_edge_is_closer() {
    // Reachable state: a MIN_SIDE×MIN_SIDE square whose top-left
    // corner (10, 70) sits just outside the view's top-left corner
    // (11, 71) — the view was panned/zoomed past the square. A
    // corner grab from inside the view (11, 71) then has both
    // limits below MIN_SIDE (14 − 11 = 3, 74 − 71 = 3): the old
    // code let both sides shrink to 3, below MIN_SIDE. A side must
    // never end up under the minimum — the square keeps its
    // MIN_SIDE×MIN_SIDE size, anchored at the opposite corner (14, 74).
    let mut sq = Rectangle {
        id: 1,
        center: egui::pos2(12.0, 72.0),
        size: egui::vec2(4.0, 4.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    };
    // the grab (11, 71) is in the top-left quadrant of the square →
    // anchor at the bottom-right corner, dir (−1, −1):
    let (anchor, dir) = anchor_and_dir(&sq, egui::pos2(11.0, 71.0));
    assert_eq!(anchor, egui::pos2(14.0, 74.0));
    assert_eq!(dir, egui::vec2(-1.0, -1.0));
    resize_square(
        &mut sq,
        anchor,
        dir,
        Edges {
            left: true,
            top: true,
            ..Edges::NONE
        },
        egui::pos2(11.0, 71.0),
        egui::Rect::from_min_size(egui::pos2(11.0, 71.0), egui::vec2(100.0, 100.0)),
    );
    assert_eq!(sq.size, egui::vec2(MIN_SIDE, MIN_SIDE));
    // the anchored (bottom-right) corner stays put:
    assert_eq!(sq.rect().max, egui::pos2(14.0, 74.0));
}

#[test]
fn point_segment_distance_is_the_shortest_distance_to_the_segment() {
    let a = egui::pos2(0.0, 0.0);
    let b = egui::pos2(10.0, 0.0);
    // a point whose perpendicular foot lies on the segment → the
    // perpendicular distance:
    assert!((point_segment_distance(egui::pos2(5.0, 4.0), a, b) - 4.0).abs() < 1e-6);
    // a point beyond an endpoint → the distance to the nearer endpoint
    // ((13, 4) is 5 from (10, 0); (−3, 4) is 5 from (0, 0)):
    assert!((point_segment_distance(egui::pos2(13.0, 4.0), a, b) - 5.0).abs() < 1e-6);
    assert!((point_segment_distance(egui::pos2(-3.0, 4.0), a, b) - 5.0).abs() < 1e-6);
    // an endpoint is distance zero:
    assert!(point_segment_distance(b, a, b) < 1e-6);
    // a degenerate segment (a == b) → the distance to that point:
    assert!((point_segment_distance(egui::pos2(5.0, 6.0), a, a) - (61.0_f32).sqrt()).abs() < 1e-6);
}

#[test]
fn color_choices_are_the_nine_specified_colors() {
    // The Color tool offers exactly the 9 specified colors, in the
    // specified order…
    assert_eq!(
        COLOR_CHOICES,
        [
            egui::Color32::from_rgb(0xEB, 0xEB, 0xEB), // Platinum
            egui::Color32::from_rgb(0xFF, 0xEF, 0xAD), // Vanilla Custard
            egui::Color32::from_rgb(0xCF, 0xBA, 0xE1), // Thistle
            egui::Color32::from_rgb(0x98, 0xCB, 0xB4), // Muted Teal
            egui::Color32::from_rgb(0x9C, 0xAF, 0xB7), // Cool Steel
            egui::Color32::from_rgb(0x58, 0xB7, 0xDA), // Sky Surge
            egui::Color32::from_rgb(0xE5, 0x8F, 0x65), // Tangerine Dream
            egui::Color32::from_rgb(0xD1, 0x7B, 0x88), // Old Rose
            egui::Color32::from_rgb(0x1F, 0x1F, 0x1F), // Carbon Black
        ]
    );
    // …all distinct:
    for (i, a) in COLOR_CHOICES.iter().enumerate() {
        for b in COLOR_CHOICES.iter().skip(i + 1) {
            assert_ne!(a, b, "COLOR_CHOICES must be 9 distinct colors");
        }
    }
}

#[test]
fn default_color_is_platinum_and_selectable() {
    // Platinum (0xEBEBEB) is the default selected color…
    assert_eq!(DEFAULT_COLOR, egui::Color32::from_rgb(0xEB, 0xEB, 0xEB));
    // …and it must be one of the selectable choices:
    assert!(
        COLOR_CHOICES.contains(&DEFAULT_COLOR),
        "DEFAULT_COLOR must be one of COLOR_CHOICES"
    );
}
