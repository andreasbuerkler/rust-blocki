use eframe::egui;

use crate::model::{
    FILL_CENTER_HOVER, IMG_SIZE, MAX_VIEW, MIN_VIEW, RX, STROKE_DEFAULT,
    STROKE_EDGE_HOVER, STROKE_WIDTH, Square, Zone,
};
use crate::view::clamp_view;

/// `#rrggbb` from a `Color32` (`r()`/`g()`/`b()` are methods in egui 0.29).
pub(crate) fn hex_color(c: egui::Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

/// `#rrggbb` from an `(r, g, b)` tuple.
pub(crate) fn hex_rgb(rgb: (u8, u8, u8)) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb.0, rgb.1, rgb.2)
}

/// Grid lines (graph paper) covering `view`: one line at every multiple of
/// `step`, spanning the full visible view.
///
/// Lines are aligned to the canvas grid (multiples of `step` in SVG space),
/// so the pattern is fixed in the artwork: it stays put and stays visible
/// no matter where the view pans.
pub(crate) fn grid_line_d(view: [f32; 4], step: f32) -> String {
    let (x0, y0) = (view[0], view[1]);
    let x1 = x0 + view[2];
    let y1 = y0 + view[3];
    let mut d = String::new();
    for k in (x0 / step).floor() as i64..=(x1 / step).floor() as i64 {
        let x = k as f32 * step;
        d.push_str(&format!("M{:.2} {:.2}L{:.2} {:.2}", x, y0, x, y1));
    }
    for k in (y0 / step).floor() as i64..=(y1 / step).floor() as i64 {
        let y = k as f32 * step;
        d.push_str(&format!("M{:.2} {:.2}L{:.2} {:.2}", x0, y, x1, y));
    }
    d
}

/// Compact JSON document describing the saved image well enough to
/// reconstruct it (see [`build_svg`]): every rectangle's id, shape,
/// position, size, corner radius and colors, plus the `viewBox` and the
/// canvas size.
///
/// The JSON contains no XML-special characters (`<`, `>`, `&`), so it can
/// be embedded as plain text in the SVG's `<metadata>` element.
pub(crate) fn svg_metadata(squares: &[Square], view: [f32; 4]) -> String {
    let mut json = String::with_capacity(200 + 140 * squares.len());
    json.push_str("{\"format\":\"squares-svg\",\"version\":1,\"generator\":\"gui-example\"");
    json.push_str(&format!(
        ",\"viewBox\":[{:.3},{:.3},{:.3},{:.3}]",
        view[0], view[1], view[2], view[3]
    ));
    json.push_str(&format!(
        ",\"canvas\":{{\"width\":{:.1},\"height\":{:.1}}}",
        IMG_SIZE, IMG_SIZE
    ));
    json.push_str(",\"rectangles\":[");
    for (i, sq) in squares.iter().enumerate() {
        if i > 0 {
            json.push(',');
        }
        let r = sq.rect();
        json.push_str(&format!(
            "{{\"id\":{},\"shape\":\"rect\",\"x\":{:.3},\"y\":{:.3},\"width\":{:.3},\"height\":{:.3},\"rx\":{:.1},\"fill\":\"{}\",\"stroke\":\"{}\",\"stroke-width\":{:.1}}}",
            sq.id,
            r.min.x,
            r.min.y,
            r.width(),
            r.height(),
            RX,
            hex_color(sq.color),
            hex_rgb(STROKE_DEFAULT),
            STROKE_WIDTH
        ));
    }
    json.push_str("]}");
    json
}

/// Build the current SVG: the optional grid background plus one `<rect>`
/// per square, with a custom `viewBox` (the region to rasterize) and raster
/// size.
///
/// The grid (when `with_grid`) spans the full `view` (see [`grid_line_d`]),
/// so it stays visible while the view pans; it has no base fill, so the
/// panel shows through. The saved file is built with `with_grid = false`
/// — just the squares on a transparent background — and with
/// `with_metadata = true`: a `<metadata>` element carrying the JSON
/// reconstruction data (see [`svg_metadata`]). The on-screen build never
/// carries the metadata.
///
/// Every square carries a subtle outline (`STROKE_DEFAULT`); `hint`
/// (the hovered square + zone, a screen aid — never passed by the save
/// path) restyles that one square *inside the SVG* as a press cue:
/// center → hover fill (`FILL_CENTER_HOVER`), outline band → hover stroke
/// (`STROKE_EDGE_HOVER`, wider).
///
/// The squares are plain SVG elements — the app draws nothing itself; the
/// only pixels come from this string being rasterized by resvg.
pub(crate) fn build_svg(
    squares: &[Square],
    view: [f32; 4],
    pixel_size: egui::Vec2,
    with_grid: bool,
    hint: Option<(u32, Zone)>,
    with_metadata: bool,
) -> String {
    let mut svg = String::with_capacity(1024 + 112 * squares.len());
    svg.push_str(&format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{:.0}" height="{:.0}" viewBox="{:.2} {:.2} {:.2} {:.2}">"#,
        pixel_size.x, pixel_size.y, view[0], view[1], view[2], view[3]
    ));
    if with_metadata {
        // Reconstruction metadata (saved file only, never on-screen): the
        // JSON document goes right after the <svg> tag, before any
        // graphics.
        svg.push_str("<metadata>");
        svg.push_str(&svg_metadata(squares, view));
        svg.push_str("</metadata>");
    }
    if with_grid {
        // Grid background (graph paper) — the "empty" canvas at startup:
        // minor lines every 10 units, major every 50. No base fill rect:
        // the transparent background lets the panel show through.
        //
        // The color literals contain a `"#` sequence, so they must stay
        // `r##"..."##` raw strings (a plain `"..."` or `r#"..."#` would
        // terminate early at the first `"#`).
        svg.push_str(&format!(
            r##"<path d="{}" fill="none" stroke="#334155" stroke-width="0.35"/>"##,
            grid_line_d(view, 10.0_f32)
        ));
        svg.push_str(&format!(
            r##"<path d="{}" fill="none" stroke="#475569" stroke-width="0.75"/>"##,
            grid_line_d(view, 50.0_f32)
        ));
    }
    // One <rect> per square (later squares paint over earlier ones — SVG
    // document order). The hovered square (the `hint`) is restyled in place
    // — center hover → hover fill, edge hover → hover stroke — so the
    // user sees what a left press will do:
    for sq in squares {
        let r = sq.rect();
        let center_hint = matches!(hint, Some((id, Zone::Center)) if id == sq.id);
        let edge_hint = matches!(hint, Some((id, z)) if id == sq.id && z.is_edge());
        let fill = if center_hint {
            hex_rgb(FILL_CENTER_HOVER)
        } else {
            hex_color(sq.color)
        };
        let (stroke, stroke_width) = if edge_hint {
            (hex_rgb(STROKE_EDGE_HOVER), 1.6_f32)
        } else {
            (hex_rgb(STROKE_DEFAULT), STROKE_WIDTH)
        };
        svg.push_str(&format!(
            r##"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" rx="{:.0}" fill="{}" stroke="{}" stroke-width="{:.1}"/>"##,
            r.min.x,
            r.min.y,
            r.width(),
            r.height(),
            RX,
            fill,
            stroke,
            stroke_width
        ));
    }
    svg.push_str("</svg>");
    svg
}

/// Parse a `#rgb` or `#rrggbb` hex color (as stored in the saved-file
/// metadata) into a `Color32`.
pub(crate) fn color_from_hex(s: &str) -> Option<egui::Color32> {
    let hex = s.trim().strip_prefix('#')?;
    let hex = match hex.len() {
        3 => hex.chars().flat_map(|c| [c, c]).collect(),
        6 => hex.to_owned(),
        _ => return None,
    };
    Some(egui::Color32::from_rgb(
        u8::from_str_radix(&hex[0..2], 16).ok()?,
        u8::from_str_radix(&hex[2..4], 16).ok()?,
        u8::from_str_radix(&hex[4..6], 16).ok()?,
    ))
}

/// The parts of the saved-file metadata JSON (see [`svg_metadata`]) that
/// are needed to rebuild the image. Unknown fields (`id`, `shape`, `rx`,
/// `stroke`, `stroke-width`, `format`, …) are ignored by serde.
#[derive(serde::Deserialize)]
pub(crate) struct MetaDoc {
    #[serde(rename = "viewBox", default)]
    view_box: Option<[f64; 4]>,
    #[serde(default)]
    rectangles: Option<Vec<MetaRect>>,
}

/// One rectangle entry of the saved-file metadata.
#[derive(serde::Deserialize)]
pub(crate) struct MetaRect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    #[serde(default)]
    fill: Option<String>,
}

/// The content of the `<metadata>` element of `svg`, or `None` when the
/// element is missing or empty.
pub(crate) fn metadata_text(svg: &str) -> Option<&str> {
    let start = svg.find("<metadata>")? + "<metadata>".len();
    let end = svg.find("</metadata>")?;
    let content = &svg[start..end];
    (!content.trim().is_empty()).then_some(content)
}

/// Parse the reconstruction metadata of a saved SVG file (see
/// [`svg_metadata`]) into the image it describes: the squares (ids
/// reassigned `1..n`, in document order) and the saved view (the
/// `viewBox`, size clamped to `MIN_VIEW`–`MAX_VIEW`, then
/// [`clamp_view`]-ed into the placeable region).
///
/// Fails with a human-readable message when the file has no `<metadata>`
/// element or its JSON is not the expected document — the Load button
/// reports that on itself (`Failed` + hover message).
pub(crate) fn parse_saved_svg(svg: &str) -> Result<(Vec<Square>, [f32; 4]), String> {
    let json = metadata_text(svg).ok_or_else(|| {
        "no <metadata> element — is this a file saved by the Squares app?".to_owned()
    })?;
    let doc: MetaDoc =
        serde_json::from_str(json).map_err(|err| format!("invalid metadata JSON: {err}"))?;
    let mut squares = Vec::new();
    for (i, rect) in doc.rectangles.unwrap_or_default().iter().enumerate() {
        let w = rect.width as f32;
        let h = rect.height as f32;
        if w <= 0.0_f32 || h <= 0.0_f32 {
            continue; // skip malformed entries
        }
        let color = rect
            .fill
            .as_deref()
            .and_then(color_from_hex)
            .unwrap_or(egui::Color32::from_rgb(255, 214, 90));
        squares.push(Square {
            id: (i + 1) as u32,
            center: egui::pos2(rect.x as f32 + w / 2.0_f32, rect.y as f32 + h / 2.0_f32),
            size: egui::vec2(w, h),
            color,
        });
    }
    let mut view = doc
        .view_box
        .map(|[x, y, w, h]| [x as f32, y as f32, w as f32, h as f32])
        .unwrap_or([0.0, 0.0, IMG_SIZE, IMG_SIZE]);
    view[2] = view[2].clamp(MIN_VIEW, MAX_VIEW);
    view[3] = view[3].clamp(MIN_VIEW, MAX_VIEW);
    view = clamp_view(view);
    Ok((squares, view))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::sample_square;

    #[test]
    fn empty_svg_render_has_grid_only() {
        let svg = build_svg(&[], [0.0, 0.0, 160.0, 160.0], egui::vec2(1280.0, 1280.0), true, None, false);
        assert!(svg.starts_with(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1280\" height=\"1280\" viewBox=\"0.00 0.00 160.00 160.00\">"
        ));
        // grid lines: minor every 10 units, major every 50 units:
        assert!(svg.contains("M10.00 0.00L10.00 160.00"));
        assert!(svg.contains("M50.00 0.00L50.00 160.00"));
        assert!(!svg.contains("ff7a59")); // no square colors yet
        assert!(svg.ends_with("</svg>"));
        // the grid extends beyond the 160×160 canvas, following the view:
        let svg = build_svg(&[], [200.0, 200.0, 100.0, 100.0], egui::vec2(640.0, 640.0), true, None, false);
        assert!(svg.contains("M210.00 200.00L210.00 300.00"));
    }

    #[test]
    fn empty_svg_save_has_no_grid() {
        let svg = build_svg(&[], [0.0, 0.0, 160.0, 160.0], egui::vec2(1280.0, 1280.0), false, None, false);
        // no grid paths, no base fill — the saved file stays transparent:
        assert!(!svg.contains("<path"));
        assert!(!svg.contains("f8fafc"));
        assert!(svg.ends_with("</svg>"));
    }

    #[test]
    fn svg_contains_one_rect_per_square() {
        let squares = [sample_square(1), sample_square(2)];
        let svg = build_svg(&squares, [10.0, 10.0, 100.0, 100.0], egui::vec2(640.0, 640.0), false, None, false);
        // 80-20/2 = 70, side 20, color #ff7a59, default outline:
        assert!(svg.contains(
            r##"<rect x="70.00" y="70.00" width="20.00" height="20.00" rx="3" fill="#ff7a59" stroke="#475569" stroke-width="0.8"/>"##
        ));
        // Custom viewBox + raster size:
        assert!(svg.contains("viewBox=\"10.00 10.00 100.00 100.00\""));
        assert!(svg.contains("width=\"640\" height=\"640\""));
    }

    #[test]
    fn svg_hint_changes_fill_and_stroke() {
        let squares = [sample_square(1), sample_square(2)];
        let view = [0.0, 0.0, 160.0, 160.0];
        let base = r##"<rect x="70.00" y="70.00" width="20.00" height="20.00" rx="3" fill="#ff7a59" stroke="#475569" stroke-width="0.8"/>"##;
        // no hint → the square's own color + the subtle default outline:
        let svg = build_svg(&squares, view, egui::vec2(640.0, 640.0), false, None, false);
        assert!(svg.contains(base));
        // a hint on the *other* square leaves this one untouched:
        let svg = build_svg(&squares, view, egui::vec2(640.0, 640.0), false, Some((2, Zone::Center)), false);
        assert!(svg.contains(base));
        // center hover → the fill changes to the hover color, outline stays:
        let svg = build_svg(&squares, view, egui::vec2(640.0, 640.0), false, Some((1, Zone::Center)), false);
        assert!(svg.contains(
            r##"<rect x="70.00" y="70.00" width="20.00" height="20.00" rx="3" fill="#2563eb" stroke="#475569" stroke-width="0.8"/>"##
        ));
        // edge hover → the outline gets darker + wider, fill stays:
        let svg = build_svg(&squares, view, egui::vec2(640.0, 640.0), false, Some((1, Zone::EdgeX)), false);
        assert!(svg.contains(
            r##"<rect x="70.00" y="70.00" width="20.00" height="20.00" rx="3" fill="#ff7a59" stroke="#0f172a" stroke-width="1.6"/>"##
        ));
        // a corner hover also counts as the outline:
        let svg = build_svg(&squares, view, egui::vec2(640.0, 640.0), false, Some((1, Zone::Corner)), false);
        assert!(svg.contains(
            r##"<rect x="70.00" y="70.00" width="20.00" height="20.00" rx="3" fill="#ff7a59" stroke="#0f172a" stroke-width="1.6"/>"##
        ));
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
        let view = [0.0, 0.0, 160.0, 160.0];
        let saved = build_svg(&squares, view, egui::vec2(640.0, 640.0), false, None, true);
        // the metadata sits right after the <svg> tag, before the first
        // <rect>, and is properly closed:
        assert!(saved.find("<metadata>").is_some_and(|i| i < saved.find("<rect").unwrap()));
        assert!(saved.find("</metadata>").is_some_and(|i| i < saved.find("</svg>").unwrap()));
        // every rectangle's position + size is in the JSON — the same
        // numbers as the <rect> elements:
        for sq in &squares {
            let r = sq.rect();
            let expected = format!(
                "\"x\":{:.3},\"y\":{:.3},\"width\":{:.3},\"height\":{:.3}",
                r.min.x, r.min.y, r.width(), r.height()
            );
            assert!(saved.contains(&expected), "{saved}");
        }
        // ... plus the shape, the viewBox and the canvas size:
        assert!(saved.contains("\"shape\":\"rect\""));
        assert!(saved.contains("\"viewBox\":[0.000,0.000,160.000,160.000]"));
        assert!(saved.contains("\"canvas\":{\"width\":160.0,\"height\":160.0}"));
        // an empty image saves with an empty rectangles list:
        let saved_empty = build_svg(&[], view, egui::vec2(640.0, 640.0), false, None, true);
        assert!(saved_empty.contains("\"rectangles\":[]"));
        // the on-screen build never carries the metadata:
        let screen = build_svg(&squares, view, egui::vec2(640.0, 640.0), true, None, false);
        assert!(!screen.contains("<metadata>"));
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
        let view = [0.0, 0.0, 160.0, 160.0];
        let saved = build_svg(&squares, view, egui::vec2(640.0, 640.0), false, None, true);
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
        assert_eq!(
            loaded.iter().map(|s| s.id).collect::<Vec<_>>(),
            vec![1, 2]
        );
    }

    #[test]
    fn load_rejects_files_without_usable_metadata() {
        // the on-screen build (no <metadata> element):
        let screen =
            build_svg(&[sample_square(1)], [0.0, 0.0, 160.0, 160.0], egui::vec2(640.0, 640.0), true, None, false);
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
        let saved = build_svg(&[], [10.0, 10.0, 100.0, 100.0], egui::vec2(640.0, 640.0), false, None, true);
        let (loaded, view) = parse_saved_svg(&saved).unwrap();
        assert!(loaded.is_empty());
        assert_eq!(view, [10.0, 10.0, 100.0, 100.0]);
    }

    #[test]
    fn load_clamps_an_out_of_range_saved_view() {
        let svg = r#"<svg><metadata>{"viewBox":[500,500,100,100],"rectangles":[]}</metadata></svg>"#;
        let (_, view) = parse_saved_svg(svg).unwrap();
        // kept inside the placeable region [-240, 400]²:
        assert_eq!(view, [300.0, 300.0, 100.0, 100.0]);
        let svg = r#"<svg><metadata>{"viewBox":[0,0,2000,2000],"rectangles":[]}</metadata></svg>"#;
        let (_, view) = parse_saved_svg(svg).unwrap();
        // the zoom limits apply to a saved view too:
        assert_eq!(view[2], MAX_VIEW);
        assert_eq!(view[3], MAX_VIEW);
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
}
