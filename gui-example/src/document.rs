//! The document domain: the `Document` class — the squares, the lines
//! between them, the current view, and the Add bookkeeping in the
//! `AddState` struct: the next square and line ids.
//!
//! `Document` is owned by the `ImageView` class (the render
//! bookkeeping and the pointer interaction live there); the `FileIo`
//! class reads it for the save (`ImageView::save_inputs`) and writes
//! it for the load (`ImageView::apply_load`).
//!
//! Every frame also runs [`Document::reroute`] — the router's automatic
//! rectangle extension (`route_size`) takes the sizes the routing plan
//! was routed with, so it appears when an edge runs out of connection
//! points (or an edge swap needs it) and reverts when they are not
//! needed anymore.

use eframe::egui;

use crate::model::{IMG_SIZE, INITIAL_SIDE, Line, Rectangle};

/// The **Add** bookkeeping: the ids of the next square and line to
/// add. New squares are always `INITIAL_SIDE`×`INITIAL_SIDE` (25×25 —
/// the initial size the routing rules define), placed on the routing
/// grid, so there is nothing to pre-roll anymore (the old random side
/// roll and its RNG are gone with the fixed initial size).
///
/// The fields are `pub(crate)` because `ImageView` resets the ids on
/// load (`apply_load`).
pub(crate) struct AddState {
    /// Id for the next square to add.
    pub(crate) next_id: u32,
    /// Id for the next line to add.
    pub(crate) next_line_id: u32,
}

impl AddState {
    /// Fresh state: the ids count up from 1.
    pub(crate) fn new() -> Self {
        Self {
            next_id: 1,
            next_line_id: 1,
        }
    }
}

/// The document being edited: the squares, the lines between them,
/// the current view, and the Add bookkeeping (`add`).
///
/// `squares`, `lines`, `view` and `add` are `pub(crate)` because the
/// `FileIo` class (the file I/O domain) reads them for the save
/// (`ImageView::save_inputs`) and writes them for the load
/// (`ImageView::apply_load`).
pub(crate) struct Document {
    /// Squares drawn inside the SVG (SVG units, image space `0..160`).
    /// Empty at startup — the image starts with just the background.
    pub(crate) squares: Vec<Rectangle>,
    /// Lines between the squares (each a [`Line`] whose endpoints are
    /// the **ids** of the two rectangles it connects — routed at render
    /// time by [`crate::router::route_all`] along the 5-unit routing
    /// grid, so moving a rectangle later moves its lines). Empty at
    /// startup.
    pub(crate) lines: Vec<Line>,
    /// Current visible viewBox of the SVG: top-left `min` + size, in
    /// SVG units. The view always keeps the image area's aspect ratio
    /// (uniform scale, no distortion — see `fit_view_aspect`); a
    /// window resize keeps the zoom level (SVG units per pixel)
    /// constant — the view scales with the image size instead.
    /// Right-dragging over the image pans it, the scroll wheel zooms
    /// it, and a double-click resets it to the view showing the whole
    /// 160×160 canvas at the image's aspect (`reset_view`; exactly
    /// `0 0 160 160` for a square image).
    pub(crate) view: egui::Rect,
    /// The **Add** bookkeeping: the next square/line ids (see
    /// [`AddState`]).
    pub(crate) add: AddState,
}

impl Document {
    /// An empty document: the ids count up from 1.
    pub(crate) fn new() -> Self {
        Self {
            squares: Vec::new(),
            lines: Vec::new(),
            view: egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(IMG_SIZE, IMG_SIZE)),
            add: AddState::new(),
        }
    }

    /// Add a new square centered at `center` (SVG units — the caller
    /// snaps it onto the routing grid, [`crate::model::snap_to_grid`])
    /// with the fixed initial side [`INITIAL_SIDE`] (25×25 — new
    /// objects start as true squares) in the given `color` (the
    /// **Color** tool's selected color, threaded in by the app shell
    /// each frame). The caller marks the SVG content dirty
    /// (`ImageView` owns the render bookkeeping) so the texture is
    /// re-rasterized on the next frame (the square appears as a new
    /// `<rect>` inside the image — no egui widget is involved).
    pub(crate) fn add_square_at(&mut self, center: egui::Pos2, color: egui::Color32) {
        let side = INITIAL_SIDE;
        self.squares.push(Rectangle {
            id: self.add.next_id,
            center,
            // New squares start as true squares (equal width and
            // height); an edge/corner drag (Select tool) can stretch
            // them into a rectangle.
            size: egui::vec2(side, side),
            // No router extension yet (a fresh square has no lines):
            // `reroute` keeps the two size values in sync from here on.
            route_size: egui::vec2(side, side),
            color,
        });
        self.add.next_id += 1;
    }

    /// Connect the two rectangles `from` and `to` (their **ids**) with
    /// a new line colored `color` (the **Line** tool passes the **Color**
    /// tool's currently selected color — the same one new squares get).
    /// Its route is resolved at render time by [`crate::router::route_all`]
    /// (along the routing grid, least bends, no crossing/overlap — the
    /// dashed fallback when unroutable), from the current rectangle
    /// positions — moving a rectangle later moves its lines. Several
    /// lines between the same pair are allowed; each gets its own
    /// connection point on the shared edges (and the rectangles extend
    /// automatically when an edge runs out of them —
    /// [`reroute`]). Returns `false`, leaving the document unchanged,
    /// only when `from == to` (a self-loop is meaningless).
    pub(crate) fn add_line(&mut self, from: u32, to: u32, color: egui::Color32) -> bool {
        if from == to {
            return false;
        }
        self.lines.push(Line {
            id: self.add.next_line_id,
            from,
            to,
            color,
        });
        self.add.next_line_id += 1;
        true
    }

    /// Recompute every rectangle's **router extension** (`route_size` —
    /// the second size value): the automatic resize that provides the
    /// connection points the lines on its edges need. These are the
    /// sizes the routing plan itself was routed with
    /// ([`crate::router::route_all`]'s [`RoutePlan::sizes`](crate::router::RoutePlan::sizes))
    /// — not a fresh count — so an edge the edge-alternative search
    /// moved a line onto is extended exactly as the plan assumes (and a
    /// swap that shrinks an edge back reverts it). Runs every frame
    /// (the top of `ImageView::show_svg`), so the extension appears as
    /// soon as an edge runs out of connection points and reverts as soon
    /// as it does not need them anymore. [`route_all`] is memoized on the
    /// document, so this costs nothing beyond a lookup once the plan is
    /// warm.
    pub(crate) fn reroute(&mut self) {
        let sizes = crate::router::route_all(&self.squares, &self.lines).sizes().to_vec();
        for (sq, size) in self.squares.iter_mut().zip(sizes) {
            sq.route_size = size;
        }
    }

    /// Recolor the rectangle with id `id` to `color` (the **Color**
    /// tool's click, see `ImageView::update_color`): `true` when a
    /// rectangle with that id existed, `false` (leaving the document
    /// unchanged) otherwise.
    pub(crate) fn set_square_color(&mut self, id: u32, color: egui::Color32) -> bool {
        let Some(sq) = self.squares.iter_mut().find(|s| s.id == id) else {
            return false;
        };
        sq.color = color;
        true
    }

    /// Recolor the line with id `id` to `color` (the **Color**
    /// tool's click on a placed line, see `ImageView::update_color`):
    /// `true` when a line with that id existed, `false` (leaving the
    /// document unchanged) otherwise.
    pub(crate) fn set_line_color(&mut self, id: u32, color: egui::Color32) -> bool {
        let Some(line) = self.lines.iter_mut().find(|l| l.id == id) else {
            return false;
        };
        line.color = color;
        true
    }

    /// Remove the line `id`: `true` when a line with that id existed.
    pub(crate) fn remove_line(&mut self, id: u32) -> bool {
        let before = self.lines.len();
        self.lines.retain(|l| l.id != id);
        self.lines.len() != before
    }

    /// Remove every line attached to the rectangle `id` — a deleted
    /// rectangle must not leave its lines behind (their endpoints are
    /// resolved at render time, so they would silently stop drawing).
    pub(crate) fn remove_lines_for_rect(&mut self, id: u32) {
        self.lines.retain(|l| l.from != id && l.to != id);
    }
}

#[cfg(test)]
#[path = "../test/document_tests.rs"]
mod tests;
