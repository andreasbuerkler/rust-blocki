use eframe::egui;

use crate::file_io::svg_metadata;
use crate::model::{Edges, Line, LineEndpointLayout, Rectangle, RectangleHint};

// The render style of every square: the `<rect>` attributes both the
// on-screen build (`build_screen_svg`) and the saved-file metadata
// (the `file_io` module's `svg_metadata`) are formatted from these —
// one source of truth.

/// How far a rectangle's outline is shifted from its fill (see
/// [`outline_color`]): 30% of the full 0–255 channel range —
/// `255 × 0.3 = 76.5`, written as the exactly-representable literal
/// `76.5_f32`, so the shift is exact for every integer channel.
pub(crate) const OUTLINE_DELTA: f32 = 76.5_f32;

/// Rectangle outline when the outline band is hovered / being resized:
/// clearly darker (and thicker), so a left press there reads as "resize".
pub(crate) const STROKE_EDGE_HOVER: (u8, u8, u8) = (15, 23, 42); // #0f172a

/// Rectangle fill when the center is hovered / being moved: a strong
/// highlight, so a left press there reads as "move".
pub(crate) const FILL_CENTER_HOVER: (u8, u8, u8) = (37, 99, 235); // #2563eb

/// Corner radius of every `<rect>` (SVG units) — shared by the rendered
/// rect and the saved-file metadata (one source of truth).
pub(crate) const RX: f32 = 3.0_f32;

/// Default outline width of a square (SVG units).
pub(crate) const STROKE_WIDTH: f32 = 0.8_f32;

/// Outline width when a square's outline band is hovered / being resized
/// (SVG units): clearly wider than the default, so a left press there
/// reads as "resize" (the restyle in `build_svg`).
pub(crate) const STROKE_EDGE_HOVER_WIDTH: f32 = 1.6_f32;

/// Opacity of the Add tool's placement preview (a screen aid restyled
/// *inside the SVG* — see `build_screen_svg`): a 50% ghost — never
/// drawn with egui, never saved (the `file_io` module's `build_save_svg`
/// takes no preview).
pub(crate) const PREVIEW_OPACITY: f32 = 0.5_f32;

/// Stroke width of a placed line (SVG units): the same width as a
/// square's outline (`STROKE_WIDTH`).
pub(crate) const LINE_WIDTH: f32 = 0.8_f32;

/// Stroke width of a placed line hovered with the **Delete** or
/// **Color** tool (the `line_hint` screen aid — on-screen builds
/// only): 2× the default `LINE_WIDTH` — exactly the width a square's
/// edge hover gets (`STROKE_EDGE_HOVER_WIDTH`) — with the same
/// `STROKE_EDGE_HOVER` color, so the line under the cursor reads as
/// "a left press removes it" (Delete) or "a left press recolors it"
/// (Color).
pub(crate) const LINE_HOVER_WIDTH: f32 = 1.6_f32;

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
    /// (all `false` = its center).
    pub(crate) hint: Option<RectangleHint>,
    /// The hovered line (the id of the placed line the cursor is over,
    /// in empty image space — set by the Delete or Color tool) —
    /// restyled in place with a thicker, darker stroke
    /// (`STROKE_EDGE_HOVER` @ `LINE_HOVER_WIDTH` — the same restyle a
    /// square's edge hover gets).
    pub(crate) line_hint: Option<u32>,
    /// The Add tool's placement ghost (a 50%-opacity dashed rect).
    pub(crate) preview: Option<Rectangle>,
    /// The Line tool's first-selected square (highlighted like a
    /// center hover).
    pub(crate) pending: Option<u32>,
    /// The Line tool's live preview: the two square ids whose facing
    /// edge midpoints the dashed segment connects (resolved against the
    /// squares at render time) and the color the committed line will
    /// get (the **Color** tool's selected color — drawn at 50% opacity
    /// so the preview shows the line's actual color).
    pub(crate) preview_line: Option<(u32, u32, egui::Color32)>,
}

/// Build the on-screen SVG: the grid background (a screen aid), the
/// placed lines (below the squares), one `<rect>` per square, with the
/// current `view` as `viewBox` and `pixel_size` as the raster size (see
/// [`build_svg`]). `aids` carries the optional press cues (see
/// [`ScreenAids`]): `hint` restyles the hovered square in place;
/// `line_hint` restyles the hovered placed line in place (the Delete
/// or Color tool's "a left press acts on it" cue); a `pending` square is
/// highlighted like a center hover; `preview` (the
/// Add tool's placement ghost) is drawn as a 50%-opacity dashed
/// `<rect>` after the squares (on top); `preview_line` (the Line
/// tool's live facing-edge segment — the two square ids, resolved
/// against `squares` here) is drawn as a 50%-opacity dashed `<line>`
/// after the preview (on top of everything). No metadata — the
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
    /// The Line tool's first-selected square (highlighted like a center
    /// hover — a screen aid — on-screen builds only).
    pending: Option<u32>,
    /// The Line tool's live preview: the two square ids whose facing
    /// edge midpoints the dashed segment connects (a screen aid —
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
/// (`outline_color`); `hint`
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
    // <line> per line, from its first endpoint square's facing edge to
    // the second's (the pair of edges facing each other; several lines
    // sharing an edge are spaced evenly along it —
    // `LineEndpointLayout`),
    // drawn before (below) the squares — a line never covers its
    // endpoints. A line whose endpoint square is missing (e.g. removed
    // out-of-band) is skipped.
    // One layout for the whole pass (each endpoint query below is then
    // O(log S + log L) instead of re-scanning all lines per endpoint):
    let endpoints = LineEndpointLayout::new(squares, lines);
    for line in lines {
        let Some((from_p, to_p)) = endpoints.endpoints_of(line) else {
            continue;
        };
        // The Delete/Color tool's hovered line (the `line_hint` screen
        // aid — never passed by the save path) is restyled in place —
        // thicker and darker (the same restyle a square's edge hover
        // gets), so a left press reads as "remove this line" (Delete)
        // or "recolor this line" (Color); the other lines keep their
        // own color.
        let (stroke, width) = if line_hint == Some(line.id) {
            (hex_rgb(STROKE_EDGE_HOVER), LINE_HOVER_WIDTH)
        } else {
            (hex_color(line.color), LINE_WIDTH)
        };
        svg.push_str(&format!(
            r##"<line x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}" stroke="{}" stroke-width="{:.1}"/>"##,
            from_p.x,
            from_p.y,
            to_p.x,
            to_p.y,
            stroke,
            width
        ));
    }
    // One <rect> per square (later squares paint over earlier ones — SVG
    // document order). The hovered square (the `hint`) is highlighted
    // *inside the SVG* so the user sees what a left press will do: center
    // → hover fill; edge → one <line> per edge the pointer is near (a
    // corner → both of its edges), drawn on top of the outline. The
    // Line tool's pending square (the `pending` option) is highlighted
    // like a center hover — it is the first endpoint of the line the
    // user is placing:
    for sq in squares {
        let r = sq.rect();
        let hint = hint.filter(|h| h.id == sq.id);
        let center_hint = matches!(
            hint,
            Some(RectangleHint {
                edges: Edges::NONE,
                ..
            })
        ) || pending == Some(sq.id);
        let fill = if center_hint {
            hex_rgb(FILL_CENTER_HOVER)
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
        if let Some(RectangleHint { edges, .. }) = hint {
            svg.push_str(&edge_hint_lines(r, edges));
        }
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
            r##"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" rx="{:.0}" fill="{}" fill-opacity="{:.2}" stroke="{}" stroke-opacity="{:.2}" stroke-width="{:.1}" stroke-dasharray="4 3"/>"##,
            r.min.x,
            r.min.y,
            r.width(),
            r.height(),
            RX,
            fill,
            PREVIEW_OPACITY,
            stroke,
            PREVIEW_OPACITY,
            STROKE_WIDTH
        ));
    }
    // Line-tool preview (a screen aid — never saved): the dashed
    // facing-edge segment between the pending square and the
    // square under the pointer (the same `LineEndpointLayout` rule as the
    // placed lines), drawn after everything (on top) — the
    // same 50%-opacity dashed idiom as the Add tool's ghost. The
    // candidate line counts itself in the edge spacing — it shows the
    // slot the line will have once placed; a missing endpoint skips
    // the preview.
    if let Some((from_id, to_id, color)) = preview_line {
        // `u32::MAX` as the id: line ids count up from 1
        // (`AddState::next_line_id`), so the candidate cannot collide
        // with a placed line's id in the sort order.
        let mut lines = lines.to_vec();
        lines.push(Line {
            id: u32::MAX,
            from: from_id,
            to: to_id,
            color,
        });
        let candidate = lines.last().expect("the candidate line was just pushed");
        if let Some((from_p, to_p)) =
            LineEndpointLayout::new(squares, &lines).endpoints_of(candidate)
        {
            svg.push_str(&format!(
            r##"<line x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}" stroke="{}" stroke-opacity="{:.2}" stroke-width="{:.1}" stroke-dasharray="4 3"/>"##,
            from_p.x,
            from_p.y,
            to_p.x,
            to_p.y,
            hex_color(color),
            PREVIEW_OPACITY,
            LINE_WIDTH
            ));
        }
    }
    svg.push_str("</svg>");
    svg
}

#[cfg(test)]
#[path = "../test/svg_tests.rs"]
mod tests;
