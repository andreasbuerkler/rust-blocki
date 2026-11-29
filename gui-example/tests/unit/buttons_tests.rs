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
        select,
        delete,
        line,
        minimize: min,
        fullscreen: full,
        close,
    } = button_rows(508.0_f32);
    // Row 1 (y 10–38): the three window controls in the top-right
    // corner — 28 px each, fixed 7 px gaps, Close flush with the right
    // margin (470–498 at the 508 px default width).
    let row1 = |x: f32| {
        egui::Rect::from_min_max(egui::pos2(x, 10.0), egui::pos2(x + 28.0, 38.0))
    };
    assert_eq!(min, row1(400.0));
    assert_eq!(full, row1(435.0));
    assert_eq!(close, row1(470.0));
    // Row 2 (y 48–76): the six main buttons left-aligned from the left
    // margin — 64 px each (Line 28 px), 28 px gaps at this width.
    let row2 = |x: f32, w: f32| {
        egui::Rect::from_min_max(egui::pos2(x, 48.0), egui::pos2(x + w, 76.0))
    };
    assert_eq!(save, row2(10.0, 64.0));
    assert_eq!(load, row2(102.0, 64.0));
    assert_eq!(add, row2(194.0, 64.0));
    assert_eq!(select, row2(286.0, 64.0));
    assert_eq!(delete, row2(378.0, 64.0));
    assert_eq!(line, row2(470.0, 28.0));
}

#[test]
fn button_rows_stay_inside_and_ordered_at_any_width() {
    for width in [480.0_f32, 508.0_f32, 800.0_f32] {
        let ButtonRects {
            save,
            load,
            add,
            select,
            delete,
            line,
            minimize: min,
            fullscreen: full,
            close,
        } = button_rows(width);
        // Row 2: ordered left to right from the left margin (10 px),
        // ending within the right margin.
        assert_eq!(save.min.x, 10.0);
        assert!(save.max.x <= load.min.x + 1e-6);
        assert!(load.max.x <= add.min.x + 1e-6);
        assert!(add.max.x <= select.min.x + 1e-6);
        assert!(select.max.x <= delete.min.x + 1e-6);
        assert!(delete.max.x <= line.min.x + 1e-6);
        assert!(line.max.x <= width - 10.0 + 1e-6);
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
