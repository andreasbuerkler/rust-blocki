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
(left-click a rectangle or a line), select several of them at once with
a **marquee** (a left press on empty image space with the Select,
Delete or Color tool — the group selection the three tools then act on
as a unit and **Ctrl-C** / **Ctrl-V** copy and paste), and save or load
the whole image (Save / Load buttons). Each square is a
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
    converted to SVG units at the current view), with a random side
    (16–42 SVG units) and the **Color** tool's selected color (the same
    9-color dropdown the Color button offers). The square
    appears as a new `<rect>` inside the re-rasterized image (one resvg
    pass), never as an egui widget or painter shape. While Add is active,
    the cursor over the image is a crosshair.
  - **Select** (between Color and Delete; icon: a cursor arrow; the default
    tool): the left mouse
    on the image gets the usual move/resize behavior (below) — a center
    press on a square **in the group selection** grabs the **whole
    selection** (the group moves rigid), a center press on an
    **unselected** square moves it alone and makes it the selection —
    and a left press on **empty image space** starts the **marquee**
    (rubber band) group selection (see the group-selection bullet
    below).
  - **Delete** (right of Select, at the end of row 2; icon: a trash can): a left click on the
    image
    removes the highlighted (frontmost) square under the cursor — the
    hover hint (the same screen aid as the Select tool) shows which square
    a click would remove (a deleted square also loses any lines connected
    to it); while no square is under the pointer, a placed line in empty
    image space (within 3 px of it) is highlighted the same shared way as
    the square (a transparent `#808080` `<polyline>` at 50% opacity
    following the line's routed points, widened the same 5 px on each
    side, with round caps and joins — the same
    screen aid) and a click on it
    removes it: the only way to delete a line; a click on a square or a
    line **in the group selection** removes the **whole selection**
    instead (the group delete — every selected rect with its attached
    lines and the selected lines, see the group-selection bullet
    below); a press
    in empty image space that hits neither starts the **marquee** (a
    plain click on it — press and release within 4 px — clears the
    selection instead), and the hint is cleared
    after a successful delete (square hint after a square delete, line
    hint after a line delete). While Delete is active, the cursor over the
    image is a crosshair (as with Add).
  - **Line** (right of Add, left of Color; icon: two dots joined by a
    segment): left-click a first rectangle
    to set the *pending endpoint* — filled with the pending-endpoint
    highlight (`FILL_PENDING`) — then, while hovering a *different*
    rectangle, a dashed
    preview of the line the click would commit: the candidate is routed
    through the same deterministic orthogonal router as the placed lines
    (`routing`), **once against the placed picture** (the placed lines'
    routes as frozen obstacles — `routing::route_preview`), so the
    preview shows the route the line takes in the surrounding geometry
    (it counts itself as a line, so the ports it reserves are shown);
    committing re-runs the full pipeline, so on dense scenes the exact
    corridor may shift a little; a click on it commits
    the line (its endpoints are the
    two rectangles themselves — moving either one later re-routes the
    line); clicking the pending rectangle
    again or
    on empty space cancels. Several lines between the same pair are
    allowed — each gets its own port slot on the shared
    edges, and the lines actually connected to one edge are evenly
    spaced on it (the router re-spaces the connected ports of every
    uneven edge and re-routes until the spacing is stable — rule 15
    wins where the canonical placement would violate it). The tool only
    *adds* lines — removing a placed line is the Delete tool's job. A
    new line gets the **Color** tool's currently selected
color, and the dashed preview shows it (at 50% opacity) before the
commit. Placed lines are drawn as `<polyline>` elements below the squares
in their own color and are saved with the file (the line's color is
part of the saved metadata). While Line is active, the cursor over the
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
    the pointer, the line under the cursor gets it along itself (a
    transparent round-capped line widened the same 5 px per side). A
    click on a rectangle or a line **in the group selection** recolors
    the **whole selection** instead (the group recolor — every selected
    rect and line, the selection staying, see the group-selection
    bullet below). A press
    over the open
    dropdown does nothing; a press
    in empty image space that hits neither starts the **marquee** (a
    plain click on it clears the selection instead). The 9 choices (`COLOR_CHOICES`) are the named
    palette, ordered lightest to darkest — Platinum, Vanilla Custard,
    Thistle, Muted Teal, Cool Steel, Sky Surge, Tangerine Dream, Old
    Rose and Carbon Black — every color a rectangle can have is
    selectable, the default selection is
    Platinum
    (`DEFAULT_COLOR`), and the selected color is also what new Add
    squares and new Line-tool lines get. While Color is active, the cursor over the image is a
    crosshair (as with Add, Delete and Line).
- **Move & resize squares (Select tool):** left-drag a square's
  **center** to move it; left-drag its **outline** (a 6 px band around the
  edge, per axis capped
  at a quarter of its on-screen size) to **resize** it — width and height
  change **independently** (a square becomes a rectangle and back),
  anchored at the side(s) opposite the grab point, growing or shrinking
  toward the pointer (minimum width/height 4 SVG units). A press grabs
  the frontmost square under the pointer and the grab follows the pointer
  for as long as the button is held (even if the pointer leaves the square
  or the image); release drops it. A press on a square **in the group
  selection** moves the **whole selection** as a unit instead (see the
  group-selection bullet below). **Move and resize are limited to the
  visible image (the current view), not the 160×160 canvas:** zoomed or
  panned out, a square can be moved anywhere in the visible image, and a
  resize can grow until the opposite view edge (a square larger than the
  view stays flush with the view edge). Moving/resizing re-rasterizes the
  image on the following frame (the `<rect>` in the SVG changes).
- **Group selection (marquee) and group actions:** a left press on
  **empty image space** with the **Select**, **Delete** or **Color**
  tool starts a **marquee** (rubber band): a dashed `#808080` rect at
  50% opacity — a screen aid drawn *inside the SVG* on top of
  everything, following the pointer even outside the image — from
  the press point to the current pointer. On release, every rectangle
  and every line lying **fully** inside the band (inclusive edges; a
  line counts by its routed points — an unroutable line by its
  fallback center segment) becomes the **selection** (the selected
  rect and line ids), highlighted with the same shared `#808080` 50%
  cue: the whole square for a rect, along the routed points for a
  line. A press-release pair that stayed within 4 px on both axes
  (`MARQUEE_CLICK_THRESHOLD_PX`) is a plain click on empty space —
  it **clears** the selection. The selection **persists across tool
  switches** (select with one of the three tools, act with another);
  it is cleared by a plain empty click, by the group delete and by a
  load. The three tools then act on the selection as a unit (the
  group-aware press behavior of the tool bullets above):
    - **Select:** grabbing a **selected** square (its center) moves the
      **whole group** rigidly — one clamped delta for every selected
      rect, the group's bounding box kept inside the view (an axis the
      bbox overflows stays unclamped, exactly like a single square
      larger than the view); grabbing an **unselected** square moves it
      alone and makes it the only selection. Edge/corner grabs always
      resize only that square — a resize is never a group action.
    - **Delete:** clicking a selected square or line deletes the
      **entire selection** — every selected rect (with its attached
      lines) and the selected lines — and clears the selection and
      the hover hints.
    - **Color:** clicking a selected square or line recolors the
      **entire selection** (rects and lines) to the selected color —
      the selection stays.

  Implementation: the marquee is driven by `ImageView::update_marquee`
  (raw primary-pointer state, no egui claim — `show_texture` runs it
  **before** the five tool updates, so its empty-space test sees the
  same document the tools will act on; a switch to Add or Line clears
  the band, the selection persisting), the selection math is pure
  (`select_in_rect`, `is_marquee_click`, `marquee_press_is_empty` in
  `model.rs`), the state is the `InteractionState`'s `selection` and
  `marquee` fields (`MarqueeDrag` holds the two corners in **screen**
  coordinates, so a view change mid-drag keeps the band under the
  pointer), and the aids are `ScreenAids`' `selection` and `marquee`
  fields (drawn by `build_screen_svg` after the previews — the
  marquee last, on top; the `MARQUEE_*` consts are the dash/gap/width
  in screen px, converted like the hover highlight's margin) —
  never saved (S2).
- **Copy & paste (Ctrl-C / Ctrl-V / Escape):** **Ctrl-C** copies the
  selection into the app's own clipboard: the selected rectangles and
  the lines whose **both** endpoint rectangles are selected (a
  self-contained group — a line with one endpoint outside the
  selection is not part of it); an empty selection copies nothing (the
  clipboard keeps its previous content). **Ctrl-V** arms **paste
  mode** — copying the live selection first when there is no
  clipboard; with neither a clipboard nor a selection nothing happens:
  the copied squares ghost at 50% opacity following the cursor —
  the group's bounding-box center anchored at the cursor (squares only;
  the connecting lines are re-added and re-routed after the commit).
  While pasting, the tool updates and the double-click view reset are
  **suppressed** (`show_texture` runs `update_paste` instead of the
  marquee and the five tool updates — pan and zoom stay live, so
  the ghost survives a view change), and a left click inside the image
  **commits**: the group is re-added with fresh contiguous ids at the
  ghost position (the same bbox-center-on-cursor anchor), its
  connecting lines re-added between the pasted rects, and the pasted
  group becomes the selection. A press **outside** the image does
  nothing (paste mode stays armed); **Escape** cancels — the
  clipboard is kept, so a further Ctrl-V re-arms it; a load cancels
  paste mode but keeps the clipboard (its data is id-independent —
  a paste always re-issues fresh ids). The key detection is the pure
  `app::clipboard_keys` (unit-tested in `test/app_tests.rs`), read in
  `App::update` before the panel closure (which borrows `self`
  mutably). It must handle the **egui-winit clipboard-shortcut
  gotcha**: egui-winit converts the Ctrl+C / Ctrl+V key *presses* into
  the platform events `Event::Copy` / `Event::Paste` and **swallows the
  raw presses** (only the key *releases* arrive as raw `Event::Key`),
  so a plain `key_pressed(C/V)` never fires — and an empty *system*
  clipboard suppresses `Event::Paste` entirely (the app's clipboard is
  independent of the system one). `clipboard_keys` therefore takes the
  platform events first, then falls back to the raw press (the
  non-intercepted / modifier-lag path) and the raw **release** with the
  command modifier (the empty-system-clipboard hole — the release
  always survives the interception); the dispatch is idempotent, so a
  tap lighting two layers merely re-arms. There are **no text widgets
  anywhere in the app**, so handling these is safe — the **system
  clipboard is untouched**: the "clipboard" is the app's own
  `document::Clipboard`. The paste ghost is a screen aid
  (`ScreenAids.paste_ghost` — one translucent rect per copied square,
  solid stroke, after the placed squares), never saved (S2).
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
  line under the cursor gets it
  **along the line's routed points** — a transparent round-capped
  `#808080` `<polyline>` at 50% opacity, widened by the same 5-px
  margin on each side (drawn after the squares, since the lines
  render below them; the line keeps its own color and width); the
  **Line** tool fills its pending endpoint with the pending-endpoint
  highlight (`FILL_PENDING`) — a state marker, not a hover case — plus a
  dashed preview line to the rectangle under the cursor. The
  group-selection aids join the same family: every **selected** square
  carries the shared highlight around the **whole** square and every
  selected line along its routed points (the selection highlight), the
  Select/Delete/Color marquee draws a dashed `#808080` 50% band, and
  the paste mode a translucent rect per copied square. The highlight
  (and with it every cue — S2) is a screen aid only: it is **not**
  saved with the file.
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
  `FILE_FORMAT_VERSION`, the crate `version` in Cargo.toml — the
  single source of truth), the `viewBox` and canvas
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
  The loader only accepts files saved by this app at a compatible
  format version: the metadata's `version` must match `FILE_FORMAT_VERSION`
  in its **major and minor** components — the patch is ignored, so files
  from another patch of the same major.minor still load — and the metadata
  schema is strict — every field is required, a rectangle's `fill` and a
  line's `color` must be parseable `#rrggbb` colors (any violation rejects
  the file, the error shown in the `Failed` status); a line whose endpoint
  id does not reference one of the file's rectangles, or a self-loop,
  is dropped. Files without usable app metadata are rejected as well —
  the app no longer loads files from another major or minor version.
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
  recolors the rectangle or line under the cursor; while paste mode is
  armed the reset is suppressed — the commit click must not also
  reset the view, see *Copy & paste* above) resets the view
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
content dirty); a click on a target **in the group selection** acts on
the **whole selection** instead (Delete's group delete, Color's group
recolor — see *Group selection (marquee) and group actions* above),
and a press in empty image space that hits neither — or over
the open dropdown — does nothing as a tool action: Delete and Color
hand it to the marquee). Both drags read `pressed`/`released` + `interact_pos()` +
`delta()` from `InputState::pointer`, so:

- a left press over a square grabs it (frontmost wins — later squares paint
  over earlier ones in the SVG): a press in the square's **center** grabs
  it for a **move** (follows the pointer delta — the **whole selected
  group** when the square is in the selection, the single square
  otherwise, which the press also makes the selection), a press in its
  **outline
  band** grabs it for a **resize** (the anchored shape extends toward
  the pointer — see *Square move & resize (left-drag)* below); the grab
  follows the pointer for as long as the button is held (even if the
  pointer leaves the square or the image), and is dropped on release.
  The hit test itself is limited to the image rect, so a square bigger
  than the current view cannot be grabbed from over the button rows or the
  margins (its on-screen rect alone would also cover them);
- a left press on **empty image space** with Select/Delete/Color
  starts the **marquee** — the band follows the pointer until
  release, which builds the group selection from everything fully
  inside it (a plain press-release clears the selection); while paste
  mode is armed the press instead commits the paste (see *Copy & paste*
  above);
- a right press over the image starts the pan; it continues while the
  button is held, even if the pointer leaves the image (drag-capture-like).

The **marquee** (`update_marquee`) and the **paste-mode** interaction
(`update_paste` — the Ctrl-V ghost and its commit click) register no
claims either: both are driven from the raw primary-pointer state, like
the square drag and the pan. The selection highlight, the marquee band
and the paste ghost are **screen aids** drawn inside the SVG by
`build_screen_svg` (the `ScreenAids` `selection`/`marquee`/
`paste_ghost` fields) — never saved with the file (S2), like every
other cue.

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
  window width (also reserving the 160 px hover-readout strip on the
  right of the row — see the label below; shrinking to 17.33 px
  at the 480 px minimum width — the formula's 3 px safety clamp is
  unreachable below it); at the default 508 px it is row 1: Minimize
  400–428, Fullscreen 435–463, Close 470–498 (7 px gaps), and row 2:
  Save 10–38, Load 60–88, Add 110–138, Line 160–188, Color 210–238,
  Select 260–288, Delete 310–338 (22 px gaps), the hover label's strip
  338–498. The rows sit *above* the image
  (the image starts
  10 px below them); a click on a button can never fall through to a window
  drag or a resize, because `window_action_at` returns no window action over
  a button and the button's own `click_and_drag` claim handles the click.
- **File-name label (row 1 center):** the loaded or last-saved file's
  name and the saved-file format version, centered in row 1 between the
  left edge and the window controls (`file_name_label`):
  `"{name} — {version}"` (e.g. `"squares — <version>"`, the version
  being the crate `version` from Cargo.toml — the single source of
  truth) — plain painter text
  — the same idiom as the Save/Load status labels (12 px, gray 230, no
  layout space), drawn at the row's vertical center
  (`(ROW_TOP + ROW_1_BOTTOM) / 2` = 24). The app shell computes the text
  from `FileIo::current_file`: `None` (no successful save or load yet)
  renders the name as `"not saved"` (the version always shows, so a
  fresh session reads `"not saved — <version>"`); otherwise the file name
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
- **Hover readout (row 2, right of the Delete button):** a live text
  field showing the cursor's position in the image and what it is over
  (`hover_label`): `"rect=1 x=10 y=65"` while the cursor is over
  rectangle 1, `"line=2 x=10 y=65"` over line 2 (the square wins over
  the line — the same precedence the tools' hover hints use), `"x=10
  y=65"` over empty image space; nothing while the cursor is off the
  image (or over the open Color dropdown). The coordinates are the
  cursor's **SVG-units** position (the canvas coordinate system, the
  file format's 2-decimal precision with trailing zeros trimmed —
  `hover_label_text`), recomputed every frame whatever the active tool
  (`ImageView::update_hover_readout` — the tools' own hints stay
  tool-owned). Drawn as plain painter text — the same idiom as the
  Save/Load status labels (12 px, gray 230, no layout space) —
  **right-aligned**: the text's right edge sits on the right margin, in
  the 160 px strip (`HOVER_LABEL_WIDTH`) `button_rows` reserves on the
  right of row 2, truncated with an ellipsis so it never reaches past
  the 6 px gap right of Delete (the buttons never wiggle while the text
  changes). Never part of the SVG, never saved.
- **Squares (SVG-only):** `struct Rectangle { id, center, size, color }` in
  SVG units (the canvas is `0..160`; the visible view can extend beyond
  it — zoom/pan — and squares may live anywhere in the visible image);
  `size` is the (width, height) pair — new objects start as equal-sized
  squares inside the canvas. `build_screen_svg` emits one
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
  drawn on top of it). Placed lines are emitted as `<polyline>` elements between
  the grid and the squares — below them — as the deterministic
  orthogonal route the `routing` module computes (ports on all four
  edges of both endpoint rectangles, perpendicular exits, 90° bends,
  5-unit clearances to rectangle edges — and no bend within 5 units of
  any rectangle edge — the path **simple** (rule 16: a route never
  crosses or touches itself, its own stubs included — the hard
  constraint the A* search and every validator enforce), 5-unit
  clearances between lines that do not belong to the same bundle
  (rule 5's same-bundle exemption: mates sharing a `(rectangle,
  edge)` exit keep rule 15's bundle spacing and rule 4's
  no-touching floor only), the lines
  connected to one edge evenly spaced on it (rule 12 — a hard rule, the
  dashed fallback of rule 11 on an edge whose canonical placement rule
  15 blocks), the returned arrangement the best the router finds —
  canonical spacing first, then fewer dashed lines, then fewer rule-15
  departures (`rule15_departures_of`: among the equal canonical
  fully-routed pictures, the bundle-keeping one wins — the acceptance
  mirrors the keeping-first routing), then shorter length. The lines
  route one by one in the canonical geometry order, and a line that
  comes back unroutable — or routes with a rule-15 departure — is
  **recovered by rip-up**: the router identifies the already-routed
  line walling it in (the blocker, ranked geometry-first within a
  bounded probe budget) and **undoes the routing down to it, swaps the
  two lines in the routing order and resumes** (bounded, deterministic;
  the routing-order artifact recovered, rule 11 — the promoted lines
  are the geometry's own, rule 10); the result with the fewest dashed
  lines stands. A **canonicalization** phase (only when the best is
  non-canonical or dep-carrying) re-spaces the connected ports of
  every uneven edge and re-routes until the spacing is stable — a
  bounded fixed point, pinned rounds breaking the cycles — and when
  the dynamics still struggle — the best carries dashed lines, is
  non-canonical, or still carries a rule-15 departure (the dep-aware
  trigger: a dep-free arrangement may sit behind a non-greedy
  re-pinning the dynamics never reach) — a bounded deterministic
  **dep-removal repair** re-pins the
  contested port groups **and the departing lines themselves** (a
  departure couples lines that may share no port group in the base),
  its budget sliced per pair so a pair whose dep-free re-pinning sits
  deep in its candidate order cannot starve the pairs carrying one at
  the front, and its stop rule keeps scanning while the
  best still carries a departure (the first improving re-pinning in
  bound order may reduce the departures without clearing them), until
  the dep-free fully-routed arrangement surfaces or the bound ends
  (the tail is kept because departure-driven swaps alone could not
  clear every departure — measured).
  When a departure still stands after that pass and the best is fully
  routed, a **second pass** re-runs the repair from the dep picture's
  **own** choices — the configuration the dep lives in (the first pass
  re-pins from the length-ranked fully-routed candidate, which can be
  a *different* configuration whose re-pinnings of the departing pair
  reach no dep-free candidate at all) — **dep-pairs only**, the
  departing pairs as the second pass's sole pairs, on their **own
  budget** covering the full 255-candidate re-pinning space of one pair
  instead of a slice starved by the endpoint-sharing pairs (a
  departing pair's dep-free re-pinning can sit past rank 64), with only
  the dep-standing scenes paying it; a
  canonical best the dynamics settled on cleanly and departure-free
  gets no repair, the deeper search being reserved for the scenes
  that signal they struggled,
  and within a parallel bundle (rule 15 — two or more lines sharing a
  `(rectangle, edge)`; a lone line is no bundle) **every coupled
  neighbouring pair** of bends is judged by the strengthened verdict:
  the pair is read in **every coupling frame** (each shared
  `(rectangle, edge)` where the two lines' ports are neighbours; the
  frame walks out of that exit — the reading is invariant under the
  stored walk direction) and the worst reading wins. Each frame reads
  a **facing distance**: the rule's own measurement — both after-runs
  parallel and the twins turning into the same frame direction, the
  perpendicular distance between them — or, for the staggered
  staircase, the **band read**: the earlier bend's frame after-run
  against the later bend's frame incoming run, parallel and
  overlapping over a positive length. The facing must stay at one of
  the pair's bundle spacings (the two lines' port distances on the
  shared `(rectangle, edge)`s where their ports are neighbours; after
  a bend the spacing may change to another connected bundle's, even a
  smaller one — the transfer) — outcome 1, the bundle kept — or grow
  beyond every one of them (the lines leave the bundle — outcome 2,
  which survives only when no bundle-keeping route exists at all: the
  keeping-first search tries the 0-split routes first and their result
  wins even when longer — rule 15 outranks rule 7/13 — and only when
  no keeping route exists does it minimise the bundle splits); a
  facing **compressed below the narrowest spacing — including the
  collinear case — is illegal** (the hard band rule), as is one
  strictly between two spacings, and the rule wins over rule 8's
  centering — it never slides into a compression or a departure the
  route did not have. The exemptions are read per facing, not
  blanket: non-parallel after-runs (rules 5/6 govern their distance)
  and the frame degeneracy guard (the two bends' frame incoming runs
  essentially coincident — within the coincidence epsilon, a
  degenerate frame rather than a readable facing; the threshold used
  to be the line clearance, but same-bundle lines may sit that close
  — rule 5 exempts them and rule 15's spacing governs; read in the
  frame, the guard no longer hides a compression) leave
  the pair alone. The departure count (`rule15_departures_of`) counts
  the outcome-2 **and** the illegal pairs — a conservative signal, so
  a picture the strengthened rule rejects never reads as dep-free —
  and the acceptance sweep's bar follows it: rect 3's 2296-step
  placement grid must be rule-15-clean, fully routable, every route
  **simple** (rule 16) and
  **departure-free** everywhere — the "forced-departure" set the
  v0.3.18 sweep characterized turned out to be entirely a search
  artifact (the dep-standing second pass of the repair recovers every
  one of them; none is geometry-forced), so the sweep is the
  dep-free acceptance (re-verified dep-free under the rip-up
  pipeline),
  the
  shortest feasible
  path — the 5-unit minimum bend distance is soft and never lengthens
  a route — fewest bends among the equal-length ties (the candidate
   grid carries the **rule-15 pinned columns and rows** — the
   perpendicular-axis coordinates at the routed bends' after-offsets
   ± the shared exits' port spacings — so the corner routes the
   spacing enforces are reachable),
   deterministic
  and a pure function of the geometry: independent of the order in
  which the lines are routed, of the line ids, of the lines'
  directions, of the colors and of the **other line clusters** (rule
  10 — the router canonicalizes each line's direction and the output
  keeps the canonical orientation; the scene splits into its
  line-connected components, each routed alone against the obstacle
  set — every rect's clearance zone and the earlier components' routes
  — so a far-away cluster never re-routes another's lines) — and of
  the sub-precision accumulation of a drag: the
  router first quantizes every square onto the grid precision the file
  format stores (2 decimals — the exact geometry a load rebuilds from
  the saved file), so the picture on screen is the picture the save
  file describes and a reload shows it identically at every placement
  —
  see the `routing` module and the routing rules in
  [REQUIREMENTS.md](REQUIREMENTS.md)),
  in the line's own color @
  `LINE_WIDTH`; a line with a missing endpoint is skipped, and an
  **unroutable** line falls back to a dashed straight `<line>` between
  the two rectangle centers. With the Line tool active, the pending
  rectangle gets the pending-endpoint fill (`FILL_PENDING`) and a dashed
  preview of the candidate line (routed through the same router, drawn
  on top) is shown — both screen aids,
  never saved. With the Add tool active, a placement preview is
  emitted after the squares — on top: a 50%-opacity (`PREVIEW_OPACITY`)
  dashed ghost `<rect>` (side `next_square_side` — the exact size the
  click will place: pre-rolled, consumed and re-rolled by
  `add_square_at`) in the exact color the click will place, guiding where the
  click will land before it happens — a screen aid only, never saved
  (see the Add-tool bullet below). The group-selection aids follow, in
  draw order: the **selection** highlights (the shared cue around every
  selected square, along every selected line's routed points), the
  **paste ghosts** (one translucent rect per copied square) and the
  **marquee** last, on top of everything (see the group-selection and
  copy/paste bullets above) — all screen aids, never saved. The
  square's *screen* rect is computed as
  `img_rect.min + (sq.rect().min − view.min) × (img_width / view.width())` and
  used only for the left-press hit-test (`hit_edges` against
  `interact_pos()` — center vs. a 6 px edge band, returning the edge(s)
  the pointer is near — no egui claim, no pixels, no layout space).
- **Routing runs on its own thread (the UI never blocks):** the
  whole-document routing described above executes on a **dedicated worker
  thread** (`routing/worker.rs` — spawned on the app's first frame), not
  on the UI thread. The per-frame pump (`ImageView::pump_routing`, at the
  top of `show_svg`) adopts the finished results and requests a routing
  of the current geometry whenever the adopted routes are stale and the
  worker is idle (stop-and-wait — at most one job at a time; the request
  carries owned clones of the scene). While a re-route is in flight the
  picture keeps the **last finished** routes (stale-then-snap: the lines
  keep drawing their previous routes — geometrically stale for the
  duration — instead of freezing the UI), and a line added or re-numbered
  mid-flight draws the rule-11 dashed fallback until the worker's next
  result covers it. Results are identity-checked: a **load** bumps the
  epoch (a pre-load job's result is discarded when it arrives — the fresh
  ids 1..n could otherwise collide with the old ones), and a dead worker
  is respawned, never downgraded to blocking routing. The routing itself
  is **unchanged** — the same pure function of the quantized geometry,
  bit-identical on the worker thread (the anti-drift tests pin it). The
  Line tool's cheap placement preview (`route_preview` — the candidate
  line routed once against the placed picture) stays synchronous, as
  does a save whose adopted routing is stale: the save otherwise rides
  the adopted result when its key matches the current geometry (zero
  routing work on the save — the steady state).
- **Grid background (screen aid only):** the "empty" canvas is graph paper
  generated by `grid_line_d` — minor lines every 10 SVG units (stroke
  `#334155`, w 0.35), major every 50 (stroke `#475569`, w 0.75) — as two
  plain `<path>`s. The lines are aligned to the canvas grid (multiples of
  the step in SVG space) and span the full current view, so the pattern
  stays put and stays visible no matter where the view pans (negative view
  coordinates included). There is no base fill rect: the background is
  transparent and the panel shows through. The grid is emitted only for the
  on-screen render (`build_screen_svg`); the saved file is built by
  `build_save_svg` (squares and lines).
- **Randomness:** a tiny xorshift64* RNG seeded from `SystemTime` (no
  dependency; the state and the roll methods live in `AddState`, the
  Add-roll part of the `document` module);
  `Document::add_square_at(center, color)` picks a random side 16–42 (new
  objects are squares) — the color is the **Color** tool's selected
  color (passed in, not rolled) and the **position is the cursor
  position** (Add tool click, converted to SVG units at the current view),
  not random.
- **Top button rows:** two rows — `button_rows(width)` (see
  *Buttons* above): row 1 (y 10–38, top right) is Minimize x 400–428
  (28×28), Fullscreen x 435–463 (28×28), Close x 470–498 (28×28) with
  fixed 7 px gaps; row 2 (y 48–76, left-aligned) has all seven buttons
  the same 28×28 icon size — Save x 10–38, Load x 60–88,
  Add x 110–138, Line x 160–188, Color x 210–238,
  Select x 260–288, Delete x 310–338 — with 22 px gaps
  at the default 508 px width (17.33 px at the 480 px minimum width),
  plus the 160 px hover-readout strip (x 338–498) the row reserves on
  the right (`HOVER_LABEL_WIDTH` — `hover_label` draws the cursor's
  readout in it), in the strip above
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
  button rows still fit (row 2's gap is 17.33 px at the 480 px minimum —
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
  by recoloring a square or line (Color tool), by a group delete or
  group recolor, or by a hover-hint
  (including the Delete/Color tool's line hover hint),
  Add-preview, Line pending/preview, selection, marquee or
  paste-ghost change), when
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
    `sq.center += pointer.delta() / scale` (per axis kept inside the
    visible image — the current view; if the square is larger than the
    view on an axis it stays flush with that view edge);
  - **outline band → resize:** at grab time `anchor_and_dir` picks the
    anchor per axis (the side opposite the grab half) and `dir` the sign
    toward the grab side; each held frame `resize_square` rebuilds the
    active axis/axes as the anchored shape whose grabbed outline passes
    through the pointer (left/right edge: width = |dx|, top/bottom
    edge: height = |dy|, corner: both), the inactive axis untouched,
    each clamped to
    `[MIN_SIDE = 4, view limit]` — the view limit is how far the anchor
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
  (the shared `hit_line` test): `build_screen_svg` draws the shared
  hover highlight (see the `HOVER_HIGHLIGHT` consts) **along** that line
  — a transparent `#808080` `<polyline>` at 50% opacity following the
  line's routed points, stroke width `2 × HOVER_HIGHLIGHT_MARGIN_PX` (the
  same 5-px margin per side as the square highlight, converted to SVG
  units) with round caps, after (on top of)
  the squares, since the
  lines render below them —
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
  the square the click would place — centered on the cursor, side
  `next_square_side`, the selected color (the same one the click will
  apply): `add_square_at` places exactly
  `next_square_side` and rolls a fresh one; `build_screen_svg` draws it as a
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
  line hint), the Line tool's pending endpoint / preview, the
  group-selection highlight, the marquee band and the paste ghosts are
  screen aids and are never saved), **with the
  reconstruction
  metadata** (a `<metadata>` element right after the `<svg>` tag
  holding the JSON document from
  `svg_metadata` — `id`/`shape`/`x`/`y`/`width`/`height`/`rx`/`fill`/
  `stroke`/`stroke-width` per rectangle, `from`/`to` rectangle ids and
  `color` per line, plus the format `version` (`FILE_FORMAT_VERSION` —
  the crate `version` in Cargo.toml, the single source of truth — as
  `major.minor.patch`; bump it in Cargo.toml with every change: the
  patch component, the minor component when something in the saved file
  changes, the major component only on user request),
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
  `major.minor.patch` and equal to `FILE_FORMAT_VERSION` in its major
  and minor components (the patch is ignored — files from another patch
  of the same major.minor still load) — files from another major or
  minor no longer load. The other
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
  hint and the Delete/Color tool's line hint), the Line tool's
  pending endpoint / preview, the group selection and the held marquee
  are dropped, and paste mode is cancelled — the **clipboard
  survives** (its data is id-independent, see *Copy & paste* above) —
  and `content_dirty = true` —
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
