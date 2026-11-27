//! TopoCraft: the window, the five stages and every tool.
use crate::edit_ops::{self, Elem, Selection};
use crate::geom::*;
use crate::paint::{self, PaintMode, Painter};
use crate::render::{self, Mode, Uniforms};
use crate::sculpt::{self, Brush, Primitive};
use crate::uvbake::{self, BakeSettings, Baked, MapKind};
use egui::{Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

mod chrome;

const ACCENT: Color32 = Color32::from_rgb(240, 150, 86);
const FOV: f32 = 0.8; // radians, vertical
/// The scene TopoCraft opens with (built by `topocraft --make-demo`).
const STARTUP: &[u8] = include_bytes!("../assets/bat.topocraft");

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Sculpt,
    Retopo,
    Unwrap,
    Bake,
    Texture,
}
impl Stage {
    const ALL: [Stage; 5] = [Stage::Sculpt, Stage::Retopo, Stage::Unwrap, Stage::Bake, Stage::Texture];
    fn label(self) -> &'static str {
        match self {
            Stage::Sculpt => "Sculpt",
            Stage::Retopo => "Retopo",
            Stage::Unwrap => "Unwrap",
            Stage::Bake => "Bake",
            Stage::Texture => "Texture",
        }
    }
    fn idx(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Navigate,
    Select,
    Draw,
    Clay,
    Inflate,
    Smooth,
    Grab,
    Flatten,
    Pinch,
    Crease,
    Layer,
    Mask,
    VertexPaint,
    SnakeHook,
    Nudge,
    Twist,
    Pencil,
    Tube,
    Build,
    Extend,
    Loop,
    Knife,
    PatchFill,
    Move,
    Relax,
    Delete,
    Seam,
    Island,
    Paint,
    Erase,
    PaintMask,
    Picker,
}
impl Tool {
    fn label(self) -> &'static str {
        match self {
            Tool::Navigate => "Navigate",
            Tool::Select => "Select",
            Tool::Draw => "Draw",
            Tool::Clay => "Clay",
            Tool::Inflate => "Inflate",
            Tool::Smooth => "Smooth",
            Tool::Grab => "Grab",
            Tool::Flatten => "Flatten",
            Tool::Pinch => "Pinch",
            Tool::Crease => "Crease",
            Tool::Layer => "Layer",
            Tool::Mask => "Mask",
            Tool::VertexPaint => "Paint",
            Tool::SnakeHook => "Snake Hook",
            Tool::Nudge => "Nudge",
            Tool::Twist => "Twist",
            Tool::Pencil => "Pencil",
            Tool::Tube => "Tube",
            Tool::Extend => "Extend",
            Tool::Loop => "Insert Loop",
            Tool::Knife => "Knife",
            Tool::PatchFill => "Fill Hole",
            Tool::Island => "Islands",
            Tool::Build => "Build",
            Tool::Move => "Move",
            Tool::Relax => "Relax",
            Tool::Delete => "Delete",
            Tool::Seam => "Seams",
            Tool::Paint => "Paint",
            Tool::Erase => "Erase",
            Tool::PaintMask => "Mask",
            Tool::Picker => "Picker",
        }
    }
    fn hint(self) -> &'static str {
        match self {
            Tool::Navigate => "Drag to orbit. Two fingers or middle mouse to pan, pinch or wheel to zoom.",
            Tool::Select => "Tap to select (Shift adds), drag on empty space for a box, drag a selected element to move the selection. Double-tap an edge for its loop.",
            Tool::Draw => "Drag on the model to build up clay. Hold Ctrl (or turn on Subtract) to dig in.",
            Tool::Clay => "Drag to lay down flat-topped clay; Ctrl scrapes it away.",
            Tool::Inflate => "Drag to puff the surface out along its normals.",
            Tool::Smooth => "Drag to smooth bumps away. Hold Shift with any brush to smooth.",
            Tool::Grab => "Drag to pull a region of the surface.",
            Tool::Flatten => "Drag to flatten the surface under the brush.",
            Tool::Pinch => "Drag to pull the surface together into a sharp crease or ridge.",
            Tool::Crease => "Drag to cut a sharp crease; Ctrl makes a ridge.",
            Tool::Layer => "Drag to raise the surface by an even height (it never builds past it in one stroke).",
            Tool::Mask => "Paint a mask that protects the surface from other brushes. Ctrl erases the mask.",
            Tool::VertexPaint => "Paint colour straight onto the sculpt. Ctrl blurs colours.",
            Tool::SnakeHook => "Drag to pull out horns, tails and tentacles.",
            Tool::Nudge => "Drag to push the surface sideways along itself.",
            Tool::Twist => "Drag to twist the surface around the brush centre; Ctrl turns the other way.",
            Tool::Pencil => "Draw a stroke: it becomes a strip of quads. Draw beside an open border and the new quads join it (farther away fills several rows).",
            Tool::Tube => "Drag along a limb, tail or finger: rings of quads wrap all the way round it, one ring per quad size.",
            Tool::Extend => "Tap an open (border) edge to grow a new quad out of it.",
            Tool::Loop => "Hover an edge to preview the loop, tap to cut it there (where you tap along the edge sets where the loop sits).",
            Tool::Knife => "Drag a line across the retopo mesh: every face it crosses is cut in two along it.",
            Tool::PatchFill => "Tap inside a hole in the retopo mesh to close it with quads.",
            Tool::Island => "In the 2D UV view, drag an island to move it; Pack Islands lays them out again.",
            Tool::Build => "Tap four points on the model to make a quad. Tap existing points to connect. Enter makes a triangle from three.",
            Tool::Move => "Drag a point; it slides along the model. Drop it on another point to merge them.",
            Tool::Relax => "Drag to even out the spacing of points; they stay on the model.",
            Tool::Delete => "Tap a face to delete it.",
            Tool::Seam => "Tap an edge to select it (Shift adds). Double-tap to select its whole loop. Then press Mark Seam.",
            Tool::Paint => "Paint the active layer with the brush material. Ctrl erases.",
            Tool::Erase => "Erase paint from the active layer.",
            Tool::PaintMask => "Paint the active layer's mask: hides the layer. Ctrl reveals it again.",
            Tool::Picker => "Tap the model to pick its colour into the brush.",
        }
    }
    fn is_brush(self) -> bool {
        self.sculpt_brush().is_some() || matches!(self, Tool::Grab | Tool::Relax | Tool::Paint | Tool::Erase | Tool::PaintMask)
    }
    fn sculpt_brush(self) -> Option<Brush> {
        Some(match self {
            Tool::Draw => Brush::Draw,
            Tool::Clay => Brush::Clay,
            Tool::Inflate => Brush::Inflate,
            Tool::Smooth => Brush::Smooth,
            Tool::Flatten => Brush::Flatten,
            Tool::Pinch => Brush::Pinch,
            Tool::Crease => Brush::Crease,
            Tool::Layer => Brush::Layer,
            Tool::Mask => Brush::Mask,
            Tool::VertexPaint => Brush::Paint,
            Tool::SnakeHook => Brush::SnakeHook,
            Tool::Nudge => Brush::Nudge,
            Tool::Twist => Brush::Twist,
            _ => return None,
        })
    }
}

/// Single-key shortcut for a tool (shown in its tooltip).
fn tool_key(t: Tool) -> Option<egui::Key> {
    use egui::Key::*;
    Some(match t {
        Tool::Navigate => Q,
        Tool::Select => W,
        Tool::Draw => D,
        Tool::Clay => C,
        Tool::Inflate | Tool::Picker => I,
        Tool::Smooth => S,
        Tool::Grab | Tool::Move => G,
        Tool::Mask | Tool::PaintMask => M,
        Tool::VertexPaint | Tool::Pencil | Tool::Paint => P,
        Tool::Erase => E,
        Tool::Build => B,
        Tool::Knife => K,
        Tool::Loop => L,
        Tool::Relax => R,
        Tool::Tube => T,
        Tool::Extend => J,
        Tool::PatchFill => H,
        Tool::Seam => E,
        _ => return None,
    })
}

fn stage_tools(s: Stage) -> &'static [Tool] {
    match s {
        Stage::Sculpt => &[Tool::Navigate, Tool::Draw, Tool::Clay, Tool::Inflate, Tool::Smooth, Tool::Grab, Tool::Flatten, Tool::Pinch, Tool::Crease, Tool::Layer, Tool::SnakeHook, Tool::Nudge, Tool::Twist, Tool::Mask, Tool::VertexPaint, Tool::Select],
        Stage::Retopo => &[Tool::Navigate, Tool::Pencil, Tool::Tube, Tool::Build, Tool::Extend, Tool::Loop, Tool::Knife, Tool::PatchFill, Tool::Move, Tool::Relax, Tool::Select, Tool::Delete],
        Stage::Unwrap => &[Tool::Navigate, Tool::Seam, Tool::Island],
        Stage::Bake => &[Tool::Navigate],
        Stage::Texture => &[Tool::Navigate, Tool::Paint, Tool::Erase, Tool::PaintMask, Tool::Picker],
    }
}

/// What the Bake viewport shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Look {
    Material,
    Unlit,
    Map,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Content {
    Scene3D,
    Uv2D,
    Split,
}

#[derive(Clone, Copy)]
struct Cam {
    target: V3,
    yaw: f32,
    pitch: f32,
    dist: f32,
}

/// One frame's camera, ready to project points and cast rays.
#[derive(Clone, Copy)]
struct View {
    eye: V3,
    fwd: V3,
    right: V3,
    up: V3,
    f: f32,
    c: Pos2,
}
impl View {
    fn new(cam: &Cam, rect: Rect) -> View {
        let dir = v3(cam.pitch.cos() * cam.yaw.sin(), cam.pitch.sin(), cam.pitch.cos() * cam.yaw.cos());
        let eye = cam.target + dir * cam.dist;
        let fwd = -dir;
        let right = fwd.cross(v3(0.0, 1.0, 0.0)).norm();
        let up = right.cross(fwd);
        View { eye, fwd, right, up, f: rect.height() * 0.5 / (FOV * 0.5).tan(), c: rect.center() }
    }
    fn project(&self, p: V3) -> Option<(Pos2, f32)> {
        let v = p - self.eye;
        let z = v.dot(self.fwd);
        if z < 1e-3 {
            return None;
        }
        Some((Pos2::new(self.c.x + v.dot(self.right) / z * self.f, self.c.y - v.dot(self.up) / z * self.f), z))
    }
    fn ray(&self, s: Pos2) -> (V3, V3) {
        let d = self.fwd + self.right * ((s.x - self.c.x) / self.f) - self.up * ((s.y - self.c.y) / self.f);
        (self.eye, d.norm())
    }
    /// World length of `px` screen pixels at depth `z`.
    fn px_to_world(&self, px: f32, z: f32) -> f32 {
        px * z / self.f
    }
}

enum Snapshot {
    Mesh { target: Mesh, edit: Mesh },
    Paint { layers: Vec<paint::Layer>, active: usize },
}

/// What a drag in the viewport is doing.
enum Drag {
    Orbit,
    Pan,
    Sculpt { stroke: Box<sculpt::Stroke>, last: Pos2, dabs: u32 },
    Grab { start: Pos2, z: f32, side: f32, verts: Vec<(u32, f32, V3)> },
    MoveVert { v: u32, mirror: Option<u32> },
    /// mode 0 move, 1 scale, 2 rotate (about the selection's centre, in the view plane)
    MoveSel { start: Pos2, z: f32, verts: Vec<(u32, V3)>, mode: u8, center: V3 },
    BoxSel { start: Pos2 },
    RelaxBrush,
    Stroke(Vec<V3>),
    TexPaint { last: Pos2 },
    Knife { start: Pos2 },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ImportKind {
    Target,
    Edit,
    /// An image for the active fill layer.
    LayerImage,
}

pub struct App {
    stage: Stage,
    tools: [Tool; 5],
    target: Mesh,
    grid: TriGrid,
    edit: Mesh,
    /// Import normalisation: scene = (file - offset) * scale.
    xf: (V3, f32),
    cam: Cam,
    content: [Content; 5],
    // GPU viewport
    scene: render::Scene,
    gpu: bool,
    target_dirty: bool,
    target_wire: Vec<f32>,
    tex_key: String,
    bake_gen: u64,
    // sculpt
    mask: Vec<f32>,
    prim: Primitive,
    prim_detail: usize,
    // selection editing (target in Sculpt, edit mesh in Retopo)
    elem: Elem,
    sel: Selection,
    extrude_dist: f32,
    inset_amount: f32,
    // texture painting
    painter: Painter,
    brush: paint::Brush,
    paint_res: usize,
    smart_pick: usize,
    edit_grid: Option<(u64, TriGrid)>,
    uv_tex: Option<(String, egui::TextureHandle)>,
    show_material: bool,
    show_inspector: bool,
    // sculpt extras
    dyntopo: bool,
    /// Dynamic detail: longest edge as a share of the brush radius.
    detail: f32,
    curve: sculpt::Falloff,
    /// Lazy mouse: how far (share of the brush radius) the pointer leads the brush.
    lazy: f32,
    /// Radial symmetry copies around the model's vertical axis (1 = off).
    radial: usize,
    use_pressure: bool,
    pressure: f32,
    turntable: bool,
    clay: [f32; 3],
    model_center: V3,
    decimate_pct: f32,
    auto_faces: usize,
    show_stretch: bool,
    pack_margin: f32,
    /// Touch gesture tracking: fingers down now, most at once, when it began, moved too far.
    touches: std::collections::HashMap<u64, Pos2>,
    touch_max: usize,
    touch_t0: f64,
    touch_moved: bool,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    autosave_t: f64,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    autosave_len: usize,
    /// What dragging a selection does: 0 move, 1 scale, 2 rotate.
    sel_xform: u8,
    /// Latest status message and when it appeared (for the fading toast).
    toast: (String, f64),
    remesh_res: usize,
    /// Target mesh problems (holes, non-manifold, degenerate), recounted after changes.
    health: Option<(usize, usize, usize)>,
    /// Scripted input for check runs (TOPOCRAFT_SCRIPT), expanded once the viewport is laid out.
    script: Option<String>,
    script_end: u32,
    steps: std::collections::VecDeque<Step>,
    vp_rect: Rect,
    radius_px: f32,
    /// Brush radius as a share of half the viewport height.
    radius: f32,
    strength: f32,
    subtract: bool,
    symmetry: bool,
    occlusion: bool,
    show_wire: bool,
    show_colors: bool,
    /// Per stage; the Bake stage hides the high-poly so the PBR preview is clear.
    show_target: [bool; 5],
    wire_opacity: f32,
    pbr: crate::pbr::Pbr,
    look: Look,
    /// Finished pencil strokes waiting to be filled.
    strokes: Vec<Vec<V3>>,
    /// Pencil quad size as a share of the model size.
    topo_spacing: f32,
    /// Pencil strokes turn into quads at once (off: strokes wait for Make Strip / Fill Between).
    pencil_auto: bool,
    /// Loop tool: edge under the pointer (run from .0 to .1) and where along it to cut.
    loop_hover: Option<((u32, u32), f32)>,
    tube_sides: usize,
    unwrap_from_seams: bool,
    island_drag: Option<Vec<u32>>,
    show_cage_in_sculpt: bool,
    pending: Vec<u32>,
    drag: Option<Drag>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    status: String,
    cage_density: usize,
    auto_angle: f32,
    chart_cone: f32,
    bake: BakeSettings,
    baked: Option<Baked>,
    display: MapKind,
    target_col: bool,
    touch_ui: bool,
    styled_touch: Option<bool>,
    screenshot: Option<String>,
    shot: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,
    frame: u32,
    incoming: Arc<Mutex<Option<(ImportKind, Vec<u8>)>>>,
    model_size: f32,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, screenshot: Option<String>, stage: Option<String>) -> App {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        let target = sample_target();
        let grid = TriGrid::build(&target);
        let gpu = match cc.wgpu_render_state.as_ref() {
            Some(rs) => {
                render::init(rs);
                true
            }
            None => false,
        };
        let mut app = App {
            stage: Stage::Sculpt,
            tools: [Tool::Draw, Tool::Pencil, Tool::Seam, Tool::Navigate, Tool::Paint],
            grid,
            target,
            edit: Mesh::default(),
            xf: (V3::default(), 1.0),
            cam: Cam { target: V3::default(), yaw: 0.35, pitch: 0.25, dist: 5.0 },
            content: [Content::Scene3D, Content::Scene3D, Content::Split, Content::Split, Content::Scene3D],
            scene: render::Scene::default(),
            gpu,
            target_dirty: true,
            target_wire: Vec::new(),
            tex_key: String::new(),
            bake_gen: 0,
            mask: Vec::new(),
            prim: Primitive::Sphere,
            prim_detail: 12,
            elem: Elem::Face,
            sel: Selection::default(),
            extrude_dist: 0.05,
            inset_amount: 0.25,
            painter: Painter::default(),
            brush: paint::Brush::default(),
            paint_res: 1024,
            smart_pick: 0,
            edit_grid: None,
            uv_tex: None,
            show_material: true,
            show_inspector: true,
            dyntopo: false,
            detail: 0.3,
            curve: sculpt::Falloff::Smooth,
            lazy: 0.0,
            radial: 1,
            use_pressure: true,
            pressure: 1.0,
            turntable: false,
            clay: [0.88, 0.82, 0.76],
            model_center: V3::default(),
            decimate_pct: 0.5,
            auto_faces: 3000,
            show_stretch: false,
            pack_margin: 0.02,
            touches: Default::default(),
            touch_max: 0,
            touch_t0: 0.0,
            touch_moved: false,
            autosave_t: 0.0,
            autosave_len: 0,
            sel_xform: 0,
            toast: (String::new(), 0.0),
            remesh_res: 96,
            health: None,
            script: std::env::var("TOPOCRAFT_SCRIPT").ok().filter(|s| !s.is_empty()),
            script_end: 0,
            steps: Default::default(),
            vp_rect: Rect::NOTHING,
            radius_px: 77.0,
            radius: 0.2,
            strength: 0.5,
            subtract: false,
            symmetry: true,
            occlusion: true,
            show_wire: true,
            show_colors: false,
            show_target: [true, true, true, false, false],
            wire_opacity: 1.0,
            pbr: crate::pbr::Pbr::default(),
            look: Look::Material,
            strokes: Vec::new(),
            topo_spacing: 0.06,
            pencil_auto: true,
            loop_hover: None,
            tube_sides: 8,
            unwrap_from_seams: true,
            island_drag: None,
            show_cage_in_sculpt: false,
            pending: Vec::new(),
            drag: None,
            undo: Vec::new(),
            redo: Vec::new(),
            status: "Welcome to TopoCraft. A sample model and a starter cage are loaded.".into(),
            cage_density: 6,
            auto_angle: 50.0,
            chart_cone: 60.0,
            bake: BakeSettings::default(),
            baked: None,
            display: MapKind::TangentNormal,
            target_col: false,
            touch_ui: false,
            styled_touch: None,
            screenshot,
            shot: Arc::new(Mutex::new(None)),
            frame: 0,
            incoming: Arc::new(Mutex::new(None)),
            model_size: 1.0,
        };
        // the startup scene: a finished project (sculpt, retopo, UVs, bake, paint layers)
        match crate::project::load(STARTUP) {
            Ok(p) => app.apply_project(p),
            Err(_) => {
                app.edit = shrinkwrap_cage(&app.target, &app.grid, app.cage_density);
                app.frame_all();
            }
        }
        app.status = "Right-drag to orbit · wheel to zoom · tools on the left".into();
        match stage.as_deref().map(str::to_ascii_lowercase).as_deref() {
            Some("sculpt") => app.stage = Stage::Sculpt,
            Some(s @ ("unwrap" | "bake" | "texture")) => {
                if !app.edit.has_uv() {
                    uvbake::auto_seams(&mut app.edit, app.auto_angle);
                    uvbake::unwrap(&mut app.edit, app.chart_cone, 0.02, app.unwrap_from_seams);
                }
                app.stage = Stage::Unwrap;
                if s != "unwrap" {
                    app.stage = Stage::Bake;
                    if app.baked.is_none() {
                        app.bake.resolution = 256;
                        app.baked = uvbake::bake(&app.edit, &app.target, &app.grid, &app.bake).ok();
                    }
                    app.display = MapKind::TangentNormal;
                }
                if s == "texture" {
                    app.set_stage(Stage::Texture);
                }
            }
            _ => {}
        }
        app
    }

    /// Touch shortcuts: two-finger tap undoes, three-finger tap redoes.
    fn gestures(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        for e in ctx.input(|i| i.events.clone()) {
            if let egui::Event::Touch { id, phase, pos, .. } = e {
                match phase {
                    egui::TouchPhase::Start => {
                        if self.touches.is_empty() {
                            self.touch_t0 = now;
                            self.touch_max = 0;
                            self.touch_moved = false;
                        }
                        self.touches.insert(id.0, pos);
                        self.touch_max = self.touch_max.max(self.touches.len());
                    }
                    egui::TouchPhase::Move => {
                        if self.touches.get(&id.0).is_some_and(|p0| p0.distance(pos) > 14.0) {
                            self.touch_moved = true;
                        }
                    }
                    egui::TouchPhase::End | egui::TouchPhase::Cancel => {
                        self.touches.remove(&id.0);
                        if self.touches.is_empty() && !self.touch_moved && now - self.touch_t0 < 0.35 {
                            match self.touch_max {
                                2 => self.undo(),
                                3 => self.redo(),
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
    }

    /// Desktop: keep a copy of the work every few minutes after changes (menu: Recover autosave).
    fn autosave(&mut self, ctx: &egui::Context) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let now = ctx.input(|i| i.time);
            if self.screenshot.is_some() || now - self.autosave_t < 180.0 || self.undo.len() == self.autosave_len || self.drag.is_some() {
                return;
            }
            self.autosave_t = now;
            self.autosave_len = self.undo.len();
            if let Some(path) = autosave_path() {
                let bytes = self.project_bytes();
                let _ = std::fs::create_dir_all(path.parent().unwrap());
                if std::fs::write(&path, bytes).is_ok() {
                    self.status = "Autosaved".into();
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        let _ = ctx;
    }

    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(super) fn recover_autosave(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        match autosave_path().and_then(|p| std::fs::read(p).ok()) {
            Some(b) => self.apply_import(ImportKind::Target, b),
            None => self.status = "No autosave yet".into(),
        }
    }

    pub(super) fn export_stl(&mut self) {
        let (c, k) = self.xf;
        let bytes = crate::stl::write(&self.target, c, k);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(path) = rfd::FileDialog::new().set_file_name("sculpt.stl").add_filter("STL", &["stl"]).save_file() else { return };
            self.status = match std::fs::write(&path, &bytes) {
                Ok(()) => format!("Saved {}", path.display()),
                Err(e) => format!("Could not save: {e}"),
            };
        }
        #[cfg(target_arch = "wasm32")]
        {
            crate::web::download("sculpt.stl", &bytes);
            self.status = "STL downloaded".into();
        }
    }

    /// Look at the model from the front / side / top.
    pub(super) fn view_from(&mut self, yaw: f32, pitch: f32) {
        self.cam.yaw = yaw;
        self.cam.pitch = pitch;
        self.cam.target = self.model_center;
    }

    /// Replace everything with a loaded project.
    fn apply_project(&mut self, p: crate::project::Project) {
        self.target = p.target;
        self.edit = p.edit;
        self.xf = p.xf;
        self.baked = p.baked;
        self.bake_gen += 1;
        if let Some(b) = &self.baked {
            self.bake.resolution = b.size;
        }
        self.painter.layers = p.layers;
        self.painter.active = self.painter.layers.len().saturating_sub(1);
        self.painter.surf = None;
        if p.paint_size > 0 {
            self.paint_res = p.paint_size;
            self.painter.size = p.paint_size;
        }
        self.show_colors = self.target.col.len() == self.target.pos.len();
        self.sel.clear();
        self.pending.clear();
        self.after_target_change();
        self.frame_all();
        if self.stage == Stage::Texture {
            self.ensure_paint_surface();
        }
    }

    pub(super) fn project_bytes(&mut self) -> Vec<u8> {
        let p = crate::project::Project {
            target: std::mem::take(&mut self.target),
            edit: std::mem::take(&mut self.edit),
            xf: self.xf,
            baked: self.baked.take(),
            layers: std::mem::take(&mut self.painter.layers),
            paint_size: self.painter.size,
        };
        let bytes = crate::project::save(&p);
        self.target = p.target;
        self.edit = p.edit;
        self.baked = p.baked;
        self.painter.layers = p.layers;
        bytes
    }

    pub(super) fn save_project(&mut self) {
        let bytes = self.project_bytes();
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(path) = rfd::FileDialog::new().set_file_name("project.topocraft").add_filter("TopoCraft project", &["topocraft"]).save_file() else { return };
            self.status = match std::fs::write(&path, &bytes) {
                Ok(()) => format!("Saved {}", path.display()),
                Err(e) => format!("Could not save: {e}"),
            };
        }
        #[cfg(target_arch = "wasm32")]
        {
            crate::web::download("project.topocraft", &bytes);
            self.status = "Project downloaded".into();
        }
    }

    fn frame_all(&mut self) {
        let (lo, hi) = self.target.bounds();
        self.model_size = (hi - lo).len().max(1e-3);
        self.cam.target = (lo + hi) * 0.5;
        self.cam.dist = self.model_size * 1.25;
    }

    fn snapshot(&mut self) {
        self.push_undo(Snapshot::Mesh { target: self.target.clone(), edit: self.edit.clone() });
    }
    fn snapshot_paint(&mut self) {
        // paint layers are large: keep only the last 8 paint states
        if self.undo.iter().filter(|s| matches!(s, Snapshot::Paint { .. })).count() >= 8 {
            if let Some(i) = self.undo.iter().position(|s| matches!(s, Snapshot::Paint { .. })) {
                self.undo.remove(i);
            }
        }
        self.push_undo(Snapshot::Paint { layers: self.painter.layers.clone(), active: self.painter.active });
    }
    fn push_undo(&mut self, s: Snapshot) {
        self.undo.push(s);
        if self.undo.len() > 30 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
    /// Swap `s` with the current state and return the state it replaced.
    fn restore(&mut self, s: Snapshot) -> Snapshot {
        match s {
            Snapshot::Mesh { target, edit } => {
                let old = Snapshot::Mesh { target: std::mem::replace(&mut self.target, target), edit: std::mem::replace(&mut self.edit, edit) };
                self.after_target_change();
                self.pending.clear();
                {
            let m = if self.stage == Stage::Sculpt { &self.target } else { &self.edit };
            self.sel.validate(m);
        }
                old
            }
            Snapshot::Paint { layers, active } => {
                let old = Snapshot::Paint { layers: std::mem::replace(&mut self.painter.layers, layers), active: self.painter.active };
                self.painter.active = active.min(self.painter.layers.len().saturating_sub(1));
                self.painter.composite_all(&mut self.scene.tex.lock().unwrap());
                old
            }
        }
    }
    fn undo(&mut self) {
        if let Some(s) = self.undo.pop() {
            let r = self.restore(s);
            self.redo.push(r);
            self.status = "Undo".into();
        }
    }
    fn redo(&mut self) {
        if let Some(s) = self.redo.pop() {
            let r = self.restore(s);
            self.undo.push(r);
            self.status = "Redo".into();
        }
    }
    fn after_target_change(&mut self) {
        self.grid = TriGrid::build(&self.target);
        let (lo, hi) = self.target.bounds();
        self.model_size = (hi - lo).len().max(1e-3);
        self.model_center = (lo + hi) * 0.5;
        if self.mask.len() != self.target.pos.len() {
            self.mask = vec![0.0; self.target.pos.len()];
        }
        self.target_dirty = true;
        self.health = None;
    }

    /// The mesh the Select tool edits on this stage.
    fn sel_mesh(&self) -> &Mesh {
        if self.stage == Stage::Sculpt { &self.target } else { &self.edit }
    }

    fn snap_verts(&mut self, ids: &[u32]) {
        for &i in ids {
            if let Some(h) = self.grid.closest(&self.target, self.edit.pos[i as usize]) {
                self.edit.pos[i as usize] = h.p;
            }
        }
    }
    fn snap_all(&mut self) {
        let ids: Vec<u32> = (0..self.edit.pos.len() as u32).collect();
        self.snap_verts(&ids);
        self.edit.update_normals();
    }

    fn tool(&self) -> Tool {
        self.tools[self.stage.idx()]
    }

    // ------------------------------------------------------------------ UI

    fn set_stage(&mut self, s: Stage) {
        if self.stage != s {
            self.sel.clear();
        }
        self.stage = s;
        self.pending.clear();
        self.drag = None;
        if s == Stage::Texture {
            self.ensure_paint_surface();
        }
    }

    /// Build (or rebuild after the edit mesh changed) the texel surface used for painting.
    fn ensure_paint_surface(&mut self) {
        let key = paint::mesh_key(&self.edit);
        if self.painter.surf.as_ref().map(|s| s.key) == Some(key) && self.painter.size == self.paint_res {
            return;
        }
        if !self.edit.has_uv() {
            self.painter.surf = None;
            return;
        }
        self.painter.size = self.paint_res;
        let ok = self.painter.rebuild(&self.edit, self.baked.as_ref(), &mut self.scene.tex.lock().unwrap());
        self.tex_key = "paint".into();
        self.status = if ok { format!("Texture set ready: {0}x{0}", self.paint_res) } else { "Nothing to paint: the edit mesh needs UVs".into() };
    }

    /// Run a selection edit on this stage's mesh with undo, then refresh what depends on it.
    fn edit_sel(&mut self, f: impl FnOnce(&mut Mesh, &mut Selection, Elem) -> String) {
        self.snapshot();
        let elem = self.elem;
        let mut sel = std::mem::take(&mut self.sel);
        let sculpt = self.stage == Stage::Sculpt;
        let msg = f(if sculpt { &mut self.target } else { &mut self.edit }, &mut sel, elem);
        self.sel = sel;
        if sculpt {
            self.after_target_change();
        }
        {
            let m = if self.stage == Stage::Sculpt { &self.target } else { &self.edit };
            self.sel.validate(m);
        }
        self.pending.clear();
        self.status = msg;
    }

    fn add_smart(&mut self, k: usize) {
        let Some(s) = paint::SMART.get(k) else { return };
        if self.painter.surf.is_none() {
            return;
        }
        self.snapshot_paint();
        let at = (self.painter.active + 1).min(self.painter.layers.len());
        let new = (s.layers)();
        let n = new.len();
        for (i, l) in new.into_iter().enumerate() {
            self.painter.layers.insert(at + i, l);
        }
        self.painter.active = at + n - 1;
        self.painter.composite_all(&mut self.scene.tex.lock().unwrap());
        self.status = format!("Added smart material: {}", s.name);
    }

    /// Mark (or clear) seams on the selected edges, and their mirror twins with symmetry on.
    fn set_seams(&mut self, on: bool) {
        let mut edges: Vec<(u32, u32)> = self.sel.edges.iter().copied().filter(|e| (e.1 as usize) < self.edit.pos.len()).collect();
        if self.symmetry {
            let mirrored: Vec<(u32, u32)> = edges.iter().filter_map(|&e| self.mirror_edge(e)).collect();
            edges.extend(mirrored);
        }
        for e in &edges {
            if on { self.edit.seams.insert(*e); } else { self.edit.seams.remove(e); }
        }
        self.status = format!("{} {} seam edges", if on { "Marked" } else { "Cleared" }, edges.len());
    }

    // ------------------------------------------------------------------ viewport input

    fn viewport(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let resp = ui.interact(rect, ui.make_persistent_id("vp3d"), Sense::click_and_drag());
        let view = View::new(&self.cam, rect);
        self.radius_px = self.radius * rect.height() * 0.5;
        let (mods, scroll, zoom, multi) = ui.input(|i| (i.modifiers, i.smooth_scroll_delta(), i.zoom_delta(), i.multi_touch()));
        let hovered = resp.hovered();

        // navigation: wheel / pinch zoom, two-finger pan
        if hovered && scroll.y != 0.0 && zoom == 1.0 {
            self.cam.dist *= (-scroll.y * 0.0015).exp();
        }
        if hovered && zoom != 1.0 {
            self.cam.dist /= zoom;
        }
        if let Some(mt) = multi {
            if hovered && mt.num_touches >= 2 {
                self.touch_ui = true;
                self.drag = None;
                let k = view.px_to_world(1.0, self.cam.dist);
                self.cam.target = self.cam.target - view.right * (mt.translation_delta.x * k) + view.up * (mt.translation_delta.y * k);
                self.cam.yaw -= mt.rotation_delta;
            }
        }
        self.cam.dist = self.cam.dist.clamp(self.model_size * 0.05, self.model_size * 20.0);

        let pointer = resp.interact_pointer_pos().or(resp.hover_pos());
        let tool = self.tool();
        if let Some(f) = ui.input(|i| i.events.iter().rev().find_map(|e| match e { egui::Event::Touch { force: Some(f), .. } => Some(*f), _ => None })) {
            self.pressure = f.clamp(0.05, 1.0);
        }
        let ctrl = mods.ctrl || mods.command;

        if resp.drag_started() {
            let p = resp.interact_pointer_pos().unwrap_or(rect.center());
            let secondary = ui.input(|i| i.pointer.button_down(egui::PointerButton::Secondary));
            let middle = ui.input(|i| i.pointer.button_down(egui::PointerButton::Middle));
            self.drag = Some(if middle || (secondary && mods.shift) {
                Drag::Pan
            } else if secondary || mods.alt || tool == Tool::Navigate {
                Drag::Orbit
            } else {
                self.begin_drag(&view, p, mods)
            });
        }

        if resp.dragged() {
            let delta = resp.drag_delta();
            let p = pointer.unwrap_or(rect.center());
            match self.drag.take() {
                Some(Drag::Orbit) => {
                    self.cam.yaw -= delta.x * 0.008;
                    self.cam.pitch = (self.cam.pitch + delta.y * 0.008).clamp(-1.55, 1.55);
                    self.drag = Some(Drag::Orbit);
                }
                Some(Drag::Pan) => {
                    let k = view.px_to_world(1.0, self.cam.dist);
                    self.cam.target = self.cam.target - view.right * (delta.x * k) + view.up * (delta.y * k);
                    self.drag = Some(Drag::Pan);
                }
                Some(Drag::Sculpt { mut stroke, mut last, mut dabs }) => {
                    // dabs evenly spaced along the pointer path, not one per frame
                    let spacing = (self.radius_px * 0.2).max(2.0);
                    let lag = self.lazy * self.radius_px * 1.5;
                    while last.distance(p) >= spacing + lag {
                        let step = (p - last).normalized() * spacing;
                        last += step;
                        self.sculpt_at(&view, last, step, &mut stroke, mods.shift, self.subtract ^ ctrl);
                        dabs += 1;
                        if dabs % 24 == 0 {
                            self.grid = TriGrid::build(&self.target);
                        }
                    }
                    self.drag = Some(Drag::Sculpt { stroke, last, dabs });
                }
                Some(Drag::Grab { start, z, side, verts }) => {
                    let total = p - start;
                    let k = view.px_to_world(1.0, z);
                    let mv = view.right * (total.x * k) - view.up * (total.y * k);
                    for (i, w, orig) in &verts {
                        let m = if self.symmetry && orig.x * side < 0.0 { mv.mirror_x() } else { mv };
                        self.target.pos[*i as usize] = *orig + m * *w;
                    }
                    self.target.update_normals();
                    self.target_dirty = true;
                    self.drag = Some(Drag::Grab { start, z, side, verts });
                }
                Some(Drag::MoveVert { v, mirror }) => {
                    let (o, d) = view.ray(p);
                    if let Some(h) = self.grid.raycast(&self.target, o, d, 0.0, f32::MAX) {
                        self.edit.pos[v as usize] = h.p;
                        if let Some(m) = mirror {
                            let mp = h.p.mirror_x();
                            self.edit.pos[m as usize] = self.grid.closest(&self.target, mp).map_or(mp, |c| c.p);
                        }
                        self.edit.update_normals();
                    }
                    self.drag = Some(Drag::MoveVert { v, mirror });
                }
                Some(Drag::MoveSel { start, z, verts, mode, center }) => {
                    let total = p - start;
                    let k = view.px_to_world(1.0, z);
                    let mv = view.right * (total.x * k) - view.up * (total.y * k);
                    let sculpt = self.stage == Stage::Sculpt;
                    let (f, ang) = ((1.0 + total.x * 0.006).max(0.05), total.x * 0.01);
                    let (ax, ca, sa) = (view.fwd, ang.cos(), ang.sin());
                    for (i, orig) in &verts {
                        let d = *orig - center;
                        let q = match mode {
                            1 => center + d * f,
                            // Rodrigues rotation about the view axis
                            2 => center + d * ca + ax.cross(d) * sa + ax * (ax.dot(d) * (1.0 - ca)),
                            _ => *orig + mv,
                        };
                        if sculpt {
                            self.target.pos[*i as usize] = q;
                        } else {
                            self.edit.pos[*i as usize] = if self.stage == Stage::Retopo { self.grid.closest(&self.target, q).map_or(q, |h| h.p) } else { q };
                        }
                    }
                    if sculpt {
                        self.target.update_normals();
                        self.target_dirty = true;
                    } else {
                        self.edit.update_normals();
                    }
                    self.drag = Some(Drag::MoveSel { start, z, verts, mode, center });
                }
                Some(Drag::Stroke(mut pts)) => {
                    let (o, d) = view.ray(p);
                    if let Some(h) = self.grid.raycast(&self.target, o, d, 0.0, f32::MAX) {
                        if (h.p - *pts.last().unwrap()).len() > self.model_size * self.topo_spacing * 0.2 {
                            pts.push(h.p);
                        }
                    }
                    self.drag = Some(Drag::Stroke(pts));
                }
                Some(Drag::RelaxBrush) => {
                    if delta.length() > 0.0 {
                        self.relax_dab(&view, p);
                    }
                    self.drag = Some(Drag::RelaxBrush);
                }
                Some(Drag::TexPaint { mut last }) => {
                    let spacing = (self.radius_px * 0.15).max(1.5);
                    while last.distance(p) >= spacing {
                        last += (p - last).normalized() * spacing;
                        self.tex_dab(&view, last, ctrl);
                    }
                    self.drag = Some(Drag::TexPaint { last });
                }
                other => self.drag = other,
            }
        }
        if resp.drag_stopped() {
            match self.drag.take() {
                Some(Drag::Sculpt { .. } | Drag::Grab { .. }) => self.after_target_change(),
                Some(Drag::MoveSel { .. }) => {
                    if self.stage == Stage::Sculpt {
                        self.after_target_change();
                    } else {
                        self.edit.refresh();
                    }
                }
                Some(Drag::BoxSel { start }) => {
                    if let Some(p) = pointer {
                        self.box_select(&view, Rect::from_two_pos(start, p), mods.shift, ctrl);
                    }
                }
                Some(Drag::MoveVert { v, mirror }) => {
                    if let Some(p) = pointer {
                        self.merge_on_drop(&view, p, v, mirror);
                    }
                }
                Some(Drag::Stroke(pts)) => self.finish_stroke(pts),
                Some(Drag::Knife { start }) => {
                    if let Some(p) = pointer {
                        self.knife(&view, start, p);
                    }
                }
                _ => {}
            }
        }

        if resp.clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                match tool {
                    Tool::Build => self.build_click(&view, p),
                    Tool::Delete => self.delete_click(&view, p),
                    Tool::Seam => self.select_edge_click(&view, p, mods.shift),
                    Tool::Extend => self.extend_click(&view, p),
                    Tool::Loop => self.loop_click(&view, p),
                    Tool::PatchFill => self.fill_click(&view, p),
                    Tool::Select => self.select_click(&view, p, mods.shift),
                    Tool::Paint | Tool::Erase | Tool::PaintMask => {
                        self.snapshot_paint();
                        self.tex_dab(&view, p, ctrl);
                    }
                    Tool::Picker => {
                        if let Some((c, _)) = self.paint_hit(&view, p) {
                            if let Some(col) = self.painter.pick(&self.scene.tex.lock().unwrap(), c) {
                                self.brush.color = col;
                                self.brush.chan[0] = true;
                                self.tools[self.stage.idx()] = Tool::Paint;
                                self.status = "Picked colour into the brush".into();
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        if resp.double_clicked() && (tool == Tool::Seam || (tool == Tool::Select && self.elem == Elem::Edge)) {
            if let Some(p) = resp.interact_pointer_pos() {
                let e = if self.stage == Stage::Sculpt { self.pick_target_edge(&view, p) } else { self.pick_edge(&view, p, false) };
                if let Some(e) = e {
                    if !mods.shift {
                        self.sel.edges.clear();
                    }
                    let lp = self.sel_mesh().edge_loop(e);
                    self.status = format!("Selected a loop of {} edges", lp.len());
                    self.sel.edges.extend(lp);
                }
            }
        }

        // keyboard
        let (undo, redo, frame, esc, enter, sym, del, all, smaller, bigger) = ui.input(|i| {
            let cmd = i.modifiers.command;
            (
                cmd && i.key_pressed(egui::Key::Z) && !i.modifiers.shift,
                cmd && (i.key_pressed(egui::Key::Y) || (i.modifiers.shift && i.key_pressed(egui::Key::Z))),
                !cmd && i.key_pressed(egui::Key::F),
                i.key_pressed(egui::Key::Escape),
                i.key_pressed(egui::Key::Enter),
                !cmd && i.key_pressed(egui::Key::X),
                i.key_pressed(egui::Key::Delete),
                !cmd && i.key_pressed(egui::Key::A),
                i.key_pressed(egui::Key::OpenBracket),
                i.key_pressed(egui::Key::CloseBracket),
            )
        });
        if !ui.ctx().text_edit_focused() {
            if undo { self.undo(); }
            if redo { self.redo(); }
            if frame { self.frame_all(); }
            if esc { self.cancel_pending(); self.sel.clear(); }
            if enter && self.pending.len() == 3 { self.finish_face(); }
            if sym { self.symmetry = !self.symmetry; }
            if smaller { self.radius = (self.radius / 1.15).max(0.01); }
            let keys = ui.input(|i| i.events.iter().filter_map(|e| match e {
                egui::Event::Key { key, pressed: true, modifiers, .. } if !modifiers.command && !modifiers.alt => Some(*key),
                _ => None,
            }).collect::<Vec<_>>());
            for k in keys {
                if let Some(&t) = stage_tools(self.stage).iter().find(|t| tool_key(**t) == Some(k)) {
                    self.tools[self.stage.idx()] = t;
                    self.pending.clear();
                }
                match k {
                    egui::Key::Num7 if ui.input(|i| i.modifiers.shift) => self.view_from(0.0, 1.5),
                    egui::Key::Num8 if ui.input(|i| i.modifiers.shift) => self.view_from(0.0, 0.0),
                    egui::Key::Num9 if ui.input(|i| i.modifiers.shift) => self.view_from(std::f32::consts::FRAC_PI_2, 0.0),
                    _ => {}
                }
            }
            if bigger { self.radius = (self.radius * 1.15).min(1.0); }
            if tool == Tool::Select {
                if all {
                    {
                        let m = if self.stage == Stage::Sculpt { &self.target } else { &self.edit };
                        edit_ops::select_all(m, &mut self.sel, self.elem);
                    }
                }
                if del && self.sel.len(self.elem) > 0 {
                    self.edit_sel(|m, s, e| {
                        let n = edit_ops::delete(m, s, e);
                        s.clear();
                        format!("Deleted {n} faces")
                    });
                }
            }
        }

        self.loop_hover = None;
        if tool == Tool::Loop && self.drag.is_none() {
            if let Some(p) = resp.hover_pos() {
                self.loop_hover = self.loop_pick(&view, p);
            }
        }
        // screenshots for docs show no brush cursor unless a script is driving the pointer
        let quiet = self.screenshot.is_some() && self.steps.is_empty() && self.script_end == 0;
        self.paint_scene(ui, rect, &view, if (hovered || self.drag.is_some()) && !quiet { pointer } else { None });
    }

    /// Decide what a left-drag starting at `p` does with the current tool.
    fn begin_drag(&mut self, view: &View, p: Pos2, mods: egui::Modifiers) -> Drag {
        let tool = self.tool();
        let (o, d) = view.ray(p);
        let hit = self.grid.raycast(&self.target, o, d, 0.0, f32::MAX);
        match tool {
            t if t.sculpt_brush().is_some() => {
                let Some(h) = hit else { return Drag::Orbit };
                self.snapshot();
                let z = (h.p - view.eye).dot(view.fwd);
                let mut stroke = Box::new(sculpt::Stroke::new(&self.target, view.px_to_world(self.radius_px, z)));
                if self.dyntopo && self.target.faces.iter().any(|f| f.len() != 3) {
                    self.target.triangulate();
                    self.after_target_change();
                    stroke = Box::new(sculpt::Stroke::new(&self.target, view.px_to_world(self.radius_px, z)));
                }
                self.sculpt_at(view, p, Vec2::ZERO, &mut stroke, mods.shift, self.subtract ^ (mods.ctrl || mods.command));
                Drag::Sculpt { stroke, last: p, dabs: 1 }
            }
            Tool::Grab => {
                let Some(h) = hit else { return Drag::Orbit };
                self.snapshot();
                let z = (h.p - view.eye).dot(view.fwd);
                let r = view.px_to_world(self.radius_px, z);
                let mut verts = Vec::new();
                for (i, q) in self.target.pos.iter().enumerate() {
                    let dist = (*q - h.p).len().min(if self.symmetry { (*q - h.p.mirror_x()).len() } else { f32::MAX });
                    let w = falloff(dist / r) * self.strength.max(0.05) * 2.0 * (1.0 - self.mask.get(i).copied().unwrap_or(0.0));
                    if w > 0.0 {
                        verts.push((i as u32, w.min(1.0), *q));
                    }
                }
                Drag::Grab { start: p, z, side: h.p.x.signum(), verts }
            }
            Tool::Pencil | Tool::Tube => hit.map_or(Drag::Orbit, |h| Drag::Stroke(vec![h.p])),
            Tool::Knife => Drag::Knife { start: p },
            Tool::Move => match self.pick_vertex(view, p) {
                Some(v) => {
                    self.snapshot();
                    let mirror = if self.symmetry { self.find_mirror(v) } else { None };
                    Drag::MoveVert { v, mirror }
                }
                None => Drag::Orbit,
            },
            Tool::Relax if hit.is_some() => {
                self.snapshot();
                Drag::RelaxBrush
            }
            Tool::Select => {
                if let Some(z) = self.grab_selection(view, p, mods.shift) {
                    self.snapshot();
                    let m = self.sel_mesh();
                    let verts: Vec<(u32, V3)> = self.sel.touched_verts(m, self.elem).into_iter().map(|v| (v, m.pos[v as usize])).collect();
                    let center = verts.iter().fold(V3::default(), |a, v| a + v.1) * (1.0 / verts.len().max(1) as f32);
                    let mode = if mods.ctrl || mods.command { if mods.shift { 2 } else { 1 } } else { self.sel_xform };
                    Drag::MoveSel { start: p, z, verts, mode, center }
                } else if self.touch_ui && !mods.shift {
                    Drag::Orbit
                } else {
                    Drag::BoxSel { start: p }
                }
            }
            Tool::Paint | Tool::Erase | Tool::PaintMask => {
                if self.paint_hit(view, p).is_none() {
                    return Drag::Orbit;
                }
                self.snapshot_paint();
                self.tex_dab(view, p, mods.ctrl || mods.command);
                Drag::TexPaint { last: p }
            }
            _ => Drag::Orbit,
        }
    }

    /// One sculpt dab under screen point `sp` (and its mirror with symmetry on).
    fn sculpt_at(&mut self, view: &View, sp: Pos2, travel: Vec2, stroke: &mut sculpt::Stroke, smooth: bool, negative: bool) {
        let (o, d) = view.ray(sp);
        let Some(h) = self.grid.raycast(&self.target, o, d, 0.0, f32::MAX) else { return };
        let Some(mut brush) = self.tool().sculpt_brush() else { return };
        if smooth && !matches!(brush, Brush::Mask | Brush::Paint) {
            brush = Brush::Smooth;
        }
        let z = (h.p - view.eye).dot(view.fwd);
        let r = view.px_to_world(self.radius_px, z);
        if self.mask.len() != self.target.pos.len() {
            self.mask = vec![0.0; self.target.pos.len()];
        }
        let deforms = !matches!(brush, Brush::Mask | Brush::Paint);
        if self.dyntopo && deforms && sculpt::refine(&mut self.target, &mut self.mask, h.p, r, (r * self.detail).max(self.model_size * 1e-3)) {
            // new triangles: fresh adjacency, picking grid and a full upload
            *stroke = sculpt::Stroke::new(&self.target, r);
            self.grid = TriGrid::build(&self.target);
            self.target_dirty = true;
            self.health = None;
        }
        let k = view.px_to_world(1.0, z);
        let drag = view.right * (travel.x * k) - view.up * (travel.y * k);
        let strength = if self.use_pressure { self.strength * self.pressure } else { self.strength };
        let params = sculpt::DabParams { brush, radius: r, strength, negative, color: self.brush.color, curve: self.curve, drag };
        // every copy of the dab: radial copies around the vertical axis, each mirrored in X
        let mut centers = Vec::new();
        let n = self.radial.max(1);
        let c0 = self.model_center;
        for i in 0..n {
            let a = std::f32::consts::TAU * i as f32 / n as f32;
            let d = h.p - c0;
            let (ca, sa) = (a.cos(), a.sin());
            let q = c0 + v3(d.x * ca + d.z * sa, d.y, -d.x * sa + d.z * ca);
            let dq = v3(drag.x * ca + drag.z * sa, drag.y, -drag.x * sa + drag.z * ca);
            centers.push((q, dq));
            if self.symmetry && q.x.abs() > r * 0.05 {
                centers.push((q.mirror_x(), dq.mirror_x()));
            }
        }
        let mut touched = Vec::new();
        for (q, dq) in centers {
            let pp = sculpt::DabParams { drag: dq, ..params };
            touched.extend(sculpt::dab(&mut self.target, &mut self.mask, stroke, q, &pp));
        }
        self.patch_target(&touched, &stroke.nb);
    }

    /// Copy moved vertices (and their neighbours, whose normals changed) into the GPU buffer,
    /// so a stroke on a dense model uploads a few kilobytes instead of the whole mesh.
    fn patch_target(&mut self, ids: &[u32], nb: &[Vec<u32>]) {
        if self.target_dirty {
            return; // a full upload is coming anyway
        }
        let mut buf = self.scene.target.lock().unwrap();
        if buf.verts.len() != self.target.pos.len() * render::MESH_STRIDE {
            self.target_dirty = true;
            return;
        }
        let t = &self.target;
        let (mut lo, mut hi) = (usize::MAX, 0);
        let mut put = |i: usize, buf: &mut render::MeshBuf| {
            let (p, n) = (t.pos[i], t.vnorm[i]);
            let o = i * render::MESH_STRIDE;
            buf.verts[o..o + 6].copy_from_slice(&[p.x, p.y, p.z, n.x, n.y, n.z]);
            if self.target_col {
                if let Some(c) = t.col.get(i) {
                    buf.verts[o + 8..o + 11].copy_from_slice(c);
                }
            }
            buf.verts[o + 11] = 1.0 - self.mask.get(i).copied().unwrap_or(0.0);
            lo = lo.min(o);
            hi = hi.max(o + render::MESH_STRIDE);
        };
        for &i in ids {
            put(i as usize, &mut buf);
            for &j in nb.get(i as usize).map_or(&[][..], |v| v.as_slice()) {
                put(j as usize, &mut buf);
            }
        }
        if lo < hi {
            buf.mark(lo, hi);
        }
    }

    /// Hit on the edit mesh for painting: (point, distance along the ray).
    fn paint_hit(&mut self, view: &View, p: Pos2) -> Option<(V3, f32)> {
        let key = paint::mesh_key(&self.edit);
        if self.edit_grid.as_ref().map(|g| g.0) != Some(key) {
            self.edit_grid = Some((key, TriGrid::build(&self.edit)));
        }
        let (o, d) = view.ray(p);
        let h = self.edit_grid.as_ref()?.1.raycast(&self.edit, o, d, 0.0, f32::MAX)?;
        Some((h.p, h.t))
    }

    fn tex_dab(&mut self, view: &View, sp: Pos2, invert: bool) {
        let Some((c, _)) = self.paint_hit(view, sp) else { return };
        let z = (c - view.eye).dot(view.fwd);
        let r = view.px_to_world(self.radius_px, z);
        let mode = match self.tool() {
            Tool::Erase => PaintMode::Erase,
            Tool::PaintMask => PaintMode::Mask,
            _ => PaintMode::Paint,
        };
        if mode == PaintMode::Paint && self.painter.layers.get(self.painter.active).map_or(false, |l| l.fill.is_some()) {
            // fill layers hold no pixels: start a paint layer above
            let n = self.painter.size * self.painter.size;
            let at = self.painter.active + 1;
            self.painter.layers.insert(at, paint::Layer::paint(&format!("Paint {}", self.painter.layers.len()), n));
            self.painter.active = at;
            self.status = "Added a paint layer above the fill layer".into();
        }
        let to_eye = (view.eye - c).norm();
        let mut tex = self.scene.tex.lock().unwrap();
        self.painter.dab(&mut tex, c, r, to_eye, &self.brush, mode, invert);
        if self.symmetry && c.x.abs() > r * 0.1 {
            self.painter.dab(&mut tex, c.mirror_x(), r, to_eye.mirror_x(), &self.brush, mode, invert);
        }
    }

    /// Is `p` (on or near the target) visible from the camera? Only checked with occlusion on.
    fn seen(&self, view: &View, p: V3) -> bool {
        if !self.occlusion || !matches!(self.stage, Stage::Retopo | Stage::Unwrap) {
            return true;
        }
        let dvec = p - view.eye;
        let dist = dvec.len();
        self.grid.raycast(&self.target, view.eye, dvec * (1.0 / dist), 0.0, dist - self.model_size * 0.01).is_none()
    }

    fn merge_on_drop(&mut self, view: &View, p: Pos2, v: u32, mirror: Option<u32>) {
        // "Merge on Drop": a point released on another point joins it
        let lim = if self.touch_ui { 26.0 } else { 14.0 };
        let other = (0..self.edit.pos.len() as u32)
            .filter(|&i| i != v && Some(i) != mirror)
            .filter_map(|i| view.project(self.edit.pos[i as usize]).map(|(s, _)| (s.distance(p), i)))
            .filter(|(d, i)| *d < lim && self.seen(view, self.edit.pos[*i as usize]))
            .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        if let Some((_, keep)) = other {
            let keep_pos = self.edit.pos[keep as usize];
            self.edit.merge_verts(keep, v);
            if mirror.is_some() {
                // indices shift after compaction; find the mirrored pair again by position
                let mp = keep_pos.mirror_x();
                let lim = self.model_size * 0.01;
                let near: Vec<u32> = (0..self.edit.pos.len() as u32).filter(|&i| (self.edit.pos[i as usize] - mp).len() < lim).collect();
                if near.len() == 2 {
                    self.edit.merge_verts(near[0], near[1]);
                }
            }
            self.status = "Merged points".into();
        }
    }

    // ------------------------------------------------------------------ selection

    /// Front-facing test for target elements (the target can be too dense to ray-test each).
    fn faces_eye(&self, view: &View, p: V3, n: V3) -> bool {
        n.dot(view.eye - p) > 0.0
    }

    fn pick_sel_vertex(&self, view: &View, p: Pos2) -> Option<u32> {
        if self.stage != Stage::Sculpt {
            return self.pick_vertex(view, p);
        }
        let lim = if self.touch_ui { 26.0 } else { 14.0 };
        let m = &self.target;
        m.pos
            .iter()
            .enumerate()
            .filter(|(i, q)| self.faces_eye(view, **q, m.vnorm[*i]))
            .filter_map(|(i, q)| view.project(*q).map(|(s, _)| (s.distance(p), i as u32)))
            .filter(|x| x.0 < lim)
            .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap())
            .map(|x| x.1)
    }

    fn pick_target_edge(&self, view: &View, p: Pos2) -> Option<(u32, u32)> {
        let f = self.pick_sel_face(view, p)?;
        let face = &self.target.faces[f];
        edit_ops::face_edges(face)
            .filter_map(|e| Some((seg_dist(p, view.project(self.target.pos[e.0 as usize])?.0, view.project(self.target.pos[e.1 as usize])?.0), e)))
            .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap())
            .map(|x| x.1)
    }

    fn pick_edit_face(&self, view: &View, p: Pos2) -> Option<usize> {
        let (o, d) = view.ray(p);
        let mut best: Option<(f32, usize)> = None;
        for (ti, t) in self.edit.tris.iter().enumerate() {
            if let Some((tt, _, _)) = ray_tri(o, d, self.edit.pos[t[0] as usize], self.edit.pos[t[1] as usize], self.edit.pos[t[2] as usize]) {
                if tt > 0.0 && best.map_or(true, |b| tt < b.0) {
                    best = Some((tt, self.edit.tri_face[ti] as usize));
                }
            }
        }
        best.map(|b| b.1)
    }

    fn pick_sel_face(&self, view: &View, p: Pos2) -> Option<usize> {
        if self.stage == Stage::Sculpt {
            let (o, d) = view.ray(p);
            let h = self.grid.raycast(&self.target, o, d, 0.0, f32::MAX)?;
            return Some(self.target.tri_face[h.tri as usize] as usize);
        }
        self.pick_edit_face(view, p)
    }

    /// The element under `p` in the current mode.
    fn pick_elem(&self, view: &View, p: Pos2) -> Option<(Option<u32>, Option<(u32, u32)>, Option<usize>)> {
        match self.elem {
            Elem::Vertex => self.pick_sel_vertex(view, p).map(|v| (Some(v), None, None)),
            Elem::Edge => if self.stage == Stage::Sculpt { self.pick_target_edge(view, p) } else { self.pick_edge(view, p, false) }.map(|e| (None, Some(e), None)),
            Elem::Face => self.pick_sel_face(view, p).map(|f| (None, None, Some(f))),
        }
    }

    fn is_selected(&self, e: &(Option<u32>, Option<(u32, u32)>, Option<usize>)) -> bool {
        e.0.map_or(false, |v| self.sel.verts.contains(&v)) || e.1.map_or(false, |x| self.sel.edges.contains(&x)) || e.2.map_or(false, |f| self.sel.faces.contains(&f))
    }

    fn toggle(&mut self, e: (Option<u32>, Option<(u32, u32)>, Option<usize>), on: bool) {
        if let Some(v) = e.0 {
            if on { self.sel.verts.insert(v); } else { self.sel.verts.remove(&v); }
        }
        if let Some(x) = e.1 {
            if on { self.sel.edges.insert(x); } else { self.sel.edges.remove(&x); }
        }
        if let Some(f) = e.2 {
            if on { self.sel.faces.insert(f); } else { self.sel.faces.remove(&f); }
        }
    }

    fn select_click(&mut self, view: &View, p: Pos2, add: bool) {
        match self.pick_elem(view, p) {
            Some(e) => {
                let was = self.is_selected(&e);
                if !add {
                    self.sel.clear();
                }
                self.toggle(e, !(add && was));
            }
            None if !add => self.sel.clear(),
            None => {}
        }
    }

    /// Starting a drag on an element: make sure it is selected and return the depth to move at.
    fn grab_selection(&mut self, view: &View, p: Pos2, add: bool) -> Option<f32> {
        let e = self.pick_elem(view, p)?;
        if !self.is_selected(&e) {
            if !add {
                self.sel.clear();
            }
            self.toggle(e, true);
        }
        let m = self.sel_mesh();
        let c = self.sel.touched_verts(m, self.elem).iter().fold(V3::default(), |a, &v| a + m.pos[v as usize]);
        let n = self.sel.touched_verts(m, self.elem).len().max(1) as f32;
        Some((c * (1.0 / n) - view.eye).dot(view.fwd))
    }

    fn box_select(&mut self, view: &View, r: Rect, add: bool, remove: bool) {
        if !add && !remove {
            self.sel.clear();
        }
        let sculpt = self.stage == Stage::Sculpt;
        let m = if sculpt { &self.target } else { &self.edit };
        let inside = |q: V3| view.project(q).map_or(false, |(s, _)| r.contains(s));
        let vis = |q: V3, n: V3| if sculpt { self.faces_eye(view, q, n) } else { self.seen(view, q) };
        let mut hits: (Vec<u32>, Vec<(u32, u32)>, Vec<usize>) = Default::default();
        match self.elem {
            Elem::Vertex => hits.0 = (0..m.pos.len()).filter(|&i| inside(m.pos[i]) && vis(m.pos[i], m.vnorm[i])).map(|i| i as u32).collect(),
            Elem::Edge => {
                hits.1 = m
                    .edge_counts()
                    .into_keys()
                    .filter(|e| {
                        let (a, b) = (m.pos[e.0 as usize], m.pos[e.1 as usize]);
                        inside(a) && inside(b) && vis((a + b) * 0.5, (m.vnorm[e.0 as usize] + m.vnorm[e.1 as usize]).norm())
                    })
                    .collect()
            }
            Elem::Face => hits.2 = (0..m.faces.len()).filter(|&f| { let c = m.face_center(f); inside(c) && vis(c, m.face_normal(f)) }).collect(),
        }
        for v in hits.0 {
            if remove { self.sel.verts.remove(&v); } else { self.sel.verts.insert(v); }
        }
        for e in hits.1 {
            if remove { self.sel.edges.remove(&e); } else { self.sel.edges.insert(e); }
        }
        for f in hits.2 {
            if remove { self.sel.faces.remove(&f); } else { self.sel.faces.insert(f); }
        }
        self.status = format!("{} selected", self.sel.len(self.elem));
    }

    /// Relax brush on the edit mesh, snapped to the target.
    fn relax_dab(&mut self, view: &View, p: Pos2) {
        let (o, d) = view.ray(p);
        let Some(h) = self.grid.raycast(&self.target, o, d, 0.0, f32::MAX) else { return };
        let z = (h.p - view.eye).dot(view.fwd);
        let r = view.px_to_world(self.radius_px, z);
        let mut w = vec![0.0f32; self.edit.pos.len()];
        let mut ids = Vec::new();
        for (i, q) in self.edit.pos.iter().enumerate() {
            let mut dist = (*q - h.p).len();
            if self.symmetry {
                dist = dist.min((*q - h.p.mirror_x()).len());
            }
            let x = falloff(dist / r) * self.strength;
            if x > 0.0 {
                w[i] = x;
                ids.push(i as u32);
            }
        }
        if ids.is_empty() {
            return;
        }
        let t = (2.0 * (self.strength - 0.5)).clamp(0.0, 1.0);
        let extra = 15.0 * t * t;
        let pin = self.stage == Stage::Retopo;
        self.edit.relax(&w, pin);
        let mut i = 0.0;
        while i < extra {
            let s = (extra - i).min(1.0);
            let ws: Vec<f32> = w.iter().map(|x| x * s).collect();
            self.edit.relax(&ws, pin);
            i += 1.0;
        }
        self.snap_verts(&ids);
        self.edit.update_normals();
    }

    fn pick_vertex(&self, view: &View, p: Pos2) -> Option<u32> {
        let lim = if self.touch_ui { 26.0 } else { 14.0 };
        let mut best: Option<(f32, u32)> = None;
        for (i, q) in self.edit.pos.iter().enumerate() {
            if let Some((s, _)) = view.project(*q) {
                let d = s.distance(p);
                if d < lim && best.map_or(true, |b| d < b.0) && self.seen(view, *q) {
                    best = Some((d, i as u32));
                }
            }
        }
        best.map(|b| b.1)
    }

    fn find_mirror(&self, v: u32) -> Option<u32> {
        let p = self.edit.pos[v as usize];
        if p.x.abs() < self.model_size * 0.002 {
            return None;
        }
        let mp = p.mirror_x();
        let lim = self.model_size * 0.01;
        self.edit
            .pos
            .iter()
            .enumerate()
            .filter(|(i, q)| *i as u32 != v && (**q - mp).len() < lim)
            .min_by(|a, b| (*a.1 - mp).len().partial_cmp(&(*b.1 - mp).len()).unwrap())
            .map(|(i, _)| i as u32)
    }

    fn build_click(&mut self, view: &View, p: Pos2) {
        let v = match self.pick_vertex(view, p) {
            Some(v) => v,
            None => {
                let (o, d) = view.ray(p);
                let Some(h) = self.grid.raycast(&self.target, o, d, 0.0, f32::MAX) else { return };
                let mut q = h.p;
                if self.symmetry && q.x.abs() < self.model_size * 0.006 {
                    q.x = 0.0;
                }
                self.edit.pos.push(q);
                self.edit.vnorm.push(interp_v3(&self.target, &self.target.vnorm, &h));
                (self.edit.pos.len() - 1) as u32
            }
        };
        if self.pending.contains(&v) {
            return;
        }
        self.pending.push(v);
        if self.pending.len() == 4 {
            self.finish_face();
        } else {
            self.status = format!("Point {} of 4", self.pending.len());
        }
    }

    fn cancel_pending(&mut self) {
        self.pending.clear();
        // drop points that never became part of a face
        let used: HashSet<u32> = self.edit.faces.iter().flatten().copied().collect();
        if used.len() != self.edit.pos.len() {
            self.edit.compact();
        }
    }

    fn finish_face(&mut self) {
        if self.pending.len() < 3 {
            return;
        }
        self.snapshot();
        let view = View::new(&self.cam, Rect::from_min_size(Pos2::ZERO, Vec2::splat(100.0)));
        let mut face = std::mem::take(&mut self.pending);
        // order the corners around their centre as seen from the camera, so taps in any order
        // make a clean quad, and wind it to face the viewer
        let c = face.iter().fold(V3::default(), |a, &i| a + self.edit.pos[i as usize]) * (1.0 / face.len() as f32);
        face.sort_by(|&a, &b| {
            let ang = |i: u32| {
                let d = self.edit.pos[i as usize] - c;
                d.dot(view.up).atan2(d.dot(view.right))
            };
            ang(a).partial_cmp(&ang(b)).unwrap()
        });
        self.edit.faces.push(face.clone());
        let fi = self.edit.faces.len() - 1;
        if self.edit.face_normal(fi).dot(view.eye - c) < 0.0 {
            self.edit.faces[fi].reverse();
        }
        if self.symmetry {
            self.mirror_face(fi);
        }
        self.edit.clear_uv();
        self.edit.refresh();
        self.status = format!("Built face #{}", self.edit.faces.len());
    }

    /// Add the X-mirrored copy of face `fi`, reusing points already on the other side.
    fn mirror_face(&mut self, fi: usize) {
        {
            let lim = self.model_size * 0.006;
            let xs = self.edit.faces[fi].iter().map(|&v| self.edit.pos[v as usize].x);
            let (lo, hi) = xs.fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(x), b.max(x)));
            if lo < -lim && hi > lim {
                return; // straddles the centre line: it is its own mirror
            }
            let mut mf = Vec::new();
            for &v in &self.edit.faces[fi].clone() {
                let p = self.edit.pos[v as usize];
                if p.x.abs() < lim {
                    mf.push(v);
                } else {
                    let mp = p.mirror_x();
                    let found = self.edit.pos.iter().position(|q| (*q - mp).len() < lim);
                    mf.push(match found {
                        Some(i) => i as u32,
                        None => {
                            let q = self.grid.closest(&self.target, mp).map_or(mp, |h| h.p);
                            self.edit.pos.push(q);
                            (self.edit.pos.len() - 1) as u32
                        }
                    });
                }
            }
            let mut sorted = mf.clone();
            sorted.sort_unstable();
            let mut orig = self.edit.faces[fi].clone();
            orig.sort_unstable();
            if sorted != orig {
                mf.reverse();
                self.edit.faces.push(mf);
            }
        }
    }

    fn finish_stroke(&mut self, pts: Vec<V3>) {
        if pts.len() < 2 {
            return;
        }
        if self.tool() == Tool::Tube {
            self.tube_from_stroke(&pts);
            return;
        }
        if self.pencil_auto {
            self.pencil_stroke(pts);
            return;
        }
        self.strokes.push(pts);
        if self.strokes.len() >= 2 {
            self.fill_strokes();
        } else {
            self.status = "Stroke drawn: draw a second stroke to fill between, or press Make Strip".into();
        }
    }

    /// Pencil: a stroke beside an open border fills the gap to it, joined to the
    /// border's points; anywhere else it becomes a free strip one quad wide.
    fn pencil_stroke(&mut self, pts: Vec<V3>) {
        let step = self.topo_spacing * self.model_size;
        if let Some(path) = self.border_path(&pts, step * 1.8) {
            let a: Vec<V3> = path.iter().map(|&v| self.edit.pos[v as usize]).collect();
            let b = resample(&pts, a.len());
            let gap = a.iter().zip(&b).map(|(p, q)| (*p - *q).len()).sum::<f32>() / a.len() as f32;
            if gap > step * 0.4 {
                let n = self.build_patch(&blend_rows(&a, &b, step), step * 0.45);
                self.status = format!("Joined {n} quads to the border");
                return;
            }
        }
        let cols = ((stroke_len(&pts) / step).round() as usize).max(1);
        let row = resample(&pts, cols + 1);
        let side = |s: f32| -> Vec<V3> {
            (0..row.len())
                .map(|i| {
                    let t = (row[(i + 1).min(row.len() - 1)] - row[i.saturating_sub(1)]).norm();
                    let nrm = self.grid.closest(&self.target, row[i]).map_or(v3(0.0, 1.0, 0.0), |h| interp_v3(&self.target, &self.target.vnorm, &h));
                    row[i] + nrm.cross(t).norm() * (step * s)
                })
                .collect()
        };
        let rows = [side(-0.5), side(0.5)];
        let n = self.build_patch(&rows, step * 0.45);
        self.status = format!("Made a strip of {n} quads");
    }

    /// Run of open-border points from near the stroke's start to near its end, on the side of
    /// the border that faces the stroke (a strip's border is a loop with two long sides).
    fn border_path(&self, stroke: &[V3], reach: f32) -> Option<Vec<u32>> {
        let mut nb: std::collections::HashMap<u32, Vec<u32>> = Default::default();
        for ((x, y), c) in self.edit.edge_counts() {
            if c == 1 {
                nb.entry(x).or_default().push(y);
                nb.entry(y).or_default().push(x);
            }
        }
        let nearest = |p: V3| nb.keys().map(|&v| ((self.edit.pos[v as usize] - p).len(), v)).filter(|x| x.0 < reach).min_by(|x, y| x.0.partial_cmp(&y.0).unwrap()).map(|x| x.1);
        let (s, t) = (nearest(stroke[0])?, nearest(stroke[stroke.len() - 1])?);
        if s == t {
            return None;
        }
        let to_stroke = |v: u32| stroke.iter().map(|q| (*q - self.edit.pos[v as usize]).len()).fold(f32::MAX, f32::min);
        let mut best: Option<(f32, Vec<u32>)> = None;
        for &first in &nb[&s] {
            let mut path = vec![s, first];
            while *path.last().unwrap() != t && path.len() <= nb.len() {
                let (cur, prev) = (path[path.len() - 1], path[path.len() - 2]);
                // follow the border; at a pinch point take the turn nearest the stroke
                let next = nb[&cur].iter().copied().filter(|&w| w != prev && !path.contains(&w)).min_by(|&x, &y| to_stroke(x).partial_cmp(&to_stroke(y)).unwrap());
                match next {
                    Some(w) => path.push(w),
                    None => break,
                }
            }
            if *path.last().unwrap() == t {
                let score = path.iter().map(|&v| to_stroke(v)).sum::<f32>() / path.len() as f32;
                if best.as_ref().map_or(true, |b| score < b.0) {
                    best = Some((score, path));
                }
            }
        }
        let (score, path) = best?;
        // a border far from the stroke is not something to join to
        (score < reach * 3.0).then_some(path)
    }

    /// Rings of quads wrapped around the limb the stroke runs along.
    fn tube_from_stroke(&mut self, pts: &[V3]) {
        let step = self.topo_spacing * self.model_size;
        let n_rings = ((stroke_len(pts) / step).round() as usize).max(1) + 1;
        // axis: halfway between the stroke and the far wall of the limb
        let eps = self.model_size * 1e-3;
        let mut axis: Vec<(V3, f32, V3)> = Vec::new();
        for p in resample(pts, n_rings) {
            let Some(h) = self.grid.closest(&self.target, p) else { continue };
            let n = interp_v3(&self.target, &self.target.vnorm, &h).norm();
            let Some(q) = self.grid.raycast(&self.target, h.p - n * eps, -n, eps, self.model_size) else { continue };
            axis.push(((h.p + q.p) * 0.5, (h.p - q.p).len() * 0.5, n));
        }
        if axis.len() < 2 {
            self.status = "Tube: drag along a limb (no far side found under the stroke)".into();
            return;
        }
        for _ in 0..3 {
            let old = axis.clone();
            for i in 1..axis.len() - 1 {
                axis[i].0 = old[i - 1].0 * 0.25 + old[i].0 * 0.5 + old[i + 1].0 * 0.25;
                axis[i].1 = old[i - 1].1 * 0.25 + old[i].1 * 0.5 + old[i + 1].1 * 0.25;
            }
        }
        let sides = self.tube_sides.max(3);
        let mut rings = Vec::new();
        let mut u = V3::default();
        for i in 0..axis.len() {
            let (c, r, n) = axis[i];
            let t = (axis[(i + 1).min(axis.len() - 1)].0 - axis[i.saturating_sub(1)].0).norm();
            // carry the start direction along the axis so the rings don't twist
            let seed = if i == 0 { n } else { u };
            u = (seed - t * seed.dot(t)).norm();
            let v = t.cross(u);
            let ring: Vec<V3> = (0..=sides)
                .map(|k| {
                    let a = std::f32::consts::TAU * (k % sides) as f32 / sides as f32;
                    let d = (u * a.cos() + v * a.sin()).norm();
                    self.grid.raycast(&self.target, c, d, 0.0, r * 3.0 + step).map_or(c + d * r, |h| h.p)
                })
                .collect();
            rings.push(ring);
        }
        let min_r = axis.iter().map(|a| a.1).fold(f32::MAX, f32::min);
        let merge = (step * 0.45).min(std::f32::consts::TAU * min_r / sides as f32 * 0.3);
        let one_side = axis.iter().all(|a| a.0.x.abs() > a.1 * 1.2) && axis.iter().all(|a| a.0.x.signum() == axis[0].0.x.signum());
        let n = self.build_patch_m(&rings, merge, self.symmetry && one_side);
        self.status = format!("Wrapped a tube of {n} quads ({sides} sides)");
    }

    /// Quads filling the space between the first two strokes.
    fn fill_strokes(&mut self) {
        if self.strokes.len() < 2 {
            return;
        }
        let a = self.strokes[0].clone();
        let mut b = self.strokes[1].clone();
        let (a0, a1, b0, b1) = (a[0], a[a.len() - 1], b[0], b[b.len() - 1]);
        // run both strokes the same way
        if (a0 - b0).len() + (a1 - b1).len() > (a0 - b1).len() + (a1 - b0).len() {
            b.reverse();
        }
        let step = self.topo_spacing * self.model_size;
        let cols = ((stroke_len(&a).max(stroke_len(&b)) / step).round() as usize).max(1);
        let (ra, rb) = (resample(&a, cols + 1), resample(&b, cols + 1));
        let grid = blend_rows(&ra, &rb, step);
        self.strokes.drain(..2);
        let n = self.build_patch(&grid, step * 0.45);
        self.status = format!("Filled {n} quads between the strokes");
    }

    /// One row of quads along each waiting stroke.
    fn make_strips(&mut self) {
        let step = self.topo_spacing * self.model_size;
        let mut n = 0;
        for st in std::mem::take(&mut self.strokes) {
            let cols = ((stroke_len(&st) / step).round() as usize).max(1);
            let row = resample(&st, cols + 1);
            let side: Vec<V3> = (0..row.len())
                .map(|i| {
                    let t = (row[(i + 1).min(row.len() - 1)] - row[i.saturating_sub(1)]).norm();
                    let nrm = self.grid.closest(&self.target, row[i]).map_or(v3(0.0, 1.0, 0.0), |h| interp_v3(&self.target, &self.target.vnorm, &h));
                    row[i] + nrm.cross(t).norm() * step
                })
                .collect();
            n += self.build_patch(&[row, side], step * 0.45);
        }
        self.status = format!("Made {n} quads");
    }

    /// Turn rows of points into quads on the model, joining points that land on existing ones.
    fn build_patch(&mut self, rows: &[Vec<V3>], merge: f32) -> usize {
        let mirror = self.symmetry;
        self.build_patch_m(rows, merge, mirror)
    }

    fn build_patch_m(&mut self, rows: &[Vec<V3>], merge: f32, mirror: bool) -> usize {
        self.snapshot();
        let ids: Vec<Vec<u32>> = rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|p| {
                        let mut q = self.grid.closest(&self.target, *p).map_or(*p, |h| h.p);
                        if mirror && q.x.abs() < merge * 0.6 {
                            q.x = 0.0; // on the mirror plane: both halves share this point
                        }
                        let near = self.edit.pos.iter().enumerate().map(|(i, e)| ((*e - q).len(), i)).filter(|(d, _)| *d < merge).min_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
                        match near {
                            Some((_, i)) => i as u32,
                            None => {
                                self.edit.pos.push(q);
                                (self.edit.pos.len() - 1) as u32
                            }
                        }
                    })
                    .collect()
            })
            .collect();
        let mut made = 0;
        let existing: HashSet<Vec<u32>> = self.edit.faces.iter().map(|f| { let mut k = f.clone(); k.sort_unstable(); k }).collect();
        for r in 0..ids.len().saturating_sub(1) {
            for c in 0..ids[r].len().saturating_sub(1) {
                let mut f = vec![ids[r][c], ids[r][c + 1], ids[r + 1][c + 1], ids[r + 1][c]];
                f.dedup();
                if f.first() == f.last() {
                    f.pop();
                }
                let mut key = f.clone();
                key.sort_unstable();
                key.dedup();
                if key.len() < 3 || key.len() != f.len() || existing.contains(&key) {
                    continue;
                }
                self.edit.faces.push(f);
                let fi = self.edit.faces.len() - 1;
                let c = self.edit.face_center(fi);
                let up = self.grid.closest(&self.target, c).map_or(V3::default(), |h| interp_v3(&self.target, &self.target.vnorm, &h));
                if self.edit.face_normal(fi).dot(up) < 0.0 {
                    self.edit.faces[fi].reverse();
                }
                if mirror {
                    self.mirror_face(fi);
                }
                made += 1;
            }
        }
        self.edit.clear_uv();
        self.edit.compact();
        made
    }

    fn apply_symmetry(&mut self) {
        let lim = self.model_size * 0.006;
        for p in self.edit.pos.iter_mut() {
            if p.x.abs() < lim {
                p.x = 0.0;
            }
        }
        let keep: Vec<Vec<u32>> = self.edit.faces.iter().filter(|f| f.iter().all(|&v| self.edit.pos[v as usize].x >= 0.0)).cloned().collect();
        let mut m = Mesh { pos: self.edit.pos.clone(), faces: keep.clone(), ..Default::default() };
        let mut mirror_of = std::collections::HashMap::new();
        for f in &keep {
            let mut mf = Vec::new();
            for &v in f {
                let p = m.pos[v as usize];
                if p.x == 0.0 {
                    mf.push(v);
                } else {
                    let id = *mirror_of.entry(v).or_insert_with(|| {
                        m.pos.push(p.mirror_x());
                        (m.pos.len() - 1) as u32
                    });
                    mf.push(id);
                }
            }
            mf.reverse();
            m.faces.push(mf);
        }
        m.compact();
        self.edit = m;
        self.status = format!("Symmetry applied: {} faces", self.edit.faces.len());
    }

    fn delete_click(&mut self, view: &View, p: Pos2) {
        if let Some(f) = self.pick_edit_face(view, p) {
            self.snapshot();
            let mut del = HashSet::new();
            del.insert(f);
            if self.symmetry {
                let c = self.edit.face_center(f).mirror_x();
                if let Some(g) = (0..self.edit.faces.len()).find(|&g| g != f && (self.edit.face_center(g) - c).len() < self.model_size * 0.01) {
                    del.insert(g);
                }
            }
            self.edit.delete_faces(&del);
            self.status = "Deleted face".into();
        }
    }

    /// Nearest visible edge to a screen point (only open edges when `open_only`).
    fn pick_edge(&self, view: &View, p: Pos2, open_only: bool) -> Option<(u32, u32)> {
        let lim = if self.touch_ui { 24.0 } else { 12.0 };
        let mut best: Option<(f32, (u32, u32))> = None;
        for (e, c) in self.edit.edge_counts() {
            if open_only && c != 1 {
                continue;
            }
            let (a, b) = (e.0 as usize, e.1 as usize);
            if let (Some((sa, _)), Some((sb, _))) = (view.project(self.edit.pos[a]), view.project(self.edit.pos[b])) {
                let d = seg_dist(p, sa, sb);
                if d < lim && best.map_or(true, |x| d < x.0) && (self.seen(view, self.edit.pos[a]) || self.seen(view, self.edit.pos[b])) {
                    best = Some((d, e));
                }
            }
        }
        best.map(|b| b.1)
    }

    /// The edge mirrored across X, if the mesh has one.
    fn mirror_edge(&self, e: (u32, u32)) -> Option<(u32, u32)> {
        let (ma, mb) = (self.edit.pos[e.0 as usize].mirror_x(), self.edit.pos[e.1 as usize].mirror_x());
        let lim = self.model_size * 0.01;
        let a = self.edit.pos.iter().position(|q| (*q - ma).len() < lim)? as u32;
        let b = self.edit.pos.iter().position(|q| (*q - mb).len() < lim)? as u32;
        let m = edge_key(a, b);
        (m != e && a != b).then_some(m)
    }

    fn extend_click(&mut self, view: &View, p: Pos2) {
        let Some(e) = self.pick_edge(view, p, true) else {
            self.status = "Tap an open (border) edge to extend it".into();
            return;
        };
        self.snapshot();
        let mirror = if self.symmetry { self.mirror_edge(e) } else { None };
        let before = self.edit.pos.len() as u32;
        let open = self.edit.edge_counts();
        self.edit.extend_edge(e);
        if let Some(m) = mirror.filter(|m| open.get(m) == Some(&1)) {
            self.edit.extend_edge(m);
        }
        let new: Vec<u32> = (before..self.edit.pos.len() as u32).collect();
        self.snap_verts(&new);
        // points that land on existing ones (e.g. at the symmetry line) are joined
        self.edit.weld(self.model_size * 0.004);
        self.edit.refresh();
        self.status = "Extended edge".into();
    }

    /// Edge under `p` and how far along it (from `.0`) the pointer sits, kept off the ends.
    fn loop_pick(&self, view: &View, p: Pos2) -> Option<((u32, u32), f32)> {
        let e = self.pick_edge(view, p, false)?;
        let (a, b) = (view.project(self.edit.pos[e.0 as usize])?.0, view.project(self.edit.pos[e.1 as usize])?.0);
        let ab = b - a;
        let t = ((p - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.08, 0.92);
        Some((e, t))
    }

    fn loop_click(&mut self, view: &View, p: Pos2) {
        let Some((e, t)) = self.loop_pick(view, p) else { return };
        self.snapshot();
        // the mirrored edge, found before the cut adds points (old indices stay valid)
        let mirror = if self.symmetry {
            let find = |q: V3| self.edit.pos.iter().position(|x| (*x - q.mirror_x()).len() < self.model_size * 0.01).map(|i| i as u32);
            find(self.edit.pos[e.0 as usize]).zip(find(self.edit.pos[e.1 as usize])).filter(|m| edge_key(m.0, m.1) != e && m.0 != m.1)
        } else {
            None
        };
        let mut new = self.edit.insert_loop_at(e, t);
        if let Some(m) = mirror.filter(|m| self.edit.edge_counts().contains_key(&edge_key(m.0, m.1))) {
            new.extend(self.edit.insert_loop_at(m, t));
        }
        self.snap_verts(&new);
        self.edit.update_normals();
        self.sel.clear();
        self.status = format!("Inserted a loop of {} points", new.len());
    }

    /// Close the border loop under (or nearest to) the tap.
    fn fill_click(&mut self, view: &View, p: Pos2) {
        let loops = edit_ops::border_loops(&self.edit);
        let scr = |v: u32| view.project(self.edit.pos[v as usize]).map(|x| [x.0.x, x.0.y]);
        let inside = loops.iter().position(|l| {
            let poly: Vec<[f32; 2]> = l.iter().filter_map(|&v| scr(v)).collect();
            poly.len() == l.len() && point_in_poly([p.x, p.y], &poly)
        });
        let pick = inside.or_else(|| {
            loops.iter().enumerate().filter_map(|(i, l)| l.iter().filter_map(|&v| scr(v)).map(|q| Pos2::new(q[0], q[1]).distance(p)).fold(None, |a: Option<f32>, d| Some(a.map_or(d, |a| a.min(d)))).map(|d| (d, i))).filter(|x| x.0 < 60.0).min_by(|a, b| a.0.partial_cmp(&b.0).unwrap()).map(|x| x.1)
        });
        let Some(i) = pick else {
            self.status = "No hole there: tap inside an open border".into();
            return;
        };
        self.snapshot();
        let l = loops[i].clone();
        let grid = &self.grid;
        let target = &self.target;
        let new = edit_ops::patch_fill(&mut self.edit, &l, &|q| grid.closest(target, q).map_or(q, |h| h.p));
        // even the new points out on the surface
        let mut w = vec![0.0; self.edit.pos.len()];
        for &v in &new {
            w[v as usize] = 1.0;
        }
        for _ in 0..4 {
            self.edit.relax(&w, true);
            self.snap_verts(&new);
        }
        self.edit.update_normals();
        self.status = format!("Filled a hole of {} edges", l.len());
    }

    /// Cut the edit mesh along the screen line `a`-`b` (visible edges only).
    fn knife(&mut self, view: &View, a: Pos2, b: Pos2) {
        if a.distance(b) < 4.0 {
            return;
        }
        let mut hits = Vec::new();
        for (e, _) in self.edit.edge_counts() {
            let (pa, pb) = (self.edit.pos[e.0 as usize], self.edit.pos[e.1 as usize]);
            let (Some((sa, _)), Some((sb, _))) = (view.project(pa), view.project(pb)) else { continue };
            let Some((s, u)) = seg_cross(sa, sb, a, b) else { continue };
            let q = pa + (pb - pa) * s;
            if !self.seen(view, q) || (self.edit.face_normal_at_edge(e).dot(view.eye - q) < 0.0 && self.occlusion) {
                continue;
            }
            let q = self.grid.closest(&self.target, q).map_or(q, |h| h.p);
            hits.push((e, q, u));
        }
        if hits.is_empty() {
            self.status = "Knife: drag a line across the mesh".into();
            return;
        }
        if self.symmetry {
            let lim = self.model_size * 0.01;
            let find = |q: V3| self.edit.pos.iter().position(|x| (*x - q.mirror_x()).len() < lim).map(|i| i as u32);
            let counts = self.edit.edge_counts();
            let mirrored: Vec<((u32, u32), V3, f32)> = hits
                .iter()
                .filter_map(|&(e, q, u)| {
                    let (a, b) = (find(self.edit.pos[e.0 as usize])?, find(self.edit.pos[e.1 as usize])?);
                    let k = edge_key(a, b);
                    (k != e && counts.contains_key(&k)).then(|| (k, q.mirror_x(), u))
                })
                .collect();
            hits.extend(mirrored);
        }
        self.snapshot();
        let n = edit_ops::knife_cut(&mut self.edit, &hits);
        self.sel.clear();
        self.status = format!("Knife cut {n} faces");
    }

    fn select_edge_click(&mut self, view: &View, p: Pos2, add: bool) {
        let Some(e) = self.pick_edge(view, p, false) else {
            if !add {
                self.sel.edges.clear();
            }
            return;
        };
        if !add {
            self.sel.edges.clear();
        }
        if !self.sel.edges.remove(&e) {
            self.sel.edges.insert(e);
        }
    }

    // ------------------------------------------------------------------ drawing

    fn paint_scene(&mut self, ui: &mut egui::Ui, rect: Rect, view: &View, pointer: Option<Pos2>) {
        let painter = ui.painter_at(rect);
        // background gradient
        let mut bg = egui::Mesh::default();
        bg.colored_vertex(rect.left_top(), Color32::from_rgb(52, 54, 62));
        bg.colored_vertex(rect.right_top(), Color32::from_rgb(52, 54, 62));
        bg.colored_vertex(rect.right_bottom(), Color32::from_rgb(17, 18, 21));
        bg.colored_vertex(rect.left_bottom(), Color32::from_rgb(17, 18, 21));
        bg.add_triangle(0, 1, 2);
        bg.add_triangle(0, 2, 3);
        painter.add(egui::Shape::mesh(bg));
        if !self.gpu {
            painter.text(rect.center(), egui::Align2::CENTER_CENTER, "No GPU renderer available (WebGPU / WebGL2 / Vulkan / DX12 / Metal needed)", egui::FontId::proportional(16.0), Color32::WHITE);
            return;
        }
        let stage = self.stage;
        let sculpting = stage == Stage::Sculpt;
        let a3 = |v: V3| [v.x, v.y, v.z];
        let near = (self.cam.dist * 0.01).max(self.model_size * 1e-4);
        let far = self.cam.dist + self.model_size * 20.0;
        let vp = render::view_proj(a3(view.eye), a3(view.right), a3(view.up), a3(view.fwd), FOV, rect.width() / rect.height().max(1.0), near, far);
        let pbr = self.pbr.clone();
        let light = if matches!(stage, Stage::Bake | Stage::Texture) {
            crate::pbr::light_dir(-view.fwd, view.right, view.up, pbr.light_azimuth, pbr.light_elevation)
        } else {
            (-view.fwd * 0.75 + view.up * 0.45 - view.right * 0.3).norm()
        };
        let base = Uniforms {
            view_proj: vp,
            eye: a3(view.eye),
            bias: 0.0,
            light: a3(light),
            light_power: pbr.light_intensity,
            tint: [1.0; 4],
            mode: Mode::Clay,
            lit: true,
            flip_green: self.bake.flip_green && stage == Stage::Bake,
            normal_strength: pbr.normal_strength,
            ambient: pbr.ambient,
            exposure: pbr.exposure,
            ao_strength: pbr.ao_strength,
            viewport: [rect.width(), rect.height()],
        };

        // target (high-poly / sculpt)
        let use_col = (self.show_colors || stage == Stage::Bake || self.tool() == Tool::VertexPaint) && self.target.col.len() == self.target.pos.len();
        if self.target_dirty || self.target_col != use_col {
            self.upload_target(use_col);
        }
        let show_target = self.show_target[stage.idx()] && stage != Stage::Texture;
        let target_u = show_target.then(|| Uniforms { tint: if use_col { [1.0; 4] } else { [self.clay[0], self.clay[1], self.clay[2], 1.0] }, ..base });

        // edit (retopo) mesh
        let show_edit = !sculpting || self.show_cage_in_sculpt;
        let has_uv = self.edit.has_uv();
        let mode = match stage {
            Stage::Unwrap if has_uv && !self.show_stretch => Mode::Texture,
            Stage::Bake if self.baked.is_some() && has_uv => if self.look == Look::Material { Mode::Pbr } else { Mode::Texture },
            Stage::Bake if has_uv => Mode::Texture,
            Stage::Texture if self.painter.surf.is_some() => if self.show_material { Mode::Pbr } else { Mode::Texture },
            _ => Mode::Flat,
        };
        if matches!(mode, Mode::Texture | Mode::Pbr) {
            self.sync_view_tex();
        }
        // flat faces between points on a curved surface dip under it: lift by a share of the face size
        let e = &self.edit;
        let step = (e.faces.len() / 256).max(1);
        let (sum, cnt) = e.faces.iter().step_by(step).fold((0.0, 0), |(s, n), f| (s + (e.pos[f[0] as usize] - e.pos[f[1 % f.len()] as usize]).len(), n + 1));
        let edge = if cnt > 0 { sum / cnt as f32 } else { 0.0 };
        let bias = if show_target { (self.model_size * 0.004).max(edge * 0.3) } else { 0.0 };
        let alpha = if sculpting { 0.22 } else if mode == Mode::Flat && show_target { 0.55 } else { 1.0 };
        let translucent = alpha < 1.0;
        let edit_u = (show_edit && !self.edit.faces.is_empty()).then(|| {
            self.upload_edit(mode != Mode::Flat);
            (Uniforms { mode, bias, tint: if mode == Mode::Pbr && stage == Stage::Bake { [pbr.base_color[0], pbr.base_color[1], pbr.base_color[2], 1.0] } else { [1.0, 1.0, 1.0, alpha] }, lit: stage == Stage::Unwrap || (stage == Stage::Bake && self.baked.is_none()), ..base }, translucent)
        });

        // lines and points
        let mut lines = Vec::new();
        self.build_overlay(view, show_edit, &mut lines);
        {
            let mut l = self.scene.lines.lock().unwrap();
            l.verts = lines;
            l.dirty = true;
        }
        let xray = !self.occlusion && stage == Stage::Retopo;
        let lines_u = Some((Uniforms { bias: bias + self.model_size * 0.002, ..base }, xray));
        let draw = render::Draw { target: target_u, edit: edit_u, lines: lines_u };
        painter.add(eframe::egui_wgpu::Callback::new_paint_callback(rect, render::Callback { scene: self.scene.clone(), draw }));

        // 2D overlays
        let pts: Vec<Pos2> = self.pending.iter().filter_map(|&v| self.edit.pos.get(v as usize).and_then(|q| view.project(*q)).map(|x| x.0)).collect();
        if pts.len() > 1 {
            painter.add(egui::Shape::line(pts.clone(), Stroke::new(2.0, ACCENT)));
        }
        for p in &pts {
            painter.circle(*p, if self.touch_ui { 8.0 } else { 6.0 }, ACCENT, Stroke::new(2.0, Color32::WHITE));
        }
        if let (Some(Drag::Knife { start }), Some(p)) = (&self.drag, pointer) {
            painter.line_segment([*start, p], Stroke::new(2.0, ACCENT));
            painter.circle_filled(*start, 3.5, ACCENT);
        }
        if let (Some(Drag::BoxSel { start }), Some(p)) = (&self.drag, pointer) {
            let r = Rect::from_two_pos(*start, p);
            painter.rect_filled(r, 0.0, ACCENT.linear_multiply(0.08));
            painter.rect_stroke(r, 0.0, Stroke::new(1.0, ACCENT), egui::StrokeKind::Inside);
        }
        if let Some(p) = pointer {
            if self.tool().is_brush() && rect.contains(p) {
                let col = if self.tool() == Tool::Paint { Color32::from_rgb(to8(self.brush.color[0]), to8(self.brush.color[1]), to8(self.brush.color[2])) } else { Color32::from_white_alpha(200) };
                painter.circle_stroke(p, self.radius_px, Stroke::new(1.5, col));
                painter.circle_stroke(p, self.radius_px * 0.5, Stroke::new(1.0, Color32::from_white_alpha(70)));
            }
        }
        // axis gizmo
        let g = rect.left_bottom() + Vec2::new(44.0, -64.0);
        for (axis, col, name) in [(v3(1.0, 0.0, 0.0), Color32::from_rgb(235, 80, 80), "X"), (v3(0.0, 1.0, 0.0), Color32::from_rgb(110, 210, 90), "Y"), (v3(0.0, 0.0, 1.0), Color32::from_rgb(90, 140, 240), "Z")] {
            let end = g + Vec2::new(axis.dot(view.right), -axis.dot(view.up)) * 26.0;
            painter.line_segment([g, end], Stroke::new(2.5, col));
            painter.text(end, egui::Align2::CENTER_CENTER, name, egui::FontId::proportional(12.0), col);
        }
        // empty states
        let empty = match stage {
            Stage::Unwrap | Stage::Bake if self.edit.faces.is_empty() => Some((if stage == Stage::Unwrap { "Nothing to Unwrap" } else { "Nothing to Bake" }, "Build geometry in the Retopo stage first.")),
            Stage::Texture if self.painter.surf.is_none() => Some(("Nothing to Paint", "Retopo and Unwrap a mesh first (Bake adds detail for smart masks).")),
            _ => None,
        };
        if let Some((msg, sub)) = empty {
            painter.text(rect.center() - Vec2::new(0.0, 14.0), egui::Align2::CENTER_CENTER, msg, egui::FontId::proportional(22.0), Color32::WHITE);
            painter.text(rect.center() + Vec2::new(0.0, 14.0), egui::Align2::CENTER_CENTER, sub, egui::FontId::proportional(14.0), Color32::LIGHT_GRAY);
        }
    }

    fn upload_target(&mut self, use_col: bool) {
        let t = &self.target;
        let mut v = Vec::with_capacity(t.pos.len() * render::MESH_STRIDE);
        for i in 0..t.pos.len() {
            let (p, n) = (t.pos[i], t.vnorm.get(i).copied().unwrap_or_default());
            let c = if use_col { t.col[i] } else { [1.0; 3] };
            v.extend_from_slice(&[p.x, p.y, p.z, n.x, n.y, n.z, 0.0, 0.0, c[0], c[1], c[2], 1.0 - self.mask.get(i).copied().unwrap_or(0.0)]);
        }
        let idx: Vec<u32> = t.tris.iter().flatten().copied().collect();
        let mut m = self.scene.target.lock().unwrap();
        m.verts = v;
        m.idx = idx;
        m.dirty = true;
        self.target_dirty = false;
        self.target_col = use_col;
        self.target_wire.clear();
    }

    /// Edit mesh, one vertex per face corner (so UV seams stay sharp).
    fn upload_edit(&mut self, with_uv: bool) {
        let e = &self.edit;
        let uv = with_uv && e.has_uv();
        let sel_faces: HashSet<usize> = if self.stage == Stage::Retopo && self.tool() == Tool::Select { self.sel.covered_faces(e, self.elem) } else { HashSet::new() };
        let stretch: Option<Vec<[f32; 3]>> = (self.stage == Stage::Unwrap && self.show_stretch && e.has_uv()).then(|| {
            let area = |pts: &[V3]| (1..pts.len() - 1).map(|k| (pts[k] - pts[0]).cross(pts[k + 1] - pts[0]).len() * 0.5).sum::<f32>();
            let ratios: Vec<f32> = (0..e.faces.len())
                .map(|f| {
                    let a3 = area(&e.faces[f].iter().map(|&v| e.pos[v as usize]).collect::<Vec<_>>());
                    let a2 = area(&e.fuv[f].iter().map(|&u| v3(e.uv[u as usize][0], e.uv[u as usize][1], 0.0)).collect::<Vec<_>>());
                    a2 / a3.max(1e-12)
                })
                .collect();
            let mean = ratios.iter().sum::<f32>() / ratios.len().max(1) as f32;
            ratios
                .iter()
                .map(|r| {
                    let t = (r / mean.max(1e-12)).log2().clamp(-1.5, 1.5) / 1.5;
                    if t < 0.0 { [1.0 + t * 0.7, 1.0 + t * 0.4, 1.0] } else { [1.0, 1.0 - t * 0.7, 1.0 - t * 0.75] }
                })
                .collect()
        });
        let mut v = Vec::with_capacity(e.faces.len() * 4 * render::MESH_STRIDE);
        let mut idx = Vec::with_capacity(e.faces.len() * 6);
        for (fi, f) in e.faces.iter().enumerate() {
            let col = if let Some(s) = &stretch {
                s[fi]
            } else if sel_faces.contains(&fi) {
                [1.0, 0.6, 0.25]
            } else {
                match f.len() {
                    4 => [0.45, 0.62, 0.86],
                    3 => [0.95, 0.76, 0.32],
                    _ => [0.86, 0.42, 0.78],
                }
            };
            let b = (v.len() / render::MESH_STRIDE) as u32;
            for (k, &vi) in f.iter().enumerate() {
                let (p, n) = (e.pos[vi as usize], e.vnorm.get(vi as usize).copied().unwrap_or_default());
                let t = if uv { e.uv[e.fuv[fi][k] as usize] } else { [0.0, 0.0] };
                v.extend_from_slice(&[p.x, p.y, p.z, n.x, n.y, n.z, t[0], t[1], col[0], col[1], col[2], 1.0]);
            }
            for k in 1..f.len().saturating_sub(1) as u32 {
                idx.extend_from_slice(&[b, b + k, b + k + 1]);
            }
        }
        let mut m = self.scene.edit.lock().unwrap();
        m.verts = v;
        m.idx = idx;
        m.dirty = true;
    }

    /// Wireframe, seams, selection, points and pencil strokes for this frame.
    fn build_overlay(&mut self, view: &View, show_edit: bool, out: &mut Vec<f32>) {
        let stage = self.stage;
        let a3 = |v: V3| [v.x, v.y, v.z];
        let sel_tool = self.tool() == Tool::Select;
        let e = &self.edit;
        let wire_on = match stage {
            Stage::Retopo | Stage::Unwrap => true,
            Stage::Texture => false,
            _ => self.show_wire,
        };
        if show_edit && wire_on && self.wire_opacity > 0.0 {
            let k = if stage == Stage::Sculpt { 0.35 } else { 1.0 } * self.wire_opacity;
            let wire = if matches!(stage, Stage::Bake | Stage::Texture) { [0.1, 0.1, 0.12, 0.5 * k] } else { [0.78, 0.9, 1.0, 0.95 * k] };
            for (ed, _) in e.edge_counts() {
                let seam = stage == Stage::Unwrap && e.seams.contains(&ed);
                let (c, w) = if seam { ([1.0, 0.33, 0.33, 1.0], 3.0) } else { (wire, 1.3) };
                render::push_line(out, a3(e.pos[ed.0 as usize]), a3(e.pos[ed.1 as usize]), c, w);
            }
            if stage == Stage::Retopo {
                let r = if self.touch_ui { 8.0 } else if e.pos.len() > 1500 { 3.5 } else { 5.5 };
                let nb = e.neighbors();
                let border = e.boundary_verts();
                for (i, p) in e.pos.iter().enumerate() {
                    // poles: where other than four edges meet inside the mesh
                    let (c, s) = match (border[i], nb[i].len()) {
                        (false, 3) => ([0.35, 0.7, 1.0, 1.0], 1.6),
                        (false, k) if k >= 5 => ([1.0, 0.55, 0.2, 1.0], 1.6),
                        _ => ([0.9, 0.96, 1.0, 1.0], 1.0),
                    };
                    render::push_point(out, a3(*p), c, r * s);
                }
            }
        }
        // target wireframe while selecting on it (cached; skipped on dense meshes)
        if stage == Stage::Sculpt && sel_tool && self.target.faces.len() <= 60_000 {
            if self.target_wire.is_empty() {
                let t = &self.target;
                for (ed, _) in t.edge_counts() {
                    render::push_line(&mut self.target_wire, a3(t.pos[ed.0 as usize]), a3(t.pos[ed.1 as usize]), [0.15, 0.15, 0.18, 0.55], 1.0);
                }
            }
            out.extend_from_slice(&self.target_wire);
        }
        // selection
        let m = if stage == Stage::Sculpt { &self.target } else { &self.edit };
        let hl = if stage == Stage::Unwrap { [1.0, 0.84, 0.24, 1.0] } else { [1.0, 0.6, 0.2, 1.0] };
        if sel_tool || stage == Stage::Unwrap {
            for ed in &self.sel.edges {
                if let (Some(a), Some(b)) = (m.pos.get(ed.0 as usize), m.pos.get(ed.1 as usize)) {
                    render::push_line(out, a3(*a), a3(*b), hl, 3.5);
                }
            }
            for v in &self.sel.verts {
                if let Some(p) = m.pos.get(*v as usize) {
                    render::push_point(out, a3(*p), hl, if self.touch_ui { 10.0 } else { 7.0 });
                }
            }
            if stage == Stage::Sculpt || self.elem != Elem::Face {
                for &f in self.sel.faces.iter().take(20_000) {
                    if let Some(face) = m.faces.get(f) {
                        for ed in edit_ops::face_edges(face) {
                            render::push_line(out, a3(m.pos[ed.0 as usize]), a3(m.pos[ed.1 as usize]), hl, 2.5);
                        }
                    }
                }
            }
        }
        // loop cut preview
        if let Some((e, t)) = self.loop_hover {
            for (a, b) in self.edit.loop_preview(e, t) {
                render::push_line(out, a3(a), a3(b), [1.0, 0.75, 0.3, 1.0], 2.5);
            }
        }
        // pencil strokes
        let live = match &self.drag {
            Some(Drag::Stroke(p)) => Some(p),
            _ => None,
        };
        for st in self.strokes.iter().chain(live) {
            for w in st.windows(2) {
                render::push_line(out, a3(w[0]), a3(w[1]), [0.93, 0.59, 0.36, 1.0], 3.0);
            }
        }
        let _ = view;
    }

    /// Make sure the shared texture holds what this stage shows on the edit mesh.
    fn sync_view_tex(&mut self) {
        let key = match self.stage {
            Stage::Texture => "paint".to_string(),
            Stage::Bake if self.baked.is_some() => format!("bake {} {:?} {:?} {:?} {} {} {}", self.bake_gen, self.look, self.display, self.pbr.base_color, self.pbr.use_color_map, self.pbr.roughness, self.pbr.metallic),
            _ => "checker".to_string(),
        };
        if self.tex_key == key {
            return;
        }
        let mut t = self.scene.tex.lock().unwrap();
        match self.stage {
            Stage::Texture => self.painter.composite_all(&mut t),
            Stage::Bake if self.baked.is_some() => {
                let b = self.baked.as_ref().unwrap();
                if t.size != b.size as u32 {
                    t.resize(b.size as u32);
                }
                let map = |k: MapKind| b.maps.iter().find(|m| m.0 == k).map(|m| &m.1);
                let p = &self.pbr;
                let color = if p.use_color_map { map(MapKind::Color) } else { None };
                let n = b.size * b.size;
                let tint = p.base_color.map(|x| x.powf(1.0 / 2.2));
                for i in 0..n {
                    let o = i * 4;
                    let c = match self.look {
                        Look::Map => map(self.display).or(b.maps.first().map(|m| &m.1)).map_or([255; 4], |m| m[i]),
                        Look::Unlit => {
                            let c = color.map_or([255; 4], |c| c[i]);
                            [to8(c[0] as f32 / 255.0 * tint[0]), to8(c[1] as f32 / 255.0 * tint[1]), to8(c[2] as f32 / 255.0 * tint[2]), 255]
                        }
                        Look::Material => color.map_or([255; 4], |c| c[i]),
                    };
                    t.col[o..o + 4].copy_from_slice(&c);
                    let ao = map(MapKind::Occlusion).map_or(255, |a| a[i][0]);
                    t.orm[o..o + 4].copy_from_slice(&[ao, to8(p.roughness), to8(p.metallic), 255]);
                    t.nrm[o..o + 4].copy_from_slice(&map(MapKind::TangentNormal).map_or([128, 128, 255, 255], |m| m[i]));
                }
                t.dirty = Some([0, 0, t.size, t.size]);
            }
            _ => {
                let n = 256u32;
                if t.size != n {
                    t.resize(n);
                }
                for y in 0..n as usize {
                    for x in 0..n as usize {
                        let on = ((x / 32) + (y / 32)) % 2 == 0;
                        let tint = [(x * 255 / n as usize) as u8, (y * 255 / n as usize) as u8];
                        let (a, b) = if on { (225u8, 215u8) } else { (70u8, 60u8) };
                        let o = (y * n as usize + x) * 4;
                        t.col[o..o + 4].copy_from_slice(&[a.saturating_sub(tint[1] / 5), b.saturating_sub(tint[0] / 6), a.saturating_sub(tint[0] / 4), 255]);
                    }
                }
                t.orm.chunks_mut(4).for_each(|p| p.copy_from_slice(&[255, 128, 0, 255]));
                t.nrm.chunks_mut(4).for_each(|p| p.copy_from_slice(&[128, 128, 255, 255]));
                t.dirty = Some([0, 0, n, n]);
            }
        }
        drop(t);
        self.tex_key = key;
        self.uv_tex = None;
    }

    /// egui copy of the shared colour texture for the 2D UV view.
    fn uv_texture(&mut self, ctx: &egui::Context) -> egui::TextureId {
        self.sync_view_tex();
        let key = format!("{}#{}", self.tex_key, if self.stage == Stage::Texture { self.frame / 12 } else { 0 });
        if self.uv_tex.as_ref().map_or(true, |t| t.0 != key) {
            let t = self.scene.tex.lock().unwrap();
            let s = t.size as usize;
            if s == 0 {
                return egui::TextureId::default();
            }
            let img = egui::ColorImage::from_rgba_unmultiplied([s, s], &t.col);
            drop(t);
            match &mut self.uv_tex {
                Some((k, h)) => {
                    h.set(img, egui::TextureOptions::LINEAR);
                    *k = key;
                }
                None => self.uv_tex = Some((key, ctx.load_texture("uvview", img, egui::TextureOptions::LINEAR))),
            }
        }
        self.uv_tex.as_ref().map_or(egui::TextureId::default(), |t| t.1.id())
    }

    fn uv_view(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(24, 25, 28));
        let side = rect.width().min(rect.height()) - 24.0;
        let sq = Rect::from_center_size(rect.center(), Vec2::splat(side.max(10.0)));
        if self.stage == Stage::Unwrap && self.tool() == Tool::Island && self.edit.has_uv() {
            let resp = ui.interact(rect, ui.make_persistent_id("uvview"), Sense::drag());
            if resp.drag_started() {
                if let Some(p) = resp.interact_pointer_pos() {
                    let q = [(p.x - sq.left()) / sq.width(), (sq.bottom() - p.y) / sq.height()];
                    let e = &self.edit;
                    let hit = uvbake::islands(e).into_iter().find(|faces| {
                        faces.iter().any(|&f| point_in_poly(q, &e.fuv[f].iter().map(|&u| e.uv[u as usize]).collect::<Vec<_>>()))
                    });
                    if let Some(faces) = hit {
                        let ids: HashSet<u32> = faces.iter().flat_map(|&f| self.edit.fuv[f].iter().copied()).collect();
                        self.snapshot();
                        self.island_drag = Some(ids.into_iter().collect());
                    }
                }
            }
            if let Some(ids) = &self.island_drag {
                let d = resp.drag_delta();
                for &i in ids {
                    let q = &mut self.edit.uv[i as usize];
                    q[0] += d.x / sq.width();
                    q[1] -= d.y / sq.height();
                }
            }
            if resp.drag_stopped() {
                self.island_drag = None;
            }
        }
        let real = (self.stage == Stage::Bake && self.baked.is_some()) || (self.stage == Stage::Texture && self.painter.surf.is_some());
        if self.edit.has_uv() {
            let t = self.uv_texture(ui.ctx());
            painter.image(t, sq, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), if real { Color32::WHITE } else { Color32::from_gray(90) });
        }
        painter.rect_stroke(sq, 0.0, Stroke::new(1.0, Color32::GRAY), egui::StrokeKind::Outside);
        let e = &self.edit;
        if !e.has_uv() {
            painter.text(sq.center(), egui::Align2::CENTER_CENTER, if e.faces.is_empty() { "No faces yet" } else { "No UVs yet: press Unwrap" }, egui::FontId::proportional(16.0), Color32::LIGHT_GRAY);
            return;
        }
        let to_s = |q: [f32; 2]| Pos2::new(sq.left() + q[0] * sq.width(), sq.bottom() - q[1] * sq.height());
        let islands = uvbake::islands(e);
        let palette = [Color32::from_rgb(236, 150, 92), Color32::from_rgb(110, 190, 255), Color32::from_rgb(140, 220, 140), Color32::from_rgb(230, 120, 200), Color32::from_rgb(240, 220, 110), Color32::from_rgb(150, 140, 255)];
        let mut fill = egui::Mesh::default();
        for (k, faces) in islands.iter().enumerate() {
            let col = palette[k % palette.len()].linear_multiply(0.25);
            for &f in faces {
                let base_idx = fill.vertices.len() as u32;
                for &u in &e.fuv[f] {
                    fill.colored_vertex(to_s(e.uv[u as usize]), col);
                }
                for j in 1..e.fuv[f].len().saturating_sub(1) {
                    fill.add_triangle(base_idx, base_idx + j as u32, base_idx + j as u32 + 1);
                }
            }
        }
        if !real {
            painter.add(egui::Shape::mesh(fill));
        }
        for f in &e.fuv {
            for k in 0..f.len() {
                painter.line_segment([to_s(e.uv[f[k] as usize]), to_s(e.uv[f[(k + 1) % f.len()] as usize])], Stroke::new(1.0, Color32::from_white_alpha((200.0 * self.wire_opacity) as u8)));
            }
        }
    }

    // ------------------------------------------------------------------ files

    fn request_import(&mut self, kind: ImportKind, ctx: &egui::Context) {
        let (label, exts): (&str, &[&str]) = if kind == ImportKind::LayerImage { ("Image", &["png", "jpg", "jpeg"]) } else { ("Model or project", &["fbx", "obj", "stl", "topocraft"]) };
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = ctx;
            if let Some(path) = rfd::FileDialog::new().add_filter(label, exts).pick_file() {
                match std::fs::read(&path) {
                    Ok(bytes) => self.apply_import(kind, bytes),
                    Err(e) => self.status = format!("Could not import: {e}"),
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let slot = self.incoming.clone();
            let ctx = ctx.clone();
            wasm_bindgen_futures::spawn_local(async move {
                if let Some(h) = rfd::AsyncFileDialog::new().add_filter(label, exts).pick_file().await {
                    let bytes = h.read().await;
                    *slot.lock().unwrap() = Some((kind, bytes));
                    ctx.request_repaint();
                }
            });
        }
    }

    fn apply_import(&mut self, kind: ImportKind, bytes: Vec<u8>) {
        if kind == ImportKind::LayerImage {
            match paint::Img::decode(&bytes) {
                Some(img) => {
                    self.snapshot_paint();
                    if let Some(l) = self.painter.layers.get_mut(self.painter.active) {
                        if l.fill.is_none() {
                            l.fill = Some(paint::Mat { color: [1.0; 3], ..paint::Mat::default() });
                            l.paint = None;
                        }
                        l.image = Some(std::sync::Arc::new(img));
                    }
                    self.painter.composite_all(&mut self.scene.tex.lock().unwrap());
                    self.status = "Image applied to the layer".into();
                }
                None => self.status = "Could not read that image (PNG or JPG)".into(),
            }
            return;
        }
        if bytes.starts_with(b"TOPOCRAFT") {
            match crate::project::load(&bytes) {
                Ok(p) => {
                    self.snapshot();
                    self.apply_project(p);
                    self.status = "Project opened".into();
                }
                Err(e) => self.status = e,
            }
            return;
        }
        let mut m = match crate::fbx::import_model(&bytes) {
            Ok(m) => m,
            Err(e) => {
                self.status = format!("Could not import: {e}");
                return;
            }
        };
        self.snapshot();
        match kind {
            ImportKind::Target => {
                m.triangulate();
                if crate::demo::orient_symmetric(&mut m) {
                    self.status = "Turned the model so its mirror plane is X".into();
                }
                // "Normalize Scale": centre the model and fit it to a ~2.5 unit box
                let (lo, hi) = m.bounds();
                let c = (lo + hi) * 0.5;
                let k = 2.5 / (hi - lo).len().max(1e-6);
                for p in m.pos.iter_mut() {
                    *p = (*p - c) * k;
                }
                m.triangulate();
                self.xf = (c, k);
                self.target = m;
                self.after_target_change();
                self.frame_all();
                self.status = format!("Imported target: {} triangles", self.target.tris.len());
            }
            ImportKind::Edit => {
                let (c, k) = self.xf;
                for p in m.pos.iter_mut() {
                    *p = (*p - c) * k;
                }
                m.refresh();
                self.edit = m;
                self.status = format!("Imported edit mesh: {} faces", self.edit.faces.len());
            }
            ImportKind::LayerImage => {} // handled above
        }
        self.baked = None;
        self.bake_gen += 1;
    }

    fn export(&mut self, _ctx: &egui::Context) {
        let (c, k) = self.xf;
        let (mesh, name) = if self.stage == Stage::Sculpt || self.edit.faces.is_empty() { (&self.target, "topocraft_sculpt") } else { (&self.edit, "topocraft_retopo") };
        let obj = crate::obj::write(mesh, c, 1.0 / k);
        let mut files: Vec<(String, Vec<u8>)> = vec![(format!("{name}.obj"), obj.into_bytes())];
        if self.stage == Stage::Texture && self.painter.surf.is_some() {
            let t = self.scene.tex.lock().unwrap();
            for (suffix, px) in self.painter.export_maps(&t) {
                if let Some(png) = encode_png(t.size as usize, &px) {
                    files.push((format!("{name}_{suffix}.png"), png));
                }
            }
        } else if mesh.has_uv() && !std::ptr::eq(mesh, &self.target) {
            if let Some(b) = &self.baked {
                for (kind, px) in &b.maps {
                    if let Some(png) = encode_png(b.size, px) {
                        files.push((format!("{name}_{}.png", kind.suffix()), png));
                    }
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(path) = rfd::FileDialog::new().set_file_name(format!("{name}.obj")).add_filter("Wavefront OBJ", &["obj"]).save_file() else { return };
            let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| name.into());
            let dir = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
            let mut written = 0;
            for (fname, bytes) in &files {
                let out = if fname.ends_with(".obj") { path.clone() } else { dir.join(fname.replacen(name, &stem, 1)) };
                if let Err(e) = std::fs::write(&out, bytes) {
                    self.status = format!("Could not export: {e}");
                    return;
                }
                written += 1;
            }
            self.status = format!("Exported {written} file(s) to {}", dir.display());
        }
        #[cfg(target_arch = "wasm32")]
        {
            for (fname, bytes) in &files {
                crate::web::download(fname, bytes);
            }
            self.status = format!("Downloaded {} file(s)", files.len());
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn autosave_path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("APPDATA").or_else(|| std::env::var_os("HOME"))?;
    Some(std::path::PathBuf::from(base).join("TopoCraft").join("autosave.topocraft"))
}

fn to8(x: f32) -> u8 {
    (x.clamp(0.0, 1.0) * 255.0) as u8
}

fn stroke_len(p: &[V3]) -> f32 {
    p.windows(2).map(|w| (w[1] - w[0]).len()).sum()
}

/// Rows of points from `a` to `b` (same length), about `step` apart; `b` is turned to run like `a`.
/// shortcut: rows are straight blends, snapped later; strongly curved gaps need more strokes
fn blend_rows(a: &[V3], b: &[V3], step: f32) -> Vec<Vec<V3>> {
    let mut b = b.to_vec();
    let (a0, a1, b0, b1) = (a[0], a[a.len() - 1], b[0], b[b.len() - 1]);
    if (a0 - b0).len() + (a1 - b1).len() > (a0 - b1).len() + (a1 - b0).len() {
        b.reverse();
    }
    let gap = a.iter().zip(&b).map(|(p, q)| (*p - *q).len()).sum::<f32>() / a.len().max(1) as f32;
    let rows = ((gap / step).round() as usize).max(1);
    (0..=rows)
        .map(|r| {
            let t = r as f32 / rows as f32;
            a.iter().zip(&b).map(|(p, q)| *p + (*q - *p) * t).collect()
        })
        .collect()
}

/// `n` points spread evenly along a polyline by length.
fn resample(p: &[V3], n: usize) -> Vec<V3> {
    let total = stroke_len(p).max(1e-9);
    let n = n.max(2);
    let mut out = Vec::with_capacity(n);
    let mut seg = 0;
    let mut done = 0.0;
    for k in 0..n {
        let want = total * k as f32 / (n - 1) as f32;
        while seg + 1 < p.len() - 1 && done + (p[seg + 1] - p[seg]).len() < want {
            done += (p[seg + 1] - p[seg]).len();
            seg += 1;
        }
        let l = (p[seg + 1] - p[seg]).len().max(1e-9);
        let t = ((want - done) / l).clamp(0.0, 1.0);
        out.push(p[seg] + (p[seg + 1] - p[seg]) * t);
    }
    out
}

/// Even-odd point-in-polygon test in UV space.
fn point_in_poly(p: [f32; 2], poly: &[[f32; 2]]) -> bool {
    let mut inside = false;
    let mut j = poly.len().wrapping_sub(1);
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Where screen segments `a`-`b` and `c`-`d` cross: (fraction along a-b, fraction along c-d).
fn seg_cross(a: Pos2, b: Pos2, c: Pos2, d: Pos2) -> Option<(f32, f32)> {
    let (r, s) = (b - a, d - c);
    let den = r.x * s.y - r.y * s.x;
    if den.abs() < 1e-9 {
        return None;
    }
    let ac = c - a;
    let t = (ac.x * s.y - ac.y * s.x) / den;
    let u = (ac.x * r.y - ac.y * r.x) / den;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some((t, u))
}

fn seg_dist(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

fn encode_png(size: usize, px: &[[u8; 4]]) -> Option<Vec<u8>> {
    let flat: Vec<u8> = px.iter().flatten().copied().collect();
    let img = image::RgbaImage::from_raw(size as u32, size as u32, flat)?;
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// Wrap an n x n-per-side quad sphere around the target: start outside, snap to the closest
/// surface point, then relax + snap a few times so the quads spread evenly.
pub fn shrinkwrap_cage(target: &Mesh, grid: &TriGrid, n: usize) -> Mesh {
    let (lo, hi) = target.bounds();
    let c = (lo + hi) * 0.5;
    let half = (hi - lo) * 0.5;
    let mut m = quad_sphere(n);
    for p in m.pos.iter_mut() {
        let q = c + v3(p.x * half.x, p.y * half.y, p.z * half.z) * 1.4;
        if let Some(h) = grid.closest(target, q) {
            *p = h.p;
        }
    }
    m.refresh();
    let w = vec![1.0; m.pos.len()];
    for _ in 0..6 {
        m.relax(&w, false);
        for p in m.pos.iter_mut() {
            if let Some(h) = grid.closest(target, *p) {
                *p = h.p;
            }
        }
    }
    m.refresh();
    m.fix_normals();
    m
}

/// One frame of scripted input.
enum Step {
    Events(Vec<egui::Event>, egui::Modifiers),
    Tool(Tool),
    Stage(Stage),
    /// Empty the retopo mesh.
    Clear,
    Prim(Primitive),
    Call(fn(&mut App)),
}

impl App {
    /// `clear; stage=sculpt; tool=Draw; drag=x0,y0,x1,y1; cdrag=...; click=x,y; wait=n` with points as
    /// fractions of the 3D view. Ctrl is held for `cdrag`, Shift for `sdrag`.
    fn expand_script(&mut self, src: &str) {
        let r = self.vp_rect;
        let at = |x: f32, y: f32| Pos2::new(r.left() + x * r.width(), r.top() + y * r.height());
        let all_tools: Vec<Tool> = Stage::ALL.iter().flat_map(|s| stage_tools(*s).iter().copied()).collect();
        for cmd in src.split(';').map(str::trim).filter(|c| !c.is_empty()) {
            let (k, v) = cmd.split_once('=').unwrap_or((cmd, ""));
            let nums: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
            let mods = match k {
                "cdrag" => egui::Modifiers::CTRL,
                "sdrag" => egui::Modifiers::SHIFT,
                _ => egui::Modifiers::NONE,
            };
            let press = |p: Pos2, pressed: bool| egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: mods };
            match k {
                "stage" => {
                    if let Some(s) = Stage::ALL.into_iter().find(|s| s.label().eq_ignore_ascii_case(v)) {
                        self.steps.push_back(Step::Stage(s));
                    }
                }
                "tool" => {
                    if let Some(t) = all_tools.iter().find(|t| format!("{t:?}").eq_ignore_ascii_case(v)) {
                        self.steps.push_back(Step::Tool(*t));
                    }
                }
                "clear" => self.steps.push_back(Step::Clear),
                "call" => {
                    let f: Option<fn(&mut App)> = match v {
                        "remesh" => Some(|a| a.act_remesh()),
                        "subdivide" => Some(|a| a.act_subdivide_target()),
                        "unwrap" => Some(|a| a.act_unwrap()),
                        "bake" => Some(|a| a.act_bake()),
                        "touch" => Some(|a| a.touch_ui = true),
                        "noinspector" => Some(|a| a.show_inspector = false),
                        _ => None,
                    };
                    match f {
                        Some(f) => self.steps.push_back(Step::Call(f)),
                        None => eprintln!("script: unknown call `{v}`"),
                    }
                }
                "prim" => {
                    if let Some(p) = Primitive::ALL.into_iter().find(|p| p.label().eq_ignore_ascii_case(v)) {
                        self.steps.push_back(Step::Prim(p));
                    }
                }
                "wait" => (0..nums.first().copied().unwrap_or(10.0) as usize).for_each(|_| self.steps.push_back(Step::Events(vec![], mods))),
                "click" if nums.len() == 2 => {
                    let p = at(nums[0], nums[1]);
                    self.steps.push_back(Step::Events(vec![egui::Event::PointerMoved(p)], mods));
                    self.steps.push_back(Step::Events(vec![press(p, true)], mods));
                    self.steps.push_back(Step::Events(vec![press(p, false)], mods));
                    self.steps.push_back(Step::Events(vec![], mods));
                }
                "drag" | "cdrag" | "sdrag" if nums.len() == 4 => {
                    let (a, b) = (at(nums[0], nums[1]), at(nums[2], nums[3]));
                    self.steps.push_back(Step::Events(vec![egui::Event::PointerMoved(a)], mods));
                    self.steps.push_back(Step::Events(vec![press(a, true)], mods));
                    for i in 1..=24 {
                        self.steps.push_back(Step::Events(vec![egui::Event::PointerMoved(a + (b - a) * (i as f32 / 24.0))], mods));
                    }
                    self.steps.push_back(Step::Events(vec![press(b, false)], mods));
                    self.steps.push_back(Step::Events(vec![], mods));
                }
                _ => eprintln!("script: cannot read `{cmd}`"),
            }
        }
        self.script_end = self.frame + self.steps.len() as u32 + 5;
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        if self.frame == 20 {
            if let Some(src) = self.script.take() {
                self.expand_script(&src);
            }
        }
        match self.steps.pop_front() {
            Some(Step::Events(ev, mods)) => {
                raw.events.push(egui::Event::ModifiersChanged(mods));
                raw.events.extend(ev);
            }
            Some(Step::Tool(t)) => self.tools[self.stage.idx()] = t,
            Some(Step::Stage(s)) => self.set_stage(s),
            Some(Step::Clear) => self.edit = Mesh::default(),
            Some(Step::Call(f)) => f(self),
            Some(Step::Prim(p)) => {
                self.target = sculpt::primitive(p, 24);
                self.target.triangulate();
                self.after_target_change();
                self.frame_all();
            }
            None => {}
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.frame += 1;
        if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Touch { .. }))) && !self.touch_ui {
            self.touch_ui = true;
        }
        self.apply_style(&ctx);
        let incoming = self.incoming.lock().unwrap().take();
        if let Some((kind, bytes)) = incoming {
            self.apply_import(kind, bytes);
        }
        // keyboard stage switching
        if !ctx.text_edit_focused() {
            let keys = [egui::Key::Num1, egui::Key::Num2, egui::Key::Num3, egui::Key::Num4, egui::Key::Num5];
            for (k, s) in keys.iter().zip(Stage::ALL) {
                if ctx.input(|i| i.key_pressed(*k) && !i.modifiers.command) {
                    self.set_stage(s);
                }
            }
        }

        // files dropped on the window (or the browser tab)
        for f in ctx.input(|i| i.raw.dropped_files.clone()) {
            let name = f.path().to_string_lossy().to_ascii_lowercase();
            let image = [".png", ".jpg", ".jpeg"].iter().any(|e| name.ends_with(e));
            let kind = if image { ImportKind::LayerImage } else { ImportKind::Target };
            #[cfg(not(target_arch = "wasm32"))]
            if let Ok(b) = f.bytes() {
                self.apply_import(kind, b);
            }
            // the browser hands file contents over asynchronously
            #[cfg(target_arch = "wasm32")]
            {
                let slot = self.incoming.clone();
                let ctx2 = ctx.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    if let Ok(b) = f.bytes_async().await {
                        *slot.lock().unwrap() = Some((kind, b));
                        ctx2.request_repaint();
                    }
                });
            }
        }
        self.gestures(&ctx);
        self.autosave(&ctx);
        if self.turntable && self.drag.is_none() {
            self.cam.yaw += ctx.input(|i| i.stable_dt).min(0.1) * 0.5;
            ctx.request_repaint();
        }
        let mut screen = Rect::NOTHING;
        egui::CentralPanel::no_frame().show(ui, |ui| {
            let rect = ui.max_rect();
            screen = rect;
            self.vp_rect = rect;
            match self.content[self.stage.idx()] {
                Content::Scene3D => self.viewport(ui, rect),
                Content::Uv2D => self.uv_view(ui, rect),
                Content::Split => {
                    let wide = rect.width() >= rect.height();
                    let (a, b) = if wide { rect.split_left_right_at_fraction(0.5) } else { rect.split_top_bottom_at_fraction(0.5) };
                    self.viewport(ui, a);
                    self.uv_view(ui, b);
                    let sep = if wide { [a.right_top(), a.right_bottom()] } else { [a.left_bottom(), a.right_bottom()] };
                    ui.painter().line_segment(sep, Stroke::new(2.0, Color32::from_rgb(20, 20, 22)));
                }
            }
        });
        self.chrome(&ctx, screen);

        if let Some(path) = self.screenshot.clone() {
            ctx.request_repaint();
            if self.frame == 120.max(self.script_end + 30) {
                let slot = self.shot.clone();
                ctx.request_screenshot(move |img| {
                    *slot.lock().unwrap() = Some(img);
                });
            }
            if let Some(img) = self.shot.lock().unwrap().take() {
                save_shot(&path, &img);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            if self.frame > 600.max(self.script_end + 300) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}

fn save_shot(path: &str, img: &egui::ColorImage) {
    let [w, h] = img.size;
    let flat: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
    if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, flat) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Err(e) = buf.save(path) {
            eprintln!("could not save screenshot: {e}");
        }
        #[cfg(target_arch = "wasm32")]
        let _ = (buf, path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resample_spreads_points_evenly() {
        let line = [v3(0.0, 0.0, 0.0), v3(1.0, 0.0, 0.0), v3(1.0, 3.0, 0.0)];
        let r = resample(&line, 5);
        assert_eq!(r.len(), 5);
        assert!((r[1] - v3(1.0, 0.0, 0.0)).len() < 1e-5);
        assert!((r[4] - v3(1.0, 3.0, 0.0)).len() < 1e-5);
    }

    #[test]
    fn blend_rows_turns_b_round_and_spaces_rows_by_step() {
        let a = [v3(0.0, 0.0, 0.0), v3(1.0, 0.0, 0.0)];
        let b = [v3(1.0, 0.0, 2.0), v3(0.0, 0.0, 2.0)];
        let rows = blend_rows(&a, &b, 0.5);
        assert_eq!(rows.len(), 5, "a gap of 2 at step 0.5 is 4 rows of quads");
        assert!((rows[4][0] - v3(0.0, 0.0, 2.0)).len() < 1e-5, "b was reversed to run like a");
    }
}
