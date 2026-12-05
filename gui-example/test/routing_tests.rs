//! Unit tests for the `routing` module — the code under test is
//! [src/routing.rs](../../src/routing.rs).
//!
//! This file is not compiled on its own: it is pulled into the
//! crate as `crate::routing::tests` by the `#[path]` declaration at
//! the end of `src/routing.rs`, so `use super::*;` below still
//! reaches the module's private items.

use super::*;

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
/// given) — a one-line document, so each line is alone on its edge and
/// lands in the middle:
fn single_line_endpoints(a: Rectangle, b: Rectangle) -> (egui::Pos2, egui::Pos2) {
    let squares = [a, b];
    let line = Line {
        id: 1,
        from: a.id,
        to: b.id,
        color: egui::Color32::from_rgb(214, 214, 214),
    };
    let lines = [line];
    LineRouter::new(&squares, &lines)
        .endpoints_of(&line)
        .expect("both rectangles exist")
}

#[test]
fn line_endpoints_connect_at_90_degrees() {
    // b to the right of a (dominant x) → a's right-edge midpoint to
    // b's left-edge midpoint (at each rect's center y):
    let a = rect_at(1, 60.0, 60.0, 20.0, 20.0); // x 50..70
    let b = rect_at(2, 100.0, 60.0, 20.0, 20.0); // x 90..110
    assert_eq!(
        single_line_endpoints(a, b),
        (egui::pos2(70.0, 60.0), egui::pos2(90.0, 60.0))
    );
    // reversed — the endpoints stay on the two rectangles' facing edges (a's left / b's
    // right):
    assert_eq!(
        single_line_endpoints(b, a),
        (egui::pos2(90.0, 60.0), egui::pos2(70.0, 60.0))
    );
    // b below a (dominant y) → a's bottom-edge midpoint to b's
    // top-edge midpoint (at each rect's center x):
    let a = rect_at(1, 80.0, 60.0, 20.0, 20.0); // y 50..70
    let b = rect_at(2, 80.0, 100.0, 20.0, 20.0); // y 90..110
    assert_eq!(
        single_line_endpoints(a, b),
        (egui::pos2(80.0, 70.0), egui::pos2(80.0, 90.0))
    );
    // reversed (b's bottom / a's top):
    assert_eq!(
        single_line_endpoints(b, a),
        (egui::pos2(80.0, 90.0), egui::pos2(80.0, 70.0))
    );
    // a tie (|dx| == |dy|) goes to the left/right pair for the `from`
    // edge — the `to` rect gets the other axis's edge (its top):
    let a = rect_at(1, 80.0, 80.0, 20.0, 20.0);
    let b = rect_at(2, 120.0, 120.0, 20.0, 20.0);
    assert_eq!(
        single_line_endpoints(a, b),
        (egui::pos2(90.0, 80.0), egui::pos2(120.0, 110.0))
    );
    // the dominant axis wins over a small offset on the other one —
    // but the single bend's corner would land on the `to` rect's top
    // edge (a nearly-aligned pair) → the two-bend fallback: the facing
    // edges' midpoints (b's left), bent around the midpoint between
    // the edges:
    let a = rect_at(1, 80.0, 80.0, 20.0, 20.0); // y 70..90
    let b = rect_at(2, 120.0, 90.0, 20.0, 20.0); // y 80..100
    assert_eq!(
        single_line_endpoints(a, b),
        (egui::pos2(90.0, 80.0), egui::pos2(110.0, 90.0))
    );
    // a wide rectangle — the endpoints sit on its edges' midpoints
    // (center y), not on its center:
    let a = rect_at(1, 40.0, 80.0, 30.0, 20.0); // x 25..55
    let b = rect_at(2, 100.0, 80.0, 20.0, 20.0);
    assert_eq!(
        single_line_endpoints(a, b),
        (egui::pos2(55.0, 80.0), egui::pos2(90.0, 80.0))
    );
}

#[test]
fn line_endpoints_space_lines_evenly_along_a_shared_edge() {
    // b and c to the right of a (dominant x) — both lines land on a's
    // right edge (x = 70, y 45..75, length 30): with two lines on the
    // edge the slots are 1/3 and 2/3 of the way along it, ordered by
    // the other endpoint's position along the edge (b, the higher one,
    // first) — so a's endpoints are 10 units (30 / (2 + 1)) apart:
    let a = rect_at(1, 60.0, 60.0, 20.0, 30.0); // x 50..70, y 45..75
    let b = rect_at(2, 100.0, 50.0, 20.0, 20.0);
    let c = rect_at(3, 100.0, 70.0, 20.0, 20.0);
    let squares = [a, b, c];
    let ab = Line {
        id: 1,
        from: a.id,
        to: b.id,
        color: egui::Color32::from_rgb(214, 214, 214),
    };
    let ac = Line {
        id: 2,
        from: a.id,
        to: c.id,
        color: egui::Color32::from_rgb(214, 214, 214),
    };
    let lines = [ab, ac];
    let endpoints = LineRouter::new(&squares, &lines);
    // b and c are each alone on their edge (b's and c's left edges —
    // the two-bend fallback: a's center y sits on b's bottom edge and
    // on c's top edge) — still the midpoint:
    assert_eq!(
        endpoints.endpoints_of(&ab),
        Some((egui::pos2(70.0, 55.0), egui::pos2(90.0, 50.0)))
    );
    assert_eq!(
        endpoints.endpoints_of(&ac),
        Some((egui::pos2(70.0, 65.0), egui::pos2(90.0, 70.0)))
    );
    // three lines on the same edge (length 20) → slots at 1/4, 2/4
    // and 3/4 — 5 units (20 / (3 + 1)) apart:
    let a = rect_at(1, 60.0, 60.0, 20.0, 20.0); // x 50..70, y 50..70
    let b = rect_at(2, 100.0, 55.0, 20.0, 20.0);
    let c = rect_at(3, 100.0, 60.0, 20.0, 20.0);
    let d = rect_at(4, 100.0, 65.0, 20.0, 20.0);
    let squares = [a, b, c, d];
    let ab = Line {
        id: 1,
        from: a.id,
        to: b.id,
        color: egui::Color32::from_rgb(214, 214, 214),
    };
    let ac = Line {
        id: 2,
        from: a.id,
        to: c.id,
        color: egui::Color32::from_rgb(214, 214, 214),
    };
    let ad = Line {
        id: 3,
        from: a.id,
        to: d.id,
        color: egui::Color32::from_rgb(214, 214, 214),
    };
    let lines = [ab, ac, ad];
    let endpoints = LineRouter::new(&squares, &lines);
    // b, c and d are each alone on their edge (b's and d's left edges
    // — the two-bend fallback: a's center y sits on b's bottom edge
    // and on d's top edge — and c's left edge, the straight case) —
    // each still the midpoint of its edge:
    assert_eq!(
        endpoints.endpoints_of(&ab),
        Some((egui::pos2(70.0, 55.0), egui::pos2(90.0, 55.0)))
    );
    assert_eq!(
        endpoints.endpoints_of(&ac),
        Some((egui::pos2(70.0, 60.0), egui::pos2(90.0, 60.0)))
    );
    assert_eq!(
        endpoints.endpoints_of(&ad),
        Some((egui::pos2(70.0, 65.0), egui::pos2(90.0, 65.0)))
    );
    // lines on different edges of a do not share spacing — a line
    // alone on its edge stays in the middle (b on a's right edge, c on
    // its top edge):
    let a = rect_at(1, 60.0, 60.0, 20.0, 20.0);
    let b = rect_at(2, 100.0, 60.0, 20.0, 20.0);
    let c = rect_at(3, 60.0, 20.0, 20.0, 20.0);
    let squares = [a, b, c];
    let ab = Line {
        id: 1,
        from: a.id,
        to: b.id,
        color: egui::Color32::from_rgb(214, 214, 214),
    };
    let ac = Line {
        id: 2,
        from: a.id,
        to: c.id,
        color: egui::Color32::from_rgb(214, 214, 214),
    };
    let lines = [ab, ac];
    let endpoints = LineRouter::new(&squares, &lines);
    assert_eq!(
        endpoints.endpoints_of(&ab),
        Some((egui::pos2(70.0, 60.0), egui::pos2(90.0, 60.0)))
    );
    assert_eq!(
        endpoints.endpoints_of(&ac),
        Some((egui::pos2(60.0, 50.0), egui::pos2(60.0, 30.0)))
    );
}

/// The crossing swap: two lines on a shared edge that would cross
/// each other (one line's segment passing through the other's) take
/// each other's slot — the spacing along the edge is the same, only
/// which line gets which slot changes:
#[test]
fn two_crossing_lines_on_a_shared_edge_swap_their_slots() {
    // a's right edge (x = 115, y 85..115, length 30) holds both lines —
    // slots at 1/3 (y = 95) and 2/3 (y = 105), key order b (center y
    // 60) then c (center y 75). In that order the lines cross: a→b's
    // horizontal segment (y = 95, x 115..300) passes through a→c's
    // vertical segment (x = 160, y 90..105) — so the slots are
    // swapped (a→b takes the lower slot, a→c the upper one):
    let a = rect_at(1, 100.0, 100.0, 30.0, 30.0); // x 85..115, y 85..115
    let b = rect_at(2, 300.0, 60.0, 40.0, 40.0); // x 280..320, y 40..80
    let c = rect_at(3, 160.0, 75.0, 30.0, 30.0); // x 145..175, y 60..90
    let squares = [a, b, c];
    let ab = Line {
        id: 1,
        from: a.id,
        to: b.id,
        color: egui::Color32::from_rgb(214, 214, 214),
    };
    let ac = Line {
        id: 2,
        from: a.id,
        to: c.id,
        color: egui::Color32::from_rgb(214, 214, 214),
    };
    let lines = [ab, ac];
    let layout = LineRouter::new(&squares, &lines);
    // b's and c's bottom-edge midpoints are unchanged (each line is
    // alone on its edge):
    assert_eq!(
        layout.endpoints_of(&ab),
        Some((egui::pos2(115.0, 105.0), egui::pos2(300.0, 80.0)))
    );
    assert_eq!(
        layout.endpoints_of(&ac),
        Some((egui::pos2(115.0, 95.0), egui::pos2(160.0, 90.0)))
    );
    // the bends follow the swapped endpoints (each line still bends at
    // the single-bend corner (to.x, from.y)):
    assert_eq!(
        layout.shape_of(&ab).expect("both rectangles exist").bends,
        [Some(egui::pos2(300.0, 105.0)), None]
    );
    assert_eq!(
        layout.shape_of(&ac).expect("both rectangles exist").bends,
        [Some(egui::pos2(160.0, 95.0)), None]
    );
}

/// …but two lines on a shared edge that do not cross keep the key
/// order (the swap is applied only when it strictly reduces the
/// crossing count):
#[test]
fn two_non_crossing_lines_on_a_shared_edge_keep_the_key_order() {
    // both lines land on a's right edge (x = 115, y 85..115) — b's
    // center y (50) sorts before c's (150): a→b at 1/3 (y = 95), a→c
    // at 2/3 (y = 105). In the key order the lines do not cross (the
    // two vertical segments, both on x = 200, are disjoint: y 70..95
    // and y 105..130) — the key order is kept:
    let a = rect_at(1, 100.0, 100.0, 30.0, 30.0); // x 85..115, y 85..115
    let b = rect_at(2, 200.0, 50.0, 40.0, 40.0); // x 180..220, y 30..70
    let c = rect_at(3, 200.0, 150.0, 40.0, 40.0); // x 180..220, y 130..170
    let squares = [a, b, c];
    let ab = Line {
        id: 1,
        from: a.id,
        to: b.id,
        color: egui::Color32::from_rgb(214, 214, 214),
    };
    let ac = Line {
        id: 2,
        from: a.id,
        to: c.id,
        color: egui::Color32::from_rgb(214, 214, 214),
    };
    let lines = [ab, ac];
    let layout = LineRouter::new(&squares, &lines);
    assert_eq!(
        layout.endpoints_of(&ab),
        Some((egui::pos2(115.0, 95.0), egui::pos2(200.0, 70.0)))
    );
    assert_eq!(
        layout.endpoints_of(&ac),
        Some((egui::pos2(115.0, 105.0), egui::pos2(200.0, 130.0)))
    );
    assert_eq!(
        layout.shape_of(&ab).expect("both rectangles exist").bends,
        [Some(egui::pos2(200.0, 95.0)), None]
    );
    assert_eq!(
        layout.shape_of(&ac).expect("both rectangles exist").bends,
        [Some(egui::pos2(200.0, 105.0)), None]
    );
}

/// Two lines between the *same pair* of rectangles share **both**
/// endpoint edges — the slots then have to be chosen over both edges
/// together: exactly one of the two edges is swapped (swapping both
/// would recreate the crossing, which a per-edge comparison against the
/// unswapped state misses):
#[test]
fn two_lines_between_the_same_pair_of_rectangles_come_out_crossing_free() {
    // a's left edge (x = 85, y 75..105) and b's bottom edge (y = 45,
    // x 25..55) each hold both lines — |dx| == |dy| (the tie goes to x)
    // and the bend corner (40, 90) lies outside both rectangles →
    // Bend1. Key order (both lines tie on the other endpoint and sort
    // by line id on both edges): line 1 (85, 85) → (35, 45), line 2
    // (85, 95) → (45, 45) — the two lines cross (line 1's horizontal
    // segment, y = 85, passes through line 2's vertical segment,
    // x = 45, at (45, 85)). The pass swaps a's left edge — the first
    // two-line edge in the fixed order — removing the crossing:
    let a = rect_at(1, 100.0, 90.0, 30.0, 30.0); // x 85..115, y 75..105
    let b = rect_at(2, 40.0, 30.0, 30.0, 30.0); // x 25..55, y 15..45
    let squares = [a, b];
    let l1 = Line {
        id: 1,
        from: a.id,
        to: b.id,
        color: egui::Color32::from_rgb(214, 214, 214),
    };
    let l2 = Line {
        id: 2,
        from: a.id,
        to: b.id,
        color: egui::Color32::from_rgb(214, 214, 214),
    };
    let lines = [l1, l2];
    let layout = LineRouter::new(&squares, &lines);
    assert_eq!(
        layout.endpoints_of(&l1),
        Some((egui::pos2(85.0, 95.0), egui::pos2(35.0, 45.0)))
    );
    assert_eq!(
        layout.endpoints_of(&l2),
        Some((egui::pos2(85.0, 85.0), egui::pos2(45.0, 45.0)))
    );
    // the bends follow the swapped endpoints (each line bends at the
    // single-bend corner (to.x, from.y)):
    assert_eq!(
        layout.shape_of(&l1).expect("both rectangles exist").bends,
        [Some(egui::pos2(35.0, 95.0)), None]
    );
    assert_eq!(
        layout.shape_of(&l2).expect("both rectangles exist").bends,
        [Some(egui::pos2(45.0, 85.0)), None]
    );
}

/// The two-bend fallback ([`LineMode::Bend2`]): for a nearly-aligned
/// pair — the single bend's corner would land on (or inside) one of
/// the rectangles — the line connects at the facing edges' midpoints,
/// the two corners on the midpoint between the edges. The boundary is
/// included (a corner exactly on the edge is the degenerate 180°
/// junction the fallback exists to avoid):
#[test]
fn the_two_bend_fallback_bends_around_the_midpoint() {
    // a's center y (80) sits on b's top edge (y = 80) — the single
    // bend's corner (120, 80) would land on b's edge → the fallback:
    let a = rect_at(1, 80.0, 80.0, 20.0, 20.0); // x 70..90, y 70..90
    let b = rect_at(2, 120.0, 90.0, 20.0, 20.0); // x 110..130, y 80..100
    assert_eq!(line_mode(&a, &b), LineMode::Bend2);
    assert_eq!(line_mode(&b, &a), LineMode::Bend2); // symmetric trigger
    let line = Line {
        id: 1,
        from: a.id,
        to: b.id,
        color: egui::Color32::from_rgb(214, 214, 214),
    };
    let shape = LineRouter::new(&[a, b], &[line])
        .shape_of(&line)
        .expect("both rectangles exist");
    // both endpoints on the facing (left/right) edges' midpoints …
    assert_eq!(shape.from, egui::pos2(90.0, 80.0));
    assert_eq!(shape.to, egui::pos2(110.0, 90.0));
    // … the two corners on the midpoint between the edges (x = 100):
    assert_eq!(
        shape.bends,
        [Some(egui::pos2(100.0, 80.0)), Some(egui::pos2(100.0, 90.0))]
    );
    // reversed — the endpoints swap, the two corners follow the from/to
    // order:
    let line = Line {
        id: 1,
        from: b.id,
        to: a.id,
        color: egui::Color32::from_rgb(214, 214, 214),
    };
    let shape = LineRouter::new(&[a, b], &[line])
        .shape_of(&line)
        .expect("both rectangles exist");
    assert_eq!(shape.from, egui::pos2(110.0, 90.0));
    assert_eq!(shape.to, egui::pos2(90.0, 80.0));
    assert_eq!(
        shape.bends,
        [Some(egui::pos2(100.0, 90.0)), Some(egui::pos2(100.0, 80.0))]
    );
}

/// Two-bend lines sharing a channel — the same pair of endpoint
/// rectangles, hence the same two facing edges — stagger their bends
/// onto evenly-spaced positions between the edges instead of piling on
/// the midpoint, so their middle segments do not overlap (the user's
/// `squares.svg` repro: a line in each direction between two
/// nearly-aligned rectangles):
#[test]
fn two_bend_lines_sharing_a_channel_stagger_their_bends() {
    // The pair is nearly-aligned in both directions (Bend2): a's center
    // y sits inside b's y span and vice versa — so both lines connect
    // the same two facing (left/right) edges, x = 56 and x = 97:
    let a = rect_at(1, 48.0, 92.0, 16.0, 46.0); // x 40..56, y 69..115
    let b = rect_at(2, 105.0, 71.0, 16.0, 52.0); // x 97..113, y 45..97
    assert_eq!(line_mode(&a, &b), LineMode::Bend2);
    assert_eq!(line_mode(&b, &a), LineMode::Bend2); // both directions
    let l1 = Line {
        id: 1,
        from: a.id,
        to: b.id,
        color: egui::Color32::from_rgb(214, 214, 214),
    };
    let l2 = Line {
        id: 2,
        from: b.id,
        to: a.id,
        color: egui::Color32::from_rgb(214, 214, 214),
    };
    let lines = [l1, l2];
    let squares = [a, b];
    let layout = LineRouter::new(&squares, &lines);
    let s1 = layout.shape_of(&l1).expect("both rectangles exist");
    let s2 = layout.shape_of(&l2).expect("both rectangles exist");
    // Both bends sit on the dominant (x) axis, at the two staggered
    // coordinates — 1/3 and 2/3 of the way between the facing edges
    // (x = 56 and x = 97) — instead of both on the midpoint (x = 76.5):
    let lo = 56.0_f32;
    let hi = 97.0_f32;
    let expected = [lo + (hi - lo) / 3.0, lo + 2.0 * (hi - lo) / 3.0];
    let got = [s1.bends[0].unwrap().x, s2.bends[0].unwrap().x];
    let sorted = [got[0].min(got[1]), got[0].max(got[1])];
    assert!(
        (sorted[0] - expected[0]).abs() < 1e-3,
        "first bend {} !~ {}",
        sorted[0],
        expected[0]
    );
    assert!(
        (sorted[1] - expected[1]).abs() < 1e-3,
        "second bend {} !~ {}",
        sorted[1],
        expected[1]
    );
    // … and the stagger removes the overlap: the two lines come out
    // crossing-free (the old midpoint rule overlapped their verticals):
    assert_eq!(crossing_count(&s1, &s2), 0);
    assert_eq!(layout.total_crossings(&lines), 0);
    // … and the bend stagger picked the well-separated side: the two
    // lines are as far apart as the two slots allow (not the near-miss
    // the key-order assignment would leave) — the objective the descent
    // maximizes:
    let sep = line_distance(&s1, &s2);
    assert!(
        sep > 1.0_f32,
        "lines nearly touch (separation {sep}) — the bends landed on the wrong side"
    );
}

/// The user's `squares.svg` repro — two two-bend lines between the
/// same nearly-aligned pair, both drawn in the **same** direction
/// (1→2). Both bend assignments are crossing-free, so the old
/// crossing-minimizing objective could not tell them apart and kept the
/// key order — which leaves the two lines ~0.2 px apart in the middle
/// (a near-miss). Maximizing the channel separation instead picks the
/// other side, keeping the lines ~5 px apart throughout:
#[test]
fn same_direction_two_bend_lines_do_not_near_miss() {
    // squares.svg: rect 1 (right, lower), rect 2 (left, higher):
    let a = rect_at(1, 96.3, 66.1, 16.05, 16.05);
    let b = rect_at(2, 37.7, 60.9, 16.03, 16.03);
    assert_eq!(line_mode(&a, &b), LineMode::Bend2);
    let l1 = Line {
        id: 1,
        from: a.id,
        to: b.id,
        color: egui::Color32::from_rgb(214, 214, 214),
    };
    let l2 = Line {
        id: 2,
        from: a.id,
        to: b.id,
        color: egui::Color32::from_rgb(214, 214, 214),
    };
    let lines = [l1, l2];
    let squares = [a, b];
    let layout = LineRouter::new(&squares, &lines);
    let s1 = layout.shape_of(&l1).expect("both rectangles exist");
    let s2 = layout.shape_of(&l2).expect("both rectangles exist");
    // crossing-free …
    assert_eq!(crossing_count(&s1, &s2), 0);
    // … and no near-miss: the well-separated assignment keeps the two
    // lines ~5 px apart; the key-order one leaves them ~0.2 px apart.
    // `1.0` sits cleanly between the two, so it pins the good side:
    let sep = line_distance(&s1, &s2);
    assert!(
        sep > 1.0_f32,
        "lines nearly touch (separation {sep}) — the bends landed on the wrong side"
    );
}

/// The fallback is mode-specific — a pair whose single bend's corner
/// stays outside both rectangles keeps the one-bend rule (the `to`
/// rect's other-axis edge):
#[test]
fn the_single_bend_mode_keeps_the_other_axis_to_edge() {
    // a and b offset equally (|dx| == |dy|) — the dominant axis is x
    // (the tie goes to it), and the corner (120, 80) lies outside
    // both rectangles → Bend1, not the fallback:
    let a = rect_at(1, 80.0, 80.0, 20.0, 20.0); // x 70..90, y 70..90
    let b = rect_at(2, 120.0, 120.0, 20.0, 20.0); // x 110..130, y 110..130
    assert_eq!(line_mode(&a, &b), LineMode::Bend1);
    let line = Line {
        id: 1,
        from: a.id,
        to: b.id,
        color: egui::Color32::from_rgb(214, 214, 214),
    };
    let shape = LineRouter::new(&[a, b], &[line])
        .shape_of(&line)
        .expect("both rectangles exist");
    // from on a's right-edge midpoint, to on b's top-edge midpoint —
    // one corner at (120, 80):
    assert_eq!(shape.from, egui::pos2(90.0, 80.0));
    assert_eq!(shape.to, egui::pos2(120.0, 110.0));
    assert_eq!(shape.bends, [Some(egui::pos2(120.0, 80.0)), None]);
}
