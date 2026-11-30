//! The file I/O domain: the `FileIo` class — the native Save/Load
//! dialogs (rfd), the `std::fs` read/write, the saved-file format (the
//! save flavor of the SVG build + the `<metadata>` JSON schema and its
//! parser), and the Save/Load feedback labels.
//!
//! The `FileIo` class owns no editing state: `save` borrows the
//! `ImageView` read-only (its document + raster size, via
//! `ImageView::save_inputs`), and `load` borrows it mutably and applies
//! the parsed result through `ImageView::apply_load` (the "a load
//! replaces the image" state surgery stays inside the class that owns
//! that state). The app shell holds both classes and routes the Save/Load
//! button clicks (the `Buttons` class's `IoAction`) to the right method.
//!
//! The saved-file format items moved here from the `svg` module, which
//! keeps the render-side build (`build_screen_svg`) and the shared
//! `build_svg` builder this module's `build_save_svg` wraps.

use std::collections::HashMap;

use eframe::egui;

use crate::feedback::Feedback;
use crate::image_view::ImageView;
use crate::model::{IMG_SIZE, Line, MAX_VIEW, MIN_VIEW, PALETTE, Rectangle};
use crate::svg::{BuildOptions, RX, STROKE_DEFAULT, STROKE_WIDTH, build_svg, hex_color, hex_rgb};
use crate::view::clamp_view;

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
    /// Last save attempt ([`Feedback`]: time, success, detail message).
    /// Shown on the Save button for a couple of seconds, then the label
    /// reverts to "Save".
    save_feedback: Option<Feedback>,
    /// Last load attempt ([`Feedback`]: time, success, detail message).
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
    /// `<metadata>` element with a JSON document — position, size and
    /// style of every rectangle, the two endpoint ids of every line, plus
    /// the viewBox — enough to reconstruct the image.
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
        let svg = build_save_svg(&doc.squares, &doc.lines, doc.view, pixel_size);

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
                self.save_feedback = Some(Feedback::success(
                    now,
                    format!("Saved to {}", path.display()),
                ));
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
    /// endpoint is missing, or a self-loop, is dropped; a duplicated
    /// unordered pair is kept once), the saved `viewBox` is restored
    /// (clamped into the zoom/placement limits), and the texture is
    /// rebuilt on the next frame (`content_dirty`). Files without a
    /// parseable metadata element are rejected.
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
                let (sq_count, line_count) = (squares.len(), lines.len());
                view.apply_load(squares, lines, saved_view);
                // The image now belongs to this file — the row-1 label
                // shows its name until the next successful save/load.
                self.load_feedback = Some(Feedback::success(
                    now,
                    format!(
                        "Loaded {} rectangle(s) and {} line(s) from {}",
                        sq_count,
                        line_count,
                        path.display()
                    ),
                ));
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
pub(crate) fn build_save_svg(
    squares: &[Rectangle],
    lines: &[Line],
    view: egui::Rect,
    pixel_size: egui::Vec2,
) -> String {
    build_svg(squares, view, pixel_size, BuildOptions::save(lines))
}

/// Compact JSON document describing the saved image well enough to
/// reconstruct it (see [`build_save_svg`]): every rectangle's id, shape,
/// position, size, corner radius and colors, every line's two endpoint
/// ids, plus the `viewBox` and the canvas size.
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
        lines: lines
            .iter()
            .map(|line| MetaLine {
                from: line.from,
                to: line.to,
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
/// The loader only *reads* `viewBox`, each rectangle's `x`/`y`/
/// `width`/`height`/`fill`, and each line's `from`/`to`; the rest
/// (`format`, `version`, `generator`, `canvas`, `id`, `shape`, `rx`,
/// `stroke`, `stroke-width`) is written for completeness so the saved
/// file stays a self-describing standalone SVG, but is deserialized and
/// never used by the app. All of it is tolerated when missing
/// (`#[serde(default)]`), so hand-written or older files still load.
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
    /// The lines between rectangles (each entry's `from`/`to` are the
    /// endpoint rectangle ids); absent in files saved before the Line
    /// tool — the loader tolerates it.
    #[serde(default)]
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
/// ids (`from`/`to`). Both are tolerated when missing
/// (`#[serde(default)]` → `0`, which no rectangle id can be) so
/// hand-written files still load — the parser drops an entry whose
/// endpoint is `0`.
#[derive(serde::Deserialize, serde::Serialize)]
pub(crate) struct MetaLine {
    #[serde(default)]
    from: u32,
    #[serde(default)]
    to: u32,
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
/// reassigned `1..n`, in document order), the lines between them
/// (endpoint ids remapped to the new ids; a line whose endpoint is
/// missing, a self-loop, or a duplicated unordered pair is dropped) and
/// the saved view (the `viewBox`, size clamped to `MIN_VIEW`–`MAX_VIEW`,
/// then [`clamp_view`]-ed into the placeable region).
///
/// Fails with a human-readable message when the file has no `<metadata>`
/// element or its JSON is not the expected document — the Load button
/// reports that on itself (`Failed` + hover message).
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
    let (squares, remap) = parse_rectangles(&doc.rectangles);
    let lines = remap_lines(&doc.lines, &remap);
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
fn parse_rectangles(rectangles: &[MetaRect]) -> (Vec<Rectangle>, HashMap<u32, u32>) {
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
        if let Some(saved_id) = rect.id {
            remap.entry(saved_id).or_insert(new_id);
        }
        let color = rect
            .fill
            .as_deref()
            .and_then(color_from_hex)
            .unwrap_or(PALETTE[0]); // first palette color, like a new square
        squares.push(Rectangle {
            id: new_id,
            center: egui::pos2(rect.x as f32 + w / 2.0_f32, rect.y as f32 + h / 2.0_f32),
            size: egui::vec2(w, h),
            color,
        });
    }
    (squares, remap)
}

/// The lines between the parsed rectangles: the saved endpoint ids
/// remapped to the new ones (a `0` endpoint or a missing one drops the
/// line), self-loops dropped, each unordered pair kept once (the app's
/// invariant — see `Line::same_pair`), and ids assigned `1..n`.
fn remap_lines(meta: &[MetaLine], remap: &HashMap<u32, u32>) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    for line in meta {
        let from = remap.get(&line.from).copied();
        let to = remap.get(&line.to).copied();
        let (from, to) = match (from, to) {
            (Some(from), Some(to)) if from != to => (from, to),
            _ => continue, // endpoint missing, or a self-loop → drop
        };
        let candidate = Line { id: 0, from, to };
        if lines.iter().any(|l| l.same_pair(candidate)) {
            continue; // the unordered pair is already connected
        }
        lines.push(Line {
            id: lines.len() as u32 + 1,
            from,
            to,
        });
    }
    lines
}

/// The saved view: the `viewBox` (a missing one is the fresh
/// `IMG_SIZE` × `IMG_SIZE` view at the origin), its size clamped to
/// `MIN_VIEW`–`MAX_VIEW`, then [`clamp_view`]-ed into the placeable
/// region.
fn clamp_saved_view(view_box: Option<[f64; 4]>) -> egui::Rect {
    let mut view = view_box
        .map(|[x, y, w, h]| {
            egui::Rect::from_min_size(
                egui::pos2(x as f32, y as f32),
                egui::vec2(w as f32, h as f32),
            )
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
    clamp_view(view)
}

#[cfg(test)]
#[path = "../test/file_io_tests.rs"]
mod tests;
