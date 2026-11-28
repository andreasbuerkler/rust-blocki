//! Window layout geometry — the single source of truth for where the top
//! button row and the image sit in the panel. Shared by `buttons`
//! (`button_row`), `image_view` (`image_rect`, `show_svg`) and the window
//! hit tests: the button row spans y 10–38 (a 10 px outer margin and a
//! 10 px gap below it), the image starts at y 48 and keeps an 8 px
//! bottom margin.
//!
//! Constants are derived from the primitive ones, so the row height, the
//! row/image gap and the margins can only change in one place.

/// Outer margin around the button row (top and sides) and around the
/// image (left/right sides), in panel-relative px.
pub(crate) const MARGIN: f32 = 10.0_f32;

/// Height of the button row (px): every button is 28 px tall.
pub(crate) const ROW_HEIGHT: f32 = 28.0_f32;

/// Vertical gap between the bottom of the button row and the top of the
/// image (px).
pub(crate) const ROW_IMAGE_GAP: f32 = 10.0_f32;

/// Bottom margin of the image (px).
pub(crate) const BOTTOM_MARGIN: f32 = 8.0_f32;

/// Top edge of the button row (panel-relative y): the outer margin.
pub(crate) const ROW_TOP: f32 = MARGIN;

/// Bottom edge of the button row (y 38): the top edge plus the row height.
pub(crate) const ROW_BOTTOM: f32 = ROW_TOP + ROW_HEIGHT;

/// Top edge of the image (y 48): the button row plus the gap below it —
/// the image never overlaps the row.
pub(crate) const IMAGE_TOP: f32 = ROW_BOTTOM + ROW_IMAGE_GAP;
