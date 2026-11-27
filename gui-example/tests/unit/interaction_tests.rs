//! Unit tests for the `interaction` module — the code under test is
//! [src/interaction.rs](../../src/interaction.rs).
//!
//! This file is not compiled on its own: it is pulled into the
//! crate as `crate::interaction::tests` by the `#[path]` declaration at
//! the end of `src/interaction.rs`, so `use super::*;` below still
//! reaches the module's private items.
//!
//! These tests pin the `primary_really_held` gate — the Add tool's
//! "is the primary button really held" decision that hides the
//! placement ghost. A real hold must hide the ghost (the commit frame);
//! a *phantom* hold — egui's down state stuck `true` after the WM ate
//! the terminating release of a native move/resize we started — must
//! *not* hide it (the "preview ghost stays dead after a window
//! move/resize" bug), and the phantom must end when the down state
//! recovers or a fresh press lands over the image.

use super::*;

#[test]
fn real_hold_hides_the_ghost() {
    // A plain hold (no lost release) is real → held:
    assert_eq!(primary_really_held(true, false, false), (true, false));
    // The commit frame of an Add click (press over the image, no lost
    // release): held — the ghost stays hidden while the click commits:
    assert_eq!(primary_really_held(true, true, false), (true, false));
    // No hold at all → not held:
    assert_eq!(primary_really_held(false, false, false), (false, false));
}

#[test]
fn a_phantom_hold_does_not_hide_the_ghost() {
    // After the native move/resize we started, the WM has eaten the
    // terminating release: the down state is stuck `true`, but there is
    // no new press (or a press elsewhere — the initiating press itself,
    // a button, empty space). That must *not* count as a hold — the
    // ghost must not stay dead until the next real click — and the
    // phantom flag is kept (it ends only on recovery or an image
    // press):
    assert_eq!(primary_really_held(true, false, true), (false, true));
}

#[test]
fn a_fresh_press_over_the_image_clears_the_phantom_and_holds() {
    // A press over the image cannot have initiated the native op
    // (`window_action_at` never fires over the image) — so the down
    // state is real again: the hold is honored (the click commits) and
    // the phantom flag is cleared:
    assert_eq!(primary_really_held(true, true, true), (true, false));
    // And once cleared, ordinary holds are real again:
    assert_eq!(primary_really_held(true, false, false), (true, false));
}

#[test]
fn a_recovered_down_state_clears_the_phantom() {
    // When the missing release finally lands (the down state recovers),
    // the phantom ends and the flag is cleared:
    assert_eq!(primary_really_held(false, false, true), (false, false));
}
