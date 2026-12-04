# Requirements

All the requirements and user-confirmed invariants this app **must
satisfy**. These are not implementation suggestions — do not change their
behavior without asking. The *descriptive* details (how each of these
works, the geometry, the mechanisms, and the test list) are in
[FEATURES.md](FEATURES.md); how to work on the code is in
[DEVELOPERS.md](DEVELOPERS.md).

## Window

- Borderless and resizable: **508×464 initial size**, **480×160 minimum**.
- Client-side rounded corners and true transparency.
- Edge/corner resize bands and whole-window drag are **claim-free** (raw
  pointer state, no egui claims) and **inert in full screen** (no resize
  cursor at screen edges, no `BeginResize`/`StartDrag`).
- Priority: buttons > bands > image > window move.

## Top button rows

- Two rows at the top of the window (`button_rows`):
  - **row 1** (y 10–38): only Minimize / Fullscreen / Close, right-aligned
    in the top-right corner, fixed 7 px gaps;
  - **row 2** (y 48–76): Save / Load / Add / Line / Color / Select / Delete,
    left-aligned from the left margin, width-adaptive gaps — **all the
    same 28×28 icon size**.
- The icons are drawn as shapes, never glyphs.
- The active tool renders in a solid “selected” state.
- **Row-1 center file-name label:** shows the loaded or last-saved file's
  name; `"not saved"` before any successful save or load (the last
  successful save or load wins). The full path is the hover tooltip over
  the label; a name too wide for the row is truncated with an ellipsis so
  it never collides with the window controls.

## Image area

- Below the two button rows: `image_rect` = 10 px sides, 86 px below the
  rows, 8 px above the bottom, 10 px floor per dimension.
- Follows the window’s shape and never overlaps the buttons.

## Rendering

- **SVG-only:** squares and lines are `<rect>`/`<line>` inside the built
  SVG, rasterized into one texture — **no egui widgets or painter shapes**
  for them (stated twice by the user).
- **Rectangle outline:** 30% darker than the rectangle's own fill — per
  channel, 30% of the full 0–255 range; a channel too dark to be
  darkened is lightened by 30% instead (no current palette color
  reaches this — only fills from older saved files). It follows the
  stored fill everywhere: placed squares, the Add ghost preview, the
  center-hover rect and the saved-file metadata.

## Tool model

- **Add:** cursor-centered placement + ghost preview; the new square
  gets the **Color** tool's selected color (one of the 8
  `COLOR_CHOICES`; the default selection is Platinum,
  `DEFAULT_COLOR`).
- **Select** (default): move/resize.
- **Delete:** click removes the hinted frontmost square, or a placed
  line in empty image space. The delete target is highlighted on hover
  — the square with the usual edge hover, or (while no square is under
  the pointer) the placed line with the same darker, thicker stroke —
  screen aids, never saved.
- **Line:** two clicks → line between the two rectangles, from the
  midpoint of each rectangle's facing edge (the pair of edges facing
  each other — dominant center axis; a tie goes horizontal); when
  several lines share one rectangle's edge they are spaced evenly along
  it — `edge length / (n + 1)` apart, ordered by their other
  endpoint's position along the edge — preview before commit; cancel by re-click or empty space; add-only — removing
  a line is the Delete tool's job; deleting a rectangle removes its
  lines; several lines between the same pair are allowed (each gets its
  own slot on the shared edges).
- **Color:** left click on a rectangle recolors it to the selected color
  (chosen on the Color button's 8-swatch dropdown (6 + 2) — the swatches
  register claims only while the dropdown is open); the hinted frontmost
  rectangle is the target, like Delete; a click in empty image space
  does nothing.
- Crosshair over the image for Add/Delete/Line/Color.
- Double-click view-reset is **Select-only**.
- `update_square_drag`’s early return must **not** clear the Line tool’s
  pending endpoint / preview (`update_line` owns those — the per-frame
  double-clear bug, regression-tested).
- `update_delete`’s early return must clear the Delete tool’s line hover
  hint (`line_hint`), and `clear_non_select_state` must **not** clear it
  (it also runs every frame while Delete is active — the same per-frame
  double-clear bug, regression-tested).

## View limits

- Move/resize are limited to the **visible view**.
- Pan and zoom stay inside the placeable region `[-240, 400]²`
  (`clamp_view`).
- View size 20–640 on both dimensions (`view_width_limits`).
- The texture is never upscaled (re-raster past the 2× headroom).

## Aspect invariant

- The view always keeps the image area’s aspect — uniform scale, squares
  stay square; window resizes preserve the zoom level.

## Save/Load

- **Save** writes squares + lines + `<metadata>` JSON (reconstruction
  data), the current view as `viewBox`, transparent background.
- Grid, hover cues and previews are screen aids and are **never saved**.
- **Load** **replaces** the image (ids `1..n`, lines remapped — several
  lines between the same pair kept — view clamped + aspect-refit) and
  rejects files without usable metadata.

## Claims

- Per frame only the canvas (Select-tool hover/zoom/double-click,
  `Sense::click_and_drag()`) and the 10 buttons register egui claims
  (plus the Color dropdown's 8 swatches while it is open).
- Hover, tooltips and zoom gate on geometric pointer tests
  (`contains_pointer()` / `interact_pos()`), never `hovered()` (they must
  survive a native window move/resize).
- Button tooltips are the `Tooltips` collector (geometric gate, drawn in
  a final pass) — no egui claims, no `on_hover_text`.

## Build

- The `[profile.release]` in [gui-example/Cargo.toml](../Cargo.toml)
  (lto, strip, `panic=abort`) is intentional for binary size — keep it
  (details in [DEVELOPERS.md → Build &
  run](DEVELOPERS.md#build--run)).
