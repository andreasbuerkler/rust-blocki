//! Unit tests for the `app` shell — the code under test is
//! [src/app.rs](../src/app.rs).
//!
//! This file is not compiled on its own: it is pulled into the crate as
//! `crate::app::tests` by the `#[path]` declaration at the end of
//! `src/app.rs`, so `use super::*;` below still reaches the module's
//! private items.
//!
//! The tests pin the clipboard key detection ([`crate::app::clipboard_keys`])
//! — the pure per-frame `(copy, paste, escape)` extraction the `App::update`
//! dispatch runs — across the egui-winit clipboard-shortcut gotcha: the
//! Ctrl+C / Ctrl+V key *presses* are converted into the platform events
//! `Event::Copy` / `Event::Paste` and the raw presses are swallowed (only
//! the key *releases* arrive as raw `Event::Key`), and an empty *system*
//! clipboard suppresses `Event::Paste` entirely. Each detection layer is
//! pinned separately: the platform events, the raw presses (the
//! non-intercepted / modifier-lag path), the raw releases with the command
//! modifier (the empty-system-clipboard hole), and the no-modifier and
//! empty-input negatives.
//!
//! Like the Color/Delete-tool tests in `tools_tests.rs`, these drive a
//! headless `egui::Context` (`Context::default()` + `ctx.run`) — the
//! repo's documented exception to the no-`Context` convention — because
//! the detection is a pure function of the frame's `InputState`, which
//! only a real `ctx.run` populates from `RawInput`.

use super::*;

/// The `(copy, paste, escape)` tuple [`clipboard_keys`] extracts from one
/// frame built from `events` with the frame-level `command` modifier
/// state (`RawInput::modifiers` — the state egui-winit maintains from
/// `ModifiersChanged` and `InputState` mirrors).
fn keys_for(events: Vec<egui::Event>, command: bool) -> (bool, bool, bool) {
    let ctx = egui::Context::default();
    let input = egui::RawInput {
        events,
        modifiers: egui::Modifiers {
            command,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut out = (false, false, false);
    let _ = ctx.run(input, |ctx| {
        out = ctx.input(clipboard_keys);
    });
    out
}

/// A raw key event (the shape egui-winit pushes for the keys it does not
/// intercept — and for the clipboard shortcuts' *releases*).
fn key(k: egui::Key, pressed: bool) -> egui::Event {
    egui::Event::Key {
        key: k,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: egui::Modifiers::default(),
    }
}

/// An idle frame detects nothing.
#[test]
fn an_empty_frame_detects_no_key() {
    assert_eq!(keys_for(vec![], false), (false, false, false));
    assert_eq!(keys_for(vec![], true), (false, false, false));
}

/// The `Event::Copy` platform event — egui-winit's unconditional
/// conversion of the Ctrl+C key press — is the copy key, regardless of
/// the frame's modifier state (the press already carried it).
#[test]
fn the_copy_platform_event_is_the_copy_key() {
    assert_eq!(
        keys_for(vec![egui::Event::Copy], false),
        (true, false, false)
    );
    assert_eq!(
        keys_for(vec![egui::Event::Copy], true),
        (true, false, false)
    );
}

/// The `Event::Paste` platform event — egui-winit's conversion of the
/// Ctrl+V key press (only pushed while the *system* clipboard holds
/// text) — is the paste key.
#[test]
fn the_paste_platform_event_is_the_paste_key() {
    assert_eq!(
        keys_for(vec![egui::Event::Paste("text".to_owned())], false),
        (false, true, false)
    );
}

/// The raw Ctrl+C *press* — the path egui-winit leaves open when it does
/// not intercept (the modifier-lag case, other platforms) — is the copy
/// key, but only with the command modifier held; a plain C is not.
#[test]
fn the_raw_ctrl_c_press_is_the_copy_key_only_with_the_command_modifier() {
    assert_eq!(keys_for(vec![key(egui::Key::C, true)], true), (true, false, false));
    assert_eq!(keys_for(vec![key(egui::Key::C, true)], false), (false, false, false));
}

/// The raw Ctrl+V *press* (the non-intercepted path) is the paste key —
/// with the command modifier only.
#[test]
fn the_raw_ctrl_v_press_is_the_paste_key_only_with_the_command_modifier() {
    assert_eq!(keys_for(vec![key(egui::Key::V, true)], true), (false, true, false));
    assert_eq!(keys_for(vec![key(egui::Key::V, true)], false), (false, false, false));
}

/// The raw Ctrl+V *release* with the command modifier held — the one
/// signal that survives the egui-winit interception even when the
/// *system* clipboard is empty and no `Event::Paste` is pushed — is the
/// paste key; a plain V release (no modifier) is not.
#[test]
fn the_raw_ctrl_v_release_is_the_paste_key_only_with_the_command_modifier() {
    assert_eq!(keys_for(vec![key(egui::Key::V, false)], true), (false, true, false));
    assert_eq!(keys_for(vec![key(egui::Key::V, false)], false), (false, false, false));
    // A plain V press (no modifier) is not a paste either.
    assert_eq!(keys_for(vec![key(egui::Key::V, true)], false), (false, false, false));
}

/// A raw Ctrl+C release alone does not copy (the copy fires on the press
/// — the `Event::Copy` or the raw press); the release disjunct is
/// paste-only, so a stray Ctrl+C release detects nothing on its own.
#[test]
fn a_ctrl_c_release_alone_does_not_copy() {
    assert_eq!(keys_for(vec![key(egui::Key::C, false)], true), (false, false, false));
}

/// Escape is the raw key press — never intercepted by egui-winit.
#[test]
fn escape_is_the_raw_key_press() {
    assert_eq!(
        keys_for(vec![key(egui::Key::Escape, true)], false),
        (false, false, true)
    );
    // A release is not a press.
    assert_eq!(
        keys_for(vec![key(egui::Key::Escape, false)], false),
        (false, false, false)
    );
}

/// The real Ctrl+V tap shape: the press swallowed into `Event::Paste`
/// (one frame) and the release as a raw `Event::Key` (the next frame) —
/// each frame on its own detects the paste (the dispatch is idempotent,
/// so the two detections merely re-arm paste mode).
#[test]
fn the_ctrl_v_tap_detects_on_both_its_frames() {
    let press_frame = keys_for(vec![egui::Event::Paste("x".to_owned())], true);
    let release_frame = keys_for(vec![key(egui::Key::V, false)], true);
    assert_eq!(press_frame, (false, true, false));
    assert_eq!(release_frame, (false, true, false));
}