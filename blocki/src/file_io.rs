//! The file I/O domain: the `FileIo` class — the native Save/Load
//! dialogs (rfd), the `std::fs` read/write, the saved-file format (the
//! save flavor of the SVG build + the `<metadata>` JSON schema and its
//! parser), and the Save/Load feedback labels.
//!
//! The `FileIo` class owns no editing state: `save` borrows the
//! `ImageView` read-only (its document + raster size, via
//! `ImageView::save_inputs`, and the adopted routing when it matches the
//! geometry, via `ImageView::save_routes` — the saved file's polylines
//! ride the worker's result with zero routing work), and `load` borrows
//! it mutably and applies the parsed result through
//! `ImageView::apply_load` (the "a load replaces the image" state
//! surgery stays inside the class that owns that state). The app shell
//! holds both classes and routes the Save/Load button clicks (the
//! `Buttons` class's `IoAction`) to the right method.
//!
//! The saved-file format items moved here from the `svg` module, which
//! keeps the render-side build (`build_screen_svg`) and the shared
//! `build_svg` builder this module's `build_save_svg` wraps.
//!
//! The saved format is versioned: the writer stamps
//! `FILE_FORMAT_VERSION` (`major.minor.patch` — the crate `version` in
//! Cargo.toml, the single source of truth) into the metadata JSON
//! (`version` field) and the loader accepts files whose stored **major
//! and minor** match it — the patch is ignored (`check_version`). Bump
//! the Cargo.toml `version`'s patch component with every change, the
//! minor component when something in the saved file changes and the
//! major component only on user request — a minor or major bump
//! immediately makes files from the other version unloadable, a patch
//! bump does not.

use std::collections::HashMap;

use eframe::egui;

use crate::feedback::Feedback;
use crate::image_view::ImageView;
use crate::model::{IMG_SIZE, Line, MAX_VIEW, MIN_VIEW, Rectangle};
use crate::routing::RoutedLine;
use crate::svg::{BuildOptions, RX, STROKE_WIDTH, build_svg, hex_color, outline_color};
use crate::view::clamp_view;

/// The saved-file format version (`major.minor.patch`): the `version`
/// field of the metadata JSON (see [`svg_metadata`]) and the number
/// shown next to the file name in row 1.
///
/// **Single source of truth:** the crate `version` in Cargo.toml, read
/// at compile time — there is no second definition in the code, and
/// the crate version tracks the file format version by construction.
///
/// **Bump it in Cargo.toml with every change** — the patch component on
/// every change, the minor component when something in the saved file
/// changes (e.g. the [`MetaDoc`]/[`MetaRect`]/[`MetaLine`] schema),
/// the major component only on user request. The load gate compares
/// major and minor only ([`check_version`]): a patch bump keeps every
/// file loadable, a minor or major bump immediately makes files from
/// the other version unloadable. The version must stay exactly
/// `major.minor.patch` (three numeric components) — the load gate
/// parses it as such.
pub(crate) const FILE_FORMAT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// `FILE_FORMAT_VERSION` as the `major.minor.patch` string — the form
/// the metadata stores and the row-1 label shows.
pub(crate) fn file_format_version_string() -> String {
    FILE_FORMAT_VERSION.to_owned()
}

/// Parse a `major.minor.patch` version string into its three numeric
/// components — exactly three non-negative integers, no more and no
/// less (the form [`FILE_FORMAT_VERSION`] and the stored metadata
/// `version` both use).
fn parse_version_parts(version: &str) -> Result<[u32; 3], String> {
    let mut parts = version.split('.');
    let mut got = [0_u32; 3];
    for slot in got.iter_mut() {
        *slot = parts
            .next()
            .and_then(|part| part.parse::<u32>().ok())
            .ok_or_else(|| format!("invalid version \"{version}\" (expected major.minor.patch)"))?;
    }
    if parts.next().is_some() {
        return Err(format!(
            "invalid version \"{version}\" (expected major.minor.patch)"
        ));
    }
    Ok(got)
}

/// Check a stored `version` (the metadata's `version` field) against
/// the current [`FILE_FORMAT_VERSION`]: it must be exactly three
/// non-negative integer components (major, minor, patch), and its
/// **major and minor** must match — the patch is ignored, so files
/// from another patch of the same major.minor still load. A different
/// major or minor, a non-numeric or missing component, or an extra one
/// rejects the file.
fn check_version(stored: &str) -> Result<(), String> {
    let got = parse_version_parts(stored)?;
    let current = parse_version_parts(FILE_FORMAT_VERSION).map_err(|_| {
        format!(
            "the app's own version \"{FILE_FORMAT_VERSION}\" is not major.minor.patch — fix the version in Cargo.toml"
        )
    })?;
    if (got[0], got[1]) != (current[0], current[1]) {
        return Err(format!(
            "version mismatch: file version {stored}, app version {FILE_FORMAT_VERSION} — the file must carry the same major.minor version"
        ));
    }
    Ok(())
}

/// The file I/O: the native Save/Load dialogs (rfd), the `std::fs`
/// read/write, the Save/Load feedback labels (shown on their buttons
/// for a couple of seconds, then the labels revert), and the current
/// file (the last file the image was saved to or loaded from — shown
/// centered in row 1, see `file_name_label` in the buttons module).
///
/// Owns no editing state: `save` reads the `ImageView`'s document and
/// raster size (`ImageView::save_inputs`), `load` applies the parsed
/// result to the `ImageView` (`ImageView::apply_load`).
pub struct FileIo {
    /// Last save attempt ([`Feedback`]: time, success, error message).
    /// Shown on the Save button for a couple of seconds, then the label
    /// reverts to "Save".
    save_feedback: Option<Feedback>,
    /// Last load attempt ([`Feedback`]: time, success, error message).
    /// Shown on the Load button for a couple of seconds, then the label
    /// reverts to "Load".
    load_feedback: Option<Feedback>,
    /// The last file the current image was written to (a successful
    /// save) or read from (a successful load) — the most recent
    /// successful attempt wins, like the "current file" of an editor.
    /// Shown by its name centered in row 1 (the app shell maps it to
    /// the display label; `"not saved"` while this is `None`, i.e. in
    /// a fresh session before any successful save or load).
    current_file: Option<std::path::PathBuf>,
}

impl FileIo {
    /// Construct the file I/O with no attempt yet (both feedback labels
    /// default, no current file).
    pub fn new() -> Self {
        Self {
            save_feedback: None,
            load_feedback: None,
            current_file: None,
        }
    }

    /// Save the current image (all squares and the lines between them,
    /// on a transparent background, current `viewBox`) as an SVG file.
    ///
    /// The destination is picked in a native save dialog (rfd); the file
    /// is the same dynamically generated SVG the app renders, minus the
    /// on-screen grid (the grid is a screen aid only), with the `viewBox`
    /// and raster size swapped to the current view, so it shows exactly
    /// what is on screen (zoom/pan included). It also carries a
    /// `<metadata>` element with a JSON document — the format version
    /// (the load-time gate, see [`FILE_FORMAT_VERSION`]), position, size
    /// and style of every rectangle, the two endpoint ids and the
    /// color of every line, plus the viewBox — enough to reconstruct
    /// the image.
    /// The outcome is reported briefly on the Save button
    /// (`save_feedback`).
    pub fn save(&mut self, ctx: &egui::Context, view: &ImageView) {
        let now = ctx.input(|i| i.time);

        // The raster size is the displayed image's raster size
        // (`tex_size` — always 2× the image rect, set by `show_svg`), so
        // the saved file uses exactly the same convention as the screen.
        let (doc, pixel_size) = view.save_inputs();

        // No grid and no hover hint in the saved file — both are screen
        // aids — but with the reconstruction metadata: the
        // position/size/style of every rectangle and the endpoints of
        // every line, as JSON in a `<metadata>` element (see
        // [`svg_metadata`]).
        // The placed lines' polylines ride the adopted routing when it
        // matches the current geometry (the steady state — the worker
        // caught up after the last edit: zero routing work on the save);
        // a stale or absent cache routes here (the synchronous fallback —
        // the pre-async behavior).
        let routed = view.save_routes();
        let svg = build_save_svg(
            &doc.squares,
            &doc.lines,
            doc.view,
            pixel_size,
            routed.as_deref(),
        );

        // Native "Save as" dialog (blocks until the user picks a path or
        // cancels; `None` = cancelled → nothing to do).
        let path = match rfd::FileDialog::new()
            .set_title("Save SVG image")
            .set_file_name("squares.svg")
            .save_file()
        {
            Some(path) => path,
            None => return,
        };

        match std::fs::write(&path, svg) {
            Ok(()) => {
                // The image now belongs to this file — the row-1 label
                // shows its name until the next successful save/load.
                self.save_feedback = Some(Feedback::success(now));
                self.current_file = Some(path);
            }
            Err(err) => {
                self.save_feedback = Some(Feedback::failure(now, format!("Save failed: {err}")))
            }
        }
    }

    /// Load a saved SVG image and make it the current session image.
    ///
    /// The source is picked in a native open dialog (rfd); the file's
    /// `<metadata>` element (the JSON document written by `save`,
    /// see [`svg_metadata`]) is parsed and the current image is
    /// **replaced** by it (via `ImageView::apply_load`): the current
    /// squares *and lines* are discarded, every rectangle comes back with
    /// its position, size and color, every line comes back with its two
    /// endpoint ids remapped to the new rectangle ids (a line whose
    /// endpoint is missing, or a self-loop, is dropped; several lines
    /// between the same pair are kept) and its color, the saved
    /// `viewBox` is restored (clamped into the zoom/placement limits),
    /// and the texture is rebuilt on the next frame (`content_dirty`).
    /// Files without a parseable metadata element, files whose stored
    /// major.minor version differs from the app's (see
    /// [`FILE_FORMAT_VERSION`]) or files whose rectangle fills or line
    /// colors do not parse are rejected.
    /// The outcome is reported briefly on the Load button
    /// (`load_feedback`).
    pub fn load(&mut self, ctx: &egui::Context, view: &mut ImageView) {
        let now = ctx.input(|i| i.time);

        // Native "Open" dialog (blocks until the user picks a file or
        // cancels; `None` = cancelled → nothing to do).
        let path = match rfd::FileDialog::new()
            .set_title("Load SVG image")
            .set_file_name("squares.svg")
            .pick_file()
        {
            Some(path) => path,
            None => return,
        };

        match std::fs::read_to_string(&path)
            .map_err(|err| format!("cannot read file: {err}"))
            .and_then(|svg| {
                parse_saved_svg(&svg)
                    .map_err(|err| format!("no usable metadata in {}: {err}", path.display()))
            }) {
            Ok((squares, lines, saved_view)) => {
                // Replace the current image wholesale (the old squares
                // and lines are discarded) and restore the saved view;
                // the texture is rebuilt on the next frame.
                view.apply_load(squares, lines, saved_view);
                // The image now belongs to this file — the row-1 label
                // shows its name until the next successful save/load.
                self.load_feedback = Some(Feedback::success(now));
                self.current_file = Some(path);
            }
            Err(err) => self.load_feedback = Some(Feedback::failure(now, err)),
        }
    }

    /// The last save attempt (for the shell to compute the Save button's
    /// label via `Feedback::label`).
    pub fn save_feedback(&self) -> &Option<Feedback> {
        &self.save_feedback
    }

    /// The last load attempt (for the shell to compute the Load button's
    /// label via `Feedback::label`).
    pub fn load_feedback(&self) -> &Option<Feedback> {
        &self.load_feedback
    }

    /// The last file the current image was saved to or loaded from
    /// (`None` in a fresh session, before any successful save or load)
    /// — the app shell shows its name centered in row 1 (`"not saved"
    ///` when `None`).
    pub fn current_file(&self) -> Option<&std::path::Path> {
        self.current_file.as_deref()
    }
}

/// The display name of a saved/loaded file for the row-1 label: the
/// last path component (the file name, lossy-encoded), or the full
/// display form for a path without a file-name component (e.g. `..`).
///
/// Pure over the path (no egui), so it is unit-tested directly.
pub(crate) fn file_name_of(path: &std::path::Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Build the saved-file SVG: the squares and the placed lines on a
/// transparent background — no grid — plus the `<metadata>` element
/// carrying the JSON reconstruction data (see [`svg_metadata`]), so the
/// image can be rebuilt from the file alone. The hover hint, the
/// placement preview and the line tool's screen aids are never saved.
///
/// The placed lines' routes: `Some` rides the caller's result (the app's
/// save passes the `ImageView`'s adopted routing when it matches the
/// current geometry — the async worker's result, zero routing work on
/// the save), `None` routes here (the synchronous fallback — the tests
/// and a save whose adopted routing is stale).
pub(crate) fn build_save_svg(
    squares: &[Rectangle],
    lines: &[Line],
    view: egui::Rect,
    pixel_size: egui::Vec2,
    routed: Option<&[RoutedLine]>,
) -> String {
    build_svg(squares, view, pixel_size, BuildOptions::save(lines, routed))
}

/// Compact JSON document describing the saved image well enough to
/// reconstruct it (see [`build_save_svg`]): the format `version` (the
/// load-time gate — see [`check_version`]), every rectangle's id, shape,
/// position, size, corner radius and colors, every line's two endpoint
/// ids and its color, plus the `viewBox` and the canvas size.
///
/// The document is serialized from [`MetaDoc`], [`MetaRect`] and
/// [`MetaLine`] — the same structs the loader deserializes (see
/// [`parse_saved_svg`]) — so the saved format has a single source. It contains no XML-special
/// characters (`<`, `>`, `&`), so it can be embedded as plain text in
/// the SVG's `<metadata>` element.
///
/// Every number is rounded to at most 2 decimals ([`round2`]) — the same
/// precision the `{:.2}` `<rect>` attributes use. Without it, the
/// `f32 → f64` conversion leaks a 15-digit tail into the JSON (e.g.
/// `12.831699371337891`).
///
/// Test: `saved_svg_metadata_numbers_use_at_most_two_decimals`.
pub(crate) fn svg_metadata(squares: &[Rectangle], lines: &[Line], view: egui::Rect) -> String {
    let doc = MetaDoc {
        format: "squares-svg".into(),
        // The format-version gate: a file loads only when this matches
        // the app's `FILE_FORMAT_VERSION` in major and minor (the
        // patch is ignored — see `check_version`).
        version: file_format_version_string(),
        generator: "blocki".into(),
        view_box: [
            round2(view.min.x as f64),
            round2(view.min.y as f64),
            round2(view.width() as f64),
            round2(view.height() as f64),
        ],
        canvas: MetaCanvas {
            width: round2(IMG_SIZE as f64),
            height: round2(IMG_SIZE as f64),
        },
        rectangles: squares
            .iter()
            .map(|sq| {
                let r = sq.rect();
                MetaRect {
                    id: sq.id,
                    shape: "rect".into(),
                    x: round2(r.min.x as f64),
                    y: round2(r.min.y as f64),
                    width: round2(r.width() as f64),
                    height: round2(r.height() as f64),
                    rx: round2(RX as f64),
                    fill: hex_color(sq.color),
                    // The same derived outline the on-screen build draws
                    // (see `outline_color`), so the saved file stays
                    // self-describing:
                    stroke: hex_color(outline_color(sq.color)),
                    stroke_width: round2(STROKE_WIDTH as f64),
                }
            })
            .collect(),
        lines: lines
            .iter()
            .map(|line| MetaLine {
                from: line.from,
                to: line.to,
                color: hex_color(line.color),
            })
            .collect(),
    };
    // Only strings and numbers — serialization cannot fail.
    serde_json::to_string(&doc).expect("metadata is plain strings and numbers")
}

/// Round to 2 decimals: the saved file's number precision (the `<rect>`
/// attributes are formatted with `{:.2}`; the metadata JSON matches it —
/// see [`svg_metadata`]). The router quantizes its input geometry with
/// this exact rounding (see `routing::quantize_squares`), so the shared
/// formula is the single source of the format's precision.
pub(crate) fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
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
/// **Strict schema**: every field is required — a missing field is a
/// serde error and rejects the file (the loader no longer tolerates
/// hand-written or older files; the version gate is `version`, checked
/// by [`check_version`]). The loader only *reads* `version`, `viewBox`,
/// each rectangle's `id`/`x`/`y`/`width`/`height`/`fill`, and each
/// line's `from`/`to`/`color`; the rest (`format`, `generator`,
/// `canvas`, `shape`, `rx`, `stroke`, `stroke-width`) is written for
/// completeness so the saved file stays a self-describing standalone
/// SVG, but is deserialized and never used by the app.
#[derive(serde::Deserialize, serde::Serialize)]
pub(crate) struct MetaDoc {
    /// The format identifier (`"squares-svg"`; informational).
    format: String,
    /// The format version, `major.minor.patch` (see
    /// [`FILE_FORMAT_VERSION`]) — a file whose major or minor differs
    /// is rejected at load (the patch is ignored).
    version: String,
    /// The generator name (informational).
    generator: String,
    /// The saved view (the on-screen `viewBox`).
    #[serde(rename = "viewBox")]
    view_box: [f64; 4],
    /// The canvas size (informational — the loader ignores it).
    canvas: MetaCanvas,
    /// The rectangles, in document order.
    rectangles: Vec<MetaRect>,
    /// The lines between rectangles (each entry's `from`/`to` are the
    /// endpoint rectangle ids and `color` the line's color).
    lines: Vec<MetaLine>,
}

/// The canvas size recorded in the metadata: informational — the loader
/// ignores it (the view comes from `viewBox`).
#[derive(serde::Deserialize, serde::Serialize)]
pub(crate) struct MetaCanvas {
    width: f64,
    height: f64,
}

/// One line entry of the saved-file metadata: the two endpoint rectangle
/// ids (`from`/`to`) and the line's color (`color`, `#rgb` or `#rrggbb`
/// — must parse on load), all required — the parser still drops a line
/// whose endpoint is not one of the file's rectangles, or a self-loop.
#[derive(serde::Deserialize, serde::Serialize)]
pub(crate) struct MetaLine {
    /// The rectangle id the line starts at.
    from: u32,
    /// The rectangle id the line ends at.
    to: u32,
    /// The line's color (`#rgb` or `#rrggbb`; must parse on load).
    color: String,
}

/// One rectangle entry of the saved-file metadata — every field
/// required (strict schema, see [`MetaDoc`]). `id` is the id the line
/// endpoints reference; `x`/`y`/`width`/`height` the geometry (an entry
/// with non-positive width or height is skipped on load — see
/// [`parse_rectangles`]); `fill` the rectangle color (must parse — see
/// [`color_from_hex`]); `shape`, `rx`, `stroke` and `stroke-width` are
/// written for completeness and informational only.
#[derive(serde::Deserialize, serde::Serialize)]
pub(crate) struct MetaRect {
    /// The rectangle's id in the saved file (the parser reassigns
    /// contiguous ids `1..n` and remaps the lines through it).
    id: u32,
    /// The shape name (`"rect"`; informational).
    shape: String,
    /// The top-left x.
    x: f64,
    /// The top-left y.
    y: f64,
    /// The width (an entry with non-positive width is skipped on load).
    width: f64,
    /// The height (an entry with non-positive height is skipped on load).
    height: f64,
    /// The corner radius (informational).
    rx: f64,
    /// The fill color (`#rgb` or `#rrggbb`; must parse on load).
    fill: String,
    /// The outline color (the derived fill outline; informational).
    stroke: String,
    /// The outline width (informational).
    #[serde(rename = "stroke-width")]
    stroke_width: f64,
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
/// reassigned `1..n`, in document order), the lines between them
/// (endpoint ids remapped to the new ids; a line whose endpoint is
/// missing, or a self-loop, is dropped) and
/// the saved view (the `viewBox`, size clamped to `MIN_VIEW`–`MAX_VIEW`,
/// then [`clamp_view`]-ed into the placeable region).
///
/// **Version gate**: the metadata's `version` must be exactly
/// `major.minor.patch` and match the app's [`FILE_FORMAT_VERSION`] in
/// its major and minor components — the patch is ignored, files from
/// another major or minor are rejected. The schema is
/// strict (every field required) and an unparseable rectangle `fill`
/// or line `color` rejects the file.
///
/// Fails with a human-readable message when the file has no `<metadata>`
/// element, its JSON is not the expected document, the version does not
/// match, or a rectangle's `fill` or a line's `color` does not parse —
/// the Load button reports that on itself (`Failed` + hover message).
///
/// The three phases are their own functions: `parse_rectangles` (the
/// squares + the saved-id → new-id remap), `remap_lines` (the lines'
/// invariants) and `clamp_saved_view` (the `viewBox` clamps).
pub(crate) fn parse_saved_svg(
    svg: &str,
) -> Result<(Vec<Rectangle>, Vec<Line>, egui::Rect), String> {
    let json = metadata_text(svg).ok_or_else(|| {
        "no <metadata> element — is this a file saved by the Squares app?".to_owned()
    })?;
    let doc: MetaDoc =
        serde_json::from_str(json).map_err(|err| format!("invalid metadata JSON: {err}"))?;
    check_version(&doc.version)?;
    let (squares, remap) = parse_rectangles(&doc.rectangles)?;
    let lines = remap_lines(&doc.lines, &remap)?;
    let view = clamp_saved_view(doc.view_box);
    Ok((squares, lines, view))
}

/// The squares of the saved file, in document order: the well-formed
/// entries (width and height > 0), with ids reassigned contiguously
/// `1..n` — the count of kept squares, not the list index, drives the
/// id, so a skipped malformed entry cannot open a gap that collides
/// with the caller's `next_id = n + 1` — and the saved-id → new-id
/// remap the lines' endpoint ids (written against the saved ids) are
/// remapped through (the first entry with a saved id wins when ids are
/// duplicated).
///
/// Fails when a kept rectangle's `fill` is not a parseable hex color
/// (strict schema — see [`color_from_hex`]).
fn parse_rectangles(
    rectangles: &[MetaRect],
) -> Result<(Vec<Rectangle>, HashMap<u32, u32>), String> {
    let mut squares = Vec::new();
    // Saved-id → new-id (see the doc comment): the first entry with a
    // saved id wins when ids are duplicated.
    let mut remap = HashMap::new();
    for rect in rectangles {
        let w = rect.width as f32;
        let h = rect.height as f32;
        if w <= 0.0_f32 || h <= 0.0_f32 {
            continue; // skip malformed entries
        }
        let new_id = squares.len() as u32 + 1;
        remap.entry(rect.id).or_insert(new_id);
        // Strict schema: an unparseable fill rejects the file (the app
        // always writes a valid `#rrggbb` — the old `DEFAULT_COLOR`
        // fallback is gone).
        let color = color_from_hex(&rect.fill)
            .ok_or_else(|| format!("invalid fill color \"{0}\" in the metadata", rect.fill))?;
        squares.push(Rectangle {
            id: new_id,
            center: egui::pos2(rect.x as f32 + w / 2.0_f32, rect.y as f32 + h / 2.0_f32),
            size: egui::vec2(w, h),
            color,
        });
    }
    Ok((squares, remap))
}

/// The lines between the parsed rectangles: the saved endpoint ids
/// remapped to the new ones (a `0` endpoint or a missing one drops the
/// line), self-loops dropped, and ids assigned `1..n` (several lines
/// between the same pair are kept — each gets its own slot on the
/// shared edges at render time).
///
/// Fails when a line's `color` is not a parseable hex color (strict
/// schema — see [`color_from_hex`]).
fn remap_lines(meta: &[MetaLine], remap: &HashMap<u32, u32>) -> Result<Vec<Line>, String> {
    let mut lines: Vec<Line> = Vec::new();
    for line in meta {
        let from = remap.get(&line.from).copied();
        let to = remap.get(&line.to).copied();
        let (from, to) = match (from, to) {
            (Some(from), Some(to)) if from != to => (from, to),
            _ => continue, // endpoint missing, or a self-loop → drop
        };
        // Strict schema: an unparseable line color rejects the file
        // (the app always writes a valid `#rrggbb`).
        let color = color_from_hex(&line.color)
            .ok_or_else(|| format!("invalid line color \"{0}\" in the metadata", line.color))?;
        lines.push(Line {
            id: lines.len() as u32 + 1,
            from,
            to,
            color,
        });
    }
    Ok(lines)
}

/// The saved view: the `viewBox` (required in the metadata — strict
/// schema), its size clamped to `MIN_VIEW`–`MAX_VIEW`, then
/// [`clamp_view`]-ed into the placeable region.
fn clamp_saved_view(view_box: [f64; 4]) -> egui::Rect {
    let [x, y, w, h] = view_box;
    let mut view = egui::Rect::from_min_size(
        egui::pos2(x as f32, y as f32),
        egui::vec2(w as f32, h as f32),
    );
    let size = egui::vec2(
        view.width().clamp(MIN_VIEW, MAX_VIEW),
        view.height().clamp(MIN_VIEW, MAX_VIEW),
    );
    view = egui::Rect::from_min_size(view.min, size);
    clamp_view(view)
}

#[cfg(test)]
#[path = "../test/file_io_tests.rs"]
mod tests;
