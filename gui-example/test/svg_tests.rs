//! Unit tests for the `svg` module — the code under test is
//! [src/svg.rs](../../src/svg.rs).
//!
//! This file is not compiled on its own: it is pulled into the
//! crate as `crate::svg::tests` by the `#[path]` declaration at
//! the end of `src/svg.rs`, so `use super::*;` below still
//! reaches the module's private items.

use super::*;
use crate::model::Edges;
use crate::model::tests::sample_rectangle;

#[test]
fn empty_svg_render_has_grid_only() {
    let svg = build_screen_svg(
        &[],
        &[],
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
        egui::vec2(1280.0, 1280.0),
        ScreenAids::default(),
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
    );
    assert!(svg.contains(base));
    assert!(svg.contains(hl));
    assert!(svg.find(base).is_some_and(|i| i < svg.find(hl).unwrap()));
    // the saved file never carries the hint (a screen aid):
    let saved = crate::file_io::build_save_svg(&squares, &[], view, egui::vec2(640.0, 640.0));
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
    );
    assert!(!svg.contains("fill-opacity"));
    assert!(!svg.contains("stroke-dasharray"));
    // the saved file never carries the preview (a screen aid):
    let saved = crate::file_io::build_save_svg(&squares, &[], view, egui::vec2(640.0, 640.0));
    assert!(!saved.contains("fill-opacity"));
    assert!(!saved.contains("stroke-dasharray"));
}

#[test]
fn placed_lines_connect_the_90_degree_edges_below_the_squares() {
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
    );
    // the centers are equally offset in both axes — a tie goes to the
    // left/right pair on both sides: sq1's right-edge midpoint (90, 80)
    // and sq2's left-edge midpoint (110, 120). The endpoints do not
    // share a row or column, so the travel follows the grid: the two
    // bends sit on the grid lines at (100, 80) and (100, 120) — every
    // segment axis-aligned, in the line color at its width:
    assert!(svg.contains(
        r##"<path d="M90.00 80.00L100.00 80.00L100.00 120.00L110.00 120.00" fill="none" stroke="#d6d6d6" stroke-width="0.8"/>"##
    ));
    // below the squares: the line comes before the first <rect> (the
    // grid's <path>s come first, so match the line's own d= string):
    assert!(
        svg.find(r##"d="M90.00 80.00"##)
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
    );
    // 70 + 20/3 = 76.67 and 70 + 40/3 = 83.33 — not stacked on the
    // midpoint (80.00). Each line leaves sq1's right edge perpendicular
    // to it and follows the routing grid: the travel runs from the
    // connection point's y along a turn line to the `to` endpoint's y
    // (the left edges' midpoints, x = 110.00, at each rectangle's center
    // y). The turn lines are exclusive — no two lines turn on the same
    // grid line (see the module docs of `src/routing.rs`): line 1 takes
    // the stub band's midpoint (x = 100.00 — the band is [95.00, 105.00],
    // the facing edges 90.00 / 110.00 with the 5-unit minimum stub);
    // line 2's turn coordinate must be its own, so the grid gains one at
    // the next sub-gap midpoint (x = 97.50 — the band (95.00, 105.00)
    // splits at line 1's turn line, and the first sub-gap (95.00, 100.00)
    // is the widest):
    assert!(svg.contains(
        r##"<path d="M90.00 76.67L100.00 76.67L100.00 70.00L110.00 70.00" fill="none" stroke="#d6d6d6" stroke-width="0.8"/>"##
    ));
    assert!(svg.contains(
        r##"<path d="M90.00 83.33L97.50 83.33L97.50 90.00L110.00 90.00" fill="none" stroke="#d6d6d6" stroke-width="0.8"/>"##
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
    // oversample) — the 5-px highlight margin is 2.5 SVG units (the
    // line highlight is a stroke: the line's 0.8 width plus the margin
    // on each side → 5.80):
    let hl = r##"<path d="M90.00 80.00L100.00 80.00L100.00 120.00L110.00 120.00" fill="none" stroke="#808080" stroke-opacity="0.50" stroke-width="5.80" stroke-linejoin="miter" stroke-linecap="square"/>"##;
    // no hint → both lines at the default stroke and width (both pairs
    // are ties — |dx| == |dy| — so both take the left/right pair on
    // both sides: line 1 from sq1's right-edge midpoint (90, 80) to
    // sq2's left-edge midpoint (110, 120), line 2 from sq1's left-edge
    // midpoint (70, 80) to sq3's right-edge midpoint (50, 120) — and
    // both routes follow the grid, the bends on the grid lines
    // x = 100.00 / x = 60.00), no highlight:
    let svg = build_screen_svg(
        &squares,
        &lines,
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids::default(),
    );
    assert!(svg.contains(
        r##"<path d="M90.00 80.00L100.00 80.00L100.00 120.00L110.00 120.00" fill="none" stroke="#d6d6d6" stroke-width="0.8"/>"##
    ));
    assert!(svg.contains(
        r##"<path d="M70.00 80.00L60.00 80.00L60.00 120.00L50.00 120.00" fill="none" stroke="#d6d6d6" stroke-width="0.8"/>"##
    ));
    assert!(!svg.contains(hl));
    // a hint on line 1 → the line keeps its own color and width — the
    // shared hover highlight (a stroke hugging line 1's shape) is drawn
    // after the squares (on top), the other line is untouched:
    let svg = build_screen_svg(
        &squares,
        &lines,
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids {
            line_hint: Some(1),
            ..Default::default()
        },
    );
    assert!(svg.contains(
        r##"<path d="M90.00 80.00L100.00 80.00L100.00 120.00L110.00 120.00" fill="none" stroke="#d6d6d6" stroke-width="0.8"/>"##
    ));
    assert!(svg.contains(
        r##"<path d="M70.00 80.00L60.00 80.00L60.00 120.00L50.00 120.00" fill="none" stroke="#d6d6d6" stroke-width="0.8"/>"##
    ));
    assert!(svg.contains(hl));
    // on top of every square: the highlight path comes after the last
    // <rect> in the document:
    assert!(svg.rfind("<rect").unwrap() < svg.find(hl).unwrap());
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
    );
    assert!(!svg.contains("808080"));
    // the saved file never carries the line hint (a screen aid):
    let saved = crate::file_io::build_save_svg(&squares, &lines, view, egui::vec2(640.0, 640.0));
    assert!(saved.contains(
        r##"<path d="M90.00 80.00L100.00 80.00L100.00 120.00L110.00 120.00" fill="none" stroke="#d6d6d6" stroke-width="0.8"/>"##
    ));
    assert!(!saved.contains("808080"));
}

#[test]
fn a_placed_line_keeps_its_color_and_the_hint_highlights_around_it() {
    // sq1 at (80, 80), sq2 at (120, 120) — the same pair as
    // `placed_lines_connect_the_90_degree_edges_below_the_squares`, but the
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
    // oversample) — the 5-px highlight margin is 2.5 SVG units (the
    // line highlight is a stroke: the line's 0.8 width plus the margin
    // on each side → 5.80):
    let hl = r##"<path d="M90.00 80.00L100.00 80.00L100.00 120.00L110.00 120.00" fill="none" stroke="#808080" stroke-opacity="0.50" stroke-width="5.80" stroke-linejoin="miter" stroke-linecap="square"/>"##;
    // the tie → left/right pair on both sides (sq1's right-edge
    // midpoint, sq2's left-edge midpoint); the endpoints do not share a
    // row or column → the travel follows the grid, the bends on the grid
    // lines at (100, 80) and (100, 120):
    let line = r##"<path d="M90.00 80.00L100.00 80.00L100.00 120.00L110.00 120.00" fill="none" stroke="#50c8dc" stroke-width="0.8"/>"##;
    // the line renders in its own color at the default width, no
    // highlight:
    let svg = build_screen_svg(
        &squares,
        &lines,
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids::default(),
    );
    assert!(svg.contains(line));
    assert!(!svg.contains(hl));
    // hovering (the Delete/Color tool's line hint) highlights *around*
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
    );
    assert!(svg.contains(line));
    assert!(svg.contains(hl));
    // on top of every square: the highlight path comes after the last
    // <rect> in the document:
    assert!(svg.rfind("<rect").unwrap() < svg.find(hl).unwrap());
    // the saved file carries the line's own color (it is part of the
    // image, not a screen aid):
    let saved = crate::file_io::build_save_svg(&squares, &lines, view, egui::vec2(640.0, 640.0));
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
    );
    // the line's own color appears nowhere (the grid's <path>s carry
    // their own colors, so match the line color, not the element tag):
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
    );
    // the dashed 50%-opacity preview line — the same grid-following
    // route as the placed lines (tie → left/right pair on both sides;
    // the bends on the grid lines at (100, 80) and (100, 120)):
    assert!(svg.contains(
        r##"<path d="M90.00 80.00L100.00 80.00L100.00 120.00L110.00 120.00" fill="none" stroke="#d6d6d6" stroke-opacity="0.50" stroke-width="0.8" stroke-dasharray="4 3"/>"##
    ));
    // on top of everything: the (only) preview path comes after the
    // last <rect> (this test has no Add preview, so the dasharray
    // marks the preview line):
    assert!(
        svg.find(r##"stroke-dasharray="4 3"##)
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
fn the_line_runs_axis_aligned_along_the_grid() {
    // sq1 at (80, 80), sq2 at (100, 120): |dy| = 40 > |dx| = 20 →
    // both ends take the dominant axis's edge (sq1's bottom-edge
    // midpoint (80, 90), sq2's top-edge midpoint (100, 110)): the line
    // leaves sq1 perpendicular to its edge, follows the grid line
    // y = 100.00 across to x = 100, and arrives at sq2 perpendicular
    // to its edge. Never a diagonal:
    let squares = [
        sample_rectangle(1),
        Rectangle {
            id: 2,
            center: egui::pos2(100.0, 120.0),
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
    );
    assert!(svg.contains(
        r##"<path d="M80.00 90.00L80.00 100.00L100.00 100.00L100.00 110.00" fill="none" stroke="#d6d6d6" stroke-width="0.8"/>"##
    ));
    // and straight when the pair already shares a column:
    let squares = [
        sample_rectangle(1),
        Rectangle {
            id: 2,
            center: egui::pos2(80.0, 120.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(94, 225, 145),
        },
    ];
    let svg = build_screen_svg(
        &squares,
        &lines,
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids::default(),
    );
    assert!(svg.contains(
        r##"<path d="M80.00 90.00L80.00 110.00" fill="none" stroke="#d6d6d6" stroke-width="0.8"/>"##
    ));
}

#[test]
fn the_bend_corner_depends_on_the_line_direction() {
    // Same two squares (the (80, 80) → (120, 120) tie → left/right
    // pair on both sides), opposite from/to order: the route mirrors —
    // the bends flip with the line's direction ((100, 80) / (100, 120)
    // become (100, 120) / (100, 80)):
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
    let svg = build_screen_svg(
        &squares,
        &[Line {
            id: 1,
            from: 1,
            to: 2,
            color: egui::Color32::WHITE,
        }],
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids::default(),
    );
    assert!(svg.contains(
        r##"<path d="M90.00 80.00L100.00 80.00L100.00 120.00L110.00 120.00" fill="none" stroke="#ffffff" stroke-width="0.8"/>"##
    ));
    let svg = build_screen_svg(
        &squares,
        &[Line {
            id: 1,
            from: 2,
            to: 1,
            color: egui::Color32::WHITE,
        }],
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids::default(),
    );
    assert!(svg.contains(
        r##"<path d="M110.00 120.00L100.00 120.00L100.00 80.00L90.00 80.00" fill="none" stroke="#ffffff" stroke-width="0.8"/>"##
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
