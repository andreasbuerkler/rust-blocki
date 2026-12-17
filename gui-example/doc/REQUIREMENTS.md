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
  `DEFAULT_COLOR`). Rectangles are placed **only on the 5-unit
  routing grid** (the min corner snaps), always with the **fixed
  initial size 25×25** (`INITIAL_SIDE`) — no random sizes.
- **Rectangle sizes & grid:** every side length is a **multiple of 5**
  (`GRID_STEP`), the minimum side is 5 (`MIN_SIDE`) — resize snaps to
  the grid. A rectangle stores **two sizes**: the user-selected
  (base) `size` and the router-given `route_size` (the automatic
  extension — see [Routing](#routing) below); the base size is what the metadata
  saves and what a load restores.
- **Select** (default): move/resize.
- **Delete:** click removes the hinted frontmost square, or a placed
  line in empty image space. The delete target is highlighted on hover
  with the one shared hover highlight (a 50%-opaque `#808080` — on a
  square: a rect on top of the **whole** hovered square (never its
  edge(s) — a delete acts on the square as a whole), expanded 5 px, with
  5-px rounded corners; on a line: a stroke hugging the line's shape (its
  routed segments), 5 px past its endpoints) — screen
  aids, never saved.
- **Line:** two clicks → a line between the two rectangles, **routed
  on the 5-unit routing grid** (`router` module) under the hard rules
  in [Routing](#routing). The line gets the **Color** tool's selected
  color (the preview shows the very route the commit will produce);
  cancel by re-click or empty space; add-only — removing a line is
  the Delete tool's job; deleting a rectangle removes its lines;
  several lines between the same pair are allowed (each gets its own
  slot on the shared edges).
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

## Routing

Hard rules for the lines between rectangles — every line is routed on
the **5-unit routing grid** (the `router` module):

- a line is connected between the two **facing edges** of its two
  rectangles: every endpoint keeps the edge its rectangle faces
  along the dominant axis of the center-to-center direction (a tie
  goes to x) — **except when its route would be too complex** (3 or
  more bends, or no valid grid route): an endpoint may then connect
  to one of the two edges **perpendicular** to its facing edge,
  when that improves the whole plan (a swap is kept only when the
  plan score improves — it may never dash or worsen another line);
  a line connected to a different edge **leaves the corridor
  stack** (it cannot keep the pair's spacing along its whole path)
  and routes with the least bends and the shortest path;
- lines follow the grid and **never cross or overlap another
  line** — two lines must not touch the same grid crossing — and
  **never overlap a rectangle, keeping 5 units of distance** from
  it (`CLEARANCE`; the only exemption is the connection stub);
- **as few bends as possible** (an A\* search over the grid,
  least-bend cost with a shortest-path tie-break, deterministic);
- the line's **bends sit on its corridor line**, and the lines
  between the same rectangle pair **keep the same distance apart
  along their whole paths**: the distance between two lines is the
  connection spacing everywhere — between their stubs *and* between
  their bend legs. The corridor lines form a stack at the connection
  spacing, **centered in the gap between the facing edges** (a lone
  line: the gap's snapped middle); which line takes which line of
  the stack is chosen so that every line lands on its corridor line
  (the first line's leg must not block another line's turn). It is a
  strong preference, not an absolute: the bend count dominates, but
  among the least-bend routes the one hugging the corridor line
  wins — a route only bends off it when that line is blocked or
  occupied by an earlier line, and then **as close to it as the
  occupancy allows**: the detour's distance from the corridor line
  is weighed, so a forced detour never settles far from the stack
  (e.g. hugging the far rectangle) while a column beside the stack
  is free;
- a line **leaves a rectangle edge perpendicular** (the stub, one
  grid step), and its bends sit **at least 5 units from the edge**;
- connection points are **equally spaced on an edge**: with several
  lines, the spacing between the lines *and* the spacing between
  the lines and the edge ends are all equal, and every gap a
  multiple of the grid step (one line → the middle; several lines
  share an edge — **which line takes which slot is free and may be
  reordered** to route the lines with the shortest paths: the order
  minimizes dashed lines first, then the total bends, then the total
  length; the search attacks every badly-routed line (move it to
  another slot, move it on both of its edges at once, reorder the lines
  around it when no move helps, and — while it still routes badly —
  reconnect an endpoint to a perpendicular edge), so a baseline order by
  the other endpoint's position is only the starting point);
- when an edge cannot provide the equal spacing (or runs out of
  connection points), the rectangle **auto-resizes in one direction
  only** (that axis, to the smallest multiple of `5·(n+1)` at or
  above its length, growing right/down from the base min corner —
  the user-selected size is kept and the extension reverts when it
  is no longer needed);
- when no valid grid route exists (a blocked or occupied stub, no
  path), the line is drawn **dashed**, connecting the two
  rectangles in the shortest way — it does **not** need to follow
  the grid (the Z-shape's bends sit on the corridor line, like the
  solid route's).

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
  `major.minor.patch` (`FILE_FORMAT_VERSION`, currently `0.3.0`) — the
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
