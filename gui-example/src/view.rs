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
pub(crate) fn fit_view_aspect(view: egui::Rect, a: f32, old_img: egui::Vec2, new_img: egui::Vec2) -> egui::Rect {
    let (min_w, max_w) = view_width_limits(a);
    let ratio = if old_img.x > 0.0_f32 { new_img.x / old_img.x } else { 1.0_f32 };
    let w = clampf(view.width() * ratio, min_w, max_w);
    let h = w * a;
    clamp_view(egui::Rect::from_center_size(view.center(), egui::vec2(w, h)))
}

/// Whether the view needs a re-fit (the aspect invariant in `show_svg`):
/// the image area's size changed by more than `0.5` px, or the view's
/// aspect no longer matches the image's aspect (within `1e-3` relative).
/// Both tolerances keep ordinary frames — no resize, already fitted — a
/// no-op (naive inequalities would chase floating-point/sub-pixel noise).
pub(crate) fn needs_refit(view: egui::Rect, aspect: f32, old_img: egui::Vec2, new_img: egui::Vec2) -> bool {
    let size_changed = (new_img.x - old_img.x).abs() > 0.5_f32
        || (new_img.y - old_img.y).abs() > 0.5_f32;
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
mod tests {
    use super::*;

    #[test]
    fn view_inside_checks() {
        assert!(view_inside(
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0))
        ));
        assert!(view_inside(
            egui::Rect::from_min_size(egui::pos2(40.0, 40.0), egui::vec2(80.0, 80.0)),
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0))
        ));
        assert!(!view_inside(
            egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(180.0, 180.0)),
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0))
        ));
        assert!(!view_inside(
            egui::Rect::from_min_size(egui::pos2(-1.0, 0.0), egui::vec2(100.0, 100.0)),
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0))
        ));
    }

    #[test]
    fn pan_and_zoom_are_limited_to_the_placeable_region() {
        // The placeable region is [WORLD_MIN, WORLD_MAX]² = [-240, 400]² —
        // a 640×640 square centered on the 160×160 canvas:
        assert_eq!(WORLD_MIN, -240.0_f32);
        assert_eq!(WORLD_MAX, 400.0_f32);
        // Compile-time invariants: the region contains the canvas (where
        // new squares are added), the view limits are ordered, and at
        // maximum zoom-out the view is exactly the region:
        const {
            assert!(WORLD_MIN < 0.0);
            assert!(WORLD_MAX > IMG_SIZE);
            assert!(MIN_VIEW < MAX_VIEW);
            assert!(MAX_VIEW == WORLD_MAX - WORLD_MIN);
        }
        // At maximum zoom-out the view is pinned to exactly the region
        // (panning is a no-op — the whole placeable region is visible):
        assert_eq!(
            clamp_view(egui::Rect::from_min_size(egui::pos2(-300.0, -300.0), egui::vec2(640.0, 640.0))),
            egui::Rect::from_min_size(egui::pos2(-240.0, -240.0), egui::vec2(640.0, 640.0))
        );
        assert_eq!(
            clamp_view(egui::Rect::from_min_size(egui::pos2(100.0, 500.0), egui::vec2(640.0, 640.0))),
            egui::Rect::from_min_size(egui::pos2(-240.0, -240.0), egui::vec2(640.0, 640.0))
        );
        // A zoomed-in view may slide inside the region, but never outside it
        // (top-left ≥ region min, bottom-right ≤ region max):
        assert_eq!(
            clamp_view(egui::Rect::from_min_size(egui::pos2(-300.0, 390.0), egui::vec2(20.0, 20.0))),
            egui::Rect::from_min_size(egui::pos2(-240.0, 380.0), egui::vec2(20.0, 20.0))
        );
        assert_eq!(
            clamp_view(egui::Rect::from_min_size(egui::pos2(399.0, -250.0), egui::vec2(20.0, 20.0))),
            egui::Rect::from_min_size(egui::pos2(380.0, -240.0), egui::vec2(20.0, 20.0))
        );
        // A view already inside the region (e.g. the reset view) is
        // unchanged:
        assert_eq!(
            clamp_view(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0))),
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0))
        );
    }

    #[test]
    fn clampf_clamps_and_survives_crossing_bounds() {
        assert_eq!(clampf(5.0, 0.0, 10.0), 5.0);
        assert_eq!(clampf(-1.0, 0.0, 10.0), 0.0);
        assert_eq!(clampf(11.0, 0.0, 10.0), 10.0);
        // Crossing bounds (extreme image aspects) must not panic — the
        // closer bound wins (the midpoint itself stays put):
        assert_eq!(clampf(5.0, 10.0, 0.0), 5.0);
        assert_eq!(clampf(1.0, 10.0, 0.0), 0.0);
        assert_eq!(clampf(9.0, 10.0, 0.0), 10.0);
    }

    #[test]
    fn view_width_limits_respect_both_dimensions() {
        // Aspect 1: the legacy limits:
        assert_eq!(view_width_limits(1.0_f32), (MIN_VIEW, MAX_VIEW));
        // Wide image (a = 0.5): the height w·a must stay ≥ MIN_VIEW → the
        // width minimum doubles; the width maximum stays MAX_VIEW (height
        // 320 ≤ MAX_VIEW):
        let (lo, hi) = view_width_limits(0.5_f32);
        assert_eq!((lo, hi), (40.0_f32, 640.0_f32));
        assert!(lo * 0.5_f32 >= MIN_VIEW && hi * 0.5_f32 <= MAX_VIEW);
        // Tall image (a = 2): the height w·2 must stay ≤ MAX_VIEW → the
        // width maximum halves; the width minimum stays MIN_VIEW (height
        // 40 ≥ MIN_VIEW):
        let (lo, hi) = view_width_limits(2.0_f32);
        assert_eq!((lo, hi), (20.0_f32, 320.0_f32));
        assert!(lo * 2.0_f32 >= MIN_VIEW && hi * 2.0_f32 <= MAX_VIEW);
    }

    #[test]
    fn fit_view_aspect_keeps_the_zoom_level_across_resizes() {
        // No resize (old == new), aspect already fitted: exact no-op:
        assert_eq!(
            fit_view_aspect(
                egui::Rect::from_min_size(egui::pos2(0.0, 20.0), egui::vec2(100.0, 100.0)),
                1.0_f32,
                egui::vec2(340.0, 340.0),
                egui::vec2(340.0, 340.0)
            ),
            egui::Rect::from_min_size(egui::pos2(0.0, 20.0), egui::vec2(100.0, 100.0))
        );
        // No resize but a foreign aspect (e.g. a freshly loaded view):
        // the aspect is fitted, the zoom level (100 units / 680 px) and
        // the center (50, 70) are preserved:
        let v = fit_view_aspect(
            egui::Rect::from_min_size(egui::pos2(0.0, 20.0), egui::vec2(100.0, 100.0)),
            0.5_f32,
            egui::vec2(680.0, 340.0),
            egui::vec2(680.0, 340.0),
        );
        assert!((v.width() - 100.0).abs() < 1e-6);
        assert!((v.height() - 50.0).abs() < 1e-6);
        let center = v.center();
        assert!((center.x - 50.0).abs() < 1e-6);
        assert!((center.y - 70.0).abs() < 1e-6);
        // Window resize square → wide (a: 1 → 0.5): the zoom level
        // (100/340 units per px) is kept — the view doubles its width,
        // the height follows the aspect — and the center (50, 70) stays:
        let v = fit_view_aspect(
            egui::Rect::from_min_size(egui::pos2(0.0, 20.0), egui::vec2(100.0, 100.0)),
            0.5_f32,
            egui::vec2(340.0, 340.0),
            egui::vec2(680.0, 340.0),
        );
        assert!((v.width() - 200.0).abs() < 1e-6);
        assert!((v.height() - 100.0).abs() < 1e-6);
        assert!((v.width() / 680.0 - 100.0 / 340.0).abs() < 1e-9); // zoom kept
        let center = v.center();
        assert!((center.x - 50.0).abs() < 1e-6);
        assert!((center.y - 70.0).abs() < 1e-6);
        // And back (a: 0.5 → 1): the zoom level is kept again, so the
        // original view is restored:
        let v = fit_view_aspect(
            v,
            1.0_f32,
            egui::vec2(680.0, 340.0),
            egui::vec2(340.0, 340.0),
        );
        assert!((v.min.x - 0.0).abs() < 1e-6);
        assert!((v.min.y - 20.0).abs() < 1e-6);
        assert!((v.width() - 100.0).abs() < 1e-6);
        assert!((v.height() - 100.0).abs() < 1e-6);
        // The zoom limits still apply after a resize:
        let v = fit_view_aspect(
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 640.0)),
            0.5_f32,
            egui::vec2(340.0, 340.0),
            egui::vec2(680.0, 340.0),
        );
        assert!((v.width() - 640.0).abs() < 1e-6); // clamped to the width limit
        assert!((v.height() - 320.0).abs() < 1e-6);
        assert!(v.height() >= MIN_VIEW && v.height() <= MAX_VIEW);
    }

    #[test]
    fn needs_refit_fires_on_size_or_aspect_change_but_not_on_idle_frames() {
        // A fitted square view (aspect 1.0) and a square image (aspect 1.0):
        let view = egui::Rect::from_min_size(egui::pos2(0.0_f32, 20.0_f32), egui::vec2(100.0_f32, 100.0_f32));
        let aspect = 1.0_f32;
        let img = egui::vec2(340.0_f32, 340.0_f32);

        // Idle frame — same size, aspect already fitted: no re-fit:
        assert!(!needs_refit(view, aspect, img, img));
        // Uniform resize (same aspect, larger size): re-fit (keep zoom):
        assert!(needs_refit(view, aspect, img, egui::vec2(680.0_f32, 680.0_f32)));
        // Shape change (aspect changed): re-fit:
        assert!(needs_refit(view, aspect, img, egui::vec2(680.0_f32, 340.0_f32)));
        // Sub-pixel size change (within the 0.5 px tolerance) and a
        // matching aspect: no re-fit:
        assert!(!needs_refit(view, aspect, img, egui::vec2(340.4_f32, 340.0_f32)));
        // Foreign-aspect view (e.g. freshly loaded) at the same size:
        // re-fit to correct the aspect:
        let foreign = egui::Rect::from_min_size(egui::pos2(0.0_f32, 0.0_f32), egui::vec2(200.0_f32, 100.0_f32)); // aspect 0.5
        assert!(needs_refit(foreign, aspect, img, img));
    }

    #[test]
    fn reset_view_shows_the_whole_canvas_centered() {
        // Aspect 1 → exactly the legacy reset view:
        assert_eq!(
            reset_view(1.0_f32),
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(IMG_SIZE, IMG_SIZE))
        );
        // Wide image (a = 0.5): the canvas needs w ≥ 320 (h = w·0.5 ≥ 160),
        // centered on (80,80):
        assert_eq!(
            reset_view(0.5_f32),
            egui::Rect::from_min_size(egui::pos2(-80.0, 0.0), egui::vec2(320.0, 160.0))
        );
        // Tall image (a = 2): the canvas needs h ≥ 320 → w = 160:
        assert_eq!(
            reset_view(2.0_f32),
            egui::Rect::from_min_size(egui::pos2(0.0, -80.0), egui::vec2(160.0, 320.0))
        );
        // For moderate aspects the whole canvas is visible, and every reset
        // view respects the per-aspect zoom limits:
        for a in [0.25_f32, 0.5_f32, 1.0_f32, 2.0_f32, 4.0_f32] {
            let v = reset_view(a);
            assert!(v.min.x <= 0.0_f32 && v.min.y <= 0.0_f32);
            assert!(v.max.x >= IMG_SIZE && v.max.y >= IMG_SIZE);
            let (min_w, max_w) = view_width_limits(a);
            assert!(v.width() >= min_w - 1e-6 && v.width() <= max_w + 1e-6);
        }
    }
}
