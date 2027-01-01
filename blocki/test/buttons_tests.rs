//! Unit tests for the `buttons` module — the code under test is
//! [src/buttons.rs](../../src/buttons.rs).
//!
//! This file is not compiled on its own: it is pulled into the
//! crate as `crate::buttons::tests` by the `#[path]` declaration at
//! the end of `src/buttons.rs`, so `use super::*;` below still
//! reaches the module's private items.

use super::*;

#[test]
fn button_rows_layout_at_508() {
    let ButtonRects {
        save,
        load,
        add,
        line,
        color,
        select,
        delete,
        minimize: min,
        fullscreen: full,
        close,
    } = button_rows(508.0_f32);
    // Row 1 (y 10–38): the three window controls in the top-right
    // corner — 28 px each, fixed 7 px gaps, Close flush with the right
    // margin (470–498 at the 508 px default width).
    let row1 = |x: f32| egui::Rect::from_min_max(egui::pos2(x, 10.0), egui::pos2(x + 28.0, 38.0));
    assert_eq!(min, row1(400.0));
    assert_eq!(full, row1(435.0));
    assert_eq!(close, row1(470.0));
    // Row 2 (y 48–76): the seven icon buttons left-aligned from the left
    // margin — 28 px each; 508 − 2·10 margins − 7·28 buttons − the 160
    // px hover-readout strip leaves 132 px for the six gaps (22 px each
    // — inexact in f32 at other widths, so compare with a tolerance).
    // The row ends one strip-width before the right margin: Delete
    // 310–338, the hover label's strip 338–498.
    for (i, rect) in [save, load, add, line, color, select, delete]
        .iter()
        .enumerate()
    {
        let expected_x = 10.0 + i as f32 * (28.0 + 132.0_f32 / 6.0);
        assert_eq!(rect.min.y, 48.0);
        assert_eq!(rect.max.y, 76.0);
        assert!((rect.width() - 28.0).abs() <= 0.01);
        assert!(
            (rect.min.x - expected_x).abs() <= 0.01,
            "button {i}: expected x ≈ {expected_x}, got {}",
            rect.min.x
        );
    }
    assert!((delete.max.x - (508.0 - 10.0 - HOVER_LABEL_WIDTH)).abs() <= 0.01);
}

#[test]
fn button_rows_stay_inside_and_ordered_at_any_width() {
    for width in [480.0_f32, 508.0_f32, 800.0_f32] {
        let ButtonRects {
            save,
            load,
            add,
            line,
            color,
            select,
            delete,
            minimize: min,
            fullscreen: full,
            close,
        } = button_rows(width);
        // Row 2: ordered left to right from the left margin (10 px),
        // ending one `HOVER_LABEL_WIDTH` strip before the right margin
        // (the hover readout label's home).
        assert_eq!(save.min.x, 10.0);
        assert!(save.max.x <= load.min.x + 1e-6);
        assert!(load.max.x <= add.min.x + 1e-6);
        assert!(add.max.x <= line.min.x + 1e-6);
        assert!(line.max.x <= color.min.x + 1e-6);
        assert!(color.max.x <= select.min.x + 1e-6);
        assert!(select.max.x <= delete.min.x + 1e-6);
        // (f32 gap accumulation drifts a few 1e-5 px at wide widths, so
        // a 0.01 px tolerance — the layout intent is "the strip ends at
        // the margin").
        assert!(
            (delete.max.x - (width - 10.0 - HOVER_LABEL_WIDTH)).abs() <= 0.01,
            "width {width}: Delete ends at {}, expected ≈ {}",
            delete.max.x,
            width - 10.0 - HOVER_LABEL_WIDTH
        );
        // Row 1: ordered left to right, Close flush with the right
        // margin.
        assert!(min.max.x <= full.min.x + 1e-6);
        assert!(full.max.x <= close.min.x + 1e-6);
        assert!((close.max.x - (width - 10.0)).abs() <= 1e-6);
        // The two rows never overlap vertically (row 2 starts 10 px
        // below row 1).
        assert!(save.min.y >= close.max.y);
    }
}

#[test]
fn color_menu_rect_is_below_centered_and_clamped() {
    let buttons = Buttons::new();
    // 9 swatches × 22 px + 8 gaps × 6 px + 2 × 8 padding = 262 px
    // wide; 1 row × 22 px + 2 × 8 padding = 38 px high; 6 px below the
    // button.
    // Centered: a Color button at x 316.67–344.67 (a synthetic
    // position — the centering math is pinned independently of the
    // width-adaptive row layout) centers the 262 px menu on it.
    let color = egui::Rect::from_min_max(egui::pos2(316.67, 48.0), egui::pos2(344.67, 76.0));
    let menu = buttons.color_menu_rect(color, 508.0_f32);
    assert!((menu.min.x - (330.67 - 131.0)).abs() <= 0.01);
    assert_eq!(menu.min.y, 82.0);
    assert_eq!(menu.width(), 262.0);
    assert_eq!(menu.height(), 38.0);
    // A button far enough left would push the menu past the left
    // margin — it clamps to 8 px inside.
    let color = egui::Rect::from_min_max(egui::pos2(10.0, 48.0), egui::pos2(38.0, 76.0));
    let menu = buttons.color_menu_rect(color, 508.0_f32);
    assert_eq!(menu.min.x, 8.0);
    // …and symmetrically on the right: a button at the right margin
    // clamps the menu to 8 px inside the panel.
    let color = egui::Rect::from_min_max(egui::pos2(470.0, 48.0), egui::pos2(498.0, 76.0));
    let menu = buttons.color_menu_rect(color, 508.0_f32);
    assert_eq!(menu.max.x, 508.0 - 8.0);
}

#[test]
fn file_label_max_width_keeps_the_row1_controls_clear() {
    // The label is centered in row 1, and the three window controls
    // span from `width - (10 + 3*28 + 2*7)` = `width - 108` to the
    // right margin — so the label may use at most `width - 2*108`
    // (the same span is reserved on the left).
    assert_eq!(file_label_max_width(508.0_f32), 292.0_f32);
    assert_eq!(file_label_max_width(480.0_f32), 264.0_f32); // min width
    // Degenerate widths are clamped to a 60 px minimum:
    assert_eq!(file_label_max_width(100.0_f32), 60.0_f32);
    assert_eq!(file_label_max_width(0.0_f32), 60.0_f32);
}

#[test]
fn hover_label_text_formats_the_readout() {
    let at = |element: Option<HoverElement>, x: f32, y: f32| HoverInfo {
        element,
        pos: egui::pos2(x, y),
    };
    let rect = |id: u32| HoverElement {
        kind: HoverKind::Rect,
        id,
    };
    let line = |id: u32| HoverElement {
        kind: HoverKind::Line,
        id,
    };
    // The element prefix + the cursor's SVG coordinates:
    assert_eq!(
        hover_label_text(&at(Some(rect(1)), 10.0, 65.0)),
        "rect=1 x=10 y=65"
    );
    assert_eq!(
        hover_label_text(&at(Some(line(2)), 10.0, 65.0)),
        "line=2 x=10 y=65"
    );
    // Empty image space — no element, just the coordinates:
    assert_eq!(
        hover_label_text(&at(None, 10.0, 65.0)),
        "x=10 y=65"
    );
    // The 2-decimal precision with trailing zeros trimmed:
    assert_eq!(
        hover_label_text(&at(Some(rect(13)), 13.28, 34.31)),
        "rect=13 x=13.28 y=34.31"
    );
    assert_eq!(
        hover_label_text(&at(Some(rect(3)), 10.50, -3.50)),
        "rect=3 x=10.5 y=-3.5"
    );
    // A negative zero normalizes to "0":
    assert_eq!(
        hover_label_text(&at(Some(rect(4)), -0.001, 0.0)),
        "rect=4 x=0 y=0"
    );
    // Whole-number magnitudes keep no decimals, the sign stays:
    assert_eq!(
        hover_label_text(&at(Some(line(12)), -240.0, 400.0)),
        "line=12 x=-240 y=400"
    );
}
