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
//! (`hit_line`), the per-frame cleanup invariants of the non-Select
//! tools (the Line tool's aids and the Delete tool's line hint must
//! survive `clear_non_select_state`, which runs every frame while they
//! are active; the Delete tool's line hint clears when the tool
//! switches away), the marquee (rubber band) group selection: the
//! empty-space start rule, the follow/release behavior, the plain-click
//! clear, the tool-switch and `apply_load` hygiene, and the delete
//! selection hygiene, and the group actions of the three marquee tools:
//! the group move (rigid, bounding-box-clamped; a press on an
//! unselected square making it the selection), the group delete and
//! the group recolor — the single-target behaviors unchanged — and the
//! clipboard / paste mode: `copy_selection` (the Ctrl-C group copy),
//! `paste_arm` (the Ctrl-V copy-first decision), the ghost following
//! the cursor, the commit click (fresh ids, remapped lines, the pasted
//! group becoming the selection, the tool-action suppression), the
//! off-image press staying armed, the Escape cancel and the
//! `apply_load` hygiene (paste mode cancelled, clipboard kept).

use super::*;
use crate::image_view::tests::image;
use crate::model::Edges;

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
    two_rects_and_a_line(&mut image); // line id 1, endpoints (70, 60) and (90, 60)
    let img_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // The routes come from the ImageView's cache (the same accessor the
    // production hit test uses):
    let routed = image.routed_lines();
    // on the segment (its midpoint) and within tolerance…
    assert_eq!(image.hit_line(egui::pos2(80.0, 60.0), img_rect, &routed), Some(1));
    assert_eq!(image.hit_line(egui::pos2(80.0, 62.5), img_rect, &routed), Some(1));
    // …but a point beyond `LINE_HIT_PX` (3 px) misses:
    assert_eq!(image.hit_line(egui::pos2(80.0, 63.5), img_rect, &routed), None);
}

// ---------------------------------------------------------------------------
// The hover readout (the text right of the Delete button — `buttons::
// hover_label`): the pure `hover_readout_at` the per-frame
// `update_hover_readout` runs
// ---------------------------------------------------------------------------

/// The readout fixture's scene: the `two_rects_and_a_line` rects (1: x
/// 50..70, y 50..70; 2: x 90..110, y 50..70) under the default
/// full-canvas view (SVG units and screen px 1:1), one line (id 1)
/// whose routed polyline crosses rect 1 and runs through the empty band
/// to rect 2 — the segment (55, 60)–(95, 60).
fn readout_fixture() -> (Vec<Rectangle>, Vec<Line>, Vec<RoutedLine>, egui::Rect) {
    let squares = vec![
        Rectangle {
            id: 1,
            center: egui::pos2(60.0, 60.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(255, 122, 89),
        },
        Rectangle {
            id: 2,
            center: egui::pos2(100.0, 60.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(255, 122, 89),
        },
    ];
    let lines = vec![Line {
        id: 1,
        from: 1,
        to: 2,
        color: egui::Color32::from_rgb(214, 214, 214),
    }];
    let routed = vec![RoutedLine {
        id: 1,
        path: Some(vec![egui::pos2(55.0, 60.0), egui::pos2(95.0, 60.0)]),
    }];
    let img_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    (squares, lines, routed, img_rect)
}

#[test]
fn the_hover_readout_reads_the_square_then_the_line_under_the_cursor() {
    let (squares, lines, routed, img_rect) = readout_fixture();
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    let rect = |id: u32| HoverElement {
        kind: HoverKind::Rect,
        id,
    };
    let line = |id: u32| HoverElement {
        kind: HoverKind::Line,
        id,
    };
    // over rect 1 — which the line also crosses — the square wins (the
    // hover hints' precedence), with the cursor's SVG position:
    assert_eq!(
        hover_readout_at(view, &squares, &lines, &routed, Some(egui::pos2(60.0, 60.0)), img_rect, None),
        Some(HoverInfo {
            element: Some(rect(1)),
            pos: egui::pos2(60.0, 60.0),
        })
    );
    // over rect 2 (off the line):
    assert_eq!(
        hover_readout_at(view, &squares, &lines, &routed, Some(egui::pos2(100.0, 60.0)), img_rect, None),
        Some(HoverInfo {
            element: Some(rect(2)),
            pos: egui::pos2(100.0, 60.0),
        })
    );
    // in the empty band, on the line:
    assert_eq!(
        hover_readout_at(view, &squares, &lines, &routed, Some(egui::pos2(80.0, 60.0)), img_rect, None),
        Some(HoverInfo {
            element: Some(line(1)),
            pos: egui::pos2(80.0, 60.0),
        })
    );
    // empty space, beyond `LINE_HIT_PX` of every line: still a readout
    // — the bare coordinates, no element (the label then shows just
    // "x=… y=…"):
    assert_eq!(
        hover_readout_at(view, &squares, &lines, &routed, Some(egui::pos2(80.0, 70.0)), img_rect, None),
        Some(HoverInfo {
            element: None,
            pos: egui::pos2(80.0, 70.0),
        })
    );
}

#[test]
fn the_hover_readout_gates_on_the_image_and_menu_and_maps_the_view() {
    let (squares, lines, routed, img_rect) = readout_fixture();
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // no pointer position at all:
    assert_eq!(
        hover_readout_at(view, &squares, &lines, &routed, None, img_rect, None),
        None
    );
    // off the image rect:
    assert_eq!(
        hover_readout_at(view, &squares, &lines, &routed, Some(egui::pos2(200.0, 60.0)), img_rect, None),
        None
    );
    // over the open Color dropdown (the swatch claims win there — the
    // same exclusion the tools' hit tests make): the line point reads
    // nothing …
    let menu = egui::Rect::from_min_max(egui::pos2(70.0, 55.0), egui::pos2(100.0, 65.0));
    assert_eq!(
        hover_readout_at(view, &squares, &lines, &routed, Some(egui::pos2(80.0, 60.0)), img_rect, Some(menu)),
        None
    );
    // … while a point outside the menu still reads (the square):
    assert_eq!(
        hover_readout_at(view, &squares, &lines, &routed, Some(egui::pos2(60.0, 60.0)), img_rect, Some(menu)),
        Some(HoverInfo {
            element: Some(HoverElement {
                kind: HoverKind::Rect,
                id: 1,
            }),
            pos: egui::pos2(60.0, 60.0),
        })
    );
    // The coordinates are the cursor's **SVG** position, not screen px:
    // a zoomed-in view (20, 20)–(100, 100) at the 160×160 image maps
    // screen (80, 80) to SVG (60, 60) — inside rect 1's on-screen rect
    // (60..100) — and screen (120, 80) to SVG (80, 60) — the empty
    // band, on the line.
    let zoom = egui::Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(80.0, 80.0));
    assert_eq!(
        hover_readout_at(zoom, &squares, &lines, &routed, Some(egui::pos2(80.0, 80.0)), img_rect, None),
        Some(HoverInfo {
            element: Some(HoverElement {
                kind: HoverKind::Rect,
                id: 1,
            }),
            pos: egui::pos2(60.0, 60.0),
        })
    );
    assert_eq!(
        hover_readout_at(zoom, &squares, &lines, &routed, Some(egui::pos2(120.0, 80.0)), img_rect, None),
        Some(HoverInfo {
            element: Some(HoverElement {
                kind: HoverKind::Line,
                id: 1,
            }),
            pos: egui::pos2(80.0, 60.0),
        })
    );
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
    image.interaction.line_preview = Some((1, 2, egui::Color32::from_rgb(214, 214, 214)));
    // …plus a stale Select-tool grab and hover hint from before the
    // tool switch:
    image.interaction.drag_state = Some(DragState::Move { ids: vec![1] });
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

/// One frame's [`egui::RawInput`] for the headless test vehicles
/// ([`delete_frame`] / [`color_frame`] / [`tool_frame_on`]): the pointer
/// move to `pos` (when given), then the primary-button event `button`
/// (`Some(true)`: press, `Some(false)`: release, `None`: none) at `pos`
/// — or far off-screen when no position was given.
fn frame_input(pos: Option<egui::Pos2>, button: Option<bool>) -> egui::RawInput {
    let mut input = egui::RawInput::default();
    if let Some(pos) = pos {
        input.events.push(egui::Event::PointerMoved(pos));
    }
    if let Some(pressed) = button {
        input.events.push(egui::Event::PointerButton {
            pos: pos.unwrap_or(egui::pos2(-1000.0, -1000.0)),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        });
    }
    input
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
    let _ = ctx.run(frame_input(pos, primary_pressed.then_some(true)), |ctx| {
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
    let _ = ctx.run(frame_input(pos, primary_pressed.then_some(true)), |ctx| {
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
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image.doc.squares.push(Rectangle {
        id: 2,
        center: egui::pos2(100.0, 60.0),
        size: egui::vec2(20.0, 20.0),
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

// — Marquee (rubber band) group selection: the interaction —
//
// These tests drive the full per-frame tool sequence of `show_texture`
// (including `update_marquee`, in its production position — before the
// five tool updates) through a headless `egui::Context`, the same
// vehicle as `delete_frame` / `color_frame`. Each frame runs on a fresh
// `Context`, so a held drag is carried by the `image` state alone (the
// marquee persists in `image.interaction` and follows the pointer from
// the per-frame `PointerFrame` — it never needs a sustained egui
// `primary_down`): a press frame starts the band, a move frame updates
// it, a release frame resolves it.

/// Run one frame of the **full** per-frame tool sequence of
/// `show_texture` — `update_marquee` first (its production position),
/// then `update_square_drag` / `update_add` / `update_delete` /
/// `update_line` / `update_color` — on a headless egui context. `pos` is
/// the pointer position for the frame, `button` the primary-button event
/// (`Some(true)`: press, `Some(false)`: release, `None`: none). Returns
/// nothing: the caller asserts on the `image` state.
///
/// The context is **fresh per frame** (the idiom of the press/release
/// tests, which read the position only): a drag needing a non-zero
/// `PointerFrame::delta` runs on one context across its frames — see
/// [`tool_frame_on`].
fn tool_frame(
    image: &mut ImageView,
    img_rect: egui::Rect,
    tool: Tool,
    pos: Option<egui::Pos2>,
    button: Option<bool>,
) {
    let ctx = egui::Context::default();
    tool_frame_on(
        &ctx,
        image,
        img_rect,
        tool,
        pos,
        button,
        ColorTool {
            color: egui::Color32::WHITE,
            menu: None,
        },
    );
}

/// One frame of the full tool sequence on an **existing** headless
/// context — the vehicle of [`tool_frame`], split out so a test can run
/// several frames on one context. That matters for the drags: egui
/// computes `PointerState::delta()` as the pointer position's change
/// since the *previous frame within the same context*, so the fresh
/// context per frame of [`tool_frame`] always reports a zero delta and
/// no drag could ever move — the group-move tests drive the delta
/// through consecutive frames on one context (the held grab itself is
/// carried by the `image` state, like the marquee). `color_tool`
/// threads the Color tool's input (the selected color and the open
/// dropdown's rect) through the frame like the production sequence
/// does.
fn tool_frame_on(
    ctx: &egui::Context,
    image: &mut ImageView,
    img_rect: egui::Rect,
    tool: Tool,
    pos: Option<egui::Pos2>,
    button: Option<bool>,
    color_tool: ColorTool,
) {
    let _ = ctx.run(frame_input(pos, button), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let mut grab = GrabRelease::default();
            // The production paste-mode suppression (see
            // `show_texture`): while paste mode is armed, the paste
            // interaction owns the frame instead of the marquee and the
            // five tool updates.
            if image.interaction.pasting {
                image.update_paste(ui, img_rect);
            } else {
                image.update_marquee(ui, img_rect, tool, color_tool.menu);
                image.update_square_drag(ui, img_rect, tool);
                image.update_add(ui, img_rect, tool, &mut grab, color_tool.color);
                image.update_delete(ui, img_rect, tool);
                image.update_line(ui, img_rect, tool, color_tool.color);
                image.update_color(ui, img_rect, tool, color_tool);
            }
        });
    });
}

/// The marquee selection (Select tool): a press on empty space starts
/// the band, the move updates it, and the release selects **only** the
/// rectangles and lines lying fully inside it — a mixed scene: rect 1
/// and rect 4 fully inside (selected), rect 2 straddling the band's
/// edge and rect 3 outside (not), and line 2 (reaching the outside
/// rect 3) not selected. The whole selection is then cross-checked
/// against the pure [`select_in_rect`] on the same geometry (the
/// selection math is unit-tested in `model_tests`; this test pins the
/// **wiring**: the screen→SVG conversion of the band and the
/// `line_points` resolution through the route cache).
#[test]
fn the_marquee_selects_the_fully_inside_rects_and_lines() {
    let mut image = image();
    // The default full-canvas view (0 0 160 160) and a 160×160 image
    // rect make SVG units and screen px 1:1: the band (20, 20)–(100,
    // 100) is the same rect in both spaces.
    // rect 1 (30, 30)–(50, 50): fully inside the band.
    image.doc.squares.push(Rectangle {
        id: 1,
        center: egui::pos2(40.0, 40.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    // rect 2 (90, 30)–(110, 50): straddles the band's right edge (100).
    image.doc.squares.push(Rectangle {
        id: 2,
        center: egui::pos2(100.0, 40.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    // rect 3 (130, 130)–(150, 150): outside the band.
    image.doc.squares.push(Rectangle {
        id: 3,
        center: egui::pos2(140.0, 140.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    // rect 4 (30, 60)–(50, 80): fully inside, carries line 1.
    image.doc.squares.push(Rectangle {
        id: 4,
        center: egui::pos2(40.0, 70.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    // line 1 (rect 1 ↔ rect 4): connects two inside rects — its route
    // (or the fallback segment) stays inside the band.
    image.doc.add_line(1, 4, egui::Color32::from_rgb(214, 214, 214));
    // line 2 (rect 1 ↔ rect 3): reaches rect 3, which is outside the
    // band — no geometry of it (routed or fallback) can lie fully
    // inside.
    image.doc.add_line(1, 3, egui::Color32::from_rgb(214, 214, 214));
    let img_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));

    // The press on empty space (20, 20) starts the band…
    tool_frame(
        &mut image,
        img_rect,
        Tool::Select,
        Some(egui::pos2(20.0, 20.0)),
        Some(true),
    );
    assert_eq!(
        image.interaction.marquee,
        Some(MarqueeDrag {
            start: egui::pos2(20.0, 20.0),
            current: egui::pos2(20.0, 20.0),
        }),
        "the press on empty space starts the marquee"
    );
    assert!(
        image.render.content_dirty,
        "the band's first frame marks the content dirty"
    );
    // …the move updates it (a fresh Context per frame: the drag is
    // carried by the image state, not by egui's pointer state)…
    tool_frame(
        &mut image,
        img_rect,
        Tool::Select,
        Some(egui::pos2(100.0, 100.0)),
        None,
    );
    assert_eq!(
        image.interaction.marquee,
        Some(MarqueeDrag {
            start: egui::pos2(20.0, 20.0),
            current: egui::pos2(100.0, 100.0),
        }),
        "the band follows the pointer"
    );
    // …and the release resolves it.
    tool_frame(
        &mut image,
        img_rect,
        Tool::Select,
        Some(egui::pos2(100.0, 100.0)),
        Some(false),
    );
    assert_eq!(image.interaction.marquee, None, "the release clears the band");
    // The whole selection equals what the pure `select_in_rect` yields
    // on the same geometry (the band in SVG units, the routed-cache
    // line points) — the wiring cross-check (computed before the
    // selection is borrowed below: `routed_lines` takes `&mut self`):
    let routed = image.routed_lines();
    let expected = select_in_rect(
        egui::Rect::from_min_max(egui::pos2(20.0, 20.0), egui::pos2(100.0, 100.0)),
        &image.doc.squares,
        &image.doc.lines,
        |id| image.line_svg_points(id, &routed),
    );
    let selection = &image.interaction.selection;
    assert!(selection.has_rect(1) && selection.has_rect(4));
    assert!(!selection.has_rect(2), "the straddling rect is not selected");
    assert!(!selection.has_rect(3), "the outside rect is not selected");
    assert!(
        !selection.has_line(2),
        "the line leaving the band is not selected"
    );
    assert_eq!(*selection, expected);
    assert!(!selection.is_empty(), "the scene selects something");
}

/// A press on a square (Select tool) does **not** start the marquee —
/// the square owns the press (the grab); the marquee only starts on
/// empty image space.
#[test]
fn a_press_on_a_square_does_not_start_the_marquee() {
    let mut image = image();
    image.doc.squares.push(Rectangle {
        id: 1,
        center: egui::pos2(40.0, 40.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    let img_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // The press lands on square 1's center (its screen rect is
    // (30, 30)–(50, 50) at the 1:1 view):
    tool_frame(
        &mut image,
        img_rect,
        Tool::Select,
        Some(egui::pos2(40.0, 40.0)),
        Some(true),
    );
    assert_eq!(image.interaction.marquee, None);
    // (The square owns the press — the Select tool grabbed it.)
    assert!(image.interaction.drag_state.is_some());
}

/// The Delete tool's empty-space rule: a press on a **placed line** does
/// not start the marquee (the line owns the press — it is removed), a
/// press on empty space does. This also pins the production order:
/// `update_marquee` runs **before** `update_delete`, so the line is
/// still there for the empty-space test — run after, the removed line's
/// spot would read as empty and start a band on the deleting press.
#[test]
fn the_delete_tool_starts_the_marquee_only_on_empty_space() {
    let img_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // A press on the placed line (its on-screen segment is
    // (70, 60)–(90, 60)): no marquee, and the line is removed…
    {
        let mut image = image();
        two_rects_and_a_line(&mut image);
        tool_frame(
            &mut image,
            img_rect,
            Tool::Delete,
            Some(egui::pos2(80.0, 60.0)),
            Some(true),
        );
        assert_eq!(image.interaction.marquee, None);
        assert!(image.doc.lines.is_empty(), "the line was deleted");
    }
    // …while a press on empty space starts the band:
    let mut image = image();
    two_rects_and_a_line(&mut image);
    tool_frame(
        &mut image,
        img_rect,
        Tool::Delete,
        Some(egui::pos2(20.0, 20.0)),
        Some(true),
    );
    assert!(image.interaction.marquee.is_some());
}

/// A press-release that stayed within the click threshold (4 px on both
/// axes) on empty space is a **plain click**: it clears a non-empty
/// selection instead of selecting whatever a tiny band covers.
#[test]
fn a_tiny_press_release_on_empty_space_clears_the_selection() {
    let mut image = image();
    image.interaction.selection = Selection {
        rects: vec![1],
        lines: vec![],
    };
    let img_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // The press starts the band…
    tool_frame(
        &mut image,
        img_rect,
        Tool::Select,
        Some(egui::pos2(20.0, 20.0)),
        Some(true),
    );
    // …a tiny move stays within the threshold (2 px, 1 px)…
    tool_frame(
        &mut image,
        img_rect,
        Tool::Select,
        Some(egui::pos2(22.0, 21.0)),
        None,
    );
    assert_eq!(
        image.interaction.marquee,
        Some(MarqueeDrag {
            start: egui::pos2(20.0, 20.0),
            current: egui::pos2(22.0, 21.0),
        })
    );
    // …and the release is a plain click: the selection clears, the band
    // is gone.
    tool_frame(
        &mut image,
        img_rect,
        Tool::Select,
        Some(egui::pos2(22.0, 21.0)),
        Some(false),
    );
    assert!(image.interaction.selection.is_empty());
    assert_eq!(image.interaction.marquee, None);
}

/// The marquee is only ever **active** for the three marquee tools: a
/// switch to Add (mid-drag or any frame while Add is active) clears the
/// band — but the **selection persists** across the tool switch.
#[test]
fn switching_to_add_clears_the_marquee_but_keeps_the_selection() {
    let mut image = image();
    image.interaction.marquee = Some(MarqueeDrag {
        start: egui::pos2(20.0, 20.0),
        current: egui::pos2(60.0, 60.0),
    });
    image.interaction.selection = Selection {
        rects: vec![1],
        lines: vec![],
    };
    image.render.content_dirty = false;
    // A frame with the Add tool active (no pointer events):
    let img_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    tool_frame(&mut image, img_rect, Tool::Add, None, None);
    assert_eq!(image.interaction.marquee, None, "the band is cleared");
    assert_eq!(
        image.interaction.selection.rects,
        vec![1],
        "the selection persists across the tool switch"
    );
    assert!(image.render.content_dirty);
}

/// `apply_load` clears the group selection (and the in-flight marquee) —
/// the loaded file re-numbers the ids, so a stale selection would point
/// at the wrong shapes.
#[test]
fn apply_load_clears_the_selection() {
    let mut image = image();
    image.interaction.selection = Selection {
        rects: vec![1],
        lines: vec![2],
    };
    image.interaction.marquee = Some(MarqueeDrag {
        start: egui::pos2(20.0, 20.0),
        current: egui::pos2(60.0, 60.0),
    });
    image.apply_load(
        vec![],
        vec![],
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
    );
    assert!(image.interaction.selection.is_empty());
    assert_eq!(image.interaction.marquee, None);
}

/// The delete selection hygiene: removing a selected square drops its id
/// **and the ids of the lines attached to it** from the selection (the
/// delete already marks the content dirty — the highlights ride the same
/// re-raster); the press on the square does not start a marquee.
#[test]
fn deleting_a_selected_square_drops_it_and_its_lines_from_the_selection() {
    let mut image = image();
    two_rects_and_a_line(&mut image); // square 1 (60, 60), square 2, line 1 between them
    image.interaction.selection = Selection {
        rects: vec![1],
        lines: vec![1],
    };
    let img_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // The Delete press on square 1's center:
    tool_frame(
        &mut image,
        img_rect,
        Tool::Delete,
        Some(egui::pos2(60.0, 60.0)),
        Some(true),
    );
    assert!(image.doc.squares.iter().all(|s| s.id != 1));
    assert!(image.doc.lines.is_empty(), "the attached line went with it");
    assert_eq!(image.interaction.marquee, None);
    assert!(
        image.interaction.selection.is_empty(),
        "the removed square and its line left the selection"
    );
}

/// …and the group delete via a line: removing a placed line that is
/// **in the selection** removes the whole selection — the selected
/// rects go with it (the pre-group single-line behavior kept them).
#[test]
fn clicking_a_selected_line_deletes_the_whole_selection() {
    let mut image = image();
    two_rects_and_a_line(&mut image);
    image.interaction.selection = Selection {
        rects: vec![2],
        lines: vec![1],
    };
    let img_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // The Delete press on the line (its on-screen segment is
    // (70, 60)–(90, 60)):
    tool_frame(
        &mut image,
        img_rect,
        Tool::Delete,
        Some(egui::pos2(80.0, 60.0)),
        Some(true),
    );
    assert!(image.doc.lines.is_empty());
    assert_eq!(
        image.doc.squares.iter().map(|s| s.id).collect::<Vec<_>>(),
        vec![1],
        "the selected rect went with the group — the unselected one stays"
    );
    assert!(image.interaction.selection.is_empty());
    assert_eq!(image.interaction.line_hint, None);
    assert_eq!(image.interaction.marquee, None);
}

/// The single line delete, unchanged: a Delete press on a placed line
/// that is **not** in the selection removes only it (its step-3
/// selection hygiene: the id leaves the selection) — the selected
/// rects survive and stay selected.
#[test]
fn clicking_an_unselected_line_deletes_only_it() {
    let mut image = image();
    two_rects_and_a_line(&mut image);
    image.interaction.selection = Selection {
        rects: vec![2],
        lines: vec![],
    };
    let img_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // The Delete press on the line (not selected):
    tool_frame(
        &mut image,
        img_rect,
        Tool::Delete,
        Some(egui::pos2(80.0, 60.0)),
        Some(true),
    );
    assert!(image.doc.lines.is_empty());
    assert_eq!(image.doc.squares.len(), 2, "both squares survive");
    assert_eq!(image.interaction.selection.rects, vec![2]);
    assert!(image.interaction.selection.lines.is_empty());
}

/// The pure plain-click decision ([`is_marquee_click`]): within the
/// threshold (inclusive) on **both** axes is a click; beyond it on
/// either axis is not.
#[test]
fn the_marquee_click_threshold_covers_both_axes() {
    let start = egui::pos2(20.0, 20.0);
    assert!(is_marquee_click(start, start), "no movement is a click");
    assert!(
        is_marquee_click(start, egui::pos2(24.0, 24.0)),
        "exactly on the threshold (both axes) is a click"
    );
    assert!(
        is_marquee_click(start, egui::pos2(16.0, 20.0)),
        "the negative direction counts too"
    );
    assert!(!is_marquee_click(start, egui::pos2(24.5, 20.0)));
    assert!(!is_marquee_click(start, egui::pos2(15.5, 20.0)));
    assert!(!is_marquee_click(start, egui::pos2(20.0, 25.0)));
}

/// The pure empty-space rule ([`marquee_press_is_empty`]): inside the
/// image, off the open dropdown, and hitting neither a square nor a
/// placed line.
#[test]
fn the_empty_space_rule_excludes_squares_lines_and_the_dropdown() {
    let img_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    let menu = Some(egui::Rect::from_min_max(egui::pos2(70.0, 50.0), egui::pos2(100.0, 75.0)));
    assert!(marquee_press_is_empty(egui::pos2(20.0, 20.0), img_rect, None, false, false));
    assert!(
        !marquee_press_is_empty(egui::pos2(200.0, 20.0), img_rect, None, false, false),
        "outside the image is not empty image space"
    );
    assert!(!marquee_press_is_empty(egui::pos2(20.0, 20.0), img_rect, None, true, false));
    assert!(!marquee_press_is_empty(egui::pos2(20.0, 20.0), img_rect, None, false, true));
    assert!(!marquee_press_is_empty(egui::pos2(80.0, 60.0), img_rect, menu, false, false));
}

// — Group actions: move / delete / recolor of the selection —
//
// The confirmed interaction model: a press whose target (a square or a
// placed line) is **in** the current selection acts on the whole group
// (the Select tool moves it rigid, the Delete tool removes it, the
// Color tool recolors it); a press on an unselected target keeps the
// established single-target behavior (and the Select tool's center
// press makes the pressed square the selection). The drag frames run
// through [`tool_frame_on`] on **one** context: egui's
// `PointerFrame::delta` is the pointer position's change since the
// previous frame *within the same context*, so the fresh-context-per-
// frame idiom of [`tool_frame`] could never drive a drag.

/// The default per-frame [`ColorTool`] input of the test vehicle (the
/// Color tool's selected color never matters in these scenes — the
/// group recolor tests build their own).
fn test_color_tool() -> ColorTool {
    ColorTool {
        color: egui::Color32::WHITE,
        menu: None,
    }
}

/// A 160×160 image rect at the origin — with the default full-canvas
/// view (`0 0 160 160`) SVG units and screen px are 1:1.
fn test_img_rect() -> egui::Rect {
    egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0))
}

/// The group move (Select tool): a center press on a square **in** the
/// selection grabs the whole group — every selected rect moves by the
/// same pointer delta (rigid), the unselected square stays put, and
/// the release leaves the selection unchanged (the moved group
/// remains selected).
#[test]
fn the_select_tool_moves_the_whole_selected_group() {
    let mut image = image();
    // Two selected rects and one unselected:
    image.doc.squares.push(Rectangle {
        id: 1,
        center: egui::pos2(40.0, 40.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image.doc.squares.push(Rectangle {
        id: 2,
        center: egui::pos2(100.0, 40.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image.doc.squares.push(Rectangle {
        id: 3,
        center: egui::pos2(40.0, 120.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image.interaction.selection = Selection {
        rects: vec![1, 2],
        lines: vec![],
    };
    let img_rect = test_img_rect();
    let ctx = egui::Context::default();
    let color_tool = test_color_tool();
    // The press on the center of selected rect 1 grabs the group…
    tool_frame_on(
        &ctx,
        &mut image,
        img_rect,
        Tool::Select,
        Some(egui::pos2(40.0, 40.0)),
        Some(true),
        color_tool,
    );
    assert_eq!(
        image.interaction.drag_state,
        Some(DragState::Move { ids: vec![1, 2] }),
        "the press on a selected square grabs the whole selection"
    );
    // …the move frame carries the pointer delta (+15, +5):
    tool_frame_on(
        &ctx,
        &mut image,
        img_rect,
        Tool::Select,
        Some(egui::pos2(55.0, 45.0)),
        None,
        color_tool,
    );
    // Both selected rects moved by the same delta (rigid)…
    assert_eq!(image.doc.squares[0].center, egui::pos2(55.0, 45.0));
    assert_eq!(image.doc.squares[1].center, egui::pos2(115.0, 45.0));
    // …the unselected square stayed put:
    assert_eq!(image.doc.squares[2].center, egui::pos2(40.0, 120.0));
    // …and the release drops the grab with the selection unchanged:
    tool_frame_on(
        &ctx,
        &mut image,
        img_rect,
        Tool::Select,
        Some(egui::pos2(55.0, 45.0)),
        Some(false),
        color_tool,
    );
    assert_eq!(image.interaction.drag_state, None);
    assert_eq!(
        image.interaction.selection,
        Selection {
            rects: vec![1, 2],
            lines: vec![],
        },
        "the moved group remains selected"
    );
}

/// A center press on an **unselected** square (Select tool): the press
/// replaces the selection with that square (the previously selected
/// rect and line leave it — the highlight moves with it, `content_dirty`)
/// and moves it alone.
#[test]
fn a_press_on_an_unselected_square_moves_only_it_and_becomes_the_selection() {
    let mut image = image();
    two_rects_and_a_line(&mut image); // rect 1 (60,60), rect 2 (100,60), line 1 (1↔2)
    image.interaction.selection = Selection {
        rects: vec![1],
        lines: vec![1],
    };
    let img_rect = test_img_rect();
    let ctx = egui::Context::default();
    let color_tool = test_color_tool();
    // The press on the center of unselected rect 2:
    tool_frame_on(
        &ctx,
        &mut image,
        img_rect,
        Tool::Select,
        Some(egui::pos2(100.0, 60.0)),
        Some(true),
        color_tool,
    );
    assert_eq!(
        image.interaction.selection,
        Selection {
            rects: vec![2],
            lines: vec![],
        },
        "the press replaces the selection with the pressed square"
    );
    assert!(
        image.render.content_dirty,
        "the selection moved → the highlight rides the re-raster"
    );
    assert_eq!(
        image.interaction.drag_state,
        Some(DragState::Move { ids: vec![2] })
    );
    // The move moves rect 2 alone:
    tool_frame_on(
        &ctx,
        &mut image,
        img_rect,
        Tool::Select,
        Some(egui::pos2(110.0, 70.0)),
        None,
        color_tool,
    );
    assert_eq!(image.doc.squares[1].center, egui::pos2(110.0, 70.0));
    assert_eq!(
        image.doc.squares[0].center,
        egui::pos2(60.0, 60.0),
        "the previously selected square stayed put"
    );
    // The release keeps the new single-square selection:
    tool_frame_on(
        &ctx,
        &mut image,
        img_rect,
        Tool::Select,
        Some(egui::pos2(110.0, 70.0)),
        Some(false),
        color_tool,
    );
    assert_eq!(
        image.interaction.selection,
        Selection {
            rects: vec![2],
            lines: vec![],
        }
    );
}

/// The group move clamp: dragging the group toward a view edge stops
/// the whole group at the edge — the clamp reads the group's
/// **bounding box** (not the individual rects), so both rects move by
/// the same clamped delta (rigid — no per-rect distortion), and a
/// further drag in the same direction cannot move it further.
#[test]
fn the_group_move_clamps_the_bounding_box_rigidly_at_the_view_edge() {
    let mut image = image();
    // Two selected rects with a bbox of x 30..50 (the view is
    // 0 0 160 160, 1:1):
    image.doc.squares.push(Rectangle {
        id: 1,
        center: egui::pos2(40.0, 40.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image.doc.squares.push(Rectangle {
        id: 2,
        center: egui::pos2(40.0, 100.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image.interaction.selection = Selection {
        rects: vec![1, 2],
        lines: vec![],
    };
    let img_rect = test_img_rect();
    let ctx = egui::Context::default();
    let color_tool = test_color_tool();
    // The press on selected rect 1, then a drag far past the right
    // edge: the bbox (extent 20) fits the view on x, so the delta
    // clamps at the right limit 160 − 50 = 110:
    tool_frame_on(
        &ctx,
        &mut image,
        img_rect,
        Tool::Select,
        Some(egui::pos2(40.0, 40.0)),
        Some(true),
        color_tool,
    );
    tool_frame_on(
        &ctx,
        &mut image,
        img_rect,
        Tool::Select,
        Some(egui::pos2(159.0, 40.0)),
        None,
        color_tool,
    );
    // The whole group stopped at the edge — both rects moved the same
    // clamped delta (+110), the bbox's right edge flush with the view:
    assert_eq!(image.doc.squares[0].center, egui::pos2(150.0, 40.0));
    assert_eq!(image.doc.squares[1].center, egui::pos2(150.0, 100.0));
    // A further drag in the same direction (+0.5) clamps to zero —
    // the group is already flush with the edge:
    tool_frame_on(
        &ctx,
        &mut image,
        img_rect,
        Tool::Select,
        Some(egui::pos2(159.5, 40.0)),
        None,
        color_tool,
    );
    assert_eq!(image.doc.squares[0].center, egui::pos2(150.0, 40.0));
    assert_eq!(image.doc.squares[1].center, egui::pos2(150.0, 100.0));
}

/// A group whose bounding box is **larger than the view on an axis** is
/// not clamped on that axis (the group-level mirror of the single-
/// square flush-with-view-edge rule — it may extend past the edges),
/// while the axes the bbox fits still clamp.
#[test]
fn the_group_move_does_not_clamp_an_axis_wider_than_the_view() {
    let mut image = image();
    // Rect 1 (40,40) and rect 2 (40,210): the bbox spans y 30..220 —
    // 190 units, wider than the 160-unit view — while x 30..50 fits:
    image.doc.squares.push(Rectangle {
        id: 1,
        center: egui::pos2(40.0, 40.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image.doc.squares.push(Rectangle {
        id: 2,
        center: egui::pos2(40.0, 210.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image.interaction.selection = Selection {
        rects: vec![1, 2],
        lines: vec![],
    };
    let img_rect = test_img_rect();
    let ctx = egui::Context::default();
    let color_tool = test_color_tool();
    // The press on rect 1, then a drag that leaves the image (the grab
    // follows, like the square capture): the delta (260, 159) — x
    // clamps (the bbox fits: 160 − 50 = 110), y does not (the bbox
    // overflows the view there):
    tool_frame_on(
        &ctx,
        &mut image,
        img_rect,
        Tool::Select,
        Some(egui::pos2(40.0, 40.0)),
        Some(true),
        color_tool,
    );
    tool_frame_on(
        &ctx,
        &mut image,
        img_rect,
        Tool::Select,
        Some(egui::pos2(300.0, 199.0)),
        None,
        color_tool,
    );
    // Both rects share the clamped x delta (+110 — flush with the
    // right edge) and the full, unclamped y delta (+159):
    assert_eq!(image.doc.squares[0].center, egui::pos2(150.0, 199.0));
    assert_eq!(image.doc.squares[1].center, egui::pos2(150.0, 369.0));
}

/// Regression: the single-square move keeps its **per-square** clamp
/// exactly — including the flush rule: a square larger than the view
/// on an axis stays flush with that view's *max* edge (the group's
/// bbox clamp would instead leave the overflowing axis unclamped — the
/// two rules are separate on purpose, so neither regresses).
#[test]
fn the_single_square_move_keeps_its_per_square_clamp() {
    let mut image = image();
    // A square wider than the view: the view is 80×80 (the image rect
    // stays 160×160 — the scale is 2 screen px per SVG unit), the
    // square is 100×40 at (40,40):
    image.doc.view =
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(80.0, 80.0));
    image.doc.squares.push(Rectangle {
        id: 1,
        center: egui::pos2(40.0, 40.0),
        size: egui::vec2(100.0, 40.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    let img_rect = test_img_rect();
    let ctx = egui::Context::default();
    let color_tool = test_color_tool();
    // The press on the square's center (screen (80,80) = SVG (40,40)
    // at the 2:1 scale):
    tool_frame_on(
        &ctx,
        &mut image,
        img_rect,
        Tool::Select,
        Some(egui::pos2(80.0, 80.0)),
        Some(true),
        color_tool,
    );
    // Drag far right: the delta (200, 0) screen px = (100, 0) SVG
    // units:
    tool_frame_on(
        &ctx,
        &mut image,
        img_rect,
        Tool::Select,
        Some(egui::pos2(280.0, 80.0)),
        None,
        color_tool,
    );
    // The per-square clamp: the x center pins to view.max.x − half =
    // 80 − 50 = 30 — the square's right edge flush with the view's max
    // edge, its left edge past the view's min (the flush rule); the y
    // axis fits and the delta is 0 there anyway:
    assert_eq!(image.doc.squares[0].center, egui::pos2(30.0, 40.0));
    assert_eq!(
        image.doc.squares[0].size,
        egui::vec2(100.0, 40.0),
        "a move never resizes"
    );
}

/// The edge/corner grab is never a group action: a press on the
/// outline band of a **selected** square resizes only that square (the
/// group move is the center grab's alone) and leaves the selection
/// untouched.
#[test]
fn an_edge_grab_on_a_selected_square_resizes_only_that_square() {
    let mut image = image();
    // Two selected rects:
    image.doc.squares.push(Rectangle {
        id: 1,
        center: egui::pos2(60.0, 60.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image.doc.squares.push(Rectangle {
        id: 2,
        center: egui::pos2(120.0, 60.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image.interaction.selection = Selection {
        rects: vec![1, 2],
        lines: vec![],
    };
    let img_rect = test_img_rect();
    let ctx = egui::Context::default();
    let color_tool = test_color_tool();
    // The press on rect 1's left edge band (its screen rect is
    // (50,50)-(70,70); the band is 6 px capped at a quarter of the
    // on-screen size → 5 px):
    tool_frame_on(
        &ctx,
        &mut image,
        img_rect,
        Tool::Select,
        Some(egui::pos2(52.0, 60.0)),
        Some(true),
        color_tool,
    );
    assert_eq!(
        image.interaction.drag_state,
        Some(DragState::Resize {
            id: 1,
            edges: Edges {
                left: true,
                ..Edges::NONE
            },
            anchor: egui::pos2(70.0, 50.0),
            dir: egui::vec2(-1.0, 1.0),
        }),
        "the edge grab resizes the single square — not the group"
    );
    // Drag the grabbed edge toward the pointer:
    tool_frame_on(
        &ctx,
        &mut image,
        img_rect,
        Tool::Select,
        Some(egui::pos2(40.0, 60.0)),
        None,
        color_tool,
    );
    // Only rect 1 resized (the width grew to 30, anchored at its right
    // edge — the grabbed edge follows the pointer):
    assert_eq!(image.doc.squares[0].size, egui::vec2(30.0, 20.0));
    assert_eq!(image.doc.squares[0].center, egui::pos2(55.0, 60.0));
    // …rect 2 untouched…:
    assert_eq!(image.doc.squares[1].center, egui::pos2(120.0, 60.0));
    assert_eq!(image.doc.squares[1].size, egui::vec2(20.0, 20.0));
    // …and the selection untouched:
    assert_eq!(
        image.interaction.selection,
        Selection {
            rects: vec![1, 2],
            lines: vec![],
        }
    );
}

/// The group delete: a Delete press on a square **in** the selection
/// removes the whole selection — the selected rects, the lines
/// attached to any of them, and the selected line ids — while the
/// unselected objects and the lines between them survive; the
/// selection and the hints are cleared (the group is gone).
#[test]
fn clicking_a_selected_square_deletes_the_whole_selection() {
    let mut image = image();
    // Selected: rects 1 and 2 with the line between them (line 1) and
    // the line rect 2 ↔ rect 3 (line 2 — attached to a selected rect,
    // it goes with the group). Unselected: rects 3 and 4 with the line
    // between them (line 3 — it survives):
    image.doc.squares.push(Rectangle {
        id: 1,
        center: egui::pos2(40.0, 40.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image.doc.squares.push(Rectangle {
        id: 2,
        center: egui::pos2(100.0, 40.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image.doc.squares.push(Rectangle {
        id: 3,
        center: egui::pos2(140.0, 140.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image.doc.squares.push(Rectangle {
        id: 4,
        center: egui::pos2(40.0, 140.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image
        .doc
        .add_line(1, 2, egui::Color32::from_rgb(214, 214, 214)); // line 1 (selected)
    image
        .doc
        .add_line(2, 3, egui::Color32::from_rgb(214, 214, 214)); // line 2 (attached)
    image
        .doc
        .add_line(3, 4, egui::Color32::from_rgb(214, 214, 214)); // line 3 (unselected)
    image.interaction.selection = Selection {
        rects: vec![1, 2],
        lines: vec![1],
    };
    let img_rect = test_img_rect();
    // The Delete press on the center of selected rect 1:
    tool_frame(
        &mut image,
        img_rect,
        Tool::Delete,
        Some(egui::pos2(40.0, 40.0)),
        Some(true),
    );
    // The selected rects are gone…
    assert!(image.doc.squares.iter().all(|s| s.id != 1 && s.id != 2));
    // …the unselected ones survive:
    assert_eq!(
        image.doc.squares.iter().map(|s| s.id).collect::<Vec<_>>(),
        vec![3, 4],
    );
    // The selected line and the attached line are gone — only the line
    // between the unselected rects survives:
    assert_eq!(
        image.doc.lines.iter().map(|l| l.id).collect::<Vec<_>>(),
        vec![3],
    );
    // The selection is cleared (it's gone) and the hints cleared:
    assert!(image.interaction.selection.is_empty());
    assert_eq!(image.interaction.hint, None);
    assert_eq!(image.interaction.line_hint, None);
    assert_eq!(image.interaction.marquee, None, "the square owned the press");
    assert!(image.render.content_dirty);
}

/// The single delete, unchanged: a Delete press on an **unselected**
/// square removes only it (with its attached lines — the step-3
/// selection hygiene drops their ids); the selection and the other
/// squares survive.
#[test]
fn clicking_an_unselected_square_deletes_only_it() {
    let mut image = image();
    two_rects_and_a_line(&mut image); // rect 1 (60,60), rect 2 (100,60), line 1 (1↔2)
    image.interaction.selection = Selection {
        rects: vec![2],
        lines: vec![1],
    };
    let img_rect = test_img_rect();
    // The Delete press on the center of unselected rect 1:
    tool_frame(
        &mut image,
        img_rect,
        Tool::Delete,
        Some(egui::pos2(60.0, 60.0)),
        Some(true),
    );
    // Only rect 1 is gone…
    assert_eq!(
        image.doc.squares.iter().map(|s| s.id).collect::<Vec<_>>(),
        vec![2],
    );
    // …with its attached line (its id left the selection too):
    assert!(image.doc.lines.is_empty());
    // The surviving selection is the untouched one:
    assert_eq!(image.interaction.selection.rects, vec![2]);
    assert!(image.interaction.selection.lines.is_empty());
    assert_eq!(image.interaction.hint, None);
    assert_eq!(image.interaction.marquee, None);
}

/// The group recolor: a Color press on a square **in** the selection
/// recolors the whole selection — every selected rect and every
/// selected line — while the unselected objects keep their color; the
/// selection stays.
#[test]
fn clicking_a_selected_square_recolors_the_whole_selection() {
    let mut image = image();
    two_rects_and_a_line(&mut image); // rect 1, rect 2 (orange), line 1 (gray)
    // An unselected third rectangle (a different color, to prove it
    // is untouched):
    image.doc.squares.push(Rectangle {
        id: 3,
        center: egui::pos2(140.0, 140.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(30, 200, 90),
    });
    image.interaction.selection = Selection {
        rects: vec![1, 2],
        lines: vec![1],
    };
    let img_rect = test_img_rect();
    let ctx = egui::Context::default();
    let new_color = egui::Color32::from_rgb(80, 200, 220);
    // The Color press on the center of selected rect 1:
    tool_frame_on(
        &ctx,
        &mut image,
        img_rect,
        Tool::Color,
        Some(egui::pos2(60.0, 60.0)),
        Some(true),
        ColorTool {
            color: new_color,
            menu: None,
        },
    );
    // The selected rects AND the selected line took the new color:
    assert_eq!(image.doc.squares[0].color, new_color);
    assert_eq!(image.doc.squares[1].color, new_color);
    assert_eq!(image.doc.lines[0].color, new_color);
    // The unselected rectangle kept its color:
    assert_eq!(
        image.doc.squares[2].color,
        egui::Color32::from_rgb(30, 200, 90)
    );
    // The selection stays:
    assert_eq!(
        image.interaction.selection,
        Selection {
            rects: vec![1, 2],
            lines: vec![1],
        }
    );
    assert!(image.render.content_dirty);
}

/// The group recolor respects the open dropdown like the single path:
/// a press over it recolors nothing and sets no hint (the group
/// branch sits behind the same geometric exclusion).
#[test]
fn the_group_recolor_ignores_a_press_over_the_open_dropdown() {
    let mut image = image();
    two_rects_and_a_line(&mut image);
    image.interaction.selection = Selection {
        rects: vec![1, 2],
        lines: vec![1],
    };
    let img_rect = test_img_rect();
    let ctx = egui::Context::default();
    // The open dropdown covers rect 1's center (60,60):
    tool_frame_on(
        &ctx,
        &mut image,
        img_rect,
        Tool::Color,
        Some(egui::pos2(60.0, 60.0)),
        Some(true),
        ColorTool {
            color: egui::Color32::from_rgb(80, 200, 220),
            menu: Some(egui::Rect::from_min_max(
                egui::pos2(50.0, 50.0),
                egui::pos2(70.0, 75.0),
            )),
        },
    );
    // Nothing is recolored and no hint is set:
    assert_eq!(
        image.doc.squares[0].color,
        egui::Color32::from_rgb(255, 122, 89)
    );
    assert_eq!(
        image.doc.squares[1].color,
        egui::Color32::from_rgb(255, 122, 89)
    );
    assert_eq!(
        image.doc.lines[0].color,
        egui::Color32::from_rgb(214, 214, 214)
    );
    assert_eq!(image.interaction.hint, None);
    assert_eq!(image.interaction.line_hint, None);
    // The selection stays:
    assert_eq!(
        image.interaction.selection,
        Selection {
            rects: vec![1, 2],
            lines: vec![1],
        }
    );
}

// — Clipboard / paste mode: copy (Ctrl-C), arm (Ctrl-V), the ghost,
//   the commit click and the Escape/load hygiene —
//
// The confirmed interaction model: Ctrl-C copies the selection;
// Ctrl-V enters paste mode — the copied squares ghost at the cursor
// (squares only; the lines are re-added between them at the commit);
// a left click inside the image places the group there (its bounding-box
// center on the cursor — the ghost's own anchor). The frames run through
// [`tool_frame`] / [`tool_frame_on`], which mirror the production
// suppression (while paste mode is armed, `update_paste` owns the frame
// instead of the marquee and the five tool updates).

/// The **Ctrl-C** copy: `copy_selection` stores the group — the selected
/// rects and the lines whose **both** endpoints are selected (a line
/// with one endpoint outside the selection is not part of the copy); an
/// empty selection copies nothing (the clipboard keeps its previous
/// content); and copying never arms paste mode.
#[test]
fn copy_selection_stores_the_group_and_an_empty_selection_copies_nothing() {
    {
        let mut image = image();
        two_rects_and_a_line(&mut image); // rect 1 (60,60), rect 2 (100,60), line 1 (1↔2)
        // The full group selected:
        image.interaction.selection = Selection {
            rects: vec![1, 2],
            lines: vec![1],
        };
        image.copy_selection();
        assert!(!image.interaction.pasting, "copying never arms paste mode");
        let clip = image
            .interaction
            .clipboard
            .clone()
            .expect("the non-empty selection copied");
        assert_eq!(clip.rects.len(), 2);
        assert_eq!(
            clip.lines.len(),
            1,
            "the line with both endpoints selected is copied"
        );
        // An empty selection copies nothing (a stray Ctrl-C must not
        // wipe the copied group):
        image.interaction.selection = Selection::default();
        image.copy_selection();
        assert_eq!(image.interaction.clipboard, Some(clip.clone()));
    }
    // A line with one endpoint **outside** the selection is not part
    // of the group: selecting only rect 1 copies no line.
    {
        let mut partial = image();
        two_rects_and_a_line(&mut partial);
        partial.interaction.selection = Selection {
            rects: vec![1],
            lines: vec![],
        };
        partial.copy_selection();
        let clip = partial
            .interaction
            .clipboard
            .clone()
            .expect("rect 1 copied");
        assert_eq!(clip.rects.len(), 1);
        assert!(clip.lines.is_empty(), "the dangling line is not copied");
    }
}

/// The **Ctrl-V** arm decision: `paste_arm` with a selection and no
/// clipboard **copies the selection first** (the natural "select,
/// Ctrl-V" flow) and arms; with neither a clipboard nor a selection
/// **nothing happens** (no paste mode, no clipboard, no spurious dirty);
/// and an existing clipboard arms paste mode even with an empty
/// selection (the copy is a snapshot).
#[test]
fn paste_arm_copies_the_selection_first_and_does_nothing_without_one() {
    // Neither clipboard nor selection → nothing:
    {
        let mut image = image();
        image.render.content_dirty = false;
        image.paste_arm();
        assert!(!image.interaction.pasting);
        assert!(image.interaction.clipboard.is_none());
        assert!(!image.render.content_dirty, "no spurious re-raster");
    }
    // Selection, no clipboard → copy first, then arm:
    {
        let mut sel = image();
        two_rects_and_a_line(&mut sel);
        sel.interaction.selection = Selection {
            rects: vec![1, 2],
            lines: vec![1],
        };
        sel.paste_arm();
        assert!(sel.interaction.pasting);
        assert!(sel.interaction.clipboard.is_some());
        assert!(sel.render.content_dirty);
    }
    // Clipboard, empty selection → still arms (paste mode is not a
    // selection action):
    {
        let mut clip = image();
        two_rects_and_a_line(&mut clip);
        clip.interaction.selection = Selection {
            rects: vec![1, 2],
            lines: vec![1],
        };
        clip.copy_selection();
        clip.interaction.selection = Selection::default();
        clip.paste_arm();
        assert!(clip.interaction.pasting);
    }
}

/// The paste ghost follows the cursor: while paste mode is armed and the
/// pointer is inside the image, `paste_ghost` holds the clipboard's
/// copied rects anchored **bbox-center-on-cursor** (the group's bounding
/// box center — (80, 60) for the two-rect fixture — lands on the cursor);
/// moving the pointer moves the ghost; the pointer off the image → no
/// ghost, but paste mode stays armed.
#[test]
fn the_paste_ghost_follows_the_cursor_and_drops_off_the_image() {
    let mut image = image();
    two_rects_and_a_line(&mut image); // group bbox: x 50..110, y 50..70 → center (80, 60)
    image.interaction.selection = Selection {
        rects: vec![1, 2],
        lines: vec![1],
    };
    image.paste_arm();
    let img_rect = test_img_rect();
    // The cursor at (80, 120): shift (0, +60) → ghost centers
    // (60, 120) and (100, 120):
    tool_frame(&mut image, img_rect, Tool::Select, Some(egui::pos2(80.0, 120.0)), None);
    let ghost = image.interaction.paste_ghost.clone().expect("the ghost follows the cursor");
    assert_eq!(ghost.len(), 2, "the ghost carries the copied squares, no lines");
    assert_eq!(ghost[0].center, egui::pos2(60.0, 120.0));
    assert_eq!(ghost[1].center, egui::pos2(100.0, 120.0));
    // Moving the pointer moves the whole group (rigid):
    tool_frame(
        &mut image,
        img_rect,
        Tool::Select,
        Some(egui::pos2(90.0, 130.0)),
        None,
    );
    let ghost = image.interaction.paste_ghost.clone().expect("the ghost moved");
    assert_eq!(ghost[0].center, egui::pos2(70.0, 130.0));
    assert_eq!(ghost[1].center, egui::pos2(110.0, 130.0));
    // The pointer off the image: no ghost — but still armed:
    tool_frame(
        &mut image,
        img_rect,
        Tool::Select,
        Some(egui::pos2(300.0, 300.0)),
        None,
    );
    assert!(image.interaction.paste_ghost.is_none());
    assert!(image.interaction.pasting, "off the image, paste mode stays armed");
}

/// The commit click (a left press inside the image while armed): the
/// pasted squares land exactly at the ghost positions (the group's
/// bounding-box center on the cursor) with **fresh contiguous ids** from
/// the Add roll, the copied line is re-added with a fresh id **remapped
/// to the new rect ids**, the pasted group **becomes the selection**,
/// paste mode and the ghost are cleared, the clipboard survives for
/// further pastes, and the originals are untouched.
#[test]
fn the_paste_commit_click_places_the_group_with_fresh_ids() {
    let mut image = image();
    two_rects_and_a_line(&mut image);
    // The fixture pushes ids 1–2 (and line 1) by hand: advance the Add
    // roll past them so the pasted group comes out with fresh ids.
    image.doc.add.next_id = 3;
    image.doc.add.next_line_id = 2;
    image.interaction.selection = Selection {
        rects: vec![1, 2],
        lines: vec![1],
    };
    image.paste_arm();
    let img_rect = test_img_rect();
    // The commit click at (80, 120) — the ghost's bbox center lands there:
    tool_frame(
        &mut image,
        img_rect,
        Tool::Select,
        Some(egui::pos2(80.0, 120.0)),
        Some(true),
    );
    // The pasted squares at the ghost centers, fresh contiguous ids:
    let pasted: Vec<&Rectangle> = image.doc.squares.iter().filter(|s| s.id > 2).collect();
    assert_eq!(pasted.len(), 2);
    assert_eq!(pasted[0].id, 3);
    assert_eq!(pasted[0].center, egui::pos2(60.0, 120.0));
    assert_eq!(pasted[1].id, 4);
    assert_eq!(pasted[1].center, egui::pos2(100.0, 120.0));
    // The copied line re-added with a fresh id, remapped to the new
    // rect ids:
    let new_lines: Vec<_> = image.doc.lines.iter().filter(|l| l.id > 1).collect();
    assert_eq!(new_lines.len(), 1);
    assert_eq!((new_lines[0].from, new_lines[0].to), (3, 4));
    // The pasted group became the selection:
    assert_eq!(
        image.interaction.selection,
        Selection {
            rects: vec![3, 4],
            lines: vec![2],
        }
    );
    // Paste mode and the ghost are over; the clipboard survives:
    assert!(!image.interaction.pasting);
    assert!(image.interaction.paste_ghost.is_none());
    assert!(image.interaction.clipboard.is_some());
    assert!(image.render.content_dirty);
    // The originals are untouched:
    assert_eq!(image.doc.squares[0].center, egui::pos2(60.0, 60.0));
    assert_eq!(image.doc.squares[1].center, egui::pos2(100.0, 60.0));
}

/// The commit click **suppresses the tool actions**: with the **Add**
/// tool active and paste mode armed, the click places only the pasted
/// group — no new Add square (the Add roll is not consumed either).
#[test]
fn the_paste_commit_click_suppresses_the_add_tool() {
    let mut image = image();
    two_rects_and_a_line(&mut image);
    image.doc.add.next_id = 3;
    image.interaction.selection = Selection {
        rects: vec![1],
        lines: vec![],
    };
    image.paste_arm();
    let side_before = image.doc.add.next_square_side;
    let img_rect = test_img_rect();
    // The commit click at (80, 120) with the Add tool active — rect 1's
    // bbox center is (60, 60), so the pasted square lands at (80, 120):
    tool_frame(
        &mut image,
        img_rect,
        Tool::Add,
        Some(egui::pos2(80.0, 120.0)),
        Some(true),
    );
    assert_eq!(
        image.doc.squares.len(),
        3,
        "the Add tool placed nothing — only the pasted group appeared"
    );
    assert_eq!(image.doc.squares[2].id, 3);
    assert_eq!(image.doc.squares[2].center, egui::pos2(80.0, 120.0));
    assert_eq!(
        image.doc.add.next_square_side, side_before,
        "the Add roll was not consumed — update_add never ran"
    );
    assert!(!image.interaction.pasting, "the click committed the paste");
}

/// A press **outside** the image while paste mode is armed does
/// nothing: no paste, still armed (the commit is an inside-image
/// gesture only).
#[test]
fn a_press_outside_the_image_while_pasting_does_nothing() {
    let mut image = image();
    two_rects_and_a_line(&mut image);
    image.doc.add.next_id = 3;
    image.interaction.selection = Selection {
        rects: vec![1, 2],
        lines: vec![1],
    };
    image.paste_arm();
    let img_rect = test_img_rect();
    // A press far outside the 160×160 image rect:
    tool_frame(
        &mut image,
        img_rect,
        Tool::Select,
        Some(egui::pos2(300.0, 300.0)),
        Some(true),
    );
    assert!(image.interaction.pasting, "still armed");
    assert_eq!(image.doc.squares.len(), 2, "nothing was pasted");
    assert!(image.interaction.paste_ghost.is_none());
}

/// The **Escape** cancel: `cancel_paste` exits paste mode and clears the
/// ghost (dirty — the ghost's removal re-rasterizes) while **keeping the
/// clipboard** (a further Ctrl-V re-arms it); cancelling an already
/// unarmed paste mode is a no-op (no spurious dirty).
#[test]
fn cancel_paste_clears_the_ghost_and_keeps_the_clipboard() {
    let mut image = image();
    two_rects_and_a_line(&mut image);
    image.interaction.selection = Selection {
        rects: vec![1, 2],
        lines: vec![1],
    };
    image.paste_arm();
    let img_rect = test_img_rect();
    // Arm the ghost with a frame over the image:
    tool_frame(&mut image, img_rect, Tool::Select, Some(egui::pos2(80.0, 120.0)), None);
    assert!(image.interaction.paste_ghost.is_some());
    // The Escape cancel:
    image.render.content_dirty = false;
    image.cancel_paste();
    assert!(!image.interaction.pasting);
    assert!(image.interaction.paste_ghost.is_none());
    assert!(image.render.content_dirty, "the ghost's removal re-rasterizes");
    assert!(
        image.interaction.clipboard.is_some(),
        "the clipboard survives the cancel"
    );
    // A second cancel (nothing shown) is a no-op:
    image.render.content_dirty = false;
    image.cancel_paste();
    assert!(!image.render.content_dirty);
}

/// `apply_load` cancels paste mode (its ghost went with the re-numbered
/// ids) but **keeps the clipboard** — the clipboard data is
/// id-independent (`Document::paste` always re-issues fresh ids, so the
/// copied group can still be pasted into the loaded image).
#[test]
fn apply_load_cancels_paste_mode_but_keeps_the_clipboard() {
    let mut image = image();
    two_rects_and_a_line(&mut image);
    image.interaction.selection = Selection {
        rects: vec![1, 2],
        lines: vec![1],
    };
    image.paste_arm();
    image.interaction.paste_ghost = Some(vec![Rectangle {
        id: 0,
        center: egui::pos2(80.0, 120.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::WHITE,
    }]);
    image.apply_load(
        vec![],
        vec![],
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
    );
    assert!(!image.interaction.pasting, "paste mode is cancelled");
    assert!(image.interaction.paste_ghost.is_none(), "the ghost is cleared");
    assert!(
        image.interaction.clipboard.is_some(),
        "the clipboard is id-independent and survives the load"
    );
    assert!(image.render.content_dirty);
}
