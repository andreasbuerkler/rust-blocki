# Requirements

All the requirements and user-confirmed invariants this app **must
satisfy**. These are not implementation suggestions — do not change their
behavior without asking. The *descriptive* details (how each of these
works, the geometry, the mechanisms, and the test list) are in
[FEATURES.md](FEATURES.md); how to work on the code is in
[DEVELOPERS.md](DEVELOPERS.md).

Every requirement carries a stable id so it can be referenced: the
sections use short prefixes (`W` window, `B` top button rows, `I` image
area, `R` rendering, `T` tool model, `P` copy & paste, `V` view limits,
`A` aspect, `S` save/load, `C` claims, `Bu` build), and the routing rules in their own
section are the user-confirmed **rule 1–16**, referenced as "rule N"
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
- **B5** — **Row-2 hover-readout label:** right of the Delete button, a
  live text field showing the cursor's position over the image and what
  it is over — `"rect=<id> x=… y=…"` / `"line=<id> x=… y=…"` / `"x=…
  y=…"` (the cursor's SVG-units position, the file format's 2-decimal
  precision with trailing zeros trimmed); nothing while the cursor is
  off the image. The square wins over the line (the hover hints'
  precedence); a pointer over the open Color dropdown counts as off the
  image. The label is **right-aligned** within a fixed 160 px strip
  (`HOVER_LABEL_WIDTH`) the row reserves on the right of row 2 (Delete
  ends one strip-width before the right margin; the text's right edge
  sits on the right margin, truncated with an ellipsis so it never
  reaches past the 6 px gap right of Delete), so the buttons never move
  while the text changes. Recomputed every frame, whatever the active
  tool; never part of the SVG, never saved.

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
- **R3** — **The UI never blocks on routing:** the whole-document routing
  runs on its own dedicated worker thread — the UI keeps rendering and
  reacting while a re-route is in flight (the picture keeps the last
  finished routes — stale-then-snap — and a line whose route is not
  available yet draws the rule-11 dashed fallback until it arrives). The
  routing itself (rules 1–16) is unchanged by this: a pure function of
  the quantized geometry, bit-identical wherever it runs — the thread
  changes *where* the routing runs, never *what* it computes.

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
  route satisfies the [routing rules](#routing-rules) (rule 1–16). The
  new line gets the **Color** tool's selected color (the preview shows
  the candidate's route against the placed picture — the frozen-obstacle
  approximation, `routing::route_preview`; committing re-runs the full
  pipeline, so on dense scenes the exact corridor may shift a little);
  cancel by re-click or empty space; add-only —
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
- **T10** — **Marquee selection:** a left press on **empty image
  space** with the Select, Delete or Color tool starts a **marquee**
  (rubber band — a dashed `#808080` rect at 50% opacity, a screen aid
  that follows the pointer even outside the image); on release, every
  rectangle and line lying **fully** inside the band (inclusive edges;
  a line counts by its routed points — an unroutable line by its
  fallback center segment) becomes the **selection**, highlighted with
  the one shared hover cue (the whole square for a rect, along the
  routed points for a line — screen aids, never saved). A press-release
  within 4 px on both axes is a plain click on empty space — it
  **clears** the selection.
- **T11** — **Group actions:** Select — grabbing a **selected** square
  moves the whole group rigidly (one clamped delta, the group's
  bounding box kept inside the view; an axis the bbox overflows stays
  unclamped), grabbing an **unselected** square moves it alone and
  makes it the only selection; edge/corner grabs always resize only
  that square (a resize is never a group action). Delete — clicking a
  selected square or line deletes the **entire selection** (the
  selected rects with their attached lines and the selected lines) and
  clears the selection and the hints. Color — clicking a selected
  square or line recolors the **entire selection** (rects and lines);
  the selection stays.
- **T12** — The selection **persists across tool switches** (it is
  shared by the Select, Delete and Color tools — select with one, act
  with another); it is cleared only by a plain empty click, by the
  group delete and by a load.

## Copy & paste

- **P1** — **Ctrl-C** copies the current selection into the app's own
  clipboard: the selected rectangles and the lines whose **both**
  endpoint rectangles are selected (a self-contained group). An empty
  selection copies nothing (the clipboard keeps its previous content).
  The **system clipboard is untouched** — there are no text widgets
  anywhere in the app, so the Ctrl-C/Ctrl-V keys are consumed globally.
- **P2** — **Ctrl-V** arms **paste mode**: with no clipboard but a
  live selection, the selection is copied first; with neither, nothing
  happens. While armed, the copied squares ghost at 50% opacity
  following the cursor — the group's bounding-box center anchored at
  the cursor (squares only; the connecting lines are re-added after
  the commit) — the tool updates and the double-click view reset are
  **suppressed** (pan and zoom stay live), and a left click inside the
  image **commits**: the group is re-added with fresh contiguous ids
  at the ghost position and the pasted group becomes the selection. A
  press outside the image does nothing (paste mode stays armed).
- **P3** — **Escape** cancels paste mode — the **clipboard is kept**
  (a further Ctrl-V re-arms it). A load cancels paste mode but keeps
  the clipboard (its data is id-independent).

## Routing rules

The routing invariants every line shall satisfy — the user-confirmed
rules, referenced as **rule N**. “Units” are SVG units (the canvas
grid unit). Rules 1, 2, 4, 5, 6, 12, 14, 15 and 16 are **hard**; rule 3 is
**soft** (see the rule); rules 8 and 13 are **objectives** — they
choose *among* routes that satisfy every hard rule, so a route may
fail them without becoming illegal; rule 11 defines the fallback
drawing for a line that cannot satisfy the hard rules at all — the
dashed straight line follows **no rule** other than connecting the
centers of the two rectangles. Rule 9 was removed (it followed from
rules 12 and 15); rule 4's minimum-distance clause was split out into
its own rule 5. The numbering of the rules is unchanged, so every
"rule N" reference stays stable. When rules collide, the
[rule precedence](#rule-precedence) decides.

- **Rule 1** — Lines shall exit a rectangle perpendicular to the
  rectangle edge.
- **Rule 2** — Lines shall only move horizontally and vertically, with
  90° bends.
- **Rule 3** — Minimum distance between **consecutive** bends is 5
  units (the connecting run may not be shorter than 5; stub lengths
  are rule 14's job). *Soft:* per rule 7 a route is never lengthened
  to fulfill it — the constraint only breaks ties between routes of
  equal length **and** equal bend count (rule 13).
- **Rule 4** — Lines shall not cross each other.
- **Rule 5** — Lines shall keep a minimum distance of 5 units between
  any two **routed** lines that do **not** belong to the same bundle
  (Euclidean segment-to-segment distance). The same-bundle exemption
  (the user's clarification): lines belonging to the same bundle —
  sharing at least one `(rectangle, edge)` exit, rule 15's bundle
  definition — need no minimum spacing, because their spacing is
  defined by rule 15's bundle spacing; only rule 4's no-crossing /
  no-touching floor still binds them. Unroutable dashed lines (rule
  11) are exempt on both sides. If the minimum distance is violated,
  the line shall fall back to unroutable — it is drawn as rule 11's
  dashed line.
- **Rule 6** — Lines shall not cross rectangle edges and shall keep a
  minimum distance of 5 units to rectangle edges. The one exception is
  the connecting stub: the line shall touch its own rectangle's edge
  (rule 1), so the stubs at the line's own ports — leaving **or
  arriving**, read off the finished shape (rule 15) — are exempt from
  their rectangle's clearance; a stub may touch its edge but never
  pass through it (the crossing clause).
- **Rule 7** — Lines shall be routed with the shortest possible path
  that satisfies every hard rule. The shortest path is the top
  *per-line* priority — the arrangement-level dashed-line count
  (rule 11) outranks it, see [rule
  precedence](#rule-precedence). No path is ever lengthened (nor made
  more bent) to fulfill a soft rule: rule 3 is dropped when it would
  cost length, and rules 8/13 only choose among shortest routes.
- **Rule 8** — If a line has bends, the bends should be centered
  relative to the line length: for multi-bend routes the bends shall
  have equal distances — consecutive bends sit at equal distances
  along the total path — and for a single bend the halfway point of
  the total path length lands on the bend.
  Centering **shapes** the chosen shortest route (the bend slides) and
  never grows it; when the route cannot be centered — a two-segment
  L-path whose corner the ports fix, or every slide blocked — the
  shortest route stands uncentered, and among the fewest-bend shortest
  routes the first centerable one in the router's deterministic,
  geometry-only candidate order wins. Rule 8 is a **best-effort**
  objective: the hard rules always win over centering — in particular
  **rule 15 wins over rule 8**, so a slide that would violate rule 15
  (or rule 14) is not centerable and the route simply stands
  uncentered rather than breaking the bundle's spacing. Where
  centering and rule 3 conflict, **rule 3 wins** (both are objectives
  behind length and bends).
- **Rule 10** — Routing shall be independent of the order in which the
  lines are routed: the routes are a pure function of the geometry, so
  no ordering of the lines can influence the result. (The router's
  routing order is derived from the geometry itself — it is part of the
  definition, not an input.) Clarified (user-confirmed): a pure
  function of the geometry means the line **ids**, the line
  **directions** (which end is `from`), the routing order, and the
  **colors** never influence the routing — every diagram with the same
  placement and connections looks the same. The router canonicalizes
  each line's direction (the canonical `from` is the endpoint rect that
  comes first in the canonical rect order — top-to-bottom, then
  left-to-right); the output keeps the canonical orientation — the
  drawn segments are the same route
  whichever end the input named `from`. Tie-breaks are geometry-first;
  ids are the last-resort tie-break among true twins (lines with the
  same endpoint rects) — the twins' routes are identical either way,
  so the picture never depends on an id — and colors are never read.
  Clarified (user-confirmed): the scene splits into its
  **line-connected components**, and each component's routes are a
  pure function of its own geometry plus whatever physically binds it
  (the clearance zones and routes of other components that intersect
  its own) — **far-apart, unconnected rectangles and lines can never
  influence another component's routes**.
- **Rule 11** — If a line can't be routed without violating a hard
  rule (crossing another line or a rectangle edge, breaking a
  clearance or the canonical port spacing, crossing itself — rules
  4/5/6/12/14/15/16), the
  line is considered as unroutable.
  This line shall be drawn as dashed line connected to the center of
  the rectangles; the dashed line follows **no rule** other than
  connecting the centers of the two rectangles — every routing rule is
  exempt. An unroutable line is **not** an obstacle for
  other lines. Clarified (user-confirmed): before a line counts as
  unroutable, the router attempts the recovery by **undo-and-swap** —
  it identifies the already-routed line walling the line in (the
  **blocker**), undoes the routing from that blocker onward, swaps the
  two lines in the routing order and re-routes — a line whose **port
  choices** are all sealed by the lines routed before it is a
  routing-order artifact, not geometry (bounded, deterministic;
  the promoted lines are the geometry's own, rule 10) (mechanism
  re-described after the rip-up rewrite; the invariant is unchanged).
  The result with the fewest dashed lines stands; on an equal count,
  the shorter total length wins ([rule precedence](#rule-precedence)).
- **Rule 12** — All lines connected to the same rectangles edge shall be
  evenly spaced on the edge between the corners. Canonically the
  connected ports sit on the `(rank + 1) / (n + 1)` fractions of the
  edge (equal gaps and equal end margins — a lone line at the edge's
  midpoint); the router re-spaces every edge whose connected ports are
  off the canonical spread and re-routes until the spacing is stable.
  `rank` is **0-based**, so the fractions run `1/(n+1) … n/(n+1)`
  with equal end margins (a 1-based reading would put the last port on
  the corner). Rule 12 is a **hard rule** like the others: the
  canonical spacing is never violated by a routed line — a candidate
  that cannot hold it falls back to rule 11. A dashed line (rule 11)
  occupies no port and does not count toward the edge's `n`. The
  re-spacing loop is deterministic and bounded.
- **Rule 13** — Lines shall use the least amount of bends possible.
  Among the equal-length shortest routes the fewest bends wins (a
  3-bend detour where a 1-bend route ties on length is always reduced).
- **Rule 14** — The stub length is fixed at 5 units — the minimum
  distance from the rectangle edge it leaves, and not more: a longer
  stub is a violation, not a margin (the router's former
  `RECT_CLEARANCE + LINE_CLEARANCE` = 10 was wrong). The same 5 units
  apply to every bend: no bend is allowed within 5 units of a rectangle
  edge, and every bend — including the first bend at the stub tip —
  keeps at least 5 units to every rectangle edge.
- **Rule 15** — Lines that exit or arrive at ports on the same edge of
  the same rectangle — a shared `(rectangle, edge)` — always form a
  **bundle** (a bundle consists of at least two lines; a lone line is
  no bundle), independent of which end is `from` (rule 10): the bundle
  and every distance below are read off the finished shape, never off
  the walk direction. Lines within a bundle are routed parallel with
  equal distance as long as rules 4/6 (no crossing, rectangle
  clearance) allow — rule 5's minimum does not bind same-bundle lines
  (the exemption) — rule 15 has priority over rule 7: the
  equal parallel spacing is never relaxed to shorten a route; if one
  line of the bundle bends in a different direction, the **other**
  lines keep the parallel routing
  with the same distance (the bending line leaves the bundle per the
  outcomes below).

  When two lines of a bundle bend into the same direction, exactly two
  outcomes are allowed — plus the connected-bundle transfer below —
  everything else is illegal:

  1. **The two lines keep forming a bundle.** The distance between the
     two lines after the bend is still exactly one bundle spacing.
  2. **The lines leave the bundle.** The distance between the two lines
     after the bend is more than one bundle spacing. Leaving is allowed
     only when the bend is mandatory for the shortest-distance
     connection (rule 7).

  The after-bend distance is always measured between the two lines'
  parallel after-run — the x difference for vertical runs, the y
  difference for horizontal runs. It applies to every bend, independent
  of what the line does afterwards — a step is just two bends, each
  checked on its own. When the two lines' after-runs are not parallel
  (one bent, one did not), no spacing is required between them — rules
  5/6 govern their distance. A distance smaller than one bundle
  spacing — including 0 (collinear runs) — is illegal, with one
  exception: **connected bundles**. Two bundles or sub-bundles are
  **connected** when they consist of the same lines; when a bundle's
  lines fan out to several other rectangles, the bundle splits into
  sub-bundles — one per far-end port group of at least two lines — and
  each sub-bundle is connected to the bundle (or sub-bundle) the same
  lines form at their other ends. A line whose far-end port is a lone
  line creates no connection. When two bundles are connected, the
  bundle spacing is allowed to change to the other bundle's spacing
  after a bend — even a smaller one. A line's after-bend distance is
  otherwise only the bundle spacing (outcome 1), the connected
  bundle's spacing, or more than one bundle spacing when the bend is
  mandatory for the shortest connection (outcome 2).

  Example (bundle spacing 2): line 1 `(0,0) → (10,0) → (10,1) →
  (20,1)`, line 2 `(0,2) → (8,2) → (8,3) → (20,3)`. After the first
  bend the vertical runs sit 10 − 8 = 2 apart, after the second bend the
  horizontal runs sit 3 − 1 = 2 apart: both bends keep the bundle.

  The options apply per **neighboring pair** — lines whose ports are
  neighbors on the shared edge — for any number of lines. Distances of
  non-neighboring members are not checked on their own; they follow
  from the equal neighboring gaps. Lines shall be kept in the bundle.
  Bundles can be split into new sub-bundles that behave the same as
  the original bundle. A bundle's **bundle spacing** is the distance
  between two neighboring lines of the bundle, measured between their
  parallel runs — the x difference for vertical runs, the y difference
  for horizontal runs — which for lines sharing a `(rectangle, edge)`
  is their port spacing on that edge (rule 12). Only one bundle
  spacing exists within a bundle (the neighboring gaps are all equal,
  rule 12); different bundles can have different bundle spacings.

- **Rule 16** — A route shall be a **simple path**: it never crosses or
  touches itself, its own stubs included. A loop that closes back onto
  the line's own run, and a T-touch — the endpoint of one run landing
  inside another run of the same line — are both illegal (the distance
  between a line and itself is 0, and no other rule reads a line against
  itself — rules 4/5/6 compare a line with **other** lines and
  rectangles, never with its own runs, so rule 16 is the only guard).
  Simplicity is a hard constraint of the routing itself: the search
  never places a hop that would cross or touch the walk so far (the
  line's own stubs included), and every validator rejects a non-simple
  route — a line whose every route would violate it falls back to rule
  11. Clarified (user-confirmed): the self-crossing loops the router
  emitted for the user's `squares.svg` (a final run crossing the line's
  own exit stub and enclosing a loop above its own rectangle, reported
  as a rule-7 length violation) are illegal under this rule; rule 15's
  keeping-first precedence was never meant to sanction one — among
  **simple** routes the keeping-first ranking stands unchanged.

### Rule precedence

When the rules collide, this ranking decides (first outranks second):

1. **The hard rules** (1, 2, 4, 5, 6, 12, 14, 15, 16) — never violated by a
   routed line.
2. **Fewest dashed lines** (rule 11) — fewer unroutable lines wins
   even against a shorter route.
3. **Per-line objectives, in order:** shortest total length (rule 7),
   fewest bends (rule 13), rule 3's bend spacing, then rule 8's
   centering.

Tie-breaks are geometry-first; line ids are the last-resort tie-break
among true twins (rule 10); colors are never read. No soft rule ever
lengthens a path or adds a bend to fulfill another objective.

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
- **S2** — Grid, hover cues, previews, the selection highlight, the
  marquee band and the paste ghosts are screen aids and are **never
  saved**.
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

- **Bu1** — The `[profile.release]` in [blocki/Cargo.toml](../Cargo.toml)
  (lto, strip, `panic=abort`) is intentional for binary size — keep it
  (details in [DEVELOPERS.md → Build &
  run](DEVELOPERS.md#build--run)).
