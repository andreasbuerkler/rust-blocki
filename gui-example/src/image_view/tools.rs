//! The left-click tool interactions of the `ImageView` class — the
//! Select / Add / Delete / Line / Color handling (the square grab, the
//! placement and removal of squares and lines, and the recoloring of
//! squares) and the tool cursors —
//! as methods on [`super::ImageView`], sharing its `doc` / `render` /
//! `interaction` state with the render and view code in [`super`].
//!
//! The active tool is *not* owned here: the `Buttons` class owns it and
//! the app shell passes it to the methods each frame. The phantom-hold
//! state is owned by the `Window` class (set by
//! `Window::move_or_resize`); `update_add` reads and clears it via the
//! `ghost_gate` gate in the [`crate::input`] module.

use eframe::egui;

use super::{ColorTool, ImageView};
use crate::input::{GrabRelease, PointerFrame};
use crate::model::{
    DragState, INITIAL_SIDE, LINE_HIT_PX, Rectangle, RectangleHint, Tool, anchor_and_dir,
    frontmost_hit, point_segment_distance, resize_square, screen_to_svg, snap_to_grid,
    svg_to_screen,
};
use crate::router::route_all;
use crate::window::resize_dir_at;

impl ImageView {
    /// The per-frame cleanup that runs whenever the **Select** tool is
    /// *not* active — the `update_square_drag` early return, shared by
    /// the Add, Delete and Line tools (all of them are non-Select): drop
    /// the in-flight grab and the Select-/Delete-tool hover hint, so a
    /// stale grab or highlight never survives a tool switch.
    ///
    /// - Clearing `hint` is the real invariant — `update_add` and
    ///   `update_delete` never touch it, so without this a stale
    ///   Select-tool highlight would survive the switch to another tool.
    /// - Clearing `drag_state` is a safety net for the one case where a
    ///   tool switch can actually carry a grab over: after a native
    ///   window move/resize the terminating release is lost (the WM eats
    ///   it), so a held grab persists until the next real click.
    ///
    /// It deliberately does **not** touch the **Line** tool's aids (the
    /// pending endpoint and the preview). This cleanup runs every frame
    /// while the Line tool is active (the Line tool is a non-Select
    /// tool), so clearing them here would wipe the pending endpoint on
    /// the frame after the first click — before the second click could
    /// commit the line ("select the Line tool, click two rectangles,
    /// nothing happens"). `update_line`'s own early return clears them
    /// when the tool switches away — the single source of truth, like
    /// the Add tool's ghost in `update_add`.
    ///
    /// Likewise it does **not** touch the **Delete**- and **Color**-tool
    /// line hover hint (`line_hint`): both are non-Select tools, so
    /// this cleanup runs every frame while either is active — clearing
    /// the hint here would wipe it on the very frame `update_delete`
    /// or `update_color` sets it (and mark the content dirty every
    /// frame while a line is hovered). Each tool's own early return
    /// clears it when the tool switches away — the single source of
    /// truth.
    ///
    /// Pure over the interaction state (no `egui::Ui`), so the contract
    /// is unit-tested directly.
    pub(crate) fn clear_non_select_state(&mut self) {
        self.interaction.drag_state = None;
        if self.interaction.hint.is_some() {
            self.interaction.hint = None;
            self.render.content_dirty = true;
        }
    }

    /// Interact with the squares with the **left** mouse button:
    ///
    /// - a press in a square's **center** grabs it for a **move**;
    /// - a press in the **outline band** around it grabs it for a
    ///   **resize** — the grabbed edge/corner follows the pointer while
    ///   the opposite side stays put (width and height change
    ///   independently, so a square becomes a rectangle);
    /// - hovering the center highlights the square's fill, hovering the
    ///   outline band highlights its outline — both *inside the SVG* (the
    ///   `hint` passed to [`crate::svg::build_screen_svg`]), so the user sees what a left
    ///   press will do; nothing is drawn with egui.
    ///
    /// The squares themselves are `<rect>`s inside the SVG (see
    /// [`crate::svg::build_screen_svg`]) — nothing is drawn with egui. The drag is driven
    /// directly from the primary pointer state, exactly like the right-drag
    /// pan in [`crate::image_view::ImageView::update_pan`] (egui's per-frame interaction claims proved
    /// unreliable here — the drag kept dropping between frames):
    ///
    /// - on left press, a rect-containment + outline-band hit test decides
    ///   which square is grabbed and how (frontmost first — later squares
    ///   paint over earlier ones in the SVG);
    /// - while the button is held, the grab follows the pointer (even if
    ///   the pointer leaves the square or the image, like egui's drag
    ///   capture): a move accumulates the pointer delta in the drag
    ///   state and stores the square on the routing grid (a slow drag
    ///   steps the square once the accumulation crosses a grid
    ///   boundary — kept inside the visible image, the current view), a
    ///   resize extends the anchored square to the pointer's position
    ///   (limited by the opposite view edge);
    /// - on release the grab is dropped.
    pub fn update_square_drag(&mut self, ui: &mut egui::Ui, img_rect: egui::Rect, tool: Tool) {
        // The Select tool owns the left-drag move/resize: in the Add and
        // Delete tools a left click places or removes a square instead
        // (`update_add` / `update_delete`), so drop any in-flight grab and
        // the hover hint (they would keep a misleading highlight). See
        // `clear_non_select_state` for what this does — and deliberately
        // does *not* do — to the Line tool's aids.
        if tool != Tool::Select {
            self.clear_non_select_state();
            return;
        }
        let frame = PointerFrame::snapshot(ui);

        // A held grab follows the pointer (even if the pointer leaves the
        // square or the image — like egui's drag capture): a move follows
        // the pointer delta, a resize extends the anchored square to the
        // pointer's position.
        self.apply_drag_frame(&frame, img_rect);

        // Release drops the grab (after the final frame above was applied).
        if frame.primary_released {
            self.interaction.drag_state = None;
        }

        // A left press grabs the frontmost square under the pointer — its
        // center (move) or an edge (resize — a corner grabs both of its
        // edges).
        self.start_grab(&frame, img_rect);

        // Hover highlight (screen aid): the frontmost square under the
        // pointer with its edges — or the square being grabbed, so the
        // highlight stays on it while a drag is held.
        self.update_square_hint(&frame, img_rect);
    }

    /// One frame of a held grab (the arms of the `drag_state` machine):
    /// a **move** follows the pointer delta, a **resize** extends the
    /// anchored square to the pointer's SVG position.
    fn apply_drag_frame(&mut self, frame: &PointerFrame, img_rect: egui::Rect) {
        if let Some(state) = self.interaction.drag_state {
            match state {
                // Move: the grabbed square follows the pointer delta
                // (points per SVG unit at the current zoom). Applied on the
                // release frame too, if that frame still has a delta — the
                // grab is dropped only after this (in `update_square_drag`).
                // The drag accumulates its position in `min` (the
                // un-snapped min corner) instead of re-reading the stored
                // square: the square itself always sits on the routing
                // grid, and re-deriving the position from it every frame
                // would drop every sub-grid-step movement (a slow drag —
                // less than half a step per frame — would never move the
                // square at all). The accumulator is kept inside the
                // visible image (the current view; if the square is larger
                // than the view on an axis it stays flush with that view
                // edge), and the stored square is the accumulator's min
                // corner snapped onto the grid. `max`/`min` instead of
                // `clamp` (which would panic when the rect is bigger than
                // the view).
                DragState::Move { id, min }
                    if (frame.delta.x != 0.0_f32 || frame.delta.y != 0.0_f32)
                        && let Some(sq) =
                            self.doc.squares.iter_mut().find(|s| s.id == id) =>
                {
                    let scale = img_rect.width() / self.doc.view.width();
                    let view = self.doc.view;
                    let mut min = min + frame.delta / scale;
                    let r = sq.rect();
                    min.x = min
                        .x
                        .max(view.min.x)
                        .min((view.max.x - r.width()).max(view.min.x));
                    min.y = min
                        .y
                        .max(view.min.y)
                        .min((view.max.y - r.height()).max(view.min.y));
                    sq.center = snap_to_grid(min + sq.size / 2.0, sq.size);
                    // Carry the un-snapped position into the next frame.
                    self.interaction.drag_state = Some(DragState::Move { id, min });
                    // The SVG content changed → re-rasterize on the next frame.
                    self.render.content_dirty = true;
                }
                // Resize: the shape anchored at the fixed side(s) extends
                // in its grab direction to the pointer's SVG position
                // (`screen_to_svg` at the current view).
                DragState::Resize {
                    id,
                    edges,
                    anchor,
                    dir,
                } if !frame.primary_released
                    && let Some(pos) = frame.pos =>
                {
                    let grab = screen_to_svg(self.doc.view, img_rect, pos);
                    if let Some(sq) = self.doc.squares.iter_mut().find(|s| s.id == id) {
                        resize_square(sq, anchor, dir, edges, grab, self.doc.view);
                    }
                    // The SVG content changed → re-rasterize on the next frame.
                    self.render.content_dirty = true;
                }
                _ => {}
            }
        }
    }

    /// A left press grabs the frontmost square under the pointer — its
    /// center (move) or an edge (resize — a corner grabs both of its
    /// edges) — the shared hit test (see `frontmost_hit`), which only
    /// hits inside the image rect.
    fn start_grab(&mut self, frame: &PointerFrame, img_rect: egui::Rect) {
        if frame.primary_pressed
            && let Some(pos) = frame.pos
            && let Some(RectangleHint { id, edges }) =
                frontmost_hit(self.doc.view, &self.doc.squares, pos, img_rect)
            && let Some(sq) = self.doc.squares.iter().find(|s| s.id == id)
        {
            if edges.is_edge() {
                // Per axis, the side opposite the grab point stays
                // fixed; the grabbed edge(s) extend from it.
                let grab = screen_to_svg(self.doc.view, img_rect, pos);
                let (anchor, dir) = anchor_and_dir(sq, grab);
                self.interaction.drag_state = Some(DragState::Resize {
                    id,
                    edges,
                    anchor,
                    dir,
                });
            } else {
                // The drag accumulates from the square's current (grid-snapped)
                // min corner.
                self.interaction.drag_state = Some(DragState::Move {
                    id,
                    min: sq.rect().min,
                });
            }
        }
    }

    /// The hover highlight (screen aid): the frontmost square under the
    /// pointer with its edges — or the square being grabbed, so the
    /// highlight stays on it while a drag is held. Only the SVG changes
    /// (the hint is passed to `build_screen_svg`); the re-raster happens
    /// only when the hint actually changes.
    fn update_square_hint(&mut self, frame: &PointerFrame, img_rect: egui::Rect) {
        let hint = self
            .interaction
            .drag_state
            .map(DragState::hint)
            .or_else(|| {
                frame
                    .pos
                    .and_then(|pos| frontmost_hit(self.doc.view, &self.doc.squares, pos, img_rect))
            });
        if hint != self.interaction.hint {
            self.interaction.hint = hint;
            self.render.content_dirty = true;
        }
    }

    /// Interact with the image with the **left** mouse button while the
    /// **Add** tool is active: a click on the image places a new square
    /// centered at the cursor position (the cursor's screen point
    /// converted to SVG units with the current view; the square is a new
    /// `<rect>` inside the SVG — see `add_square_at`, nothing is drawn
    /// with egui).
    ///
    /// Before the click, a **placement preview** guides the position:
    /// while the pointer is over the image (the same gate the click
    /// uses) and the primary button is not *really* held, the
    /// `preview` holds the ghost of the square the click would place —
    /// centered on the cursor, side `INITIAL_SIDE` (the exact size the
    /// click will place — `add_square_at` places the same fixed side),
    /// and the **Color** tool's selected color (the same one the click
    /// will apply — threaded in as `color` from the app shell).
    ///
    /// "Really held" is the `ghost_gate` gate of the `Window`'s
    /// `GrabRelease` state (the pure state machine `primary_really_held`
    /// in the `input` module, unit-tested in `input_tests.rs`): a real
    /// hold hides the ghost (the commit frame), but the *phantom* hold
    /// left when the WM eats the terminating release of a native
    /// move/resize we started does not — `Window::move_or_resize` marks
    /// the state lost (threaded in as `grab`), and the gate clears it
    /// once the down state recovers or a fresh press lands over the
    /// image (a press that cannot have initiated the native op), so the
    /// ghost is not dead after a window drag/resize.
    /// [`crate::svg::build_screen_svg`] draws it as a 50%-opacity
    /// (`PREVIEW_OPACITY`) dashed `<rect>` *inside the SVG*, after the
    /// squares (on top): nothing is drawn with egui, and the saved file
    /// (the `file_io` module's `build_save_svg`) never carries a preview.
    /// A preview change sets
    /// `content_dirty` → one re-raster (the hover-hint idiom).
    ///
    /// Driven from the raw primary-pointer state, exactly like the
    /// Select-tool drag in [`crate::image_view::ImageView::update_square_drag`] and the
    /// right-drag pan in [`crate::image_view::ImageView::update_pan`] — one-shot on the press
    /// frame, no egui claim — so it cannot leave a stale interaction
    /// behind.
    pub fn update_add(
        &mut self,
        ui: &mut egui::Ui,
        img_rect: egui::Rect,
        tool: Tool,
        grab: &mut GrabRelease,
        color: egui::Color32,
    ) {
        if tool != Tool::Add {
            // A stale preview (switched away from the Add tool) is a
            // screen aid like the Select-tool hint: clear it — the same
            // invariant `update_square_drag` applies to the hint.
            if self.interaction.preview.is_some() {
                self.interaction.preview = None;
                self.render.content_dirty = true;
            }
            return;
        }
        let frame = PointerFrame::snapshot(ui);
        if frame.primary_pressed
            && let Some(pos) = frame.pos
            && img_rect.contains(pos)
        {
            // Cursor screen point → SVG units at the current view (the
            // same mapping `update_square_drag` uses for its hit test),
            // snapped onto the routing grid: the new square is placed
            // on the grid (its min corner on a grid crossing).
            let center = snap_to_grid(
                screen_to_svg(self.doc.view, img_rect, pos),
                egui::vec2(INITIAL_SIDE, INITIAL_SIDE),
            );
            self.doc.add_square_at(center, color);
            self.render.content_dirty = true;
        }
        // Is the primary button *really* held? A real hold hides the
        // ghost (on the press frame the click commits — the ghost would
        // sit on top of the fresh square). A *phantom* hold must not:
        // after the native move/resize we started, the WM ate the
        // terminating release, so `primary_down()` is stuck `true` until
        // the next real click — treating that as a hold would keep the
        // ghost dead until then. The `ghost_gate` gate (the pure
        // `primary_really_held` state machine in the `input` module,
        // unit-tested) applies the `Window`'s `GrabRelease` state (set
        // by `Window::move_or_resize`, threaded in as `grab`) and
        // clears it when the down state recovers or a fresh press lands
        // over the image (a press that cannot have initiated the native
        // op — `window_action_at` never fires over the image).
        let pressed_over_image =
            frame.primary_pressed && frame.pos.is_some_and(|p| img_rect.contains(p));
        let held = grab.ghost_gate(frame.primary_down, pressed_over_image);
        let preview = if held {
            None
        } else {
            frame
                .pos
                .filter(|p| img_rect.contains(*p))
                .map(|p| {
                    // The ghost shows exactly what the click will place:
                    // the fixed initial side, snapped onto the routing
                    // grid (the same snap `update_add`'s press applies).
                    let center = snap_to_grid(
                        screen_to_svg(self.doc.view, img_rect, p),
                        egui::vec2(INITIAL_SIDE, INITIAL_SIDE),
                    );
                    Rectangle {
                        id: 0, // a ghost, not a real square — the id is unused
                        center,
                        size: egui::vec2(INITIAL_SIDE, INITIAL_SIDE),
                        route_size: egui::vec2(INITIAL_SIDE, INITIAL_SIDE),
                        color,
                    }
                })
        };
        if preview != self.interaction.preview {
            self.interaction.preview = preview;
            self.render.content_dirty = true;
        }
    }

    /// Clear the line hover hint (`line_hint`) — the screen aid the
    /// Delete and Color tools set while active. Called from
    /// `update_delete`'s and `update_color`'s early returns (each only
    /// while the other owner is also inactive — both early returns run
    /// every frame, see `show_texture` — the same per-frame double-clear
    /// invariant as the Add tool's ghost in `update_add` and the Line
    /// tool's aids in `update_line`; `clear_non_select_state` must *not*
    /// clear it, because that cleanup also runs every frame while the
    /// Delete or Color tool is active) and from `apply_load` (the ids
    /// changed).
    ///
    /// Pure over the interaction state (no `egui::Ui`), so the contract
    /// is unit-tested directly.
    pub(crate) fn clear_line_hint(&mut self) {
        if self.interaction.line_hint.is_some() {
            self.interaction.line_hint = None;
            self.render.content_dirty = true;
        }
    }

    /// Interact with the image with the **left** mouse button while the
    /// **Delete** tool is active: a click on a square removes it (the
    /// frontmost square under the cursor — the one the hover hint
    /// highlights, the same target the Select tool would grab — and its
    /// lines with it); a click on a placed line in empty image space
    /// (within `LINE_HIT_PX` of one of its segments, see `hit_line`)
    /// removes the line — the line's only removal path, since the Line
    /// tool only adds lines; a click in space that hits neither does
    /// nothing.
    ///
    /// Driven from the raw primary-pointer state, exactly like the Add tool
    /// in [`crate::image_view::ImageView::update_add`] and the right-drag pan in
    /// [`crate::image_view::ImageView::update_pan`] — one-shot on the press frame, no
    /// egui claim — so it cannot leave a stale interaction behind. The
    /// hover hint is the same SVG screen aid as in the Select tool
    /// (the `hint` field), so the user sees which square a left click
    /// would remove; it always highlights the **whole square** (no edge
    /// bars — a delete acts on the square as a whole, never an edge,
    /// see `RectangleHint::whole`); the hint is cleared after a
    /// successful delete.
    /// While no square is under the pointer, the line hint
    /// (`line_hint`, the screen aid co-owned with `update_color` — set
    /// on this path, cleared in this method's early return and in
    /// `apply_load`) draws the same shared hover highlight around the
    /// placed line under the cursor (a 50%-opaque `#808080` rect on top
    /// of its bounding box, expanded 5 px, with 5-px rounded corners),
    /// so the user sees which line
    /// a left click would remove; it is cleared after a
    /// successful line delete.
    pub fn update_delete(&mut self, ui: &mut egui::Ui, img_rect: egui::Rect, tool: Tool) {
        if tool != Tool::Delete {
            // A stale line hover hint (switched away from the Delete
            // tool) is a screen aid like the Add tool's ghost: clear it
            // here — this method's own early return is the single
            // source of truth (like `update_add` for its preview and
            // `update_line` for its aids; `clear_non_select_state`
            // must not clear it, because it also runs every frame while
            // the Delete tool is active). Only while the co-owner is
            // also inactive: both owners' early returns run every frame
            // (see `show_texture`), so an unguarded clear here would
            // wipe the hint the other owner set on this very frame (the
            // per-frame double-clear bug — the highlight then showed
            // only with the Color tool, which runs last).
            if tool != Tool::Color {
                self.clear_line_hint();
            }
            return;
        }
        let frame = PointerFrame::snapshot(ui);
        // The square under the pointer (frontmost first) and its edges —
        // the shared hit test (see `frontmost_hit`), which only hits inside the
        // image rect, so a square bigger than the current view cannot be
        // highlighted or removed from over the button rows or the margins;
        // only the id matters for a delete.
        let hit = frame
            .pos
            .and_then(|pos| frontmost_hit(self.doc.view, &self.doc.squares, pos, img_rect))
            // A delete acts on the square as a whole (no resize), so
            // the highlight is the whole-rect one wherever on the
            // square the pointer sits (no edge bars):
            .map(|hint| hint.whole());
        if hit != self.interaction.hint {
            self.interaction.hint = hit;
            self.render.content_dirty = true;
        }
        // The line hover hint (screen aid, see `line_hint`): when no
        // square is under the pointer (the square hint wins — squares
        // are hit-tested first), the placed line within `LINE_HIT_PX`
        // of the cursor (see `hit_line`) gets the same shared hover
        // highlight (a 50%-opaque `#808080` stroke along the line's
        // shape, 5 px on each side, square caps), so the user
        // sees which line a left
        // click would remove. Gated on the image rect, like the square
        // hint; the re-raster happens only when the hint actually
        // changes (the hover-hint idiom).
        let line_hint = match hit {
            Some(_) => None,
            None => frame
                .pos
                .filter(|pos| img_rect.contains(*pos))
                .and_then(|pos| self.hit_line(pos, img_rect)),
        };
        if line_hint != self.interaction.line_hint {
            self.interaction.line_hint = line_hint;
            self.render.content_dirty = true;
        }
        if frame.primary_pressed
            && let Some(pos) = frame.pos
            && img_rect.contains(pos)
        {
            if let Some(RectangleHint { id, .. }) = hit {
                // The frontmost square under the cursor (the one the
                // hover hint highlights) is removed…
                self.doc.squares.retain(|s| s.id != id);
                // …and a deleted rectangle must not leave its lines
                // behind.
                self.doc.remove_lines_for_rect(id);
                self.interaction.hint = None;
                self.render.content_dirty = true;
            } else if let Some(line_id) = self.hit_line(pos, img_rect) {
                // Empty image space: a placed line within `LINE_HIT_PX`
                // of the cursor is removed — the line's only removal
                // path (the Line tool never deletes) — and its hover
                // hint (the line is gone).
                self.doc.remove_line(line_id);
                self.interaction.line_hint = None;
                self.render.content_dirty = true;
            }
            // A press in space that hits neither does nothing.
        }
    }

    /// Interact with the image with the **left** mouse button while the
    /// **Line** tool is active:
    ///
    /// - a first click on a rectangle makes it the **pending** endpoint
    ///   (it is drawn with the pending-endpoint fill `FILL_PENDING` — a
    ///   state marker, not a hover case);
    /// - while the pending endpoint is set, hovering a *different*
    ///   rectangle shows a **dashed preview** of the line the next click
    ///   would commit, in the currently selected color (`line_preview`,
    ///   drawn inside the SVG, on top);
    /// - a second click on that other rectangle **commits** the line
    ///   (endpoints are the two rectangles' **ids** — the on-screen
    ///   position is resolved at render time on the two rectangles' 90° edges — dominant axis at the `from` end, the other axis at the `to` end (see `crate::model::LineEndpointLayout`),
    ///   so moving a rectangle later moves its lines) in the currently
    ///   selected color (the Color tool's choice — threaded in as
    ///   `color`, the same color new rectangles get from the Add tool);
    ///   a click on the pending rectangle again, or on empty image
    ///   space, **cancels**;
    /// - the tool only **adds** lines: a click in empty image space (even
    ///   over a placed line) just **cancels** a pending endpoint — removing
    ///   a line is the Delete tool's job (see `update_delete`).
    ///
    /// Several lines between the same two rectangles are allowed
    /// (`Document::add_line`): each gets its own slot on the shared
    /// edges at render time (see `LineEndpointLayout`).
    ///
    /// Driven from the raw primary-pointer state, exactly like the Add
    /// tool in [`crate::image_view::ImageView::update_add`] — one-shot on the press
    /// frame, no egui claim — so it cannot leave a stale interaction
    /// behind. The pending highlight and the preview are screen aids
    /// (like the Add tool's ghost): they are cleared when the tool
    /// switches away (this method's own early return — the same invariant
    /// as the Add tool's ghost; `update_square_drag` must not clear them,
    /// because its non-Select early return also runs every frame while
    /// the Line tool is active) and are never saved (the `file_io`
    /// module's `build_save_svg` takes no pending endpoint or preview
    /// line).
    pub fn update_line(
        &mut self,
        ui: &mut egui::Ui,
        img_rect: egui::Rect,
        tool: Tool,
        color: egui::Color32,
    ) {
        if tool != Tool::Line {
            // A stale pending endpoint / preview (switched away from the
            // Line tool) is a screen aid like the Add tool's ghost:
            // clear it — the same invariant `update_square_drag` applies
            // to the hint.
            if self.interaction.line_pending.is_some() || self.interaction.line_preview.is_some() {
                self.interaction.line_pending = None;
                self.interaction.line_preview = None;
                self.render.content_dirty = true;
            }
            return;
        }
        let frame = PointerFrame::snapshot(ui);
        // The rectangle under the pointer (frontmost first) — the shared
        // hit test (see `frontmost_hit`), which only hits inside the
        // image rect.
        let hovered_id = frame
            .pos
            .and_then(|pos| frontmost_hit(self.doc.view, &self.doc.squares, pos, img_rect))
            .map(|hint| hint.id);

        if frame.primary_pressed
            && let Some(pos) = frame.pos
            && img_rect.contains(pos)
        {
            match (self.interaction.line_pending, hovered_id) {
                (Some(pending), Some(hovered)) if pending == hovered => {
                    // Clicking the pending rectangle again cancels.
                    self.interaction.line_pending = None;
                    self.interaction.line_preview = None;
                    self.render.content_dirty = true;
                }
                (Some(pending), Some(hovered)) => {
                    // Second endpoint: commit the line (several lines
                    // between the same pair are allowed — `add_line`)
                    // in the currently selected color.
                    self.doc.add_line(pending, hovered, color);
                    self.interaction.line_pending = None;
                    self.interaction.line_preview = None;
                    self.render.content_dirty = true;
                }
                (None, Some(hovered)) => {
                    // First endpoint.
                    self.interaction.line_pending = Some(hovered);
                    self.interaction.line_preview = None;
                    self.render.content_dirty = true;
                }
                (_, None) => {
                    // Empty image space: a pending endpoint is cancelled
                    // (even over a placed line — the Line tool never
                    // deletes; the Delete tool removes lines, see
                    // `update_delete`).
                    self.interaction.line_pending = None;
                    self.interaction.line_preview = None;
                    self.render.content_dirty = true;
                }
            }
        }

        // Dashed preview (screen aid): from the pending rectangle to the
        // rectangle under the cursor — only while that is a *different*
        // rectangle (hovering the pending one keeps its highlight, no
        // line) — in the currently selected color. The re-raster
        // happens only when the preview changes (the hover-hint idiom).
        let preview = self.interaction.line_pending.and_then(|pending| {
            hovered_id
                .filter(|hovered| *hovered != pending)
                .map(|hovered| (pending, hovered, color))
        });
        if preview != self.interaction.line_preview {
            self.interaction.line_preview = preview;
            self.render.content_dirty = true;
        }
    }

    /// Interact with the image with the **left** mouse button while the
    /// **Color** tool is active: a click on a rectangle recolors it,
    /// or a click on a placed line in empty image space (within
    /// `LINE_HIT_PX` of one of its segments, see `hit_line`)
    /// recolors the line — both to the currently selected color (the
    /// Color button's dropdown choice — threaded in as
    /// `color_tool.color`, owned by the `Buttons` class); a click in
    /// space that hits neither (or over the open dropdown) does
    /// nothing.
    ///
    /// Driven from the raw primary-pointer state, exactly like the
    /// Delete tool in `update_delete` — one-shot on the press frame, no
    /// egui claim — so it cannot leave a stale interaction behind. The
    /// target rectangle is highlighted the same way the Delete tool
    /// highlights its target (the shared `hint` screen aid — the
    /// Select tool's non-Select cleanup clears it every frame, so this
    /// method re-sets it on its active path), so the user sees which
    /// rectangle a left click would recolor; it always highlights the
    /// **whole rectangle** (no edge bars — a recolor acts on the
    /// rectangle as a whole, never an edge, see
    /// `RectangleHint::whole`); the hint is kept after a
    /// successful recolor (the pointer is still over the rectangle,
    /// which now shows its new color). While no rectangle is under the
    /// pointer, the line hint (`line_hint`, the screen aid co-owned
    /// with `update_delete`) draws the same shared hover highlight
    /// around the placed line under the cursor (a 50%-opaque `#808080`
    /// rect on top of its bounding box, expanded 5 px, with 5-px
    /// rounded corners), so the user
    /// sees which line a left click would recolor.
    ///
    /// `color_tool` carries the selected color and the open
    /// dropdown's rect (`None` while it is closed): a pointer over the
    /// open dropdown is excluded from both hit tests — the swatch
    /// claims are registered after the canvas claim, so a swatch over
    /// the image wins the click, but this method is claim-free, so the
    /// exclusion is geometric.
    pub fn update_color(
        &mut self,
        ui: &mut egui::Ui,
        img_rect: egui::Rect,
        tool: Tool,
        color_tool: ColorTool,
    ) {
        if tool != Tool::Color {
            // The shared `hint` is owned by the Select tool: the
            // non-Select early return of `update_square_drag` (which
            // runs first, see `show_texture`) clears it every frame —
            // the same invariant the Delete- and Color-tool
            // `line_hint` relies on. This method must not clear it
            // itself: it also runs every frame while the Select tool
            // is active.
            // A stale line hover hint (switched away from the Color
            // tool) is a screen aid like the Add tool's ghost: clear it
            // here — this method's own early return is the single
            // source of truth (like `update_delete`'s;
            // `clear_non_select_state` must not clear it, because it
            // also runs every frame while the Color tool is active).
            // Only while the co-owner is also inactive: both owners'
            // early returns run every frame (see `show_texture`), so an
            // unguarded clear here would wipe the hint the other owner
            // set on this very frame (the per-frame double-clear bug —
            // the highlight then showed only with the Color tool,
            // which runs last).
            if tool != Tool::Delete {
                self.clear_line_hint();
            }
            return;
        }
        let frame = PointerFrame::snapshot(ui);
        // The rectangle under the pointer (frontmost first) — the
        // shared hit test (see `frontmost_hit`), which only hits
        // inside the image rect; a pointer over the open dropdown is
        // excluded geometrically (see `color_tool.menu`).
        let hit = frame
            .pos
            .filter(|pos| !color_tool.menu.is_some_and(|r| r.contains(*pos)))
            .and_then(|pos| frontmost_hit(self.doc.view, &self.doc.squares, pos, img_rect))
            // A recolor acts on the rectangle as a whole (no resize),
            // so the highlight is the whole-rect one wherever on the
            // rectangle the pointer sits (no edge bars):
            .map(|hint| hint.whole());
        if hit != self.interaction.hint {
            self.interaction.hint = hit;
            self.render.content_dirty = true;
        }
        // The line hover hint (screen aid, see `line_hint`): when no
        // rectangle is under the pointer (the rectangle hint wins —
        // rectangles are hit-tested first) and the pointer is not over
        // the open dropdown, the placed line within `LINE_HIT_PX` of
        // the cursor (see `hit_line`) gets the same shared hover
        // highlight (a 50%-opaque `#808080` stroke along the line's
        // shape, 5 px on each side, square caps), so the user
        // sees which line a left
        // click would recolor. Gated on the image rect, like the
        // rectangle hint; the re-raster happens only when the hint
        // actually changes (the hover-hint idiom).
        let line_hint = match hit {
            Some(_) => None,
            None => frame
                .pos
                .filter(|pos| !color_tool.menu.is_some_and(|r| r.contains(*pos)))
                .filter(|pos| img_rect.contains(*pos))
                .and_then(|pos| self.hit_line(pos, img_rect)),
        };
        if line_hint != self.interaction.line_hint {
            self.interaction.line_hint = line_hint;
            self.render.content_dirty = true;
        }
        if frame.primary_pressed
            && let Some(pos) = frame.pos
            && img_rect.contains(pos)
            && !color_tool.menu.is_some_and(|r| r.contains(pos))
        {
            if let Some(RectangleHint { id, .. }) = hit {
                // The frontmost rectangle under the cursor (the one
                // the hover hint highlights) is recolored — a pure
                // state change (the saved file persists the fill).
                self.doc.set_square_color(id, color_tool.color);
                self.render.content_dirty = true;
            } else if let Some(line_id) = self.hit_line(pos, img_rect) {
                // Empty image space: a placed line within `LINE_HIT_PX`
                // of the cursor is recolored — the same state change
                // (the saved file persists the line's color). A press
                // in space that hits neither does nothing.
                self.doc.set_line_color(line_id, color_tool.color);
                self.render.content_dirty = true;
            }
        }
    }

    /// The first placed line whose on-screen shape (the routed
    /// polyline from [`crate::router::route_all`] — the grid route
    /// between the two endpoint rectangles' connection points, or the
    /// dashed fallback — mapped to screen points at the current view)
    /// lies within `LINE_HIT_PX` of `pos` — or `None`. The
    /// Delete- and Color-tool line hit test: squares are hit-tested
    /// first (the `frontmost_hit` in `update_delete` / `update_color`),
    /// so this only sees clicks in empty image space — over a line, or
    /// off it (a miss acts on nothing).
    fn hit_line(&self, pos: egui::Pos2, img_rect: egui::Rect) -> Option<u32> {
        // One routing pass for the whole query (the same shapes the
        // render draws — every line's polyline, stubs and bends
        // included):
        let routes = route_all(&self.doc.squares, &self.doc.lines);
        self.doc.lines.iter().find_map(|line| {
            let shape = routes.shape_of(line)?;
            // The line's on-screen segments — every consecutive point
            // pair of its polyline — within tolerance of `pos`:
            let pts: Vec<egui::Pos2> = shape
                .points
                .iter()
                .map(|p| svg_to_screen(self.doc.view, img_rect, *p))
                .collect();
            let hit = pts
                .windows(2)
                .any(|w| point_segment_distance(pos, w[0], w[1]) <= LINE_HIT_PX);
            hit.then_some(line.id)
        })
    }

    /// Add- / Delete- / Line- / Color-tool cursor (a plain position test
    /// — no claim, so it cannot leave a stale interaction): a crosshair
    /// over the image, outside the buttons and the resize bands, tells
    /// the user a left click acts on the image — Add places a new square
    /// at the cursor position, Delete removes the square or the line
    /// under the cursor, Line connects two rectangles, Color recolors
    /// the rectangle or the line under the cursor.
    /// With `bands_active = false` (full screen — the caller sends no
    /// BeginResize there) the crosshair covers the whole image: the
    /// 16 px corner bands no longer shadow its corner slivers.
    pub fn update_tool_cursor(
        &self,
        ui: &mut egui::Ui,
        panel: egui::Rect,
        img_rect: egui::Rect,
        buttons: &[egui::Rect],
        bands_active: bool,
        tool: Tool,
    ) {
        let frame = PointerFrame::snapshot(ui);
        if (tool == Tool::Add || tool == Tool::Delete || tool == Tool::Line || tool == Tool::Color)
            && let Some(pos) = frame.pos
            && img_rect.contains(pos)
            && !buttons.iter().any(|b| b.contains(pos))
            && (!bands_active || resize_dir_at(panel, pos).is_none())
        {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
    }
}

#[cfg(test)]
#[path = "../../test/tools_tests.rs"]
mod tests;
