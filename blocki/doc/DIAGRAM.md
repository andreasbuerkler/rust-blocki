```mermaid
classDiagram
    class image_view_ImageView {
        +clear_non_select_state() void
        +update_square_drag(ui: Ui, img_rect: Rect, tool: Tool) void
        +apply_drag_frame(frame: &PointerFrame, img_rect: Rect) void
        +move_group(ids: &[u32], delta: Vec2) void
        +start_grab(frame: &PointerFrame, img_rect: Rect) void
        +update_square_hint(frame: &PointerFrame, img_rect: Rect) void
        +update_add(ui: Ui, img_rect: Rect, tool: Tool, grab: &mut GrabRelease, color: Color32) void
        +clear_line_hint() void
        +hover_hints(frame: &PointerFrame, img_rect: Rect, menu: Option~egui::Rect~) (Option~RectangleHint>, Vec<RoutedLine~
        +update_hover_readout(ui: Ui, img_rect: Rect, menu: Option~egui::Rect~) void
        +update_delete(ui: Ui, img_rect: Rect, tool: Tool) void
        +delete_selected_group() void
        +drop_from_selection(rect_ids: &[u32], line_ids: &[u32]) void
        +update_line(ui: Ui, img_rect: Rect, tool: Tool, color: Color32) void
        +update_color(ui: Ui, img_rect: Rect, tool: Tool, color_tool: image_view_ColorTool) void
        +copy_selection() void
        +paste_arm() void
        +cancel_paste() void
        +update_paste(ui: Ui, img_rect: Rect) void
        +update_marquee(ui: Ui, img_rect: Rect, tool: Tool, menu: Option~egui::Rect~) void
        +marquee_selection(drag: MarqueeDrag, img_rect: Rect) Selection
        +hit_line(pos: Pos2, img_rect: Rect, routed: &[RoutedLine]) Option~u32~
        +line_svg_points(id: u32, routed: &[RoutedLine]) Option~Vec<egui::Pos2>~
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
    class image_view_RouteCache {
        -key: Option~routing_RouteKey~
        -routed: Vec~routing_RoutedLine~
        -components: routing_ComponentRouteCache
    }
    class image_view_RoutingState {
        -worker: Option~routing_RoutingWorker~
        -epoch: u64
        -next_generation: u64
        -in_flight: bool
        -repaint: Option~egui::Context~
        +new() Self
    }
    class image_view_InteractionState {
        -panning: bool
        -drag_state: Option~DragState~
        -selection: Selection
        -marquee: Option~MarqueeDrag~
        -hint: Option~RectangleHint~
        -line_hint: Option~u32~
        -preview: Option~Rectangle~
        -line_pending: Option~u32~
        -line_preview: Option~(u32, u32, egui::Color32)~
        -clipboard: Option~Clipboard~
        -pasting: bool
        -paste_ghost: Option~Vec<Rectangle>~
    }
    class image_view_ImageView {
        -doc: Document
        -render: image_view_RenderState
        -interaction: image_view_InteractionState
        -hover_readout: Option~HoverInfo~
        -routes: image_view_RouteCache
        -routing: image_view_RoutingState
        +from_seed(seed: u64) Self
        +hover_readout() Option~HoverInfo~
        +routed_lines() Vec~routing_RoutedLine~
        +adopted_routes() Vec~routing_RoutedLine~
        +ensure_routing_worker(ctx: Context) void
        +pump_routing() void
        +show_svg(ui: Ui, img: Rect, tool_frame: image_view_ToolFrame~'_~) void
        +fit_view(img: Rect) f32
        +reraster_if_needed(ui: Ui, raster: Vec2, img_rect: Rect) void
        +marquee_svg_rect(img_rect: Rect) Option~egui::Rect~
        +marquee_band(m: MarqueeDrag, img_rect: Rect) Rect
        +show_texture(ui: Ui, texture: TextureHandle, img: Rect, aspect: f32, tool_frame: image_view_ToolFrame~'_~) void
        +update_zoom(ui: Ui, canvas: Response, img_rect: Rect, aspect: f32) void
        +reset_view_on_double_click(canvas: Response, aspect: f32, tool: Tool) void
        +update_pan(ui: Ui, img_rect: Rect) void
        +save_inputs() Vec2)
        +save_routes() Option~Vec<RoutedLine>~
        +apply_load(squares: Vec~Rectangle~, lines: Vec~Line~, view: Rect) void
    }
    class routing_ComboKey {
        -from: u32
        -to: u32
        -ae: u32
        -be: u32
        -no_splits: bool
        -pa_point: Pt
        -pa_tip: Pt
        -pb_point: Pt
        -pb_tip: Pt
        -rects: Vec~(u32, Pt, Pt)~
        -routed: Vec~(u32, Vec<Pt>)~
    }
    class routing_GridKey {
        -pa_point: Pt
        -pa_tip: Pt
        -pb_point: Pt
        -pb_tip: Pt
        -rects: Vec~(u32, Pt, Pt)~
        -routed: Vec~(u32, Vec<Pt>)~
        -exempt: Vec~u32~
    }
    class routing_RoutingJob {
        -epoch: u64
        -generation: u64
        -key: routing_RouteKey
        -squares: Vec~Rectangle~
        -lines: Vec~Line~
    }
    class routing_RoutingResult {
        -epoch: u64
        -generation: u64
        -key: routing_RouteKey
        -routed: Vec~routing_RoutedLine~
    }
    class routing_RoutingWorker {
        -tx_jobs: Sender~routing_RoutingJob~
        -rx_results: Receiver~routing_RoutingResult~
        +spawn(repaint: Option~egui::Context~) Self
        +send(job: routing_RoutingJob) Result~(), mpsc::SendError<RoutingJob>~
        +poll() RoutingPoll
        +recv() routing_RoutingResult
    }
    class routing_Port {
        -edge: usize
        -point: Pos2
        -tip: Pos2
        +new(r: &Rectangle, edge: usize, fraction: f32) Self
    }
    class routing_LinePorts {
        -line_id: u32
        -from: [Port; 4]
        -to: [Port; 4]
    }
    class routing_SlotPort {
        -key: (f32, f32)
        -line_id: u32
        -port: routing_Port
    }
    class routing_PortLayout {
        -by_line: Vec~routing_LinePorts~
        +new(squares: &[Rectangle], lines: &[Line]) Self
        +ports_of(line_id: u32) Option~&LinePorts~
    }
    class routing_PortChoice {
        -line_id: u32
        -from_edge: usize
        -to_edge: usize
    }
    class routing_Scratch {
        -g: Vec~f32~
        -parent: Vec~u32~
        -closed: Vec~bool~
        -walks: Vec~Vec<(egui::Pos2, egui::Pos2)>~
        -wbbox: Vec~[f32; 4]~
    }
    class time_routing_Timer {
        -bucket: Bucket
        -start: Instant
        +new(bucket: Bucket) Self
    }
    class time_routing_Drop {
        +drop() void
    }
    class routing_Rule15Bend {
        -point: Pos2
        -horiz: bool
        -sign: f32
        -exits: [(u32, usize); 2]
        -ports: Pos2; 2]
        -din: (f32, f32)
        -dout: (f32, f32)
        -along: f32
        -len: f32
    }
    class routing_Rule15FrameBend {
        -point: Pos2
        -sign: f32
        -in_horiz: bool
        -out_horiz: bool
        -after_offset: f32
        -in_offset: f32
        -pos: f32
        -orient: f32
        -din: (f32, f32)
        -dout: (f32, f32)
    }
    class routing_RouteBest {
        -unroutable: u32
        -canonical: bool
        -splits: usize
        -length: f32
        -routes: Vec~routing_RoutedLine~
        -choices: Vec~routing_PortChoice~
    }
    class routing_RipupReport {
        -routes: Vec~routing_RoutedLine~
        -choices: Vec~routing_PortChoice~
        -order: Vec~u32~
        -swaps: usize
        -canon_rounds: usize
        -pinned_rounds: usize
        -repairs: usize
    }
    class routing_Entry {
        -id: u32
        -path: Vec~egui::Pos2~
        -choice: routing_PortChoice
    }
    class routing_RipupCtx~'a~ {
        -squares: &'a [Rectangle]
        -lines: &'a [Line]
        -frozen: &'a [(u32, Vec~egui::Pos2~
        -budget: usize
        -swaps: usize
        -best: Option~routing_RouteBest~
        -routed_best: Option~routing_RouteBest~
        -swapped_pairs: Vec~(u32, u32)~
    }
    class routing_Key {
    }
    class routing_Eq {
    }
    class routing_PartialOrd {
        +partial_cmp(other: &Self) Option~std::cmp::Ordering~
    }
    class routing_Ord {
        +cmp(other: &Self) Ordering
    }
    class routing_Grid {
        -xs: Vec~f32~
        -ys: Vec~f32~
        -passable: Vec~bool~
        -run: Vec~u32~
        +new(tips: Pos2); 2], obs: &Obstacles~'_~, exempt: &[u32]) Self
        +node_at(p: Pos2) Option~usize~
        +point_of(id: usize) Pos2
        +run_at(id: usize, d: usize) u32
    }
    class routing_RoutedLine {
        -id: u32
        -path: Option~Vec<egui::Pos2>~
        +unroutable(id: u32) Self
    }
    class routing_CenterKey {
    }
    class routing_Eq {
    }
    class routing_PartialOrd {
        +partial_cmp(other: &Self) Option~std::cmp::Ordering~
    }
    class routing_Ord {
        +cmp(other: &Self) Ordering
    }
    class routing_Obstacles~'a~ {
        -rects: &'a [Rectangle]
        -routed: &'a [(u32, Vec~egui::Pos2~
        -bends: &'a [Rule15Bend]
        -edge_ports: Vec~EdgePort~
        -segs: Vec~routing_RoutedSeg~
        -cols: usize
        -rows: usize
        -ox: f32
        -oy: f32
        -buckets: Vec~Vec<u32>~
        -frozen: usize
        +new(rects: &'a [Rectangle], routed: &'a [(u32, Vec~egui::Pos2~, bends: &'a [Rule15Bend], frozen: usize) Self
        +bundle_mates(exits: &[(u32, usize); 2]) Vec~u32~
        +seg_clear(p: Pos2, q: Pos2, exempt: &[u32]) bool
        +point_clear(p: Pos2, exempt: &[u32]) bool
        +for_each_nearby(x0: f32, y0: f32, x1: f32, y1: f32, f: impl FnMut(u32) -> bool) bool
        +stub_clear(port: &Port, exit_rect: u32, exempt: &[u32]) bool
        +rect(id: u32) Option~&Rectangle~
    }
    class routing_RoutedSeg {
        -id: u32
        -a: Pos2
        -b: Pos2
        -x0: f32
        -y0: f32
        -x1: f32
        -y1: f32
    }
    class routing_RouteKey {
        -rects: Vec~(u32, egui::Pos2, egui::Vec2)~
        -lines: Vec~(u32, u32, u32)~
    }
    class routing_ComponentRouteCache {
        -entries: Vec~routing_ComponentEntry~
        +new() Self
    }
    class routing_ComponentEntry {
        -rects: Vec~(u32, egui::Pos2, egui::Vec2)~
        -lines: Vec~(u32, u32, u32)~
        -frozen: Vec~(u32, Vec<egui::Pos2>)~
        -routes: Vec~routing_RoutedLine~
        -order: Vec~u32~
        +new(rects: &[Rectangle], lines: &[Line], frozen: &[(u32, Vec~egui::Pos2~, routes: Vec~routing_RoutedLine~, order: Vec~u32~) Self
        +matches(rects: &[Rectangle], lines: &[Line], frozen: &[(u32, Vec~egui::Pos2~) bool
    }
    class ScreenAids {
        -hint: Option~RectangleHint~
        -line_hint: Option~u32~
        -preview: Option~Rectangle~
        -pending: Option~u32~
        -preview_line: Option~(u32, u32, egui::Color32)~
        -selection: Selection
        -marquee: Option~egui::Rect~
        -paste_ghost: Option~Vec<Rectangle>~
    }
    class BuildOptions~'a~ {
        -with_grid: bool
        -with_metadata: bool
        -lines: &'a [Line]
        -aids: ScreenAids
        -routed: Option~&'a [RoutedLine]~
        +screen(aids: ScreenAids, lines: &'a [Line], routed: Option~&'a [RoutedLine]~) Self
        +save(lines: &'a [Line], routed: Option~&'a [RoutedLine]~) Self
    }
    class Feedback {
        +time: f64
        +ok: bool
        +detail: Option~String~
        +success(time: f64) Self
        +failure(time: f64, detail: impl Into~String~) Self
        +label(feedback: &Option~Feedback~, now: f64, success_label: &str, default_hover: &str) (Option~String~
    }
    class Rectangle {
        -id: u32
        -center: Pos2
        -size: Vec2
        -color: Color32
        +rect() Rect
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
    class HoverElement {
        -kind: HoverKind
        -id: u32
    }
    class HoverInfo {
        -element: Option~HoverElement~
        -pos: Pos2
    }
    class Selection {
        +rects: Vec~u32~
        +lines: Vec~u32~
        +is_empty() bool
        +has_rect(id: u32) bool
        +has_line(id: u32) bool
    }
    class DragState {
        +hint(self) RectangleHint
    }
    class MarqueeDrag {
        -start: Pos2
        -current: Pos2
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
    class Clipboard {
        +rects: Vec~Rectangle~
        +lines: Vec~Line~
        +ghost_rects(cursor: Pos2) Vec~Rectangle~
        +bbox_center() Option~egui::Pos2~
    }
    class AddState {
        -next_id: u32
        -next_line_id: u32
        -next_square_side: f32
        -rng: u64
        +new(seed: u64) Self
        +next_float() f32
        +roll_square_side() f32
    }
    class Document {
        -squares: Vec~Rectangle~
        -lines: Vec~Line~
        -view: Rect
        -add: AddState
        +new(seed: u64) Self
        +add_square_at(center: Pos2, color: Color32) void
        +add_line(from: u32, to: u32, color: Color32) bool
        +set_square_color(id: u32, color: Color32) bool
        +set_line_color(id: u32, color: Color32) bool
        +remove_line(id: u32) bool
        +remove_lines_for_rect(id: u32) void
        +clipboard_for(sel: &Selection) Clipboard
        +paste(clip: &Clipboard, offset: Vec2) Selection
        +remove_group(sel: &Selection) void
        +set_selection_color(sel: &Selection, color: Color32) usize
    }
    image_view_ImageView ..> Selection
    image_view_ToolFrame --> image_view_ColorTool
    image_view_RouteCache --> routing_RouteKey
    image_view_RouteCache --> routing_RoutedLine
    image_view_RouteCache --> routing_ComponentRouteCache
    image_view_RoutingState --> routing_RoutingWorker
    image_view_InteractionState --> DragState
    image_view_InteractionState --> Selection
    image_view_InteractionState --> MarqueeDrag
    image_view_InteractionState --> RectangleHint
    image_view_InteractionState --> Rectangle
    image_view_InteractionState --> Clipboard
    image_view_ImageView --> Document
    image_view_ImageView --> image_view_RenderState
    image_view_ImageView --> image_view_InteractionState
    image_view_ImageView --> HoverInfo
    image_view_ImageView --> image_view_RouteCache
    image_view_ImageView --> image_view_RoutingState
    image_view_ImageView ..> HoverInfo
    image_view_ImageView ..> routing_RoutedLine
    image_view_ImageView ..> routing_RoutedLine
    routing_RoutingJob --> routing_RouteKey
    routing_RoutingJob --> Rectangle
    routing_RoutingJob --> Line
    routing_RoutingResult --> routing_RouteKey
    routing_RoutingResult --> routing_RoutedLine
    routing_RoutingWorker --> routing_RoutingJob
    routing_RoutingWorker --> routing_RoutingResult
    routing_RoutingWorker ..> routing_RoutingResult
    routing_SlotPort --> routing_Port
    routing_PortLayout --> routing_LinePorts
    routing_RouteBest --> routing_RoutedLine
    routing_RouteBest --> routing_PortChoice
    routing_RipupReport --> routing_RoutedLine
    routing_RipupReport --> routing_PortChoice
    routing_Entry --> routing_PortChoice
    routing_RipupCtx --> routing_RouteBest
    routing_RipupCtx --> routing_RouteBest
    routing_Obstacles --> routing_RoutedSeg
    routing_ComponentRouteCache --> routing_ComponentEntry
    routing_ComponentEntry --> routing_RoutedLine
    ScreenAids --> RectangleHint
    ScreenAids --> Rectangle
    ScreenAids --> Selection
    BuildOptions --> ScreenAids
    RectangleHint --> Edges
    HoverInfo --> HoverElement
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
    Clipboard --> Rectangle
    Clipboard --> Line
    Clipboard ..> Rectangle
    Document --> Rectangle
    Document --> Line
    Document --> AddState
    Document ..> Clipboard
    Document ..> Selection

```