# Functional description

What the app **is and does**: features, the interaction model, and the
implementation notes. How to work on the code (build, test, gotchas,
conventions) is in [DEVELOPERS.md](DEVELOPERS.md); the hard requirements
and user-confirmed invariants are in [REQUIREMENTS.md](REQUIREMENTS.md).
The current class diagram is [DIAGRAM.md](DIAGRAM.md).

## Overview

A small Rust GUI demo with [eframe](https://github.com/emilk/egui) 0.29.
Instead of static artwork, the app renders a **dynamically generated SVG
image**: it starts empty (just grid lines on a transparent background) and
the user can add squares with the **Add** tool (select it, then left-click
on the image at the desired position), move or resize them with the
**Select** tool (the default), delete them with the **Delete** tool,
connect two of them with the **Line** tool (left-click two rectangles),
recolor them — or the lines between them — with the **Color** tool
(left-click a rectangle or a line), and save or load the whole image
(Save / Load buttons). Each square is a
plain `<rect>` inside the SVG string — the app draws **no** GUI elements
or painter shapes for them; the only pixels come from the SVG being
rasterized (resvg) into the shared texture.

The code is split into small modules — the module map is in
[DEVELOPERS.md → Project structure](DEVELOPERS.md#project-structure),
and the current class layout is in [DIAGRAM.md](DIAGRAM.md).

## Features

- **Borderless window** with client-side rounded corners and true
  transparency. **Resizable:** initial size 508×464 px, minimum
  480×160 px (WM-enforced) — drag any window **edge** (8 px band) or
  **corner** (16 px band) with the left button to resize it natively in
  that direction (native `ViewportCommand::BeginResize`, the same WM
  mechanism as the whole-window drag; the matching resize cursor is shown
  on hover). In full screen these bands are inert — no resize cursor at
  the screen edges and no resize on press (the window can't be moved or
  resized while full screen). Row 2 and the image adapt to the
  new size (row
  2's gaps shrink to 44 px at the 480 px minimum width — the 3 px
  safety clamp of the gap formula is unreachable below it; the image rect
  follows the
  window's shape — `image_rect` keeps 10 px margins on the left and
  right, 86 px below the two button rows and 8 px above the bottom
  border, 488×370 px at the default 508×464 window).
- **Whole-window dragging** from empty space (native
  `ViewportCommand::StartDrag`; works on X11 and KDE Wayland).
- **Round close button** top-right (inset ~10 px): gray → light blue on
  hover, click closes; the × is drawn as two line segments (not a glyph).
- **Fullscreen toggle button** in row 1 (top right), immediately left of
  Close (same 28×28 round style; its icon is a small landscape
  rounded-rect “screen” outline — drawn as a shape, not a glyph): a
  click toggles **real** full screen (native `ViewportCommand::Fullscreen`)
  — the window enters borderless full screen on the current monitor,
  and exiting restores its previous size and position. While active the
  button renders in the solid “selected” state (read from
  `viewport().fullscreen` every frame), with hover text “Exit full
  screen”. While in full screen the edge/corner resize bands and
  whole-window drag are inert — no resize cursor at the screen edges, no
  `BeginResize`/`StartDrag` on press (the window can't be moved or
  resized) — and the Add/Delete/Line/Color crosshair covers the whole image.
- **Minimize button** in row 1 (top right), immediately left of Fullscreen
  (same 28×28 round style; its icon is a short horizontal line slightly
  below center — drawn as a shape, not a glyph): a click sends the native
  `ViewportCommand::Minimized(true)` — the window manager iconifies the
  window; restoring it is the WM's job (e.g. from the taskbar), so the
  button is one-way (no “selected” state).
- **Tool model (row 2: Save / Load / Add / Line / Color / Select /
  Delete; row 1 top right: Minimize / Fullscreen / Close):**
  **Add**, **Select**, **Delete**, **Line** and **Color** are *tool*
  buttons; the
  active one
  stays rendered in a solid “selected” state (accent background, brighter
  on hover, white icon), the inactive ones in the usual gray (light-blue
  hover).
  - **Add** (between Load and Line; icon: a rectangle — drawn in the
    selected color while the tool is active): a left click on the
    image places a
    new square **centered at the cursor position** (the cursor point
    converted to SVG units at the current view), snapped to the
    **5-unit routing grid** (the min corner lands on a grid crossing),
    always with the **fixed 25×25 side** (`INITIAL_SIDE` — new objects
    are squares of one set size) and the **Color** tool's selected color (the same
    9-color dropdown the Color button offers). The square
    appears as a new `<rect>` inside the re-rasterized image (one resvg
    pass), never as an egui widget or painter shape. While Add is active,
    the cursor over the image is a crosshair.
  - **Select** (between Color and Delete; icon: a cursor arrow; the default
    tool): the left mouse
    on the image gets the usual move/resize behavior (below).
  - **Delete** (right of Select, at the end of row 2; icon: a trash can): a left click on the
    image
    removes the highlighted (frontmost) square under the cursor — the
    hover hint (the same screen aid as the Select tool) shows which square
    a click would remove (a deleted square also loses any lines connected
    to it); while no square is under the pointer, a placed line in empty
    image space (within 3 px of it) is highlighted the same shared way as
    the square (a 50%-opaque `#808080` stroke hugging the line's shape
    — its routed segments — 5 px past its endpoints —
    the same screen aid) and a click on it
    removes it: the only way to delete a line; a click
    in space that hits neither does nothing, and the hint is cleared
    after a successful delete (square hint after a square delete, line
    hint after a line delete). While Delete is active, the cursor over the
    image is a crosshair (as with Add).
  - **Line** (right of Add, left of Color; icon: two dots joined by a
    segment): left-click a first rectangle
    to set the *pending endpoint* — filled with the pending-endpoint
    highlight (`FILL_PENDING`) — then, while hovering a *different*
    rectangle, a dashed
    preview line showing **the very route the commit will produce**:
    the grid-routed path between the two rectangles' connection
    points (the `router` module — see the routing rules below; the
    candidate line counts itself in the connection-point spacing and
    the rectangle extension, so the preview also shows a resize); a click on it commits
    the line (its endpoints are the
    two rectangles themselves — moving either one later moves the line,
    and the route is recomputed); clicking the pending rectangle
    again or
    on empty space cancels. Several lines between the same pair are
    allowed — each gets its own slot on the shared edges. The tool only *adds* lines — removing a placed line is the Delete
    tool's job. A new line gets the **Color** tool's currently selected
color, and the dashed preview shows it (at 50% opacity) before the
commit. **Routing rules** (the `router` + `topology` + `slotplan`
modules): lines follow a
 **5-unit routing grid** over the placeable region and are drawn as
 `<path>` elements below the squares in their own color — **which edges a
 line connects, and whether it can be connected at all, is decided by the
 topology** (the connection-graph formulation of *Shortest Non-Crossing
 Walks in the Plane*, Erickson & Nayyeri — the `topology` module) keeps
 only the planarity/dashed decision: a line the connection graph's
 rotation system shows **no non-crossing walk** for (face-traced
 rotation system + Euler check, repaired greedily by dashing the
 involved lines) is drawn **dashed** — the largest routable subset
 stays solid. The **slot planning** (the `slotplan` module — the
 virtual-line approach) decides *where* each endpoint sits: every
 endpoint gets a slot on the rail through its rectangle's center
 (perpendicular to the center-to-center segment); the slots are fanned
 in rotation order and **clamped** — a slot whose temporary line
 crosses a foreign one slides to its nearest conflict-free position,
 or displaces the crossing-causing line's slot instead — and the
 connection points' order is derived from where the clamped temporary
 lines cross the boundaries. **The edges are defined solely by those
 crossings** — there is no reference-edge invariant; a temporary line
 may slide until it leaves through a different edge. Two placement
 refinements follow the sweep (each per-line all-or-nothing): the
 **edge-drift restore** pulls an end whose crossing drifted off the
 edge the **center line** leaves its rectangle through back to the
 nearest conflict-free position strictly inside that edge, and the
 **corner nudge** moves an end whose crossing lands **exactly at a
 corner** minimally so the crossing falls strictly inside the corner's
 edge with **fewer connection points** (a tie keeps the exit tie
 rule's edge). A layout the planning cannot resolve falls back
 whole-document to the pre-planning behavior;
 they never cross or overlap another line (two lines never touch the
 same grid crossing), never overlap a rectangle and keep **5 units of
 distance** from it (the only exemption is the connection stub); the
 route has **as few bends as possible** (an A\* search — least bends,
 then the route hugging the line's **corridor line** — the lines
 crossing the same **track band** (the union of the gaps sharing a
 (rectangle, edge) endpoint — the **number of lines routed between
 the facing edges fixes the required spacing between the tracks**, not
 one gap's share) **stay the same distance apart along their whole
 paths**: their corridor lines form a stack at the **connection
 spacing**, **centered in the band** (a lone line on the band's snapped
 middle; a line on non-opposing edges has no corridor), so the distance
 between two lines is the same
 between their bend legs as in their stub sections and the legs sit at
 the center of the band; which line takes which line of the stack is
 chosen by simulation — the stack in routing order, reversed, and on a
 shared edge the stub nesting and its reverse — so every line lands on
 its corridor line — then
 shortest, deterministic; a route only bends off its corridor line
 when that line is blocked or taken by an earlier line — and then
 **hugs it as closely as the occupancy allows** (the off-corridor
 penalty weighs the detour's distance, so a forced detour never
 settles far from the stack while a column beside it is free); the line **leaves
 each rectangle edge perpendicular** (a one-step stub) and its bends
 sit at least 5 units from the edge; the connection points are
 **equally spaced on an edge** — with several lines, all the gaps are
 equal: between the lines *and* between the lines and the edge ends,
 each gap a multiple of the grid step (one line → the middle);
  **which line takes which slot on a shared edge is the slot
  planning's derived order** — the coordinate along the edge at which
  each endpoint's temporary line crosses it (ties by the line id) —
  which by construction reproduces the **boundary order of the center
  lines** (`slot_projection` — the coordinate along the edge at which
  each center-to-center segment crosses it: the rotation system's
  cyclic order linearized at the edge, so the stubs sit where the
  center lines actually exit and never twist — *not* the raw angular
  order, which the bottom edge reverses; also the planning's fallback
  order). An
  edge that cannot provide the equal spacing
 extends the rectangle **auto-resizing in one direction only** (that
 axis to the smallest multiple of `5·(n+1)` at or above its length —
 the user-selected size is kept, the extension reverts when no longer
 needed); when the A\* search cannot route a layout solid at all
 (its first-come-first-served artifact — the reported squares.svg
 v0.3.4; the v0.3.5 layout the band spacing fixed directly), the
 **predictive track assignment** (`trackplan` module) repairs it — the gap lines' bends are assigned, not searched (pass 1
 corridor-aimed, pass 2 outward-nesting, all-or-nothing; tracks shared
 only across disjoint leg spans, never across a neighbour's stub
 mouth) — and the predicted plan wins only where it routes strictly
 fewer lines dashed, so a layout the search routes solid never changes
 (**no regression possible**); when no valid grid route exists the
 line is drawn **dashed**, connecting the two rectangles in the
 shortest way (the Z-shape's bends on the corridor line), not
 following the grid. Lines are saved
with the file (the line's color is part of the saved metadata; the
route is derived at render time and not stored). While Line is active, the cursor over the
    image is a crosshair (as with Add and Delete).
  - **Color** (between Line and Select; icon: an artist palette — a
    round body with four paint dabs (two at the top, two at the sides)
    — drawn in the currently selected color while the tool is active,
    so the button itself previews what a click will paint): a click
    selects
    the tool and opens the 9-color
    dropdown below the button (all 9 swatches in one row, 22 px each,
    the selected swatch ringed white, a hovered one lightly overlaid).
    Picking a swatch sets the selected color (the button icon updates
    with it), closes the menu and keeps the Color tool active; a press
    outside the menu or on another button closes it. While Color is
    active, a left click on a rectangle recolors it to the selected
    color, and a left click on a placed line (in empty image space,
    within 3 px of the cursor) recolors that line — the target is
    visible before the click: the frontmost rectangle under the cursor
    gets the shared hover highlight (the same 50%-opaque `#808080` rect
    the Select and Delete tools use), and, while no rectangle is under
    the pointer, the line under the cursor gets it around its bounding
    box. A press over the open
    dropdown — or in empty image space that hits neither — does
    nothing. The 9 choices (`COLOR_CHOICES`) are the named
    palette, ordered lightest to darkest — Platinum, Vanilla Custard,
    Thistle, Muted Teal, Cool Steel, Sky Surge, Tangerine Dream, Old
    Rose and Carbon Black — every color a rectangle can have is
    selectable, the default selection is
    Platinum
    (`DEFAULT_COLOR`), and the selected color is also what new Add
    squares and new Line-tool lines get. While Color is active, the cursor over the image is a
    crosshair (as with Add, Delete and Line).
- **Move & resize squares (Select tool):** left-drag a square's
  **center** to move it — the drag accumulates the pointer position and
  the square always sits snapped to the **5-unit routing grid** (a slow
  drag steps the square once the accumulation crosses a grid boundary —
  sub-step movements add up, they are never dropped); left-drag its **outline** (a 6 px band around the
  edge, per axis capped
  at a quarter of its on-screen size) to **resize** it — width and height
  change **independently** (a square becomes a rectangle and back),
  anchored at the side(s) opposite the grab point, growing or shrinking
  toward the pointer (minimum side 5 SVG units — `MIN_SIDE`; every side
  length stays a multiple of 5, the resize result quantized to the
  grid). A press grabs
  the frontmost square under the pointer and the grab follows the pointer
  for as long as the button is held (even if the pointer leaves the square
  or the image); release drops it. **Move and resize are limited to the
  visible image (the current view), not the 160×160 canvas:** zoomed or
  panned out, a square can be moved anywhere in the visible image, and a
  resize can grow until the opposite view edge (a square larger than the
  view stays flush with the view edge). Moving/resizing re-rasterizes the
  image on the following frame (the `<rect>` in the SVG changes).
- **Hover cues (one shared highlight for every hover case):** hovering a
  square's center draws the shared hover highlight *inside the SVG*: a
  `#808080` rect at 50% opacity on top of the hovered square's `<rect>`,
  expanded by 5 px (screen pixels) in all directions (5-px rounded
  corners); hovering an edge
  (a corner → both of its edges) highlights **only the selected
  edge(s)** — one bar per edge, the same style straddling the edge and
  extending 5 px beyond both endpoints — the hovered square keeps its
  own fill and fill-derived outline, so the user sees what a left press
  will act on; the **Delete** and **Color** tools show the same
  highlight — the square a click would remove or recolor — always in
  the whole-square variant (never the edge bars: these tools have no
  edge action), and while no square is under the pointer, the placed
  line under the cursor gets it hugging its shape (a 50%-opaque
  `#808080` stroke around its segments, 5 px past the endpoints —
  drawn after the squares, since the lines render below them; the line
  keeps its own color and width); the
  **Line** tool fills its pending endpoint with the pending-endpoint
  highlight (`FILL_PENDING`) — a state marker, not a hover case — plus a
  dashed preview line to the rectangle under the cursor. The highlight
  is a screen aid only: it is **not** saved with the file.
- **Pan the image:** right-drag anywhere over the image moves the whole
  view (viewBox). **The pan is limited to the placeable region** — the
  640×640 SVG-unit square centered on the 160×160 canvas (`[-240, 400]²`):
  the view must stay entirely inside it at any zoom, so the image can
  never be dragged out of the region where squares can be placed. Zoomed
  out to 640 (maximum) the whole region is visible and panning is a
  no-op; zoomed in, the view can slide inside it. The grid pattern spans
  the whole visible image, so it stays visible wherever the view is.
  Left-drag on the plain background does nothing.
- **Save button** leftmost in row 2 (icon: a down arrow into a tray, same
  style as the other row-2 buttons): opens a native
  “Save as” dialog (`rfd`, default name `squares.svg`) and writes all squares and lines — the on-screen grid is
  a screen aid only and is **not** saved —
  with the `viewBox` and raster size swapped to the current view, zoom/pan
  included (squares that lie outside the current view are therefore
  clipped from the saved file) — as an `.svg` file (transparent
  background). The saved file also carries a `<metadata>` element with a
  JSON document — every rectangle's position, size, shape and style,
  every line's two endpoint rectangles (by id) and its color, plus the
  saved-file format `version` (`major.minor.patch` —
  `FILE_FORMAT_VERSION`, currently `0.3.7`), the `viewBox` and canvas
  size — enough to
  reconstruct the image from the file alone. While the
  attempt is still fresh, a `Saved`/`Failed` status appears next to the button
  (hover shows the error message for a failed attempt), then disappears.
  The saved file's name is then shown centered in row 1 — the file-name
  label (see the Implementation-notes bullet below) — until the next
  successful save or load.
- **Load button** in row 2, right of Save (icon: an up arrow out of a tray,
  same style as the other row-2 buttons): opens a native “Open” dialog (`rfd`) and loads a saved
  SVG image — it extracts the `<metadata>` JSON that Save embeds and
  **replaces the current image** with it: the current squares and lines
  are discarded, every rectangle comes back with its position, size and
  color, the saved lines are restored (re-pointed at the re-numbered
  rectangles by id; a line whose endpoint is not one of the file's
  rectangles, or a self-loop, is dropped, several lines between the
  same pair are all kept), and the
  saved view (`viewBox`, clamped into the
  placeable region) is restored — if that view does not match the image area's
  aspect (e.g. a file loaded into a non-square image), it is
  aspect-corrected on the next frame with center and zoom level
  preserved.
  The loader only accepts files saved by this app at the current format
  version: the metadata's `version` must match `FILE_FORMAT_VERSION`
  exactly (major, minor and patch all equal), and the metadata schema is
  strict — every field is required, a rectangle's `fill` and a line's
  `color` must be parseable `#rrggbb` colors (any violation rejects the
  file, the error shown in the `Failed` status); a line whose endpoint
  id does not reference one of the file's rectangles, or a self-loop,
  is dropped. Files without usable app metadata are rejected as well —
  the app no longer loads files from older versions.
  While the attempt is still fresh, a `Loaded`/`Failed` status appears next
  to the button (hover shows the error message for a failed attempt), then
  disappears.
  The loaded file's name is then shown centered in row 1 — the file-name
  label (see the Implementation-notes bullet below) — until the next
  successful save or load.
- **Zoom:** scroll wheel over the image, cursor-anchored, view size
  clamped to 20–640 SVG units **on both dimensions** (the limits adapt
  to the image area's aspect, so one axis never exceeds them); the view
  is kept inside the placeable region (the 640×640 square centered on
  the canvas, `[-240, 400]²`), so zooming can never push it out of the
  region where squares can be placed. **Double-click** (Select tool — in the Add tool a double-click
  places two squares instead; in the Delete tool the first click already
  removed the square under the cursor; in the Color tool each click
  recolors the rectangle or line under the cursor) resets the view
  to the whole 160×160 canvas, centered, at the image area's aspect
  (exactly `0 0 160 160` for a square image).

## Interaction model

egui's core interaction is **button-agnostic** (`PointerEvent::Pressed`
does not record which button started a drag), and widget priority is
registration order (last registered = topmost) — *for the widgets that still
register claims*. After the “must click once after a window drag/resize”
fix, only two widgets register claims each frame:

1. canvas claim (image rect, `Sense::click_and_drag()` — hover, zoom,
   double-click reset — Select tool only; left-drag on the background is a
   no-op),
2. Save, Load, Add, Line, Color, Select, Delete, Minimize, Fullscreen,
   Close buttons (`Sense::click_and_drag()`, `clicked()`), plus — while
   the Color button's dropdown is open — its 9 swatches (each a
   `Sense::click()` claim, registered after the canvas claim, so a
   swatch over the image wins the click).

The button tooltips are claim-free as well — the `Tooltips` collector in
`buttons.rs` registers each button's rect and text while the buttons are
drawn and draws the tooltip under the pointer in a final pass (a geometric
`interact_pos()` gate — see the phantom-hold note below).

**Whole-window dragging and the edge/corner resize bands are claim-free** —
driven from the raw primary-pointer state (the same idiom as the square
move/resize and the right-drag pan), so they register no claim and cannot go
stale:

- **Window move:** a left press in the empty space (in no button, in no
  band, not over the image) sends a one-shot `ViewportCommand::StartDrag` on
  the press frame (native window move; works on X11 and KDE Wayland).
- **Edge/corner resize:** a left press in a band sends a one-shot
  `ViewportCommand::BeginResize(dir)` on the press frame (native
  interactive resize — the same WM mechanism as `StartDrag`); hovering a
  band (a plain position test, suppressed over the buttons) shows the
  matching `CursorIcon::Resize*`.
- The priority (buttons > bands > image > window move) is now encoded by the
  pure `window_action_at` hit test instead of registration order: a press in
  both a band and a button is the button's (the buttons win the 16 px
  top-right corner sliver it touches — now only Close).
- **In full screen** the window can't be moved or resized, so `App::update`
  skips `Window::move_or_resize` and `Window::update_band_cursor` entirely:
  no resize cursor at the screen edges (the cursor is left unchanged), no
  `StartDrag`/`BeginResize` on press, and the Add/Delete/Line/Color crosshair is no
  longer suppressed by the bands (`ImageView::update_tool_cursor` gets
  `bands_active = false`).

Why claim-free? The old claim-based triggers
(`ui.interact(..., Sense::drag())` + `drag_started()`) left egui's
interaction system in a stale “active” state after a native WM move/resize
ended: the terminating button release is consumed by the window manager
during the pointer grab and never reaches egui, so the stale active claim
swallowed the very next click on the buttons and the resize bands (you had
to click once, then again, before anything responded). Raw-pointer triggers
register no claim at all, so nothing is left stale and the next click works
first try — the same reason the square move/resize (also raw-pointer) was
never affected.

That release loss has a **second, subtler consequence**. While the native
WM grab is active, egui keeps the primary button in a stuck *"held"* state
— the terminating release never arrives — and so believes a click or drag
is active for *every* widget. egui empties its `hovered` set whenever a
click/drag is considered active, so `Response::hovered()` is **false
everywhere**. Three features were gated on `hovered()` and silently died
until the next real left-click (which finally delivers the missing
release):

- the **button hover highlight** (`round_button`: gray → light blue),
- the **button tooltips** (`on_hover_text` — the short function
  description), and
- the **wheel-zoom gate** in `show_svg` — plus its zoom anchor, which read
  `hover_pos()` (that returns `None` unless the canvas is hovered).

The highlight and the zoom anchor now key off geometric pointer tests
instead — `Response::contains_pointer()` (a hit test that stays true
whenever the pointer is over the widget, regardless of the stuck-held
state — the API egui's own docs point to for styling during drags) and the
raw `pointer.interact_pos()` for the zoom anchor (instead of `hover_pos()`,
which returns `None` unless the canvas is hovered). The tooltips no longer
use `on_hover_text` at all: the `Tooltips` collector in `buttons.rs`
registers each button's rect + text while the buttons are drawn and draws
the one tooltip under the pointer in a final pass (geometric
`interact_pos()` gate — the same position egui's own hit test uses — so it
survives the stuck-held state, and the final-pass draw puts it on top of
every button and the image). Do **not** revert the highlight and the zoom
anchor to `hovered()`, or the button highlight and wheel-zoom die again
after every window drag/resize until the next click. Button *clicks* were
never affected — `clicked()` is event-driven, not hover-driven — which is
why the "must click once" fix held while hover + zoom regressed.

The squares register **no** claims at all: they are hit-tested against
the raw primary-pointer state (`update_square_drag`, Select tool),
exactly like the right-drag pan (`update_pan`) uses the raw
secondary-pointer state. The **Add** tool's click-to-place
(`update_add`), the **Delete** tool's click-to-remove (`update_delete`),
the **Line** tool's click-to-connect (`update_line`) and the **Color**
tool's click-to-recolor (`update_color`) use the same
raw-pointer idiom — a one-shot `primary_pressed()` inside the image rect
on the press frame (Delete removes the frontmost square under the cursor
— the one the hover hint highlights — and clears the hint on success, or
a placed line within 3 px of the cursor in empty image space — the
line's only removal path; Line's first click sets the pending endpoint,
a second click on a different rectangle commits the line, and a click on
the pending rectangle or on empty space cancels — the tool never removes
anything; Color recolors the frontmost square under the cursor — the one
its hover hint highlights — or, while no square is under the pointer, a
placed line within 3 px of the cursor in empty image space (the same
`hit_line` test as Delete) — both to the selected color (marking the
content dirty); a press in empty image space that hits neither — or over
the open dropdown — does nothing). Both drags read `pressed`/`released` + `interact_pos()` +
`delta()` from `InputState::pointer`, so:

- a left press over a square grabs it (frontmost wins — later squares paint
  over earlier ones in the SVG): a press in the square's **center** grabs
  it for a **move** (follows the pointer delta), a press in its **outline
  band** grabs it for a **resize** (the anchored shape extends toward
  the pointer — see *Square move & resize (left-drag)* below); the grab
  follows the pointer for as long as the button is held (even if the
  pointer leaves the square or the image), and is dropped on release.
  The hit test itself is limited to the image rect, so a square bigger
  than the current view cannot be grabbed from over the button rows or the
  margins (its on-screen rect alone would also cover them);
- a right press over the image starts the pan; it continues while the
  button is held, even if the pointer leaves the image (drag-capture-like).

The buttons win the click where they sit: `window_action_at` returns no
window action for any point over a button, and the button's own
`click_and_drag` claim handles it (so a click on a button can never fall
through to a window drag or a resize).

The earlier design gave each square its own invisible `ui.interact` claim
and read `dragged_by(PointerButton::Primary)`; the per-frame claim
resolution kept dropping the drag (during a long re-raster the pointer
flies past the square's rect between frames), so square movement now uses
raw pointer state too.

Buttons use `Sense::click_and_drag()` (not `click()`): a click-only widget
on top of a drag-only widget reports **both** (click to the button *and*
drag to the window), which would start a native window drag while clicking
a button.

## Implementation notes

- **Transparency / rounded corners:** `with_decorations(false)` +
  `with_transparent(true)`, `eframe::App::clear_color` → `[0,0,0,0]`; the
  dark rounded background is painted client-side with
  `rect_filled(..., Rounding::same(24.0), ...)`.
- **Buttons:** Save / Load / Add / Line / Color / Select / Delete /
  Minimize / Fullscreen / Close are
  all
  `ui.interact`
  claims over fixed rects (no layout space), drawn with the shared
  `round_button` helper (gray → light blue when the pointer is over it — a
  `contains_pointer()` hit test, *not* `hovered()`, so the highlight
  survives a native window move/resize; Save with a down arrow into a tray,
  Load with an up arrow out of a tray, Add with a rectangle outline,
  Select with a
  cursor-arrow outline, Delete with a trash can, Color with an artist palette
  (the Add and Color icons are drawn in the selected color while their
  tool is active, the button foreground otherwise) — all drawn as shapes,
  never glyphs — and Line with one
  `line_segment` and two `circle_filled` dots at its ends, Minimize with
  one short horizontal `line_segment`,
  Fullscreen with one `rect_stroke` outline, Close with
  two `line_segment` diagonals for the ×). A fresh Save/Load outcome is
  drawn as plain text just to the right of the affected button, not as its
  label. Every button's hover text is a short function description (e.g.
  "Add a rectangle", "Connect two rectangles", "Save the image"); it is
  drawn by the `Tooltips` collector in a final pass (see the phantom-hold
  note in the Interaction model), not by `on_hover_text`.
  The Add / Line / Color / Select / Delete *tool* buttons pass an `active` flag so the
  active tool
  renders in a solid “selected” state (accent `#2563eb`, brighter on
  hover, white icon), distinct from the plain hover highlight. The rects
  come from the pure `button_rows(width)` helper — two rows, 10 px outer
  margins: row 1 (y 10–38, top right) is the three 28 px window controls
  with fixed 7 px gaps, and row 2 (y 48–76) is the seven 28×28 icon
  buttons, left-aligned with equal gaps computed from the current
  window width (shrinking to 44 px
  at the 480 px minimum width — the formula's 3 px safety clamp is
  unreachable below it); at the default 508 px it is row 1: Minimize
  400–428, Fullscreen 435–463, Close 470–498 (7 px gaps), and row 2:
  Save 10–38, Load 86.67–114.67, Add 163.33–191.33, Line 240–268,
  Color 316.67–344.67, Select 393.33–421.33, Delete 470–498
  (48.67 px gaps). The rows sit *above* the image
  (the image starts
  10 px below them); a click on a button can never fall through to a window
  drag or a resize, because `window_action_at` returns no window action over
  a button and the button's own `click_and_drag` claim handles the click.
- **File-name label (row 1 center):** the loaded or last-saved file's
  name and the saved-file format version, centered in row 1 between the
  left edge and the window controls (`file_name_label`):
  `"{name} — {version}"` (e.g. `"squares — 0.3.7"`) — plain painter text
  — the same idiom as the Save/Load status labels (12 px, gray 230, no
  layout space), drawn at the row's vertical center
  (`(ROW_TOP + ROW_1_BOTTOM) / 2` = 24). The app shell computes the text
  from `FileIo::current_file`: `None` (no successful save or load yet)
  renders the name as `"not saved"` (the version always shows, so a
  fresh session reads `"not saved — 0.3.7"`); otherwise the file name
  (last path component, lossy — `file_name_of`) plus
  `file_format_version_string()`. The full path stays reachable as a
  hover tooltip over the label (via the `Tooltips` collector — no egui
  claim at all: nothing is registered over the row-1 center). The
  version is always fully visible: the name gets the remaining budget —
  `file_label_max_width(width)` (window-controls span reserved on both
  sides, clamped to 60 px) minus the separator and the version, each
  measured in the label font — and is truncated with an ellipsis
  (`truncate_to_width`), so it can never collide with the controls at
  narrow widths.
- **Squares (SVG-only):** `struct Rectangle { id, center, size,
  route_size, color }` in SVG units (the canvas is `0..160`; the visible
  view can extend beyond it — zoom/pan — and squares may live anywhere
  in the visible image); `size` is the user-selected (base) (width,
  height) pair and `route_size` the router-given one (the automatic
  extension — `base_rect()` derives the base geometry at `center ± size
  / 2`, `rect()` the rendered one at `center ± route_size / 2`, min
  corner anchored); new objects are fixed **25×25** (`INITIAL_SIDE`)
  and snap to the 5-unit routing grid (`snap_to_grid`), every side a
  multiple of 5 with a minimum of 5 (`MIN_SIDE`). `build_screen_svg` emits one
  `<rect x y width height rx="3" fill="#rrggbb" stroke="#rrggbb"
  stroke-width="0.8"/>` per square after the grid background (render only
  — see the grid note below; later squares paint over earlier ones — SVG
  document order). The outline is the square's own fill darkened by
  30% — per channel, 30% of the full 0–255 range (e.g. `#ff7a59` →
  `#b32e0d`; `outline_color` in `svg.rs`) — and where a channel is too
  dark to be darkened it is lightened by 30% instead — the lighten
  case is Carbon Black `#1f1f1f` → `#6c6c6c`. The
  Add ghost
  and the saved-file metadata all carry the same fill-derived outline
  (a hovered square keeps its own fill — the shared hover highlight is
  drawn on top of it). Placed lines are emitted as `<path>` elements
  between the grid and the squares — below them — as the polyline
  `route_all` (the `router` module) produces: the least-bend grid route
  between the two rectangles' equally spaced connection points (on
  their topology-assigned edges (the center-line exits — see the
  Line-tool bullet), perpendicular one-step stubs at the edges, 5
  units of clearance from every rectangle, no shared grid crossing
  between lines, the lines keeping their connection spacing between
  their bend legs, dashed corridor-Z fallback when unroutable — see
  the Line-tool bullet), compressed to its corners, in the line's own
  color @ `LINE_WIDTH`; a line with a missing endpoint is skipped. With the Line tool active, the pending
  rectangle gets the pending-endpoint fill (`FILL_PENDING`) and a dashed
  preview line from it
  to the rectangle under the cursor is drawn on top — both screen aids,
  never saved. With the Add tool active, a placement preview is
  emitted after the squares — on top: a 50%-opacity (`PREVIEW_OPACITY`)
  dashed ghost `<rect>` (side `INITIAL_SIDE` — the exact size the
  click will place: `add_square_at` places the same fixed side) in the
  exact color the click will place, guiding where the
  click will land before it happens — a screen aid only, never saved
  (see the Add-tool bullet below). The square's *screen* rect is computed as
  `img_rect.min + (sq.rect().min − view.min) × (img_width / view.width())` and
  used only for the left-press hit-test (`hit_edges` against
  `interact_pos()` — center vs. a 6 px edge band, returning the edge(s)
  the pointer is near — no egui claim, no pixels, no layout space).
- **Grid background (screen aid only):** the "empty" canvas is graph paper
  generated by `grid_line_d` — minor lines every 5 SVG units (the
  routing grid step, stroke `#334155`, w 0.35), major every 50 (stroke
  `#475569`, w 0.75) — as two
  plain `<path>`s. The lines are aligned to the canvas grid (multiples of
  the step in SVG space) and span the full current view, so the pattern
  stays put and stays visible no matter where the view pans (negative view
  coordinates included). There is no base fill rect: the background is
  transparent and the panel shows through. The grid is emitted only for the
  on-screen render (`build_screen_svg`); the saved file is built by
  `build_save_svg` (squares and lines).
- **Topology (`topology` module):** *where* the endpoints sit and *which*
  lines can connect at all — the polynomial part of the connection-graph
  formulation in *Shortest Non-Crossing Walks in the Plane* (Erickson &
  Nayyeri): `plan(squares, lines)` builds the **connection graph** (a
  node per rectangle, an arc per line) with the **rotation system** of
  each node's incident arcs in the counterclockwise angular order of the
  directions to the other endpoint's center (ties by line id — reversed
  at the arc's `to` endpoint, so a collinear bundle embeds as a bigon
  chain and stays planar), decides **planarity** by tracing the faces of
  the rotation system (the dart permutation) and checking the Euler
  count `F = 2 − V + E` per connected component — non-crossing walks
  exist iff the graph is planar — and **repairs** a non-planar graph by
  dashing the first line whose removal restores planarity (or, when no
  single removal helps, the most-connected line; deterministic), so only
  the topologically involved lines go dashed. It also assigns every
  line's **exit edges** (`exit_edge` — the edge the center-to-center
  segment leaves its rectangle through; ties go to the vertical edge)
  and exposes the **slot angle** (`slot_angle` — the rotation system's
  cyclic order) and the **slot projection** (`slot_projection` — the
  boundary order of the center lines on an edge, which the connection
  points follow). The full paper algorithm (shortest
  non-crossing walks) is doubly-exponential in the hole number and is
  **not** run per preview frame — only this polynomial decision is.
- **Slot planning (`slotplan` module):** the virtual-line approach —
  *where* on each edge the endpoints sit. `clamp_slots(squares, lines,
  active)` runs the continuous planning phase: every endpoint gets a
  **slot** on its **rail** (the line through the rectangle's center,
  perpendicular to the center-to-center segment, clipped to the base
  rectangle, parameterized `t ∈ [−1, 1]`); the slots of a fan group
  (the endpoints sharing a rail line) spread in the rotation order
  around the center line's boundary crossing, each kept inside its
  **stable window** (the `t`s where the derivation still exits through
  the topology's edge). A member is placed through the **linearized
  mapping** while the group's fan band lands inside the members'
  windows; when the band leaves a window the mapping's anchor (the
  rail's center coordinate, not the crossing) is misleading — the
  member is placed through the **true exit map** instead (the boundary
  coordinate at which the slot's ray to the partner leaves the
  rectangle through the topology's edge — monotone in `t` within the
  window, `f(0) = c` exactly; a corner exit or a collapsed window,
  where no fan exists, stays coincident at `t = 0`); a **sweep** then
  resolves the conflicts —
  a real segment–segment crossing of a slot's temporary line with a
  foreign one: the slot slides to the midpoint of its nearest
  conflict-free rail interval (the critical parameters subdivide the
  rail; a rotational-sweep argument), and when no interval is free the
  escapes kick in — displacing a touching foreign line's nearer slot
  (every touching line in id order), then swinging the segment from
  its own other end. Fully
  overlapping temporary lines (a bundle on its center line) are not a
  conflict — the router separates them at the connection points. The
  **sweep is free** — a slot may slide anywhere on its rail, and the
  windows only guide the fan's placement, they are no invariant. When
  the sweep converges, two **placement refinements** run (each
  per-line all-or-nothing — an unreachable target or a final geometry
  that does not hold the targets rolls the line's moves back): the
  **edge-drift restore** (`restore_edge_crossings` — a sweep slide can
  carry an end's crossing past a corner onto a neighbouring edge, or
  onto a neighbouring facing pair the rectangle extension pinches to
  one grid step; the intended edge is the **center line's** exit edge
  (`topology::exit_edge` against the partner **center**), and the end
  moves to the nearest conflict-free `t` — an exact
  corner-rays/exit-edges scan (`stable_intervals`) — whose crossing
  lands strictly inside that edge), and the **corner nudge**
  (`nudge_corners` — an end whose crossing lands **exactly at a
  corner** moves its slot minimally — a delta ladder, +side first —
  so the crossing falls strictly inside the corner's edge with
  **fewer connection points**; a tie keeps the exit tie rule's edge).
  The
  lines are processed in line-id order (order independence); a pass
  that ends without a move and with a stuck slot left (or the sweep
  cap) fails the planning (`None` — the
  caller falls back whole-document to the pre-planning behavior).
  `clamp_slots` tries
  a fixed escalation of fan strategies — (linearized mapping, true
  exit map) × (full, half, quarter band) — and keeps the first plan
  that resolves, so the
  result stays a pure, order-independent function of the geometry and
  the ids. `derive(...)`
  turns the clamped slots into the router's input: per line the
  `(from_edge, to_edge)` pair — **where each endpoint's temporary line
  crosses the base boundary; the crossings *are* the edges** (there is
  no reference-edge invariant) — and per endpoint the crossing
  coordinate (the slot order,
  ties by the line id).
- **Routing (`router` module):** the line-routing engine — a
  `RoutingGrid` over the placeable region `[-240, 400]²` at
  `GRID_STEP = 5` (129×129 crossings) held in **byte arrays**: one byte
  per unit grid-line segment (`lines`: unroutable when either crossing
  lies inside a rectangle inflated by `CLEARANCE = 5` — the rectangle
  and its required spacing) and one per crossing (`crossings`: occupied
  by a routed line — the "no shared crossing" rule). `route_all` runs
  the whole pipeline per SVG build (also every line hit test and Line
  preview): the **topology plan** (`topology::plan` — the exit-edge
  assignment and the topologically dashed lines, on the base geometry) →
  the effective
  sizes (several lines on one edge are equally spaced — all gaps
  equal, line-to-line *and* line-to-edge, each a grid multiple — so an
  edge with `n ≥ 2` lines extends to the smallest multiple of
  `5·(n+1)` at or above its length; a lone line keeps the middle
  placement under the capacity rule: an edge of length `L` offers
  `L/5 − 1` interior connection points, overflow extends that axis to
  `5·(n+1)` — right/bottom edges extend the height, top/bottom the
  width) → the equally spaced, grid-snapped connection points **in the
  slot planning's derived order** (the temporary lines' boundary
  crossings, ties by the line id — `slot_projection` for the inactive
  lines and the planning's fallback) → the
  **corridor lines** (`corridor_targets` — the lines crossing the same
  **gap** (the same pair of opposing rectangle edges, either direction)
  stacked at the connection spacing `L/(n+1)` of the
  shorter edge, **centered in the gap**; a lone line on the
  snapped gap middle; a line on non-opposing edges or a topologically
  dashed one has no corridor; the stack direction chosen by a per-group
  simulation so every line lands on its corridor line) → the
  **routing order** (`routing_order` — each gap's lines routed
  **together** in the gap's canonical order (ungrouped lines first),
  the least-free line of a gap first (the bends of its route in the
  *empty* grid — the rectangles' keep-outs only, one A* per line; a
  gap stays contiguous, the freedom pass never splits it — the
  reported squares.svg v4: the 3→1 line whose every free route bends
  around the moved rectangle used to sort behind its own slot
  neighbour and out of the gap's block, and its stub pocket went
  dashed), then the **slot order** on its canonical edge — refined by the
  **slot-direction search** (`best_order`: each multi-line gap's run
  reversed or not, every combination evaluated with a full simulated
  pass, the one routing the most lines solid winning, ties keeping the
  base order — a function of the geometry alone, never of the creation
  order, so the plan is **order independent**: each gap's lines claim
  their block's grid together (the least-free line of a gap first — a
  line whose free route is straight has no detour room, its stub sits
  where a detour around the blocking rectangle must turn), and no
  single within-gap slot direction can be
  right for every layout — a gap whose corridor-preferred routes wall
  a slot neighbour's stub in (the reported squares.svg v2/v3) is
  searched in both directions, a gap whose lines stay near their slots
  (the earlier reported layouts) keeps the base order) → one
  A\* per line in that order (state
  `(crossing, direction)`, cost `bends × 10_000_000_000 + off-corridor
  distance × 100_000 + stub-guard hits × 200_000 + steps` — least
  bends including the stub turns, then the route hugging the line's
  corridor line — every step pays `OFF_STEP_PENALTY` times its
  distance from the corridor line, so a forced detour hugs it as
  closely as possible — but another line's **stub guard**
  (`stub_guard`) acts on two levels: its **stub crossing itself**
  (weight 2) is a **hard block** — stepping onto it would mark the
  crossing occupied and wall the neighbour line in (a walled-in stub
  goes dashed; `find_path` never routes through it, the search's own
  start/goal stubs the only carve-out — the reported elongated
  squares.svg: a route pricing the stub hit below the bends to detour
  around it walled the next line's stub in) — while the crossing one
  step **outboard** of a stub (weight 1 — the cells its route leaves
  and arrives through) stays a soft charge of `2 × OFF_STEP_PENALTY`
  per weight point, *above* the corridor preference: a riser on a
  neighbour's approach cell or stub mouth costs more than a riser a
  few units off its corridor column (the reported squares.svg v5: an
  all-solid plan existed, but the 1↔2 riser tie-broke onto its
  corridor column x = 45, which runs through the 3↔1 upper line's
  approach cell and the 3↔1 lower line's stub mouth, and the 3↔1
  upper descent tie-broke onto x = 40, stepping onto the lower line's
  stub — the guard moves the riser to x = 50, the descent follows to
  x = 45, the lower line runs underneath at x = 40, all six solid),
  and the soft charge sits *below* a bend, Manhattan heuristic
  plus a one-bend lower bound when the goal is off the state's forward
  ray — admissible, so it only prunes states that cannot beat the
  optimal route — deterministic `(f, node, dir)` tie-break), each routed line marking
  its crossings occupied; a **topologically dashed** line skips the
  search and takes the dashed fallback directly; a line without a valid
  grid route (blocked/occupied stub or no
  path) gets the dashed `fallback_points` shape too (the straight segment
  when the connection points align, otherwise the Z with both bends on
  the corridor line).
  `Document::reroute` runs the plan on every `show_svg` — it sets each
  rectangle's `route_size` from the plan's sizes (the topology's
  assignment drives the extension); the routes are derived state,
  never stored. The plan is
  **memoized** per exact document: the app queries it far more often
  than the document changes (the line hit test on every pointer move,
  the Line tool's live preview), and an unchanged document answers
  from the memo instead of re-routing.
- **Track assignment (`trackplan` module):** the predictive bend
  placement — the **repair layer** for the layouts the greedy A\*
  search cannot route solid (the reported squares.svg v0.3.4: the
  2→1 line's stub sealed between two committed legs — all 720 line
  permutations were measured dashed). `route_all` runs the A\* pass
  first; only where a line went dashed does `trackplan::predict`
  place the gap lines' bends **without any search**, in two
  all-or-nothing passes over a fresh grid: **pass 1 corridor-aimed**
  (each line takes the free candidate track nearest its corridor
  line — the centered stack's column/row), **pass 2 outward-nesting**
  (tracks in the gap's slot order from the canonical edge — the
  feasible order for dense shared edges, where the corridor stack's
  spacing overestimates the real stub spacing). A candidate is
  skipped when another line's **stub mouth** lies within the leg span
  or an **allocated track's** leg span overlaps (tracks shared only
  across disjoint spans); each polyline is **validated** against the
  grid before its crossings are committed. A pass leaving any gap
  line unplaced is discarded whole (a partial prediction would wall
  the fallback lines' routes); the predicted plan replaces the A\*
  one only where it routes **strictly fewer** lines dashed — a
  document the search routes solid keeps its plan untouched. A pure
  function of the geometry (processing order: canonical end, slot
  coordinate, line id as the collinear tie-break), so the plan is
  order independent by construction.
- **Top button rows:** two rows — `button_rows(width)` (see
  *Buttons* above): row 1 (y 10–38, top right) is Minimize x 400–428
  (28×28), Fullscreen x 435–463 (28×28), Close x 470–498 (28×28) with
  fixed 7 px gaps; row 2 (y 48–76, left-aligned) has all seven buttons
  the same 28×28 icon size — Save x 10–38, Load x 86.67–114.67,
  Add x 163.33–191.33, Line x 240–268, Color x 316.67–344.67,
  Select x 393.33–421.33, Delete x 470–498 — with 48.67 px gaps
  at the default 508 px width (44 px at the 480 px minimum width), in
  the strip above
  the image
  (the image starts at y 86).
- **Sizing & position:** `image_rect(width, height)` — 10 px margin on
  the left and right, 86 px below the two button rows, 8 px above the
  bottom border, each dimension floored at 10 px (488×370 px at the
  default 508×464 window). The image is *rectangular* and follows the
  window's shape. The image starts 10 px
  below row 2 (top edge y 86) and ends 8 px above the
  bottom border — so it never overlaps the buttons. The
  SVG region rasterized is exactly the current view (no pan margin — resvg
  renders at the SVG `width`/`height`): always at `2 ×` the image size
  (976×740 px at the default window — a 2× supersample, one ~1.5 ms resvg
  pass in a release build; ~46 ms in the unoptimized dev profile, so
  **run `cargo run --release`** for smooth drags), in every state — at
  rest and while a square is being dragged or the image is panned — so
  the image (grid and squares) looks exactly the same while dragging as
  at rest.
  (The old `MARGIN_FACTOR = 3` — 2040 px, ~200 ms per pass in the dev
  profile — made square dragging stutter and drop.)
- **Window resize (native), claim-free:** a left press in a resize band
  (8 px edges `RESIZE_EDGE_PX`, 16 px corners `RESIZE_CORNER_PX`) sends a
  one-shot `ViewportCommand::BeginResize(dir)` on the press frame —
  winit's `drag_resize_window`, i.e. X11 `_NET_WM_MOVERESIZE` / Wayland
  `xdg_toplevel.resize`, the same native interactive-resize mechanism the
  whole-window `StartDrag` uses. The press is detected from the raw primary
  pointer state (no egui claim, so it cannot go stale after a native WM
  move/resize — the “must click once before anything works” bug), and the
  band hit test is the pure `window_action_at` (unit-tested: buttons >
  bands > image > window move). Hovering a band (a plain position test,
  suppressed over the buttons) sets the matching `CursorIcon::Resize*` via
  `cursor_for_dir` (in full screen both the trigger and the cursor are
  skipped — the bands are inert, see above). Each band's
  `ResizeDirection` is resolved through the pure `resize_dir_at(panel,
  pos)` (corners win the overlap; the same
  function the tests exercise — one source of truth for band geometry).
  `main()` sets
  `with_min_inner_size([480.0, 160.0])` so the window manager clamps
  native resizes (and any future manual resize) to a size where the
  button rows still fit (row 2's gap is 44 px at the 480 px minimum —
  the formula's 3 px safety clamp is unreachable below it) and the
  image keeps 66 px.
  The image rect and button rows are width/height-adaptive
  (`image_rect` / `button_rows`), the 2× raster follows the image size,
  and the view is re-fitted to the new aspect with the zoom level
  unchanged (see *Aspect invariant*), so the texture is re-rasterized
  when the window is resized (the "raster size changes" trigger already
  covered above).
- **Dynamic viewBox (view-exact texture):** state is the `ImageView`'s
  `Document.view: egui::Rect` (top-left `min` + size) plus
  `RenderState.rendered: egui::Rect` (region the texture covers — always
  exactly the view at the moment of
  the last rasterization), `svg_texture: Option<TextureHandle>`, and
  `tex_size: egui::Vec2` (both raster dimensions). `build_screen_svg` sets the
  `viewBox` attribute and the raster
  `width`/`height`; the region rendered is the view itself. The texture is
  re-rasterized (one resvg pass — ~1.5 ms in release / ~46 ms in dev, at
  the constant 2× raster — via `egui_extras::image::load_svg_bytes_with_size` +
  `ctx.load_texture`) **only** when the view leaves the rendered region
  (a zoom-out, or a pan past its edge), when the view has zoomed *in*
  past the raster's 2× headroom (`view_past_zoom_in_headroom` — a deeper
  crop would upsample the texture and blur the image: the classic
  zoom-out → zoom-in blur), when the document changes (`content_dirty` —
  set by the Add tool, by moving/resizing a square (Select tool), by
  adding a line (Line tool), by removing a square or line (Delete tool),
  by recoloring a square or line (Color tool), or by a hover-hint
  (including the Delete/Color tool's line hover hint),
  Add-preview or Line pending/preview change), when
  the
  raster size changes (window resize), after an error, or on the first
  frame — never otherwise per frame. A zoom-in within that headroom and
  a pan inside the rendered region do not re-raster: the UV sub-rect
  crops the existing texture to the view, still a downsample (at worst
  1:1), so it stays sharp.
- **Aspect invariant (non-square image):** the view always keeps the
  image area's aspect ratio (`a = img_h / img_w`), so the scale is
  uniform — a square in SVG space renders as a square on screen (no
  distortion). `fit_view_aspect` enforces it at the top of `show_svg`
  whenever the image area's **size or shape** changed, or the view's
  aspect no longer matches the image (e.g. a freshly loaded view), using
  small size and aspect tolerances (naive inequalities would chase
  floating-point/sub-pixel noise): a resize preserves the **zoom level**
  (SVG units per pixel) — the view scales with the image size,
  `w' = w·(W'/W)`, `h' = w'·a`, center preserved — and on an
  already-fitted view it is a no-op, so it cannot cause jitter
  (unit-tested). The caller passes
  the `RenderState`'s `img_size` (previous frame's image size, stored and
  updated every frame) and the current one; a degenerate old size (first
  frame) means
  ratio 1. Then the width is clamped to `view_width_limits(a)` so
  **both** dimensions stay inside `[MIN_VIEW, MAX_VIEW]` (for `a = 1`
  exactly the legacy 20–640), and `clamp_view` keeps the view inside the
  placeable region. `clampf` is the clamp used everywhere the
  per-aspect limits are applied — it survives the crossing-bounds case
  that `f32::clamp` panics on in debug (image aspect beyond 32:1, where
  no width satisfies both dimensions' limits at once) by snapping to the
  closer bound (`x` itself when exactly halfway). `reset_view(a)`
  (double-click) gives the whole 160×160 canvas, centered on (80, 80),
  at the image aspect — exactly `0 0 160 160` for `a = 1`,
  `[-80, 0, 320, 160]` for `a = 0.5`, `[0, −80, 160, 320]` for `a = 2`.
- **Pan (right-drag):** raw `PointerState` —
  `secondary_pressed()` + `interact_pos()` inside the image rect starts
  it, `secondary_released()` stops it, and while `panning` the view translates by
  `−pointer.delta() / (img_width / view.width())` (`Rect::translate`), after
  which `clamp_view` keeps the view inside the placeable region
  `[WORLD_MIN, WORLD_MAX]²` (the `MAX_VIEW`×`MAX_VIEW` = 640×640 square
  centered on the 160×160 canvas, i.e. `[-240, 400]²`): the pan can never
  leave the region where squares can be placed, and at maximum zoom-out
  the view is pinned to exactly that region (panning is a no-op).
  (The canvas claim cannot distinguish which button dragged —
  `Response::dragged()` is button-agnostic — so the pan reads the pointer
  state directly.)
- **Square move & resize (left-drag, Select tool):** raw `PointerState`
  in `update_square_drag` (which returns early — dropping any in-flight
  grab and the hover hint — in the Add, Delete, Line and Color tools; the Line
  tool's pending endpoint / preview are *not* cleared there — `update_line`
  clears them in its own early return when the tool switches away,
  because `update_square_drag`'s early return runs every frame while the
  Line tool is active and would otherwise wipe the pending endpoint
  before the second click could commit the line). On
  `primary_pressed()`, `hit_edges` against
  `interact_pos()` (frontmost square first — reverse document order;
  band = 6 px, capped per axis at a quarter of the on-screen width/height;
  only positions inside the image rect count)
  sets the `InteractionState`'s `drag_state: Option<DragState>` (`Move { id }` or
  `Resize { id, edges, anchor, dir }`):
  - **center → move:** while the grab is held and the pointer moved,
    the drag accumulates the **un-snapped** min corner in
    `DragState::Move::min` (`min += pointer.delta() / scale`, per axis
    kept inside the visible image — the current view; if the square is
    larger than the view on an axis it stays flush with that view
    edge), and the stored square is that accumulator snapped onto the
    routing grid (`snap_to_grid` — the min corner lands on a grid
    crossing). The accumulator (not the already-snapped square) is what
    the next frame extends — re-reading the square would drop every
    sub-grid-step movement, so a slow drag would never move it
    (regression-tested);
  - **outline band → resize:** at grab time `anchor_and_dir` picks the
    anchor per axis (the side opposite the grab half) and `dir` the sign
    toward the grab side; each held frame `resize_square` rebuilds the
    active axis/axes as the anchored shape whose grabbed outline passes
    through the pointer (left/right edge: width = |dx|, top/bottom
    edge: height = |dy|, corner: both), the inactive axis untouched,
    each clamped to
    `[MIN_SIDE = 5, view limit]` and quantized to the 5-unit grid
    (`resize_square`) — the view limit is how far the anchor
    reaches toward the grab side within the current view — a square
    becomes a rectangle (or back), width and height independent.
  `primary_released()` drops the grab (after applying that frame's final
  state); `content_dirty = true` on every applied change → one re-raster.
  No egui claims are involved — the squares only exist as `<rect>`s in
  the SVG string.
- **Hover cues (screen aid only):** every frame, the frontmost square
  under the pointer — with its edges, or the grabbed square's id + edges
  while a drag is held (only over the image — the same hit-test limit as
  the press) — becomes the `InteractionState`'s `hint: Option<RectangleHint>` (the square's
  id + the edge(s) the pointer is near, all `false` = its center — the
  edges still drive move-vs-resize on press, and the rendering now
  distinguishes the cases too: center → around the square, edge(s) →
  one bar per selected edge).
  `build_screen_svg` applies it *inside the SVG* with the one shared
  hover highlight (see the `HOVER_HIGHLIGHT` consts in `svg.rs`): a
  `#808080` rect at 50% opacity, expanded by 5 screen pixels (converted
  to SVG units with the current scale) in all directions (corner radius
  5 screen px) — on top of the
  hovered `<rect>` (center) or of each selected edge (a bar straddling
  it, extended 5 px beyond both endpoints) — the square itself keeps
  its own color and its fill-derived outline @ 0.8.
  Nothing is drawn with egui, and the
  re-raster happens **only** when the hint changes (a square or edge
  transition), not per frame. The save path (`build_save_svg`) takes no
  hint — the cues are never saved. The **Delete** and **Color** tools
  compute the same hint (their `update_delete` / `update_color` set it
  from the frontmost square under the pointer, normalized to the whole
  square — `RectangleHint::whole`: these tools have no edge action, so
  the highlight is the whole-rect one even when the pointer is over an
  edge), so the user sees which square a click would remove or
  recolor; while no
  square is under the pointer, `update_delete` and `update_color` also set
  the `InteractionState`'s `line_hint: Option<u32>` (a screen aid co-owned
  by both methods — each sets it on its active path and clears it in its
  own early return (while the other owner is also inactive) and in
  `apply_load`; `clear_non_select_state` must not clear it, because both
  also run every frame while their tool is active)
  from the placed line under the cursor
  (the shared `hit_line` test): `build_screen_svg` draws the same shared
  hover highlight (see the `HOVER_HIGHLIGHT` consts) hugging that line's
  routed shape — a `#808080` stroke at 50% opacity, the line's width
  plus 5 screen px on each side (square caps and miter joins), after (on
  top of) the squares, since the lines render below them —
  while the hovered line keeps its own color @ 0.8 and so do the other
  lines. The square hint wins
  (squares are hit-tested first), and the re-raster happens only when
  the hint changes (the hover-hint idiom). The **Line** tool's
  pending endpoint is filled with the pending-endpoint highlight (the
  SVG build's `pending` flag applies `FILL_PENDING` to it — a state
  marker, not a hover case), and the dashed preview line
  from the pending rectangle to the rectangle under the cursor is drawn on
  top — both cleared when the tool switches away (the `update_line`
  early-return invariant, the same one the Add tool's ghost follows) and
  never saved.
- **Add tool (click-to-place):** `ImageView::update_add` — while `Tool::Add` is
  active, a raw `primary_pressed()` one-shot inside the image rect (the
  press frame, no egui claim — the same idiom as the Select-tool drag and
  the right-drag pan) converts the cursor's screen point to SVG units at
  the current view (`view.min + (pos − img.min) / (img.width() / view.width())`) and
  calls `add_square_at(center, color)` (the **Color** tool's selected
  color, passed with the per-frame `ToolFrame`). Before the click,
  while the pointer is over the image and no button is held,
  the `InteractionState`'s `preview` holds the ghost of
  the square the click would place — centered on the cursor, snapped to
  the routing grid, side `INITIAL_SIDE` (the exact size the click will
  place), the selected color (the same one the click will
  apply); `build_screen_svg` draws it as a
  50%-opacity dashed `<rect>` *inside the SVG*, after the squares (on
  top) — nothing is drawn with egui, and `build_save_svg` takes no
  preview, so it is never saved. A preview change sets `content_dirty`
  (one re-raster, the hover-hint idiom); the ghost is hidden while the
  button is really held (the commit frame and real holds) — the
  *phantom* hold left when the WM eats the terminating release of a
  native move/resize we started is not one: the `Window`'s
  `grab_release` state (the `GrabRelease` type in the `input` module)
  is set by `Window::move_or_resize`, and the pure gate
  `primary_really_held` (unit-tested in
  [test/input_tests.rs](../test/input_tests.rs))
  clears it once the down state recovers or a fresh press lands over the
  image — a press that cannot have initiated the native op — so the
  ghost is not dead after a window drag/resize — and it is cleared when
  the tool switches away. While Add, Delete, Line or Color is active, the
  cursor over the image is a crosshair (a plain position test, suppressed
  over the buttons
  and the resize bands — in full screen the bands are inert, so the
  crosshair covers the whole image — set in `update`).
- **Zoom:** `raw_scroll_delta.y` (wheel up → y > 0 → zoom in), the point
  under the cursor stays fixed, size clamped to the per-aspect limits
  of `view_width_limits(a)` (both dimensions inside 20–640), and
  `clamp_view` then keeps the view inside the placeable region
  `[-240, 400]²` (zooming out near a corner could otherwise push it
  outside). A zoom-out re-rasterizes immediately (the view leaves the
  rendered region); a zoom-in crops the existing texture via the UV
  sub-rect until it passes the raster's 2× headroom, where one re-raster
  at the view's own size restores the 2× supersample (one ~1.5 ms pass
  in release, constant 2× raster) — the display never upsamples the
  texture, so the image stays sharp after a zoom-out → zoom-in cycle.
- **Save:** `FileIo::save` (the `file_io` module) builds the SVG via
  `build_save_svg` —
  squares and lines, transparent background (the grid, the hover hint
  (including the Color tool's square hint and the Delete/Color tool's
  line hint) and the Line tool's pending endpoint / preview are screen
  aids and are never saved), **with the
  reconstruction
  metadata** (a `<metadata>` element right after the `<svg>` tag
  holding the JSON document from
  `svg_metadata` — `id`/`shape`/`x`/`y`/`width`/`height`/`rx`/`fill`/
  `stroke`/`stroke-width` per rectangle (the **base** geometry —
  `base_rect()`, the user-selected size at `center ± size / 2`; the
  router extension in `route_size` is derived on load, not saved),
  `from`/`to` rectangle ids and
  `color` per line, plus the format `version` (`FILE_FORMAT_VERSION` as
  `major.minor.patch` — bump it with every change: the patch component
  on every change that does not warrant a major or minor bump),
  `viewBox` and canvas size;
  all numbers are rounded to at most 2 decimals — the same precision as
  the `{:.2}` `<rect>` attributes, since the `f32 → f64` conversion would
  otherwise leak a 15-digit tail into the JSON),
  current `view` as `viewBox` (read from the `ImageView` via
  `save_inputs`), raster = 2 × the on-screen image size
  (both dimensions), and writes it
  with
  `std::fs::write`; the destination
  comes from
  `rfd::FileDialog::new().set_title("Save SVG image").set_file_name("squares.svg").save_file()`
  (`None` = user cancelled → nothing happens). Transient feedback lives in
  the `FileIo`'s `save_feedback: Option<Feedback>` (a struct with time,
  detail) and is compared against `InputState::time` — a plain `f64` in
  egui 0.29 (the `Option<f64>` at `data/input.rs:49` is
  `RawInput::time`). The dialog blocks the UI thread while open — standard
  for egui apps.
- **Load:** `FileIo::load` (the `file_io` module) opens
  `rfd::FileDialog::new().set_title("Load SVG image").set_file_name("squares.svg").pick_file()`
  (`None` = cancelled → no-op), reads the file, and parses it with
  `parse_saved_svg`: `metadata_text` extracts the `<metadata>` element
  content (the JSON written by `svg_metadata`), which serde deserializes
  into `MetaDoc`/`MetaRect`/`MetaLine` — the same structs the writer
  serializes (one schema source — and a strict one: every field is
  required, a missing or unknown field rejects the file). The
  `version` is gated first by `check_version`: it must be exactly
  `major.minor.patch` and equal to `FILE_FORMAT_VERSION` in all three
  components — files from other app versions no longer load. The other
  unused fields (`format`, `generator`, `canvas`, and per rectangle
  `shape`, `rx`, `stroke`, `stroke-width`) are read and discarded;
  `fill` is parsed by `color_from_hex` (short and long hex forms) — an
  unparseable value rejects the file (the old Platinum fallback is
  gone); rectangles with width/height ≤ 0 are still skipped
  defensively; and the saved `lines` (each `from`/`to`
  a saved rectangle id — a missing endpoint field now rejects the file)
  are remapped onto the new ids — a line whose endpoint is not among the
  kept rectangles, or a self-loop, is dropped (several lines between the
  same pair are all kept) — each line's `color` is parsed by the same
  `color_from_hex` (a missing field is rejected by the strict schema, an
  unparseable one by `remap_lines`).
  The result **replaces** the current
  image: `squares` rebuilt with ids `1..n` in document order (`next_id =
  n + 1`), `view` restored from the saved `viewBox` (required by the
  strict schema), size clamped to `MIN_VIEW`–`MAX_VIEW` and then
  `clamp_view`-ed into the placeable region (and re-fitted to the image
  area's aspect on the next frame — see *Aspect invariant*); any
  in-flight move/resize/hint/pan (including the Color tool's square
  hint and the Delete/Color tool's line hint) and the Line tool's
  pending endpoint / preview are dropped and
  `content_dirty = true` —
  the result is applied to the `ImageView` via `apply_load` (one
  re-raster). Files without a `<metadata>` element, with an empty one,
  with invalid JSON, or with a missing or mismatched `version` are
  rejected with a human-readable error. Malformed
  files are rejected, never fatal: `metadata_text` only searches for the
  closing tag after the opening one (a stray `</metadata>` earlier in the
  file cannot produce a reversed slice), and `color_from_hex` validates
  the hex digits as ASCII before slicing (a multi-byte “6-digit” value is
  rejected instead of panicking on a char boundary). Transient
  feedback lives in the `FileIo`'s `load_feedback: Option<Feedback>`
  (same pattern as `save_feedback`) — while the attempt is still fresh, a
  `Loaded`/`Failed` status appears next to the button (hover shows the
  error message for a failed attempt), then disappears. The dialog blocks the
  UI thread while open — standard for egui apps.
- **Drawing:** `egui::Image::new(&TextureHandle)` +
  `.fit_to_exact_size(img.size())` + `.uv(view sub-rect)` — egui UV and
  SVG both grow downward, so the mapping is direct (no flip).
