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
    ImageView::new()
}

/// The Delete tool's line-removal hit test (`ImageView::hit_line`): the
/// first placed line whose on-screen segment lies within `LINE_HIT_PX`
/// of the point — the only way to remove a line (the Line tool only
/// adds). With the default full-canvas view (`0 0 160 160`) and a
/// 160×160 image rect, SVG units and screen px are 1:1, so the segment
/// from the two rectangles' facing edges — (70, 60) to (90, 60) — is the screen
/// segment of the same coordinates.
#[test]
fn the_line_hit_test_hits_within_tolerance_and_misses_beyond_it() {
    let mut image = image();
    image.doc.squares.push(Rectangle {
        id: 1,
        center: egui::pos2(60.0, 60.0),
        size: egui::vec2(20.0, 20.0),
        route_size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image.doc.squares.push(Rectangle {
        id: 2,
        center: egui::pos2(100.0, 60.0),
        size: egui::vec2(20.0, 20.0),
        route_size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image
        .doc
        .add_line(1, 2, egui::Color32::from_rgb(214, 214, 214)); // line id 1, endpoints (70, 60) and (90, 60)
    let img_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // on the segment (its midpoint) and within tolerance…
    assert_eq!(image.hit_line(egui::pos2(80.0, 60.0), img_rect), Some(1));
    assert_eq!(image.hit_line(egui::pos2(80.0, 62.5), img_rect), Some(1));
    // …but a point beyond `LINE_HIT_PX` (3 px) misses:
    assert_eq!(image.hit_line(egui::pos2(80.0, 63.5), img_rect), None);
}

/// The hit test follows the line's on-screen shape — the axis-aligned
/// polyline, not a straight chord: with the (80, 80) → (120, 120) tie
/// (the facing left/right edges, endpoints (90, 80) and (110, 120)) the
/// line bends on the corridor line of the gap (the column x = 100), so
/// both segments are hit-testable while a point off the polyline misses:
#[test]
fn the_line_hit_test_follows_the_corridor_line_bends() {
    let mut image = image();
    image.doc.squares.push(Rectangle {
        id: 1,
        center: egui::pos2(80.0, 80.0),
        size: egui::vec2(20.0, 20.0),
        route_size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image.doc.squares.push(Rectangle {
        id: 2,
        center: egui::pos2(120.0, 120.0),
        size: egui::vec2(20.0, 20.0),
        route_size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image
        .doc
        .add_line(1, 2, egui::Color32::from_rgb(214, 214, 214)); // line id 1, bends at (100, 80) and (100, 120)
    let img_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // on the first horizontal segment (90, 80)–(100, 80) …
    assert_eq!(image.hit_line(egui::pos2(95.0, 80.0), img_rect), Some(1));
    // …and on the vertical segment (100, 80)–(100, 120) (the center
    // line) …
    assert_eq!(image.hit_line(egui::pos2(100.0, 100.0), img_rect), Some(1));
    // …but (110, 80) — 10 px from the nearest segment, beyond
    // `LINE_HIT_PX` (3 px) — misses:
    assert_eq!(image.hit_line(egui::pos2(110.0, 80.0), img_rect), None);
}

/// The hit test follows the **dashed fallback** shape too — the
/// (80, 80) → (120, 90) nearly-aligned pair, with a rectangle c
/// (95..110 × 85..100) covering the `to` connection's stub crossing
/// (105, 90). The edge-alternative search would rescue the line through
/// a perpendicular edge — d (115..125 × 70..80) and e (115..125 ×
/// 100..110) seal b's top and bottom stubs ((120, 75) and (120, 105))
/// — so every usable edge of b is blocked and no alternative exists:
/// the line falls back to the corridor-line Z through the gap's center
/// column x = 100 — both segments are hit-testable while a point off
/// the polyline misses:
#[test]
fn the_line_hit_test_follows_the_dashed_fallback_shape() {
    let mut image = image();
    image.doc.squares.push(Rectangle {
        id: 1,
        center: egui::pos2(80.0, 80.0),
        size: egui::vec2(20.0, 20.0),
        route_size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image.doc.squares.push(Rectangle {
        id: 2,
        center: egui::pos2(120.0, 90.0),
        size: egui::vec2(20.0, 20.0),
        route_size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    // c covers the `to` stub crossing (105, 90) plus its keep-out:
    image.doc.squares.push(Rectangle {
        id: 3,
        center: egui::pos2(102.5, 92.5),
        size: egui::vec2(15.0, 15.0),
        route_size: egui::vec2(15.0, 15.0),
        color: egui::Color32::from_rgb(94, 225, 145),
    });
    // d and e seal b's perpendicular-edge stubs — the edge-alternative
    // search has no usable edge left, so the fallback stays:
    image.doc.squares.push(Rectangle {
        id: 4,
        center: egui::pos2(120.0, 75.0),
        size: egui::vec2(10.0, 10.0),
        route_size: egui::vec2(10.0, 10.0),
        color: egui::Color32::from_rgb(94, 225, 145),
    });
    image.doc.squares.push(Rectangle {
        id: 5,
        center: egui::pos2(120.0, 105.0),
        size: egui::vec2(10.0, 10.0),
        route_size: egui::vec2(10.0, 10.0),
        color: egui::Color32::from_rgb(94, 225, 145),
    });
    image
        .doc
        .add_line(1, 2, egui::Color32::from_rgb(214, 214, 214)); // line id 1, dashed fallback
    let img_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // The fallback shape is the Z with both bends on the **center
    // line** — the middle of the facing edges' gap (the column x = 100
    // between the edges x = 90 and x = 110): (90, 80)–(100, 80)–
    // (100, 90)–(110, 90). On the first segment …
    assert_eq!(image.hit_line(egui::pos2(95.0, 80.0), img_rect), Some(1));
    // …and on the last segment (100, 90)–(110, 90) …
    assert_eq!(image.hit_line(egui::pos2(105.0, 90.0), img_rect), Some(1));
    // …but (105, 80) — 5 px from the nearest segment, beyond
    // `LINE_HIT_PX` (3 px) — misses:
    assert_eq!(image.hit_line(egui::pos2(105.0, 80.0), img_rect), None);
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
        route_size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image.doc.squares.push(Rectangle {
        id: 2,
        center: egui::pos2(110.0, 110.0),
        size: egui::vec2(20.0, 20.0),
        route_size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    // The state after the Line tool's first click (the pending
    // endpoint) and a hover over the other rectangle (the preview):
    image.interaction.line_pending = Some(1);
    image.interaction.line_preview = Some((1, 2, egui::Color32::from_rgb(214, 214, 214)));
    // …plus a stale Select-tool grab and hover hint from before the
    // tool switch:
    image.interaction.drag_state = Some(DragState::Move {
        id: 1,
        min: egui::pos2(40.0, 40.0),
    });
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
    assert_eq!(
        image.interaction.line_preview,
        Some((1, 2, egui::Color32::from_rgb(214, 214, 214)))
    );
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

/// Run one frame of the **Delete** tool on a headless egui context —
/// the full per-frame tool sequence of `show_texture`
/// (`update_square_drag`/`update_add`/`update_delete`/`update_line`/
/// `update_color`), so the test sees the same method order as the real
/// frame (unlike `color_frame`, which drives only `update_color`).
/// `pos` is the pointer position for the frame, `primary_pressed` the
/// primary-button state. Returns nothing: the caller asserts on the
/// `image` state.
fn delete_frame(
    image: &mut ImageView,
    img_rect: egui::Rect,
    pos: Option<egui::Pos2>,
    primary_pressed: bool,
) {
    let ctx = egui::Context::default();
    let mut input = egui::RawInput::default();
    if let Some(pos) = pos {
        input.events.push(egui::Event::PointerMoved(pos));
    }
    if primary_pressed {
        input.events.push(egui::Event::PointerButton {
            pos: pos.unwrap_or(egui::pos2(-1000.0, -1000.0)),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::default(),
        });
    }
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let mut grab = GrabRelease::default();
            image.update_square_drag(ui, img_rect, Tool::Delete);
            image.update_add(ui, img_rect, Tool::Delete, &mut grab, egui::Color32::WHITE);
            image.update_delete(ui, img_rect, Tool::Delete);
            image.update_line(ui, img_rect, Tool::Delete, egui::Color32::WHITE);
            image.update_color(
                ui,
                img_rect,
                Tool::Delete,
                ColorTool {
                    color: egui::Color32::WHITE,
                    menu: None,
                },
            );
        });
    });
}

/// Regression: with the **Delete** tool active, the line hover hint
/// must survive the full per-frame tool sequence — `update_color` runs
/// after `update_delete` (see `show_texture`), and its early return
/// (the tool is not Color) used to clear the hint that `update_delete`
/// had just set on the very same frame, so the highlight showed only
/// with the Color tool and never with the Delete tool.
#[test]
fn the_delete_line_hint_survives_the_full_per_frame_tool_sequence() {
    let mut image = image();
    two_rects_and_a_line(&mut image);
    let img_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // hover the line (no press) → the hint is set and survives the rest
    // of the frame…
    delete_frame(&mut image, img_rect, Some(egui::pos2(80.0, 60.0)), false);
    assert_eq!(image.interaction.line_hint, Some(1));
    // …and moving the pointer off the line clears it:
    delete_frame(&mut image, img_rect, Some(egui::pos2(10.0, 10.0)), false);
    assert_eq!(image.interaction.line_hint, None);
}

/// The Delete tool's square hover hint is always the **whole** square —
/// even when the pointer is on an edge (where the Select tool would
/// highlight the edge bar): a delete acts on the square as a whole, so
/// the edge bars would advertise a resize the tool cannot do (the hit
/// is normalized with `RectangleHint::whole`).
#[test]
fn the_delete_tool_highlights_the_whole_square_even_on_an_edge() {
    let mut image = image();
    two_rects_and_a_line(&mut image);
    let img_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // hover the left edge band of square 1 (its screen rect is
    // (50, 50, 20, 20); the edge band is 6 px wide):
    delete_frame(&mut image, img_rect, Some(egui::pos2(52.0, 60.0)), false);
    assert_eq!(
        image.interaction.hint,
        Some(RectangleHint {
            id: 1,
            edges: Edges::NONE
        }),
        "the Delete tool highlights the whole square, not the edge"
    );
}

// — Color tool: line recoloring (the new behavior) —
//
// These tests drive the real `update_color` (it reads the pointer
// through `PointerFrame` from a live `Ui`). The vehicle is the same one
// egui's own `__run_test_ui` uses — a `Context::default()` + a
// `CentralPanel` just to obtain a real `Ui` (the tool adds no widget and
// reads only the pointer snapshot, so nothing is rendered). The pointer
// position / primary-button state are injected as egui events; the test
// then asserts on the `image` state (the `update_color` contract).

/// Run one frame of the **Color** tool on a headless egui context.
/// `pos` is the pointer position for the frame, `primary_pressed` the
/// primary-button state, `color_tool` the tool's input (the selected
/// color and — while open — the dropdown's rect). Returns nothing: the
/// caller asserts on the `image` state.
fn color_frame(
    image: &mut ImageView,
    img_rect: egui::Rect,
    pos: Option<egui::Pos2>,
    primary_pressed: bool,
    color_tool: ColorTool,
) {
    let ctx = egui::Context::default();
    let mut input = egui::RawInput::default();
    if let Some(pos) = pos {
        input.events.push(egui::Event::PointerMoved(pos));
    }
    if primary_pressed {
        input.events.push(egui::Event::PointerButton {
            pos: pos.unwrap_or(egui::pos2(-1000.0, -1000.0)),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::default(),
        });
    }
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            image.update_color(ui, img_rect, Tool::Color, color_tool);
        });
    });
}

/// A two-rectangle fixture with one line between them (line id 1, on
/// the on-screen segment (70, 60)–(90, 60) under the default view).
fn two_rects_and_a_line(image: &mut ImageView) {
    image.doc.squares.push(Rectangle {
        id: 1,
        center: egui::pos2(60.0, 60.0),
        size: egui::vec2(20.0, 20.0),
        route_size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image.doc.squares.push(Rectangle {
        id: 2,
        center: egui::pos2(100.0, 60.0),
        size: egui::vec2(20.0, 20.0),
        route_size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image
        .doc
        .add_line(1, 2, egui::Color32::from_rgb(214, 214, 214)); // line id 1
}

/// The Color tool's line recoloring: a left click on a placed line in
/// empty image space (the `hit_line` target) recolors the line to the
/// selected color — the line's only recolor path — and leaves the
/// rectangles alone (a rectangle is hit-tested first, so a line click is
/// always in empty image space).
#[test]
fn the_color_tool_recolors_the_line_under_the_cursor() {
    let mut image = image();
    two_rects_and_a_line(&mut image);
    let img_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    color_frame(
        &mut image,
        img_rect,
        Some(egui::pos2(80.0, 60.0)), // on the on-screen segment (70, 60)–(90, 60)
        true,
        ColorTool {
            color: egui::Color32::from_rgb(80, 200, 220),
            menu: None,
        },
    );
    assert_eq!(
        image.doc.lines[0].color,
        egui::Color32::from_rgb(80, 200, 220),
        "the clicked line takes the selected color"
    );
    // …and a line click never touches a rectangle:
    assert_eq!(
        image.doc.squares[0].color,
        egui::Color32::from_rgb(255, 122, 89)
    );
    assert_eq!(
        image.doc.squares[1].color,
        egui::Color32::from_rgb(255, 122, 89)
    );
}

/// The Color tool's line hover hint: while the pointer is over a placed
/// line (and no rectangle), the `line_hint` highlights it (so the user
/// sees which line a click would recolor) — set on hover, cleared when
/// the pointer moves off the line.
#[test]
fn the_color_tool_highlights_the_line_under_the_cursor_and_clears_it_off_line() {
    let mut image = image();
    two_rects_and_a_line(&mut image);
    let img_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    let color_tool = ColorTool {
        color: egui::Color32::from_rgb(80, 200, 220),
        menu: None,
    };
    // hover the line (no press) → the hint is set…
    color_frame(
        &mut image,
        img_rect,
        Some(egui::pos2(80.0, 60.0)),
        false,
        color_tool,
    );
    assert_eq!(image.interaction.line_hint, Some(1));
    // …and moving the pointer off the line clears it:
    color_frame(
        &mut image,
        img_rect,
        Some(egui::pos2(10.0, 10.0)),
        false,
        color_tool,
    );
    assert_eq!(image.interaction.line_hint, None);
}

/// The Color tool's rectangle hover hint is always the **whole**
/// rectangle — even when the pointer is on an edge (where the Select
/// tool would highlight the edge bar): a recolor acts on the rectangle
/// as a whole, so the edge bars would advertise a resize the tool cannot
/// do (the hit is normalized with `RectangleHint::whole`).
#[test]
fn the_color_tool_highlights_the_whole_rectangle_even_on_an_edge() {
    let mut image = image();
    two_rects_and_a_line(&mut image);
    let img_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    let color_tool = ColorTool {
        color: egui::Color32::from_rgb(80, 200, 220),
        menu: None,
    };
    // hover the left edge band of rectangle 1 (its screen rect is
    // (50, 50, 20, 20); the edge band is 6 px wide):
    color_frame(
        &mut image,
        img_rect,
        Some(egui::pos2(52.0, 60.0)),
        false,
        color_tool,
    );
    assert_eq!(
        image.interaction.hint,
        Some(RectangleHint {
            id: 1,
            edges: Edges::NONE
        }),
        "the Color tool highlights the whole rectangle, not the edge"
    );
    // …and moving to the center keeps the same whole-rect hint (no
    // spurious change, so no spurious re-raster):
    color_frame(
        &mut image,
        img_rect,
        Some(egui::pos2(60.0, 60.0)),
        false,
        color_tool,
    );
    assert_eq!(
        image.interaction.hint,
        Some(RectangleHint {
            id: 1,
            edges: Edges::NONE
        })
    );
}

/// The Color tool's hit-test order: a rectangle is always hit-tested
/// first, so a click on a point that is both inside a rectangle and on a
/// line recolors the rectangle (not the line) and sets the rectangle's
/// hover hint (no line hint).
#[test]
fn the_color_tool_prefers_the_rectangle_over_the_line() {
    let mut image = image();
    two_rects_and_a_line(&mut image);
    // A third rectangle straddles the line (it covers the segment at y 60):
    image.doc.squares.push(Rectangle {
        id: 3,
        center: egui::pos2(80.0, 55.0),
        size: egui::vec2(20.0, 20.0),
        route_size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    let img_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    color_frame(
        &mut image,
        img_rect,
        Some(egui::pos2(80.0, 60.0)), // inside rectangle 3 and on line 1
        true,
        ColorTool {
            color: egui::Color32::from_rgb(80, 200, 220),
            menu: None,
        },
    );
    // the rectangle is recolored (it is hit-tested first)…
    assert_eq!(
        image.doc.squares[2].color,
        egui::Color32::from_rgb(80, 200, 220)
    );
    // …the line keeps its color…
    assert_eq!(
        image.doc.lines[0].color,
        egui::Color32::from_rgb(214, 214, 214)
    );
    // …and the rectangle's hover hint is set (no line hint):
    assert_eq!(image.interaction.hint.map(|h| h.id), Some(3));
    assert_eq!(image.interaction.line_hint, None);
}

/// The Color tool excludes the open dropdown from both hit tests: a
/// pointer (or press) over the open dropdown is not on the canvas, so it
/// recolors nothing and sets no hint.
#[test]
fn the_color_tool_ignores_a_press_over_the_open_dropdown() {
    let mut image = image();
    two_rects_and_a_line(&mut image);
    let img_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // The open dropdown covers the point that would otherwise hit line 1:
    color_frame(
        &mut image,
        img_rect,
        Some(egui::pos2(80.0, 60.0)),
        true,
        ColorTool {
            color: egui::Color32::from_rgb(80, 200, 220),
            menu: Some(egui::Rect::from_min_max(
                egui::pos2(70.0, 50.0),
                egui::pos2(100.0, 75.0),
            )),
        },
    );
    // nothing is recolored and no hint is set:
    assert_eq!(
        image.doc.lines[0].color,
        egui::Color32::from_rgb(214, 214, 214)
    );
    assert_eq!(
        image.doc.squares[0].color,
        egui::Color32::from_rgb(255, 122, 89)
    );
    assert_eq!(image.interaction.hint, None);
    assert_eq!(image.interaction.line_hint, None);
}

/// Regression: a **slow** move drag (less than half a routing-grid step
/// per frame — the norm at the app's zoom levels, where one grid step is
/// more than ten screen px) must still move the square: the drag
/// accumulates its un-snapped position in `DragState::Move::min` and the
/// stored square is the accumulator snapped to the grid, so sub-step
/// movements add up until they cross a grid boundary. Re-deriving the
/// position from the stored (already snapped) square every frame dropped
/// every sub-step delta — slow drags moved nothing at all.
#[test]
fn a_slow_move_drag_accumulates_until_the_square_crosses_a_grid_step() {
    // A panned/zoomed, grid-misaligned view — scale ≈ 4.8 px per SVG
    // unit, so a 6 px-per-frame drag is ≈ 1.25 units: well below the
    // 2.5-unit half-step.
    let mut image = ImageView::new();
    image.doc.view = egui::Rect::from_min_size(egui::pos2(13.7, 27.3), egui::vec2(101.5, 78.25));
    image.doc.squares.push(Rectangle {
        id: 1,
        center: egui::pos2(62.5, 67.5),
        size: egui::vec2(25.0, 25.0),
        route_size: egui::vec2(25.0, 25.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    let img_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(488.0, 370.0));
    let ctx = egui::Context::default();
    let scale = img_rect.width() / image.doc.view.width();
    let press_at = |image: &ImageView| {
        img_rect.min
            + (image.doc.squares[0].rect().min + image.doc.squares[0].rect().size() / 2.0
                - image.doc.view.min)
                * scale
    };
    // Press on the square's center:
    let mut input = egui::RawInput::default();
    let start = press_at(&image);
    input.events.push(egui::Event::PointerMoved(start));
    input.events.push(egui::Event::PointerButton {
        pos: start,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::default(),
    });
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            image.update_square_drag(ui, img_rect, Tool::Select);
        });
    });
    assert_eq!(
        image.interaction.drag_state,
        Some(DragState::Move {
            id: 1,
            min: egui::pos2(50.0, 55.0),
        }),
        "the press grabs the square for a move, accumulating from its min corner"
    );
    // Drag right slowly (6 px per frame ≈ 1.25 SVG units): the square
    // stays put until the accumulated position crosses a grid boundary,
    // then steps — and every stored position stays on the grid.
    let mut moved_at = None;
    for i in 1..=8 {
        let mut input = egui::RawInput::default();
        input.events
            .push(egui::Event::PointerMoved(start + egui::vec2(6.0 * i as f32, 0.0)));
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                image.update_square_drag(ui, img_rect, Tool::Select);
            });
        });
        let min = image.doc.squares[0].rect().min;
        assert!(
            (min.x / 5.0).fract() == 0.0 && (min.y / 5.0).fract() == 0.0,
            "the square stays on the routing grid: min = {min:?}"
        );
        if min.x > 50.0 {
            moved_at = Some(i);
            break;
        }
    }
    let moved_at = moved_at.expect("the slow drag moves the square");
    assert!(
        (2..=5).contains(&moved_at),
        "the square steps once the accumulation crosses the boundary (frame {moved_at})"
    );
    assert_eq!(image.doc.squares[0].rect().min, egui::pos2(55.0, 55.0));
}
