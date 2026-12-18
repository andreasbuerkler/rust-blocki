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

- **which edges a line connects are decided by the topology** (the
  connection-graph formulation of *Shortest Non-Crossing Walks in the
  Plane*, Erickson & Nayyeri — the `topology` module), not by a
  facing-edge rule: every endpoint keeps the edge its rectangle's
  **center-to-center segment exits** through (for equal-sized
  rectangles that is the facing edge; for elongated ones the
  genuinely closer edge) — the segment leaving and arriving at a
  rectangle is perpendicular to its edge. The **slot planning** (the
  `slotplan` module) derives the edges from where the clamped
  **temporary lines** cross the boundaries, but the topology's exit
  edges are the invariant: a line whose derived exits disagree with
  them falls back whole to the topology's assignment;
- **the slot planning clamps the slots** (the virtual-line approach —
  [CONCEPT_VIRTUAL_LINE_ROUTING.md](CONCEPT_VIRTUAL_LINE_ROUTING.md)):
  each endpoint gets a slot on the rail through its rectangle's center
  (perpendicular to the center-to-center segment, clipped to the base
  rectangle); a **conflict** is a real segment–segment crossing of the
  slot's temporary line with a foreign one — the sweep moves the slot
  to its nearest conflict-free rail position, and when it has none,
  displaces the crossing-causing line's nearer slot instead (the
  connection that causes the crossing gives way). A slot never leaves
  its **stable window** (the rail parameters where its derivation
  agrees with the topology's edge); a layout the planning cannot
  resolve (a blocked displacement, a stuck sweep) falls back whole to
  the pre-planning behavior (the exit edges + the center-line boundary
  order) — a regression is impossible by construction;
- **which lines can be connected at all is the planarity decision**:
  a line the connection graph's rotation system shows no non-crossing
  walk for is drawn **dashed** (it still connects its two connection
  points, like the grid fallback); the largest routable subset stays
  solid — when the graph is non-planar, only the **involved lines**
  go dashed (the repair dashes the first line whose removal restores
  planarity, or — when no single removal helps — the most-connected
  line; deterministic);
- lines follow the grid and **never cross or overlap another
  line** — two lines must not touch the same grid crossing — and
  **never overlap a rectangle, keeping 5 units of distance** from
  it (`CLEARANCE`; the only exemption is the connection stub);
- **as few bends as possible** (an A\* search over the grid,
  least-bend cost with a shortest-path tie-break, deterministic);
- the line's **bends sit on its corridor line**, and the lines
  crossing the same **track band** **keep the same distance apart
  along their whole paths**: the distance between two lines is the
  connection spacing everywhere — between their stubs *and* between
  their bend legs. A band is **not one gap**: it is the union of all
  the gaps that share a **(rectangle, edge)** endpoint — the lines of
  several gaps can run in the same track columns/rows anchored at that
  edge, and **the number of lines routed between the facing edges is
  what fixes the required spacing between the tracks** (counting per
  gap instead undercounts the band and its stacks collide). The
  corridor lines form a stack of `n` lines at the connection spacing
  `L/(n+1)` of the band's shortest facing edge, **centered in the band
  between its extreme edges** (a lone line: the band's snapped middle;
  a line whose endpoints are **not** on opposing edges has no corridor
  — it routes with the least bends alone). Which line takes which line of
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
- when the A\* pass cannot route a layout solid at all (the greedy
  search's first-come-first-served artifact — the reported
  squares.svg v0.3.4, where no routing order routes all lines; the
  v0.3.5 layout the band spacing fixed directly, no repair needed),
  the **predictive track assignment**
  ([`crate::trackplan`], [PLAN_TRACK_ASSIGNMENT.md](PLAN_TRACK_ASSIGNMENT.md))
  repairs it: the gap lines' bends are **assigned, not searched** —
  pass 1 corridor-aimed (every line takes the free candidate track
  nearest its corridor line), pass 2 outward-nesting (tracks in the
  gap's slot order from the canonical edge — the feasible order for
  dense shared edges), all-or-nothing over a fresh grid, tracks
  shared only where the leg spans are disjoint and no leg touching
  another line's stub mouth. The predicted plan replaces the A\* one
  only where it routes **strictly fewer** lines dashed — a document
  the search routes solid keeps its plan untouched (**a regression is
  impossible by construction**); the assignment is a pure function of
  the geometry (line id only as the collinear tie-break), so the plan
  stays order independent;
- a line **leaves a rectangle edge perpendicular** (the stub, one
  grid step), and its bends sit **at least 5 units from the edge**;
- connection points are **equally spaced on an edge**: with several
  lines, the spacing between the lines *and* the spacing between
  the lines and the edge ends are all equal, and every gap a
  multiple of the grid step (one line → the middle; several lines
  share an edge — **which line takes which slot is the slot
  planning's derived order**: the coordinate along the edge at which
  each endpoint's temporary line crosses it (ties by the line id),
  which by construction reproduces the **boundary order of the center
  lines** — the coordinate along the edge at which each
  center-to-center segment crosses it, the rotation system's cyclic
  order linearized at the edge, so the stubs sit where the center
  lines actually exit and never twist; note this is *not* the raw
  angular order — the bottom edge reverses it; it is also the
  planning's fallback order);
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
  solid route's);
- a route never walls another line's stub in when an equally good
  route exists: the A\* charge sits **above the corridor preference
  and below a bend** — a step onto another line's stub crossing
  (weight 2: it kills that line) or onto the crossing one step
  outboard of it (weight 1: the cell its route leaves and arrives
  through) costs more than hugging the corridor column, so a riser
  never sits on a neighbour's stub mouth to keep its own bends on
  the corridor line (the reported squares.svg v5: all-solid on bend
  counts alone, but the tie-broken routes walled two 3↔1 stubs in);
- the routing plan is **order independent**: which line claims a
  contested grid cell first is decided by the geometry alone — the
  lines of each corridor gap route **together** as one contiguous
  block in the gap's canonical order (a gap's lines are never split
  apart by other gaps' or by route-flexibility considerations — a
  split gap's stub pocket can be walled in by its own neighbour's
  run), within a block the **least-free** line first (the bends of
  its route in the empty grid: the straightest line, whose stub has
  no detour room, claims the block's grid first), then the **slot
  order** of the connection points — and because no single
  within-block direction suits every layout, a **slot-direction
  search**: each gap's block reversed or not, the combination that
  routes the most lines solid wins (ties keep the base order) — never
  by the order the lines were created in. The **slot planning** obeys
  the same rule: its fan groups and sweep process the lines in
  **line-id order** and every choice is a function of the geometry and
  the ids alone (the same document plans the same way under any
  line-id permutation) — and the same document routes the same way
  under any permutation, up to the topology's tie-break between
  perfectly collinear center lines — lines with no geometric
  distinction — which still follows the ids; the dashed *count* never
  does;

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
  `major.minor.patch` (`FILE_FORMAT_VERSION`, currently `0.3.5`) — the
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
