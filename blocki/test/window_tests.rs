//! Unit tests for the `window` module — the code under test is
//! [src/window.rs](../../src/window.rs).
//!
//! This file is not compiled on its own: it is pulled into the
//! crate as `crate::window::tests` by the `#[path]` declaration at
//! the end of `src/window.rs`, so `use super::*;` below still
//! reaches the module's private items.

use super::*;
use crate::buttons::button_rows;
use crate::image_view::image_rect;

#[test]
fn resize_dir_at_maps_edges_corners_and_interior() {
    let panel = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(360.0, 396.0));
    assert_eq!(
        resize_dir_at(panel, egui::pos2(4.0, 200.0)),
        Some(egui::ResizeDirection::West)
    );
    assert_eq!(
        resize_dir_at(panel, egui::pos2(356.0, 200.0)),
        Some(egui::ResizeDirection::East)
    );
    assert_eq!(
        resize_dir_at(panel, egui::pos2(180.0, 4.0)),
        Some(egui::ResizeDirection::North)
    );
    assert_eq!(
        resize_dir_at(panel, egui::pos2(180.0, 392.0)),
        Some(egui::ResizeDirection::South)
    );
    // corners (16 px) win over the edge bands (8 px):
    assert_eq!(
        resize_dir_at(panel, egui::pos2(4.0, 4.0)),
        Some(egui::ResizeDirection::NorthWest)
    );
    assert_eq!(
        resize_dir_at(panel, egui::pos2(356.0, 4.0)),
        Some(egui::ResizeDirection::NorthEast)
    );
    assert_eq!(
        resize_dir_at(panel, egui::pos2(4.0, 392.0)),
        Some(egui::ResizeDirection::SouthWest)
    );
    assert_eq!(
        resize_dir_at(panel, egui::pos2(356.0, 392.0)),
        Some(egui::ResizeDirection::SouthEast)
    );
    // interior: no resize direction:
    assert_eq!(resize_dir_at(panel, egui::pos2(20.0, 20.0)), None);
    assert_eq!(resize_dir_at(panel, egui::pos2(180.0, 200.0)), None);
}

#[test]
fn window_action_at_maps_buttons_bands_image_and_empty_space() {
    let panel = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(508.0, 464.0));
    let img = image_rect(panel.width(), panel.height());
    let rows = button_rows(panel.width());
    let buttons = rows.all();

    // Outside the panel: no window action.
    assert_eq!(
        window_action_at(panel, egui::pos2(520.0, 200.0), img, &buttons),
        None
    );

    // Over a button: the button handles it (its egui claim), not the
    // window — one point per row-2 button (at its center, so the
    // width-adaptive layout stays in the test) and the three row-1
    // window controls.
    for rect in [
        rows.save,
        rows.load,
        rows.add,
        rows.line,
        rows.color,
        rows.select,
        rows.delete,
    ] {
        assert_eq!(
            window_action_at(panel, rect.center(), img, &buttons),
            None,
            "a press on a button belongs to the button"
        );
    }
    assert_eq!(
        window_action_at(panel, egui::pos2(414.0, 24.0), img, &buttons),
        None
    ); // Minimize (row 1, top right)
    assert_eq!(
        window_action_at(panel, egui::pos2(449.0, 24.0), img, &buttons),
        None
    ); // Fullscreen (row 1, top right)
    assert_eq!(
        window_action_at(panel, egui::pos2(484.0, 24.0), img, &buttons),
        None
    ); // Close (row 1, top right)

    // Edge bands: a native resize in that direction.
    assert_eq!(
        window_action_at(panel, egui::pos2(4.0, 200.0), img, &buttons),
        Some(WindowAction::BeginResize(egui::ResizeDirection::West))
    );
    assert_eq!(
        window_action_at(panel, egui::pos2(504.0, 200.0), img, &buttons),
        Some(WindowAction::BeginResize(egui::ResizeDirection::East))
    );

    // Corner band: a native corner resize. (4,4) is in the NorthWest
    // corner band and in no button.
    assert_eq!(
        window_action_at(panel, egui::pos2(4.0, 4.0), img, &buttons),
        Some(WindowAction::BeginResize(egui::ResizeDirection::NorthWest))
    );
    // (495,12) is in the NorthEast corner band *and* over the Close
    // button (row 1) — the button wins, so no window action.
    assert_eq!(
        window_action_at(panel, egui::pos2(495.0, 12.0), img, &buttons),
        None,
        "a press in both a corner band and a button belongs to the button"
    );

    // Over the image: the canvas/squares handle it, not the window.
    assert_eq!(
        window_action_at(panel, egui::pos2(180.0, 200.0), img, &buttons),
        None
    );

    // Empty row-2 gap (between Save and Load, above the image): the only
    // place a left press still moves the whole window. The midpoint of
    // the Save–Load gap (38–60 at the default width — derived from the
    // layout, so the width-adaptive gap stays in the test).
    let gap_x = (rows.save.max.x + rows.load.min.x) / 2.0;
    assert_eq!(
        window_action_at(panel, egui::pos2(gap_x, 62.0), img, &buttons),
        Some(WindowAction::StartDrag)
    );
}
