//! Unit tests for the `layout` module — the code under test is
//! [src/layout.rs](../../src/layout.rs).
//!
//! This file is not compiled on its own: it is pulled into the
//! crate as `crate::layout::tests` by the `#[path]` declaration at
//! the end of `src/layout.rs`, so `use super::*;` below still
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
        minimize: min,
        fullscreen: full,
        close,
    } = button_row(508.0_f32);
    let at =
        |x: f32, w: f32| egui::Rect::from_min_max(egui::pos2(x, 10.0), egui::pos2(x + w, 38.0));
    assert_eq!(save, at(10.0, 64.0));
    assert_eq!(load, at(86.0, 64.0));
    assert_eq!(add, at(162.0, 64.0));
    assert_eq!(select, at(238.0, 64.0));
    assert_eq!(delete, at(314.0, 64.0));
    assert_eq!(min, at(390.0, 28.0));
    assert_eq!(full, at(430.0, 28.0));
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
            minimize: min,
            fullscreen: full,
            close,
        } = button_row(width);
        assert!(save.min.x >= 0.0_f32);
        assert!(save.max.x <= load.min.x + 1e-6);
        assert!(load.max.x <= add.min.x + 1e-6);
        assert!(add.max.x <= select.min.x + 1e-6);
        assert!(select.max.x <= delete.min.x + 1e-6);
        assert!(delete.max.x <= min.min.x + 1e-6);
        assert!(min.max.x <= full.min.x + 1e-6);
        assert!(full.max.x <= close.min.x + 1e-6);
        assert!(close.max.x <= width + 1e-6);
    }
}

#[test]
fn image_rect_fits_the_window_with_margins() {
    // The default 508×464 window → the 488×408 rect at (10,48):
    assert_eq!(
        image_rect(508.0_f32, 464.0_f32),
        egui::Rect::from_min_max(egui::pos2(10.0, 48.0), egui::pos2(498.0, 456.0))
    );
    // The image follows the window's shape (rectangular, not square) —
    // width and height are limited independently:
    let r = image_rect(760.0_f32, 396.0_f32);
    assert_eq!(r.size(), egui::vec2(740.0, 340.0));
    let r = image_rect(360.0_f32, 796.0_f32);
    assert_eq!(r.size(), egui::vec2(340.0, 740.0));
    // Margins: 10 px left/right, 48 px top (button row), 8 px bottom:
    let r = image_rect(500.0_f32, 800.0_f32);
    assert_eq!(r.left_top(), egui::pos2(10.0, 48.0));
    assert_eq!(r.right_bottom(), egui::pos2(490.0, 792.0));
    // Each dimension is floored at 10 px:
    let r = image_rect(20.0_f32, 20.0_f32);
    assert!(r.width() >= 10.0_f32 && r.height() >= 10.0_f32);
}
