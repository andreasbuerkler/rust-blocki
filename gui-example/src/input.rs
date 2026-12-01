//! The shared pointer-input layer: the per-frame pointer snapshot
//! [`PointerFrame`], the Add tool's placement-ghost gate
//! [`primary_really_held`], and the phantom-hold state [`GrabRelease`].
//!
//! Both the window domain (the `window` module — the resize-band cursor
//! and the native move/resize triggers) and the image domain (the
//! `image_view` module — the tool interactions and the right-drag pan)
//! read the per-frame pointer state through `PointerFrame`, and the
//! phantom-hold state lives here — owned by the `Window` class, applied
//! by the Add tool's ghost gate — so the two domains share the input
//! plumbing without a `window` → `image_view` dependency for it.

use eframe::egui;

/// The per-frame slice of the pointer state the interaction layer needs:
/// both buttons' press / release / down flags, the pointer position, and
/// the frame delta. One [`PointerFrame::snapshot`] replaces the seven
/// near-identical `ui.input` tuple extractions the `update_*` methods
/// used to repeat; every field is `Copy`, so the struct is built
/// entirely inside the `ui.input` closure (no borrowed egui state escapes
/// it) and snapshotting is cheap even where a method only uses one or two
/// fields.
#[derive(Clone, Copy)]
pub(crate) struct PointerFrame {
    pub(crate) primary_pressed: bool,
    pub(crate) primary_released: bool,
    pub(crate) primary_down: bool,
    pub(crate) secondary_pressed: bool,
    pub(crate) secondary_released: bool,
    pub(crate) pos: Option<egui::Pos2>,
    pub(crate) delta: egui::Vec2,
}

impl PointerFrame {
    pub(crate) fn snapshot(ui: &egui::Ui) -> Self {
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
/// `release_lost` (the `Window`'s `grab_release` state, see
/// [`GrabRelease`]) is set by [`crate::window::Window::move_or_resize`]
/// when it starts such a native op. The phantom ends when the down state
/// recovers (`!down`) or when a fresh primary press lands **over the
/// image** — a press that cannot have initiated the native op
/// (`window_action_at` never fires over the image), so the down state is
/// real again — in which case the hold is honored and the flag cleared.
/// A press elsewhere (the initiating press itself, a button, empty
/// space) is too ambiguous to end the phantom, so the flag is kept — it
/// self-heals on the next recovery or image press. Returns
/// `(really_held, release_lost')`.
///
/// Pure, so the state machine is unit-tested (`input_tests.rs`).
pub(crate) fn primary_really_held(
    down: bool,
    pressed_over_image: bool,
    release_lost: bool,
) -> (bool, bool) {
    let release_lost = release_lost && down && !pressed_over_image;
    (down && !release_lost, release_lost)
}

/// The phantom-hold state: `lost` is `true` while the terminating
/// release of a native window move/resize we started is still lost — the
/// window manager eats it during the pointer grab, so egui's
/// `primary_down()` stays stuck `true` until the user's next real click.
///
/// Owned by the `Window` class (set by `Window::move_or_resize`) and
/// applied by the Add tool's placement-ghost gate (`ghost_gate`, which
/// runs the pure state machine `primary_really_held` over this state) —
/// one owner, one state, no raw flag threaded through call arguments.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct GrabRelease {
    /// `true` while the terminating release of the last native window
    /// move/resize we started is still lost (the phantom hold in
    /// effect).
    lost: bool,
}

impl GrabRelease {
    /// A native window move/resize we started loses its terminating
    /// release to the window manager — mark it so the Add tool's
    /// placement ghost is not left dead (see `primary_really_held`).
    pub(crate) fn mark_lost(&mut self) {
        self.lost = true;
    }

    /// The Add tool's placement-ghost gate applied to this state:
    /// whether the primary button is *really* held (a real hold hides
    /// the ghost; the phantom hold must not), updating this state — the
    /// phantom ends when the down state recovers or a fresh press lands
    /// over the image (see `primary_really_held`).
    pub(crate) fn ghost_gate(&mut self, down: bool, pressed_over_image: bool) -> bool {
        let (held, lost) = primary_really_held(down, pressed_over_image, self.lost);
        self.lost = lost;
        held
    }
}

#[cfg(test)]
#[path = "../test/input_tests.rs"]
mod tests;
