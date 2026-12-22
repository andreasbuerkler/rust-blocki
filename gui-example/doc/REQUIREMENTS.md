# Requirements

All the requirements and user-confirmed invariants this app **must
satisfy**. These are not implementation suggestions — do not change their
behavior without asking. The *descriptive* details (how each of these
works, the geometry, the mechanisms, and the test list) are in
[FEATURES.md](FEATURES.md); how to work on the code is in
[DEVELOPERS.md](DEVELOPERS.md).

Every requirement carries a stable id so it can be referenced: the
sections use short prefixes (`W` window, `B` top button rows, `I` image
area, `R` rendering, `T` tool model, `V` view limits, `A` aspect, `S`
save/load, `C` claims, `Bu` build), and the routing rules in their own
section are the user-confirmed **rule 1–15**, referenced as "rule N"
throughout the code and docs.

## Window

- **W1** — Borderless and resizable: **508×464 initial size**,
  **480×160 minimum**.
- **W2** — Client-side rounded corners and true transparency.
- **W3** — Edge/corner resize bands and whole-window drag are
  **claim-free** (raw pointer state, no egui claims) and **inert in full
  screen** (no resize cursor at screen edges, no `BeginResize`/`StartDrag`).
- **W4** — Priority: buttons > bands > image > window move.

## Top button rows

- **B1** — Two rows at the top of the window (`button_rows`):
  - **row 1** (y 10–38): only Minimize / Fullscreen / Close, right-aligned
    in the top-right corner, fixed 7 px gaps;
  - **row 2** (y 48–76): Save / Load / Add / Line / Color / Select / Delete,
    left-aligned from the left margin, width-adaptive gaps — **all the
    same 28×28 icon size**.
- **B2** — The icons are drawn as shapes, never glyphs.
- **B3** — The active tool renders in a solid “selected” state.
- **B4** — **Row-1 center file-name label:** shows the loaded or last-saved
  file's name and the saved-file format version — `"{name} — {version}"`
  (the version is always fully visible; the name is truncated with an
  ellipsis to fit the remaining width so it never collides with the window
  controls). `"not saved"` before any successful save or load (the last
  successful save or load wins). The full path is the hover tooltip over
  the label.

## Image area

- **I1** — Below the two button rows: `image_rect` = 10 px sides, 86 px
  below the rows, 8 px above the bottom, 10 px floor per dimension.
- **I2** — Follows the window’s shape and never overlaps the buttons.

## Rendering

- **R1** — **SVG-only:** squares and lines are `<rect>`/`<polyline>` (or
  the dashed `<line>` fallback for an unroutable line) inside the built
  SVG, rasterized into one texture — **no egui widgets or painter shapes**
  for them (stated twice by the user).
- **R2** — **Rectangle outline:** 30% darker than the rectangle's own
  fill — per channel, 30% of the full 0–255 range; a channel too dark to
  be darkened is lightened by 30% instead (the lighten case is Carbon
  Black `#1f1f1f` → `#6c6c6c`). It follows the stored fill everywhere:
  placed squares, the Add ghost preview and the saved-file metadata (a
  hovered square keeps its own fill — the shared hover highlight is drawn
  on top of it).

## Tool model

- **T1** — **Add:** cursor-centered placement + ghost preview; the new
  square gets the **Color** tool's selected color (one of the 9
  `COLOR_CHOICES`; the default selection is Platinum, `DEFAULT_COLOR`).
- **T2** — **Select** (default): move/resize.
- **T3** — **Delete:** click removes the hinted frontmost square, or a
  placed line in empty image space. The delete target is highlighted on
  hover with the one shared hover highlight (a 50%-opaque `#808080` cue
  on top of the item — around the **whole** hovered square as a rect
  expanded 5 px with 5-px rounded corners (never its edge(s) — a delete
  acts on the square as a whole); for the hovered line, a transparent
  round-capped polyline following the line's routed points, widened the
  same 5 px on each side) — screen aids, never saved.
- **T4** — **Line:** two clicks → a line between the two rectangles,
  routed by the deterministic orthogonal router (`routing`) so that every
  route satisfies the [routing rules](#routing-rules) (rule 1–15). The
  new line gets the **Color** tool's selected color (the preview shows the
  candidate's actual route); cancel by re-click or empty space; add-only —
  removing a line is the Delete tool's job; deleting a rectangle removes
  its lines; several lines between the same pair are allowed. The route
  is always derived from the geometry at render time — never stored.
- **T5** — **Color:** left click on a rectangle — or on a placed line in
  empty image space (within 3 px of the cursor) — recolors it to the
  selected color (chosen on the Color button's 9-swatch dropdown, one
  row, ordered lightest to darkest — the swatches register claims only
  while the dropdown is open); the hinted frontmost rectangle is the
  target, like Delete (the **whole** rectangle — never an edge: a recolor
  acts on the rectangle as a whole), and while no rectangle is under the
  pointer the placed line under the cursor gets the same shared hover
  highlight; a press over the open dropdown — or in empty image space
  that hits neither — does nothing.
- **T6** — Crosshair over the image for Add/Delete/Line/Color.
- **T7** — Double-click view-reset is **Select-only**.
- **T8** — `update_square_drag`’s early return must **not** clear the
  Line tool’s pending endpoint / preview (`update_line` owns those — the
  per-frame double-clear bug, regression-tested).
- **T9** — The line hover hint (`line_hint`) is co-owned by `update_delete`
  and `update_color`: each one’s early return must clear it **only while
  the other owner is also inactive** (both early returns run every frame —
  an unguarded clear would wipe the hint the other owner set on the same
  frame), and `clear_non_select_state` must **not** clear it (it also runs
  every frame while either tool is active — the same per-frame double-clear
  bug, regression-tested).

## Routing rules

The routing invariants every line must satisfy — the user-confirmed
rules, referenced as **rule N**. “Units” are SVG units (the canvas
grid unit). Every rule is hard except **rule 3**: a route may violate
rule 3 only when fulfilling it would make the path longer (rule 7).

- **Rule 1** — Lines must exit a rectangle perpendicular to the
  rectangle edge.
- **Rule 2** — Lines must only move horizontally and vertically, with
  90° bends.
- **Rule 3** — Minimum distance between bends is 5 units. *Soft:* per
  rule 7 a route is never lengthened to fulfill it — the constraint
  only breaks ties between otherwise equal routes.
- **Rule 4** — Lines must not cross each other and must keep a minimum
  distance of 1 unit between other lines.
- **Rule 5** — Lines must not overlap other lines.
- **Rule 6** — Lines must not cross rectangle edges and must keep a
  minimum distance of 5 units to rectangle edges. The one exception is
  the connecting stub: the line must touch its own rectangle's edge
  (rule 1), so the stub leaving a port is exempt from that rectangle's
  clearance.
- **Rule 7** — Lines must be routed with the shortest possible path
  that does not violate any other rule than rule 3. In other words:
  rule 3 is only valid if the path does not get longer to fulfill it —
  the shortest path is the top priority; a path is never lengthened
  (nor made more bent, rule 13) to fulfill rule 3.
- **Rule 8** — If a line has bends, the bends should be centered
  relative to the line length (the halfway point of the total path
  length lands on a bend or a segment's midpoint). Centering **shapes**
  the chosen shortest route (the bend slides) and never grows it; when
  the route cannot be centered — a two-segment L-path whose corner the
  ports fix, or every slide blocked — the shortest route stands
  uncentered, and among the fewest-bend shortest routes the first
  centerable one wins.
- **Rule 9** — If multiple lines are routed parallel in bundles, the
  spacing between all lines shall be equal.
- **Rule 10** — Routing must be independent of the order in which the
  lines are routed: the routes are a pure function of the geometry, so
  no ordering of the lines can influence the result. (The router's
  routing order is derived from the geometry itself — it is part of the
  definition, not an input.) Clarified (user-confirmed): a pure
  function of the geometry means the line **ids**, the line
  **directions** (which end is `from`), the routing order, and the
  **colors** never influence the routing — every diagram with the same
  placement and connections looks the same. The router canonicalizes
  each line's direction (the canonical `from` is the endpoint rect that
  comes first in the canonical rect order); the output keeps the
  canonical orientation — the drawn segments are the same route
  whichever end the input named `from`. Tie-breaks are geometry-first;
  ids are the last resort among true twins (lines with the same
  endpoint rects), and colors are never read. Clarified
  (user-confirmed): the scene splits into its **line-connected
  components**, and each component's routes are a pure function of its
  own geometry plus whatever physically binds it (the clearance zones
  and routes that intersect its corridor) — **far-apart, unconnected
  rectangles and lines can never influence another component's routes**.
- **Rule 11** — If a line can't be routed without crossing another line
  or rectangle edge, the line is considered as unroutable. This line
  shall be drawn as dashed line connected to the center of the
  rectangles. An unroutable line is **not** an obstacle for other lines.
  Clarified (user-confirmed): before a line counts as unroutable, the
  router retries the pass with the dashed lines routed **first** — a
  line whose combos are all sealed by the lines routed before it is a
  routing-order artifact, not geometry — cascading over the retry's own
  dashed lines (bounded, deterministic; the promoted lines are the
  geometry's own, rule 10). The result with the fewest dashed lines
  stands.
- **Rule 12** — All lines connected to the same rectangles edge must be
  evenly spaced on the edge between the corners. Canonically the
  connected ports sit on the `(rank + 1) / (n + 1)` fractions of the
  edge (equal gaps and equal end margins — a lone line at the edge's
  midpoint); the router re-spaces every edge whose connected ports are
  off the canonical spread and re-routes until the spacing is stable.
- **Rule 13** — Lines must use the least amount of bends possible.
  Among the equal-length shortest routes the fewest bends wins (a
  3-bend detour where a 1-bend route ties on length is always reduced).
- **Rule 14** — No bends are allowed within 5 units distance from a
  rectangle edge. Every bend — including the first bend at a stub tip —
  keeps at least 5 units to every rectangle edge.
- **Rule 15** — If two lines are routed parallel and bend in the same
  direction, the distance between them **after** the bend shall equal
  the distance **before** it (the distance between the incoming runs'
  supporting lines). Staggered same-direction steps are allowed — the
  bends may sit at different positions along the runs — but the steps
  shall have the equal depth, so the after-runs stay at the same
  distance; a bend that never resumes (a corner turn) pins its turn
  column exactly one spacing away from the parallel counterpart's.
  Scope (user-confirmed): the rule applies within a **bundle** — any
  two lines sharing a `(rectangle, edge)` stub, exit or arrive (their
  sets of endpoint edges intersect). Line segments exiting the same
  rectangle edge are routed parallel with the same distance as long as
  they can be routed as a bundle; if one line of the bundle bends in a
  different direction, the remaining lines keep the parallel routing
  with the same distance.
  Clarified (user-confirmed) — the **squeeze** clause: lines exiting or
  arriving at stubs on rectangle edges always form a bundle and shall
  be routed parallel with equal distance, independent of the routing
  direction. A line clearly violates the rule when it is routed
  parallel from its stub, bends twice, and is routed parallel again
  **strictly closer** to a bundle partner than the bundle's distance —
  the port spacing of the two lines on their shared `(rectangle, edge)`.
  A step that resumes at the bundle distance (the equal-depth staggered
  steps) or farther away stays legal; the verdict is read off the
  finished shape (runs, spans, port offsets), never off the walk
  direction.
  Exempt: runs that do not overlap, opposite turn directions,
  after-runs that are not parallel to each other (one line stepped,
  the other cornered), and pairs closer than the line clearance
  (including collinear pairs). Hard constraint: a bend's after-run is
  read when the bend **closes** — a later bend resuming its run
  direction, or the path's end.

## View limits

- **V1** — Move/resize are limited to the **visible view**.
- **V2** — Pan and zoom stay inside the placeable region `[-240, 400]²`
  (`clamp_view`).
- **V3** — View size 20–640 on both dimensions (`view_width_limits`).
- **V4** — The texture is never upscaled (re-raster past the 2× headroom).

## Aspect invariant

- **A1** — The view always keeps the image area’s aspect — uniform
  scale, squares stay square; window resizes preserve the zoom level.

## Save/Load

- **S1** — **Save** writes squares + lines (each with its color) +
  `<metadata>` JSON (reconstruction data), the current view as `viewBox`,
  transparent background.
- **S2** — Grid, hover cues and previews are screen aids and are
  **never saved**.
- **S3** — **Versioning:** the metadata stores the saved-file format
  version as `major.minor.patch` (`FILE_FORMAT_VERSION` — the crate
  `version` in Cargo.toml, the single source of truth) — the version is
  bumped with **every change**: the patch
  component on every change, the minor component when something in the
  saved file changes, the major component only on user request.
- **S4** — **Load** **replaces** the image (ids `1..n`, lines remapped —
  several lines between the same pair kept — view clamped +
  aspect-refit) and only accepts files whose stored **major.minor**
  matches the current one — the patch is ignored, so files from another
  patch of the same major.minor still load — while files from another
  major or minor version, malformed versions, and files without usable
  metadata are rejected. The saved schema is strict: every metadata
  field is required, and a rectangle's `fill` and a line's `color` must
  parse — violations reject the file.

## Claims

- **C1** — Per frame only the canvas (Select-tool hover/zoom/double-click,
  `Sense::click_and_drag()`) and the 10 buttons register egui claims
  (plus the Color dropdown's 9 swatches while it is open).
- **C2** — Hover, tooltips and zoom gate on geometric pointer tests
  (`contains_pointer()` / `interact_pos()`), never `hovered()` (they must
  survive a native window move/resize).
- **C3** — Button tooltips are the `Tooltips` collector (geometric gate,
  drawn in a final pass) — no egui claims, no `on_hover_text`.

## Build

- **Bu1** — The `[profile.release]` in [gui-example/Cargo.toml](../Cargo.toml)
  (lto, strip, `panic=abort`) is intentional for binary size — keep it
  (details in [DEVELOPERS.md → Build &
  run](DEVELOPERS.md#build--run)).