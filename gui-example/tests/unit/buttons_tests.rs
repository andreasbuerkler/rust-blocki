//! Unit tests for the `buttons` module — the code under test is
//! [src/buttons.rs](../../src/buttons.rs).
//!
//! This file is not compiled on its own: it is pulled into the
//! crate as `crate::buttons::tests` by the `#[path]` declaration at
//! the end of `src/buttons.rs`, so `use super::*;` below still
//! reaches the module's private items.

use super::*;

#[test]
fn button_row_layout_at_508() {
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
    } = button_row(508.0_f32);
    let at =
        |x: f32, w: f32| egui::Rect::from_min_max(egui::pos2(x, 10.0), egui::pos2(x + w, 38.0));
    assert_eq!(save, at(10.0, 64.0));
    assert_eq!(load, at(81.0, 64.0));
    assert_eq!(add, at(152.0, 64.0));
    assert_eq!(select, at(223.0, 64.0));
    assert_eq!(delete, at(294.0, 64.0));
    assert_eq!(line, at(365.0, 28.0));
    assert_eq!(min, at(400.0, 28.0));
    assert_eq!(full, at(435.0, 28.0));
    assert_eq!(close, at(470.0, 28.0));
}

#[test]
fn button_row_stays_inside_and_ordered_at_any_width() {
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
        } = button_row(width);
        assert!(save.min.x >= 0.0_f32);
        assert!(save.max.x <= load.min.x + 1e-6);
        assert!(load.max.x <= add.min.x + 1e-6);
        assert!(add.max.x <= select.min.x + 1e-6);
        assert!(select.max.x <= delete.min.x + 1e-6);
        assert!(delete.max.x <= line.min.x + 1e-6);
        assert!(line.max.x <= min.min.x + 1e-6);
        assert!(min.max.x <= full.min.x + 1e-6);
        assert!(full.max.x <= close.min.x + 1e-6);
        assert!(close.max.x <= width + 1e-6);
    }
}
