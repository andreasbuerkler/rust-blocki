use eframe::egui;

use crate::model::{
    FILL_CENTER_HOVER, IMG_SIZE, MAX_VIEW, MIN_VIEW, PALETTE, PREVIEW_OPACITY, RX,
    STROKE_DEFAULT, STROKE_EDGE_HOVER, STROKE_EDGE_HOVER_WIDTH, STROKE_WIDTH,
    Edges, Square, SquareHint,
};
use crate::view::clamp_view;

/// `#rrggbb` from a `Color32` (`r()`/`g()`/`b()` are methods in egui 0.29).
pub(crate) fn hex_color(c: egui::Color32) -> String {
    hex_rgb((c.r(), c.g(), c.b()))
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
pub(crate) fn grid_line_d(view: egui::Rect, step: f32) -> String {
    let (x0, y0) = (view.min.x, view.min.y);
    let x1 = view.max.x;
    let y1 = view.max.y;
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
/// reconstruct it (see [`build_save_svg`]): every rectangle's id, shape,
/// position, size, corner radius and colors, plus the `viewBox` and the
/// canvas size.
///
/// The document is serialized from [`MetaDoc`] and [`MetaRect`] — the
/// same structs the loader deserializes (see [`parse_saved_svg`]) — so
/// the saved format has a single source. It contains no XML-special
/// characters (`<`, `>`, `&`), so it can be embedded as plain text in
/// the SVG's `<metadata>` element.
///
/// Every number is rounded to at most 2 decimals ([`round2`]) — the same
/// precision the `{:.2}` `<rect>` attributes use. Without it, the
/// `f32 → f64` conversion leaks a 15-digit tail into the JSON (e.g.
/// `12.831699371337891`).
///
/// Test: `saved_svg_metadata_numbers_use_at_most_two_decimals`.
pub(crate) fn svg_metadata(squares: &[Square], view: egui::Rect) -> String {
    let doc = MetaDoc {
        format: "squares-svg".into(),
        version: 1,
        generator: "gui-example".into(),
        view_box: Some([
            round2(view.min.x as f64),
            round2(view.min.y as f64),
            round2(view.width() as f64),
            round2(view.height() as f64),
        ]),
        canvas: Some(MetaCanvas {
            width: round2(IMG_SIZE as f64),
            height: round2(IMG_SIZE as f64),
        }),
        rectangles: squares
            .iter()
            .map(|sq| {
                let r = sq.rect();
                MetaRect {
                    id: Some(sq.id),
                    shape: Some("rect".into()),
                    x: round2(r.min.x as f64),
                    y: round2(r.min.y as f64),
                    width: round2(r.width() as f64),
                    height: round2(r.height() as f64),
                    rx: Some(round2(RX as f64)),
                    fill: Some(hex_color(sq.color)),
                    stroke: Some(hex_rgb(STROKE_DEFAULT)),
                    stroke_width: Some(round2(STROKE_WIDTH as f64)),
                }
            })
            .collect(),
    };
    // Only strings and numbers — serialization cannot fail.
    serde_json::to_string(&doc).expect("metadata is plain strings and numbers")
}

/// Round to 2 decimals: the saved file's number precision (the `<rect>`
/// attributes are formatted with `{:.2}`; the metadata JSON matches it —
/// see [`svg_metadata`]).
fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Build the on-screen SVG: the grid background (a screen aid) plus one
/// `<rect>` per square, with the current `view` as `viewBox` and
/// `pixel_size` as the raster size (see [`build_svg`]). `hint` restyles
/// the hovered square in place as a press cue; `preview` (the Add
/// tool's placement ghost, a screen aid — never passed by the save
/// path) is drawn as a 50%-opacity dashed `<rect>` after the squares
/// (on top). No metadata — the on-screen build never carries it.
pub(crate) fn build_screen_svg(
    squares: &[Square],
    view: egui::Rect,
    pixel_size: egui::Vec2,
    hint: Option<SquareHint>,
    preview: Option<Square>,
) -> String {
    build_svg(squares, view, pixel_size, BuildOptions::screen(hint, preview))
}

/// Build the saved-file SVG: the squares on a transparent background — no
/// grid — plus the `<metadata>` element carrying the JSON reconstruction
/// data (see [`svg_metadata`]), so the image can be rebuilt from the file
/// alone. The hover hint and the placement preview are screen aids and
/// are never saved.
pub(crate) fn build_save_svg(
    squares: &[Square],
    view: egui::Rect,
    pixel_size: egui::Vec2,
) -> String {
    build_svg(squares, view, pixel_size, BuildOptions::save())
}

/// What to include in an SVG build (see [`build_svg`]): named options
/// instead of a positional run of booleans and `Option`s — the two build
/// flavors (on-screen vs. saved file) each set a small, self-describing
/// subset via the [`BuildOptions::screen`] / [`BuildOptions::save`] constructors.
struct BuildOptions {
    /// Graph-paper grid background (a screen aid — on-screen builds only).
    with_grid: bool,
    /// The `<metadata>` reconstruction element (saved files only).
    with_metadata: bool,
    /// The hover highlight: hovered square + edges (a screen aid — on-screen builds only).
    hint: Option<SquareHint>,
    /// The Add tool's placement ghost (a screen aid — on-screen builds only).
    preview: Option<Square>,
}

impl BuildOptions {
    /// The on-screen flavor: grid + hover hint + placement ghost, never metadata.
    fn screen(hint: Option<SquareHint>, preview: Option<Square>) -> Self {
        Self {
            with_grid: true,
            with_metadata: false,
            hint,
            preview,
        }
    }

    /// The saved-file flavor: no grid, no screen aids, with metadata.
    fn save() -> Self {
        Self {
            with_grid: false,
            with_metadata: true,
            hint: None,
            preview: None,
        }
    }
}

/// The single SVG builder behind [`build_screen_svg`] and
/// [`build_save_svg`]: the optional grid background plus one `<rect>`
/// per square, with a custom `viewBox` (the region to rasterize) and
/// raster size.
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
/// (the hovered square + edges, a screen aid — never passed by the save
/// path) is drawn *inside the SVG* as a press cue: center → hover fill
/// (`FILL_CENTER_HOVER`); edge → one `<line>` per edge the pointer is
/// near (a corner → both of its edges) in `STROKE_EDGE_HOVER` @
/// `STROKE_EDGE_HOVER_WIDTH`, inset by the corner radius `RX` so it ends
/// where the rounded arc begins — drawn after (on top of) the square's
/// `<rect>`. `preview` (the Add tool's placement
/// ghost, a screen aid — never passed by the save path) is drawn *after*
/// the squares (on top): a 50%-opacity (`PREVIEW_OPACITY`) dashed
/// `<rect>` in the color the click will place, guiding where the square
/// will land before the click.
///
/// The per-edge hover highlight of one square (`r` = its rect, screen
/// space): one `<line>` per edge the pointer is near (a corner → both of
/// its edges), each inset by the corner radius `RX` at both ends so the
/// line ends where the rounded arc begins — stroked `STROKE_EDGE_HOVER`
/// at `STROKE_EDGE_HOVER_WIDTH` (the old whole-outline hover stroke).
/// Empty string for the center (all edges `false`).
fn edge_hint_lines(r: egui::Rect, edges: Edges) -> String {
    let stroke = hex_rgb(STROKE_EDGE_HOVER);
    let width = STROKE_EDGE_HOVER_WIDTH;
    let i = RX;
    let line = |x1: f32, y1: f32, x2: f32, y2: f32| {
        format!(
            r##"<line x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}" stroke="{}" stroke-width="{:.1}"/>"##,
            x1, y1, x2, y2, stroke, width
        )
    };
    let mut s = String::new();
    if edges.left {
        s.push_str(&line(r.min.x, r.min.y + i, r.min.x, r.max.y - i));
    }
    if edges.right {
        s.push_str(&line(r.max.x, r.min.y + i, r.max.x, r.max.y - i));
    }
    if edges.top {
        s.push_str(&line(r.min.x + i, r.min.y, r.max.x - i, r.min.y));
    }
    if edges.bottom {
        s.push_str(&line(r.min.x + i, r.max.y, r.max.x - i, r.max.y));
    }
    s
}

/// The squares are plain SVG elements — the app draws nothing itself; the
/// only pixels come from this string being rasterized by resvg.
fn build_svg(
    squares: &[Square],
    view: egui::Rect,
    pixel_size: egui::Vec2,
    opts: BuildOptions,
) -> String {
    let BuildOptions { with_grid, with_metadata, hint, preview } = opts;
    let mut svg = String::with_capacity(1024 + 112 * squares.len());
    svg.push_str(&format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{:.0}" height="{:.0}" viewBox="{:.2} {:.2} {:.2} {:.2}">"#,
        pixel_size.x, pixel_size.y, view.min.x, view.min.y, view.width(), view.height()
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
    // document order). The hovered square (the `hint`) is highlighted
    // *inside the SVG* so the user sees what a left press will do: center
    // → hover fill; edge → one <line> per edge the pointer is near (a
    // corner → both of its edges), drawn on top of the outline:
    for sq in squares {
        let r = sq.rect();
        let hint = hint.filter(|h| h.id == sq.id);
        let center_hint = matches!(hint, Some(SquareHint { edges: Edges::NONE, .. }));
        let fill = if center_hint {
            hex_rgb(FILL_CENTER_HOVER)
        } else {
            hex_color(sq.color)
        };
        // The rect keeps its default outline — the hover cue is drawn on
        // top, never a restyled stroke:
        svg.push_str(&format!(
            r##"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" rx="{:.0}" fill="{}" stroke="{}" stroke-width="{:.1}"/>"##,
            r.min.x,
            r.min.y,
            r.width(),
            r.height(),
            RX,
            fill,
            hex_rgb(STROKE_DEFAULT),
            STROKE_WIDTH
        ));
        if let Some(SquareHint { edges, .. }) = hint {
            svg.push_str(&edge_hint_lines(r, edges));
        }
    }
    // Add-tool placement preview (a screen aid — never saved): drawn
    // after the squares, i.e. on top — a 50%-opacity dashed ghost in the
    // color the click will place.
    if let Some(sq) = preview {
        let r = sq.rect();
        let c = hex_color(sq.color);
        svg.push_str(&format!(
            r##"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" rx="{:.0}" fill="{}" fill-opacity="{:.2}" stroke="{}" stroke-opacity="{:.2}" stroke-width="{:.1}" stroke-dasharray="4 3"/>"##,
            r.min.x,
            r.min.y,
            r.width(),
            r.height(),
            RX,
            c,
            PREVIEW_OPACITY,
            c,
            PREVIEW_OPACITY,
            STROKE_WIDTH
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
    // `hex.len()` above counts *bytes*, so a multi-byte 6-byte input
    // (e.g. `#你123`) would slip through and the byte slices below would
    // split a character — a panic. Requiring every byte to be an ASCII
    // hex digit first makes the slices safe (and the parses infallible).
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(egui::Color32::from_rgb(
        u8::from_str_radix(&hex[0..2], 16).ok()?,
        u8::from_str_radix(&hex[2..4], 16).ok()?,
        u8::from_str_radix(&hex[4..6], 16).ok()?,
    ))
}

/// The saved-file metadata document (see [`svg_metadata`]): the single
/// source for the schema — both the writer and the loader
/// ([`parse_saved_svg`]) serialize/deserialize these structs, so the
/// saved format cannot drift between the two.
///
/// The loader only *reads* `viewBox` and each rectangle's `x`/`y`/
/// `width`/`height`/`fill`; the rest (`format`, `version`, `generator`,
/// `canvas`, `id`, `shape`, `rx`, `stroke`, `stroke-width`) is written
/// for completeness so the saved file stays a self-describing standalone
/// SVG, but is deserialized and never used by the app. All of it is
/// tolerated when missing (`#[serde(default)]`), so hand-written or
/// older files still load.
#[derive(serde::Deserialize, serde::Serialize)]
pub(crate) struct MetaDoc {
    #[serde(default)]
    format: String,
    #[serde(default)]
    version: u32,
    #[serde(default)]
    generator: String,
    #[serde(rename = "viewBox", default)]
    view_box: Option<[f64; 4]>,
    #[serde(default)]
    canvas: Option<MetaCanvas>,
    #[serde(default)]
    rectangles: Vec<MetaRect>,
}

/// The canvas size recorded in the metadata: informational — the loader
/// ignores it (the view comes from `viewBox`).
#[derive(serde::Deserialize, serde::Serialize)]
pub(crate) struct MetaCanvas {
    width: f64,
    height: f64,
}

/// One rectangle entry of the saved-file metadata. `x`, `y`, `width`,
/// `height` are required (an entry without geometry is malformed and is
/// rejected by serde); `fill` is optional (a missing or unparseable
/// color falls back to a default); the rest are written for
/// completeness and may be missing in hand-written files.
#[derive(serde::Deserialize, serde::Serialize)]
pub(crate) struct MetaRect {
    #[serde(default)]
    id: Option<u32>,
    #[serde(default)]
    shape: Option<String>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    #[serde(default)]
    rx: Option<f64>,
    #[serde(default)]
    fill: Option<String>,
    #[serde(default)]
    stroke: Option<String>,
    #[serde(rename = "stroke-width", default)]
    stroke_width: Option<f64>,
}

/// The content of the `<metadata>` element of `svg`, or `None` when the
/// element is missing or empty.
pub(crate) fn metadata_text(svg: &str) -> Option<&str> {
    let start = svg.find("<metadata>")? + "<metadata>".len();
    // Search for the close tag *after* the open one: a stray
    // `</metadata>` earlier in the file would otherwise give
    // `end < start` and panic on the slice below.
    let end = svg[start..].find("</metadata>").map(|i| i + start)?;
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
pub(crate) fn parse_saved_svg(svg: &str) -> Result<(Vec<Square>, egui::Rect), String> {
    let json = metadata_text(svg).ok_or_else(|| {
        "no <metadata> element — is this a file saved by the Squares app?".to_owned()
    })?;
    let doc: MetaDoc =
        serde_json::from_str(json).map_err(|err| format!("invalid metadata JSON: {err}"))?;
    let mut squares = Vec::new();
    for (i, rect) in doc.rectangles.iter().enumerate() {
        let w = rect.width as f32;
        let h = rect.height as f32;
        if w <= 0.0_f32 || h <= 0.0_f32 {
            continue; // skip malformed entries
        }
        let color = rect
            .fill
            .as_deref()
            .and_then(color_from_hex)
            .unwrap_or(PALETTE[0]); // first palette color, like a new square
        squares.push(Square {
            id: (i + 1) as u32,
            center: egui::pos2(rect.x as f32 + w / 2.0_f32, rect.y as f32 + h / 2.0_f32),
            size: egui::vec2(w, h),
            color,
        });
    }
    let mut view = doc
        .view_box
        .map(|[x, y, w, h]| {
            egui::Rect::from_min_size(egui::pos2(x as f32, y as f32), egui::vec2(w as f32, h as f32))
        })
        .unwrap_or(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(IMG_SIZE, IMG_SIZE),
        ));
    let size = egui::vec2(
        view.width().clamp(MIN_VIEW, MAX_VIEW),
        view.height().clamp(MIN_VIEW, MAX_VIEW),
    );
    view = egui::Rect::from_min_size(view.min, size);
    view = clamp_view(view);
    Ok((squares, view))
}

#[cfg(test)]
#[path = "../tests/unit/svg_tests.rs"]
mod tests;
