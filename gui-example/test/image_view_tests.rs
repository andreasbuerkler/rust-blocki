//! Unit tests for the `image_view` module — the code under test is
//! [src/image_view.rs](../../src/image_view.rs).
//!
//! This file is not compiled on its own: it is pulled into the
//! crate as `crate::image_view::tests` by the `#[path]` declaration at
//! the end of `src/image_view.rs`, so `use super::*;` below still
//! reaches the module's private items.
//!
//! These tests pin the **pre-rolled placement side** contract:
//! `next_square_side` is the exact side the next Add click will place —
//! the placement preview shows it and `Document::add_square_at`
//! consumes it, then
//! rolls a fresh one (the same idiom as `next_square_color`, which the
//! preview also shows). `App::new` seeds the RNG from the system time,
//! so the tests use `ImageView::from_seed` with a constant.
//!
//! They also pin the `primary_really_held` gate — the Add tool's
//! "is the primary button really held" decision that hides the
//! placement ghost. A real hold must hide the ghost (the commit frame);
//! a *phantom* hold — egui's down state stuck `true` after the WM ate
//! the terminating release of a native move/resize we started — must
//! *not* hide it (the "preview ghost stays dead after a window
//! move/resize" bug), and the phantom must end when the down state
//! recovers or a fresh press lands over the image.
//!
//! And the `image_rect` layout: margins and the 10 px floor.

use super::*;
use crate::model::Edges;

fn image() -> ImageView {
    ImageView::from_seed(0x9E37_79B9_7F4A_7C15_u64)
}

#[test]
fn the_initial_placement_side_is_inside_the_range() {
    // the first Add click's side is already rolled (so the preview can
    // show it before the first click) and lies in the placement range:
    let image = image();
    assert!(SQ_SIDE_MIN <= image.doc.next_square_side && image.doc.next_square_side <= SQ_SIDE_MAX);
}

#[test]
fn add_square_at_places_the_pre_rolled_side_and_rolls_the_next() {
    let mut image = image();
    // the placed square is exactly the size the preview showed:
    let side1 = image.doc.next_square_side;
    image.doc.add_square_at(egui::pos2(50.0, 50.0));
    assert_eq!(image.doc.squares.len(), 1);
    assert_eq!(image.doc.squares[0].size, egui::vec2(side1, side1));
    // and a fresh in-range side is already rolled for the next
    // placement (and thus for the next preview):
    assert!(SQ_SIDE_MIN <= image.doc.next_square_side && image.doc.next_square_side <= SQ_SIDE_MAX);
    let side2 = image.doc.next_square_side;
    image.doc.add_square_at(egui::pos2(60.0, 60.0));
    assert_eq!(image.doc.squares.len(), 2);
    assert_eq!(image.doc.squares[1].size, egui::vec2(side2, side2));
    assert!(SQ_SIDE_MIN <= image.doc.next_square_side && image.doc.next_square_side <= SQ_SIDE_MAX);
}

#[test]
fn apply_load_after_a_partial_load_keeps_ids_unique() {
    // A saved file with a malformed rectangle entry in the middle (the
    // parser skips it): after `apply_load`, the next Add must not
    // collide with an existing id. (The old index-based reassignment
    // gave the kept squares ids [1, 3] while `apply_load` set
    // `next_id = 3`, so the new square would have shared id 3 with the
    // second one — Delete would have removed both.)
    let svg = r##"<svg><metadata>{
        "viewBox": [0, 0, 160, 160],
        "rectangles": [
            {"id": 5, "x": 70,  "y": 70,  "width": 20, "height": 20, "fill": "#ff7a59"},
            {"id": 6, "x": 30,  "y": 30,  "width": 0,  "height": 20, "fill": "#5ee191"},
            {"id": 8, "x": 110, "y": 110, "width": 20, "height": 20, "fill": "#7db9ff"}
        ]
    }</metadata></svg>"##;
    let (squares, lines, view) = crate::file_io::parse_saved_svg(svg).unwrap();
    let mut image = image();
    image.apply_load(squares, lines, view);
    // the two kept squares are ids 1..2, so the next id is 3:
    assert_eq!(image.doc.squares.iter().map(|s| s.id).collect::<Vec<_>>(), vec![1, 2]);
    assert_eq!(image.doc.next_id, 3);
    // and the next placement really gets a fresh id:
    image.doc.add_square_at(egui::pos2(20.0, 20.0));
    let ids: Vec<u32> = image.doc.squares.iter().map(|s| s.id).collect();
    assert_eq!(ids, vec![1, 2, 3]);
    assert_eq!(
        ids.len(),
        ids.iter().collect::<std::collections::HashSet<_>>().len(),
        "ids must stay unique"
    );
}

#[test]
fn real_hold_hides_the_ghost() {
    // A plain hold (no lost release) is real → held:
    assert_eq!(primary_really_held(true, false, false), (true, false));
    // The commit frame of an Add click (press over the image, no lost
    // release): held — the ghost stays hidden while the click commits:
    assert_eq!(primary_really_held(true, true, false), (true, false));
    // No hold at all → not held:
    assert_eq!(primary_really_held(false, false, false), (false, false));
}

#[test]
fn a_phantom_hold_does_not_hide_the_ghost() {
    // After the native move/resize we started, the WM has eaten the
    // terminating release: the down state is stuck `true`, but there is
    // no new press (or a press elsewhere — the initiating press itself,
    // a button, empty space). That must *not* count as a hold — the
    // ghost must not stay dead until the next real click — and the
    // phantom flag is kept (it ends only on recovery or an image
    // press):
    assert_eq!(primary_really_held(true, false, true), (false, true));
}

#[test]
fn a_fresh_press_over_the_image_clears_the_phantom_and_holds() {
    // A press over the image cannot have initiated the native op
    // (`window_action_at` never fires over the image) — so the down
    // state is real again: the hold is honored (the click commits) and
    // the phantom flag is cleared:
    assert_eq!(primary_really_held(true, true, true), (true, false));
    // And once cleared, ordinary holds are real again:
    assert_eq!(primary_really_held(true, false, false), (true, false));
}

#[test]
fn a_recovered_down_state_clears_the_phantom() {
    // When the missing release finally lands (the down state recovers),
    // the phantom ends and the flag is cleared:
    assert_eq!(primary_really_held(false, false, true), (false, false));
}

#[test]
fn image_rect_fits_the_window_with_margins() {
    // The default 508×464 window → the 488×370 rect at (10,86):
    assert_eq!(
        image_rect(508.0_f32, 464.0_f32),
        egui::Rect::from_min_max(egui::pos2(10.0, 86.0), egui::pos2(498.0, 456.0))
    );
    // The image follows the window's shape (rectangular, not square) —
    // width and height are limited independently:
    let r = image_rect(760.0_f32, 396.0_f32);
    assert_eq!(r.size(), egui::vec2(740.0, 302.0));
    let r = image_rect(360.0_f32, 796.0_f32);
    assert_eq!(r.size(), egui::vec2(340.0, 702.0));
    // Margins: 10 px left/right, 86 px top (two button rows), 8 px bottom:
    let r = image_rect(500.0_f32, 800.0_f32);
    assert_eq!(r.left_top(), egui::pos2(10.0, 86.0));
    assert_eq!(r.right_bottom(), egui::pos2(490.0, 792.0));
    // Each dimension is floored at 10 px:
    let r = image_rect(20.0_f32, 20.0_f32);
    assert!(r.width() >= 10.0_f32 && r.height() >= 10.0_f32);
}

/// A document with the three rectangles the line tests need (ids 1–3;
/// the centers only matter in that they exist — `add_line` and friends
/// work on ids alone).
fn doc_with_three_rects() -> Document {
    let mut doc = Document::new(42);
    for id in 1..=3 {
        doc.squares.push(Rectangle {
            id,
            center: egui::pos2(80.0, 80.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(255, 122, 89),
        });
    }
    doc
}

#[test]
fn add_line_connects_a_new_pair_and_dedupes_the_unordered_one() {
    let mut doc = doc_with_three_rects();
    // a new pair connects and gets the next line id:
    assert!(doc.add_line(1, 2));
    assert_eq!(doc.lines.len(), 1);
    assert_eq!(doc.lines[0], Line { id: 1, from: 1, to: 2 });
    // the same pair in either direction is a no-op…
    assert!(!doc.add_line(2, 1));
    assert!(!doc.add_line(1, 2));
    assert_eq!(doc.lines.len(), 1);
    // …a self-loop is a no-op…
    assert!(!doc.add_line(1, 1));
    assert_eq!(doc.lines.len(), 1);
    // …and another pair gets the next id:
    assert!(doc.add_line(2, 3));
    assert_eq!(doc.lines.len(), 2);
    assert_eq!(doc.lines[1], Line { id: 2, from: 2, to: 3 });
}

#[test]
fn remove_line_and_remove_lines_for_rect() {
    let mut doc = doc_with_three_rects();
    assert!(doc.add_line(1, 2)); // id 1
    assert!(doc.add_line(1, 3)); // id 2
    assert!(doc.add_line(2, 3)); // id 3
    assert_eq!(doc.lines.len(), 3);
    // removing a line by id…
    assert!(doc.remove_line(1));
    assert_eq!(doc.lines.len(), 2);
    assert!(doc.lines.iter().all(|l| l.id != 1));
    // …removes it exactly once:
    assert!(!doc.remove_line(1));
    assert!(!doc.remove_line(99));
    // removing a rectangle drops exactly the lines attached to it:
    doc.remove_lines_for_rect(2); // drops (1, 2) and (2, 3)
    assert_eq!(doc.lines, vec![Line { id: 2, from: 1, to: 3 }]);
    // a rectangle without (remaining) lines leaves the others alone:
    doc.remove_lines_for_rect(1);
    assert!(doc.lines.is_empty());
}

/// The Delete tool's line-removal hit test (`ImageView::hit_line`): the
/// first placed line whose on-screen segment lies within `LINE_HIT_PX`
/// of the point — the only way to remove a line (the Line tool only
/// adds). With the default full-canvas view (`0 0 160 160`) and a
/// 160×160 image rect, SVG units and screen px are 1:1, so the segment
/// from (60, 60) to (100, 60) is the screen segment of the same
/// coordinates.
#[test]
fn the_line_hit_test_hits_within_tolerance_and_misses_beyond_it() {
    let mut image = image();
    image.doc.squares.push(Rectangle {
        id: 1,
        center: egui::pos2(60.0, 60.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image.doc.squares.push(Rectangle {
        id: 2,
        center: egui::pos2(100.0, 60.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image.doc.add_line(1, 2); // line id 1, endpoints (60, 60) and (100, 60)
    let img_rect =
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // on the segment (its midpoint) and within tolerance…
    assert_eq!(image.hit_line(egui::pos2(80.0, 60.0), img_rect), Some(1));
    assert_eq!(image.hit_line(egui::pos2(80.0, 62.5), img_rect), Some(1));
    // …but a point beyond `LINE_HIT_PX` (3 px) misses:
    assert_eq!(image.hit_line(egui::pos2(80.0, 63.5), img_rect), None);
}

#[test]
fn square_center_maps_the_rectangle_id_to_its_center() {
    let mut doc = Document::new(42);
    assert_eq!(doc.square_center(1), None);
    doc.squares.push(Rectangle {
        id: 1,
        center: egui::pos2(80.0, 80.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    assert_eq!(doc.square_center(1), Some(egui::pos2(80.0, 80.0)));
    assert_eq!(doc.square_center(2), None);
}

#[test]
fn the_non_select_cleanup_keeps_the_line_tool_aids() {
    // Regression: this cleanup — the `update_square_drag` early return,
    // which runs every frame while *any* non-Select tool is active, the
    // Line tool included — used to clear the Line tool's pending
    // endpoint and preview along with the Select-tool state. That wiped
    // the pending endpoint on the frame after the first click, so the
    // second click was always treated as a first click and the line
    // never committed ("select the Line tool, click two rectangles,
    // nothing happens").
    let mut image = image();
    image.doc.squares.push(Rectangle {
        id: 1,
        center: egui::pos2(50.0, 50.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image.doc.squares.push(Rectangle {
        id: 2,
        center: egui::pos2(110.0, 110.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    // The state after the Line tool's first click (the pending
    // endpoint) and a hover over the other rectangle (the preview):
    image.interaction.line_pending = Some(1);
    image.interaction.line_preview = Some((1, 2));
    // …plus a stale Select-tool grab and hover hint from before the
    // tool switch:
    image.interaction.drag_state = Some(DragState::Move { id: 1 });
    image.interaction.hint = Some(RectangleHint {
        id: 1,
        edges: Edges::default(),
    });
    // The per-frame non-Select cleanup (what `update_square_drag` runs
    // while the Line tool is active):
    image.clear_non_select_state();
    // The Select-tool state is dropped…
    assert_eq!(image.interaction.drag_state, None);
    assert_eq!(image.interaction.hint, None);
    // …and the Line tool's aids survive — the pending endpoint is still
    // there for the second click to commit against:
    assert_eq!(image.interaction.line_pending, Some(1));
    assert_eq!(image.interaction.line_preview, Some((1, 2)));
}

/// Regression: the `update_square_drag` early return (this cleanup)
/// runs every frame while *any* non-Select tool is active — the Delete
/// tool included. Clearing the Delete tool's line hover hint here would
/// wipe it on the very frame `update_delete` sets it (and re-mark the
/// content dirty every frame while a line is hovered): `update_delete`
/// owns the hint (its own early return clears it when the tool
/// switches away).
#[test]
fn the_non_select_cleanup_keeps_the_delete_line_hint() {
    let mut image = image();
    image.interaction.line_hint = Some(1);
    image.render.content_dirty = false;
    // The per-frame non-Select cleanup (what `update_square_drag` runs
    // while the Delete tool is active):
    image.clear_non_select_state();
    // …keeps the Delete tool's line hover hint (and marks no spurious
    // dirty):
    assert_eq!(image.interaction.line_hint, Some(1));
    assert!(!image.render.content_dirty);
}

/// The Delete tool's line hover hint (`line_hint`) clears when the
/// Delete tool switches away — the early return of `update_delete` is
/// the single source of truth (like the Add tool's ghost and the Line
/// tool's aids), so a stale highlight never survives the tool switch;
/// and the clear of an already-cleared hint is a no-op (no spurious
/// `content_dirty` — the per-frame double-clear bug the Line-tool-aid
/// invariant guards against).
#[test]
fn the_delete_line_hint_clears_when_the_tool_switches_away() {
    let mut image = image();
    image.interaction.line_hint = Some(1);
    // The Delete tool's own early return (what `update_delete` runs
    // while another tool is active):
    image.clear_line_hint();
    assert_eq!(image.interaction.line_hint, None);
    assert!(image.render.content_dirty);
    // clearing an already-cleared hint is a no-op:
    image.render.content_dirty = false;
    image.clear_line_hint();
    assert!(!image.render.content_dirty);
}
