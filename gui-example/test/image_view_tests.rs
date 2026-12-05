//! Unit tests for the `image_view` module — the code under test is
//! [src/image_view/mod.rs](../../src/image_view/mod.rs).
//!
//! This file is not compiled on its own: it is pulled into the
//! crate as `crate::image_view::tests` by the `#[path]` declaration at
//! the end of `src/image_view/mod.rs`, so `use super::*;` below still
//! reaches the module's private items.
//!
//! (The document's tests — the pre-rolled placement side and the line
//! bookkeeping — live in [document_tests.rs](document_tests.rs), next
//! to the `document` module they test. The `image_view::tools`
//! submodule's tests — the Delete tool's line hit test and the
//! non-Select cleanup invariants — live in
//! [tools_tests.rs](tools_tests.rs). The `primary_really_held` gate
//! tests — the Add tool's "is the primary button really held" decision
//! that hides the placement ghost — live in
//! [input_tests.rs](input_tests.rs) with the gate in the `input`
//! module.)
//!
//! These tests pin the `apply_load` id contract — after a load that
//! skipped a malformed entry, the next Add must not collide with an
//! existing id — and the `image_rect` layout (margins and the 10 px
//! floor).

use super::*;

fn image() -> ImageView {
    ImageView::from_seed(0x9E37_79B9_7F4A_7C15_u64)
}

#[test]
fn apply_load_after_a_partial_load_keeps_ids_unique() {
    // A saved file (strict schema) with a malformed rectangle entry in
    // the middle (non-positive width — the parser still skips it
    // defensively): after `apply_load`, the next Add must not collide
    // with an existing id. (The old index-based reassignment gave the
    // kept squares ids [1, 3] while `apply_load` set `next_id = 3`, so
    // the new square would have shared id 3 with the second one —
    // Delete would have removed both.)
    let svg = r##"<svg><metadata>{
        "format": "squares-svg",
        "version": "0.2.10",
        "generator": "gui-example",
        "viewBox": [0, 0, 160, 160],
        "canvas": {"width": 160, "height": 160},
        "rectangles": [
            {"id": 5, "shape": "rect", "x": 70,  "y": 70,  "width": 20, "height": 20, "rx": 0, "fill": "#ff7a59", "stroke": "#e06b4e", "stroke-width": 1},
            {"id": 6, "shape": "rect", "x": 30,  "y": 30,  "width": 0,  "height": 20, "rx": 0, "fill": "#5ee191", "stroke": "#4bc57d", "stroke-width": 1},
            {"id": 8, "shape": "rect", "x": 110, "y": 110, "width": 20, "height": 20, "rx": 0, "fill": "#7db9ff", "stroke": "#6ba9ea", "stroke-width": 1}
        ],
        "lines": []
    }</metadata></svg>"##;
    let (squares, lines, view) = crate::file_io::parse_saved_svg(svg).unwrap();
    let mut image = image();
    image.apply_load(squares, lines, view);
    // the two kept squares are ids 1..2, so the next id is 3:
    assert_eq!(
        image.doc.squares.iter().map(|s| s.id).collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert_eq!(image.doc.add.next_id, 3);
    // and the next placement really gets a fresh id:
    image.doc.add_square_at(
        egui::pos2(20.0, 20.0),
        egui::Color32::from_rgb(255, 214, 90),
    );
    let ids: Vec<u32> = image.doc.squares.iter().map(|s| s.id).collect();
    assert_eq!(ids, vec![1, 2, 3]);
    assert_eq!(
        ids.len(),
        ids.iter().collect::<std::collections::HashSet<_>>().len(),
        "ids must stay unique"
    );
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
