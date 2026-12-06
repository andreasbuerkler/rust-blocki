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
  name and the saved-file format version — `"{name} — {version}"` (the
  version is always fully visible; the name is truncated with an ellipsis
  to fit the remaining width so it never collides with the window
  controls). `"not saved"` before any successful save or load (the last
  successful save or load wins). The full path is the hover tooltip over
  the label.

## Image area

- Below the two button rows: `image_rect` = 10 px sides, 86 px below the
  rows, 8 px above the bottom, 10 px floor per dimension.
- Follows the window’s shape and never overlaps the buttons.

## Rendering

- **SVG-only:** squares and lines are `<rect>`/`<path>` inside the built
  SVG, rasterized into one texture — **no egui widgets or painter shapes**
  for them (stated twice by the user).
- **Rectangle outline:** 30% darker than the rectangle's own fill — per
  channel, 30% of the full 0–255 range; a channel too dark to be
  darkened is lightened by 30% instead (the lighten case is Carbon
  Black `#1f1f1f` → `#6c6c6c`). It follows the stored fill everywhere:
  placed squares, the Add ghost preview and the saved-file metadata (a
  hovered square keeps its own fill — the shared hover highlight is
  drawn on top of it).

## Tool model

- **Add:** cursor-centered placement + ghost preview; the new square
  gets the **Color** tool's selected color (one of the 9
  `COLOR_CHOICES`; the default selection is Platinum,
  `DEFAULT_COLOR`).
- **Select** (default): move/resize.
- **Delete:** click removes the hinted frontmost square, or a placed
  line in empty image space. The delete target is highlighted on hover
  with the one shared hover highlight (a 50%-opaque `#808080` — on a
  square: a rect on top of the **whole** hovered square (never its
  edge(s) — a delete acts on the square as a whole), expanded 5 px, with
  5-px rounded corners; on a line: a stroke hugging the line's shape (its
  segments, straight or bent 90°), 5 px past its endpoints) — screen
  aids, never saved.
- **Line:** two clicks → line between the two rectangles, each end
  meeting its rectangle at 90° (the `from` rectangle keeps the edge facing
  the `to` rectangle along the dominant center axis — a tie goes to x; the
  `to` rectangle gets the edge facing the `from` rectangle along the other
  axis — except for a pair whose spans overlap on at least one axis, where
  both ends keep the facing edges; a lone line on an edge lands in the
  edge's midpoint); the line is rendered axis-aligned (horizontal/vertical
  only) — straight when the midpoints already share a row or column,
  otherwise exactly one 90° bend (the segment at the `from` endpoint runs
  along the dominant axis), or two 90° bends for such a span-overlapping
  pair (the
  corners on the midpoint between the facing edges — or, when several
  lines share the same pair of endpoint rectangles — hence the same two
  facing edges — on evenly-spaced positions between the two edges, so the lines stay as far apart as the slots allow (no overlap,
  no near-miss, uniform spacing)); when several lines
  share one rectangle's edge they are spaced
  evenly along it — `edge length / (n + 1)` apart, ordered by their
  other endpoint's position along the edge, lines on an edge that would
  cross each other taking each other's slots to remove the crossing —
  the new line gets the
  **Color** tool's selected color (the preview shows it); cancel by re-click or empty space; add-only — removing
  a line is the Delete tool's job; deleting a rectangle removes its
  lines; several lines between the same pair are allowed (each gets its
  own slot on the shared edges).
- **Color:** left click on a rectangle — or on a placed line in empty
  image space (within 3 px of the cursor of one of its segments) —
  recolors it to the selected color (chosen on the Color button's 9-swatch dropdown, one row, ordered
  lightest to darkest — the swatches register claims only while the
  dropdown is open); the hinted frontmost rectangle is the target, like
  Delete (the **whole** rectangle — never an edge: a recolor acts on
  the rectangle as a whole), and while no rectangle is under the
  pointer the placed line
  under the cursor gets the same shared hover highlight;
  a press over the open dropdown — or in empty image space that hits
  neither — does nothing.
- Crosshair over the image for Add/Delete/Line/Color.
- Double-click view-reset is **Select-only**.
- `update_square_drag`’s early return must **not** clear the Line tool’s
  pending endpoint / preview (`update_line` owns those — the per-frame
  double-clear bug, regression-tested).
- The line hover hint (`line_hint`) is co-owned by `update_delete` and
  `update_color`: each one’s early return must clear it **only while
  the other owner is also inactive** (both early returns run every
  frame — an unguarded clear would wipe the hint the other owner set on
  the same frame), and `clear_non_select_state` must **not** clear it
  (it also runs every frame while either tool is active — the same
  per-frame double-clear bug, regression-tested).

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

- **Save** writes squares + lines (each with its color) + `<metadata>`
  JSON (reconstruction data), the current view as `viewBox`, transparent
  background.
- Grid, hover cues and previews are screen aids and are **never saved**.
- **Versioning:** the metadata stores the saved-file format version as
  `major.minor.patch` (`FILE_FORMAT_VERSION`, currently `0.2.14`). The
  constant is bumped with every change: the patch component on every
  change that does not warrant a major or minor bump (a major or minor
  bump only for changes that affect the saved file, e.g. its schema).
- **Load** **replaces** the image (ids `1..n`, lines remapped — several
  lines between the same pair kept — view clamped + aspect-refit) and
  only accepts files whose stored **major.minor** matches the current
  one (the patch component is ignored on load — it is a pure change
  counter, not a format boundary) — files from other major.minor
  versions, malformed versions, and files without usable metadata are
  rejected. The saved schema is strict: every metadata field is required,
  and a rectangle's `fill` and a
  line's `color` must parse — violations reject the file.

## Claims

- Per frame only the canvas (Select-tool hover/zoom/double-click,
  `Sense::click_and_drag()`) and the 10 buttons register egui claims
  (plus the Color dropdown's 9 swatches while it is open).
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
