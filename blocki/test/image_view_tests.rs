//! Unit tests for the `image_view` module — the code under test is
//! [src/image_view/mod.rs](../../src/image_view/mod.rs).
//!
//! This file is not compiled on its own: it is pulled into the
//! crate as `crate::image_view::tests` by the `#[path]` declaration at
//! the end of `src/image_view/mod.rs`, so `use super::*;` below still
//! reaches the module's private items.
//!
//! (The document's tests — the pre-rolled placement side and the line
//! bookkeeping — live in [document_tests.rs](document_tests.rs), next
//! to the `document` module they test. The `image_view::tools`
//! submodule's tests — the Delete tool's line hit test and the
//! non-Select cleanup invariants — live in
//! [tools_tests.rs](tools_tests.rs). The `primary_really_held` gate
//! tests — the Add tool's "is the primary button really held" decision
//! that hides the placement ghost — live in
//! [input_tests.rs](input_tests.rs) with the gate in the `input`
//! module.)
//!
//! These tests pin the `apply_load` id contract — after a load that
//! skipped a malformed entry, the next Add must not collide with an
//! existing id — and the `image_rect` layout (margins and the 10 px
//! floor).

use super::*;

/// The seeded `ImageView` the tools tests share (declared `pub(crate)`
/// for `tools_tests.rs` — the `sample_rectangle` pattern in `model`).
pub(crate) fn image() -> ImageView {
    ImageView::from_seed(0x9E37_79B9_7F4A_7C15_u64)
}

#[test]
fn apply_load_after_a_partial_load_keeps_ids_unique() {
    // A saved file (strict schema) with a malformed rectangle entry in
    // the middle (non-positive width — the parser still skips it
    // defensively): after `apply_load`, the next Add must not collide
    // with an existing id. (The old index-based reassignment gave the
    // kept squares ids [1, 3] while `apply_load` set `next_id = 3`, so
    // the new square would have shared id 3 with the second one —
    // Delete would have removed both.)
    // The fixture stamps the current format version (the crate
    // `version` in Cargo.toml — the single source of truth) so it
    // never rots with a bump:
    let svg = r##"<svg><metadata>{
        "format": "squares-svg",
        "version": "__VERSION__",
        "generator": "blocki",
        "viewBox": [0, 0, 160, 160],
        "canvas": {"width": 160, "height": 160},
        "rectangles": [
            {"id": 5, "shape": "rect", "x": 70,  "y": 70,  "width": 20, "height": 20, "rx": 0, "fill": "#ff7a59", "stroke": "#e06b4e", "stroke-width": 1},
            {"id": 6, "shape": "rect", "x": 30,  "y": 30,  "width": 0,  "height": 20, "rx": 0, "fill": "#5ee191", "stroke": "#4bc57d", "stroke-width": 1},
            {"id": 8, "shape": "rect", "x": 110, "y": 110, "width": 20, "height": 20, "rx": 0, "fill": "#7db9ff", "stroke": "#6ba9ea", "stroke-width": 1}
        ],
        "lines": []
    }</metadata></svg>"##
    .replace("__VERSION__", &crate::file_io::file_format_version_string());
    let (squares, lines, view) = crate::file_io::parse_saved_svg(&svg).unwrap();
    let mut image = image();
    image.apply_load(squares, lines, view);
    // the two kept squares are ids 1..2, so the next id is 3:
    assert_eq!(
        image.doc.squares.iter().map(|s| s.id).collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert_eq!(image.doc.add.next_id, 3);
    // and the next placement really gets a fresh id:
    image.doc.add_square_at(
        egui::pos2(20.0, 20.0),
        egui::Color32::from_rgb(255, 214, 90),
    );
    let ids: Vec<u32> = image.doc.squares.iter().map(|s| s.id).collect();
    assert_eq!(ids, vec![1, 2, 3]);
    assert_eq!(
        ids.len(),
        ids.iter().collect::<std::collections::HashSet<_>>().len(),
        "ids must stay unique"
    );
}

#[test]
fn image_rect_fits_the_window_with_margins() {
    // The default 508×464 window → the 488×370 rect at (10,86):
    assert_eq!(
        image_rect(508.0_f32, 464.0_f32),
        egui::Rect::from_min_max(egui::pos2(10.0, 86.0), egui::pos2(498.0, 456.0))
    );
    // The image follows the window's shape (rectangular, not square) —
    // width and height are limited independently:
    let r = image_rect(760.0_f32, 396.0_f32);
    assert_eq!(r.size(), egui::vec2(740.0, 302.0));
    let r = image_rect(360.0_f32, 796.0_f32);
    assert_eq!(r.size(), egui::vec2(340.0, 702.0));
    // Margins: 10 px left/right, 86 px top (two button rows), 8 px bottom:
    let r = image_rect(500.0_f32, 800.0_f32);
    assert_eq!(r.left_top(), egui::pos2(10.0, 86.0));
    assert_eq!(r.right_bottom(), egui::pos2(490.0, 792.0));
    // Each dimension is floored at 10 px:
    let r = image_rect(20.0_f32, 20.0_f32);
    assert!(r.width() >= 10.0_f32 && r.height() >= 10.0_f32);
}

/// Rule 16's simplicity check, local to this file (the router keeps its
/// own copy, [`crate::routing`'s `path_self_clear`], private): the
/// router's segments are all axis-aligned, so two of them share a point
/// exactly when their closed bounding boxes meet — and **adjacent**
/// segments may share only their common endpoint (a collinear overlap of
/// positive length, the doubling back, is illegal there too).
fn route_is_simple(path: &[egui::Pos2]) -> bool {
    let n = path.len();
    if n < 2 {
        return true;
    }
    for i in 0..n - 1 {
        for j in i + 1..n - 1 {
            let (p, q) = (path[i], path[i + 1]);
            let (r, s) = (path[j], path[j + 1]);
            let meet = p.x.min(q.x) <= r.x.max(s.x)
                && r.x.min(s.x) <= p.x.max(q.x)
                && p.y.min(q.y) <= r.y.max(s.y)
                && r.y.min(s.y) <= p.y.max(q.y);
            if !meet {
                continue; // the segments do not share a point
            }
            if j != i + 1 {
                return false; // non-adjacent segments touching/crossing
            }
            // Adjacent: illegal only on a collinear overlap of positive
            // length (the shared endpoint is the bend itself).
            let collinear_h = (p.y - q.y).abs() < f32::EPSILON
                && (r.y - s.y).abs() < f32::EPSILON
                && (p.y - r.y).abs() < f32::EPSILON;
            let collinear_v = (p.x - q.x).abs() < f32::EPSILON
                && (r.x - s.x).abs() < f32::EPSILON
                && (p.x - r.x).abs() < f32::EPSILON;
            let overlap = if collinear_h {
                p.x.min(q.x).max(r.x.min(s.x)) < p.x.max(q.x).min(r.x.max(s.x))
            } else if collinear_v {
                p.y.min(q.y).max(r.y.min(s.y)) < p.y.max(q.y).min(r.y.max(s.y))
            } else {
                false
            };
            if overlap {
                return false;
            }
        }
    }
    true
}

#[test]
fn the_route_cache_reuses_one_routing_per_geometry() {
    // The route cache (the routing performance work): the hover hit
    // tests and the re-raster share one `route_all` per document
    // geometry — a frame whose geometry did not change must not touch
    // the router at all (the `routing::stats` counters: zero
    // route_pass calls on the hit), and any geometry change re-routes
    // exactly once.
    let mut image = image();
    image.doc.squares.push(Rectangle {
        id: 1,
        center: egui::pos2(60.0, 60.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image.doc.squares.push(Rectangle {
        id: 2,
        center: egui::pos2(100.0, 60.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image
        .doc
        .add_line(1, 2, egui::Color32::from_rgb(214, 214, 214));
    // The first query routes (and caches):
    crate::routing::stats::reset();
    let first = image.routed_lines();
    let (passes, _, _) = crate::routing::stats::get();
    assert!(passes > 0, "the first routed_lines must route");
    // Rule 16: the cached routes are simple — the cache hands out the
    // router's output untouched, and the router never emits a
    // self-crossing route:
    for r in &first {
        if let Some(path) = &r.path {
            assert!(
                route_is_simple(path),
                "line {}'s cached route is not simple (rule 16): {path:?}",
                r.id
            );
        }
    }
    // The hit: unchanged geometry reuses the cache — zero routing work:
    for _ in 0..5 {
        crate::routing::stats::reset();
        let hit = image.routed_lines();
        let (passes, lines, astars) = crate::routing::stats::get();
        assert_eq!(
            (passes, lines, astars),
            (0, 0, 0),
            "a cache hit must not touch the router"
        );
        assert_eq!(hit, first, "the cached routes must be identical");
    }
    // A geometry change (a drag move) invalidates and re-routes once:
    image.doc.squares[0].center += egui::vec2(1.0, 0.0);
    crate::routing::stats::reset();
    let moved = image.routed_lines();
    let (passes, _, _) = crate::routing::stats::get();
    assert!(passes > 0, "a geometry change must re-route");
    assert_ne!(moved, first);
    // …and the new geometry is cached too:
    crate::routing::stats::reset();
    let _ = image.routed_lines();
    let (passes, _, _) = crate::routing::stats::get();
    assert_eq!(passes, 0);
    // A pure recolor KEEPS the cache — rule 10 (REQUIREMENTS.md): the
    // routing never reads the colors, every diagram with the same
    // placement and connections looks the same — so the key (the
    // quantized geometry only: the rects' geometry and the lines'
    // (id, from, to) pairs) is unchanged and the routes are the cached
    // ones, with zero router work. (The old key compared the whole
    // squares/lines vectors field-by-field and over-invalidated on a
    // recolor on purpose — "exactness over cleverness"; the user
    // approved flipping this.) Both a rect and a line recolor:
    assert!(image.doc.set_square_color(1, egui::Color32::GREEN));
    assert!(image.doc.set_line_color(1, egui::Color32::BLUE));
    crate::routing::stats::reset();
    let recolored = image.routed_lines();
    let (passes, lines, astars) = crate::routing::stats::get();
    assert_eq!(
        (passes, lines, astars),
        (0, 0, 0),
        "a pure recolor must keep the cache (rule 10 — the routing never reads the colors)"
    );
    assert_eq!(recolored, moved, "the recolor must not change the routes");
}

#[test]
fn the_route_cache_hits_on_sub_quantization_motion() {
    // The drag's sub-precision f32 accumulation: moving a rect below the
    // file format's 0.01 grid changes nothing the routing reads — the
    // cache key is the **quantized** geometry (route_key quantizes the
    // scene exactly the way route_all does: min.x 50.0 → 50.004 →
    // round2 → 50.0), so the cache hits, the router is untouched, and
    // the routes are the cached ones (a re-route would quantize the
    // moved rect back onto the same grid points and produce them).
    let mut image = image();
    image.doc.squares.push(Rectangle {
        id: 1,
        center: egui::pos2(60.0, 60.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image.doc.squares.push(Rectangle {
        id: 2,
        center: egui::pos2(100.0, 60.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    });
    image
        .doc
        .add_line(1, 2, egui::Color32::from_rgb(214, 214, 214));
    // The first query routes (and caches):
    let first = image.routed_lines();
    // A 0.004-unit move (< 0.01): cache hit, zero routing work,
    // identical routes:
    image.doc.squares[0].center += egui::vec2(0.004, 0.0);
    crate::routing::stats::reset();
    let hit = image.routed_lines();
    let (passes, lines, astars) = crate::routing::stats::get();
    assert_eq!(
        (passes, lines, astars),
        (0, 0, 0),
        "a sub-quantization move must keep the cache"
    );
    assert_eq!(hit, first, "the cached routes must be identical");
    // The wobble stays inside the grid cell (back and forth — every
    // position rounds onto the same 50.0 grid point):
    image.doc.squares[0].center += egui::vec2(-0.004, 0.0);
    image.doc.squares[0].center += egui::vec2(0.004, 0.0);
    crate::routing::stats::reset();
    let hit2 = image.routed_lines();
    let (passes, _, _) = crate::routing::stats::get();
    assert_eq!(passes, 0, "the wobble inside the cell must keep the cache");
    assert_eq!(hit2, first);
    // A 1.0-unit move crosses the grid: re-routes (the existing
    // behavior — the geometry the routing reads really changed):
    image.doc.squares[0].center += egui::vec2(1.0, 0.0);
    crate::routing::stats::reset();
    let moved = image.routed_lines();
    let (passes, _, _) = crate::routing::stats::get();
    assert!(passes > 0, "a grid-crossing move must re-route");
    assert_ne!(moved, first);
}

#[test]
fn the_route_cache_drag_steps_never_drift_from_a_fresh_route_all() {
    // The anti-drift guard for the incremental route cache: a
    // two-component scene, a rect of the first component dragged in
    // small steps over several frames — sub-quantization wobbles (the
    // quantized-geometry key absorbs them: zero router work) and
    // grid-crossing moves (the driver re-runs). At EVERY step the
    // incrementally cached result — `routed_lines`, the single consumer
    // entry point — must be bit-identical to a fresh `route_all` on the
    // same geometry: the reuse is exact because `route_component_with_report` is a
    // pure function of its effective inputs, and the cached and the
    // plain paths share one implementation (`route_all_impl`).
    let mut image = image();
    // Component A (the dragged one): rects 1 and 2, line 1 between
    // them; component B, far away (the 120-unit gap): rects 3 and 4,
    // line 2 between them. Two-decimal fixed points (the quantization
    // invariant); A's connection the longer one, so B routes first.
    for (id, x) in [(1_u32, 60.0_f32), (2, 100.0), (3, 220.0), (4, 300.0)] {
        image.doc.squares.push(Rectangle {
            id,
            center: egui::pos2(x, 60.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(255, 122, 89),
        });
    }
    image.doc.add_line(1, 2, egui::Color32::from_rgb(214, 214, 214));
    image.doc.add_line(3, 4, egui::Color32::from_rgb(214, 214, 214));
    // Frame 0: the first route fills the cache.
    let base = image.routed_lines();
    assert_eq!(
        base,
        crate::routing::route_all(&image.doc.squares, &image.doc.lines)
    );
    // The drag: wobble inside the 60.0 grid cell, then grid-crossing
    // jumps and the way back. Every step's delta and the work it must
    // cost — rect 1's quantized center walks 60.0 → 60.0 → 60.0 → 60.5
    // → 60.0 → 60.0 → 61.0 → 61.0 → 60.0 (the f32 positions land
    // nowhere near a rounding boundary), and a step costs zero router
    // work exactly when the quantized geometry is the cached one.
    let steps = [
        (0.004_f32, true),
        (-0.004, true),
        (0.004, true),
        (0.5, false),
        (-0.5, false),
        (-0.004, true),
        (1.0, false),
        (0.004, true),
        (-1.0, false),
    ];
    for (i, (dx, must_be_free)) in steps.iter().enumerate() {
        image.doc.squares[0].center += egui::vec2(*dx, 0.0);
        crate::routing::stats::reset();
        let cached = image.routed_lines();
        let (passes, lines, astars) = crate::routing::stats::get();
        // The anti-drift guard: the incrementally cached result is
        // bit-identical to a fresh `route_all` on the same geometry.
        // (The fresh run happens after the stats read — its work does
        // not pollute the check.)
        let fresh = crate::routing::route_all(&image.doc.squares, &image.doc.lines);
        assert_eq!(
            cached, fresh,
            "drag step {i} (dx {dx}): the cached routes drifted from a fresh route_all"
        );
        if *must_be_free {
            assert_eq!(
                (passes, lines, astars),
                (0, 0, 0),
                "drag step {i} (dx {dx}): the quantized geometry is unchanged — the router must stay untouched"
            );
        } else {
            assert!(
                passes > 0,
                "drag step {i} (dx {dx}): the grid crossing must re-route"
            );
        }
    }
    // The closing anchor: the drag ended back in the 60.0 cell — the
    // routes are the baseline's again (the quantized geometry is the
    // baseline's, so the routing is the baseline's).
    assert_eq!(
        image.routed_lines(),
        base,
        "back at the baseline geometry, the routes must be the baseline's"
    );
}
