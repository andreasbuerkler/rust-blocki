# AGENTS.md

Guidance for AI agents working in this workspace.

## What this is

A single Rust GUI example: [gui-example/](gui-example/) — an egui/eframe app
(one file: [gui-example/src/main.rs](gui-example/src/main.rs)) demonstrating a
borderless window with rounded corners, whole-window dragging, a round close
button, a checkbox, a slider, and an SVG image stored in a string variable.

See [gui-example/doc/README.md](gui-example/doc/README.md) for full
documentation.

## Build & run

```sh
cd gui-example
env -u RUSTUP_TOOLCHAIN cargo build
env -u RUSTUP_TOOLCHAIN cargo run
```

**Important:** the environment variable `RUSTUP_TOOLCHAIN` is broken on this
machine and makes plain `cargo` fail. Always unset it (as above) when running
Rust tooling.

## Verified behavior — do NOT regress

The following features were iterated with the user and are **user-confirmed
working**. Changes to them must preserve the exact behavior:

- Borderless window (360×430 px) with client-side rounded corners
  (`Rounding::same(24.0)`) and true transparency (clear color `[0,0,0,0]`).
- Whole-window dragging via `ui.interact(max_rect, Sense::drag())` +
  `ViewportCommand::StartDrag` (works on the user's KDE Plasma / Wayland).
- Round close button, inset ~10 px from the top-right corner; light gray
  default, light blue on hover; the × is **drawn as two centered line
  segments** (never a font glyph).
- SVG rendered from the `SVG_SOURCE` string constant (not a file), shown with
  `RetainedImage::show(ui)`; its area is non-draggable.

## egui/eframe gotchas (learned the hard way)

- egui's Y axis grows **downward**: `center + vec2(-h, -h)` is the top-left.
- The default font has **no ✕ glyph** (renders as a tofu box) — draw × manually.
- `egui::Layout` has **no** `with_margin`; create insets with `add_space`
  and a shifted `allocate_exact_size`/`interact` rect.
- `RetainedImage` does **not** implement `Widget` — use `image.show(ui)`.
- `SVG_SOURCE` must stay a `r##"..."##` raw string; a single `#` delimiter
  breaks the build (the SVG contains `"#4f9cff"`).
- eframe 0.29: no `NativeOptions::clear_color` field (override
  `eframe::App::clear_color` instead); no `Response::active()`; no
  `ViewportCommand::Move { delta }`.
- Use explicit `_f32` suffixes on float literals passed to f32 APIs to avoid
  `float_literal_f32_fallback` warnings.

## Conventions

- Keep the app as a **single file** (`gui-example/src/main.rs`), edition 2024,
  dependencies `eframe = "0.29"` and `egui_extras = { version = "0.29",
  features = ["svg"] }`.
- Prefer `edit_file_tool`-style focused edits over full-file rewrites.
- After code changes, rebuild (`env -u RUSTUP_TOOLCHAIN cargo build`) and ask
  the user to visually verify GUI changes — rendering issues are only visible
  at runtime.
- Update [gui-example/doc/README.md](gui-example/doc/README.md) when behavior
  or the dependency set changes.
