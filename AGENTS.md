# AGENTS.md

One-file egui/eframe app: [gui-example/src/main.rs](gui-example/src/main.rs).
Full docs: [gui-example/doc/README.md](gui-example/doc/README.md).

## Build & run

`RUSTUP_TOOLCHAIN` is broken on this machine — always run cargo as:

```sh
cd gui-example && env -u RUSTUP_TOOLCHAIN cargo build    # or: run, build --release
```

The `[profile.release]` in `Cargo.toml` (lto, strip, panic=abort) is
intentional for binary size — keep it.

## Do NOT regress (user-confirmed)

- Borderless 360×396 window, rounded corners (`Rounding::same(24.0)`), true
  transparency (clear color `[0,0,0,0]`).
- Whole-window drag: `ui.interact(max_rect, Sense::drag())` +
  `ViewportCommand::StartDrag`.
- Round close button inset ~10 px; × drawn as two line segments (never a glyph).
- SVG from the `SVG_SOURCE` string via `RetainedImage::show_size(ui, side)`
  (user-requested: `side = window width − 20`, i.e. 10 px gap to the window
  border; the SVG is re-rasterized at 2× for crispness); its area is
  interactive with a **dynamic viewBox** (user-requested): drag = pan,
  wheel = zoom (cursor-anchored, clamped 20–640 units), double-click = reset.
  Claimed with `Sense::click_and_drag()` *after* the window-drag claim so it
  wins there; the rest of the window must still drag.

## Gotchas (egui 0.29, learned the hard way)

- Y grows downward.
- Default font has no ✕ glyph — draw × manually.
- `Layout` has no `with_margin` — use `add_space` + shifted rects.
- `RetainedImage` is not a `Widget` — use `image.show(ui)` (or
  `image.show_size(ui, size)` for an explicit display size).
- `SVG_SOURCE` must stay `r##"..."##` (contains `"#4f9cff"`).
- No `NativeOptions::clear_color` (override `eframe::App::clear_color`),
  no `Response::active()`, no `ViewportCommand::Move { delta }`.
- `Sense::drag()` does not include click — use `Sense::click_and_drag()` for
  pan + double-click.
- Use `_f32` suffixes on float literals passed to f32 APIs.

## Conventions

- Update [gui-example/doc/README.md](gui-example/doc/README.md) when behavior
  or the dependency set changes.
