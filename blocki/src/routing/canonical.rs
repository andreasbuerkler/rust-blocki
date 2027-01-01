//! The scene's canonical representation (rule 10): the input quantization
//! onto the file format's grid ([`quantize_squares`]) and the pure-geometry
//! rect/line order keys the routing order, the port slots and the repair
//! tie-breaks compare — a relabeling of the ids ties only true twins, and
//! every line is canonicalized to one orientation before routing
//! ([`canonical_orientations`]).
//! The canonical pipeline description lives in [`super`]'s header.

use eframe::egui;

use crate::file_io::round2;
use crate::model::{Line, Rectangle};

/// Quantize every square's center and size onto the grid precision the
/// file format stores: the geometry a load rebuilds from the saved file.
/// Computed exactly the way the metadata writer and reader round-trip it
/// — the writer emits [`round2`] of
/// `r.rect().min.x`/`r.rect().width()` (f64 arithmetic, 2 decimals), the
/// reader rebuilds `center = x̂ + ŵ/2` (f32 arithmetic) from those values
/// (the reader's `parse_rectangles`) — so the quantized scene is
/// **bit-identical** to the loaded one.
///
/// The router quantizes its input this way ([`super::route_all`]), so the
/// display always routes the scene the save file describes: a drag's
/// sub-`0.01` f32 accumulation (which moves a rectangle by up to ~0.005
/// units around a stored value) can never flip the routing into another
/// basin, and the picture matches the reloaded one at every placement.
/// The quantization is idempotent on loaded scenes (their rounded values
/// are fixed points of the round-trip).
pub(crate) fn quantize_squares(squares: &[Rectangle]) -> Vec<Rectangle> {
    squares
        .iter()
        .map(|r| {
            let rect = r.rect();
            // The writer's `round2` (f64) then the reader's `as f32`
            // cast — the exact stored geometry, see [`round2`].
            let w = round2(rect.width() as f64) as f32;
            let h = round2(rect.height() as f64) as f32;
            Rectangle {
                center: egui::pos2(
                    round2(rect.min.x as f64) as f32 + w / 2.0,
                    round2(rect.min.y as f64) as f32 + h / 2.0,
                ),
                size: egui::vec2(w, h),
                ..*r
            }
        })
        .collect()
}

/// A rect's pure-geometry order key: center (top-to-bottom, then
/// left-to-right), then size. The tuple [`rect_order`] and the routing
/// order / slot / repair tie-breaks compare — a relabeling of line ids
/// ties only true twins (the same endpoint rects), so it only ever
/// swaps which physical line fills which slot (the picture, the set of
/// drawn segments, is invariant).
pub(crate) type RectKey = (f32, f32, f32, f32);

/// The maximal [`RectKey`] — the "no such rect" sentinel the tie-break
/// keys fall back to for a line whose endpoint rect is missing.
pub(crate) const NO_RECT_KEY: RectKey = (f32::MAX, f32::MAX, f32::MAX, f32::MAX);

pub(crate) fn rect_geom_key(r: &Rectangle) -> RectKey {
    (r.center.y, r.center.x, r.size.y, r.size.x)
}

/// The [`RectKey`] of the rectangle `id` in `squares` — [`NO_RECT_KEY`]
/// when no rectangle carries the id (the linear-find read the order-key
/// builders share).
pub(crate) fn rect_geom_of(squares: &[Rectangle], id: u32) -> RectKey {
    squares
        .iter()
        .find(|r| r.id == id)
        .map_or(NO_RECT_KEY, rect_geom_key)
}

pub(crate) fn key_cmp(a: &RectKey, b: &RectKey) -> std::cmp::Ordering {
    a.0
        .total_cmp(&b.0)
        .then(a.1.total_cmp(&b.1))
        .then(a.2.total_cmp(&b.2))
        .then(a.3.total_cmp(&b.3))
}

/// The order of two lines' geometry keys ((from-rect, to-rect) each):
/// the relabeling-invariant line discriminator (rule 10).
pub(crate) fn line_key_cmp(a: &(RectKey, RectKey), b: &(RectKey, RectKey)) -> std::cmp::Ordering {
    key_cmp(&a.0, &b.0).then(key_cmp(&a.1, &b.1))
}

/// The canonical rect order (rule 10): top-to-bottom, then left-to-
/// right, then by size, and finally by id. A pure function of the
/// rect's **geometry** — the id is only the last resort for degenerate
/// identical-geometry rects; the color is never read (colors must not
/// affect routing).
fn rect_order(a: &Rectangle, b: &Rectangle) -> std::cmp::Ordering {
    key_cmp(&rect_geom_key(a), &rect_geom_key(b)).then(a.id.cmp(&b.id))
}

/// The canonical orientations of the lines (rule 10): every line's
/// `from` is the endpoint rect that comes first in [`rect_order`].
/// The router's tie-breaks (the A* state order, the centering, the
/// slot sort) are **not** reversal-symmetric, so a line flipped in
/// the input would otherwise route a mirror-image route — one
/// canonical orientation per line removes that variance at the root:
/// flipping a line's direction in the input routes the same picture.
/// The orientation is a function of the endpoint rects' geometry only
/// (line id and colors are never read; a degenerate identical-geometry
/// rect pair falls back to the rect id). A line whose endpoint rect is
/// missing keeps its orientation (it is skipped anyway). The output
/// preserves the input order and the line ids.
pub(crate) fn canonical_orientations(squares: &[Rectangle], lines: &[Line]) -> Vec<Line> {
    lines
        .iter()
        .map(|l| {
            let ra = squares.iter().find(|r| r.id == l.from);
            let rb = squares.iter().find(|r| r.id == l.to);
            match (ra, rb) {
                (Some(a), Some(b)) if rect_order(b, a) == std::cmp::Ordering::Less => Line {
                    id: l.id,
                    from: l.to,
                    to: l.from,
                    color: l.color,
                },
                _ => *l,
            }
        })
        .collect()
}
