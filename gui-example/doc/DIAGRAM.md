```mermaid
classDiagram
    class image_view_ImageView {
        +clear_non_select_state() void
        +update_square_drag(ui: Ui, img_rect: Rect, tool: Tool) void
        +apply_drag_frame(frame: &PointerFrame, img_rect: Rect) void
        +start_grab(frame: &PointerFrame, img_rect: Rect) void
        +update_square_hint(frame: &PointerFrame, img_rect: Rect) void
        +update_add(ui: Ui, img_rect: Rect, tool: Tool, grab: &mut GrabRelease, color: Color32) void
        +clear_line_hint() void
        +update_delete(ui: Ui, img_rect: Rect, tool: Tool) void
        +update_line(ui: Ui, img_rect: Rect, tool: Tool, color: Color32) void
        +update_color(ui: Ui, img_rect: Rect, tool: Tool, color_tool: image_view_ColorTool) void
        +hit_line(pos: Pos2, img_rect: Rect) Option~u32~
        +update_tool_cursor(ui: Ui, panel: Rect, img_rect: Rect, buttons: Rect], bands_active: bool, tool: Tool) void
    }
    class image_view_ColorTool {
        +color: Color32
        +menu: Option~egui::Rect~
    }
    class image_view_ToolFrame~'a~ {
        +tool: Tool
        +grab: &'a mut GrabRelease
        +color_tool: image_view_ColorTool
    }
    class image_view_RenderState {
        -rendered: Rect
        -tex_size: Vec2
        -img_size: Vec2
        -svg_texture: Option~egui::TextureHandle~
        -svg_error: Option~String~
        -content_dirty: bool
    }
    class image_view_InteractionState {
        -panning: bool
        -drag_state: Option~DragState~
        -hint: Option~RectangleHint~
        -line_hint: Option~u32~
        -preview: Option~Rectangle~
        -line_pending: Option~u32~
        -line_preview: Option~(u32, u32, egui::Color32)~
    }
    class image_view_ImageView {
        -doc: Document
        -render: image_view_RenderState
        -interaction: image_view_InteractionState
        +new() Self
        +show_svg(ui: Ui, img: Rect, tool_frame: image_view_ToolFrame~'_~) void
        +fit_view(img: Rect) f32
        +reraster_if_needed(ui: Ui, raster: Vec2) void
        +show_texture(ui: Ui, texture: TextureHandle, img: Rect, aspect: f32, tool_frame: image_view_ToolFrame~'_~) void
        +update_zoom(ui: Ui, canvas: Response, img_rect: Rect, aspect: f32) void
        +reset_view_on_double_click(canvas: Response, aspect: f32, tool: Tool) void
        +update_pan(ui: Ui, img_rect: Rect) void
        +save_inputs() Vec2)
        +apply_load(squares: Vec~Rectangle~, lines: Vec~Line~, view: Rect) void
    }
    class Rail {
        -center: Pos2
        -dir: Vec2
        -half: f32
        +point(t: f32) Pos2
    }
    class Slot {
        -rail: Rail
        -t: f32
        +point() Pos2
    }
    class End {
        -rect: usize
        -other: Pos2
    }
    class Derived {
        -assign: Vec~Option<[usize; 2]>~
        -pos: Vec~[Option<f32>; 2]~
    }
    class ScreenAids {
        -hint: Option~RectangleHint~
        -line_hint: Option~u32~
        -preview: Option~Rectangle~
        -pending: Option~u32~
        -preview_line: Option~(u32, u32, egui::Color32)~
    }
    class BuildOptions~'a~ {
        -with_grid: bool
        -with_metadata: bool
        -lines: &'a [Line]
        -hint: Option~RectangleHint~
        -line_hint: Option~u32~
        -preview: Option~Rectangle~
        -pending: Option~u32~
        -preview_line: Option~(u32, u32, egui::Color32)~
        +screen(aids: ScreenAids, lines: &'a [Line]) Self
        +save(lines: &'a [Line]) Self
    }
    class GapLine {
        -id: u32
        -canon_end: (f32, f32, usize)
        -canon_coord: f32
        -vertical: bool
        -canon_axis: f32
        -outward: f32
        -far_axis: f32
        -ideal: Option~f32~
        -from_pos: Pos2
        -from_stub: usize
        -to_pos: Pos2
        -to_stub: usize
    }
    class StubMouth {
        -node: usize
        -line: u32
    }
    class Feedback {
        +time: f64
        +ok: bool
        +detail: Option~String~
        +success(time: f64) Self
        +failure(time: f64, detail: impl Into~String~) Self
        +label(feedback: &Option~Feedback~, now: f64, success_label: &str, default_hover: &str) (Option~String~
    }
    class RoutingGrid {
        -lines: Vec~u8~
        -crossings: Vec~u8~
        -blocked: Vec~u8~
        -g: Vec~i64~
        -parent: Vec~u32~
        -stamp: Vec~u32~
        -stamp_gen: u32
        +new(rects: Rect]) Self
        +fresh() Self
        +reset(rects: Rect]) void
        +is_free(node: usize) bool
        +node_pos(node: usize) Pos2
        +mark(path: &[usize]) void
        +segment_free(from: usize, dir: usize) Option~usize~
        +neighbor(from: usize, dir: usize) Option~usize~
        +guard_hit(guard: &[(usize, i64)], node: usize) i64
        +find_path(start: usize, goal: usize, start_dir: usize, goal_dir: usize, corridor: Option~(bool, f32)~, guard: &[(usize, i64)]) Option~Vec<usize>~
    }
    class Item {
        -rev_f: Reverse~i64~
        -node: u32
        -dir: u8
    }
    class Drop {
        +drop() void
    }
    class Assign {
        -from_edge: usize
        -to_edge: usize
    }
    class RoutePlan {
        -shapes: HashMap~u32, LineShape~
        -sizes: Vec~egui::Vec2~
        +shape_of(line: &Line) Option~&LineShape~
        +sizes() Vec2]
    }
    class Conn {
        -pos: Pos2
        -stub: Option~usize~
    }
    class RouteMemo {
        -squares: Vec~Rectangle~
        -lines: Vec~Line~
        -plan: RoutePlan
    }
    class Rectangle {
        -id: u32
        -center: Pos2
        -size: Vec2
        -route_size: Vec2
        -color: Color32
        +base_rect() Rect
        +rect() Rect
    }
    class LineShape {
        -points: Vec~egui::Pos2~
        -dashed: bool
    }
    class Line {
        -id: u32
        -from: u32
        -to: u32
        -color: Color32
    }
    class Edges {
        -left: bool
        -right: bool
        -top: bool
        -bottom: bool
        +is_edge(self) bool
        +resizes_width(self) bool
        +resizes_height(self) bool
    }
    class RectangleHint {
        -id: u32
        -edges: Edges
        +whole(self) Self
    }
    class DragState {
        +hint(self) RectangleHint
    }
    class App {
        -window: Window
        -buttons: Buttons
        -image: image_view_ImageView
        -io: FileIo
        +new(_cc: CreationContext~'_~) Self
        +clear_color(_visuals: Visuals) [f32; 4]
        +update(ctx: Context, _frame: Frame) void
    }
    class ButtonRects {
        -save: Rect
        -load: Rect
        -add: Rect
        -line: Rect
        -color: Rect
        -select: Rect
        -delete: Rect
        -minimize: Rect
        -fullscreen: Rect
        -close: Rect
        +all() Rect; ROW_1_BUTTONS + ROW_2_BUTTONS]
    }
    class Tooltips {
        -width: f32
        -items: Vec~(egui::Rect, String)~
        +new(width: f32) Self
        +add(rect: Rect, text: impl Into~String~) void
        +draw(self, ui: Ui) void
    }
    class Buttons {
        -tool: Tool
        -color: Color32
        -color_menu_open: bool
        +new() Self
        +tool() Tool
        +color() Color32
        +color_menu_open() bool
        +tool_buttons(ui: Ui, rows: ButtonRects, tips: &mut Tooltips) void
        +color_menu(ui: Ui, color_rect: Rect) void
        +color_menu_rect(color_rect: Rect, width: f32) Rect
        +save_load_buttons(ui: Ui, save: Rect, Option~&str~, load: Rect, Option~&str~, tips: &mut Tooltips) Option~IoAction~
    }
    class FileIo {
        -save_feedback: Option~Feedback~
        -load_feedback: Option~Feedback~
        -current_file: Option~std::path::PathBuf~
        +new() Self
        +save(ctx: Context, view: &ImageView) void
        +load(ctx: Context, view: &mut ImageView) void
        +save_feedback() &Option~Feedback~
        +load_feedback() &Option~Feedback~
        +current_file() Option~&std::path::Path~
    }
    class MetaDoc {
        -format: String
        -version: String
        -generator: String
        -view_box: [f64; 4]
        -canvas: MetaCanvas
        -rectangles: Vec~MetaRect~
        -lines: Vec~MetaLine~
    }
    class MetaCanvas {
        -width: f64
        -height: f64
    }
    class MetaLine {
        -from: u32
        -to: u32
        -color: String
    }
    class MetaRect {
        -id: u32
        -shape: String
        -x: f64
        -y: f64
        -width: f64
        -height: f64
        -rx: f64
        -fill: String
        -stroke: String
        -stroke_width: f64
    }
    class Window {
        -grab_release: GrabRelease
        +new() Self
        +grab_release_mut() &mut GrabRelease
        +move_or_resize(ctx: Context, ui: Ui, panel: Rect, img_rect: Rect, buttons: Rect]) void
        +update_band_cursor(ui: Ui, panel: Rect, buttons: Rect]) void
        +close_button(ctx: Context, ui: Ui, close_rect: Rect, tips: &mut Tooltips) void
        +minimize_button(ctx: Context, ui: Ui, min_rect: Rect, tips: &mut Tooltips) void
        +full_screen_button(ctx: Context, ui: Ui, full_rect: Rect, tips: &mut Tooltips) void
        +is_full_screen(ctx: Context) bool
        +toggle_full_screen(ctx: Context) void
    }
    class Topo {
        -assign: Vec~Option<[usize; 2]>~
        -dashed: Vec~bool~
    }
    class PointerFrame {
        -primary_pressed: bool
        -primary_released: bool
        -primary_down: bool
        -secondary_pressed: bool
        -secondary_released: bool
        -pos: Option~egui::Pos2~
        -delta: Vec2
        +snapshot(ui: Ui) Self
    }
    class GrabRelease {
        -lost: bool
        +mark_lost() void
        +ghost_gate(down: bool, pressed_over_image: bool) bool
    }
    class AddState {
        -next_id: u32
        -next_line_id: u32
        +new() Self
    }
    class Document {
        -squares: Vec~Rectangle~
        -lines: Vec~Line~
        -view: Rect
        -add: AddState
        +new() Self
        +add_square_at(center: Pos2, color: Color32) void
        +add_line(from: u32, to: u32, color: Color32) bool
        +reroute() void
        +set_square_color(id: u32, color: Color32) bool
        +set_line_color(id: u32, color: Color32) bool
        +remove_line(id: u32) bool
        +remove_lines_for_rect(id: u32) void
    }
    image_view_ToolFrame --> image_view_ColorTool
    image_view_InteractionState --> DragState
    image_view_InteractionState --> RectangleHint
    image_view_InteractionState --> Rectangle
    image_view_ImageView --> Document
    image_view_ImageView --> image_view_RenderState
    image_view_ImageView --> image_view_InteractionState
    Slot --> Rail
    ScreenAids --> RectangleHint
    ScreenAids --> Rectangle
    BuildOptions --> RectangleHint
    BuildOptions --> Rectangle
    RoutePlan --> LineShape
    RouteMemo --> Rectangle
    RouteMemo --> Line
    RouteMemo --> RoutePlan
    RectangleHint --> Edges
    DragState ..> RectangleHint
    App --> Window
    App --> Buttons
    App --> image_view_ImageView
    App --> FileIo
    FileIo --> Feedback
    FileIo --> Feedback
    FileIo ..> Feedback
    FileIo ..> Feedback
    MetaDoc --> MetaCanvas
    MetaDoc --> MetaRect
    MetaDoc --> MetaLine
    Window --> GrabRelease
    Document --> Rectangle
    Document --> Line
    Document --> AddState

```