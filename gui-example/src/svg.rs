use eframe::egui;

use crate::file_io::svg_metadata;
use crate::model::{Edges, Line, Rectangle, RectangleHint};
use crate::routing::{LineRouter, LineShape};
use crate::view::RASTER_OVERSAMPLE;

// The render style of every square: the `<rect>` attributes both the
// on-screen build (`build_screen_svg`) and the saved-file metadata
// (the `file_io` module's `svg_metadata`) are formatted from these —
// one source of truth.

/// How far a rectangle's outline is shifted from its fill (see
/// [`outline_color`]): 30% of the full 0–255 channel range —
/// `255 × 0.3 = 76.5`, written as the exactly-representable literal
/// `76.5_f32`, so the shift is exact for every integer channel.
pub(crate) const OUTLINE_DELTA: f32 = 76.5_f32;

/// Fill of the Line tool's pending endpoint — the first clicked square
/// of the line being placed (the `pending` screen aid): a strong
/// highlight, so the user sees which square the line would start from.
pub(crate) const FILL_PENDING: (u8, u8, u8) = (37, 99, 235); // #2563eb

/// Corner radius of every `<rect>` (SVG units) — shared by the rendered
/// rect and the saved-file metadata (one source of truth).
pub(crate) const RX: f32 = 3.0_f32;

/// Default outline width of a square (SVG units).
pub(crate) const STROKE_WIDTH: f32 = 0.8_f32;

/// Opacity of the Add tool's placement preview (a screen aid restyled
/// *inside the SVG* — see `build_screen_svg`): a 50% ghost — never
/// drawn with egui, never saved (the `file_io` module's `build_save_svg`
/// takes no preview).
pub(crate) const PREVIEW_OPACITY: f32 = 0.5_f32;

/// Stroke width of a placed line (SVG units): the same width as a
/// square's outline (`STROKE_WIDTH`).
pub(crate) const LINE_WIDTH: f32 = 0.8_f32;

/// The dash pattern of every dashed stroke (`stroke-dasharray`): the
/// Line tool's preview line, the Add tool's placement ghost, and the
/// router's dashed fallback line (the impossible-routing connection —
/// the minimum-stub rule, see the module docs of `crate::routing`) —
/// one source of truth.
pub(crate) const DASH_PATTERN: &str = "4 3";

/// The one hover cue all hover cases share — the square hover (center
/// → around the square, edge → one bar per selected edge) and the
/// Delete/Color tools' line hover (around the segment's bounding box) —
/// the `hint` / `line_hint` screen aids (on-screen builds only, see
/// `build_svg`): a `#808080` rect drawn on top of the hovered part and
/// expanded by `HOVER_HIGHLIGHT_MARGIN_PX` in all directions (corner
/// radius `HOVER_HIGHLIGHT_RADIUS_PX`), so the user sees exactly what a
/// left press will act on.
pub(crate) const HOVER_HIGHLIGHT: (u8, u8, u8) = (128, 128, 128); // #808080

/// Opacity of the hover highlight (see `HOVER_HIGHLIGHT`): 50% — the
/// hovered item stays visible underneath.
pub(crate) const HOVER_HIGHLIGHT_OPACITY: f32 = 0.5_f32;

/// How far the hover highlight extends beyond the hovered item, in
/// **screen pixels** (`build_svg` converts to SVG units with the
/// current scale, so it is 5 px on screen at any zoom): the same
/// screen-pixel unit the hit tests work in (`EDGE_BAND_PX`,
/// `LINE_HIT_PX`).
pub(crate) const HOVER_HIGHLIGHT_MARGIN_PX: f32 = 5.0_f32;

/// Corner radius of the hover highlight rect, in **screen pixels**
/// (the same unit and conversion as `HOVER_HIGHLIGHT_MARGIN_PX`) —
/// the highlight's rounded corners.
pub(crate) const HOVER_HIGHLIGHT_RADIUS_PX: f32 = 5.0_f32;

/// `#rrggbb` from a `Color32` (`r()`/`g()`/`b()` are methods in egui 0.29).
pub(crate) fn hex_color(c: egui::Color32) -> String {
    hex_rgb((c.r(), c.g(), c.b()))
}

/// `#rrggbb` from an `(r, g, b)` tuple.
pub(crate) fn hex_rgb(rgb: (u8, u8, u8)) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb.0, rgb.1, rgb.2)
}

/// A rectangle's outline: its fill **30% darker** — each channel moved
/// `OUTLINE_DELTA` (30% of the full 0–255 range) down. A channel that
/// cannot be darkened (the shift would fall below 0) is moved **30%
/// lighter** instead, so the outline always differs from the fill in a
/// visible way — the lighten branch fires for Carbon Black `#1f1f1f`
/// (→ `#6c6c6c`) and for fills carried over from older saved files
/// (e.g. the removed Onyx `#0b0a0a` → `#585757`).
pub(crate) fn outline_color(fill: egui::Color32) -> egui::Color32 {
    let shift = |c: u8| {
        let v = c as f32;
        if v >= OUTLINE_DELTA {
            (v - OUTLINE_DELTA).round() as u8
        } else {
            (v + OUTLINE_DELTA).round() as u8
        }
    };
    egui::Color32::from_rgb(shift(fill.r()), shift(fill.g()), shift(fill.b()))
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

/// The five "screen aids" the on-screen build can draw — the Select
/// tool's hover hint, the Add tool's placement ghost, the Delete
/// tool's hovered-line highlight, and the Line tool's
/// pending-endpoint highlight plus its live preview segment.
/// Bundled into one argument so [`build_screen_svg`] stays under
/// clippy's argument limit; the save path never passes any of them
/// (see [`BuildOptions::save`]). All `None` = a plain image (no aids).
#[derive(Clone, Copy, Default)]
pub(crate) struct ScreenAids {
    /// The hovered square + the edges the pointer is near
    /// (all `false` = its center) — drawn with the shared hover
    /// highlight (see `HOVER_HIGHLIGHT`): center → around the square,
    /// edge(s) → one bar per selected edge.
    pub(crate) hint: Option<RectangleHint>,
    /// The hovered line (the id of the placed line the cursor is over,
    /// in empty image space — set by the Delete or Color tool) — drawn
    /// with the shared hover highlight (see `HOVER_HIGHLIGHT`).
    pub(crate) line_hint: Option<u32>,
    /// The Add tool's placement ghost (a 50%-opacity dashed rect).
    pub(crate) preview: Option<Rectangle>,
    /// The Line tool's first-selected square (filled with the
    /// pending-endpoint highlight, `FILL_PENDING`).
    pub(crate) pending: Option<u32>,
    /// The Line tool's live preview: the two square ids whose facing
    /// edges the dashed line connects — the same grid-following shape as
    /// the placed lines (resolved against the
    /// squares at render time) — and the color the committed line will
    /// get (the **Color** tool's selected color — drawn at 50% opacity
    /// so the preview shows the line's actual color).
    pub(crate) preview_line: Option<(u32, u32, egui::Color32)>,
}

/// Build the on-screen SVG: the grid background (a screen aid), the
/// placed lines (below the squares), one `<rect>` per square, with the
/// current `view` as `viewBox` and `pixel_size` as the raster size (see
/// [`build_svg`]). `aids` carries the optional press cues (see
/// [`ScreenAids`]): `hint` and `line_hint` are drawn with the shared
/// hover highlight (see `HOVER_HIGHLIGHT`); a `pending` square is
/// highlighted with the pending-endpoint fill; `preview` (the
/// Add tool's placement ghost) is drawn as a 50%-opacity dashed
/// `<rect>` after the squares (on top); `preview_line` (the Line
/// tool's live line — the two square ids, resolved against `squares`
/// here) is drawn as a 50%-opacity dashed `<path>` (the same
/// axis-aligned shape as the placed lines) after the preview (on top of
/// everything). No metadata — the
/// on-screen build never carries it.
pub(crate) fn build_screen_svg(
    squares: &[Rectangle],
    lines: &[Line],
    view: egui::Rect,
    pixel_size: egui::Vec2,
    aids: ScreenAids,
) -> String {
    build_svg(squares, view, pixel_size, BuildOptions::screen(aids, lines))
}

/// What to include in an SVG build (see [`build_svg`]): named options
/// instead of a positional run of booleans and `Option`s — the two build
/// flavors (on-screen vs. saved file) each set a small, self-describing
/// subset via the [`BuildOptions::screen`] / [`BuildOptions::save`] constructors.
pub(crate) struct BuildOptions<'a> {
    /// Graph-paper grid background (a screen aid — on-screen builds only).
    with_grid: bool,
    /// The `<metadata>` reconstruction element (saved files only).
    with_metadata: bool,
    /// The placed lines (the two endpoint square ids each connects —
    /// resolved against the squares at render time). Part of the image:
    /// both build flavors carry them, and the saved file's metadata
    /// records them (see the `file_io` module's `svg_metadata`).
    lines: &'a [Line],
    /// The hover highlight: hovered square + edges (a screen aid — on-screen builds only).
    hint: Option<RectangleHint>,
    /// The hovered line (a screen aid — on-screen builds only).
    line_hint: Option<u32>,
    /// The Add tool's placement ghost (a screen aid — on-screen builds only).
    preview: Option<Rectangle>,
    /// The Line tool's first-selected square (filled with the
    /// pending-endpoint highlight, `FILL_PENDING` — a screen aid —
    /// on-screen builds only).
    pending: Option<u32>,
    /// The Line tool's live preview: the two square ids whose 90°
    /// edges the dashed segment connects (a screen aid —
    /// on-screen builds only), and the color the committed line will
    /// get.
    preview_line: Option<(u32, u32, egui::Color32)>,
}

impl<'a> BuildOptions<'a> {
    /// The on-screen flavor: grid + the screen aids (see
    /// [`ScreenAids`]), never metadata.
    fn screen(aids: ScreenAids, lines: &'a [Line]) -> Self {
        Self {
            with_grid: true,
            with_metadata: false,
            lines,
            hint: aids.hint,
            line_hint: aids.line_hint,
            preview: aids.preview,
            pending: aids.pending,
            preview_line: aids.preview_line,
        }
    }

    /// The saved-file flavor: no grid, no screen aids, with metadata.
    pub(crate) fn save(lines: &'a [Line]) -> Self {
        Self {
            with_grid: false,
            with_metadata: true,
            lines,
            hint: None,
            line_hint: None,
            preview: None,
            pending: None,
            preview_line: None,
        }
    }
}

/// The single SVG builder behind [`build_screen_svg`] and the
/// `file_io` module's `build_save_svg`: the optional grid background,
/// the placed lines (below the squares), and one `<rect>` per square,
/// with a custom `viewBox` (the region to rasterize) and raster size.
///
/// The grid (when `with_grid`) spans the full `view` (see [`grid_line_d`]),
/// so it stays visible while the view pans; it has no base fill, so the
/// panel shows through. The saved file is built with `with_grid = false`
/// — just the squares on a transparent background — and with
/// `with_metadata = true`: a `<metadata>` element carrying the JSON
/// reconstruction data (see the `file_io` module's `svg_metadata`). The
/// on-screen build never carries the metadata.
///
/// Every square carries an outline 30% darker than its own fill
/// (`outline_color`). `hint` (the hovered square + edges, a screen aid —
/// never passed by the save path) and `line_hint` (the hovered placed
/// line, a screen aid — never passed by the save path) are drawn
/// *inside the SVG* with the one shared hover highlight (see
/// `HOVER_HIGHLIGHT`): a `#808080` rect at 50% opacity, on top of the
/// hovered part and expanded by `HOVER_HIGHLIGHT_MARGIN_PX` (screen
/// pixels — converted to SVG units with the current scale) in all
/// directions (corner radius `HOVER_HIGHLIGHT_RADIUS_PX`): for a
/// square, around the square (center hover) or one
/// bar per selected edge (edge/corner hover — a press would resize
/// them); for a line, as a stroke along the line's shape — its width
/// plus `margin` on each side (square caps) — drawn after (on top of)
/// the squares, since the lines render below them. `pending` (the Line tool's first
/// endpoint, a screen aid — never passed by the save path) is filled
/// with the pending-endpoint highlight (`FILL_PENDING`). `preview` (the
/// Add tool's placement
/// ghost, a screen aid — never passed by the save path) is drawn *after*
/// the squares (on top): a 50%-opacity (`PREVIEW_OPACITY`) dashed
/// `<rect>` in the color the click will place, guiding where the square
/// will land before the click.
///
/// The shared hover highlight (see the `HOVER_HIGHLIGHT*` consts):
/// `r` expanded by `margin` in all directions — a `#808080` fill at
/// 50% opacity, corner radius `radius`, no stroke.
fn hover_highlight(r: egui::Rect, margin: f32, radius: f32) -> String {
    format!(
        r##"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" rx="{:.2}" fill="{}" fill-opacity="{:.2}"/>"##,
        r.min.x - margin,
        r.min.y - margin,
        r.width() + 2.0 * margin,
        r.height() + 2.0 * margin,
        radius,
        hex_rgb(HOVER_HIGHLIGHT),
        HOVER_HIGHLIGHT_OPACITY
    )
}

/// One bar per edge of `e` (a corner → two): each is the
/// `hover_highlight` of the degenerate rect spanning that edge's two
/// corners — expanded by `margin` in all directions, so the bar
/// straddles the edge (`margin` inside and out) and extends `margin`
/// beyond both endpoints.
fn edge_bars(svg: &mut String, r: egui::Rect, e: Edges, margin: f32, radius: f32) {
    if e.top {
        svg.push_str(&hover_highlight(
            egui::Rect::from_min_max(egui::pos2(r.min.x, r.min.y), egui::pos2(r.max.x, r.min.y)),
            margin,
            radius,
        ));
    }
    if e.bottom {
        svg.push_str(&hover_highlight(
            egui::Rect::from_min_max(egui::pos2(r.min.x, r.max.y), egui::pos2(r.max.x, r.max.y)),
            margin,
            radius,
        ));
    }
    if e.left {
        svg.push_str(&hover_highlight(
            egui::Rect::from_min_max(egui::pos2(r.min.x, r.min.y), egui::pos2(r.min.x, r.max.y)),
            margin,
            radius,
        ));
    }
    if e.right {
        svg.push_str(&hover_highlight(
            egui::Rect::from_min_max(egui::pos2(r.max.x, r.min.y), egui::pos2(r.max.x, r.max.y)),
            margin,
            radius,
        ));
    }
}

/// The `d` attribute of a line's `<path>`: `M` the first point (the
/// `from` connection point), `L` each subsequent point — the polyline
/// the grid router resolved (the straight case is the plain two-point
/// segment, the grid case adds the 90° bends — [`LineShape::points`]).
fn shape_path_d(shape: &LineShape) -> String {
    let mut d = String::new();
    for (i, p) in shape.points.iter().enumerate() {
        if i == 0 {
            d.push_str(&format!("M{:.2} {:.2}", p.x, p.y));
        } else {
            d.push_str(&format!("L{:.2} {:.2}", p.x, p.y));
        }
    }
    d
}

/// The squares are plain SVG elements — the app draws nothing itself; the
/// only pixels come from this string being rasterized by resvg.
pub(crate) fn build_svg(
    squares: &[Rectangle],
    view: egui::Rect,
    pixel_size: egui::Vec2,
    opts: BuildOptions<'_>,
) -> String {
    let BuildOptions {
        with_grid,
        with_metadata,
        lines,
        hint,
        line_hint,
        preview,
        pending,
        preview_line,
    } = opts;
    // The hover highlight's margin and corner radius in SVG units:
    // `HOVER_HIGHLIGHT_MARGIN_PX` / `HOVER_HIGHLIGHT_RADIUS_PX` are
    // distances in screen pixels, and since the raster is
    // `RASTER_OVERSAMPLE`× the display size, the display scale
    // (screen px per SVG unit) is
    // `pixel_size.x / RASTER_OVERSAMPLE / view.width()` — the pixel
    // distance in SVG units is the pixel distance divided by that
    // scale:
    let hover_margin = HOVER_HIGHLIGHT_MARGIN_PX * RASTER_OVERSAMPLE * view.width() / pixel_size.x;
    let hover_radius = HOVER_HIGHLIGHT_RADIUS_PX * RASTER_OVERSAMPLE * view.width() / pixel_size.x;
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
        svg.push_str(&svg_metadata(squares, lines, view));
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
    // The placed lines (part of the image — both build flavors): one
    // <path> per line, from its first endpoint square's facing edge to
    // the second's (the facing rule picks the edge each end lands on;
    // several lines sharing one edge are spaced evenly along it —
    // `LineRouter`). The travel between the two connection points
    // follows the routing grid derived from the connection points —
    // every segment runs horizontally or vertically, the bends are the
    // 90° corners of the grid path (`LineShape`) — and the lines are
    // drawn before (below) the
    // squares — a line never covers its endpoints. A line whose endpoint
    // square is missing (e.g. removed out-of-band) is skipped.
    // One layout for the whole pass (each shape query below is then
    // O(log S + log L) instead of re-scanning all lines per line):
    let endpoints = LineRouter::new(squares, lines);
    for line in lines {
        let Some(shape) = endpoints.shape_of(line) else {
            continue;
        };
        // Every line keeps its own color and width — the hovered line
        // (the `line_hint` screen aid — never passed by the save path)
        // gets the shared hover highlight after the squares, below. A
        // dashed fallback line (the router could not resolve a grid
        // route — the minimum-stub rule, see the module docs of
        // `crate::routing`) carries the shared dash pattern:
        let dash = if shape.dashed {
            format!(r#" stroke-dasharray="{}""#, DASH_PATTERN)
        } else {
            String::new()
        };
        let mut element = String::with_capacity(160);
        element.push_str(&format!(
            r##"<path d="{}" fill="none" stroke="{}" stroke-width="{:.1}""##,
            shape_path_d(&shape),
            hex_color(line.color),
            LINE_WIDTH
        ));
        element.push_str(&dash);
        element.push_str("/>");
        svg.push_str(&element);
    }
    // One <rect> per square (later squares paint over earlier ones — SVG
    // document order). The hovered square (the `hint`) gets the shared
    // hover highlight — a 50%-opaque `#808080` rect expanded by
    // `hover_margin` (corner radius `hover_radius`), drawn right after
    // the square's `<rect>`, i.e. on top: around the square when the
    // pointer is on its center, one bar per selected edge when it is
    // near an edge (a press would resize) — so the user sees what a
    // left press will act on. The Line
    // tool's pending square (the `pending` option — the first endpoint
    // of the line the user is placing) is filled with `FILL_PENDING`
    // instead: a state marker, not a hover case:
    for sq in squares {
        let r = sq.rect();
        let hinted = hint.filter(|h| h.id == sq.id);
        let fill = if pending == Some(sq.id) {
            hex_rgb(FILL_PENDING)
        } else {
            hex_color(sq.color)
        };
        // The rect's outline is 30% darker than its own fill (see
        // `outline_color`) — the hover cue is drawn on top, never a
        // restyled stroke:
        svg.push_str(&format!(
            r##"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" rx="{:.0}" fill="{}" stroke="{}" stroke-width="{:.1}"/>"##,
            r.min.x,
            r.min.y,
            r.width(),
            r.height(),
            RX,
            fill,
            hex_color(outline_color(sq.color)),
            STROKE_WIDTH
        ));
        if let Some(hinted) = hinted {
            if hinted.edges == Edges::NONE {
                // Center hover: the highlight around the whole square.
                svg.push_str(&hover_highlight(r, hover_margin, hover_radius));
            } else {
                // Edge/corner hover — a press would resize: only the
                // selected edge(s) are highlighted, one bar each.
                edge_bars(&mut svg, r, hinted.edges, hover_margin, hover_radius);
            }
        }
    }
    // The hovered line (the `line_hint` screen aid — never passed by the
    // save path): the shared hover highlight, hugging the line's shape —
    // the same 50%-opaque `#808080` as the squares', here as a stroke
    // along the line's segment(s): the line's own width plus `hover_margin`
    // on each side, square caps so the highlight extends `hover_margin`
    // past both endpoints — drawn after the squares (the lines render
    // below them, so the highlight must come after them to be visible).
    // A stroke hugs the bend without the compositing artifact two
    // per-segment rects would show there:
    let hovered_line = line_hint
        .and_then(|hinted_id| lines.iter().find(|l| l.id == hinted_id))
        .and_then(|line| endpoints.shape_of(line));
    if let Some(shape) = hovered_line {
        svg.push_str(&format!(
            r##"<path d="{}" fill="none" stroke="{}" stroke-opacity="{:.2}" stroke-width="{:.2}" stroke-linejoin="miter" stroke-linecap="square"/>"##,
            shape_path_d(&shape),
            hex_rgb(HOVER_HIGHLIGHT),
            HOVER_HIGHLIGHT_OPACITY,
            LINE_WIDTH + 2.0 * hover_margin
        ));
    }
    // Add-tool placement preview (a screen aid — never saved): drawn
    // after the squares, i.e. on top — a 50%-opacity dashed ghost in the
    // color the click will place.
    if let Some(sq) = preview {
        let r = sq.rect();
        let fill = hex_color(sq.color);
        // The ghost shows exactly what a click will place: the fill
        // plus its derived outline (both at 50% opacity):
        let stroke = hex_color(outline_color(sq.color));
        svg.push_str(&format!(
            r##"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" rx="{:.0}" fill="{}" fill-opacity="{:.2}" stroke="{}" stroke-opacity="{:.2}" stroke-width="{:.1}" stroke-dasharray="{}"/>"##,
            r.min.x,
            r.min.y,
            r.width(),
            r.height(),
            RX,
            fill,
            PREVIEW_OPACITY,
            stroke,
            PREVIEW_OPACITY,
            STROKE_WIDTH,
            DASH_PATTERN
        ));
    }
    // Line-tool preview (a screen aid — never saved): the dashed
    // polyline between the pending square's and the hovered
    // square's facing edges (the travel following the routing grid
    // derived from the connection points — the same `LineRouter` rule
    // as the placed lines),
    // drawn after everything (on top) — the
    // same 50%-opacity dashed idiom as the Add tool's ghost.
    if let Some((from_id, to_id, color)) = preview_line {
        // The candidate line counts itself in the edge spacing — it
        // shows the slot the line will have once placed (the router's
        // `preview_shape` appends it with the sentinel id); a missing
        // endpoint skips the preview.
        if let Some(shape) = LineRouter::preview_shape(squares, lines, from_id, to_id) {
            svg.push_str(&format!(
            r##"<path d="{}" fill="none" stroke="{}" stroke-opacity="{:.2}" stroke-width="{:.1}" stroke-dasharray="{}"/>"##,
            shape_path_d(&shape),
            hex_color(color),
            PREVIEW_OPACITY,
            LINE_WIDTH,
            DASH_PATTERN
            ));
        }
    }
    svg.push_str("</svg>");
    svg
}

#[cfg(test)]
#[path = "../test/svg_tests.rs"]
mod tests;
