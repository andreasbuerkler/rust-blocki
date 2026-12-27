use eframe::egui;

use crate::file_io::svg_metadata;
use crate::model::{Edges, Line, Rectangle, RectangleHint, Selection};
use crate::routing::{self, RoutedLine};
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

/// The one hover cue all hover cases share — the square hover (center
/// → around the square, edge → one bar per selected edge) and the
/// Delete/Color tools' line hover (along the segment) — the `hint` /
/// `line_hint` screen aids (on-screen builds only, see `build_svg`): a
/// 50%-opaque `#808080` cue drawn on top of the hovered part, so the
/// user sees exactly what a left press will act on. For a square it is
/// a rect expanded by `HOVER_HIGHLIGHT_MARGIN_PX` in all directions
/// (corner radius `HOVER_HIGHLIGHT_RADIUS_PX`); for a line it is a
/// transparent `<line>` following the segment itself, widened by the
/// **same** margin on each side with round caps — the same stadium the
/// edge bars are (`HOVER_HIGHLIGHT_RADIUS_PX` equals the margin, so
/// their rounded ends have the same radius as the line's caps).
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
/// the highlight's rounded corners. Equal to the margin, so the edge
/// bars (and the line highlight's round caps) are full stadiums.
pub(crate) const HOVER_HIGHLIGHT_RADIUS_PX: f32 = 5.0_f32;

/// Length of one dash of the marquee (the Select tool's rubber band,
/// the `marquee` screen aid), in **screen pixels** — converted to SVG
/// units with the same formula as the hover highlight's margin, so the
/// dash stays 4 px on screen at any zoom.
pub(crate) const MARQUEE_DASH_PX: f32 = 4.0_f32;

/// Gap between two dashes of the marquee, in **screen pixels** (the
/// same unit and conversion as `MARQUEE_DASH_PX`).
pub(crate) const MARQUEE_GAP_PX: f32 = 2.0_f32;

/// Stroke width of the marquee, in **screen pixels** (the same unit
/// and conversion as `MARQUEE_DASH_PX`) — a thin cue, thinner than a
/// square's outline is wide on screen.
pub(crate) const MARQUEE_WIDTH_PX: f32 = 1.5_f32;

/// `#rrggbb` from a `Color32` (`r()`/`g()`/`b()` are methods in egui 0.29).
pub(crate) fn hex_color(c: egui::Color32) -> String {
    hex_rgb((c.r(), c.g(), c.b()))
}

/// `#rrggbb` from an `(r, g, b)` tuple.
pub(crate) fn hex_rgb(rgb: (u8, u8, u8)) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb.0, rgb.1, rgb.2)
}

/// One routed line as an SVG `<polyline>` through its points — the
/// placed-line render (no dash, no opacity). The unroutable fallback
/// (a dashed straight center-to-center `<line>`) and the previews carry
/// their own formats below.
fn routed_polyline(points: &[egui::Pos2], stroke: &str, width: f32) -> String {
    let pts: Vec<String> = points
        .iter()
        .map(|p| format!("{:.2},{:.2}", p.x, p.y))
        .collect();
    format!(
        r##"<polyline points="{}" fill="none" stroke="{}" stroke-width="{:.1}"/>"##,
        pts.join(" "),
        stroke,
        width
    )
}

/// The SVG fragment for one placed line: the routed `<polyline>` in the
/// line's own color, or the dashed center-to-center fallback when the
/// line is **unroutable** — or `None` when an endpoint rectangle is
/// missing from `squares` (the line is skipped — there is no center to
/// draw the fallback to).
fn routed_line(line: &Line, routed: &RoutedLine, squares: &[Rectangle]) -> Option<String> {
    if let Some(points) = &routed.path {
        return Some(routed_polyline(points, &hex_color(line.color), LINE_WIDTH));
    }
    let from = squares.iter().find(|s| s.id == line.from)?;
    let to = squares.iter().find(|s| s.id == line.to)?;
    Some(unroutable_line(
        from,
        to,
        &hex_color(line.color),
        LINE_WIDTH,
        None,
    ))
}

/// The unroutable fallback: a dashed straight `<line>` between the two
/// rectangle centers (drawn below the rectangles — only the part
/// between the borders shows). `opacity` is `Some` for the Line tool's
/// preview (the 50% ghost), `None` for a placed line.
fn unroutable_line(
    from: &Rectangle,
    to: &Rectangle,
    stroke: &str,
    width: f32,
    opacity: Option<f32>,
) -> String {
    let opacity = opacity
        .map(|o| format!(r##" stroke-opacity="{:.2}""##, o))
        .unwrap_or_default();
    format!(
        r##"<line x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}" stroke="{}"{opacity} stroke-width="{:.1}" stroke-dasharray="4 3"/>"##,
        from.center.x, from.center.y, to.center.x, to.center.y, stroke, width
    )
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

/// The "screen aids" the on-screen build can draw — the Select tool's
/// hover hint, the Add tool's placement ghost, the Delete tool's
/// hovered-line highlight, the Line tool's pending-endpoint highlight
/// plus its live preview segment, the group **selection** highlight,
/// the paste **ghost** and the Select tool's marquee (rubber band).
/// Bundled into one argument so [`build_screen_svg`] stays under
/// clippy's argument limit; the save path never passes any of them
/// (see [`BuildOptions::save`]). All empty = a plain image (no aids).
///
/// **Not `Copy`** (was `Copy` before the group-selection aids): the
/// `selection` field holds a [`Selection`] with two `Vec`s, which is
/// only `Clone`. The single construction site (`ImageView`'s
/// `reraster_if_needed`) builds the bundle and moves it into
/// [`build_screen_svg`] once per re-raster, and every test constructs
/// it inline — nothing copies or reuses one, so dropping `Copy` costs
/// nothing and avoids cloning the selection's vectors per frame.
#[derive(Clone, Default)]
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
    /// The Line tool's live preview: the two square ids the dashed
    /// preview connects (the candidate's routed points, resolved
    /// against the squares at render time — or the dashed
    /// center-to-center fallback when unroutable) and the color the
    /// committed line will get (the **Color** tool's selected color —
    /// drawn at 50% opacity so the preview shows the line's actual
    /// color).
    pub(crate) preview_line: Option<(u32, u32, egui::Color32)>,
    /// The current group selection (the selected rectangle and line
    /// ids, from the marquee or a paste) — each selected square gets
    /// the shared hover highlight around the **whole** square, each
    /// selected line the shared hover highlight along its routed
    /// points (the same cues as `hint`/`line_hint`, drawn on top of
    /// them). Empty = nothing selected.
    pub(crate) selection: Selection,
    /// The marquee (rubber band) of the Select tool's left-drag on
    /// empty image space, in SVG units — a dashed 50%-opacity
    /// `#808080` stroke rect (see the `MARQUEE_*` consts). The two
    /// corners may come in any order (an up-left drag has them
    /// swapped): the build normalizes defensively. `None` = no drag
    /// in progress.
    pub(crate) marquee: Option<egui::Rect>,
    /// The paste-mode ghosts: the copied squares at their final
    /// positions (the caller computes them from the clipboard each
    /// frame via [`crate::document::Clipboard::ghost_rects`]) — each
    /// drawn as a 50%-opacity rect in its own color, after the placed
    /// squares. `None` (or empty) = not in paste mode. Lines appear
    /// only after the commit, so the ghosts carry squares only.
    pub(crate) paste_ghost: Option<Vec<Rectangle>>,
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
/// tool's live preview — the two square ids, the candidate routed
/// against `squares` here) is drawn as a 50%-opacity dashed
/// `<polyline>` (or the dashed center-to-center `<line>` fallback when
/// unroutable) after the preview; then the group-selection aids, in
/// order: `selection` (the shared hover highlight on every selected
/// square and line), `paste_ghost` (the paste-mode ghost squares),
/// and `marquee` last (the dashed rubber band, on top of everything).
/// No metadata — the on-screen build never carries it.
pub(crate) fn build_screen_svg(
    squares: &[Rectangle],
    lines: &[Line],
    view: egui::Rect,
    pixel_size: egui::Vec2,
    aids: ScreenAids,
    routed: Option<&[RoutedLine]>,
) -> String {
    build_svg(
        squares,
        view,
        pixel_size,
        BuildOptions::screen(aids, lines, routed),
    )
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
    /// The Line tool's live preview: the two square ids the dashed
    /// preview connects (the candidate's routed points — a screen aid —
    /// on-screen builds only), and the color the committed line will
    /// get.
    preview_line: Option<(u32, u32, egui::Color32)>,
    /// The current group selection (the selected rectangle and line
    /// ids — a screen aid — on-screen builds only; empty = nothing
    /// selected): every selected square and line gets the shared hover
    /// highlight on top of the image.
    selection: Selection,
    /// The Select tool's marquee (rubber band) in SVG units (a screen
    /// aid — on-screen builds only): the dashed 50%-opacity
    /// `#808080` stroke rect of the left-drag on empty image space.
    marquee: Option<egui::Rect>,
    /// The paste-mode ghost squares at their final positions (a screen
    /// aid — on-screen builds only): each drawn as a 50%-opacity rect
    /// in its own color, after the placed squares.
    paste_ghost: Option<Vec<Rectangle>>,
    /// The placed lines' routes: `None` routes them here (the tests and
    /// the save path); the screen path passes the `ImageView`'s cached
    /// [`crate::routing::route_all`] result — one routing per document
    /// geometry, not one per frame (the hover hit tests and the re-raster
    /// share it).
    routed: Option<&'a [RoutedLine]>,
}

impl<'a> BuildOptions<'a> {
    /// The on-screen flavor: grid + the screen aids (see
    /// [`ScreenAids`]), never metadata.
    fn screen(
        aids: ScreenAids,
        lines: &'a [Line],
        routed: Option<&'a [RoutedLine]>,
    ) -> Self {
        Self {
            with_grid: true,
            with_metadata: false,
            lines,
            hint: aids.hint,
            line_hint: aids.line_hint,
            preview: aids.preview,
            pending: aids.pending,
            preview_line: aids.preview_line,
            selection: aids.selection,
            marquee: aids.marquee,
            paste_ghost: aids.paste_ghost,
            routed,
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
            // S2: the selection highlight, the marquee and the paste
            // ghosts are screen aids — the save constructor zeroes
            // them, so a save build can never carry them.
            selection: Selection::default(),
            marquee: None,
            paste_ghost: None,
            routed: None,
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
/// never passed by the save path) is drawn *inside the SVG* with the one
/// shared hover highlight (see `HOVER_HIGHLIGHT`): a `#808080` rect at
/// 50% opacity, on top of the hovered part and expanded by
/// `HOVER_HIGHLIGHT_MARGIN_PX` (screen pixels — converted to SVG units
/// with the current scale) in all directions (corner radius
/// `HOVER_HIGHLIGHT_RADIUS_PX`): around the square (center hover) or one
/// bar per selected edge (edge/corner hover — a press would resize
/// them). `line_hint` (the hovered placed line, a screen aid — never
/// passed by the save path) gets the same cue *along* the segment: a
/// transparent round-capped `<line>` following the line itself, widened
/// by the same `HOVER_HIGHLIGHT_MARGIN_PX` margin on each side (see
/// `line_hover_highlight`), drawn after (on top of) the squares, since
/// the lines render below them. `pending` (the Line tool's first
/// endpoint, a screen aid — never passed by the save path) is filled
/// with the pending-endpoint highlight (`FILL_PENDING`). `preview` (the
/// Add tool's placement
/// ghost, a screen aid — never passed by the save path) is drawn *after*
/// the squares (on top): a 50%-opacity (`PREVIEW_OPACITY`) dashed
/// `<rect>` in the color the click will place, guiding where the square
/// will land before the click.
///
/// The group-selection aids (all screen aids — never passed by the
/// save path, in draw order): `selection` highlights every selected
/// square with the shared hover highlight around the whole square and
/// every selected line along its routed points (the unroutable
/// fallback geometry included, missing endpoints skipped — the same
/// resolution as `line_hint`); `paste_ghost` draws one translucent
/// rect per paste-mode ghost square (its own fill and derived outline
/// at `PREVIEW_OPACITY`, after the squares); `marquee` draws the
/// Select tool's rubber band last, on top of everything: a dashed,
/// no-fill `HOVER_HIGHLIGHT` rect at `HOVER_HIGHLIGHT_OPACITY`, its
/// dash/gap/width the `MARQUEE_*_PX` consts converted to SVG units
/// (normalized defensively — the drag's two corners may come swapped).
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

/// The hovered line's highlight (the `line_hint` screen aid): the one
/// shared hover highlight (`HOVER_HIGHLIGHT` at
/// `HOVER_HIGHLIGHT_OPACITY`) **along** the routed line — a transparent
/// `<polyline>` following the line's own points, widened by `margin`
/// (the same `HOVER_HIGHLIGHT_MARGIN_PX` the square highlight uses,
/// already converted to SVG units) on each side (stroke width
/// `2 × margin`) with round caps and joins — the same full stadium the
/// square's edge bars have.
fn polyline_hover_highlight(points: &[egui::Pos2], margin: f32) -> String {
    let pts: Vec<String> = points
        .iter()
        .map(|p| format!("{:.2},{:.2}", p.x, p.y))
        .collect();
    format!(
        r##"<polyline points="{}" fill="none" stroke="{}" stroke-opacity="{:.2}" stroke-width="{:.1}" stroke-linecap="round" stroke-linejoin="round"/>"##,
        pts.join(" "),
        hex_rgb(HOVER_HIGHLIGHT),
        HOVER_HIGHLIGHT_OPACITY,
        2.0 * margin
    )
}

/// The points a line's shared hover highlight follows (the
/// `line_hint` and the selection line aids): the routed polyline's
/// points, or — for an **unroutable** line — the fallback geometry the
/// line itself renders with, the straight segment between the two
/// rectangle centers. `None` when an endpoint rectangle is missing
/// from `squares` (there is no center to draw the fallback to — the
/// line is skipped, like its own render).
fn highlight_points(
    line: &Line,
    routed: &RoutedLine,
    squares: &[Rectangle],
) -> Option<Vec<egui::Pos2>> {
    if let Some(points) = &routed.path {
        return Some(points.clone());
    }
    let from = squares.iter().find(|s| s.id == line.from)?;
    let to = squares.iter().find(|s| s.id == line.to)?;
    Some(vec![from.center, to.center])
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

/// The marquee (rubber band) of the Select tool's left-drag on empty
/// image space (the `marquee` screen aid): a dashed, no-fill rect in
/// the hover-highlight grey (`HOVER_HIGHLIGHT`) at
/// `HOVER_HIGHLIGHT_OPACITY` — the same cue family as the hover
/// highlight, stroke only. `m` must be normalized (min ≤ max on both
/// axes — the caller does it defensively); `dash`, `gap` and `width`
/// are already converted to SVG units (the `MARQUEE_*_PX` consts).
fn marquee_rect(m: egui::Rect, dash: f32, gap: f32, width: f32) -> String {
    format!(
        r##"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" fill="none" stroke="{}" stroke-opacity="{:.2}" stroke-width="{:.2}" stroke-dasharray="{:.2} {:.2}"/>"##,
        m.min.x,
        m.min.y,
        m.width(),
        m.height(),
        hex_rgb(HOVER_HIGHLIGHT),
        HOVER_HIGHLIGHT_OPACITY,
        width,
        dash,
        gap
    )
}

/// One paste-mode ghost square (the `paste_ghost` screen aid): the
/// square's own fill and its fill-derived outline (`outline_color`,
/// R2), both at `PREVIEW_OPACITY` — a clearly translucent preview of
/// what the paste will place at this spot. The stroke is **solid**,
/// not dashed like the Add tool's ghost: the ghost shows the exact
/// final look of the pasted square (the marquee is the dashed cue),
/// and `rx`/`stroke-width` match a real square's.
fn paste_ghost_rect(sq: &Rectangle) -> String {
    let r = sq.rect();
    format!(
        r##"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" rx="{:.0}" fill="{}" fill-opacity="{:.2}" stroke="{}" stroke-opacity="{:.2}" stroke-width="{:.1}"/>"##,
        r.min.x,
        r.min.y,
        r.width(),
        r.height(),
        RX,
        hex_color(sq.color),
        PREVIEW_OPACITY,
        hex_color(outline_color(sq.color)),
        PREVIEW_OPACITY,
        STROKE_WIDTH
    )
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
        selection,
        marquee,
        paste_ghost,
        routed,
    } = opts;
    // The routes: the caller's cached result when it has one (the screen
    // path — one routing per document geometry), else routed here (the
    // save path and the tests).
    let routed_owned;
    let routed = match routed {
        Some(r) => std::borrow::Cow::Borrowed(r),
        None => {
            routed_owned = routing::route_all(squares, lines);
            std::borrow::Cow::Owned(routed_owned)
        }
    };
    let routed = routed.as_ref();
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
    // The marquee's dash, gap and stroke width in SVG units — the same
    // screen-pixel conversion as the hover highlight above, so the
    // rubber band keeps its look at any zoom:
    let marquee_dash = MARQUEE_DASH_PX * RASTER_OVERSAMPLE * view.width() / pixel_size.x;
    let marquee_gap = MARQUEE_GAP_PX * RASTER_OVERSAMPLE * view.width() / pixel_size.x;
    let marquee_width = MARQUEE_WIDTH_PX * RASTER_OVERSAMPLE * view.width() / pixel_size.x;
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
    // routed orthogonal `<polyline>` per line (the `routing` module's
    // deterministic router: perpendicular exits, 90° bends, the
    // clearances — 5 units to the rectangle edges, 1 unit between
    // lines — see that module), drawn before (below) the squares —
    // a line never covers its endpoints. A line whose endpoint square is
    // missing (e.g. removed out-of-band) is skipped. An **unroutable**
    // line (no feasible path — the router found none for any edge pair)
    // is drawn as the dashed fallback: a straight `<line>` between the
    // two rectangle centers, below the rectangles — only the part
    // between the borders shows.
    // One routing pass for the whole build (every line below is then a
    // lookup, not a re-route) — or the caller's cached routes:
    // `let routed = routing::route_all(squares, lines);` when none was
    // passed (the shadowing `routed` above).
    for (line, routed) in lines.iter().zip(routed.iter()) {
        match routed_line(line, routed, squares) {
            Some(fragment) => svg.push_str(&fragment),
            None => continue, // a missing endpoint square skips the line
        }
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
    // save path): the shared hover highlight *along* the routed line — a
    // transparent gray `<polyline>` following the line's own points
    // (see `polyline_hover_highlight`), drawn after the squares — the
    // lines render below them, so the highlight must come after them to
    // be visible:
    let hovered = line_hint.and_then(|hinted_id| lines.iter().position(|l| l.id == hinted_id));
    if let Some(idx) = hovered {
        // The highlight follows the routed points — or the fallback
        // segment (the two centers) for an unroutable line (see
        // `highlight_points`); a missing endpoint skips it.
        if let Some(points) = highlight_points(&lines[idx], &routed[idx], squares) {
            svg.push_str(&polyline_hover_highlight(&points, hover_margin));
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
    // preview of the line the next click would commit — the candidate
    // routed through the same deterministic router against the placed
    // lines and squares (it shows the route the line will have once
    // placed), drawn after everything (on top) — the same 50%-opacity
    // dashed idiom as the Add tool's ghost. A candidate that would be
    // unroutable previews as the dashed center-to-center fallback. A
    // missing endpoint rectangle skips the preview.
    if let Some((from_id, to_id, color)) = preview_line {
        // `u32::MAX` as the id: line ids count up from 1
        // (`AddState::next_line_id`), so the candidate cannot collide
        // with a placed line's id in the sort order.
        let mut lines_with = lines.to_vec();
        lines_with.push(Line {
            id: u32::MAX,
            from: from_id,
            to: to_id,
            color,
        });
        // The candidate is the last input line — `route_all` returns one
        // result per input line, in order.
        if let Some(candidate) = routing::route_all(squares, &lines_with).pop() {
            let color = hex_color(color);
            match &candidate.path {
                Some(points) => {
                    let pts: Vec<String> = points
                        .iter()
                        .map(|p| format!("{:.2},{:.2}", p.x, p.y))
                        .collect();
                    svg.push_str(&format!(
                        r##"<polyline points="{}" fill="none" stroke="{}" stroke-opacity="{:.2}" stroke-width="{:.1}" stroke-dasharray="4 3"/>"##,
                        pts.join(" "),
                        color,
                        PREVIEW_OPACITY,
                        LINE_WIDTH
                    ));
                }
                None => {
                    if let (Some(from), Some(to)) = (
                        squares.iter().find(|s| s.id == from_id),
                        squares.iter().find(|s| s.id == to_id),
                    ) {
                        svg.push_str(&unroutable_line(
                            from,
                            to,
                            &color,
                            LINE_WIDTH,
                            Some(PREVIEW_OPACITY),
                        ));
                    }
                }
            }
        }
    }
    // The group-selection highlights (a screen aid — never saved): the
    // same shared hover cue as `hint`/`line_hint`, drawn on top of
    // everything selected — a rect expanded around the **whole**
    // selected square (`hover_highlight`, the same margin/radius as
    // the hint path), a round-capped polyline along the routed points
    // of each selected line (`polyline_hover_highlight`, the same
    // routed-points resolution as the line hint — including the
    // unroutable fallback geometry, and skipping lines with a missing
    // endpoint). A square that is both hovered and selected simply
    // gets the same cue twice — harmless, no dedup.
    for sq in squares {
        if selection.has_rect(sq.id) {
            svg.push_str(&hover_highlight(sq.rect(), hover_margin, hover_radius));
        }
    }
    for (line, routed) in lines.iter().zip(routed.iter()) {
        if selection.has_line(line.id) {
            if let Some(points) = highlight_points(line, routed, squares) {
                svg.push_str(&polyline_hover_highlight(&points, hover_margin));
            }
        }
    }
    // The paste-mode ghosts (a screen aid — never saved): one
    // translucent rect per copied square at its final position, drawn
    // after the placed squares (on top) — the group follows the
    // cursor until the left click commits.
    if let Some(ghosts) = &paste_ghost {
        for sq in ghosts {
            svg.push_str(&paste_ghost_rect(sq));
        }
    }
    // The marquee (rubber band, a screen aid — never saved): drawn
    // last, on top of everything — the drag's own cue must never hide
    // under a ghost or a highlight. The two corners come from the raw
    // drag (press point → current point) and may be in any order (an
    // up-left drag has them swapped): normalized defensively.
    if let Some(m) = marquee {
        let m = egui::Rect::from_two_pos(
            egui::pos2(m.min.x, m.min.y),
            egui::pos2(m.max.x, m.max.y),
        );
        svg.push_str(&marquee_rect(m, marquee_dash, marquee_gap, marquee_width));
    }
    svg.push_str("</svg>");
    svg
}

#[cfg(test)]
#[path = "../test/svg_tests.rs"]
mod tests;
