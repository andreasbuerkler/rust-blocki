//! The document domain: the `Document` class — the squares, the lines
//! between them, and the current view — plus the **Add** roll
//! machinery in the `AddState` struct: the next square/line ids, the
//! pre-rolled placement side, and the RNG state behind the random
//! sides.
//!
//! `Document` is owned by the `ImageView` class (the render
//! bookkeeping and the pointer interaction live there); the `FileIo`
//! class reads it for the save (`ImageView::save_inputs`) and writes
//! it for the load (`ImageView::apply_load`).

use eframe::egui;

use crate::model::{IMG_SIZE, Line, PALETTE, Rectangle, SQ_SIDE_MAX, SQ_SIDE_MIN};

/// The **Add** roll machinery: the ids of the next square and line to
/// add, the pre-rolled side the next **Add** click will place, and the
/// xorshift64* RNG state behind the random sides.
///
/// The pre-rolled side and the next palette color are shared with the
/// Add tool's placement preview (`ImageView::update_add`), so the
/// preview shows exactly what the click will place.
///
/// The fields are `pub(crate)` because `ImageView` reads the roll
/// (`update_add`'s preview) and resets the ids on load
/// (`apply_load`).
pub(crate) struct AddState {
    /// Id for the next square to add.
    pub(crate) next_id: u32,
    /// Id for the next line to add.
    pub(crate) next_line_id: u32,
    /// Side (SVG units) the next **Add** click will place: pre-rolled
    /// from the `SQ_SIDE_MIN`–`SQ_SIDE_MAX` range (see
    /// `roll_square_side`) so the placement preview shows the exact
    /// size the click will place; `Document::add_square_at` consumes
    /// it and rolls a fresh one (the same idiom as
    /// `next_square_color`).
    pub(crate) next_square_side: f32,
    /// xorshift64* RNG state (no extra dependency): the random side of
    /// the squares added (pre-rolled into `next_square_side`; the
    /// position is the cursor position and the color is the next of a
    /// fixed palette cycle — see `Document::add_square_at`).
    pub(crate) rng: u64,
}

impl AddState {
    /// Seeded state with the first Add click's side already rolled
    /// (`next_square_side`) so the placement preview can show the exact
    /// size the click will place before it happens.
    pub(crate) fn new(seed: u64) -> Self {
        let mut add = Self {
            next_id: 1,
            next_line_id: 1,
            next_square_side: 0.0,
            rng: seed,
        };
        add.next_square_side = add.roll_square_side();
        add
    }

    /// xorshift64*: next uniform float in `0.0 ..= 1.0`.
    pub(crate) fn next_float(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        let n = (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as u32;
        (n as f32) / (u32::MAX as f32)
    }

    /// The color of the next square to be added: the fixed `PALETTE`
    /// cycled by id — shared by `Document::add_square_at` and the Add
    /// tool's placement preview (`ImageView::update_add`), so the
    /// preview shows the exact color the click will place.
    pub(crate) fn next_square_color(&self) -> egui::Color32 {
        PALETTE[(self.next_id as usize) % PALETTE.len()]
    }

    /// A fresh random side (`SQ_SIDE_MIN`–`SQ_SIDE_MAX`, SVG units)
    /// from the RNG. `AddState::new` rolls the first one and
    /// `Document::add_square_at` rolls the next after placing: the
    /// pre-rolled side is exactly what the placement preview shows, so
    /// the preview and the placed square match in size (the same idiom
    /// as `next_square_color`).
    pub(crate) fn roll_square_side(&mut self) -> f32 {
        SQ_SIDE_MIN + (SQ_SIDE_MAX - SQ_SIDE_MIN) * self.next_float()
    }
}

/// The document being edited: the squares, the lines between them,
/// the current view, and the Add roll machinery (`add`).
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
    /// the **ids** of the two rectangles it connects — resolved to
    /// their centers at render time, so moving a rectangle later moves
    /// its lines). Empty at startup.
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
    /// The **Add** roll machinery: the next square/line ids, the
    /// pre-rolled placement side, and the RNG behind the random sides
    /// (see [`AddState`]).
    pub(crate) add: AddState,
}

impl Document {
    /// An empty document with the Add state seeded: the first Add
    /// click's side is already rolled (`add.next_square_side`) so the
    /// placement preview can show the exact size the click will place
    /// before it happens.
    pub(crate) fn new(seed: u64) -> Self {
        Self {
            squares: Vec::new(),
            lines: Vec::new(),
            view: egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(IMG_SIZE, IMG_SIZE)),
            add: AddState::new(seed),
        }
    }

    /// Add a new square centered at `center` (SVG units) with the
    /// pre-rolled side `add.next_square_side` — the exact size the Add
    /// tool's placement preview showed (the preview and the placed
    /// square match) — and the next `PALETTE` color (see
    /// `AddState::next_square_color`); a fresh side is rolled for the
    /// next placement (see `AddState::roll_square_side`). The caller
    /// marks the SVG content dirty (`ImageView` owns the render
    /// bookkeeping) so the texture is re-rasterized on the next frame
    /// (the square appears as a new `<rect>` inside the image — no egui
    /// widget is involved).
    pub(crate) fn add_square_at(&mut self, center: egui::Pos2) {
        let side = self.add.next_square_side;
        self.add.next_square_side = self.add.roll_square_side();
        self.squares.push(Rectangle {
            id: self.add.next_id,
            center,
            // New squares start as true squares (equal width and
            // height); an edge/corner drag (Select tool) can stretch
            // them into a rectangle.
            size: egui::vec2(side, side),
            color: self.add.next_square_color(),
        });
        self.add.next_id += 1;
    }

    /// Connect the two rectangles `from` and `to` (their **ids**) with
    /// a new line: its endpoints are the two rectangles' centers,
    /// resolved at render time — moving a rectangle later moves its
    /// lines.
    /// Returns `false`, leaving the document unchanged, when the
    /// unordered pair is already connected (a line has no direction —
    /// [`Line::same_pair`]) or `from == to` (a self-loop is
    /// meaningless).
    pub(crate) fn add_line(&mut self, from: u32, to: u32) -> bool {
        if from == to || self.lines.iter().any(|l| l.same_pair(Line { id: 0, from, to })) {
            return false;
        }
        self.lines.push(Line {
            id: self.add.next_line_id,
            from,
            to,
        });
        self.add.next_line_id += 1;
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

    /// The center (SVG units) of the rectangle `id`, `None` when it
    /// does not exist — the Delete tool maps it to a screen point
    /// (`svg_to_screen`) for its line-removal hit test.
    pub(crate) fn square_center(&self, id: u32) -> Option<egui::Pos2> {
        self.squares.iter().find(|s| s.id == id).map(|s| s.center)
    }
}

#[cfg(test)]
#[path = "../test/document_tests.rs"]
mod tests;
