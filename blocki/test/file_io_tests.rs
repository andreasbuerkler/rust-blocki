//! Unit tests for the `file_io` module — the code under test is
//! [src/file_io.rs](../../src/file_io.rs).
//!
//! This file is not compiled on its own: it is pulled into the
//! crate as `crate::file_io::tests` by the `#[path]` declaration at
//! the end of `src/file_io.rs`, so `use super::*;` below still
//! reaches the module's private items.

use super::*;
use crate::model::tests::sample_rectangle;
use crate::svg::{ScreenAids, build_screen_svg};

/// The hand-written fixtures below carry the placeholder `__VERSION__`
/// instead of a hardcoded number: the load gate compares major.minor
/// against the current format version — the crate `version` in
/// Cargo.toml, the single source of truth (`env!("CARGO_PKG_VERSION")`)
/// — so the helper stamps the fixtures with it and they never rot with
/// a bump.
fn stamp_version(svg: &str) -> String {
    svg.replace("__VERSION__", &file_format_version_string())
}

#[test]
fn empty_svg_save_has_no_grid() {
    let svg = build_save_svg(
        &[],
        &[],
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
        egui::vec2(1280.0, 1280.0),
        None,
    );
    // no grid paths, no base fill — the saved file stays transparent:
    assert!(!svg.contains("<path"));
    assert!(!svg.contains("f8fafc"));
    assert!(svg.ends_with("</svg>"));
}

#[test]
fn svg_contains_one_rect_per_square() {
    let squares = [sample_rectangle(1), sample_rectangle(2)];
    let svg = build_save_svg(
        &squares,
        &[],
        egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(100.0, 100.0)),
        egui::vec2(640.0, 640.0),
        None,
    );
    // 80-20/2 = 70, side 20, color #ff7a59, outline 30% darker
    // (#b32e0d):
    assert!(svg.contains(
        r##"<rect x="70.00" y="70.00" width="20.00" height="20.00" rx="3" fill="#ff7a59" stroke="#b32e0d" stroke-width="0.8"/>"##
    ));
    // Custom viewBox + raster size:
    assert!(svg.contains("viewBox=\"10.00 10.00 100.00 100.00\""));
    assert!(svg.contains("width=\"640\" height=\"640\""));
}

#[test]
fn saved_svg_metadata_reconstructs_all_rectangles() {
    let squares = [
        sample_rectangle(1), // rect (70, 70, 20, 20)
        Rectangle {
            id: 2,
            center: egui::pos2(30.0, 50.0),
            size: egui::vec2(40.0, 10.0),
            color: egui::Color32::from_rgb(255, 122, 89),
        }, // rect (10, 45, 40, 10)
    ];
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    let saved = build_save_svg(&squares, &[], view, egui::vec2(640.0, 640.0), None);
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
    // the format version gate is stamped in (the current version —
    // the crate `version` in Cargo.toml, the single source of truth):
    assert_eq!(json["version"], serde_json::json!(env!("CARGO_PKG_VERSION")));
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
    let saved_empty = build_save_svg(&[], &[], view, egui::vec2(640.0, 640.0), None);
    let json_empty: serde_json::Value =
        serde_json::from_str(metadata_text(&saved_empty).unwrap()).unwrap();
    assert!(json_empty["rectangles"].as_array().unwrap().is_empty());
    // the on-screen build never carries the metadata:
    let screen = build_screen_svg(
        &squares,
        &[],
        view,
        egui::vec2(640.0, 640.0),
        ScreenAids::default(),
        None,
    );
    assert!(!screen.contains("<metadata>"));
}

#[test]
fn saved_svg_metadata_numbers_use_at_most_two_decimals() {
    // The f32 → f64 conversion in the metadata used to leak the full
    // 15-digit tail of every number; the saved file keeps the same
    // 2-decimal precision as the `{:.2}` <rect> attributes:
    let squares = [
        Rectangle {
            id: 1,
            center: egui::pos2(10.1267, 20.4567),
            size: egui::vec2(30.5, 15.25),
            color: egui::Color32::from_rgb(255, 122, 89),
        }, // rect (-5.1233, 12.8317, 30.5, 15.25)
    ];
    let view = egui::Rect::from_min_size(egui::pos2(0.1234, 0.6543), egui::vec2(100.1267, 99.7534));
    let saved = build_save_svg(&squares, &[], view, egui::vec2(640.0, 640.0), None);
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
    assert_eq!(
        json["viewBox"],
        serde_json::json!([0.12, 0.65, 100.13, 99.75])
    );
    let rect = &json["rectangles"][0];
    assert_eq!(rect["x"], serde_json::json!(-5.12));
    assert_eq!(rect["y"], serde_json::json!(12.83));
    assert_eq!(rect["width"], serde_json::json!(30.5));
    assert_eq!(rect["height"], serde_json::json!(15.25));
}

#[test]
fn load_roundtrip_restores_squares_and_view() {
    let squares = [
        sample_rectangle(1), // rect (70, 70, 20, 20), #ff7a59
        Rectangle {
            id: 2,
            center: egui::pos2(30.0, 50.0),
            size: egui::vec2(40.0, 10.0),
            color: egui::Color32::from_rgb(94, 225, 145),
        }, // rect (10, 45, 40, 10), #5ee191
    ];
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    let saved = build_save_svg(&squares, &[], view, egui::vec2(640.0, 640.0), None);
    let (loaded, lines, lview) = parse_saved_svg(&saved).unwrap();
    // no lines were saved → none come back:
    assert!(lines.is_empty());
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
        &[sample_rectangle(1)],
        &[],
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
        egui::vec2(640.0, 640.0),
        ScreenAids::default(),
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
fn load_rejects_an_unparseable_fill_color() {
    // Strict schema: an unparseable `fill` rejects the file (the old
    // `DEFAULT_COLOR` fallback is gone — the app always writes a valid
    // `#rrggbb`):
    let svg = stamp_version(r##"<svg><metadata>{
        "format": "squares-svg",
        "version": "__VERSION__",
        "generator": "blocki",
        "viewBox": [0, 0, 160, 160],
        "canvas": {"width": 160, "height": 160},
        "rectangles": [
            {"id": 1, "shape": "rect", "x": 70, "y": 70, "width": 20, "height": 20, "rx": 3, "fill": "not-a-color", "stroke": "#b32e0d", "stroke-width": 0.8}
        ],
        "lines": []
    }</metadata></svg>"##);
    let err = parse_saved_svg(&svg).unwrap_err();
    assert!(
        err.contains("invalid fill color"),
        "unexpected error: {err}"
    );
}

#[test]
fn load_empty_metadata_yields_no_squares() {
    let saved = build_save_svg(
        &[],
        &[],
        egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(100.0, 100.0)),
        egui::vec2(640.0, 640.0),
        None,
    );
    let (loaded, lines, view) = parse_saved_svg(&saved).unwrap();
    assert!(loaded.is_empty());
    assert!(lines.is_empty());
    assert_eq!(
        view,
        egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(100.0, 100.0))
    );
}

#[test]
fn load_clamps_an_out_of_range_saved_view() {
    let svg = stamp_version(
        r#"<svg><metadata>{"format":"squares-svg","version":"__VERSION__","generator":"blocki","viewBox":[500,500,100,100],"canvas":{"width":160,"height":160},"rectangles":[],"lines":[]}</metadata></svg>"#,
    );
    let (_, _lines, view) = parse_saved_svg(&svg).unwrap();
    // kept inside the placeable region [-240, 400]²:
    assert_eq!(
        view,
        egui::Rect::from_min_size(egui::pos2(300.0, 300.0), egui::vec2(100.0, 100.0))
    );
    let svg = stamp_version(
        r#"<svg><metadata>{"format":"squares-svg","version":"__VERSION__","generator":"blocki","viewBox":[0,0,2000,2000],"canvas":{"width":160,"height":160},"rectangles":[],"lines":[]}</metadata></svg>"#,
    );
    let (_, _lines, view) = parse_saved_svg(&svg).unwrap();
    // the zoom limits apply to a saved view too:
    assert_eq!(view.width(), MAX_VIEW);
    assert_eq!(view.height(), MAX_VIEW);
}

#[test]
fn file_format_version_is_a_valid_major_minor_patch() {
    // `FILE_FORMAT_VERSION` is the crate `version` in Cargo.toml — the
    // single source of truth, read at compile time via
    // `env!("CARGO_PKG_VERSION")` (no second definition in the code;
    // bump it in Cargo.toml with every change — the patch component on
    // every change, the minor component when something in the saved
    // file changes, the major component only on user request). The
    // load gate parses it, so it must be exactly three numeric
    // components:
    assert!(
        parse_version_parts(FILE_FORMAT_VERSION).is_ok(),
        "the Cargo.toml version must be exactly major.minor.patch for the load gate"
    );
    assert_eq!(file_format_version_string(), FILE_FORMAT_VERSION);
}

#[test]
fn load_rejects_files_from_a_different_major_or_minor_version() {
    // A valid file with its version field mutated: a different major
    // or minor is rejected with a version-mismatch error (the patch is
    // ignored — see `load_accepts_files_from_another_patch_version`)…
    let valid = build_save_svg(
        &[],
        &[],
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
        egui::vec2(640.0, 640.0),
        None,
    );
    // The mutated versions are derived from the current one (the crate
    // `version` in Cargo.toml — the single source of truth), so the
    // test never rots with a bump:
    let [major, minor, _patch] =
        parse_version_parts(FILE_FORMAT_VERSION).expect("a valid format version");
    let (other_major, other_minor) = (major + 1, minor + 1);
    let stamped = format!("\"version\":\"{}\"", file_format_version_string());
    for version in [
        format!("{major}.{other_minor}.99"), // different minor (high patch)
        format!("{major}.{other_minor}.0"),  // different minor
        format!("{other_major}.0.9"),        // different major
        format!("{other_major}.0.0"),        // different major
    ] {
        let svg = valid.replace(&stamped, &format!("\"version\":\"{version}\""));
        let err = parse_saved_svg(&svg).unwrap_err();
        assert!(err.contains("version mismatch"), "unexpected error: {err}");
    }
    // …and a version that is not `major.minor.patch` (the old bare
    // integer `1`, four components, non-numeric, or missing entirely)
    // is invalid:
    let svg = valid.replace(&stamped, "\"version\": 1");
    assert!(parse_saved_svg(&svg).is_err());
    let svg = valid.replace(&stamped, "\"version\": \"1.2.3.4\"");
    assert!(parse_saved_svg(&svg).is_err());
    let svg = valid.replace(&stamped, "\"version\": \"abc\"");
    assert!(parse_saved_svg(&svg).is_err());
    let svg = valid.replace(&format!("{stamped},"), "");
    assert!(parse_saved_svg(&svg).is_err());
}

#[test]
fn load_accepts_files_from_another_patch_version() {
    // The load gate compares major and minor only: a file stamped with
    // any patch of the current major.minor loads — the patch bump is
    // the per-change bookkeeping, it must not invalidate saved files:
    let valid = build_save_svg(
        &[],
        &[],
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
        egui::vec2(640.0, 640.0),
        None,
    );
    // Derived from the current major.minor (the crate `version` in
    // Cargo.toml — the single source of truth), so the test never rots
    // with a bump:
    let [major, minor, _patch] =
        parse_version_parts(FILE_FORMAT_VERSION).expect("a valid format version");
    let stamped = format!("\"version\":\"{}\"", file_format_version_string());
    for patch in [0, 1, 3, 99] {
        let version = format!("{major}.{minor}.{patch}");
        let svg = valid.replace(&stamped, &format!("\"version\":\"{version}\""));
        assert!(
            parse_saved_svg(&svg).is_ok(),
            "a file from patch {version} of {major}.{minor} must load"
        );
    }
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

#[test]
fn load_roundtrip_restores_lines_between_squares() {
    // two squares with distinct centers (the `sample_rectangle` fixture
    // always uses (80, 80), so the second is defined explicitly):
    let squares = [
        sample_rectangle(1), // center (80, 80)
        Rectangle {
            id: 2,
            center: egui::pos2(120.0, 120.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(94, 225, 145),
        }, // center (120, 120)
    ];
    let lines = [Line {
        id: 1,
        from: 1,
        to: 2,
        color: egui::Color32::from_rgb(80, 200, 220),
    }];
    let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0));
    let saved = build_save_svg(&squares, &lines, view, egui::vec2(640.0, 640.0), None);
    // the metadata carries the line's endpoint ids and its color:
    let json: serde_json::Value = serde_json::from_str(metadata_text(&saved).unwrap()).unwrap();
    assert_eq!(
        json["lines"],
        serde_json::json!([{ "from": 1, "to": 2, "color": "#50c8dc" }])
    );
    // …and the round trip restores both:
    let (loaded, llines, lview) = parse_saved_svg(&saved).unwrap();
    assert_eq!(lview, view);
    assert_eq!(loaded.len(), 2);
    assert_eq!(llines.len(), 1);
    assert_eq!(llines[0].from, 1);
    assert_eq!(llines[0].to, 2);
    // …including the line's own color:
    assert_eq!(llines[0].color, egui::Color32::from_rgb(80, 200, 220));
}

#[test]
fn parse_saved_svg_remaps_keeps_duplicate_lines_and_drops_invalid_ones() {
    // Hand-written metadata (strict schema): three rectangles with
    // saved ids 7, 9, 11. The lines cover the valid pair, a second line
    // for the same pair (reversed), a self-loop and a missing endpoint
    // (a line with a missing `from`/`to` id is now *rejected* — see
    // `load_rejects_a_line_with_a_missing_endpoint_id`):
    let svg = stamp_version(r##"<svg><metadata>{
        "format": "squares-svg",
        "version": "__VERSION__",
        "generator": "blocki",
        "viewBox": [0, 0, 160, 160],
        "canvas": {"width": 160, "height": 160},
        "rectangles": [
            {"id": 7,  "shape": "rect", "x": 70,  "y": 70,  "width": 20, "height": 20, "rx": 3, "fill": "#ff7a59", "stroke": "#b32e0d", "stroke-width": 0.8},
            {"id": 9,  "shape": "rect", "x": 110, "y": 110, "width": 20, "height": 20, "rx": 3, "fill": "#5ee191", "stroke": "#2b9060", "stroke-width": 0.8},
            {"id": 11, "shape": "rect", "x": 10,  "y": 10,  "width": 20, "height": 20, "rx": 3, "fill": "#7db9ff", "stroke": "#4980b3", "stroke-width": 0.8}
        ],
        "lines": [
            {"from": 7, "to": 9, "color": "#d6d6d6"},
            {"from": 9, "to": 7, "color": "#d6d6d6"},
            {"from": 7, "to": 7, "color": "#d6d6d6"},
            {"from": 7, "to": 3, "color": "#d6d6d6"}
        ]
    }</metadata></svg>"##);
    let (squares, lines, _view) = parse_saved_svg(&svg).unwrap();
    // rectangle ids are reassigned 1..n in document order:
    assert_eq!(
        squares.iter().map(|s| s.id).collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    // both lines for the pair survive, remapped to the new ids (7 → 1,
    // 9 → 2), each with its own id: the self-loop and the missing
    // endpoints are dropped:
    assert_eq!(lines.len(), 2);
    assert_eq!(
        lines[0],
        Line {
            id: 1,
            from: 1,
            to: 2,
            color: egui::Color32::from_rgb(214, 214, 214)
        }
    );
    assert_eq!(
        lines[1],
        Line {
            id: 2,
            from: 2,
            to: 1,
            color: egui::Color32::from_rgb(214, 214, 214)
        }
    );
}

#[test]
fn load_rejects_a_line_with_a_missing_endpoint_id() {
    // Strict schema: a line entry without its `from` id is malformed
    // metadata — the whole file is rejected (the older loader silently
    // dropped such a line; the older-version tolerance is gone):
    let svg = stamp_version(r##"<svg><metadata>{
        "format": "squares-svg",
        "version": "__VERSION__",
        "generator": "blocki",
        "viewBox": [0, 0, 160, 160],
        "canvas": {"width": 160, "height": 160},
        "rectangles": [
            {"id": 7, "shape": "rect", "x": 70, "y": 70, "width": 20, "height": 20, "rx": 3, "fill": "#ff7a59", "stroke": "#b32e0d", "stroke-width": 0.8},
            {"id": 9, "shape": "rect", "x": 110, "y": 110, "width": 20, "height": 20, "rx": 3, "fill": "#5ee191", "stroke": "#2b9060", "stroke-width": 0.8}
        ],
        "lines": [
            {"from": 7, "to": 9, "color": "#d6d6d6"},
            {"to": 9}
        ]
    }</metadata></svg>"##);
    assert!(parse_saved_svg(&svg).is_err());
}

#[test]
fn load_rejects_an_unparseable_line_color() {
    // Strict schema: an unparseable line `color` rejects the file (the
    // app always writes a valid `#rrggbb`) — the line counterpart of
    // `load_rejects_an_unparseable_fill_color`:
    let svg = stamp_version(r##"<svg><metadata>{
        "format": "squares-svg",
        "version": "__VERSION__",
        "generator": "blocki",
        "viewBox": [0, 0, 160, 160],
        "canvas": {"width": 160, "height": 160},
        "rectangles": [
            {"id": 7, "shape": "rect", "x": 70, "y": 70, "width": 20, "height": 20, "rx": 3, "fill": "#ff7a59", "stroke": "#b32e0d", "stroke-width": 0.8},
            {"id": 9, "shape": "rect", "x": 110, "y": 110, "width": 20, "height": 20, "rx": 3, "fill": "#5ee191", "stroke": "#2b9060", "stroke-width": 0.8}
        ],
        "lines": [
            {"from": 7, "to": 9, "color": "not-a-color"}
        ]
    }</metadata></svg>"##);
    let err = parse_saved_svg(&svg).unwrap_err();
    assert!(
        err.contains("invalid line color"),
        "unexpected error: {err}"
    );
}

#[test]
fn load_rejects_a_line_with_a_missing_color() {
    // Strict schema: `color` is a required field — a line entry without
    // it is malformed metadata and rejects the whole file (a
    // deserialization failure, like a missing `from`/`to`):
    let svg = stamp_version(r##"<svg><metadata>{
        "format": "squares-svg",
        "version": "__VERSION__",
        "generator": "blocki",
        "viewBox": [0, 0, 160, 160],
        "canvas": {"width": 160, "height": 160},
        "rectangles": [
            {"id": 7, "shape": "rect", "x": 70, "y": 70, "width": 20, "height": 20, "rx": 3, "fill": "#ff7a59", "stroke": "#b32e0d", "stroke-width": 0.8},
            {"id": 9, "shape": "rect", "x": 110, "y": 110, "width": 20, "height": 20, "rx": 3, "fill": "#5ee191", "stroke": "#2b9060", "stroke-width": 0.8}
        ],
        "lines": [
            {"from": 7, "to": 9}
        ]
    }</metadata></svg>"##);
    assert!(parse_saved_svg(&svg).is_err());
}

#[test]
fn load_skips_malformed_entries_and_keeps_ids_contiguous() {
    // Hand-written metadata: the middle rectangle is malformed (zero
    // width) and must be skipped — but the kept rectangles still get
    // contiguous ids 1..n in document order. (The old code assigned
    // ids from the list *index*, so this file yielded ids [1, 3] — a
    // gap that collided with `apply_load`'s `next_id = n + 1`.)
    let svg = stamp_version(r##"<svg><metadata>{
        "format": "squares-svg",
        "version": "__VERSION__",
        "generator": "blocki",
        "viewBox": [0, 0, 160, 160],
        "canvas": {"width": 160, "height": 160},
        "rectangles": [
            {"id": 5, "shape": "rect", "x": 70,  "y": 70,  "width": 20, "height": 20, "rx": 3, "fill": "#ff7a59", "stroke": "#b32e0d", "stroke-width": 0.8},
            {"id": 6, "shape": "rect", "x": 30,  "y": 30,  "width": 0,  "height": 20, "rx": 3, "fill": "#5ee191", "stroke": "#2b9060", "stroke-width": 0.8},
            {"id": 8, "shape": "rect", "x": 110, "y": 110, "width": 20, "height": 20, "rx": 3, "fill": "#7db9ff", "stroke": "#4980b3", "stroke-width": 0.8}
        ],
        "lines": [
            {"from": 5, "to": 8, "color": "#d6d6d6"}
        ]
    }</metadata></svg>"##);
    let (squares, lines, _view) = parse_saved_svg(&svg).unwrap();
    // the malformed entry is skipped…
    assert_eq!(squares.len(), 2);
    // …and the kept ids stay contiguous 1..n, not index-based [1, 3]:
    assert_eq!(squares.iter().map(|s| s.id).collect::<Vec<_>>(), vec![1, 2]);
    // the line's endpoints are remapped onto the new ids (5 → 1, 8 → 2):
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].from, 1);
    assert_eq!(lines[0].to, 2);
}

#[test]
fn current_file_is_none_before_any_attempt() {
    // A fresh session shows "not saved" in the row-1 center label (the
    // app shell maps `None` to that string) until the first successful
    // save or load.
    assert!(FileIo::new().current_file().is_none());
}

#[test]
fn file_name_of_uses_the_last_path_component() {
    // The row-1 label shows only the file name (the last component):
    assert_eq!(file_name_of(std::path::Path::new("/a/b/c.svg")), "c.svg");
    // A bare file name (no directory components) stays as-is:
    assert_eq!(file_name_of(std::path::Path::new("c.svg")), "c.svg");
    // A path without a file-name component (e.g. `..`) falls back to
    // the full display form:
    assert_eq!(file_name_of(std::path::Path::new("..")), "..");
}
