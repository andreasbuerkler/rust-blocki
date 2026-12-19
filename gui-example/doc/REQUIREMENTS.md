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

- **SVG-only:** squares and lines are `<rect>`/`<line>` inside the built
  SVG, rasterized into one texture — **no egui widgets or painter shapes**
  for them (stated twice by the user).
- **Draw order:** the squares sit in the **background**; the placed lines
  are drawn **on top of them** — the routed segments inside the
  rectangles (the anchors included) stay visible (user-confirmed).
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
  with the hover highlight — screen
  aids, never saved: for the **whole** hovered square (never its
  edge(s) — a delete acts on the square as a whole) a 50%-opaque
  `#808080` rect on top of it, expanded 5 px, with 5-px rounded
  corners; for the hovered line the **same** highlight as the square's
  edge bars — a 50%-opaque `#808080` round-capped stroke straddling
  the line, 10 px wide (5-px cap radius), extended 5 px beyond each
  end (user-confirmed — it replaces the old opaque 0.2-unit stroke).
- **Line:** two clicks → line between the two rectangles, routed by the
  perpendicular-chord scheme (replacing the old facing-edge / even-spacing
  rules):
  - a virtual **center line** connects the two rectangle centers;
  - at each center a virtual **perpendicular chord** runs perpendicular to
    the center line, cropped at the rectangle's edge — both chords live
    inside the rectangles and are **never rendered**;
  - the drawn line runs **parallel to the center line**, starting and
    ending on the two chords (the endpoints stay inside the rectangles;
    an anchor may take a position on the opposite side of its rectangle's
    center — across the center line);
  - no two drawn lines **cross outside** the rectangles (inside the
    rectangle areas a crossing is fine);
  - lines **never overlap**, and no line sits **on the center line**
    between two rectangles — the offsets live on a lattice
    `t = k · LINE_OFFSET_STEP`, `k ≠ 0`, chosen to **minimize crossings**;
  - a **passing line** — a placed line that crosses a rectangle's chord
    at parameter `s` with *neither endpoint inside that rectangle* (a
    line anchored on the chord crosses the other chords right near its
    own anchor — an artifact of the local anchor geometry, not passing
    traffic; user-confirmed refinement) — crossing a chord at `s`
    forbids anchors on that chord between the crossing and the
    rectangle's edge: a conflict is *same sign and `|t| > |s|`*;
  - a line with no feasible offset (or coinciding centers — no center
    line) is **unroutable**: it is still created and saved, but drawn
    **dashed** as the center-to-center fallback segment.

  The new line gets the **Color** tool's selected color (the preview shows
  it); cancel by re-click or empty space; add-only — removing
  a line is the Delete tool's job; deleting a rectangle removes its
  lines; several lines between the same pair are allowed (each takes its
  own lattice slot on the chords).
- **Color:** left click on a rectangle — or on a placed line in empty
  image space (within 3 px of the cursor) — recolors it to the selected
  color (chosen on the Color button's 9-swatch dropdown, one row, ordered
  lightest to darkest — the swatches register claims only while the
  dropdown is open); the hinted frontmost rectangle is the target, like
  Delete (the **whole** rectangle — never an edge: a recolor acts on
  the rectangle as a whole), and while no rectangle is under the
  pointer the placed line
  under the cursor gets the line hover highlight — the same
  50%-opaque `#808080` round-capped bar as the square's edge bars,
  straddling the line;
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
  `major.minor.patch` (`FILE_FORMAT_VERSION`, currently `0.2.8`) — the
  constant is bumped with every change: the patch component on every
  change that does not warrant a major or minor bump (a major or minor
  bump only when warranted).
- **Load** **replaces** the image (ids `1..n`, lines remapped — several
  lines between the same pair kept — view clamped + aspect-refit) and
  only accepts files whose stored version matches the current one
  exactly — files from other versions, malformed versions, and files
  without usable metadata are rejected. The saved schema is strict:
  every metadata field is required, and a rectangle's `fill` and a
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
