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
    LineEndpointLayout::new(&squares, &lines)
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
    let endpoints = LineEndpointLayout::new(&squares, &lines);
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
    let endpoints = LineEndpointLayout::new(&squares, &lines);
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
    let endpoints = LineEndpointLayout::new(&squares, &lines);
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
    let layout = LineEndpointLayout::new(&squares, &lines);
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
    let layout = LineEndpointLayout::new(&squares, &lines);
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
    let layout = LineEndpointLayout::new(&squares, &lines);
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
    let shape = LineEndpointLayout::new(&[a, b], &[line])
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
    let shape = LineEndpointLayout::new(&[a, b], &[line])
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
    let layout = LineEndpointLayout::new(&squares, &lines);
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
    let layout = LineEndpointLayout::new(&squares, &lines);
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
    let shape = LineEndpointLayout::new(&[a, b], &[line])
        .shape_of(&line)
        .expect("both rectangles exist");
    // from on a's right-edge midpoint, to on b's top-edge midpoint —
    // one corner at (120, 80):
    assert_eq!(shape.from, egui::pos2(90.0, 80.0));
    assert_eq!(shape.to, egui::pos2(120.0, 110.0));
    assert_eq!(shape.bends, [Some(egui::pos2(120.0, 80.0)), None]);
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
