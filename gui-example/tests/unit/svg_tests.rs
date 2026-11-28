//! Unit tests for the `svg` module — the code under test is
//! [src/svg.rs](../../src/svg.rs).
//!
//! This file is not compiled on its own: it is pulled into the
//! crate as `crate::svg::tests` by the `#[path]` declaration at
//! the end of `src/svg.rs`, so `use super::*;` below still
//! reaches the module's private items.

use super::*;
use crate::model::tests::sample_square;

#[test]
fn empty_svg_render_has_grid_only() {
    let svg = build_screen_svg(
        &[],
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
        egui::vec2(1280.0, 1280.0),
        None,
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
        egui::Rect::from_min_size(egui::pos2(200.0, 200.0), egui::vec2(100.0, 100.0)),
        egui::vec2(640.0, 640.0),
        None,
        None,
    );
    assert!(svg.contains("M210.00 200.00L210.00 300.00"));
}

#[test]
fn empty_svg_save_has_no_grid() {
    let svg = build_save_svg(
        &[],
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
        egui::vec2(1280.0, 1280.0),
    );
    // no grid paths, no base fill — the saved file stays transparent:
    assert!(!svg.contains("<path"));
    assert!(!svg.contains("f8fafc"));
    assert!(svg.ends_with("</svg>"));
}

#[test]
fn svg_contains_one_rect_per_square() {
    let squares = [sample_square(1), sample_square(2)];
    let svg = build_save_svg(
        &squares,
        egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(100.0, 100.0)),
        egui::vec2(640.0, 640.0),
    );
    // 80-20/2 = 70, side 20, color #ff7a59, default outline:
    assert!(svg.contains(
        r##"<rect x="70.00" y="70.00" width="20.00" height="20.00" rx="3" fill="#ff7a59" stroke="#475569" stroke-width="0.8"/>"##
    ));
    // Custom viewBox + raster size:
    assert!(svg.contains("viewBox=\"10.00 10.00 100.00 100.00\""));
    assert!(svg.contains("width=\"640\" height=\"640\""));
}

#[test]
fn svg_hint_highlights_the_hovered_edges() {
    // sq1 at (70,70)–(90,90); sq2 at (110,110)–(130,130) — distinct
    // geometry so the per-edge highlight lines differ between the two:
    let squares = [
        sample_square(1),
        Square {
            id: 2,
            center: egui::pos2(120.0, 120.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(255, 122, 89),
        },
    ];
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    let base = r##"<rect x="70.00" y="70.00" width="20.00" height="20.00" rx="3" fill="#ff7a59" stroke="#475569" stroke-width="0.8"/>"##;
    // sq1's hover lines (inset by the corner radius 3): the rect keeps
    // its default outline — the highlight is drawn on top:
    let top = r##"<line x1="73.00" y1="70.00" x2="87.00" y2="70.00" stroke="#0f172a" stroke-width="1.6"/>"##;
    let bottom = r##"<line x1="73.00" y1="90.00" x2="87.00" y2="90.00" stroke="#0f172a" stroke-width="1.6"/>"##;
    let left = r##"<line x1="70.00" y1="73.00" x2="70.00" y2="87.00" stroke="#0f172a" stroke-width="1.6"/>"##;
    let right = r##"<line x1="90.00" y1="73.00" x2="90.00" y2="87.00" stroke="#0f172a" stroke-width="1.6"/>"##;
    // no hint → the square's own color + the subtle default outline,
    // no highlight lines at all:
    let svg = build_screen_svg(&squares, view, egui::vec2(640.0, 640.0), None, None);
    assert!(svg.contains(base));
    assert!(!svg.contains("<line"));
    // a hint on the *other* square leaves this one untouched:
    let svg = build_screen_svg(
        &squares,
        view,
        egui::vec2(640.0, 640.0),
        Some(SquareHint {
            id: 2,
            edges: Edges {
                bottom: true,
                ..Edges::NONE
            },
        }),
        None,
    );
    assert!(svg.contains(base));
    assert!(!svg.contains(top) && !svg.contains(bottom) && !svg.contains(left) && !svg.contains(right));
    // center hover → the fill changes to the hover color, the outline
    // stays, no highlight lines:
    let svg = build_screen_svg(
        &squares,
        view,
        egui::vec2(640.0, 640.0),
        Some(SquareHint {
            id: 1,
            edges: Edges::NONE,
        }),
        None,
    );
    assert!(svg.contains(
        r##"<rect x="70.00" y="70.00" width="20.00" height="20.00" rx="3" fill="#2563eb" stroke="#475569" stroke-width="0.8"/>"##
    ));
    assert!(!svg.contains("<line"));
    // bottom-edge hover → only the bottom edge is highlighted, the
    // rect keeps its default outline, the other edges are untouched:
    let svg = build_screen_svg(
        &squares,
        view,
        egui::vec2(640.0, 640.0),
        Some(SquareHint {
            id: 1,
            edges: Edges {
                bottom: true,
                ..Edges::NONE
            },
        }),
        None,
    );
    assert!(svg.contains(base));
    assert!(svg.contains(bottom));
    assert!(!svg.contains(top) && !svg.contains(left) && !svg.contains(right));
    // a corner hover → exactly the two edges meeting at that corner:
    let svg = build_screen_svg(
        &squares,
        view,
        egui::vec2(640.0, 640.0),
        Some(SquareHint {
            id: 1,
            edges: Edges {
                left: true,
                top: true,
                ..Edges::NONE
            },
        }),
        None,
    );
    assert!(svg.contains(base));
    assert!(svg.contains(left) && svg.contains(top));
    assert!(!svg.contains(bottom) && !svg.contains(right));
}

#[test]
fn add_preview_ghosts_the_placement_at_50_percent_opacity() {
    let squares = [sample_square(1)];
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    // The ghost of the square a click would place: centered at
    // (40, 60), side 24.0 (any concrete side — the ghost draws exactly
    // the side it is given; the app passes the pre-rolled
    // `next_square_side`, the same size the click will place), in the
    // color the click will get:
    let side: f32 = 24.0;
    let preview = Square {
        id: 0,
        center: egui::pos2(40.0, 60.0),
        size: egui::vec2(side, side),
        color: egui::Color32::from_rgb(125, 185, 255),
    };
    let svg = build_screen_svg(&squares, view, egui::vec2(640.0, 640.0), None, Some(preview));
    // the ghost: the same rx/outline as a real square, but 50% fill +
    // stroke opacity and a dashed outline — 40 − 12 = 28.00 etc.:
    assert!(svg.contains(
        r##"<rect x="28.00" y="48.00" width="24.00" height="24.00" rx="3" fill="#7db9ff" fill-opacity="0.50" stroke="#7db9ff" stroke-opacity="0.50" stroke-width="0.8" stroke-dasharray="4 3"/>"##
    ));
    // the ghost renders *after* the squares (on top):
    assert!(svg
        .find(r##"fill="#ff7a59"##)
        .is_some_and(|i| i < svg.find("fill-opacity").unwrap()));
    // no preview → no ghost:
    let svg = build_screen_svg(&squares, view, egui::vec2(640.0, 640.0), None, None);
    assert!(!svg.contains("fill-opacity"));
    assert!(!svg.contains("stroke-dasharray"));
    // the saved file never carries the preview (a screen aid):
    let saved = build_save_svg(&squares, view, egui::vec2(640.0, 640.0));
    assert!(!saved.contains("fill-opacity"));
    assert!(!saved.contains("stroke-dasharray"));
}

#[test]
fn saved_svg_metadata_reconstructs_all_rectangles() {
    let squares = [
        sample_square(1), // rect (70, 70, 20, 20)
        Square {
            id: 2,
            center: egui::pos2(30.0, 50.0),
            size: egui::vec2(40.0, 10.0),
            color: egui::Color32::from_rgb(255, 122, 89),
        }, // rect (10, 45, 40, 10)
    ];
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    let saved = build_save_svg(&squares, view, egui::vec2(640.0, 640.0));
    // the metadata sits right after the <svg> tag, before the first
    // <rect>, and is properly closed:
    assert!(
        saved
            .find("<metadata>")
            .is_some_and(|i| i < saved.find("<rect").unwrap())
    );
    assert!(
        saved
            .find("</metadata>")
            .is_some_and(|i| i < saved.find("</svg>").unwrap())
    );
    // the metadata is valid JSON carrying the viewBox, the canvas
    // size and every rectangle's geometry — the same numbers as the
    // <rect> elements:
    let json: serde_json::Value = serde_json::from_str(metadata_text(&saved).unwrap()).unwrap();
    assert_eq!(json["viewBox"], serde_json::json!([0.0, 0.0, 160.0, 160.0]));
    assert_eq!(
        json["canvas"],
        serde_json::json!({"width": 160.0, "height": 160.0})
    );
    let rects = json["rectangles"].as_array().expect("rectangles list");
    assert_eq!(rects.len(), squares.len());
    for (rect, sq) in rects.iter().zip(squares) {
        let r = sq.rect();
        assert_eq!(rect["x"], serde_json::json!(r.min.x as f64));
        assert_eq!(rect["y"], serde_json::json!(r.min.y as f64));
        assert_eq!(rect["width"], serde_json::json!(r.width() as f64));
        assert_eq!(rect["height"], serde_json::json!(r.height() as f64));
        assert_eq!(rect["shape"], serde_json::json!("rect"));
        assert_eq!(rect["fill"], serde_json::json!(hex_color(sq.color)));
    }
    // an empty image saves with an empty rectangles list:
    let saved_empty = build_save_svg(&[], view, egui::vec2(640.0, 640.0));
    let json_empty: serde_json::Value =
        serde_json::from_str(metadata_text(&saved_empty).unwrap()).unwrap();
    assert!(json_empty["rectangles"].as_array().unwrap().is_empty());
    // the on-screen build never carries the metadata:
    let screen = build_screen_svg(&squares, view, egui::vec2(640.0, 640.0), None, None);
    assert!(!screen.contains("<metadata>"));
}

#[test]
fn saved_svg_metadata_numbers_use_at_most_two_decimals() {
    // The f32 → f64 conversion in the metadata used to leak the full
    // 15-digit tail of every number; the saved file keeps the same
    // 2-decimal precision as the `{:.2}` <rect> attributes:
    let squares = [
        Square {
            id: 1,
            center: egui::pos2(10.1267, 20.4567),
            size: egui::vec2(30.5, 15.25),
            color: egui::Color32::from_rgb(255, 122, 89),
        }, // rect (-5.1233, 12.8317, 30.5, 15.25)
    ];
    let view =
        egui::Rect::from_min_size(egui::pos2(0.1234, 0.6543), egui::vec2(100.1267, 99.7534));
    let saved = build_save_svg(&squares, view, egui::vec2(640.0, 640.0));
    let text = metadata_text(&saved).unwrap();
    // no number in the JSON may carry a third (or further) decimal:
    let mut seen_dot = false;
    let mut decimals = 0usize;
    for b in text.bytes() {
        if b == b'.' {
            seen_dot = true;
            decimals = 0;
        } else if seen_dot && b.is_ascii_digit() {
            decimals += 1;
            assert!(decimals <= 2, "more than 2 decimals in metadata: {text}");
        } else {
            seen_dot = false; // a non-digit ends the decimal run
        }
    }
    // and the rounding itself is the expected one (none of these values
    // sits on a .005 half-boundary):
    let json: serde_json::Value = serde_json::from_str(text).unwrap();
    assert_eq!(json["viewBox"], serde_json::json!([0.12, 0.65, 100.13, 99.75]));
    let rect = &json["rectangles"][0];
    assert_eq!(rect["x"], serde_json::json!(-5.12));
    assert_eq!(rect["y"], serde_json::json!(12.83));
    assert_eq!(rect["width"], serde_json::json!(30.5));
    assert_eq!(rect["height"], serde_json::json!(15.25));
}

#[test]
fn load_roundtrip_restores_squares_and_view() {
    let squares = [
        sample_square(1), // rect (70, 70, 20, 20), #ff7a59
        Square {
            id: 2,
            center: egui::pos2(30.0, 50.0),
            size: egui::vec2(40.0, 10.0),
            color: egui::Color32::from_rgb(94, 225, 145),
        }, // rect (10, 45, 40, 10), #5ee191
    ];
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    let saved = build_save_svg(&squares, view, egui::vec2(640.0, 640.0));
    let (loaded, lview) = parse_saved_svg(&saved).unwrap();
    // the saved view (viewBox) is restored:
    assert_eq!(lview, view);
    // every square comes back with the same rect and color:
    assert_eq!(loaded.len(), squares.len());
    for (orig, got) in squares.iter().zip(&loaded) {
        assert_eq!(got.rect(), orig.rect());
        assert_eq!(got.color, orig.color);
    }
    // ids are reassigned 1..n:
    assert_eq!(loaded.iter().map(|s| s.id).collect::<Vec<_>>(), vec![1, 2]);
}

#[test]
fn load_rejects_files_without_usable_metadata() {
    // the on-screen build (no <metadata> element):
    let screen = build_screen_svg(
        &[sample_square(1)],
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
        egui::vec2(640.0, 640.0),
        None,
        None,
    );
    assert!(parse_saved_svg(&screen).is_err());
    // a hand-rolled SVG without any <metadata> element:
    assert!(parse_saved_svg(
        r#"<svg xmlns="http://www.w3.org/2000/svg"><rect x="1" y="2" width="3" height="4"/></svg>"#
    ).is_err());
    // an empty <metadata> element:
    assert!(parse_saved_svg(r#"<svg><metadata></metadata></svg>"#).is_err());
    // malformed JSON inside the metadata element:
    assert!(parse_saved_svg(r#"<svg><metadata>{nope}</metadata></svg>"#).is_err());
}

#[test]
fn load_empty_metadata_yields_no_squares() {
    let saved = build_save_svg(
        &[],
        egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(100.0, 100.0)),
        egui::vec2(640.0, 640.0),
    );
    let (loaded, view) = parse_saved_svg(&saved).unwrap();
    assert!(loaded.is_empty());
    assert_eq!(
        view,
        egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(100.0, 100.0))
    );
}

#[test]
fn load_clamps_an_out_of_range_saved_view() {
    let svg = r#"<svg><metadata>{"viewBox":[500,500,100,100],"rectangles":[]}</metadata></svg>"#;
    let (_, view) = parse_saved_svg(svg).unwrap();
    // kept inside the placeable region [-240, 400]²:
    assert_eq!(
        view,
        egui::Rect::from_min_size(egui::pos2(300.0, 300.0), egui::vec2(100.0, 100.0))
    );
    let svg = r#"<svg><metadata>{"viewBox":[0,0,2000,2000],"rectangles":[]}</metadata></svg>"#;
    let (_, view) = parse_saved_svg(svg).unwrap();
    // the zoom limits apply to a saved view too:
    assert_eq!(view.width(), MAX_VIEW);
    assert_eq!(view.height(), MAX_VIEW);
}

#[test]
fn color_from_hex_parses_short_and_long_forms() {
    assert_eq!(
        color_from_hex("#ff7a59"),
        Some(egui::Color32::from_rgb(255, 122, 89))
    );
    assert_eq!(
        color_from_hex("#5ee191"),
        Some(egui::Color32::from_rgb(94, 225, 145))
    );
    // 3-digit shorthand is expanded:
    assert_eq!(
        color_from_hex("#f7a"),
        Some(egui::Color32::from_rgb(255, 119, 170))
    );
    assert_eq!(color_from_hex("ff7a59"), None); // '#' required
    assert_eq!(color_from_hex("#12345"), None);
    assert_eq!(color_from_hex(""), None);
}

#[test]
fn color_from_hex_rejects_multibyte_input() {
    // 6 *bytes* but not 6 ASCII hex digits: `你` is 3 bytes, so
    // `#你123` would previously have panicked on a char-boundary
    // split — now it is just rejected. `#你` (3 bytes) exercises the
    // 3-digit doubling arm the same way.
    assert_eq!(color_from_hex("#你123"), None);
    assert_eq!(color_from_hex("#你"), None);
}

#[test]
fn metadata_text_ignores_a_closing_tag_before_the_opening_one() {
    // A stray `</metadata>` before the element used to give
    // `end < start` and panic on the slice — now the close tag is
    // searched after the open one, so the real element is still
    // extracted:
    assert_eq!(
        metadata_text("</metadata><metadata>{}</metadata>"),
        Some("{}")
    );
    // A lone closing tag is just "no metadata":
    assert_eq!(metadata_text("</metadata>"), None);
    // …and the plain case still works:
    assert_eq!(metadata_text("<metadata>{}</metadata>"), Some("{}"));
}
