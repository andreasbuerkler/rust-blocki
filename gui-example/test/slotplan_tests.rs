//! Unit tests for the `slotplan` module — the code under test is
//! [src/slotplan.rs](../../src/slotplan.rs).
//!
//! This file is not compiled on its own: it is pulled into the crate
//! as `crate::slotplan::tests` by the `#[path]` declaration at the end
//! of `src/slotplan.rs`, so `use super::*;` below still reaches the
//! module's private items.
//!
//! Phase 1 of the virtual-line routing plan
//! ([doc/PLAN_VIRTUAL_LINE_ROUTING.md](../../doc/PLAN_VIRTUAL_LINE_ROUTING.md)):
//! the rails (the perpendicular-through-the-center clip) and the
//! crossing utilities (the rail parameter, the inclusive segment
//! predicate).

use super::*;
use crate::model::INITIAL_SIDE;

/// A rectangle with its **min corner** at `(x, y)` and the given size —
/// the grid-friendly constructor (the same helper as `router_tests`).
fn sq(id: u32, x: f32, y: f32, w: f32, h: f32) -> Rectangle {
    Rectangle {
        id,
        center: egui::pos2(x + w / 2.0, y + h / 2.0),
        size: egui::vec2(w, h),
        route_size: egui::vec2(w, h),
        color: egui::Color32::from_rgb(255, 122, 89),
    }
}

fn pos(x: f32, y: f32) -> egui::Pos2 {
    egui::pos2(x, y)
}

/// A line between the two rectangles (the same helper as
/// `router_tests`):
fn line(id: u32, from: u32, to: u32) -> Line {
    Line {
        id,
        from,
        to,
        color: egui::Color32::from_rgb(214, 214, 214),
    }
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

// — The rails (plan step 1.1) —

#[test]
fn a_horizontal_center_line_gets_a_vertical_rail_through_the_center() {
    // a (50..75 × 50..75), the other center in the same row: the rail
    // is the vertical segment through a's center, clipped to the
    // rectangle — its ends on the top and bottom edges:
    let a = sq(1, 50.0, 50.0, INITIAL_SIDE, INITIAL_SIDE);
    let other = pos(200.0, 62.5);
    let rail = rail(&a, other).expect("rail");
    assert!(close(rail.point(-1.0).x, 62.5) && close(rail.point(-1.0).y, 50.0));
    assert!(close(rail.point(1.0).x, 62.5) && close(rail.point(1.0).y, 75.0));
    // t = 0 is the center:
    assert!(close(rail.point(0.0).x, 62.5) && close(rail.point(0.0).y, 62.5));
}

#[test]
fn a_vertical_center_line_gets_a_horizontal_rail() {
    let a = sq(1, 50.0, 50.0, INITIAL_SIDE, INITIAL_SIDE);
    let rail = rail(&a, pos(62.5, 200.0)).expect("rail");
    // The perpendicular of "up" is the horizontal axis:
    let (lo, hi) = (rail.point(-1.0), rail.point(1.0));
    let xs = [lo.x, hi.x];
    assert!(xs.iter().any(|x| close(*x, 50.0)) && xs.iter().any(|x| close(*x, 75.0)));
    assert!(close(lo.y, 62.5) && close(hi.y, 62.5));
}

#[test]
fn a_diagonal_center_line_gets_the_perpendicular_rail() {
    // a (50..75 × 50..75), the other center up-right at 45°: the rail
    // is perpendicular to the diagonal — also a 45° line — through the
    // center, clipped to the rectangle. For a square the perpendicular
    // through the center reaches two opposite corners:
    let a = sq(1, 50.0, 50.0, INITIAL_SIDE, INITIAL_SIDE);
    let rail = rail(&a, pos(100.0, 12.5)).expect("rail");
    // The direction (100−62.5, 12.5−62.5) = (37.5, −50) normalized;
    // the perpendicular is (50, 37.5)/|·| — the clip runs to the
    // rectangle boundary in both directions; the midpoint is the
    // center and both ends sit **on** the boundary:
    let (lo, hi) = (rail.point(-1.0), rail.point(1.0));
    assert!(close(rail.point(0.0).x, 62.5) && close(rail.point(0.0).y, 62.5));
    for p in [lo, hi] {
        let inside = p.x >= 50.0 - 1e-3 && p.x <= 75.0 + 1e-3 && p.y >= 50.0 - 1e-3 && p.y <= 75.0 + 1e-3;
        assert!(inside, "the rail end {p:?} lies inside the rectangle");
        // on the boundary:
        let on_edge =
            (p.x - 50.0).abs() < 1e-3 || (p.x - 75.0).abs() < 1e-3 || (p.y - 50.0).abs() < 1e-3 || (p.y - 75.0).abs() < 1e-3;
        assert!(on_edge, "the rail end {p:?} lies on the boundary");
    }
    // perpendicular to the center line:
    let d = egui::vec2(100.0 - 62.5, 12.5 - 62.5);
    let axis = hi - lo;
    assert!(close(d.x * axis.x + d.y * axis.y, 0.0), "the rail is perpendicular");
}

#[test]
fn the_rail_of_an_elongated_rectangle_can_leave_through_another_edge() {
    // The §3.4 case: an elongated rectangle with a steep center line —
    // the perpendicular through the center exits through the top/bottom
    // edges even though the center line exits through a vertical edge:
    let a = sq(1, 50.0, 50.0, 5.0, 50.0); // 5 wide, 50 tall — center (52.5, 75)
    let rail = rail(&a, pos(52.5 + 40.0, 75.0 + 2.0)).expect("rail");
    // The center line is nearly horizontal (exits the right edge);
    // the perpendicular is nearly vertical → the rail ends on the
    // top/bottom edges (y = 50 / y = 100), not the left/right ones:
    let (lo, hi) = (rail.point(-1.0), rail.point(1.0));
    assert!(lo.y.min(hi.y) < 50.0 + 1e-3 && lo.y.max(hi.y) > 100.0 - 1e-3);
    // The dominant axis of the rail is vertical:
    assert!((hi - lo).y.abs() > (hi - lo).x.abs());
}

#[test]
fn a_degenerate_pair_has_no_rail() {
    // The two centers coincide (a self-loop or a missing endpoint —
    // filtered upstream; the rail refuses it):
    let a = sq(1, 50.0, 50.0, INITIAL_SIDE, INITIAL_SIDE);
    assert!(rail(&a, a.center).is_none());
}

#[test]
fn the_rail_uses_the_base_rect_not_the_route_size() {
    // The planning geometry is stable against the router's extension:
    // a rectangle extended by the router (route_size > size) keeps its
    // base-rect rail:
    let mut a = sq(1, 50.0, 50.0, INITIAL_SIDE, INITIAL_SIDE);
    a.route_size = egui::vec2(30.0, 25.0);
    let rail = rail(&a, pos(200.0, 62.5)).expect("rail");
    // The clip follows the base rect (x 50..75): the rail of a
    // horizontal center line is vertical, so the extension (width) does
    // not reach it — its ends stay at y 50/75:
    assert!(close(rail.point(-1.0).y, 50.0) && close(rail.point(1.0).y, 75.0));
    assert!(close(rail.point(0.0).x, 62.5));
}

// — The crossings (plan step 1.2) —

#[test]
fn a_transversal_segment_crosses_the_rail_at_its_parameter() {
    // A vertical rail at x = 1 (t from −1 at y = −1 to 1 at y = 1);
    // the segment (0, 0) → (2, 0) crosses at (1, 0) — t = 0:
    let rail = Rail {
        center: pos(1.0, 0.0),
        dir: egui::vec2(0.0, 1.0),
        half: 1.0,
    };
    let t = rail_crossing(pos(0.0, 0.0), pos(2.0, 0.0), &rail).expect("crossing");
    assert!(close(t, 0.0));
    // Off-center — the parameter tracks the crossing point:
    let t = rail_crossing(pos(0.0, 0.5), pos(2.0, 0.5), &rail).expect("crossing");
    assert!(close(t, 0.5));
    // Beyond the rail's end — no crossing:
    assert!(rail_crossing(pos(0.0, 1.5), pos(2.0, 1.5), &rail).is_none());
}

#[test]
fn a_parallel_or_collinear_segment_has_no_crossing() {
    let rail = Rail {
        center: pos(1.0, 0.0),
        dir: egui::vec2(0.0, 1.0),
        half: 1.0,
    };
    // A vertical segment beside the vertical rail never crosses:
    assert!(rail_crossing(pos(0.5, 0.0), pos(0.5, 2.0), &rail).is_none());
    // Collinear with the rail's line, overlapping:
    assert!(rail_crossing(pos(1.0, -2.0), pos(1.0, 2.0), &rail).is_none());
}

#[test]
fn a_crossing_beyond_the_segment_does_not_count() {
    // The rail's line is crossed by the segment's **extension**, not
    // the segment itself:
    let rail = Rail {
        center: pos(1.0, 0.0),
        dir: egui::vec2(0.0, 1.0),
        half: 1.0,
    };
    assert!(rail_crossing(pos(0.0, 0.0), pos(0.5, 0.0), &rail).is_none());
    // And a segment that stops short of the rail:
    assert!(rail_crossing(pos(2.0, 0.0), pos(3.0, 0.0), &rail).is_none());
}

#[test]
fn touching_a_rail_end_counts_as_a_crossing() {
    let rail = Rail {
        center: pos(1.0, 0.0),
        dir: egui::vec2(0.0, 1.0),
        half: 1.0,
    };
    // The segment ends exactly on the rail's t = 1 end (1, 1):
    let t = rail_crossing(pos(0.0, 1.0), pos(1.0, 1.0), &rail).expect("touching counts");
    assert!(close(t, 1.0));
}

#[test]
fn segments_touch_covers_crossings_and_touches() {
    // Proper crossing:
    assert!(segments_touch(pos(0.0, 0.0), pos(2.0, 2.0), pos(0.0, 2.0), pos(2.0, 0.0)));
    // Disjoint, parallel:
    assert!(!segments_touch(pos(0.0, 0.0), pos(2.0, 0.0), pos(0.0, 1.0), pos(2.0, 1.0)));
    // Endpoint touch (inclusive — a touch is a conflict too):
    assert!(segments_touch(pos(0.0, 0.0), pos(1.0, 0.0), pos(1.0, 0.0), pos(1.0, 1.0)));
    // T-touch (an endpoint on the other segment's interior):
    assert!(segments_touch(pos(0.0, 0.0), pos(2.0, 0.0), pos(1.0, 0.0), pos(1.0, 1.0)));
    // Collinear overlap:
    assert!(segments_touch(pos(0.0, 0.0), pos(2.0, 0.0), pos(1.0, 0.0), pos(3.0, 0.0)));
    // Collinear, apart:
    assert!(!segments_touch(pos(0.0, 0.0), pos(1.0, 0.0), pos(2.0, 0.0), pos(3.0, 0.0)));
    // The segments' spans miss each other (the lines would cross at
    // (1, 1), beyond the second segment's span):
    assert!(!segments_touch(pos(0.0, 0.0), pos(1.0, 1.0), pos(2.0, 0.0), pos(3.0, -1.0)));
}

// — The clamp pass (plan step 2.1) —

/// `true` when no two temporary lines of the active (clamped) lines
/// touch.
fn no_temporary_lines_touch(lines: &[Line], active: &[bool], slots: &[[Slot; 2]]) -> bool {
    let segs: Vec<(egui::Pos2, egui::Pos2)> = lines
        .iter()
        .enumerate()
        .filter(|(li, _)| active[*li])
        .map(|(li, _)| (slots[li][0].point(), slots[li][1].point()))
        .collect();
    for a in 0..segs.len() {
        for b in (a + 1)..segs.len() {
            if segments_touch(segs[a].0, segs[a].1, segs[b].0, segs[b].1) {
                return false;
            }
        }
    }
    true
}

#[test]
fn a_single_line_slots_sit_at_the_center() {
    // The fan of a lone endpoint is t = 0: the temporary line is the
    // center line — the derivation then reproduces today's result:
    let squares = [sq(1, 50.0, 50.0, INITIAL_SIDE, INITIAL_SIDE), sq(2, 100.0, 50.0, INITIAL_SIDE, INITIAL_SIDE)];
    let lines = [line(1, 1, 2)];
    let active = vec![true];
    let slots = clamp_slots(&squares, &lines, &active).expect("the plan");
    assert!(close(slots[0][0].t, 0.0) && close(slots[0][1].t, 0.0));
    assert!(close(slots[0][0].point().x, 62.5) && close(slots[0][0].point().y, 62.5));
    assert!(close(slots[0][1].point().x, 112.5) && close(slots[0][1].point().y, 62.5));
}

#[test]
fn a_pair_bundle_clamps_to_a_non_touching_plan() {
    // The two lines between one pair fan to ±0.5 at both ends — the
    // X the fan alone would produce — and the clamp resolves it: the
    // final temporary lines must not touch:
    let squares = [sq(1, 0.0, 0.0, INITIAL_SIDE, INITIAL_SIDE), sq(2, 100.0, 0.0, INITIAL_SIDE, INITIAL_SIDE)];
    let lines = [line(1, 1, 2), line(2, 1, 2)];
    let active = vec![true, true];
    let slots = clamp_slots(&squares, &lines, &active).expect("the plan");
    assert!(no_temporary_lines_touch(&lines, &active, &slots));
    // The four slot points are pairwise distinct:
    let pts = [slots[0][0].point(), slots[0][1].point(), slots[1][0].point(), slots[1][1].point()];
    for a in 0..4 {
        for b in (a + 1)..4 {
            assert!(
                (pts[a].x - pts[b].x).abs() > 1e-3 || (pts[a].y - pts[b].y).abs() > 1e-3,
                "the slots {a} and {b} coincide"
            );
        }
    }
}

#[test]
fn the_squares_svg_row_clamps_to_a_non_touching_plan() {
    // The motivating fixture (the checked-in squares.svg): the three
    // equal rects on one row with the three bidirectional pairs — the
    // fan alone crosses (the 1→2 lines against the 2→3 lines that run
    // through rect 1's band structure); the clamp must resolve every
    // touch:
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
    let active = vec![true; 6];
    let slots = clamp_slots(&squares, &lines, &active).expect("the plan resolves");
    assert!(no_temporary_lines_touch(&lines, &active, &slots));
}

#[test]
fn the_clamp_is_deterministic_and_order_independent() {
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
    let active = vec![true; 6];
    let a = clamp_slots(&squares, &lines, &active).expect("the plan");
    // Same input again — identical:
    let b = clamp_slots(&squares, &lines, &active).expect("the plan");
    for li in 0..lines.len() {
        for side in 0..2 {
            assert!(close(a[li][side].t, b[li][side].t), "line {} side {}", li, side);
        }
    }
    // The lines permuted (the ids follow their lines) — the same
    // geometry per line id:
    let mut perm = lines.clone();
    perm.swap(0, 3);
    let mut active_perm = active.clone();
    active_perm.swap(0, 3);
    let c = clamp_slots(&squares, &perm, &active_perm).expect("the plan");
    for side in 0..2 {
        assert!(close(a[0][side].t, c[3][side].t), "side {}", side);
        assert!(close(a[3][side].t, c[0][side].t), "side {}", side);
    }
    // Compare by line **id** (the ids travel with the lines — the
    // permuted array's indices differ):
    for (idx, l) in lines.iter().enumerate() {
        let mut other = None;
        for (pi, pl) in perm.iter().enumerate() {
            if pl.id == l.id {
                other = Some(pi);
            }
        }
        let other = other.expect("the permuted plan has the line");
        for side in 0..2 {
            assert!(
                close(a[idx][side].t, c[other][side].t),
                "line {} side {} differs under the permutation",
                l.id,
                side
            );
        }
    }
}

// — The derivation (plan step 2.2) —

#[test]
fn a_single_line_derives_the_exit_edges_and_the_middle_positions() {
    // The single-line invariant: the slot sits at t = 0, the temporary
    // line is the center line — the derivation reproduces the
    // topology's exit-edge assignment exactly:
    let squares = [sq(1, 50.0, 50.0, INITIAL_SIDE, INITIAL_SIDE), sq(2, 100.0, 50.0, INITIAL_SIDE, INITIAL_SIDE)];
    let lines = [line(1, 1, 2)];
    let active = vec![true];
    let slots = clamp_slots(&squares, &lines, &active).expect("the plan");
    let d = derive(&squares, &lines, &slots, &active).expect("the derivation");
    // 1 → 2 in the same row: the right edge of 1, the left edge of 2:
    assert_eq!(d.assign[0], Some([1, 0]));
    // The crossing coordinate: the centers' row (the middle of both
    // edges):
    assert!(close(d.pos[0][0].expect("pos"), 62.5) && close(d.pos[0][1].expect("pos"), 62.5));
    // The topology agrees (the exit edge of the center line):
    assert_eq!(topology::exit_edge(&squares[0], squares[1].center), 1);
    assert_eq!(topology::exit_edge(&squares[1], squares[0].center), 0);
}

#[test]
fn the_derivation_places_the_squares_svg_row() {
    // The motivating fixture: every active line derives an assignment
    // and a position; the middle rectangle's lines leave through the
    // edges their temporary lines actually cross:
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
    let active = vec![true; 6];
    let slots = clamp_slots(&squares, &lines, &active).expect("the plan");
    let d = derive(&squares, &lines, &slots, &active).expect("the derivation");
    for li in 0..6 {
        let [ef, et] = d.assign[li].expect("the assignment");
        assert!(ef < 4 && et < 4, "line {} edges {} {}", li, ef, et);
        assert!(d.pos[li][0].is_some() && d.pos[li][1].is_some(), "line {} positions", li);
        // The crossing coordinates sit inside the base edges:
        let r = squares[squares.iter().position(|s| s.id == lines[li].from).unwrap()];
        let rect = r.base_rect();
        let y = d.pos[li][0].expect("pos");
        let inside = match ef {
            0 | 1 => y >= rect.min.y - 1e-3 && y <= rect.max.y + 1e-3,
            _ => y >= rect.min.x - 1e-3 && y <= rect.max.x + 1e-3,
        };
        assert!(inside, "line {} crossing {y} outside its edge", li);
    }
    // The row's facing structure survives: 1↔2 connects rect 1's left
    // to rect 2's right, 1↔3 rect 1's right to rect 3's left:
    assert_eq!(d.assign[0], Some([0, 1]), "line 1: 1→2 left/right");
    assert_eq!(d.assign[3], Some([0, 1]), "line 4: 1→2 left/right");
    assert_eq!(d.assign[5], Some([1, 0]), "line 6: 1→3 right/left");
}

#[test]
fn the_derivation_skips_the_inactive_lines() {
    // A topologically dashed line (inactive) keeps None — the router
    // places it with the topology's exit edges and the projection
    // order:
    let squares = [sq(1, 50.0, 50.0, INITIAL_SIDE, INITIAL_SIDE), sq(2, 100.0, 50.0, INITIAL_SIDE, INITIAL_SIDE)];
    let lines = [line(1, 1, 2), line(2, 1, 2)];
    let active = vec![true, false];
    let slots = clamp_slots(&squares, &lines, &active).expect("the plan");
    let d = derive(&squares, &lines, &slots, &active).expect("the derivation");
    assert!(d.assign[0].is_some());
    assert!(d.assign[1].is_none() && d.pos[1] == [None, None]);
}

// — The reported elongated layout (the false coincident-fan
// fixture) —

/// The checked-in squares.svg layout at the time of the dashed-3→2
/// report: rect 1 (−25..0 × 90..115), rect 2 (−10..80 × 20..45) —
/// the elongated one — and rect 3 (95..120 × 45..70), with the 1↔2
/// and 1↔3 pairs plus the 2↔3 pair:
fn elongated_fixture() -> (Vec<Rectangle>, Vec<Line>, Vec<bool>) {
    let squares = vec![
        sq(1, -25.0, 90.0, 25.0, 25.0),
        sq(2, -10.0, 20.0, 90.0, 25.0),
        sq(3, 95.0, 45.0, 25.0, 25.0),
    ];
    let lines = vec![
        line(1, 1, 2),
        line(2, 2, 1),
        line(3, 1, 3),
        line(4, 3, 1),
        line(5, 2, 3),
        line(6, 3, 2),
    ];
    (squares, lines, vec![true; 6])
}

#[test]
fn the_elongated_squares_svg_clamps_to_a_non_touching_plan() {
    // The dashed-3→2 report: the old group-level coincident test
    // mapped rect 1's pair's fan band through the linearized slot map
    // — with the center line's crossing far from the rail's center
    // relative to the span, the whole band left the stable window, the
    // group pinned to the rectangle's center (a pivot every rail
    // passes through), and the sweep deadlocked. The clamp must now
    // resolve every touch:
    let (squares, lines, active) = elongated_fixture();
    let slots = clamp_slots(&squares, &lines, &active).expect("the plan resolves");
    assert!(no_temporary_lines_touch(&lines, &active, &slots));
}

#[test]
fn the_elongated_squares_svg_derive_is_order_independent() {
    // The derivation assigns every active line, and the whole plan
    // stays a pure function of the geometry and the ids — permuting
    // the lines array moves every result with the line id:
    let (squares, lines, active) = elongated_fixture();
    let slots = clamp_slots(&squares, &lines, &active).expect("the plan");
    let d = derive(&squares, &lines, &slots, &active).expect("the derivation");
    for li in 0..lines.len() {
        let [ef, et] = d.assign[li].expect("the assignment");
        assert!(ef < 4 && et < 4, "line {} edges {} {}", lines[li].id, ef, et);
        assert!(d.pos[li][0].is_some() && d.pos[li][1].is_some(), "line {} positions", lines[li].id);
    }
    // The permutation (the ids travel with the lines):
    let mut perm = lines.clone();
    perm.swap(0, 1);
    perm.swap(2, 5);
    let mut active_perm = active.clone();
    active_perm.swap(0, 1);
    active_perm.swap(2, 5);
    let slots_perm = clamp_slots(&squares, &perm, &active_perm).expect("the plan");
    let d_perm = derive(&squares, &perm, &slots_perm, &active_perm).expect("the derivation");
    for (idx, l) in lines.iter().enumerate() {
        let other = perm.iter().position(|pl| pl.id == l.id).expect("the permuted plan has the line");
        assert_eq!(d.assign[idx], d_perm.assign[other], "line {} assignment", l.id);
        for side in 0..2 {
            assert!(
                close(d.pos[idx][side].expect("pos"), d_perm.pos[other][side].expect("pos")),
                "line {} pos {}",
                l.id,
                side
            );
            assert!(
                close(slots[idx][side].t, slots_perm[other][side].t),
                "line {} slot {}",
                l.id,
                side
            );
        }
    }
}


// — The corner nudge (the last placement rule) —

/// The corner-nudge fixture's first line: A (50..75 × 50..75) and
/// B (100..125 × 25..50) — B up and to the right, so A's rail toward
/// B runs through the corner (75, 50)'s neighbourhood. The slot at
/// `t = -1/7` puts the temporary line's boundary crossing **exactly
/// at the corner** (75, 50): the segment (61.607, 60.714) →
/// (106.25, 25) passes through it. The nudge candidates are the two
/// edges meeting there: right (1) and top (2).
fn corner_fixture() -> (Vec<Rectangle>, Vec<Line>) {
    let squares = vec![
        sq(1, 50.0, 50.0, 25.0, 25.0),
        sq(2, 100.0, 25.0, 25.0, 25.0),
    ];
    let lines = vec![line(1, 1, 2)];
    (squares, lines)
}

/// The corner fixture's line-1 slots: the cornered end at `t0` on A's
/// rail and the partner end at `s1` on B's rail (the constructor's
/// documented positions).
fn corner_slots(squares: &[Rectangle], t0: f32, s1: f32) -> Vec<[Slot; 2]> {
    let ra = rail(&squares[0], squares[1].center).expect("the rail");
    let rb = rail(&squares[1], squares[0].center).expect("the rail");
    vec![[Slot { rail: ra, t: t0 }, Slot { rail: rb, t: s1 }]]
}

#[test]
fn the_corner_nudge_picks_the_edge_with_fewer_connection_points() {
    // The corner crossing (75, 50) is ambiguous — both the right and
    // the top edge contain it. A second line's connection point sits
    // **strictly inside the top edge**, so the top edge carries two
    // connection points against the right edge's one: the nudge moves
    // the cornered end **minimally** so its crossing falls strictly
    // inside the right edge (the +side ladder step lands there — the
    // crossing slides down the corner onto the edge). The target is
    // the lighter edge whichever way the corner's float tie falls:
    // e_now right → 1 ≤ 2 keeps it; e_now top → 2 > 1 flips to right.
    let (mut squares, mut lines) = corner_fixture();
    // The extra line: C directly above A, its temporary line leaving A
    // through the top edge at (65.99, 50) — strictly inside:
    squares.push(sq(3, 50.0, 0.0, 25.0, 25.0));
    lines.push(line(3, 1, 3));
    let mut slots = corner_slots(&squares, -1.0 / 7.0, 1.0);
    // The third line's slot on A: t = 0.4 on the rail toward C:
    let rc = rail(&squares[0], squares[2].center).expect("the rail");
    let rcc = rail(&squares[2], squares[0].center).expect("the rail");
    slots.push([
        Slot { rail: rc, t: 0.4 },
        Slot { rail: rcc, t: 0.0 },
    ]);
    // The precondition: line 1's side-0 crossing sits exactly at the
    // corner (75, 50) — a corner crossing, candidates {1, 2}:
    let (e0, c0) = exit_through(&squares[0], slots[0][0].point(), slots[0][1].point()).expect("exit");
    let cand = corner_edges(&squares[0], e0, c0).expect("the corner");
    let mut cs = [cand.0, cand.1];
    cs.sort();
    assert_eq!(cs, [1, 2], "the corner candidates");
    // The other line's crossing is strictly inside the top edge:
    let (e3, c3) = exit_through(&squares[0], slots[1][0].point(), slots[1][1].point()).expect("exit");
    assert_eq!(e3, 2);
    assert!(corner_edges(&squares[0], e3, c3).is_none());
    // The nudge:
    let id_order = [0, 1];
    nudge_corners(&squares, &lines, &mut slots, &id_order);
    let (e, c) = exit_through(&squares[0], slots[0][0].point(), slots[0][1].point()).expect("exit");
    assert_eq!(e, 1, "the fewer-connection-points edge");
    assert!(corner_edges(&squares[0], e, c).is_none(), "strictly inside");
    // Minimal: the first ladder step (1e-4, +side) lands it:
    assert!((slots[0][0].t - (-1.0 / 7.0)).abs() < 1e-2, "the minimal move");
    // The other line stands (its crossing was never a corner):
    assert!(close(slots[1][0].t, 0.4));
}

#[test]
fn the_corner_nudge_tie_keeps_the_exit_tie_rule_edge() {
    // The single cornered line: its corner crossing counts under both
    // candidate edges (1 against 1 — a tie), so the nudge keeps the
    // edge the exit tie rule picks (the vertical-edge convention):
    let (squares, lines) = corner_fixture();
    let t0 = -1.0 / 7.0;
    let mut slots = corner_slots(&squares, t0, 1.0);
    let (e_now, c_now) = exit_through(&squares[0], slots[0][0].point(), slots[0][1].point()).expect("exit");
    assert!(corner_edges(&squares[0], e_now, c_now).is_some(), "the corner precondition");
    nudge_corners(&squares, &lines, &mut slots, &[0]);
    let (e, c) = exit_through(&squares[0], slots[0][0].point(), slots[0][1].point()).expect("exit");
    assert_eq!(e, e_now, "the tie keeps the exit tie rule's edge");
    assert!(corner_edges(&squares[0], e, c).is_none(), "strictly inside");
}

#[test]
fn the_corner_nudge_rolls_the_line_back_when_the_target_is_unreachable() {
    // The all-or-nothing rollback: the cornered end sits at the rail
    // **end** (t = 1, the corner (75, 75) itself — B down and to the
    // right on the diagonal), and another line's connection point sits
    // strictly inside the **right** edge, so the corner's fewer-
    // connection-points edge is the **bottom** — which no slot on the
    // rail can reach (the partner sits above; the temporary line never
    // crosses the bottom edge). The nudge fails and the line's corners
    // stand (the exit tie rule resolves them):
    let squares = vec![
        sq(1, 50.0, 50.0, 25.0, 25.0),
        sq(2, 80.0, 20.0, 25.0, 25.0),
        sq(3, 87.5, 0.0, 25.0, 25.0),
    ];
    let lines = vec![line(1, 1, 2), line(3, 1, 3)];
    // Line 1: the cornered end at the rail end (75, 75), the partner
    // end at B's rail centre; line 3: strictly inside the right edge:
    let mut slots = corner_slots(&squares, 1.0, 0.0);
    let rc = rail(&squares[0], squares[2].center).expect("the rail");
    let rcc = rail(&squares[2], squares[0].center).expect("the rail");
    slots.push([Slot { rail: rc, t: 0.4 }, Slot { rail: rcc, t: 0.0 }]);
    // The preconditions: line 1's side-0 crossing is the corner
    // (75, 75) — candidates {1, 3} — and line 3's crossing is
    // strictly inside the right edge:
    let (e0, c0) = exit_through(&squares[0], slots[0][0].point(), slots[0][1].point()).expect("exit");
    let mut cs = [0; 2];
    if let Some((a, b)) = corner_edges(&squares[0], e0, c0) {
        cs = [a, b];
        cs.sort();
    }
    assert_eq!(cs, [1, 3], "the corner candidates");
    let (e3, c3) = exit_through(&squares[0], slots[1][0].point(), slots[1][1].point()).expect("exit");
    assert_eq!(e3, 1);
    assert!(corner_edges(&squares[0], e3, c3).is_none());
    // The rollback: both t's stand:
    let before = [slots[0][0].t, slots[0][1].t];
    nudge_corners(&squares, &lines, &mut slots, &[0, 1]);
    assert!(close(slots[0][0].t, before[0]) && close(slots[0][1].t, before[1]), "the rollback");
    let (e, c) = exit_through(&squares[0], slots[0][0].point(), slots[0][1].point()).expect("exit");
    assert!(corner_edges(&squares[0], e, c).is_some(), "the corner stands");
}

#[test]
fn the_edge_drift_restore_puts_every_end_back_on_its_intended_edge() {
    // The **edge-drift restore** regression (the elongated squares.svg
    // deadlock): the sweep's free slide can carry an endpoint's
    // crossing past a corner onto a neighbouring edge — or (the
    // reported layout) move a whole line's stub pair onto a neighbouring
    // facing pair the rectangle extension pinches to one grid step,
    // where the sealed pocket has no route at all. The restore pulls
    // every drifted end back to the edge the **center line** leaves
    // through (the fan's pass-0 window edge, measured against the
    // partner centers): after the clamp, every active line end crosses
    // its rectangle through exactly that edge:
    let (squares, lines, active) = elongated_fixture();
    let slots = clamp_slots(&squares, &lines, &active).expect("the plan");
    let idx_of = |id: u32| squares.iter().position(|s| s.id == id).expect("the rectangle");
    for li in 0..lines.len() {
        if !active[li] {
            continue;
        }
        for side in 0..2 {
            let (rid, vid) = if side == 0 {
                (lines[li].from, lines[li].to)
            } else {
                (lines[li].to, lines[li].from)
            };
            let (ri, vi) = (idx_of(rid), idx_of(vid));
            let e_want = crate::topology::exit_edge(&squares[ri], squares[vi].center);
            let (e_now, _) =
                exit_through(&squares[ri], slots[li][side].point(), slots[li][1 - side].point())
                    .expect("the crossing");
            assert_eq!(e_now, e_want, "line {} side {}", lines[li].id, side);
        }
    }
}
