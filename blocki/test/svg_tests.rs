//! Unit tests for the `svg` module — the code under test is
//! [src/svg.rs](../../src/svg.rs).
//!
//! This file is not compiled on its own: it is pulled into the
//! crate as `crate::svg::tests` by the `#[path]` declaration at
//! the end of `src/svg.rs`, so `use super::*;` below still
//! reaches the module's private items.

use super::*;
use crate::model::tests::sample_rectangle;

#[test]
fn empty_svg_render_has_grid_only() {
    let svg = build_screen_svg(
        &[],
        &[],
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
        egui::vec2(1280.0, 1280.0),
        ScreenAids::default(),
        None,
    );
    assert!(svg.starts_with(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1280\" height=\"1280\" viewBox=\"0.00 0.00 160.00 160.00\">"
    ));
    // grid lines: minor every 10 units, major every 50 units:
    assert!(svg.contains("M10.00 0.00L10.00 160.00"));
    assert!(svg.contains("M50.00 0.00L50.00 160.00"));
    assert!(!svg.contains("ff7a59")); // no square colors yet
    assert!(svg.ends_with("</svg>"));
    // the grid extends beyond the 160×160 canvas, following the view:
    let svg = build_screen_svg(
        &[],
        &[],
        egui::Rect::from_min_size(egui::pos2(200.0, 200.0), egui::vec2(100.0, 100.0)),
        egui::vec2(640.0, 640.0),
        ScreenAids::default(),
        None,
    );
    assert!(svg.contains("M210.00 200.00L210.00 300.00"));
}

#[test]
fn svg_hint_highlights_the_hovered_square() {
    // sq1 at (70,70)–(90,90); sq2 at (110,110)–(130,130):
    let squares = [
        sample_rectangle(1),
        Rectangle {
            id: 2,
            center: egui::pos2(120.0, 120.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(255, 122, 89),
        },
    ];
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    let base = r##"<rect x="70.00" y="70.00" width="20.00" height="20.00" rx="3" fill="#ff7a59" stroke="#b32e0d" stroke-width="0.8"/>"##;
    // view 160 × raster 640 → 2 screen px per SVG unit (the 2×
    // oversample) — the 5-px highlight margin and radius are 2.5 SVG units:
    let hl = r##"<rect x="67.50" y="67.50" width="25.00" height="25.00" rx="2.50" fill="#808080" fill-opacity="0.50"/>"##;
    // no hint → the square's own color + its derived outline (30%
    // darker), no highlight lines at all:
    let svg = build_screen_svg(
        &squares,
        &[],
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids::default(),
        None,
    );
    assert!(svg.contains(base));
    assert!(!svg.contains(hl));
    // an edge hint (bottom edge of sq2, at (110,130)–(130,130))
    // highlights *only the selected edge* — a bar straddling it and
    // extending 2.5 SVG units (= 5 screen px) beyond both endpoints —
    // not the whole square:
    let svg = build_screen_svg(
        &squares,
        &[],
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids {
            hint: Some(RectangleHint {
                id: 2,
                edges: Edges {
                    bottom: true,
                    ..Edges::NONE
                },
            }),
            ..Default::default()
        },
        None,
    );
    assert!(svg.contains(base));
    assert!(!svg.contains(hl));
    assert!(svg.contains(
        r##"<rect x="107.50" y="127.50" width="25.00" height="5.00" rx="2.50" fill="#808080" fill-opacity="0.50"/>"##
    ));
    // a corner hint (top + left of sq1, at (70,70)–(90,90)) → one bar
    // per selected edge — and still no whole-square highlight:
    let svg = build_screen_svg(
        &squares,
        &[],
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids {
            hint: Some(RectangleHint {
                id: 1,
                edges: Edges {
                    top: true,
                    left: true,
                    ..Edges::NONE
                },
            }),
            ..Default::default()
        },
        None,
    );
    assert!(svg.contains(base));
    assert!(!svg.contains(hl));
    // top bar: x 67.5–92.5, y 67.5–72.5:
    assert!(svg.contains(
        r##"<rect x="67.50" y="67.50" width="25.00" height="5.00" rx="2.50" fill="#808080" fill-opacity="0.50"/>"##
    ));
    // left bar: x 67.5–72.5, y 67.5–92.5:
    assert!(svg.contains(
        r##"<rect x="67.50" y="67.50" width="5.00" height="25.00" rx="2.50" fill="#808080" fill-opacity="0.50"/>"##
    ));
    // hovering → the square keeps its own fill and outline (derived
    // from its own fill) — the shared hover highlight is drawn right
    // after the square's <rect>, i.e. on top:
    let svg = build_screen_svg(
        &squares,
        &[],
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids {
            hint: Some(RectangleHint {
                id: 1,
                edges: Edges::NONE,
            }),
            ..Default::default()
        },
        None,
    );
    assert!(svg.contains(base));
    assert!(svg.contains(hl));
    assert!(svg.find(base).is_some_and(|i| i < svg.find(hl).unwrap()));
    // the saved file never carries the hint (a screen aid):
    let saved = crate::file_io::build_save_svg(&squares, &[], view, egui::vec2(640.0, 640.0), None);
    assert!(saved.contains(base));
    assert!(!saved.contains("808080"));
}

#[test]
fn add_preview_ghosts_the_placement_at_50_percent_opacity() {
    let squares = [sample_rectangle(1)];
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // The ghost of the square a click would place: centered at
    // (40, 60), side 24.0 (any concrete side — the ghost draws exactly
    // the side it is given; the app passes the pre-rolled
    // `next_square_side`, the same size the click will place), in the
    // color the click will get:
    let side: f32 = 24.0;
    let preview = Rectangle {
        id: 0,
        center: egui::pos2(40.0, 60.0),
        size: egui::vec2(side, side),
        color: egui::Color32::from_rgb(125, 185, 255),
    };
    let svg = build_screen_svg(
        &squares,
        &[],
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids {
            preview: Some(preview),
            ..Default::default()
        },
        None,
    );
    // the ghost: the same rx as a real square and its derived outline
    // (30% darker than the ghost fill), but 50% fill + stroke opacity
    // and a dashed outline — 40 − 12 = 28.00 etc.:
    assert!(svg.contains(
        r##"<rect x="28.00" y="48.00" width="24.00" height="24.00" rx="3" fill="#7db9ff" fill-opacity="0.50" stroke="#316db3" stroke-opacity="0.50" stroke-width="0.8" stroke-dasharray="4 3"/>"##
    ));
    // the ghost renders *after* the squares (on top):
    assert!(
        svg.find(r##"fill="#ff7a59"##)
            .is_some_and(|i| i < svg.find("fill-opacity").unwrap())
    );
    // no preview → no ghost:
    let svg = build_screen_svg(
        &squares,
        &[],
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids::default(),
        None,
    );
    assert!(!svg.contains("fill-opacity"));
    assert!(!svg.contains("stroke-dasharray"));
    // the saved file never carries the preview (a screen aid):
    let saved = crate::file_io::build_save_svg(&squares, &[], view, egui::vec2(640.0, 640.0), None);
    assert!(!saved.contains("fill-opacity"));
    assert!(!saved.contains("stroke-dasharray"));
}

#[test]
fn placed_lines_connect_the_facing_edges_below_the_squares() {
    // two squares with distinct centers: sq1 at (80, 80), sq2 at
    // (120, 120) — `sample_rectangle(2)` would reuse sq1's center,
    // so the second one is defined explicitly:
    let squares = [
        sample_rectangle(1),
        Rectangle {
            id: 2,
            center: egui::pos2(120.0, 120.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(94, 225, 145),
        },
    ];
    let lines = [Line {
        id: 1,
        from: 1,
        to: 2,
        color: egui::Color32::from_rgb(214, 214, 214),
    }];
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    let svg = build_screen_svg(
        &squares,
        &lines,
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids::default(),
        None,
    );
    // The diagonal pair is routed orthogonally: rule 13 picks the
    // one-bend L over the tied two-bend Z's — out of sq1's right
    // edge, east to sq2's stub column (x = 120 — clear of both
    // inflated bands), into sq2's top edge. The centering pass has no
    // slide for an L (its corner the ports fix), but the corner
    // happens to sit at the halfway point of the 60-unit path (30):
    // the route comes out centered anyway:
    assert!(svg.contains(
        r##"<polyline points="90.00,80.00 120.00,80.00 120.00,110.00" fill="none" stroke="#d6d6d6" stroke-width="0.8"/>"##
    ));
    // below the squares: the line comes before the first <rect>:
    assert!(
        svg.find("<polyline")
            .is_some_and(|i| i < svg.find("<rect").unwrap())
    );
}

#[test]
fn lines_sharing_a_square_edge_render_spaced_along_it() {
    // sq1 at (80, 80) — x 70..90, y 70..90 — with sq2 (120, 70) and
    // sq3 (120, 90) to its right: both lines land on sq1's right edge
    // (x = 90, length 20). Two lines on the edge → slots at 1/3 and
    // 2/3 of its length (spacing 20 / (2 + 1)), ordered by the other
    // endpoint's position along the edge (sq2, the higher one, first):
    let squares = [
        sample_rectangle(1),
        Rectangle {
            id: 2,
            center: egui::pos2(120.0, 70.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(94, 225, 145),
        },
        Rectangle {
            id: 3,
            center: egui::pos2(120.0, 90.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(125, 185, 255),
        },
    ];
    let lines = [
        Line {
            id: 1,
            from: 1,
            to: 2,
            color: egui::Color32::from_rgb(214, 214, 214),
        },
        Line {
            id: 2,
            from: 1,
            to: 3,
            color: egui::Color32::from_rgb(214, 214, 214),
        },
    ];
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    let svg = build_screen_svg(
        &squares,
        &lines,
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids::default(),
        None,
    );
    // The ports on sq1's right edge stay at the even slots (76.67 /
    // 83.33 — not stacked on the midpoint 80; the 6.67 spacing keeps
    // the pair clear under rule 5's 5-unit minimum anyway); the routes
    // then bend toward the facing edges of sq2/sq3. The recorded change
    // (v0.3.31 — rule 14 fixes the stub at the 5-unit minimum,
    // `STUB = RECT_CLEARANCE`: the tips move back from x 100 to
    // 95 / 105 and no longer coincide): the Z routes' vertical column
    // is a free slide between the two tips again — the centering pass
    // (rule 8) sets each column so the halfway point of the 26.67 walk
    // lands exactly on a bend: line 1's at 103.33 (6.67 + 6.67 =
    // 13.33 = half the walk), line 2's mirrored at 96.67:
    assert!(svg.contains(
        r##"<polyline points="110.00,70.00 103.33,70.00 103.33,76.67 90.00,76.67" fill="none" stroke="#d6d6d6" stroke-width="0.8"/>"##
    ));
    assert!(svg.contains(
        r##"<polyline points="90.00,83.33 96.67,83.33 96.67,90.00 110.00,90.00" fill="none" stroke="#d6d6d6" stroke-width="0.8"/>"##
    ));
}

#[test]
fn the_delete_line_hint_highlights_the_hovered_line() {
    // sq1 at (80, 80), sq2 at (120, 120), sq3 at (40, 120) — three
    // distinct endpoints so the two lines differ:
    let squares = [
        sample_rectangle(1),
        Rectangle {
            id: 2,
            center: egui::pos2(120.0, 120.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(94, 225, 145),
        },
        Rectangle {
            id: 3,
            center: egui::pos2(40.0, 120.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(125, 185, 255),
        },
    ];
    let lines = [
        Line {
            id: 1,
            from: 1,
            to: 2,
            color: egui::Color32::from_rgb(214, 214, 214),
        },
        Line {
            id: 2,
            from: 1,
            to: 3,
            color: egui::Color32::from_rgb(214, 214, 214),
        },
    ];
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // view 160 × raster 640 → 2 screen px per SVG unit (the 2×
    // oversample) — the 5-px highlight margin is 2.5 SVG units. The
    // line highlight: a transparent round-capped `<polyline>` along the
    // hovered line's routed points, widened by the same margin on each
    // side → stroke width 2 × 2.5 = 5.0. Both lines exit sq1's bottom
    // edge — the two connected lines sit at the canonical 1/3 and 2/3
    // slots (76.67 / 83.33) — and rule 13 gives each a one-bend L over
    // the tied two-bend Z's: down the stub column to the other
    // square's center band, then over into its facing side-edge
    // midpoint (the corner the ports fix, so the route stands
    // uncentered — fewest bends outranks the shaping preference):
    let hl = r##"<polyline points="83.33,90.00 83.33,120.00 110.00,120.00" fill="none" stroke="#808080" stroke-opacity="0.50" stroke-width="5.0" stroke-linecap="round" stroke-linejoin="round"/>"##;
    // no hint → both lines at the default stroke and width, no
    // highlight:
    let svg = build_screen_svg(
        &squares,
        &lines,
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids::default(),
        None,
    );
    assert!(svg.contains(
        r##"<polyline points="83.33,90.00 83.33,120.00 110.00,120.00" fill="none" stroke="#d6d6d6" stroke-width="0.8"/>"##
    ));
    assert!(svg.contains(
        r##"<polyline points="76.67,90.00 76.67,120.00 50.00,120.00" fill="none" stroke="#d6d6d6" stroke-width="0.8"/>"##
    ));
    assert!(!svg.contains(hl));
    // a hint on line 1 → the line keeps its own color and width — the
    // shared hover highlight follows the routed line, drawn after the
    // squares (on top), the other line is untouched:
    let svg = build_screen_svg(
        &squares,
        &lines,
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids {
            line_hint: Some(1),
            ..Default::default()
        },
        None,
    );
    assert!(svg.contains(
        r##"<polyline points="83.33,90.00 83.33,120.00 110.00,120.00" fill="none" stroke="#d6d6d6" stroke-width="0.8"/>"##
    ));
    assert!(svg.contains(
        r##"<polyline points="76.67,90.00 76.67,120.00 50.00,120.00" fill="none" stroke="#d6d6d6" stroke-width="0.8"/>"##
    ));
    assert!(svg.contains(hl));
    // on top of every square: the highlight comes after the last
    // square's `<rect>` in the document:
    assert!(
        svg.rfind("<rect")
            .is_some_and(|i| i < svg.find(hl).unwrap())
    );
    // a hint on a non-existent line id highlights nothing:
    let svg = build_screen_svg(
        &squares,
        &lines,
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids {
            line_hint: Some(99),
            ..Default::default()
        },
        None,
    );
    assert!(!svg.contains("808080"));
    // the saved file never carries the line hint (a screen aid):
    let saved = crate::file_io::build_save_svg(&squares, &lines, view, egui::vec2(640.0, 640.0), None);
    assert!(saved.contains(
        r##"<polyline points="83.33,90.00 83.33,120.00 110.00,120.00" fill="none" stroke="#d6d6d6" stroke-width="0.8"/>"##
    ));
    assert!(!saved.contains("808080"));
}

#[test]
fn a_placed_line_keeps_its_color_and_the_hint_highlights_along_it() {
    // sq1 at (80, 80), sq2 at (120, 120) — the same pair as
    // `placed_lines_connect_the_facing_edges_below_the_squares`, but the
    // line carries a non-default color (80, 200, 220 → #50c8dc):
    let squares = [
        sample_rectangle(1),
        Rectangle {
            id: 2,
            center: egui::pos2(120.0, 120.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(94, 225, 145),
        },
    ];
    let lines = [Line {
        id: 1,
        from: 1,
        to: 2,
        color: egui::Color32::from_rgb(80, 200, 220),
    }];
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // view 160 × raster 640 → 2 screen px per SVG unit (the 2×
    // oversample) — the 5-px highlight margin is 2.5 SVG units; the
    // line highlight is a transparent round-capped `<polyline>` along
    // the hovered line's routed points, widened by the same margin on
    // each side → stroke width 5.0:
    let hl = r##"<polyline points="90.00,80.00 120.00,80.00 120.00,110.00" fill="none" stroke="#808080" stroke-opacity="0.50" stroke-width="5.0" stroke-linecap="round" stroke-linejoin="round"/>"##;
    let line = r##"<polyline points="90.00,80.00 120.00,80.00 120.00,110.00" fill="none" stroke="#50c8dc" stroke-width="0.8"/>"##;
    // the line renders in its own color at the default width, no
    // highlight:
    let svg = build_screen_svg(
        &squares,
        &lines,
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids::default(),
        None,
    );
    assert!(svg.contains(line));
    assert!(!svg.contains(hl));
    // hovering (the Delete/Color tool's line hint) highlights *along*
    // the line — the line itself keeps its own color and width:
    let svg = build_screen_svg(
        &squares,
        &lines,
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids {
            line_hint: Some(1),
            ..Default::default()
        },
        None,
    );
    assert!(svg.contains(line));
    assert!(svg.contains(hl));
    // on top of every square: the highlight comes after the last
    // square's `<rect>` in the document:
    assert!(
        svg.rfind("<rect")
            .is_some_and(|i| i < svg.find(hl).unwrap())
    );
    // the saved file carries the line's own color (it is part of the
    // image, not a screen aid):
    let saved = crate::file_io::build_save_svg(&squares, &lines, view, egui::vec2(640.0, 640.0), None);
    assert!(saved.contains(line));
    assert!(!saved.contains("808080"));
}

#[test]
fn a_line_with_a_missing_endpoint_is_skipped() {
    let squares = [sample_rectangle(1)];
    // sq2 (id 2) is not in the list → the line must not render:
    let lines = [Line {
        id: 1,
        from: 1,
        to: 2,
        color: egui::Color32::from_rgb(214, 214, 214),
    }];
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    let svg = build_screen_svg(
        &squares,
        &lines,
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids::default(),
        None,
    );
    assert!(svg.find("<line").is_none());
    assert!(!svg.contains("d6d6d6"));
}

#[test]
fn the_line_tool_pending_and_preview_render_like_screen_aids() {
    let squares = [
        sample_rectangle(1), // center (80, 80)
        Rectangle {
            id: 2,
            center: egui::pos2(120.0, 120.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(94, 225, 145),
        }, // center (120, 120)
    ];
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // pending square 1 + the live preview between 1 and 2:
    let svg = build_screen_svg(
        &squares,
        &[],
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids {
            pending: Some(1),
            preview_line: Some((1, 2, egui::Color32::from_rgb(214, 214, 214))),
            ..Default::default()
        },
        None,
    );
    // the dashed 50%-opacity preview polyline — the candidate routed
    // through the same router as the placed lines (the diagonal pair:
    // rule 13's one-bend L — out of sq1's right edge, east into
    // sq2's stub column, down to sq2's top edge):
    assert!(svg.contains(
        r##"<polyline points="90.00,80.00 120.00,80.00 120.00,110.00" fill="none" stroke="#d6d6d6" stroke-opacity="0.50" stroke-width="0.8" stroke-dasharray="4 3"/>"##
    ));
    // on top of everything: the (only) preview line comes after the
    // last <rect>:
    assert!(
        svg.rfind("<polyline")
            .is_some_and(|i| i > svg.rfind("<rect").unwrap())
    );
    // the pending square is filled with the pending-endpoint highlight
    // (FILL_PENDING)…
    assert!(svg.contains(
        r##"<rect x="70.00" y="70.00" width="20.00" height="20.00" rx="3" fill="#2563eb" stroke="#b32e0d" stroke-width="0.8"/>"##
    ));
    // …and the other square keeps its own fill (and its derived
    // outline):
    assert!(svg.contains(
        r##"<rect x="110.00" y="110.00" width="20.00" height="20.00" rx="3" fill="#5ee191" stroke="#129545" stroke-width="0.8"/>"##
    ));
}

#[test]
fn outline_color_is_30_percent_darker_or_lighter() {
    // 30% darker: each channel 76.5 (30% of the 0–255 range) down:
    assert_eq!(
        outline_color(egui::Color32::from_rgb(0x9C, 0xAF, 0xB7)),
        egui::Color32::from_rgb(0x50, 0x63, 0x6B) // Cool Steel
    );
    assert_eq!(
        outline_color(egui::Color32::from_rgb(0xEB, 0xEB, 0xEB)),
        egui::Color32::from_rgb(0x9F, 0x9F, 0x9F) // Platinum
    );
    assert_eq!(
        outline_color(egui::Color32::from_rgb(255, 122, 89)),
        egui::Color32::from_rgb(179, 46, 13) // the `sample_rectangle` fixture
    );
    // 30% darker not possible (a channel under the 76.5 step would
    // fall below 0) → 30% lighter instead — Carbon Black's case
    // (31 + 76.5 → 108), and any fill carried over from older saved
    // files:
    assert_eq!(
        outline_color(egui::Color32::from_rgb(0x1F, 0x1F, 0x1F)),
        egui::Color32::from_rgb(108, 108, 108) // Carbon Black
    );
    assert_eq!(
        outline_color(egui::Color32::BLACK),
        egui::Color32::from_rgb(77, 77, 77)
    );
    // the outline always differs from the fill — for every color a
    // rectangle can have:
    for c in crate::model::COLOR_CHOICES {
        assert_ne!(
            outline_color(c),
            c,
            "the outline must be visible against its fill"
        );
    }
}

#[test]
fn an_unroutable_line_renders_as_a_dashed_center_to_center_line() {
    // b (100, 100) walled in by four rectangles whose bands overlap
    // every stub of b → the router finds no feasible route for any edge
    // pair → the line renders as the dashed fallback: a straight
    // <line> between the two rectangle centers, below the squares:
    let squares = [
        Rectangle {
            id: 1,
            center: egui::pos2(40.0, 100.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(235, 235, 235),
        },
        Rectangle {
            id: 2,
            center: egui::pos2(100.0, 100.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(94, 225, 145),
        },
        Rectangle {
            id: 3,
            center: egui::pos2(81.5, 100.0),
            size: egui::vec2(7.0, 44.0),
            color: egui::Color32::from_rgb(125, 185, 255),
        },
        Rectangle {
            id: 4,
            center: egui::pos2(118.5, 100.0),
            size: egui::vec2(7.0, 44.0),
            color: egui::Color32::from_rgb(125, 185, 255),
        },
        Rectangle {
            id: 5,
            center: egui::pos2(100.0, 81.5),
            size: egui::vec2(44.0, 7.0),
            color: egui::Color32::from_rgb(125, 185, 255),
        },
        Rectangle {
            id: 6,
            center: egui::pos2(100.0, 118.5),
            size: egui::vec2(44.0, 7.0),
            color: egui::Color32::from_rgb(125, 185, 255),
        },
    ];
    let lines = [Line {
        id: 1,
        from: 1,
        to: 2,
        color: egui::Color32::from_rgb(214, 214, 214),
    }];
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    let svg = build_screen_svg(
        &squares,
        &lines,
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids::default(),
        None,
    );
    // the dashed center-to-center fallback, in the line's color:
    assert!(svg.contains(
        r##"<line x1="40.00" y1="100.00" x2="100.00" y2="100.00" stroke="#d6d6d6" stroke-width="0.8" stroke-dasharray="4 3"/>"##
    ));
    // below the squares (like every placed line):
    assert!(
        svg.find("<line")
            .is_some_and(|i| i < svg.find("<rect").unwrap())
    );
}

#[test]
fn selection_highlights_selected_squares_and_skips_unselected_ones() {
    // sq1 at (70,70)–(90,90); sq2 at (110,110)–(130,130):
    let squares = [
        sample_rectangle(1),
        Rectangle {
            id: 2,
            center: egui::pos2(120.0, 120.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(94, 225, 145),
        },
    ];
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // view 160 × raster 640 → 2 screen px per SVG unit (the 2×
    // oversample) — the 5-px highlight margin and radius are 2.5 SVG
    // units, so a selected square's whole-square cue is the same one
    // the center hover draws: expanded by 2.5 on each side:
    let hl1 = r##"<rect x="67.50" y="67.50" width="25.00" height="25.00" rx="2.50" fill="#808080" fill-opacity="0.50"/>"##;
    // sq1 selected, sq2 not:
    let svg = build_screen_svg(
        &squares,
        &[],
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids {
            selection: Selection {
                rects: vec![1],
                lines: vec![],
            },
            ..Default::default()
        },
        None,
    );
    assert!(svg.contains(hl1));
    // the unselected square gets no cue — exactly one highlight in
    // the whole picture:
    assert!(!svg.contains(
        r##"<rect x="107.50" y="107.50" width="25.00" height="25.00" rx="2.50" fill="#808080" fill-opacity="0.50"/>"##
    ));
    assert_eq!(svg.matches("808080").count(), 1);
    // on top of the squares: the highlight comes after the last
    // square's `<rect>` (sq2's — the highlight is itself a `<rect>`,
    // so the last square is located by its own fragment):
    assert!(svg.contains(
        r##"<rect x="110.00" y="110.00" width="20.00" height="20.00" rx="3" fill="#5ee191" stroke="#129545" stroke-width="0.8"/>"##
    ));
    assert!(
        svg.find(r##"fill="#5ee191""##)
            .is_some_and(|i| i < svg.find(hl1).unwrap())
    );
    // an empty selection highlights nothing:
    let svg = build_screen_svg(
        &squares,
        &[],
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids::default(),
        None,
    );
    assert!(!svg.contains("808080"));
}

#[test]
fn selection_highlights_selected_lines_along_their_routed_points() {
    // the same scene as `the_delete_line_hint_highlights_the_hovered_line`:
    // sq1 at (80, 80), sq2 at (120, 120), sq3 at (40, 120); line 1
    // (1→2) and line 2 (1→3) both exit sq1's bottom edge:
    let squares = [
        sample_rectangle(1),
        Rectangle {
            id: 2,
            center: egui::pos2(120.0, 120.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(94, 225, 145),
        },
        Rectangle {
            id: 3,
            center: egui::pos2(40.0, 120.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(125, 185, 255),
        },
    ];
    let lines = [
        Line {
            id: 1,
            from: 1,
            to: 2,
            color: egui::Color32::from_rgb(214, 214, 214),
        },
        Line {
            id: 2,
            from: 1,
            to: 3,
            color: egui::Color32::from_rgb(214, 214, 214),
        },
    ];
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // view 160 × raster 640 → the 5-px highlight margin is 2.5 SVG
    // units → the line cue's stroke width 2 × 2.5 = 5.0. The cues
    // follow each line's routed points (the same one-bend L routes
    // the delete hint test pins):
    let hl1 = r##"<polyline points="83.33,90.00 83.33,120.00 110.00,120.00" fill="none" stroke="#808080" stroke-opacity="0.50" stroke-width="5.0" stroke-linecap="round" stroke-linejoin="round"/>"##;
    let hl2 = r##"<polyline points="76.67,90.00 76.67,120.00 50.00,120.00" fill="none" stroke="#808080" stroke-opacity="0.50" stroke-width="5.0" stroke-linecap="round" stroke-linejoin="round"/>"##;
    // line 1 selected, line 2 not — both lines keep their own color:
    let svg = build_screen_svg(
        &squares,
        &lines,
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids {
            selection: Selection {
                rects: vec![],
                lines: vec![1],
            },
            ..Default::default()
        },
        None,
    );
    assert!(svg.contains(hl1));
    assert!(!svg.contains(hl2));
    assert_eq!(svg.matches("808080").count(), 1);
    // on top of every square: the cue comes after the last `<rect>`:
    assert!(
        svg.rfind("<rect").is_some_and(|i| i < svg.find(hl1).unwrap())
    );
    // a selection naming a line that does not exist highlights
    // nothing:
    let svg = build_screen_svg(
        &squares,
        &lines,
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids {
            selection: Selection {
                rects: vec![],
                lines: vec![99],
            },
            ..Default::default()
        },
        None,
    );
    assert!(!svg.contains("808080"));
    // a selected line with a missing endpoint is skipped (there is no
    // center to draw the fallback highlight to):
    let lines = [Line {
        id: 1,
        from: 1,
        to: 99,
        color: egui::Color32::from_rgb(214, 214, 214),
    }];
    let squares = [sample_rectangle(1)];
    let svg = build_screen_svg(
        &squares,
        &lines,
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids {
            selection: Selection {
                rects: vec![],
                lines: vec![1],
            },
            ..Default::default()
        },
        None,
    );
    assert!(!svg.contains("808080"));
}

#[test]
fn a_selected_unroutable_line_is_highlighted_along_its_fallback_segment() {
    // the walled-in scene of
    // `an_unroutable_line_renders_as_a_dashed_center_to_center_line`:
    // line 1 (1→2) has no feasible route:
    let squares = [
        Rectangle {
            id: 1,
            center: egui::pos2(40.0, 100.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(235, 235, 235),
        },
        Rectangle {
            id: 2,
            center: egui::pos2(100.0, 100.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(94, 225, 145),
        },
        Rectangle {
            id: 3,
            center: egui::pos2(81.5, 100.0),
            size: egui::vec2(7.0, 44.0),
            color: egui::Color32::from_rgb(125, 185, 255),
        },
        Rectangle {
            id: 4,
            center: egui::pos2(118.5, 100.0),
            size: egui::vec2(7.0, 44.0),
            color: egui::Color32::from_rgb(125, 185, 255),
        },
        Rectangle {
            id: 5,
            center: egui::pos2(100.0, 81.5),
            size: egui::vec2(44.0, 7.0),
            color: egui::Color32::from_rgb(125, 185, 255),
        },
        Rectangle {
            id: 6,
            center: egui::pos2(100.0, 118.5),
            size: egui::vec2(44.0, 7.0),
            color: egui::Color32::from_rgb(125, 185, 255),
        },
    ];
    let lines = [Line {
        id: 1,
        from: 1,
        to: 2,
        color: egui::Color32::from_rgb(214, 214, 214),
    }];
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    let svg = build_screen_svg(
        &squares,
        &lines,
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids {
            selection: Selection {
                rects: vec![],
                lines: vec![1],
            },
            ..Default::default()
        },
        None,
    );
    // the line itself: the dashed center-to-center fallback:
    assert!(svg.contains(
        r##"<line x1="40.00" y1="100.00" x2="100.00" y2="100.00" stroke="#d6d6d6" stroke-width="0.8" stroke-dasharray="4 3"/>"##
    ));
    // the selection cue mirrors the line's own fallback geometry —
    // the straight segment between the two centers (the same
    // resolution the line hint uses):
    assert!(svg.contains(
        r##"<polyline points="40.00,100.00 100.00,100.00" fill="none" stroke="#808080" stroke-opacity="0.50" stroke-width="5.0" stroke-linecap="round" stroke-linejoin="round"/>"##
    ));
}

#[test]
fn the_marquee_draws_a_dashed_translucent_rect() {
    let squares = [sample_rectangle(1)];
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // view 160 × raster 640 → 2 screen px per SVG unit (the 2×
    // oversample): the 4-px dash, 2-px gap and 1.5-px stroke width
    // (`MARQUEE_*_PX`) are 2.00 / 1.00 / 0.75 SVG units. A drag from
    // (30, 40) to (70, 90):
    let marquee = egui::Rect::from_min_max(egui::pos2(30.0, 40.0), egui::pos2(70.0, 90.0));
    let svg = build_screen_svg(
        &squares,
        &[],
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids {
            marquee: Some(marquee),
            ..Default::default()
        },
        None,
    );
    // the rubber band: no fill, the hover-highlight grey at 50%, the
    // converted dash/gap/width:
    let band = r##"<rect x="30.00" y="40.00" width="40.00" height="50.00" fill="none" stroke="#808080" stroke-opacity="0.50" stroke-width="0.75" stroke-dasharray="2.00 1.00"/>"##;
    assert!(svg.contains(band));
    // an up-left drag — the two corners swapped — normalizes
    // defensively to the same band:
    let svg = build_screen_svg(
        &squares,
        &[],
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids {
            marquee: Some(egui::Rect::from_min_max(
                egui::pos2(70.0, 90.0),
                egui::pos2(30.0, 40.0),
            )),
            ..Default::default()
        },
        None,
    );
    assert!(svg.contains(band));
    // no drag in progress → no band:
    let svg = build_screen_svg(
        &squares,
        &[],
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids::default(),
        None,
    );
    assert!(!svg.contains("stroke-dasharray"));
}

#[test]
fn the_paste_ghost_draws_a_translucent_rect_per_ghost_square() {
    let squares = [sample_rectangle(1)];
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // two ghosts at their final positions (the caller computes them
    // from the clipboard — provisional id 0, the rects keep size and
    // color):
    let ghosts = vec![
        Rectangle {
            id: 0,
            center: egui::pos2(40.0, 60.0),
            size: egui::vec2(24.0, 24.0),
            color: egui::Color32::from_rgb(125, 185, 255),
        },
        Rectangle {
            id: 0,
            center: egui::pos2(100.0, 40.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(94, 225, 145),
        },
    ];
    let svg = build_screen_svg(
        &squares,
        &[],
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids {
            paste_ghost: Some(ghosts),
            ..Default::default()
        },
        None,
    );
    // one translucent rect per ghost: the ghost's own fill and its
    // fill-derived outline (R2), both at 50% opacity, rx like a real
    // square (40 − 12 = 28.00 etc.):
    assert!(svg.contains(
        r##"<rect x="28.00" y="48.00" width="24.00" height="24.00" rx="3" fill="#7db9ff" fill-opacity="0.50" stroke="#316db3" stroke-opacity="0.50" stroke-width="0.8"/>"##
    ));
    assert!(svg.contains(
        r##"<rect x="90.00" y="30.00" width="20.00" height="20.00" rx="3" fill="#5ee191" fill-opacity="0.50" stroke="#129545" stroke-opacity="0.50" stroke-width="0.8"/>"##
    ));
    // exactly two ghost rects (the placed square carries no opacity):
    assert_eq!(svg.matches("fill-opacity").count(), 2);
    // after the placed squares (on top):
    assert!(
        svg.find(r##"fill="#ff7a59""##)
            .is_some_and(|i| i < svg.find("fill-opacity").unwrap())
    );
    // not in paste mode → no ghosts:
    let svg = build_screen_svg(
        &squares,
        &[],
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids::default(),
        None,
    );
    assert!(!svg.contains("fill-opacity"));
}

#[test]
fn the_selection_aids_draw_in_order_selection_then_ghost_then_marquee() {
    // all three group aids at once — sq1 selected, one ghost, a band:
    let squares = [sample_rectangle(1)];
    let ghosts = vec![Rectangle {
        id: 0,
        center: egui::pos2(40.0, 40.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(94, 225, 145),
    }];
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    let svg = build_screen_svg(
        &squares,
        &[],
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids {
            selection: Selection {
                rects: vec![1],
                lines: vec![],
            },
            marquee: Some(egui::Rect::from_min_max(
                egui::pos2(10.0, 10.0),
                egui::pos2(150.0, 150.0),
            )),
            paste_ghost: Some(ghosts),
            ..Default::default()
        },
        None,
    );
    let highlight = r##"<rect x="67.50" y="67.50" width="25.00" height="25.00" rx="2.50" fill="#808080" fill-opacity="0.50"/>"##;
    let ghost = r##"<rect x="30.00" y="30.00" width="20.00" height="20.00" rx="3" fill="#5ee191" fill-opacity="0.50" stroke="#129545" stroke-opacity="0.50" stroke-width="0.8"/>"##;
    let band = r##"<rect x="10.00" y="10.00" width="140.00" height="140.00" fill="none" stroke="#808080" stroke-opacity="0.50" stroke-width="0.75" stroke-dasharray="2.00 1.00"/>"##;
    // the draw order: the selection highlight first, then the paste
    // ghost, the marquee last (on top of everything):
    let (i_hl, i_ghost, i_band) = (
        svg.find(highlight).unwrap(),
        svg.find(ghost).unwrap(),
        svg.find(band).unwrap(),
    );
    assert!(i_hl < i_ghost && i_ghost < i_band);
    // all after the placed squares:
    assert!(svg.find(r##"fill="#ff7a59""##).is_some_and(|i| i < i_hl));
}

#[test]
fn the_save_build_never_carries_the_new_screen_aids() {
    let squares = [sample_rectangle(1)];
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // the save constructor zeroes the group-selection aids (S2: the
    // selection highlight, the marquee and the paste ghosts are
    // screen aids — never saved):
    let opts = BuildOptions::save(&[], None);
    assert!(opts.aids.selection.is_empty());
    assert!(opts.aids.marquee.is_none());
    assert!(opts.aids.paste_ghost.is_none());
    // and a save build of a scene that would carry them on screen
    // emits none of them:
    let saved = crate::file_io::build_save_svg(&squares, &[], view, egui::vec2(640.0, 640.0), None);
    assert!(saved.contains(r##"fill="#ff7a59""##)); // the square itself saves
    assert!(!saved.contains("808080")); // no selection highlight, no marquee
    assert!(!saved.contains("fill-opacity")); // no paste ghost
    assert!(!saved.contains("stroke-opacity"));
    assert!(!saved.contains("stroke-dasharray"));
}

#[test]
fn empty_aids_keep_the_plain_render_unchanged() {
    // the regression pin of the new aids: with every aid empty (the
    // default), the build emits nothing new — the plain render is the
    // one it always was:
    let squares = [
        sample_rectangle(1),
        Rectangle {
            id: 2,
            center: egui::pos2(120.0, 120.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(94, 225, 145),
        },
    ];
    let lines = [Line {
        id: 1,
        from: 1,
        to: 2,
        color: egui::Color32::from_rgb(214, 214, 214),
    }];
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    let svg = build_screen_svg(
        &squares,
        &lines,
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids::default(),
        None,
    );
    // no screen-aid marker at all — none of the new cues fires:
    assert!(!svg.contains("808080"));
    assert!(!svg.contains("fill-opacity"));
    assert!(!svg.contains("stroke-opacity"));
    assert!(!svg.contains("stroke-dasharray"));
    // the plain image is intact: the header, the grid, both squares
    // and the routed line between them:
    assert!(svg.starts_with(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"640\" height=\"640\" viewBox=\"0.00 0.00 160.00 160.00\">"
    ));
    assert!(svg.contains("M50.00 0.00L50.00 160.00"));
    assert!(svg.contains(
        r##"<rect x="70.00" y="70.00" width="20.00" height="20.00" rx="3" fill="#ff7a59" stroke="#b32e0d" stroke-width="0.8"/>"##
    ));
    assert!(svg.contains(
        r##"<rect x="110.00" y="110.00" width="20.00" height="20.00" rx="3" fill="#5ee191" stroke="#129545" stroke-width="0.8"/>"##
    ));
    assert!(svg.contains(
        r##"<polyline points="90.00,80.00 120.00,80.00 120.00,110.00" fill="none" stroke="#d6d6d6" stroke-width="0.8"/>"##
    ));
    assert!(svg.ends_with("</svg>"));
}

