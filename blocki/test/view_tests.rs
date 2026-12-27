//! Unit tests for the `view` module — the code under test is
//! [src/view.rs](../../src/view.rs).
//!
//! This file is not compiled on its own: it is pulled into the
//! crate as `crate::view::tests` by the `#[path]` declaration at
//! the end of `src/view.rs`, so `use super::*;` below still
//! reaches the module's private items.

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
fn view_past_zoom_in_headroom_marks_deep_zoom_ins() {
    // The headroom is the raster's 2× supersample:
    assert_eq!(RASTER_OVERSAMPLE, 2.0_f32);
    let rendered = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // Just rasterized (view == region): full supersample, no re-raster:
    assert!(!view_past_zoom_in_headroom(rendered, rendered));
    // Exactly 2× zoom-in (view half the region): the crop is 1:1 — still
    // sharp; the strict threshold keeps this a no-op:
    assert!(!view_past_zoom_in_headroom(
        egui::Rect::from_min_size(egui::pos2(40.0, 40.0), egui::vec2(80.0, 80.0)),
        rendered
    ));
    // Just past the headroom: the crop would upsample the texture —
    // re-raster:
    assert!(view_past_zoom_in_headroom(
        egui::Rect::from_min_size(egui::pos2(40.0, 40.0), egui::vec2(79.0, 79.0)),
        rendered
    ));
    // The reported bug: zoom out (a re-raster at the 640×640 region), then
    // zoom back in to the default 160×160 — 4× inside the region, deep in
    // upscaling territory without this guard:
    let zoomed_out =
        egui::Rect::from_min_size(egui::pos2(-240.0, -240.0), egui::vec2(640.0, 640.0));
    assert!(view_past_zoom_in_headroom(rendered, zoomed_out));
    // A zoom-out (view larger than the region) is not this guard's case —
    // `view_inside` handles that:
    assert!(!view_past_zoom_in_headroom(
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(180.0, 180.0)),
        rendered
    ));
    // Per-dimension: exactly 2× in both is still a no-op; one dimension
    // past the headroom is enough (rectangular images):
    let rendered_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(100.0, 60.0));
    assert!(!view_past_zoom_in_headroom(
        egui::Rect::from_min_size(egui::pos2(25.0, 15.0), egui::vec2(50.0, 30.0)),
        rendered_rect
    ));
    assert!(view_past_zoom_in_headroom(
        egui::Rect::from_min_size(egui::pos2(25.5, 15.0), egui::vec2(49.0, 30.0)),
        rendered_rect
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
        clamp_view(egui::Rect::from_min_size(
            egui::pos2(-300.0, -300.0),
            egui::vec2(640.0, 640.0)
        )),
        egui::Rect::from_min_size(egui::pos2(-240.0, -240.0), egui::vec2(640.0, 640.0))
    );
    assert_eq!(
        clamp_view(egui::Rect::from_min_size(
            egui::pos2(100.0, 500.0),
            egui::vec2(640.0, 640.0)
        )),
        egui::Rect::from_min_size(egui::pos2(-240.0, -240.0), egui::vec2(640.0, 640.0))
    );
    // A zoomed-in view may slide inside the region, but never outside it
    // (top-left ≥ region min, bottom-right ≤ region max):
    assert_eq!(
        clamp_view(egui::Rect::from_min_size(
            egui::pos2(-300.0, 390.0),
            egui::vec2(20.0, 20.0)
        )),
        egui::Rect::from_min_size(egui::pos2(-240.0, 380.0), egui::vec2(20.0, 20.0))
    );
    assert_eq!(
        clamp_view(egui::Rect::from_min_size(
            egui::pos2(399.0, -250.0),
            egui::vec2(20.0, 20.0)
        )),
        egui::Rect::from_min_size(egui::pos2(380.0, -240.0), egui::vec2(20.0, 20.0))
    );
    // A view already inside the region (e.g. the reset view) is
    // unchanged:
    assert_eq!(
        clamp_view(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(160.0, 160.0)
        )),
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
    let view = egui::Rect::from_min_size(
        egui::pos2(0.0_f32, 20.0_f32),
        egui::vec2(100.0_f32, 100.0_f32),
    );
    let aspect = 1.0_f32;
    let img = egui::vec2(340.0_f32, 340.0_f32);

    // Idle frame — same size, aspect already fitted: no re-fit:
    assert!(!needs_refit(view, aspect, img, img));
    // Uniform resize (same aspect, larger size): re-fit (keep zoom):
    assert!(needs_refit(
        view,
        aspect,
        img,
        egui::vec2(680.0_f32, 680.0_f32)
    ));
    // Shape change (aspect changed): re-fit:
    assert!(needs_refit(
        view,
        aspect,
        img,
        egui::vec2(680.0_f32, 340.0_f32)
    ));
    // Sub-pixel size change (within the 0.5 px tolerance) and a
    // matching aspect: no re-fit:
    assert!(!needs_refit(
        view,
        aspect,
        img,
        egui::vec2(340.4_f32, 340.0_f32)
    ));
    // Foreign-aspect view (e.g. freshly loaded) at the same size:
    // re-fit to correct the aspect:
    let foreign = egui::Rect::from_min_size(
        egui::pos2(0.0_f32, 0.0_f32),
        egui::vec2(200.0_f32, 100.0_f32),
    ); // aspect 0.5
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

#[test]
fn needs_rebuild_fires_on_each_of_the_four_conditions() {
    // Just rasterized: the texture covers `rendered`, at the current
    // `raster` size, with clean content:
    let rendered = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    let raster = egui::vec2(896.0, 816.0);
    let tex = raster;
    let view = egui::Rect::from_min_size(egui::pos2(40.0, 40.0), egui::vec2(80.0, 80.0));
    // Idle frame — the view is inside the rendered region, within the
    // 2× headroom, same raster size, no content change: no re-raster:
    assert!(!needs_rebuild(rendered, view, tex, raster, false));
    // 1. The view left the rendered region (a zoom-out, or a pan past
    // its edge):
    assert!(needs_rebuild(
        rendered,
        egui::Rect::from_min_size(egui::pos2(150.0, 0.0), egui::vec2(180.0, 180.0)),
        tex,
        raster,
        false
    ));
    // 2. The view zoomed in past the raster's 2× headroom (the crop
    // would upsample the texture):
    assert!(needs_rebuild(
        rendered,
        egui::Rect::from_min_size(egui::pos2(40.0, 40.0), egui::vec2(79.0, 79.0)),
        tex,
        raster,
        false
    ));
    // 3. The raster size changed by more than 0.5 px in either axis (a
    // window resize) — but not by 0.5 px exactly (the tolerance keeps
    // sub-pixel noise from re-rastering every frame):
    assert!(needs_rebuild(
        rendered,
        view,
        egui::vec2(897.0, 816.0),
        raster,
        false
    ));
    assert!(needs_rebuild(
        rendered,
        view,
        tex,
        egui::vec2(896.0, 817.0),
        false
    ));
    assert!(!needs_rebuild(
        rendered,
        view,
        egui::vec2(895.5, 816.0),
        raster,
        false
    ));
    // 4. The content changed (a square added/moved, the hint changed):
    assert!(needs_rebuild(rendered, view, tex, raster, true));
}
