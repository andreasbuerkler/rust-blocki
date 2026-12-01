//! Unit tests for the `image_view::tools` submodule — the code under
//! test is [src/image_view/tools.rs](../../src/image_view/tools.rs).
//!
//! This file is not compiled on its own: it is pulled into the
//! crate as `crate::image_view::tools::tests` by the `#[path]`
//! declaration at the end of `src/image_view/tools.rs`, so
//! `use super::*;` below still reaches the submodule's private items.
//!
//! (The `image_view` module's tests — the `apply_load` id contract and
//! the `image_rect` layout — live in
//! [image_view_tests.rs](image_view_tests.rs), next to the module they
//! test.)
//!
//! These tests pin the Delete tool's line-removal hit test
//! (`hit_line`) and the per-frame cleanup invariants of the non-Select
//! tools (the Line tool's aids and the Delete tool's line hint must
//! survive `clear_non_select_state`, which runs every frame while they
//! are active; the Delete tool's line hint clears when the tool
//! switches away).

use super::*;
use crate::model::Edges;

fn image() -> ImageView {
    ImageView::from_seed(0x9E37_79B9_7F4A_7C15_u64)
}

/// The Delete tool's line-removal hit test (`ImageView::hit_line`): the
/// first placed line whose on-screen segment lies within `LINE_HIT_PX`
/// of the point — the only way to remove a line (the Line tool only
/// adds). With the default full-canvas view (`0 0 160 160`) and a
/// 160×160 image rect, SVG units and screen px are 1:1, so the segment
/// from the facing-edge midpoints (70, 60) to (90, 60) is the screen
/// segment of the same coordinates.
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
    image.doc.add_line(1, 2); // line id 1, endpoints (70, 60) and (90, 60)
    let img_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // on the segment (its midpoint) and within tolerance…
    assert_eq!(image.hit_line(egui::pos2(80.0, 60.0), img_rect), Some(1));
    assert_eq!(image.hit_line(egui::pos2(80.0, 62.5), img_rect), Some(1));
    // …but a point beyond `LINE_HIT_PX` (3 px) misses:
    assert_eq!(image.hit_line(egui::pos2(80.0, 63.5), img_rect), None);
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
