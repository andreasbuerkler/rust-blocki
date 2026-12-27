use eframe::egui;

use crate::model::{IMG_SIZE, MAX_VIEW, MIN_VIEW, WORLD_MAX, WORLD_MIN};

/// `x` clamped to `[lo, hi]` without the panic `clamp` causes when the
/// bounds cross — which the per-aspect zoom limits (`view_width_limits`)
/// can do for extreme image aspects (wider than 32:1 or taller, where no
/// width satisfies both dimensions' limits at once). Then the result is
/// the closer bound (`x` itself when exactly halfway).
pub(crate) fn clampf(x: f32, lo: f32, hi: f32) -> f32 {
    if lo <= hi {
        x.clamp(lo, hi)
    } else {
        let d_lo = (x - lo).abs();
        let d_hi = (x - hi).abs();
        if d_lo < d_hi {
            lo
        } else if d_hi < d_lo {
            hi
        } else {
            x
        }
    }
}

/// Width limits of the view for an image aspect `a = img_h / img_w`.
///
/// The view always keeps the image's aspect ratio (uniform scale, no
/// distortion — see `fit_view_aspect`), so the zoom limits
/// `[MIN_VIEW, MAX_VIEW]` apply to *both* dimensions: with `w = view_w`
/// and `h = view_w · a`, we need `w ≥ MIN_VIEW` and `w·a ≥ MIN_VIEW`
/// (→ `w ≥ MIN_VIEW / a`) and `w ≤ MAX_VIEW` and `w·a ≤ MAX_VIEW`
/// (→ `w ≤ MAX_VIEW / a`). For `a = 1` this is exactly
/// `[MIN_VIEW, MAX_VIEW]` (the legacy behavior).
pub(crate) fn view_width_limits(a: f32) -> (f32, f32) {
    (MIN_VIEW.max(MIN_VIEW / a), MAX_VIEW.min(MAX_VIEW / a))
}

/// Enforce the aspect invariant: the view keeps the image area's aspect
/// ratio `a = img_h / img_w`, so the scale is uniform (a square in SVG
/// space renders as a square on screen — no distortion).
///
/// A window resize keeps the **zoom level** (SVG units per pixel)
/// constant: the view width scales with the relative change of the image
/// width, `w' = w · (W'/W)`, and the height follows the aspect,
/// `h' = w'·a` — since the old view was fitted to the old image aspect,
/// that also equals `h·(H'/H)`, so both axes keep the same scale. The
/// view's center is preserved. With `old_img == new_img` (no resize —
/// e.g. a freshly loaded view being aspect-corrected) the ratio is 1, so
/// this is a pure aspect fit with the zoom level unchanged, and it is a
/// no-op on an already-fitted view — safe to run every frame (the
/// caller's tolerance guards against floating-point noise). `old_img` is
/// the previous frame's image size (`App::img_size`); a degenerate
/// `old_img` (first frame) also means ratio 1. The width is clamped to
/// the per-aspect zoom limits (see [`view_width_limits`]) so both
/// dimensions stay inside `[MIN_VIEW, MAX_VIEW]`, and the view is
/// clamped into the placeable region (see [`clamp_view`]).
pub(crate) fn fit_view_aspect(
    view: egui::Rect,
    a: f32,
    old_img: egui::Vec2,
    new_img: egui::Vec2,
) -> egui::Rect {
    let (min_w, max_w) = view_width_limits(a);
    let ratio = if old_img.x > 0.0_f32 {
        new_img.x / old_img.x
    } else {
        1.0_f32
    };
    let w = clampf(view.width() * ratio, min_w, max_w);
    let h = w * a;
    clamp_view(egui::Rect::from_center_size(
        view.center(),
        egui::vec2(w, h),
    ))
}

/// Whether the view needs a re-fit (the aspect invariant in `show_svg`):
/// the image area's size changed by more than `0.5` px, or the view's
/// aspect no longer matches the image's aspect (within `1e-3` relative).
/// Both tolerances keep ordinary frames — no resize, already fitted — a
/// no-op (naive inequalities would chase floating-point/sub-pixel noise).
pub(crate) fn needs_refit(
    view: egui::Rect,
    aspect: f32,
    old_img: egui::Vec2,
    new_img: egui::Vec2,
) -> bool {
    let size_changed =
        (new_img.x - old_img.x).abs() > 0.5_f32 || (new_img.y - old_img.y).abs() > 0.5_f32;
    let aspect_wrong = (view.height() / view.width() - aspect).abs() > aspect * 1.0e-3_f32;
    size_changed || aspect_wrong
}

/// The reset view (double-click) for an image aspect `a = img_h / img_w`:
/// the whole 160×160 canvas, centered on (80, 80), as large as the zoom
/// limits allow — `w = min(max(160, 160/a), max_w)`, `h = w·a`, clamped
/// into the placeable region. For `a = 1` this is exactly the legacy
/// `0 0 160 160`; a wider image shows the canvas with horizontal margin,
/// a taller one with vertical margin.
pub(crate) fn reset_view(a: f32) -> egui::Rect {
    let (_min_w, max_w) = view_width_limits(a);
    let w = IMG_SIZE.max(IMG_SIZE / a).min(max_w);
    let h = w * a;
    clamp_view(egui::Rect::from_center_size(
        egui::pos2(IMG_SIZE / 2.0_f32, IMG_SIZE / 2.0_f32),
        egui::vec2(w, h),
    ))
}

/// `true` when `view` lies entirely inside `region` (both min + size rects).
pub(crate) fn view_inside(view: egui::Rect, region: egui::Rect) -> bool {
    region.contains_rect(view)
}

/// The raster is this many times the image size (applied in `render.rs`),
/// so a view cropped out of the rendered region carries this much
/// zoom-in headroom before the display would upsample the texture.
pub(crate) const RASTER_OVERSAMPLE: f32 = 2.0_f32;

/// `true` when `view` (inside `rendered`) has zoomed in past the
/// raster's headroom: `rendered` is more than `RASTER_OVERSAMPLE` times
/// `view` in any dimension, so the `RASTER_OVERSAMPLE`× raster of
/// `rendered`, displayed cropped to `view`, would be *upsampled* — the
/// image turns blurry (the classic zoom-out → zoom-in blur: the zoom-out
/// re-rasterized at the large region, and zooming back in only crops that
/// texture). Such a view triggers one re-raster at its own size,
/// restoring the full supersample. At exactly `RASTER_OVERSAMPLE` the
/// crop is 1:1 — still sharp — so the strict `>` keeps that a no-op (and
/// keeps the check from flapping right at the threshold).
pub(crate) fn view_past_zoom_in_headroom(view: egui::Rect, rendered: egui::Rect) -> bool {
    rendered.width() > RASTER_OVERSAMPLE * view.width()
        || rendered.height() > RASTER_OVERSAMPLE * view.height()
}

/// `true` when the rasterized texture must be rebuilt for `view` — the
/// pure geometry half of the rebuild decision the egui-side wrapper
/// (`ImageView::reraster_if_needed`) makes each frame:
///
/// - the view *left* the rendered region (a zoom-out, or a pan past its
///   edge) — `view_inside`;
/// - the view zoomed *in* past the raster's `RASTER_OVERSAMPLE`×
///   headroom (displaying the region's raster cropped to the view would
///   upsample it — the zoom-out → zoom-in blur) —
///   `view_past_zoom_in_headroom`;
/// - the raster size changed by more than `0.5` px in either axis (a
///   window resize; the tolerance keeps sub-pixel noise from
///   re-rastering every frame);
/// - the SVG content changed (a square added/moved/resized, the hover
///   hint changed — the caller's `content_dirty`).
///
/// The wrapper adds one disjunct this predicate cannot see:
/// `svg_texture.is_none()` — the first frame and the retry after a failed
/// raster (the failed texture was dropped) — which depends on the
/// texture's existence, not on the geometry.
pub(crate) fn needs_rebuild(
    rendered: egui::Rect,
    view: egui::Rect,
    tex_size: egui::Vec2,
    raster: egui::Vec2,
    content_dirty: bool,
) -> bool {
    !view_inside(view, rendered)
        || view_past_zoom_in_headroom(view, rendered)
        || (tex_size.x - raster.x).abs() > 0.5_f32
        || (tex_size.y - raster.y).abs() > 0.5_f32
        || content_dirty
}

/// Clamp a view (top-left `min` + size) so it lies entirely inside the
/// placeable region `[WORLD_MIN, WORLD_MAX]²` (the `MAX_VIEW`×`MAX_VIEW`
/// square centered on the `IMG_SIZE`×`IMG_SIZE` canvas — the region where
/// rectangles can be placed, see [`WORLD_MIN`]/[`WORLD_MAX`]).
///
/// The view's top-left corner may not go above/left of the region and its
/// bottom-right corner may not go below/right of it. Because the view size
/// is always ≤ `MAX_VIEW` (the zoom limit) the region is always at least
/// as large as the view, so the lower bound never exceeds the upper bound
/// and `max().min()` cannot panic. At maximum zoom-out the view is pinned
/// to exactly the region (panning becomes a no-op — the whole placeable
/// region is visible); zoomed in, the view may slide inside it.
pub(crate) fn clamp_view(view: egui::Rect) -> egui::Rect {
    let lo = WORLD_MIN;
    let hi_x = WORLD_MAX - view.width();
    let hi_y = WORLD_MAX - view.height();
    egui::Rect::from_min_size(
        egui::pos2(view.min.x.max(lo).min(hi_x), view.min.y.max(lo).min(hi_y)),
        egui::vec2(view.width(), view.height()),
    )
}

#[cfg(test)]
#[path = "../test/view_tests.rs"]
mod tests;
