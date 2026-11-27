//! Pointer-driven interaction with the window and the image: the
//! whole-window move / edge-corner resize triggers, the resize-band and
//! Add/Delete-tool hover cursors, the right-drag pan, and the
//! Select / Add / Delete left-click handling on the squares. All of it
//! is claim-free (raw pointer state / plain position tests), so none of
//! it can leave a stale egui interaction behind.

use eframe::egui;

use crate::App;
use crate::model::{
    anchor_and_dir, frontmost_hit, resize_square, screen_to_svg, DragState, Square, SquareHint,
    Tool,
};
use crate::view::clamp_view;
use crate::window::{cursor_for_dir, resize_dir_at, window_action_at, WindowAction};

impl App {
    /// Whole-window move + edge/corner resize, driven from the
    /// **raw primary-pointer state** (like `update_pan` /
    /// `update_square_drag`) — *not* egui interaction claims. The old
    /// claim-based triggers (`ui.interact(..., Sense::drag())` +
    /// `drag_started()`) left the egui interaction system in a stale
    /// "active" state after the native WM move/resize ended: the
    /// terminating button release is consumed by the window manager
    /// during the pointer grab and never reaches egui, so the active
    /// claim swallowed the very next click on the buttons and the
    /// resize bands (after a window drag/resize the first click had
    /// to be repeated). Raw-pointer triggers register no claim at
    /// all, so nothing is left stale and the next click works — the
    /// same reason the square move/resize (also raw-pointer) was never
    /// affected. One-shot on the press frame while the button is still
    /// held — the same semantics `drag_started()` had. Hit test:
    /// `window_action_at` (unit-tested).
    ///
    /// Starting one of these native operations also sets
    /// `native_grab_release_lost`: the WM eats the terminating button
    /// release during the pointer grab, so egui's `primary_down()` stays
    /// stuck `true` until the next real click — and that phantom hold
    /// must not hide the Add tool's placement ghost (the gate is
    /// `primary_really_held` in `update_add`).
    pub(crate) fn window_move_or_resize(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        panel: egui::Rect,
        img_rect: egui::Rect,
        buttons: &[egui::Rect],
    ) {
        let frame = PointerFrame::snapshot(ui);
        if frame.primary_pressed
            && let Some(pos) = frame.pos
            && let Some(action) = window_action_at(panel, pos, img_rect, buttons)
        {
            // The native operation that is about to start will lose its
            // terminating release to the WM (see above) — flag the hold
            // as a phantom so the Add tool's ghost is not left dead.
            self.interaction.native_grab_release_lost = true;
            match action {
                WindowAction::StartDrag => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                WindowAction::BeginResize(dir) => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
                }
            }
        }
    }

    /// Resize-band hover cursor (a plain position test — no claim, so
    /// it cannot leave a stale interaction): the matching resize
    /// cursor when the pointer is over a band that is not covered by a
    /// button (the buttons win the 16 px corner slivers that touch
    /// Save / Close — the same priority the registration order gave
    /// them before). In full screen the caller skips this — the window
    /// cannot be moved or resized, so the bands are inert and the
    /// cursor is left unchanged at the screen edges.
    pub(crate) fn update_band_cursor(&self, ui: &mut egui::Ui, panel: egui::Rect, buttons: &[egui::Rect]) {
        let frame = PointerFrame::snapshot(ui);
        if let Some(pos) = frame.pos
            && !buttons.iter().any(|b| b.contains(pos))
            && let Some(dir) = resize_dir_at(panel, pos)
        {
            ui.ctx().set_cursor_icon(cursor_for_dir(dir));
        }
    }

    /// Add- / Delete-tool cursor (a plain position test — no claim,
    /// so it cannot leave a stale interaction): a crosshair over the
    /// image, outside the buttons and the resize bands, tells the user
    /// a left click acts on the image — Add places a new square at the
    /// cursor position, Delete removes the square under the cursor.
    /// With `bands_active = false` (full screen — the caller sends no
    /// BeginResize there) the crosshair covers the whole image: the
    /// 16 px corner bands no longer shadow its corner slivers.
    pub(crate) fn update_tool_cursor(
        &self,
        ui: &mut egui::Ui,
        panel: egui::Rect,
        img_rect: egui::Rect,
        buttons: &[egui::Rect],
        bands_active: bool,
    ) {
        let frame = PointerFrame::snapshot(ui);
        if (self.interaction.tool == Tool::Add || self.interaction.tool == Tool::Delete)
            && let Some(pos) = frame.pos
            && img_rect.contains(pos)
            && !buttons.iter().any(|b| b.contains(pos))
            && (!bands_active || resize_dir_at(panel, pos).is_none())
        {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
    }

    /// Pan the whole image with the **right** mouse button.
    ///
    /// egui's core interaction system does not distinguish which button
    /// started a drag (`PointerEvent::Pressed` ignores the button), so the
    /// canvas claim above cannot tell a right-drag from a left one. The pan
    /// is therefore driven directly from the pointer state: it starts when
    /// the secondary button is pressed over the image area and keeps going
    /// while it is held (even if the pointer leaves the image, like egui's
    /// drag capture), stopping when the button is released.
    /// Left-drag is reserved for moving the squares.
    ///
    /// The pan is limited to the placeable region: after each step the view
    /// is clamped to stay inside `[WORLD_MIN, WORLD_MAX]²` (the
    /// `MAX_VIEW`×`MAX_VIEW` square centered on the canvas, see
    /// [`crate::view::clamp_view`]), so the image can never be dragged out of the region
    /// where squares can be placed — at maximum zoom-out the whole region is
    /// visible and panning is a no-op.
    pub(crate) fn update_pan(&mut self, ui: &mut egui::Ui, img_rect: egui::Rect) {
        let frame = PointerFrame::snapshot(ui);
        if frame.secondary_pressed && frame.pos.is_some_and(|p| img_rect.contains(p)) {
            self.interaction.panning = true;
        }
        if frame.secondary_released {
            self.interaction.panning = false;
        }
        if self.interaction.panning {
            // Points per SVG unit at the current zoom; move the viewBox
            // against the pointer.
            let scale = img_rect.width() / self.doc.view.width();
            self.doc.view =
                self.doc.view.translate(egui::vec2(-frame.delta.x / scale, -frame.delta.y / scale));
            // The pan is limited to the placeable region (see `clamp_view`).
            self.doc.view = clamp_view(self.doc.view);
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
    /// pan in [`crate::App::update_pan`] (egui's per-frame interaction claims proved
    /// unreliable here — the drag kept dropping between frames):
    ///
    /// - on left press, a rect-containment + outline-band hit test decides
    ///   which square is grabbed and how (frontmost first — later squares
    ///   paint over earlier ones in the SVG);
    /// - while the button is held, the grab follows the pointer (even if
    ///   the pointer leaves the square or the image, like egui's drag
    ///   capture): a move follows the pointer delta (kept inside the
    ///   visible image — the current view), a resize extends the anchored
    ///   square to the pointer's position (limited by the opposite view
    ///   edge);
    /// - on release the grab is dropped.
    pub(crate) fn update_square_drag(&mut self, ui: &mut egui::Ui, img_rect: egui::Rect) {
        // The Select tool owns the left-drag move/resize: in the Add and
        // Delete tools a left click places or removes a square instead
        // (`update_add` / `update_delete`), so drop any in-flight grab and
        // the hover hint (they would keep a misleading highlight).
        // Clearing `hint` here is the real invariant — `update_add` and
        // `update_delete` never touch it, so without this a stale
        // Select-tool highlight would survive the switch to another tool.
        // Clearing `drag_state` is a safety net for the one case where a
        // tool switch can actually carry a grab over: after a native
        // window move/resize the terminating release is lost (the WM eats
        // it), so a held grab persists until the next real click.
        if self.interaction.tool != Tool::Select {
            self.interaction.drag_state = None;
            if self.interaction.hint.is_some() {
                self.interaction.hint = None;
                self.render.content_dirty = true;
            }
            return;
        }
        let frame = PointerFrame::snapshot(ui);

        // A held grab follows the pointer (even if the pointer leaves the
        // square or the image — like egui's drag capture).
        if let Some(state) = self.interaction.drag_state {
            match state {
                // Move: the grabbed square follows the pointer delta
                // (points per SVG unit at the current zoom). Applied on the
                // release frame too, if that frame still has a delta — the
                // grab is dropped only after this (below).
                DragState::Move { id }
                    if (frame.delta.x != 0.0_f32 || frame.delta.y != 0.0_f32)
                        && let Some(sq) = self.doc.squares.iter_mut().find(|s| s.id == id) =>
                {
                    let scale = img_rect.width() / self.doc.view.width();
                    sq.center += frame.delta / scale;
                    // Keep the square inside the visible image (the current
                    // view); if it is larger than the view on an axis it
                    // stays flush with that view edge. `max`/`min` instead of
                    // `clamp` (which would panic when the rect is bigger than
                    // the view).
                    let view = self.doc.view;
                    let half = egui::vec2(sq.size.x, sq.size.y) / 2.0_f32;
                    sq.center.x = sq.center.x.max(view.min.x + half.x).min(view.max.x - half.x);
                    sq.center.y = sq.center.y.max(view.min.y + half.y).min(view.max.y - half.y);
                    // The SVG content changed → re-rasterize on the next frame.
                    self.render.content_dirty = true;
                }
                // Resize: the shape anchored at the fixed side(s) extends
                // in its grab direction to the pointer's SVG position
                // (`screen_to_svg` at the current view).
                DragState::Resize { id, zone, anchor, dir }
                    if !frame.primary_released && let Some(pos) = frame.pos =>
                {
                    let grab = screen_to_svg(self.doc.view, img_rect, pos);
                    if let Some(sq) = self.doc.squares.iter_mut().find(|s| s.id == id) {
                        resize_square(sq, anchor, dir, zone, grab, self.doc.view);
                    }
                    // The SVG content changed → re-rasterize on the next frame.
                    self.render.content_dirty = true;
                }
                _ => {}
            }
        }

        // Release drops the grab (after the final state above was applied).
        if frame.primary_released {
            self.interaction.drag_state = None;
        }

        // A left press grabs the frontmost square under the pointer — its
        // center (move) or outline band (resize) — the shared hit test
        // (see `frontmost_hit`), which only hits inside the image rect.
        if frame.primary_pressed && let Some(pos) = frame.pos
            && let Some(SquareHint { id, zone }) = frontmost_hit(self.doc.view, &self.doc.squares, pos, img_rect)
            && let Some(sq) = self.doc.squares.iter().find(|s| s.id == id)
        {
            if zone.is_edge() {
                // Per axis, the side opposite the grab point stays
                // fixed; the grabbed edge extends from it.
                let grab = screen_to_svg(self.doc.view, img_rect, pos);
                let (anchor, dir) = anchor_and_dir(sq, grab);
                self.interaction.drag_state = Some(DragState::Resize { id, zone, anchor, dir });
            } else {
                self.interaction.drag_state = Some(DragState::Move { id });
            }
        }

        // Hover highlight (screen aid): the frontmost square under the
        // pointer with its zone — or the square being grabbed, so the
        // highlight stays on it while a drag is held. Only the SVG changes
        // (the hint is passed to `build_screen_svg`); the re-raster happens only
        // when the hint actually changes.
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
    /// uses) and the primary button is not *really* held, `App::preview`
    /// holds the ghost of the square the click would place — centered on
    /// the cursor, side `next_square_side` (the exact size the click will
    /// place — pre-rolled, consumed and re-rolled by `add_square_at`),
    /// and the exact color the click will get (`next_square_color`).
    /// "Really held" is the pure gate `primary_really_held`
    /// (unit-tested in `interaction_tests.rs`): a real hold hides the
    /// ghost (the commit frame), but the *phantom* hold left when the WM
    /// eats the terminating release of a native move/resize we started
    /// does not — `window_move_or_resize` sets
    /// `native_grab_release_lost`, and the gate clears it once the down
    /// state recovers or a fresh press lands over the image (a press
    /// that cannot have initiated the native op), so the ghost is not
    /// dead after a window drag/resize.
    /// [`crate::svg::build_screen_svg`] draws it as a 50%-opacity
    /// (`PREVIEW_OPACITY`) dashed `<rect>` *inside the SVG*, after the
    /// squares (on top): nothing is drawn with egui, and the saved file
    /// (`build_save_svg`) never carries a preview. A preview change sets
    /// `content_dirty` → one re-raster (the hover-hint idiom).
    ///
    /// Driven from the raw primary-pointer state, exactly like the
    /// Select-tool drag in [`crate::App::update_square_drag`] and the right-drag pan
    /// in [`crate::App::update_pan`] — one-shot on the press frame, no egui claim —
    /// so it cannot leave a stale interaction behind.
    pub(crate) fn update_add(&mut self, ui: &mut egui::Ui, img_rect: egui::Rect) {
        if self.interaction.tool != Tool::Add {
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
        if frame.primary_pressed && let Some(pos) = frame.pos && img_rect.contains(pos) {
            // Cursor screen point → SVG units at the current view (the
            // same mapping `update_square_drag` uses for its hit test).
            let center = screen_to_svg(self.doc.view, img_rect, pos);
            self.add_square_at(center);
        }
        // Is the primary button *really* held? A real hold hides the
        // ghost (on the press frame the click commits — the ghost would
        // sit on top of the fresh square). A *phantom* hold must not:
        // after the native move/resize we started, the WM ate the
        // terminating release, so `primary_down()` is stuck `true` until
        // the next real click — treating that as a hold would keep the
        // ghost dead until then. The pure gate `primary_really_held`
        // (unit-tested) applies the `native_grab_release_lost` flag
        // (`window_move_or_resize` set it) and clears it when the down
        // state recovers or a fresh press lands over the image (a press
        // that cannot have initiated the native op —
        // `window_action_at` never fires over the image).
        let pressed_over_image =
            frame.primary_pressed && frame.pos.is_some_and(|p| img_rect.contains(p));
        let (held, release_lost) = primary_really_held(
            frame.primary_down,
            pressed_over_image,
            self.interaction.native_grab_release_lost,
        );
        self.interaction.native_grab_release_lost = release_lost;
        let preview = if held {
            None
        } else {
            frame.pos.filter(|p| img_rect.contains(*p)).map(|p| Square {
                id: 0, // a ghost, not a real square — the id is unused
                center: screen_to_svg(self.doc.view, img_rect, p),
                size: egui::vec2(self.doc.next_square_side, self.doc.next_square_side),
                color: self.next_square_color(),
            })
        };
        if preview != self.interaction.preview {
            self.interaction.preview = preview;
            self.render.content_dirty = true;
        }
    }

    /// Interact with the image with the **left** mouse button while the
    /// **Delete** tool is active: a click on a square removes it (the
    /// frontmost square under the cursor — the one the hover hint
    /// highlights, the same target the Select tool would grab); a click on
    /// empty image space does nothing.
    ///
    /// Driven from the raw primary-pointer state, exactly like the Add tool
    /// in [`crate::App::update_add`] and the right-drag pan in [`crate::App::update_pan`] — one-shot
    /// on the press frame, no egui claim — so it cannot leave a stale
    /// interaction behind. The hover hint is the same SVG screen aid as in
    /// the Select tool (`App::hint`), so the user sees which square a left
    /// click would remove; the hint is cleared after a successful delete.
    pub(crate) fn update_delete(&mut self, ui: &mut egui::Ui, img_rect: egui::Rect) {
        if self.interaction.tool != Tool::Delete {
            return;
        }
        let frame = PointerFrame::snapshot(ui);
        // The square under the pointer (frontmost first) and its zone — the
        // shared hit test (see `frontmost_hit`), which only hits inside the
        // image rect, so a square bigger than the current view cannot be
        // highlighted or removed from over the button row or the margins;
        // only the id matters for a delete.
        let hit = frame
            .pos
            .and_then(|pos| frontmost_hit(self.doc.view, &self.doc.squares, pos, img_rect));
        if hit != self.interaction.hint {
            self.interaction.hint = hit;
            self.render.content_dirty = true;
        }
        if frame.primary_pressed && let Some(SquareHint { id, .. }) = hit {
            self.doc.squares.retain(|s| s.id != id);
            self.interaction.hint = None;
            self.render.content_dirty = true;
        }
    }
}

/// The per-frame slice of the pointer state the interaction layer needs:
/// both buttons' press / release / down flags, the pointer position, and
/// the frame delta. One [`PointerFrame::snapshot`] replaces the seven
/// near-identical `ui.input` tuple extractions the `update_*` methods
/// used to repeat; every field is `Copy`, so the struct is built
/// entirely inside the `ui.input` closure (no borrowed egui state escapes
/// it) and snapshotting is cheap even where a method only uses one or two
/// fields.
#[derive(Clone, Copy)]
struct PointerFrame {
    primary_pressed: bool,
    primary_released: bool,
    primary_down: bool,
    secondary_pressed: bool,
    secondary_released: bool,
    pos: Option<egui::Pos2>,
    delta: egui::Vec2,
}

impl PointerFrame {
    fn snapshot(ui: &egui::Ui) -> Self {
        ui.input(|i| {
            let p = &i.pointer;
            Self {
                primary_pressed: p.primary_pressed(),
                primary_released: p.primary_released(),
                primary_down: p.primary_down(),
                secondary_pressed: p.secondary_pressed(),
                secondary_released: p.secondary_released(),
                pos: p.interact_pos(),
                delta: p.delta(),
            }
        })
    }
}

/// Is the primary button *really* held — i.e. does its hold hide the
/// Add tool's placement ghost (the commit frame and any real hold)?
///
/// A *phantom* hold must not hide it: after a native window move/resize
/// we started, the window manager eats the terminating button release
/// during the pointer grab, so egui's `primary_down()` stays stuck
/// `true` until the user's next real click — and while it is stuck, a
/// plain "is the button held?" test keeps the ghost dead until then
/// (the "preview ghost stays dead after a window move/resize" bug).
///
/// `release_lost` ([`crate::App::native_grab_release_lost`]) is set by
/// [`crate::App::window_move_or_resize`] when it starts such a native
/// op. The phantom ends when the down state recovers (`!down`) or when
/// a fresh primary press lands **over the image** — a press that cannot
/// have initiated the native op (`window_action_at` never fires over
/// the image), so the down state is real again — in which case the hold
/// is honored and the flag cleared. A press elsewhere (the initiating
/// press itself, a button, empty space) is too ambiguous to end the
/// phantom, so the flag is kept — it self-heals on the next recovery or
/// image press. Returns `(really_held, release_lost')`.
///
/// Pure, so the state machine is unit-tested (`interaction_tests.rs`).
pub(crate) fn primary_really_held(
    down: bool,
    pressed_over_image: bool,
    release_lost: bool,
) -> (bool, bool) {
    let release_lost = release_lost && down && !pressed_over_image;
    (down && !release_lost, release_lost)
}

#[cfg(test)]
#[path = "../tests/unit/interaction_tests.rs"]
mod tests;
