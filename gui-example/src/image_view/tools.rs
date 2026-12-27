//! The left-click tool interactions of the `ImageView` class — the
//! Select / Add / Delete / Line / Color handling (the square grab —
//! single-square or, for a target in the group selection, the whole
//! selected group — the placement and removal of squares and lines,
//! the recoloring of squares, and the marquee (rubber band) group
//! selection of the Select / Delete / Color tools) and the tool
//! cursors — as methods on [`super::ImageView`], sharing its `doc` /
//! `render` / `interaction` state with the render and view code in
//! [`super`].
//!
//! The three marquee tools are **group-aware**: their press action
//! (move / delete / recolor) acts on the whole selection when the
//! press target is already in it, and on the single target otherwise —
//! the confirmed interaction model (a selected target is a group
//! action, an unselected one the established single-target behavior).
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
    DragState, LINE_HIT_PX, MarqueeDrag, Rectangle, RectangleHint, Selection, Tool,
    anchor_and_dir, frontmost_hit, is_marquee_click, marquee_press_is_empty,
    point_segment_distance, resize_square, screen_to_svg, select_in_rect, svg_to_screen,
};
use crate::routing::RoutedLine;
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
    /// - a press in a square's **center** grabs it for a **move** —
    ///   the whole selected **group** when the square is in the current
    ///   selection (every selected rect rides along, rigid — the group's
    ///   bounding box is what the view clamp reads), or just the square
    ///   when it is not (the press also **replaces the selection** with
    ///   that square — a click on an unselected square makes it the
    ///   selection);
    /// - a press in the **outline band** around it grabs it for a
    ///   **resize** — the grabbed edge/corner follows the pointer while
    ///   the opposite side stays put (width and height change
    ///   independently, so a square becomes a rectangle). A resize is
    ///   never a group action: it always acts on the single grabbed
    ///   square (even a selected one) and leaves the selection
    ///   untouched;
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
    ///   capture): a move follows the pointer delta (kept inside the
    ///   visible image — the current view; for a group move, the group's
    ///   bounding box is kept inside it, rigid — see
    ///   [`Self::move_group`]), a resize extends the anchored
    ///   square to the pointer's position (limited by the opposite view
    ///   edge);
    /// - on release the grab is dropped — the selection **stays** (the
    ///   moved group remains selected).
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
    /// a **move** follows the pointer delta — the single grabbed square
    /// for a one-id grab, the whole rigid group (the group's bounding
    /// box clamped to the view, see [`Self::move_group`]) for a
    /// multi-id grab — and a **resize** extends the anchored square to
    /// the pointer's SVG position.
    fn apply_drag_frame(&mut self, frame: &PointerFrame, img_rect: egui::Rect) {
        // The state is cloned out: `DragState` is no longer `Copy` (the
        // move arm carries the ids as a `Vec`), and the clone keeps the
        // match free of a partial move out of the interaction state —
        // the vector is small (one id per moved square).
        if let Some(state) = self.interaction.drag_state.clone() {
            match state {
                // Move: the grabbed square follows the pointer delta
                // (points per SVG unit at the current zoom) — a
                // one-element `ids` moves that square alone (the
                // per-square view clamp below), a group `ids` moves
                // every selected rect rigid (see `move_group`). Applied
                // on the release frame too, if that frame still has a
                // delta — the grab is dropped only after this (in
                // `update_square_drag`).
                DragState::Move { ids }
                    if (frame.delta.x != 0.0_f32 || frame.delta.y != 0.0_f32)
                        && let Some(grabbed) = ids.first().copied()
                        && self.doc.squares.iter().any(|s| s.id == grabbed) =>
                {
                    let scale = img_rect.width() / self.doc.view.width();
                    let delta = frame.delta / scale;
                    if ids.len() == 1 {
                        // The single-square move — the per-square
                        // clamp, unchanged: it stays exactly as it was
                        // before the group move (a one-element group
                        // bbox clamp would differ: its flush rule pins
                        // a square larger than the view to the view's
                        // max edge, the group's leaves an overflowing
                        // axis unclamped — the two rules stay separate
                        // so neither regresses).
                        if let Some(sq) = self.doc.squares.iter_mut().find(|s| s.id == grabbed) {
                            sq.center += delta;
                            // Keep the square inside the visible image
                            // (the current view); if it is larger than
                            // the view on an axis it stays flush with
                            // that view edge. `max`/`min` instead of
                            // `clamp` (which would panic when the rect
                            // is bigger than the view).
                            let view = self.doc.view;
                            let half = egui::vec2(sq.size.x, sq.size.y) / 2.0_f32;
                            sq.center.x = sq
                                .center
                                .x
                                .max(view.min.x + half.x)
                                .min(view.max.x - half.x);
                            sq.center.y = sq
                                .center
                                .y
                                .max(view.min.y + half.y)
                                .min(view.max.y - half.y);
                        }
                    } else {
                        // The group move: one clamped delta for every
                        // selected rect — the group stays rigid.
                        self.move_group(&ids, delta);
                    }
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

    /// One frame of a **group** move: the pointer delta (SVG units) is
    /// applied to **every** rect in `ids` — the group moves **rigid**
    /// (the relative positions never change: per-rect clamping would
    /// distort it, the rects hitting different view edges stopping at
    /// different points), so the delta *itself* is clamped per axis so
    /// the group's **bounding box** stays inside the current view — the
    /// group-level mirror of the single-square flush-with-view-edge
    /// rule: an axis whose bbox extent is larger than the view is **not**
    /// clamped there (the group is bigger than the view on that axis and
    /// may extend past its edges, exactly like a single square larger
    /// than the view stays flush with that view edge); an axis the bbox
    /// exactly fills is clamped to a zero delta on it. Rects in `ids`
    /// that no longer exist in the document are skipped.
    ///
    /// The single-square move deliberately keeps the per-square clamp in
    /// [`Self::apply_drag_frame`] instead of going through here: a
    /// one-element bbox clamp would differ from it (the per-square rule
    /// pins a square larger than the view to the view's *max* edge on an
    /// overflowing axis, this rule leaves the axis unclamped) — the two
    /// stay separate so neither regresses the other.
    fn move_group(&mut self, ids: &[u32], delta: egui::Vec2) {
        // The group's bounding box (SVG units): the extremes of the
        // moved rects' corners.
        let mut min = egui::pos2(f32::MAX, f32::MAX);
        let mut max = egui::pos2(f32::MIN, f32::MIN);
        for sq in self.doc.squares.iter().filter(|sq| ids.contains(&sq.id)) {
            let half = sq.size / 2.0_f32;
            let lo = sq.center - half;
            let hi = sq.center + half;
            min.x = min.x.min(lo.x);
            min.y = min.y.min(lo.y);
            max.x = max.x.max(hi.x);
            max.y = max.y.max(hi.y);
        }
        // Clamp the delta so the (moved) bbox stays inside the view on
        // every axis the bbox fits — an overflowing axis is left
        // unclamped (see above). `max`/`min` instead of `clamp` (which
        // would panic when the limits cross — unreachable here: an axis
        // is only clamped when its bbox fits the view, so the limits
        // never cross).
        let view = self.doc.view;
        let mut delta = delta;
        if max.x - min.x <= view.width() {
            delta.x = delta.x.max(view.min.x - min.x).min(view.max.x - max.x);
        }
        if max.y - min.y <= view.height() {
            delta.y = delta.y.max(view.min.y - min.y).min(view.max.y - max.y);
        }
        // The clamped delta rides every moved rect — the group stays
        // rigid.
        for sq in self.doc.squares.iter_mut().filter(|sq| ids.contains(&sq.id)) {
            sq.center += delta;
        }
    }

    /// A left press grabs the frontmost square under the pointer — its
    /// center (move) or an edge (resize — a corner grabs both of its
    /// edges) — the shared hit test (see `frontmost_hit`), which only
    /// hits inside the image rect.
    ///
    /// The center grab is **group-aware**: a square **in** the current
    /// selection grabs the whole group (every selected rect — the `ids`
    /// of [`DragState::Move`]; the group moves rigid, see
    /// [`Self::move_group`], and the drag hint stays `ids[0]`-based —
    /// the selection highlight covers the rest), a square **outside**
    /// it becomes the selection itself (the press replaces the
    /// selection with just that square — `content_dirty` so the
    /// highlight moves) and moves alone. The edge/corner grab is never
    /// a group action: a resize always acts on the single grabbed
    /// square (even a selected one) and leaves the selection untouched.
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
            } else if self.interaction.selection.has_rect(id) {
                // A center press on a **selected** square grabs the
                // whole group: every selected rect rides along (the
                // selection is untouched — it stays after the release,
                // the moved group remaining selected).
                self.interaction.drag_state = Some(DragState::Move {
                    ids: self.interaction.selection.rects.clone(),
                });
            } else {
                // A center press on an **unselected** square: it
                // becomes the selection — replacing any previous one
                // (the highlight moves with it) — and moves alone.
                self.interaction.selection = Selection {
                    rects: vec![id],
                    lines: vec![],
                };
                self.render.content_dirty = true;
                self.interaction.drag_state = Some(DragState::Move { ids: vec![id] });
            }
        }
    }

    /// The hover highlight (screen aid): the frontmost square under the
    /// pointer with its edges — or the square being grabbed, so the
    /// highlight stays on it while a drag is held. Only the SVG changes
    /// (the hint is passed to `build_screen_svg`); the re-raster happens
    /// only when the hint actually changes.
    fn update_square_hint(&mut self, frame: &PointerFrame, img_rect: egui::Rect) {
        // The state is cloned out: `DragState` is no longer `Copy` (the
        // move arm carries the ids as a `Vec`), and `hint()` takes it by
        // value while the fallback closure below borrows `self`.
        let hint = self
            .interaction
            .drag_state
            .clone()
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
    /// centered on the cursor, side `next_square_side` (the exact size the click will
    /// place — pre-rolled, consumed and re-rolled by `add_square_at`),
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
            // same mapping `update_square_drag` uses for its hit test).
            let center = screen_to_svg(self.doc.view, img_rect, pos);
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
                .map(|p| Rectangle {
                    id: 0, // a ghost, not a real square — the id is unused
                    center: screen_to_svg(self.doc.view, img_rect, p),
                    size: egui::vec2(self.doc.add.next_square_side, self.doc.add.next_square_side),
                    color,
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
    /// lines with it); **when the square is in the group selection the
    /// whole selection goes instead** (the group delete — every selected
    /// rect, every line attached to any of them, and the selected line
    /// ids — see [`Self::delete_selected_group`]); a click on a placed
    /// line in empty image space (within `LINE_HIT_PX` of its on-screen
    /// segment, see `hit_line`) removes the line — the line's only
    /// removal path, since the Line tool only adds lines (a **selected**
    /// line triggers the same group delete) — a click in space that hits
    /// neither does nothing.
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
    /// `apply_load`) draws the same shared hover highlight **along**
    /// the placed line under the cursor (a transparent round-capped
    /// `#808080` `<line>` following the segment itself, 50% opacity,
    /// widened by the same 5-px margin per side (`HOVER_HIGHLIGHT_MARGIN_PX`)),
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
        // highlight (a transparent round-capped `#808080` `<line>`
        // along it — 50% opacity, widened by the same 5-px margin per side), so the user
        // sees which line a left
        // click would remove. Gated on the image rect, like the square
        // hint; the re-raster happens only when the hint actually
        // changes (the hover-hint idiom).
        let routed = self.routed_lines();
        let line_hint = match hit {
            Some(_) => None,
            None => frame
                .pos
                .filter(|pos| img_rect.contains(*pos))
                .and_then(|pos| self.hit_line(pos, img_rect, &routed)),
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
                if self.interaction.selection.has_rect(id) {
                    // The press target is **in the selection**: the
                    // whole selection goes (the group delete — the
                    // single-delete branch below must not also run on
                    // this press).
                    self.delete_selected_group();
                } else {
                    // The ids of the lines the square carries — they go with
                    // it, so they leave the selection too (collected before
                    // the removal, while the lines are still there).
                    let attached: Vec<u32> = self
                        .doc
                        .lines
                        .iter()
                        .filter(|l| l.from == id || l.to == id)
                        .map(|l| l.id)
                        .collect();
                    // The frontmost square under the cursor (the one the
                    // hover hint highlights) is removed…
                    self.doc.squares.retain(|s| s.id != id);
                    // …and a deleted rectangle must not leave its lines
                    // behind.
                    self.doc.remove_lines_for_rect(id);
                    // …and neither may a deleted target stay selected (the
                    // delete already marks the content dirty — the selection
                    // highlight rides the same re-raster).
                    self.drop_from_selection(&[id], &attached);
                    self.interaction.hint = None;
                    self.render.content_dirty = true;
                }
            } else if let Some(line_id) = self.hit_line(pos, img_rect, &routed) {
                if self.interaction.selection.has_line(line_id) {
                    // The press target (the placed line) is **in the
                    // selection**: the whole selection goes (the group
                    // delete) — the single-line branch below must not
                    // also run on this press.
                    self.delete_selected_group();
                } else {
                    // Empty image space: a placed line within `LINE_HIT_PX`
                    // of the cursor is removed — the line's only removal
                    // path (the Line tool never deletes) — and its hover
                    // hint (the line is gone).
                    self.doc.remove_line(line_id);
                    self.drop_from_selection(&[], &[line_id]);
                    self.interaction.line_hint = None;
                    self.render.content_dirty = true;
                }
            }
            // A press in space that hits neither does nothing — the
            // marquee owns it (see `update_marquee`, which runs before
            // this method in `show_texture`).
        }
    }

    /// The **group delete** of `update_delete`: the press target (a
    /// square or a placed line) is **in the selection**, so the whole
    /// selection goes — [`Document::remove_group`] removes the selected
    /// rects, every line attached to any of them, and the selected line
    /// ids — and the selection itself is cleared (it is gone, so nothing
    /// may stay selected) along with the hover and line hints (their
    /// targets are among the removed — whichever of the two the press
    /// set on this frame). The content is marked dirty: the removals and
    /// the cleared highlights ride the same re-raster.
    fn delete_selected_group(&mut self) {
        self.doc.remove_group(&self.interaction.selection);
        self.interaction.selection = Selection::default();
        self.interaction.hint = None;
        self.interaction.line_hint = None;
        self.render.content_dirty = true;
    }

    /// Drop the given rectangle and line ids from the group selection —
    /// the selection hygiene of a delete: a removed target must not stay
    /// selected (its highlight would point at a missing square/line).
    /// No-op for empty id lists. The callers (the delete paths of
    /// `update_delete`) already mark the content dirty — the selection
    /// highlight rides the same re-raster.
    fn drop_from_selection(&mut self, rect_ids: &[u32], line_ids: &[u32]) {
        if rect_ids.is_empty() && line_ids.is_empty() {
            return;
        }
        self.interaction
            .selection
            .rects
            .retain(|id| !rect_ids.contains(id));
        self.interaction
            .selection
            .lines
            .retain(|id| !line_ids.contains(id));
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
    ///   position is routed at render time by the `routing` module,
    ///   so moving a rectangle later re-routes its lines) in the currently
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
    /// edges at render time (see the `routing` module).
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
    /// `LINE_HIT_PX` of its on-screen segment, see `hit_line`)
    /// recolors the line — both to the currently selected color (the
    /// Color button's dropdown choice — threaded in as
    /// `color_tool.color`, owned by the `Buttons` class); **when the
    /// target is in the group selection, the whole selection is
    /// recolored instead** (every selected rect and every selected
    /// line — [`Document::set_selection_color`], the selection
    /// staying); a click in space that hits neither (or over the open
    /// dropdown) does nothing.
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
    /// **along** the placed line under the cursor (a transparent
    /// round-capped `#808080` `<line>` following the segment itself,
    /// 50% opacity, widened by the same 5-px margin per side), so the user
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
        // highlight (a transparent round-capped `#808080` `<line>`
        // along it — 50% opacity, widened by the same 5-px margin per side), so the user
        // sees which line a left
        // click would recolor. Gated on the image rect, like the
        // rectangle hint; the re-raster happens only when the hint
        // actually changes (the hover-hint idiom).
        let routed = self.routed_lines();
        let line_hint = match hit {
            Some(_) => None,
            None => frame
                .pos
                .filter(|pos| !color_tool.menu.is_some_and(|r| r.contains(*pos)))
                .filter(|pos| img_rect.contains(*pos))
                .and_then(|pos| self.hit_line(pos, img_rect, &routed)),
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
                if self.interaction.selection.has_rect(id) {
                    // The press target is **in the selection**: the
                    // whole selection is recolored — every selected
                    // rect and every selected line (the selection
                    // stays; the open-dropdown exclusion above already
                    // gates this branch like the single one). A zero
                    // recolor count (no selected target exists anymore)
                    // is harmless — the dirty mark just costs one
                    // no-op re-raster.
                    self.doc
                        .set_selection_color(&self.interaction.selection, color_tool.color);
                    self.render.content_dirty = true;
                } else {
                    // The frontmost rectangle under the cursor (the one
                    // the hover hint highlights) is recolored — a pure
                    // state change (the saved file persists the fill).
                    self.doc.set_square_color(id, color_tool.color);
                    self.render.content_dirty = true;
                }
            } else if let Some(line_id) = self.hit_line(pos, img_rect, &routed) {
                if self.interaction.selection.has_line(line_id) {
                    // The press target (the placed line) is **in the
                    // selection**: the whole selection is recolored
                    // (see above).
                    self.doc
                        .set_selection_color(&self.interaction.selection, color_tool.color);
                    self.render.content_dirty = true;
                } else {
                    // Empty image space: a placed line within `LINE_HIT_PX`
                    // of the cursor is recolored — the same state change
                    // (the saved file persists the line's color). A press
                    // in space that hits neither does nothing.
                    self.doc.set_line_color(line_id, color_tool.color);
                    self.render.content_dirty = true;
                }
            }
        }
    }

    /// **Ctrl-C** — copy the current selection into the clipboard
    /// ([`super::InteractionState::clipboard`], see
    /// [`crate::document::Clipboard`]): the selected rectangles and the
    /// lines whose **both** endpoint rectangles are selected
    /// ([`crate::document::Document::clipboard_for`]). An empty
    /// selection copies nothing (the clipboard keeps its previous
    /// content — a stray Ctrl-C must not wipe a group the user already
    /// copied). **Paste mode is not armed** (that is `paste_arm`'s
    /// job, Ctrl-V): nothing is drawn and the content stays clean —
    /// the clipboard is invisible until a paste.
    ///
    /// Pure over the state (no `egui::Ui`), driven by the key handling
    /// in `App::update`.
    pub fn copy_selection(&mut self) {
        if !self.interaction.selection.is_empty() {
            self.interaction.clipboard =
                Some(self.doc.clipboard_for(&self.interaction.selection));
        }
    }

    /// **Ctrl-V** — arm paste mode ([`super::InteractionState::pasting`]):
    /// the clipboard's squares start ghosting at the cursor (the ghost
    /// is maintained by `update_paste` every frame). The decision on an
    /// **empty clipboard**: a Ctrl-V with no clipboard but a live
    /// selection **copies the selection first** (the natural "select,
    /// Ctrl-V" flow); with neither a clipboard nor a selection **nothing
    /// happens** (there is nothing to paste). An existing clipboard
    /// survives a selection change — the copy is a snapshot, and paste
    /// mode arms on it regardless of what is selected now.
    ///
    /// Pure over the state (no `egui::Ui`), driven by the key handling
    /// in `App::update`.
    pub fn paste_arm(&mut self) {
        if self.interaction.clipboard.is_none() && !self.interaction.selection.is_empty() {
            self.copy_selection();
        }
        if self.interaction.clipboard.is_some() {
            self.interaction.pasting = true;
            // The paste ghost appears on the next frame (update_paste);
            // the re-raster is needed either way (the commit click and
            // the tool suppression change what the image shows).
            self.render.content_dirty = true;
        }
    }

    /// **Escape** — cancel paste mode: leave paste mode and clear the
    /// ghost screen aid (dirty only when a ghost was shown — no spurious
    /// re-raster on a plain Escape). The **clipboard is kept** (cancelling
    /// the placement must not lose the copied group — a further Ctrl-V
    /// re-arms it). Pure over the state (no `egui::Ui`), driven by the
    /// key handling in `App::update`; a no-op while paste mode is not
    /// armed.
    pub fn cancel_paste(&mut self) {
        self.interaction.pasting = false;
        if self.interaction.paste_ghost.is_some() {
            self.interaction.paste_ghost = None;
            self.render.content_dirty = true;
        }
    }

    /// One frame of **paste mode** (runs every frame while
    /// [`super::InteractionState::pasting`] is armed — `show_texture`
    /// calls it **instead of** the marquee and the five tool updates,
    /// and the double-click view reset; the pan and the zoom keep
    /// running, so the ghost survives a view change — it is recomputed
    /// from the pointer and the current view every frame):
    ///
    /// - the **ghost** (screen aid): while the pointer is inside the
    ///   image rect, the clipboard's copied rects anchored
    ///   **bbox-center-on-cursor** ([`crate::document::Clipboard::ghost_rects`])
    ///   — the group follows the cursor as a unit; off the image (or no
    ///   pointer), `None`. Stored in
    ///   [`super::InteractionState::paste_ghost`] and passed to
    ///   [`crate::svg::build_screen_svg`] (one translucent rect per
    ///   ghost square); the re-raster happens only when the ghost
    ///   actually changes (the hover-hint idiom — the owned rects are
    ///   compared).
    /// - the **commit** — a left press inside the image rect:
    ///   [`crate::document::Document::paste`] re-adds the group
    ///   (fresh ids, the lines remapped to them) translated so its
    ///   bounding-box center lands exactly on the cursor (offset =
    ///   `cursor − clipboard.bbox_center()` — the same anchor the ghost
    ///   used), the pasted group **becomes the selection**, paste mode
    ///   and the ghost are cleared, and the content is marked dirty.
    ///   The hints and the marquee state are left alone (they belong
    ///   to the tools, which never ran this frame). A press **outside**
    ///   the image does nothing — paste mode stays armed (Escape or a
    ///   click inside commits). A clipboard without rectangles (lines
    ///   only) has no anchor: the click ends paste mode without
    ///   touching the document (there is nothing to place).
    ///
    /// Driven from the raw primary-pointer state (`PointerFrame`),
    /// exactly like the tools — one-shot on the press frame, no egui
    /// claim.
    pub fn update_paste(&mut self, ui: &mut egui::Ui, img_rect: egui::Rect) {
        let frame = PointerFrame::snapshot(ui);
        // The cursor's SVG point — only while the pointer is inside the
        // image rect (the same gate the tools' clicks use): `None` off
        // the image, so neither the ghost nor the commit has an anchor.
        let cursor = frame
            .pos
            .filter(|p| img_rect.contains(*p))
            .map(|p| screen_to_svg(self.doc.view, img_rect, p));
        // The ghost: the clipboard's rects anchored bbox-center-on-cursor
        // (an empty ghost list — a lines-only clipboard — collapses to
        // `None`: nothing to draw). The re-raster happens only when the
        // ghost actually changes (the hover-hint idiom).
        let ghost = cursor
            .and_then(|cursor| {
                self.interaction
                    .clipboard
                    .as_ref()
                    .map(|clip| clip.ghost_rects(cursor))
                    .filter(|ghosts| !ghosts.is_empty())
            });
        if ghost != self.interaction.paste_ghost {
            self.interaction.paste_ghost = ghost;
            self.render.content_dirty = true;
        }
        // The commit click (a press inside the image, while armed):
        // paste the group with its bbox center on the cursor — the
        // exact position the ghost showed. The clipboard is cloned out:
        // `Document::paste` takes `&mut self.doc` while reading it, and
        // the vector is small (the pasted group).
        if frame.primary_pressed
            && let (Some(cursor), Some(clip)) = (cursor, self.interaction.clipboard.clone())
        {
            if let Some(center) = clip.bbox_center() {
                let offset = cursor - center;
                self.interaction.selection = self.doc.paste(&clip, offset);
            }
            self.interaction.pasting = false;
            self.interaction.paste_ghost = None;
            self.render.content_dirty = true;
        }
    }

    /// The **marquee** (rubber band) interaction of the three marquee
    /// tools (**Select**, **Delete**, **Color**): a left press on
    /// **empty image space** — no square under the cursor, and (for
    /// Delete/Color) no placed line either, and (for Color) not over the
    /// open dropdown (`menu`) — starts the band ([`MarqueeDrag`], screen
    /// coordinates) at the press point; while the button is held the band
    /// follows the pointer (even outside the image, like the square
    /// drag); on release the rectangles and lines lying **fully** inside
    /// the band (SVG units, [`select_in_rect`]) become the
    /// `selection` — a press-release pair that stayed within
    /// [`MARQUEE_CLICK_THRESHOLD_PX`](crate::model::MARQUEE_CLICK_THRESHOLD_PX)
    /// on both axes is a plain click on empty space and **clears** the
    /// selection instead.
    ///
    /// The empty-space test is the exact complement of the Delete/Color
    /// press actions (which fire only on a square or a line hit), so a
    /// press starts either the tool action or the marquee, never both —
    /// and `show_texture` runs this method **before** the tool updates,
    /// so the test sees the same document the tools will act on (a press
    /// that deleted a square must not also read as empty afterwards).
    ///
    /// The selection **persists across tool switches**: the marquee is
    /// only ever *active* for the three marquee tools — a switch to Add
    /// or Line mid-drag clears the band (this method's own early return,
    /// the single source of truth, like the Add tool's ghost and the
    /// Line tool's aids; `clear_non_select_state` must **not** clear it,
    /// because that cleanup also runs every frame while the Delete or
    /// the Color tool is active and would wipe the band on the very
    /// frame this method starts it). The selection is cleared by a plain
    /// empty click and by `apply_load` — nothing else.
    ///
    /// Driven from the raw primary-pointer state, exactly like the other
    /// tools — no egui claim. Every change (the band starting, following
    /// the pointer, ending) sets `content_dirty` → one re-raster (the
    /// screen-aid idiom); the band and the selection highlights are
    /// passed to [`crate::svg::build_screen_svg`] as
    /// [`crate::svg::ScreenAids`] fields (see `reraster_if_needed`) and
    /// are never saved.
    ///
    /// `menu` is the Color tool's open dropdown rect (`None` while it is
    /// closed) — the same geometric exclusion `update_color` applies.
    pub fn update_marquee(
        &mut self,
        ui: &mut egui::Ui,
        img_rect: egui::Rect,
        tool: Tool,
        menu: Option<egui::Rect>,
    ) {
        // The marquee is only ever active for the three marquee tools:
        // a switch to Add or Line (mid-drag or any frame while those are
        // active) clears the band — the selection persists (see above).
        if tool != Tool::Select && tool != Tool::Delete && tool != Tool::Color {
            if self.interaction.marquee.is_some() {
                self.interaction.marquee = None;
                self.render.content_dirty = true;
            }
            return;
        }
        let frame = PointerFrame::snapshot(ui);
        // Start: a press on empty image space (the pure rule in
        // `marquee_press_is_empty`) — the Delete/Color line test is the
        // shared `hit_line` (the Select tool does not act on lines, so a
        // press over one is empty space for it).
        if self.interaction.marquee.is_none()
            && frame.primary_pressed
            && let Some(pos) = frame.pos
        {
            let square_hit =
                frontmost_hit(self.doc.view, &self.doc.squares, pos, img_rect).is_some();
            let line_hit = if tool == Tool::Select {
                false
            } else {
                let routed = self.routed_lines();
                self.hit_line(pos, img_rect, &routed).is_some()
            };
            if marquee_press_is_empty(pos, img_rect, menu, square_hit, line_hit) {
                self.interaction.marquee = Some(MarqueeDrag {
                    start: pos,
                    current: pos,
                });
                // The band appears → re-rasterize on the next frame.
                self.render.content_dirty = true;
            }
        }
        // Held / release:
        if let Some(drag) = self.interaction.marquee {
            if frame.primary_released {
                self.interaction.marquee = None;
                if is_marquee_click(drag.start, drag.current) {
                    // A plain click on empty space: clear the selection
                    // (only a non-empty one is a change).
                    if !self.interaction.selection.is_empty() {
                        self.interaction.selection = Selection::default();
                        self.render.content_dirty = true;
                    }
                } else {
                    let selection = self.marquee_selection(drag, img_rect);
                    self.interaction.selection = selection;
                }
                // The band disappears (and the selection may have
                // changed — its highlights ride the same re-raster).
                self.render.content_dirty = true;
            } else if let Some(pos) = frame.pos
                && pos != drag.current
            {
                // The band follows the pointer (even outside the image —
                // the drag is stored in screen coordinates, like the
                // square grab).
                self.interaction.marquee = Some(MarqueeDrag {
                    start: drag.start,
                    current: pos,
                });
                self.render.content_dirty = true;
            }
        }
    }

    /// The selection a released marquee yields: [`select_in_rect`] over
    /// the band's **SVG-units** rect (both screen corners mapped with
    /// `screen_to_svg` at the current view — `select_in_rect`
    /// normalizes the corner order) — the rectangles and lines lying
    /// fully inside it. The line points are resolved exactly like
    /// `hit_line` does (see [`Self::line_svg_points`]).
    fn marquee_selection(&mut self, drag: MarqueeDrag, img_rect: egui::Rect) -> Selection {
        let band = egui::Rect::from_min_max(
            screen_to_svg(self.doc.view, img_rect, drag.start),
            screen_to_svg(self.doc.view, img_rect, drag.current),
        );
        // The routes come from the cache (one routing per document
        // geometry — the same accessor `hit_line` uses).
        let routed = self.routed_lines();
        select_in_rect(band, &self.doc.squares, &self.doc.lines, |id| {
            self.line_svg_points(id, &routed)
        })
    }

    /// The first placed line whose on-screen geometry lies within
    /// `LINE_HIT_PX` of `pos` — or `None`. The on-screen geometry is the
    /// line's **routed polyline** (the `routing` module's deterministic
    /// router — the same geometry the SVG draws), or — for an unroutable
    /// line — the fallback segment between the two rectangle centers;
    /// both are mapped to screen points at the current view and tested
    /// segment by segment (`point_segment_distance`). A line whose
    /// endpoint rectangle is missing is skipped. The Delete- and
    /// Color-tool line hit test: squares are hit-tested first (the
    /// `frontmost_hit` in `update_delete` / `update_color`), so this
    /// only sees clicks in empty image space — over a line, or off it
    /// (a miss acts on nothing).
    fn hit_line(
        &self,
        pos: egui::Pos2,
        img_rect: egui::Rect,
        routed: &[RoutedLine],
    ) -> Option<u32> {
        // The routes come from the `ImageView`'s cache (the caller's
        // `routed_lines` — one routing per document geometry, not one
        // per frame): every line below is then a lookup, not a
        // re-route.
        self.doc
            .lines
            .iter()
            .zip(routed.iter())
            .find_map(|(line, routed)| {
                // The line's points: the routed polyline — or the
                // fallback segment (the two centers) for an unroutable
                // line; a missing endpoint rectangle skips the line.
                let points: Vec<egui::Pos2> = match &routed.path {
                    Some(points) => points.clone(),
                    None => {
                        let (Some(from), Some(to)) = (
                            self.doc.squares.iter().find(|s| s.id == line.from),
                            self.doc.squares.iter().find(|s| s.id == line.to),
                        ) else {
                            return None;
                        };
                        vec![from.center, to.center]
                    }
                };
                let hit = points.windows(2).any(|w| {
                    let a = svg_to_screen(self.doc.view, img_rect, w[0]);
                    let b = svg_to_screen(self.doc.view, img_rect, w[1]);
                    point_segment_distance(pos, a, b) <= LINE_HIT_PX
                });
                hit.then_some(line.id)
            })
    }

    /// The SVG-units points of the placed line `id` — the geometry
    /// [`select_in_rect`] tests for "fully inside" the marquee. Resolved
    /// **exactly like `hit_line`**: the routed polyline from the route
    /// cache (aligned with `self.doc.lines` by position), or — for an
    /// unroutable line — the fallback segment between the two endpoint
    /// centers; a missing endpoint rectangle (or line) yields `None`, so
    /// the line is skipped by the selection.
    fn line_svg_points(&self, id: u32, routed: &[RoutedLine]) -> Option<Vec<egui::Pos2>> {
        let idx = self.doc.lines.iter().position(|l| l.id == id)?;
        let line = &self.doc.lines[idx];
        match &routed.get(idx)?.path {
            Some(points) => Some(points.clone()),
            None => {
                let (Some(from), Some(to)) = (
                    self.doc.squares.iter().find(|s| s.id == line.from),
                    self.doc.squares.iter().find(|s| s.id == line.to),
                ) else {
                    return None;
                };
                Some(vec![from.center, to.center])
            }
        }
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
