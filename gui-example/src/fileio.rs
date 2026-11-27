//! Save / Load: the rfd native dialogs, the SVG file I/O, and the
//! `Saved` / `Loaded` / `Failed` feedback label the top-row buttons
//! show for a few seconds after an attempt.

use eframe::egui;

use crate::App;
use crate::svg::{build_save_svg, parse_saved_svg};

/// How long (s) a Save/Load attempt keeps its `Saved`/`Loaded`/`Failed`
/// feedback label before reverting to the default (see `feedback_label`).
const FEEDBACK_SECS: f64 = 2.5;

/// The outcome of a Save/Load attempt, reported briefly on the button
/// (see `feedback_label`): `time` is the `InputState::time` of the
/// attempt, `ok` whether it succeeded (drives the "Saved"/"Loaded" vs.
/// "Failed" label), `detail` the hover message shown while the attempt
/// is still fresh (< `FEEDBACK_SECS` old).
#[derive(Debug, PartialEq)]
pub(crate) struct Feedback {
    pub(crate) time: f64,
    pub(crate) ok: bool,
    pub(crate) detail: String,
}

impl Feedback {
    pub(crate) fn success(time: f64, detail: impl Into<String>) -> Self {
        Self { time, ok: true, detail: detail.into() }
    }

    pub(crate) fn failure(time: f64, detail: impl Into<String>) -> Self {
        Self { time, ok: false, detail: detail.into() }
    }
}

impl App {
    /// The Save/Load button label + hover text for a (possibly stale)
    /// feedback entry: while the last attempt is fresh (< `FEEDBACK_SECS`) the
    /// button shows `success_label` ("Saved"/"Loaded") or "Failed" plus
    /// the attempt's detail message; once stale it reverts to
    /// `default_label` with its plain hover text.
    pub(crate) fn feedback_label(
        feedback: &Option<Feedback>,
        now: f64,
        default_label: &str,
        success_label: &str,
        default_hover: &str,
    ) -> (String, String) {
        match feedback {
            Some(fb) if now - fb.time < FEEDBACK_SECS => (
                if fb.ok { success_label } else { "Failed" }.to_owned(),
                fb.detail.clone(),
            ),
            _ => (default_label.to_owned(), default_hover.to_owned()),
        }
    }

    /// Save the current image (all squares on a transparent background,
    /// current `viewBox`) as an SVG file.
    ///
    /// The destination is picked in a native save dialog (rfd); the file is
    /// the same dynamically generated SVG the app renders, minus the
    /// on-screen grid (the grid is a screen aid only), with the `viewBox`
    /// and raster size swapped to the current view, so it shows exactly what
    /// is on screen (zoom/pan included). It also carries a `<metadata>`
    /// element with a JSON document — position, size and style of every
    /// rectangle plus the viewBox — enough to reconstruct the image.
    /// The outcome is reported briefly on the Save button (`save_feedback`).
    pub(crate) fn save_svg(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);

        // The raster size is the displayed image's raster size
        // (`tex_size` — always 2× the image rect, set by `show_svg`), so
        // the saved file uses exactly the same convention as the screen.
        let pixel_size = self.render.tex_size;
        // No grid and no hover hint in the saved file — both are screen
        // aids — but with the reconstruction metadata:
        // the position/size/style of every rectangle, as JSON in a
        // `<metadata>` element (see [`crate::svg::svg_metadata`]).
        let svg = build_save_svg(&self.doc.squares, self.doc.view, pixel_size);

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
            Ok(()) => self.feedback.save =
                Some(Feedback::success(now, format!("Saved to {}", path.display()))),
            Err(err) => {
                self.feedback.save = Some(Feedback::failure(now, format!("Save failed: {err}")))
            }
        }
    }

    /// Load a saved SVG image and make it the current session image.
    ///
    /// The source is picked in a native open dialog (rfd); the file's
    /// `<metadata>` element (the JSON document written by [`crate::App::save_svg`],
    /// see [`crate::svg::svg_metadata`]) is parsed and the current image is
    /// **replaced** by it: the current squares are discarded, every
    /// rectangle comes back with its position, size and color, the saved
    /// `viewBox` is restored (clamped into the zoom/placement limits), and
    /// the texture is rebuilt on the next frame (`content_dirty`). Files
    /// without a parseable metadata element are rejected. The outcome is
    /// reported briefly on the Load button (`load_feedback`).
    pub(crate) fn load_svg(&mut self, ctx: &egui::Context) {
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
            Ok((squares, view)) => {
                // Replace the current image wholesale (the old squares are
                // discarded) and restore the saved view; the texture is
                // rebuilt on the next frame.
                self.doc.squares = squares;
                self.doc.view = view;
                self.doc.next_id = self.doc.squares.len() as u32 + 1;
                // Drop any in-flight interaction (the ids changed) and the
                // stale hover hint — including a right-drag pan that was
                // started before the load.
                self.interaction.drag_state = None;
                self.interaction.panning = false;
                self.interaction.hint = None;
                self.render.content_dirty = true;
                self.feedback.load = Some(Feedback::success(
                    now,
                    format!(
                        "Loaded {} rectangle(s) from {}",
                        self.doc.squares.len(),
                        path.display()
                    ),
                ));
            }
            Err(err) => self.feedback.load = Some(Feedback::failure(now, err)),
        }
    }
}
