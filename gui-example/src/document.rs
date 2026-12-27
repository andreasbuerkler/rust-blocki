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

use crate::model::{IMG_SIZE, Line, Rectangle, Selection, SQ_SIDE_MAX, SQ_SIDE_MIN};

/// A deep copy of a selected group (the **Ctrl-C** clipboard): the
/// selected rectangles and the lines whose **both** endpoints are
/// selected, in document order. Self-contained by construction — every
/// copied line has both of its endpoint rectangles in `rects`, so
/// [`Document::paste`] can re-add the group with fresh ids without any
/// dangling endpoint. Built by [`Document::clipboard_for`], pasted by
/// [`Document::paste`], and the source of the paste ghost
/// ([`Clipboard::ghost_rects`]).
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Clipboard {
    /// Deep copies of the selected rectangles (document order).
    pub rects: Vec<Rectangle>,
    /// Deep copies of the selected lines whose **both** endpoint
    /// rectangles are selected (document order) — a line with one
    /// endpoint outside the selection is not part of the group and is
    /// not copied (its paste remap would dangle).
    pub lines: Vec<Line>,
}

impl Clipboard {
    /// The **paste ghost** at a cursor position (SVG units): the copied
    /// rectangles translated so the **center of the group's bounding
    /// box** (the bounding box of the copied rects' `center ± size/2`)
    /// lands on `cursor` — the group follows the cursor as a unit in
    /// paste mode. The rects keep their size and color; the ids are
    /// provisional `0`s (a ghost is not a document square — the same
    /// idiom as the Add tool's placement preview). Empty when the
    /// clipboard holds no rectangles. Pure — the ghost carries no
    /// lines (the paste re-adds them between the copied rects, see
    /// [`Document::paste`]).
    pub(crate) fn ghost_rects(&self, cursor: egui::Pos2) -> Vec<Rectangle> {
        // The anchor: `None` for a clipboard without rectangles — the
        // ghost carries nothing to anchor (the paste re-adds the lines
        // between copied rects; without rects there is no group).
        let Some(bbox_center) = self.bbox_center() else {
            return Vec::new();
        };
        // Translate every rect so the bbox center lands on the cursor.
        let shift = cursor - bbox_center;
        self.rects
            .iter()
            .map(|sq| Rectangle {
                id: 0, // a ghost, not a real square — the id is unused
                center: sq.center + shift,
                size: sq.size,
                color: sq.color,
            })
            .collect()
    }

    /// The center of the clipboard group's **bounding box** (the bounding
    /// box of the copied rects' `center ± size/2` corners) — or `None`
    /// when the clipboard holds no rectangles. The **paste anchor**: the
    /// ghost (`ghost_rects`) lands it on the cursor, and the commit
    /// (`ImageView::update_paste`) translates the pasted group by
    /// `cursor − bbox_center`, so the pasted group's bounding box center
    /// lands exactly where the ghost showed it.
    pub(crate) fn bbox_center(&self) -> Option<egui::Pos2> {
        if self.rects.is_empty() {
            return None;
        }
        // The group's bounding box: the extremes of the copied rects'
        // `center ± size/2` corners.
        let mut min = egui::pos2(f32::MAX, f32::MAX);
        let mut max = egui::pos2(f32::MIN, f32::MIN);
        for sq in &self.rects {
            let half = sq.size / 2.0_f32;
            let lo = sq.center - half;
            let hi = sq.center + half;
            min.x = min.x.min(lo.x);
            min.y = min.y.min(lo.y);
            max.x = max.x.max(hi.x);
            max.y = max.y.max(hi.y);
        }
        Some(egui::pos2((min.x + max.x) / 2.0_f32, (min.y + max.y) / 2.0_f32))
    }
}

/// The **Add** roll machinery: the ids of the next square and line to
/// add, the pre-rolled side the next **Add** click will place, and the
/// xorshift64* RNG state behind the random sides.
///
/// The pre-rolled side is shared with the Add tool's placement preview
/// (`ImageView::update_add`), so the preview shows the exact size the
/// click will place (the color is the **Color** tool's selected color,
/// passed in by the caller).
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
    /// it and rolls a fresh one.
    pub(crate) next_square_side: f32,
    /// xorshift64* RNG state (no extra dependency): the random side of
    /// the squares added (pre-rolled into `next_square_side`; the
    /// position is the cursor position and the color is the **Color**
    /// tool's selected color — see `Document::add_square_at`).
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

    /// A fresh random side (`SQ_SIDE_MIN`–`SQ_SIDE_MAX`, SVG units)
    /// from the RNG. `AddState::new` rolls the first one and
    /// `Document::add_square_at` rolls the next after placing: the
    /// pre-rolled side is exactly what the placement preview shows, so
    /// the preview and the placed square match in size.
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
    /// the **ids** of the two rectangles it connects — routed to points
    /// on their edges at render time by the `routing` module's
    /// deterministic orthogonal router, so moving a rectangle later
    /// re-routes its lines). Empty at startup.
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
    /// square match) — in the given `color` (the **Color** tool's
    /// selected color, threaded in by the app shell each frame); a
    /// fresh side is rolled for the next placement (see
    /// `AddState::roll_square_side`). The caller marks the SVG content
    /// dirty (`ImageView` owns the render bookkeeping) so the texture is
    /// re-rasterized on the next frame (the square appears as a new
    /// `<rect>` inside the image — no egui widget is involved).
    pub(crate) fn add_square_at(&mut self, center: egui::Pos2, color: egui::Color32) {
        let side = self.add.next_square_side;
        self.add.next_square_side = self.add.roll_square_side();
        self.squares.push(Rectangle {
            id: self.add.next_id,
            center,
            // New squares start as true squares (equal width and
            // height); an edge/corner drag (Select tool) can stretch
            // them into a rectangle.
            size: egui::vec2(side, side),
            color,
        });
        self.add.next_id += 1;
    }

    /// Connect the two rectangles `from` and `to` (their **ids**) with
    /// a new line colored `color` (the **Line** tool passes the **Color**
    /// tool's currently selected color — the same one new squares get):
    /// its endpoints are resolved at render time by the `routing`
    /// module's deterministic orthogonal route — moving a rectangle
    /// later re-routes its lines. Several lines between the same pair are allowed; each
    /// gets its own slot on the shared edges (see the `routing` module).
    /// Returns `false`, leaving the document unchanged, only when
    /// `from == to` (a self-loop is meaningless).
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

    /// Recolor the line with id `id` to `color` (the **Color** tool's
    /// click on a placed line, see `ImageView::update_color`): `true`
    /// when a line with that id existed, `false` (leaving the document
    /// unchanged) otherwise.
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

    /// The clipboard content of the current selection (the **Ctrl-C**
    /// copy): deep copies of the selected rectangles and of the lines
    /// whose **both** endpoint rectangles are selected — in document
    /// order (the vectors follow `squares` / `lines`, not the selection
    /// order). A line with one endpoint outside the selection is **not**
    /// copied: the clipboard is self-contained by construction (every
    /// copied line's endpoints are among the copied rects), so
    /// [`Document::paste`] can re-add the group with fresh ids without
    /// any dangling endpoint.
    pub(crate) fn clipboard_for(&self, sel: &Selection) -> Clipboard {
        Clipboard {
            rects: self
                .squares
                .iter()
                .filter(|sq| sel.has_rect(sq.id))
                .cloned()
                .collect(),
            lines: self
                .lines
                .iter()
                .filter(|l| sel.has_rect(l.from) && sel.has_rect(l.to))
                .cloned()
                .collect(),
        }
    }

    /// Paste a clipboard's group into the document (the **Ctrl-V**
    /// commit — the caller threads the paste offset in, e.g. the ghost's
    /// cursor position): the rects are re-added as clones translated by
    /// `offset` (applied to the centers) with **fresh ids** from
    /// `add.next_id` (advanced by one per rect), and the clipboard's
    /// lines are re-added with **fresh ids** from `add.next_line_id`
    /// (advanced by one per line), their endpoint ids remapped old →
    /// new (the clipboard is self-contained — `clipboard_for` only
    /// copies lines whose both endpoints are selected — so every remap
    /// resolves; a clipboard line whose endpoints are not both in the
    /// pasted set is skipped regardless). Returns the **new selection**:
    /// the pasted rects and pasted lines — the pasted group becomes the
    /// selection. The caller marks the SVG content dirty (`ImageView`
    /// owns the render bookkeeping) so the texture is re-rasterized on
    /// the next frame.
    pub(crate) fn paste(&mut self, clip: &Clipboard, offset: egui::Vec2) -> Selection {
        // The old → new rect id map the line remap below reads (the
        // pasted rects take the fresh ids in the clipboard's order).
        let mut id_map: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
        let mut pasted_rects = Vec::with_capacity(clip.rects.len());
        for sq in &clip.rects {
            let new_id = self.add.next_id;
            self.add.next_id += 1;
            id_map.insert(sq.id, new_id);
            pasted_rects.push(Rectangle {
                id: new_id,
                center: sq.center + offset,
                size: sq.size,
                color: sq.color,
            });
        }
        let mut pasted_lines = Vec::with_capacity(clip.lines.len());
        for line in &clip.lines {
            // Both endpoints must be among the pasted rects — by
            // construction they always are (see `clipboard_for`); the
            // filter keeps the invariant enforced at the paste, too.
            let (Some(from), Some(to)) = (id_map.get(&line.from), id_map.get(&line.to)) else {
                continue;
            };
            let new_id = self.add.next_line_id;
            self.add.next_line_id += 1;
            pasted_lines.push(Line {
                id: new_id,
                from: *from,
                to: *to,
                color: line.color,
            });
        }
        let sel = Selection {
            rects: pasted_rects.iter().map(|sq| sq.id).collect(),
            lines: pasted_lines.iter().map(|l| l.id).collect(),
        };
        self.squares.extend(pasted_rects);
        self.lines.extend(pasted_lines);
        sel
    }

    /// Remove a whole group (the Delete tool acting on the selection):
    /// the selected rectangles — **and every line attached to any of
    /// them** (the `remove_lines_for_rect` semantics: a deleted square
    /// must not leave its lines behind) — plus the selected line ids
    /// themselves. Everything else stays. Unknown ids are ignored.
    pub(crate) fn remove_group(&mut self, sel: &Selection) {
        self.squares.retain(|sq| !sel.has_rect(sq.id));
        for id in &sel.rects {
            self.remove_lines_for_rect(*id);
        }
        self.lines.retain(|l| !sel.has_line(l.id));
    }

    /// Recolor a whole group (the Color tool acting on the selection):
    /// every selected rectangle and every selected line turns to
    /// `color` — the multi-target counterpart of `set_square_color` /
    /// `set_line_color`. Unknown ids are ignored; returns the number of
    /// squares and lines actually recolored (the caller can skip the
    /// re-raster when it is 0).
    pub(crate) fn set_selection_color(&mut self, sel: &Selection, color: egui::Color32) -> usize {
        let mut changed = 0;
        for sq in &mut self.squares {
            if sel.has_rect(sq.id) {
                sq.color = color;
                changed += 1;
            }
        }
        for line in &mut self.lines {
            if sel.has_line(line.id) {
                line.color = color;
                changed += 1;
            }
        }
        changed
    }
}

#[cfg(test)]
#[path = "../test/document_tests.rs"]
mod tests;
