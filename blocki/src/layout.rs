//! Window layout geometry — the single source of truth for where the two
//! top button rows and the image sit in the panel. Shared by `buttons`
//! (`button_rows`), `image_view` (`image_rect`, `show_svg`) and the window
//! hit tests: row 1 (the window controls, top right) spans y 10–38, row 2
//! (the main buttons) spans y 48–76 — a 10 px outer margin, a 10 px gap
//! between the rows and a 10 px gap below the last row — and the image
//! starts at y 86 and keeps an 8 px bottom margin.
//!
//! Constants are derived from the primitive ones, so the row height, the
//! row gaps and the margins can only change in one place.

/// Outer margin around the button rows (top and sides) and around the
/// image (left/right sides), in panel-relative px.
pub(crate) const MARGIN: f32 = 10.0_f32;

/// Height of each button row (px): every button is 28 px tall.
pub(crate) const ROW_HEIGHT: f32 = 28.0_f32;

/// Vertical gap between the two button rows (px).
pub(crate) const ROW_GAP: f32 = 10.0_f32;

/// Vertical gap between the bottom of row 2 and the top of the image (px).
pub(crate) const ROW_IMAGE_GAP: f32 = 10.0_f32;

/// Bottom margin of the image (px).
pub(crate) const BOTTOM_MARGIN: f32 = 8.0_f32;

/// Top edge of row 1 (the window controls, top right): the outer margin.
pub(crate) const ROW_TOP: f32 = MARGIN;

/// Bottom edge of row 1 (y 38): the top edge plus the row height.
pub(crate) const ROW_1_BOTTOM: f32 = ROW_TOP + ROW_HEIGHT;

/// Top edge of row 2 (the main buttons): row 1 plus the gap between rows.
pub(crate) const ROW_2_TOP: f32 = ROW_1_BOTTOM + ROW_GAP;

/// Bottom edge of row 2 (y 76): the top edge plus the row height.
pub(crate) const ROW_2_BOTTOM: f32 = ROW_2_TOP + ROW_HEIGHT;

/// Top edge of the image (y 86): row 2 plus the gap below it — the image
/// never overlaps the rows.
pub(crate) const IMAGE_TOP: f32 = ROW_2_BOTTOM + ROW_IMAGE_GAP;
