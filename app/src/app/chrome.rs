//! The interface: a full-bleed viewport with floating glass panels, built for fingers and pens
//! first. Stage switcher on top, tool dock and
//! size / strength sliders on the left, a contextual inspector on the right, quick actions at
//! the bottom. Icons only; every control explains itself in a tooltip.
use super::*;
use crate::icons::{self, Icon};
use egui::{Align2, CornerRadius, Id, Margin, Order, Shadow};

const INK: Color32 = Color32::from_rgb(226, 228, 234);
const DIM: Color32 = Color32::from_rgb(150, 154, 164);
const DARK: Color32 = Color32::from_rgb(24, 24, 28);

fn tool_icon(t: Tool) -> Icon {
    match t {
        Tool::Navigate => Icon::Orbit,
        Tool::Select => Icon::Select,
        Tool::Draw => Icon::Draw,
        Tool::Clay => Icon::Clay,
        Tool::Inflate => Icon::Inflate,
        Tool::Smooth => Icon::Smooth,
        Tool::Grab => Icon::Grab,
        Tool::Flatten => Icon::Flatten,
        Tool::Pinch => Icon::Pinch,
        Tool::Crease => Icon::Crease,
        Tool::Layer => Icon::Layer,
        Tool::Mask => Icon::Mask,
        Tool::VertexPaint => Icon::Brush,
        Tool::SnakeHook => Icon::Hook,
        Tool::Nudge => Icon::Nudge,
        Tool::Twist => Icon::Twist,
        Tool::Pencil => Icon::Pencil,
        Tool::Tube => Icon::Tube,
        Tool::Build => Icon::Build,
        Tool::Extend => Icon::Extend,
        Tool::Loop => Icon::Loop,
        Tool::Knife => Icon::Knife,
        Tool::PatchFill => Icon::Island,
        Tool::Move => Icon::Move,
        Tool::Relax => Icon::Relax,
        Tool::Delete => Icon::Delete,
        Tool::Seam => Icon::Seam,
        Tool::Island => Icon::Island,
        Tool::Paint => Icon::Brush,
        Tool::Erase => Icon::Erase,
        Tool::PaintMask => Icon::Mask,
        Tool::Picker => Icon::Picker,
    }
}

fn stage_icon(s: Stage) -> Icon {
    match s {
        Stage::Sculpt => Icon::Sculpt,
        Stage::Retopo => Icon::Retopo,
        Stage::Unwrap => Icon::Unwrap,
        Stage::Bake => Icon::Bake,
        Stage::Texture => Icon::Paint,
    }
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t.clamp(0.0, 1.0)) as u8;
    Color32::from_rgba_unmultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

/// Something a bottom-bar chip or menu entry runs once the UI pass is over.
type Act = fn(&mut App);

impl App {
    /// Size of a touch target (points).
    fn hit(&self) -> f32 {
        if self.touch_ui { 52.0 } else { 40.0 }
    }

    fn glass(&self) -> egui::Frame {
        egui::Frame::new()
            .fill(Color32::from_rgba_unmultiplied(26, 27, 33, 236))
            .corner_radius(CornerRadius::same(if self.touch_ui { 20 } else { 16 }))
            .inner_margin(Margin::same(if self.touch_ui { 7 } else { 5 }))
            .stroke(Stroke::new(1.0, Color32::from_white_alpha(14)))
            .shadow(Shadow { offset: [0, 6], blur: 22, spread: 0, color: Color32::from_black_alpha(120) })
    }

    pub(super) fn apply_style(&mut self, ctx: &egui::Context) {
        if self.styled_touch == Some(self.touch_ui) {
            return;
        }
        self.styled_touch = Some(self.touch_ui);
        let big = self.touch_ui;
        ctx.set_visuals(egui::Visuals::dark());
        ctx.all_styles_mut(|s| {
            let r = CornerRadius::same(if big { 11 } else { 9 });
            s.spacing.button_padding = if big { Vec2::new(14.0, 10.0) } else { Vec2::new(10.0, 5.0) };
            s.spacing.item_spacing = if big { Vec2::new(10.0, 10.0) } else { Vec2::new(7.0, 7.0) };
            s.spacing.interact_size.y = if big { 40.0 } else { 26.0 };
            s.spacing.slider_width = if big { 190.0 } else { 150.0 };
            s.spacing.slider_rail_height = 6.0;
            s.spacing.indent = 10.0;
            let v = &mut s.visuals;
            v.panel_fill = Color32::from_rgb(20, 21, 25);
            v.window_fill = Color32::from_rgb(30, 31, 37);
            v.window_corner_radius = CornerRadius::same(14);
            v.menu_corner_radius = CornerRadius::same(14);
            v.window_stroke = Stroke::new(1.0, Color32::from_white_alpha(16));
            v.extreme_bg_color = Color32::from_rgb(18, 18, 22);
            v.selection.bg_fill = ACCENT.linear_multiply(0.85);
            v.selection.stroke = Stroke::new(1.0, DARK);
            v.slider_trailing_fill = true;
            v.handle_shape = egui::style::HandleShape::Circle;
            v.override_text_color = Some(INK);
            for (w, bg) in [
                (&mut v.widgets.noninteractive, Color32::TRANSPARENT),
                (&mut v.widgets.inactive, Color32::from_rgb(44, 46, 54)),
                (&mut v.widgets.hovered, Color32::from_rgb(58, 61, 71)),
                (&mut v.widgets.active, Color32::from_rgb(70, 73, 84)),
                (&mut v.widgets.open, Color32::from_rgb(52, 54, 63)),
            ] {
                w.corner_radius = r;
                w.bg_fill = bg;
                w.weak_bg_fill = bg;
                w.bg_stroke = Stroke::NONE;
            }
            v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, DIM);
            v.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT.linear_multiply(0.6));
            for (_, f) in s.text_styles.iter_mut() {
                f.size = if big { f.size.max(16.5) } else { f.size.clamp(13.0, 15.0) };
            }
        });
    }

    /// A round icon button; `active` fills it with the accent.
    fn icon_button(&self, ui: &mut egui::Ui, icon: Icon, active: bool, enabled: bool, tip: &str) -> egui::Response {
        self.icon_button_k(ui, icon, active, enabled, tip, true)
    }

    /// `accent` false: an "on" state that is lit, not filled (for view toggles).
    fn icon_button_k(&self, ui: &mut egui::Ui, icon: Icon, active: bool, enabled: bool, tip: &str, accent: bool) -> egui::Response {
        let s = self.hit();
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(s), if enabled { Sense::click() } else { Sense::hover() });
        let ctx = ui.ctx();
        let t = ctx.animate_bool(resp.id.with("on"), active);
        let h = ctx.animate_bool(resp.id.with("hover"), enabled && resp.hovered());
        let on = if accent { ACCENT } else { Color32::from_white_alpha(30) };
        let bg = mix(mix(Color32::TRANSPARENT, Color32::from_white_alpha(22), h), on, t);
        ui.painter().rect_filled(rect.shrink(2.0), CornerRadius::same((s * 0.32) as u8), bg);
        let ink = if !enabled { Color32::from_white_alpha(50) } else if accent { mix(INK, DARK, t) } else { mix(INK, ACCENT, t) };
        let pad = s * if resp.is_pointer_button_down_on() { 0.27 } else { 0.24 };
        icons::draw(ui.painter(), rect.shrink(pad), icon, ink);
        resp.on_hover_text(tip)
    }

    /// A pill-shaped text button for the bottom bar.
    fn chip(&self, ui: &mut egui::Ui, text: &str, primary: bool, enabled: bool, tip: &str) -> bool {
        let font = egui::FontId::proportional(if self.touch_ui { 16.0 } else { 13.5 });
        let galley = ui.painter().layout_no_wrap(text.to_string(), font, INK);
        let size = Vec2::new(galley.size().x + if self.touch_ui { 30.0 } else { 22.0 }, self.hit() * 0.8);
        let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
        let h = ui.ctx().animate_bool(resp.id.with("hover"), enabled && resp.hovered());
        let base = if primary { ACCENT } else { Color32::from_white_alpha(14) };
        let bg = mix(base, if primary { Color32::from_rgb(246, 170, 116) } else { Color32::from_white_alpha(34) }, h);
        ui.painter().rect_filled(rect, CornerRadius::same((size.y * 0.5) as u8), if enabled { bg } else { Color32::from_white_alpha(6) });
        let col = if !enabled { Color32::from_white_alpha(60) } else if primary { DARK } else { INK };
        ui.painter().galley_with_override_text_color(rect.center() - galley.size() * 0.5, galley, col);
        resp.on_hover_text(tip).clicked()
    }

    /// Tall vertical slider: drag anywhere on it. Returns true while it changes.
    fn vslider(&self, ui: &mut egui::Ui, value: &mut f32, lo: f32, hi: f32, log: bool, label: &str, tip: &str) -> bool {
        let w = self.hit() * 0.82;
        let h = if self.touch_ui { 210.0 } else { 160.0 };
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click_and_drag());
        let to_f = |v: f32| if log { (v / lo).ln() / (hi / lo).ln() } else { (v - lo) / (hi - lo) };
        let from_f = |f: f32| if log { lo * (hi / lo).powf(f) } else { lo + (hi - lo) * f };
        let mut changed = false;
        if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.clicked()) {
            let f = (1.0 - (p.y - rect.top() - 14.0) / (h - 28.0)).clamp(0.0, 1.0);
            *value = from_f(f);
            changed = true;
        }
        let f = to_f(*value).clamp(0.0, 1.0);
        let r = CornerRadius::same((w * 0.5) as u8);
        let p = ui.painter();
        p.rect_filled(rect, r, Color32::from_white_alpha(12));
        let fill_top = rect.bottom() - 14.0 - (h - 28.0) * f;
        let fill = Rect::from_min_max(Pos2::new(rect.left(), fill_top.min(rect.bottom() - w)), rect.max);
        let hot = ui.ctx().animate_bool(resp.id.with("hot"), resp.hovered() || resp.dragged());
        p.rect_filled(fill, r, mix(Color32::from_rgb(196, 118, 66), ACCENT, hot));
        p.line_segment([Pos2::new(rect.left() + w * 0.28, fill_top), Pos2::new(rect.right() - w * 0.28, fill_top)], Stroke::new(2.0, Color32::WHITE));
        let small = egui::FontId::proportional(if self.touch_ui { 12.5 } else { 10.5 });
        p.text(rect.center_top() + Vec2::new(0.0, 10.0), Align2::CENTER_CENTER, label, small.clone(), DIM);
        let shown = if log { format!("{:.0}", *value * 100.0) } else { format!("{:.0}", *value * 100.0) };
        p.text(rect.center_bottom() - Vec2::new(0.0, 11.0), Align2::CENTER_CENTER, shown, small, if f < 0.12 { INK } else { DARK });
        resp.on_hover_text(tip);
        changed
    }

    fn section(ui: &mut egui::Ui, title: &str) {
        ui.add_space(4.0);
        ui.label(RichText::new(title.to_uppercase()).size(11.0).color(DIM).strong());
    }

    /// Lay out every floating panel over the viewport `screen`.
    pub(super) fn chrome(&mut self, ctx: &egui::Context, screen: Rect) {
        let m = if self.touch_ui { 14.0 } else { 12.0 };
        let mut run: Vec<Act> = Vec::new();
        let glass = self.glass();

        // ---- top left: menu
        egui::Area::new(Id::unique("tc_menu")).order(Order::Foreground).anchor(Align2::LEFT_TOP, Vec2::new(m, m)).show(ctx, |ui| {
            glass.show(ui, |ui| {
                let r = self.icon_button(ui, Icon::Menu, false, true, "Menu");
                egui::Popup::menu(&r).show(|ui| {
                    ui.set_min_width(220.0);
                    ui.label(RichText::new("TopoCraft").strong().color(ACCENT).size(16.0));
                    ui.separator();
                    if ui.button("Open model or project…").on_hover_text("FBX, OBJ or .topocraft").clicked() {
                        self.request_import(ImportKind::Target, ui.ctx());
                    }
                    if ui.button("Save project…").clicked() {
                        run.push(|a| a.save_project());
                    }
                    if ui.button("Import retopo mesh (FBX, OBJ)…").clicked() {
                        self.request_import(ImportKind::Edit, ui.ctx());
                    }
                    if ui.button("Load sample model").clicked() {
                        run.push(|a| {
                            a.snapshot();
                            if let Ok(p) = crate::project::load(STARTUP) {
                                a.apply_project(p);
                            }
                        });
                    }
                    ui.separator();
                    if ui.button("Export…").on_hover_text("Sculpt tab: the sculpt. Other tabs: the retopo mesh with its maps.").clicked() {
                        self.export(ui.ctx());
                    }
                    if ui.button("Export sculpt as STL…").on_hover_text("For 3D printing").clicked() {
                        run.push(|a| a.export_stl());
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    if ui.button("Recover autosave").clicked() {
                        run.push(|a| a.recover_autosave());
                    }
                    ui.separator();
                    ui.checkbox(&mut self.touch_ui, "Touch mode (bigger controls)");
                    ui.add_space(4.0);
                    ui.label(RichText::new("Right-drag orbit · middle pan · wheel zoom\n1–5 tabs · letter keys pick tools · X mirror\n[ ] size · F frame · Shift+7/8/9 views\nCtrl+Z / Ctrl+Y undo · Shift smooth · Ctrl invert\nTouch: 2-finger tap undo, 3-finger tap redo\nDrop FBX / OBJ / STL / images on the window").size(11.5).color(DIM));
                });
            });
        });

        // ---- top centre: stages
        egui::Area::new(Id::unique("tc_stages")).order(Order::Foreground).anchor(Align2::CENTER_TOP, Vec2::new(0.0, m)).show(ctx, |ui| {
            glass.show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (k, s) in Stage::ALL.into_iter().enumerate() {
                        let on = self.stage == s;
                        let label = s.label();
                        let font = egui::FontId::proportional(if self.touch_ui { 15.5 } else { 13.0 });
                        let gal = ui.painter().layout_no_wrap(label.to_string(), font, INK);
                        let ih = self.hit() * 0.5;
                        let show_text = on || screen.width() > 760.0;
                        let wdt = ih + 22.0 + if show_text { gal.size().x + 6.0 } else { 0.0 };
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(wdt, self.hit() * 0.86), Sense::click());
                        let t = ui.ctx().animate_bool(resp.id.with("on"), on);
                        let hv = ui.ctx().animate_bool(resp.id.with("hv"), resp.hovered());
                        let bg = mix(mix(Color32::TRANSPARENT, Color32::from_white_alpha(18), hv), ACCENT, t);
                        ui.painter().rect_filled(rect, CornerRadius::same((rect.height() * 0.5) as u8), bg);
                        let ink = mix(INK, DARK, t);
                        let ir = Rect::from_center_size(Pos2::new(rect.left() + 11.0 + ih * 0.5, rect.center().y), Vec2::splat(ih));
                        icons::draw(ui.painter(), ir, stage_icon(s), ink);
                        if show_text {
                            ui.painter().galley_with_override_text_color(Pos2::new(ir.right() + 6.0, rect.center().y - gal.size().y * 0.5), gal, ink);
                        }
                        if resp.on_hover_text(format!("{label}  ({})", k + 1)).clicked() {
                            self.set_stage(s);
                        }
                    }
                });
            });
        });

        // ---- top right: history, symmetry, view, inspector
        egui::Area::new(Id::unique("tc_right")).order(Order::Foreground).anchor(Align2::RIGHT_TOP, Vec2::new(-m, m)).show(ctx, |ui| {
            glass.show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if self.icon_button(ui, Icon::Undo, false, !self.undo.is_empty(), "Undo (Ctrl+Z)").clicked() {
                        run.push(|a| a.undo());
                    }
                    if self.icon_button(ui, Icon::Redo, false, !self.redo.is_empty(), "Redo (Ctrl+Y)").clicked() {
                        run.push(|a| a.redo());
                    }
                    ui.add_space(6.0);
                    let sym_ok = self.stage != Stage::Bake;
                    if self.icon_button_k(ui, Icon::Symmetry, self.symmetry && sym_ok, sym_ok, "Mirror X (X)", false).clicked() {
                        self.symmetry = !self.symmetry;
                    }
                    let v = self.icon_button(ui, Icon::Eye, false, true, "View");
                    egui::Popup::menu(&v).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                        ui.set_min_width(230.0);
                        let c = &mut self.content[self.stage.idx()];
                        ui.horizontal(|ui| {
                            ui.selectable_value(c, Content::Scene3D, "3D");
                            ui.selectable_value(c, Content::Uv2D, "UV");
                            ui.selectable_value(c, Content::Split, "Split");
                        });
                        ui.checkbox(&mut self.show_target[self.stage.idx()], "Model");
                        if self.stage == Stage::Sculpt {
                            ui.checkbox(&mut self.show_cage_in_sculpt, "Retopo mesh");
                        }
                        ui.checkbox(&mut self.show_wire, "Wireframe");
                        ui.checkbox(&mut self.occlusion, "Hide what's behind").on_hover_text("Retopo points behind the model can't be picked");
                        ui.checkbox(&mut self.show_colors, "Vertex colours");
                        ui.horizontal(|ui| {
                            ui.color_edit_button_rgb(&mut self.clay);
                            ui.label("Clay");
                        });
                        ui.checkbox(&mut self.turntable, "Turntable");
                        ui.add(egui::Slider::new(&mut self.wire_opacity, 0.0..=1.0).text("Wire"));
                        ui.horizontal(|ui| {
                            if ui.button("Front").on_hover_text("Shift+8").clicked() {
                                self.view_from(0.0, 0.0);
                            }
                            if ui.button("Side").on_hover_text("Shift+9").clicked() {
                                self.view_from(std::f32::consts::FRAC_PI_2, 0.0);
                            }
                            if ui.button("Top").on_hover_text("Shift+7").clicked() {
                                self.view_from(0.0, 1.5);
                            }
                            if ui.button("Back").clicked() {
                                self.view_from(std::f32::consts::PI, 0.0);
                            }
                        });
                        if ui.button("Frame model  (F)").clicked() {
                            self.frame_all();
                        }
                    });
                    if self.icon_button_k(ui, Icon::Sliders, self.show_inspector, true, "Settings panel", false).clicked() {
                        self.show_inspector = !self.show_inspector;
                    }
                });
            });
        });

        // ---- left: tool dock (wraps into a second column on short screens)
        let tools = stage_tools(self.stage);
        let fit = (((screen.height() - 2.0 * (self.hit() + 3.0 * m)) / (self.hit() + 2.0)).floor() as usize).max(4);
        let cols = tools.len().div_ceil(fit);
        let per_col = tools.len().div_ceil(cols.max(1));
        let dock = egui::Area::new(Id::unique("tc_dock")).order(Order::Foreground).anchor(Align2::LEFT_CENTER, Vec2::new(m, 0.0)).show(ctx, |ui| {
            glass.show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(2.0);
                ui.horizontal_top(|ui| {
                    for col in tools.chunks(per_col) {
                        ui.vertical(|ui| {
                            for &t in col {
                                let key = tool_key(t).map(|k| format!("  ({})", k.name())).unwrap_or_default();
                                if self.icon_button(ui, tool_icon(t), self.tool() == t, true, &format!("{}{key}\n{}", t.label(), t.hint())).clicked() {
                                    self.tools[self.stage.idx()] = t;
                                    self.pending.clear();
                                }
                            }
                        });
                    }
                });
            });
        });

        // ---- left: brush size / strength sliders
        let tool = self.tool();
        if tool.is_brush() {
            let x = dock.response.rect.right() + 8.0;
            egui::Area::new(Id::unique("tc_sliders")).order(Order::Foreground).anchor(Align2::LEFT_CENTER, Vec2::new(x - screen.left(), 0.0)).show(ctx, |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 10.0;
                    let mut r = self.radius;
                    if self.vslider(ui, &mut r, 0.01, 1.0, true, "SIZE", "Brush size  [ ]") {
                        self.radius = r;
                    }
                    let paint = matches!(tool, Tool::Paint | Tool::Erase | Tool::PaintMask);
                    let mut v = if paint { self.brush.flow } else { self.strength };
                    if self.vslider(ui, &mut v, 0.0, 1.0, false, if paint { "FLOW" } else { "STR" }, if paint { "Paint flow" } else { "Strength" }) {
                        if paint { self.brush.flow = v.max(0.02) } else { self.strength = v }
                    }
                    if matches!(tool, Tool::Paint | Tool::VertexPaint) {
                        ui.color_edit_button_rgb(&mut self.brush.color).on_hover_text("Brush colour");
                    }
                });
            });
        }

        // ---- right: inspector
        if self.show_inspector {
            let top = m + self.hit() + 22.0;
            let width = if self.touch_ui { 330.0 } else { 278.0 };
            egui::Area::new(Id::unique("tc_inspector")).order(Order::Foreground).anchor(Align2::RIGHT_TOP, Vec2::new(-m, top)).show(ctx, |ui| {
                glass.inner_margin(Margin::same(12)).show(ui, |ui| {
                    ui.set_width(width);
                    let max_h = screen.height() - top - m * 2.0 - self.hit() * 1.6;
                    egui::ScrollArea::vertical().max_height(max_h).min_scrolled_height(max_h).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let title = if tool == Tool::Navigate { self.stage.label() } else { tool.label() };
                            ui.label(RichText::new(title).strong().size(if self.touch_ui { 18.0 } else { 15.5 }));
                            if tool != Tool::Navigate {
                                ui.label(RichText::new(self.stage.label()).color(DIM));
                            }
                        });
                        if tool == Tool::Select {
                            self.select_panel(ui);
                        }
                        match self.stage {
                            Stage::Sculpt => self.sculpt_panel(ui),
                            Stage::Retopo => self.retopo_panel(ui),
                            Stage::Unwrap => self.unwrap_panel(ui),
                            Stage::Bake => self.bake_panel(ui),
                            Stage::Texture => self.texture_panel(ui),
                        }
                    });
                });
            });
        }

        // ---- bottom centre: quick actions for this stage
        let acts = self.quick_actions();
        if !acts.is_empty() {
            egui::Area::new(Id::unique("tc_actions")).order(Order::Foreground).anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -m)).show(ctx, |ui| {
                glass.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for (label, tip, primary, enabled, act) in acts {
                            if self.chip(ui, label, primary, enabled, tip) {
                                run.push(act);
                            }
                        }
                    });
                });
            });
        }

        // ---- bottom left: counts; above the bar: the latest message, fading out
        let e = &self.edit;
        let stats = if self.stage == Stage::Sculpt {
            format!("{} tris", short(self.target.tris.len()))
        } else {
            format!("{} faces · {} quads · {} pts      model {} tris", e.faces.len(), e.quad_count(), e.pos.len(), short(self.target.tris.len()))
        };
        egui::Area::new(Id::unique("tc_stats")).order(Order::Foreground).interactable(false).anchor(Align2::LEFT_BOTTOM, Vec2::new(m + 4.0, -m)).show(ctx, |ui| {
            ui.add(egui::Label::new(RichText::new(stats).size(11.5).color(Color32::from_white_alpha(90))).wrap_mode(egui::TextWrapMode::Extend));
        });
        let now = ctx.input(|i| i.time);
        if self.status != self.toast.0 {
            self.toast = (self.status.clone(), now);
        }
        let age = (now - self.toast.1) as f32;
        if age < 3.2 && !self.toast.0.is_empty() {
            let a = (1.0 - (age - 2.6).max(0.0) / 0.6).clamp(0.0, 1.0);
            egui::Area::new(Id::unique("tc_toast")).order(Order::Foreground).interactable(false).anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -m * 2.0 - self.hit() * 1.3)).show(ctx, |ui| {
                self.glass().fill(Color32::from_rgba_unmultiplied(26, 27, 33, (220.0 * a) as u8)).inner_margin(Margin::symmetric(14, 6)).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(&self.toast.0).color(Color32::from_white_alpha((235.0 * a) as u8))).wrap_mode(egui::TextWrapMode::Extend));
                });
            });
            ctx.request_repaint();
        }

        for act in run {
            act(self);
        }
    }

    /// (label, tooltip, primary, enabled, action) for the bottom bar.
    fn quick_actions(&self) -> Vec<(&'static str, &'static str, bool, bool, Act)> {
        let mut v: Vec<(&'static str, &'static str, bool, bool, Act)> = Vec::new();
        match self.stage {
            Stage::Sculpt => {
                if self.tool() == Tool::Mask {
                    v.push(("Clear", "Clear the mask", false, true, |a| { a.mask.iter_mut().for_each(|m| *m = 0.0); a.target_dirty = true; }));
                    v.push(("Invert", "Invert the mask", false, true, |a| { a.mask.iter_mut().for_each(|m| *m = 1.0 - *m); a.target_dirty = true; }));
                    v.push(("Blur", "Soften the mask edge", false, true, |a| a.smooth_mask()));
                    v.push(("Cavities", "Mask the creases and holes", false, true, |a| {
                        let c = crate::paint::vertex_curvature(&a.target);
                        a.mask = c.iter().map(|k| ((0.5 - k) * 5.0).clamp(0.0, 1.0)).collect();
                        a.target_dirty = true;
                    }));
                }
                v.push(("Subdivide", "4x the faces for finer detail", false, self.target.tris.len() < 250_000, |a| a.act_subdivide_target()));
                v.push(("Smooth", "Smooth the whole model once", false, true, |a| a.act_smooth_target()));
            }
            Stage::Retopo => {
                if self.pending.len() == 3 {
                    v.push(("Triangle", "Make a triangle from the 3 points (Enter)", true, true, |a| a.finish_face()));
                }
                if !self.pending.is_empty() {
                    v.push(("Cancel", "Drop the points being placed (Esc)", false, true, |a| a.cancel_pending()));
                }
                if !self.pencil_auto && !self.strokes.is_empty() {
                    v.push(("Strip", "One row of quads along each stroke", true, true, |a| a.make_strips()));
                    v.push(("Fill", "Fill between the first two strokes", false, self.strokes.len() >= 2, |a| a.fill_strokes()));
                }
                let any = !self.edit.faces.is_empty();
                if self.tool() == Tool::Select && self.sel.len(self.elem) > 0 {
                    v.push(("Relax sel.", "Even out the selected points", false, true, |a| {
                        a.snapshot();
                        let ids = a.sel.touched_verts(&a.edit, a.elem);
                        let mut w = vec![0.0; a.edit.pos.len()];
                        for &v in &ids {
                            w[v as usize] = 1.0;
                        }
                        let ids: Vec<u32> = ids.into_iter().collect();
                        for _ in 0..3 {
                            a.edit.relax(&w, true);
                            a.snap_verts(&ids);
                        }
                        a.edit.update_normals();
                    }));
                }
                v.push(("Relax", "Even out every point once", false, any, |a| a.act_relax()));
                v.push(("Snap", "Snap every point onto the model", false, any, |a| { a.snapshot(); a.snap_all(); }));
                v.push(("Subdivide", "Split every quad into four", false, any, |a| { a.snapshot(); a.edit.subdivide_quads(); a.snap_all(); }));
                v.push(("Mirror", "Copy the +X half onto the -X half", false, any, |a| { a.snapshot(); a.apply_symmetry(); }));
            }
            Stage::Unwrap => {
                let sel = !self.sel.edges.is_empty();
                v.push(("Mark Seam", "Make the selected edges seams", sel, sel, |a| { a.snapshot(); a.set_seams(true); }));
                v.push(("Clear", "Remove seams from the selected edges", false, sel, |a| { a.snapshot(); a.set_seams(false); }));
                v.push(("Auto Seams", "Seams on sharp edges", false, !self.edit.faces.is_empty(), |a| {
                    a.snapshot();
                    let n = uvbake::auto_seams(&mut a.edit, a.auto_angle);
                    a.status = format!("Marked {n} seam edges");
                }));
                v.push(("Unwrap", "Flatten the mesh into UV islands", !sel, !self.edit.faces.is_empty(), |a| a.act_unwrap()));
                v.push(("Pack", "Lay the islands out again", false, self.edit.has_uv(), |a| { a.snapshot(); uvbake::pack(&mut a.edit, a.pack_margin); }));
            }
            Stage::Bake => {
                v.push(("Bake", "Bake the model's detail onto the retopo mesh's UVs", true, self.edit.has_uv(), |a| a.act_bake()));
            }
            Stage::Texture => {
                if self.painter.surf.is_some() {
                    v.push(("+ Paint", "New paint layer", false, true, |a| a.add_layer(false)));
                    v.push(("+ Fill", "New fill layer", false, true, |a| a.add_layer(true)));
                    v.push(("Smart…", "Add the smart material picked in the panel", true, true, |a| a.add_smart(a.smart_pick)));
                }
            }
        }
        v
    }

    // ------------------------------------------------------------------ actions

    fn smooth_mask(&mut self) {
        let nb = self.target.neighbors();
        let old = self.mask.clone();
        for (i, m) in self.mask.iter_mut().enumerate() {
            if !nb[i].is_empty() {
                *m = old[i] * 0.5 + nb[i].iter().map(|&j| old[j as usize]).sum::<f32>() / nb[i].len() as f32 * 0.5;
            }
        }
        self.target_dirty = true;
    }

    pub(super) fn act_subdivide_target(&mut self) {
        self.snapshot();
        if self.target.faces.iter().all(|f| f.len() == 3) {
            self.target.subdivide_tris();
        } else {
            self.target.subdivide_quads();
            // round the new cage off instead of keeping flat facets
            let w = vec![0.5; self.target.pos.len()];
            self.target.relax(&w, true);
            self.target.refresh();
        }
        self.after_target_change();
        self.status = format!("Subdivided: {} triangles", self.target.tris.len());
    }

    pub(super) fn act_smooth_target(&mut self) {
        self.snapshot();
        let w: Vec<f32> = (0..self.target.pos.len()).map(|i| self.strength.max(0.1) * (1.0 - self.mask.get(i).copied().unwrap_or(0.0))).collect();
        self.target.relax(&w, true);
        self.target.update_normals();
        self.after_target_change();
        self.status = "Smoothed the model".into();
    }

    pub(super) fn act_remesh(&mut self) {
        match sculpt::remesh(&self.target, &self.grid, self.remesh_res) {
            Some(m) => {
                self.snapshot();
                self.target = m;
                self.after_target_change();
                self.status = format!("Remeshed: {} quads", self.target.faces.len());
            }
            None => self.status = "Nothing to remesh".into(),
        }
    }

    pub(super) fn act_relax(&mut self) {
        self.snapshot();
        let w = vec![1.0; self.edit.pos.len()];
        self.edit.relax(&w, true);
        self.snap_all();
        self.status = "Relaxed".into();
    }

    pub(super) fn act_unwrap(&mut self) {
        self.snapshot();
        let n = uvbake::unwrap(&mut self.edit, self.chart_cone, self.pack_margin, self.unwrap_from_seams);
        self.status = if n == 0 { "Nothing to unwrap: build faces in Retopo first".into() } else { format!("Unwrapped into {n} islands") };
    }

    pub(super) fn act_bake(&mut self) {
        match uvbake::bake(&self.edit, &self.target, &self.grid, &self.bake) {
            Ok(b) => {
                self.status = format!("Baked {} maps at {}x{}", b.maps.len(), b.size, b.size);
                if !b.maps.iter().any(|m| m.0 == self.display) {
                    self.display = b.maps[0].0;
                }
                self.baked = Some(b);
                self.bake_gen += 1;
                self.painter.surf = None;
                self.look = Look::Material;
            }
            Err(e) => self.status = e,
        }
    }

    fn add_layer(&mut self, fill: bool) {
        self.snapshot_paint();
        let at = (self.painter.active + 1).min(self.painter.layers.len());
        let n = self.painter.size * self.painter.size;
        let k = self.painter.layers.len();
        let l = if fill { paint::Layer::fill(&format!("Fill {k}"), paint::Mat::default(), paint::MaskGen::default()) } else { paint::Layer::paint(&format!("Paint {k}"), n) };
        self.painter.layers.insert(at, l);
        self.painter.active = at;
        self.painter.composite_all(&mut self.scene.tex.lock().unwrap());
    }

    // ------------------------------------------------------------------ inspector content

    pub(super) fn sculpt_panel(&mut self, ui: &mut egui::Ui) {
        let tool = self.tool();
        if matches!(tool, Tool::Draw | Tool::Clay | Tool::Inflate | Tool::Flatten | Tool::Pinch | Tool::Crease | Tool::Layer | Tool::Twist) {
            ui.checkbox(&mut self.subtract, "Subtract  (or hold Ctrl)");
        }
        if tool.sculpt_brush().is_some() {
            ui.horizontal(|ui| {
                for c in sculpt::Falloff::ALL {
                    ui.selectable_value(&mut self.curve, c, format!("{c:?}")).on_hover_text("Brush falloff");
                }
            });
            ui.add(egui::Slider::new(&mut self.lazy, 0.0..=1.0).text("Lazy")).on_hover_text("Steadier strokes: the brush trails the pointer");
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.dyntopo, "Dynamic detail").on_hover_text("Adds triangles under the brush as you sculpt");
                if self.dyntopo {
                    ui.add(egui::Slider::new(&mut self.detail, 0.08..=0.8).show_value(false)).on_hover_text("Smaller = finer detail");
                }
            });
            ui.add(egui::Slider::new(&mut self.radial, 1..=16).text("Radial")).on_hover_text("Copies of every stroke around the vertical axis");
            ui.checkbox(&mut self.use_pressure, "Pen pressure");
        }
        egui::CollapsingHeader::new("New shape").default_open(false).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for p in Primitive::ALL {
                    ui.selectable_value(&mut self.prim, p, p.label());
                }
            });
            ui.add(egui::Slider::new(&mut self.prim_detail, 2..=48).text("Detail"));
            if ui.button("Start from this shape").on_hover_text("Replaces the model (Undo brings it back)").clicked() {
                self.snapshot();
                self.target = sculpt::primitive(self.prim, self.prim_detail);
                self.xf = (V3::default(), 1.0);
                self.after_target_change();
                self.frame_all();
                self.baked = None;
            }
        });
        egui::CollapsingHeader::new("Decimate").default_open(false).show(ui, |ui| {
            ui.add(egui::Slider::new(&mut self.decimate_pct, 0.02..=0.95).text("Keep")).on_hover_text("Share of the triangles to keep");
            if ui.button("Decimate").on_hover_text("Fewer triangles, same shape and colours").clicked() {
                let keep = ((self.target.tris.len() as f32) * self.decimate_pct) as usize;
                self.snapshot();
                self.target = crate::decimate::decimate(&self.target, keep.max(8));
                self.after_target_change();
                self.status = format!("Decimated to {} triangles", self.target.tris.len());
            }
        });
        egui::CollapsingHeader::new("Remesh").default_open(false).show(ui, |ui| {
            ui.add(egui::Slider::new(&mut self.remesh_res, 32..=256).text("Resolution")).on_hover_text("Voxels across the model");
            if ui.button("Remesh").on_hover_text("Rebuild the surface with even triangles (closes holes, merges overlaps)").clicked() {
                self.act_remesh();
            }
        });
        egui::CollapsingHeader::new("Repair").default_open(false).show(ui, |ui| {
            let h = *self.health.get_or_insert_with(|| {
                let h = health(&self.target);
                (h.holes_edges, h.nonmanifold_edges, h.degenerate)
            });
            let ok = |n: usize| if n == 0 { RichText::new("OK").color(Color32::LIGHT_GREEN) } else { RichText::new(n.to_string()).color(Color32::from_rgb(255, 180, 90)) };
            egui::Grid::new("health").num_columns(2).show(ui, |ui| {
                for (name, n) in [("Holes", h.0), ("Non-manifold", h.1), ("Broken faces", h.2)] {
                    ui.label(name);
                    ui.label(ok(n));
                    ui.end_row();
                }
            });
            ui.horizontal_wrapped(|ui| {
                let mut fix: Option<fn(&mut Mesh, f32) -> String> = None;
                if ui.button("Weld").on_hover_text("Merge points on top of each other").clicked() {
                    fix = Some(|m, s| format!("Welded {}", m.weld(s * 1e-4)));
                }
                if ui.button("Fill holes").clicked() {
                    fix = Some(|m, _| format!("Filled {} holes", m.fill_holes()));
                }
                if ui.button("Fix normals").clicked() {
                    fix = Some(|m, _| format!("Flipped {} faces", m.fix_normals()));
                }
                if ui.button("Clean").on_hover_text("Remove degenerate faces").clicked() {
                    fix = Some(|m, _| format!("Removed {} faces", m.remove_degenerate()));
                }
                if let Some(f) = fix {
                    self.snapshot();
                    self.status = f(&mut self.target, self.model_size);
                    self.after_target_change();
                }
            });
        });
    }

    pub(super) fn retopo_panel(&mut self, ui: &mut egui::Ui) {
        Self::section(ui, "Strokes");
        ui.add(egui::Slider::new(&mut self.topo_spacing, 0.015..=0.25).logarithmic(true).text("Quad size"));
        if self.tool() == Tool::Tube {
            ui.add(egui::Slider::new(&mut self.tube_sides, 3..=24).text("Sides"));
        }
        if self.tool() == Tool::Pencil {
            ui.checkbox(&mut self.pencil_auto, "Build as I draw").on_hover_text("Off: strokes wait for Strip / Fill in the bottom bar");
        }
        Self::section(ui, "Auto retopo");
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut self.auto_faces, 300..=20000).logarithmic(true).text(""));
            if ui.button("Go").on_hover_text("Build an all-quad mesh over the whole model (replaces the retopo mesh)").clicked() {
                self.snapshot();
                self.edit = crate::decimate::auto_retopo(&self.target, &self.grid, self.auto_faces);
                self.sel.clear();
                self.pending.clear();
                self.status = format!("Auto retopo: {} quads", self.edit.quad_count());
            }
        });
        Self::section(ui, "Quick cage");
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut self.cage_density, 2..=24).text(""));
            if ui.button("Wrap").on_hover_text("Shrink-wrap an all-quad cage around the model").clicked() {
                self.snapshot();
                self.edit = shrinkwrap_cage(&self.target, &self.grid, self.cage_density);
                self.pending.clear();
                self.status = format!("Wrapped a {}-face cage", self.edit.faces.len());
            }
        });
        egui::CollapsingHeader::new("More").default_open(false).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Triangulate").clicked() {
                    self.snapshot();
                    self.edit.triangulate();
                }
                if ui.button("Flip all").clicked() {
                    self.snapshot();
                    for f in &mut self.edit.faces { f.reverse(); }
                    for f in &mut self.edit.fuv { f.reverse(); }
                    self.edit.refresh();
                }
                if ui.button("Clear").on_hover_text("Delete the whole retopo mesh").clicked() {
                    self.snapshot();
                    self.edit = Mesh::default();
                    self.pending.clear();
                    self.sel.clear();
                }
            });
        });
    }

    pub(super) fn unwrap_panel(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(format!("{} seams · {} islands · {} selected", self.edit.seams.len(), uvbake::islands(&self.edit).len(), self.sel.edges.len())).color(DIM));
        Self::section(ui, "Seams");
        ui.add(egui::Slider::new(&mut self.auto_angle, 10.0..=120.0).text("Auto angle °"));
        ui.horizontal(|ui| {
            if ui.button("Select none").clicked() {
                self.sel.edges.clear();
            }
            if ui.button("Clear all").clicked() {
                self.snapshot();
                self.edit.seams.clear();
            }
        });
        Self::section(ui, "Unwrap");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.unwrap_from_seams, true, "My seams");
            ui.selectable_value(&mut self.unwrap_from_seams, false, "Automatic");
        });
        ui.add(egui::Slider::new(&mut self.chart_cone, 20.0..=90.0).text("Island bend °"));
        ui.add(egui::Slider::new(&mut self.pack_margin, 0.0..=0.08).text("Margin")).on_hover_text("Space between islands");
        ui.checkbox(&mut self.show_stretch, "Show stretch").on_hover_text("Red: stretched in UV · Blue: squashed · White: even");
        ui.horizontal(|ui| {
            if ui.add_enabled(self.edit.has_uv(), egui::Button::new("Relax UVs")).clicked() {
                self.snapshot();
                uvbake::relax_uv(&mut self.edit, 10);
                uvbake::pack(&mut self.edit, self.pack_margin);
            }
            if ui.add_enabled(self.edit.has_uv(), egui::Button::new("Clear UVs")).clicked() {
                self.snapshot();
                self.edit.clear_uv();
            }
        });
    }

    pub(super) fn bake_panel(&mut self, ui: &mut egui::Ui) {
        let b = &mut self.bake;
        Self::section(ui, "Maps");
        ui.horizontal_wrapped(|ui| {
            ui.toggle_value(&mut b.normal, "Normal");
            ui.toggle_value(&mut b.color, "Colour");
            ui.toggle_value(&mut b.occlusion, "Occlusion");
            ui.toggle_value(&mut b.extra, "Height · Pos · Curv");
        });
        ui.horizontal_wrapped(|ui| {
            for r in [256usize, 512, 1024, 2048, 4096] {
                ui.selectable_value(&mut b.resolution, r, if r >= 1024 { format!("{}k", r / 1024) } else { r.to_string() });
            }
        });
        egui::CollapsingHeader::new("Quality").default_open(false).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut b.flip_green, false, "OpenGL");
                ui.selectable_value(&mut b.flip_green, true, "DirectX");
                ui.label(RichText::new("normals").color(DIM));
            });
            ui.horizontal(|ui| {
                ui.selectable_value(&mut b.supersample, 1, "1x");
                ui.selectable_value(&mut b.supersample, 2, "4x");
                ui.label(RichText::new("anti-alias").color(DIM));
            });
            ui.add(egui::Slider::new(&mut b.cage, 0.005..=0.2).text("Cage"));
            ui.add(egui::Slider::new(&mut b.ao_distance, 0.02..=1.0).text("AO reach"));
            ui.add(egui::Slider::new(&mut b.samples, 4..=64).text("Samples"));
            ui.add(egui::Slider::new(&mut b.denoise, 0..=8).text("Denoise"));
            ui.add(egui::Slider::new(&mut b.padding, 0..=16).text("Padding"));
        });
        if let Some(bk) = &self.baked {
            Self::section(ui, "Show");
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.look, Look::Material, "Material");
                ui.selectable_value(&mut self.look, Look::Unlit, "Colour");
                for (k, _) in &bk.maps {
                    let short = match k {
                        MapKind::TangentNormal => "Normal",
                        MapKind::WorldNormal => "World",
                        MapKind::Color => "Albedo",
                        MapKind::Occlusion => "AO",
                        MapKind::GeoNormal => "Geo",
                        MapKind::Height => "Height",
                        MapKind::Position => "Pos",
                        MapKind::Curvature => "Curv",
                    };
                    if ui.selectable_label(self.look == Look::Map && self.display == *k, short).on_hover_text(k.label()).clicked() {
                        self.look = Look::Map;
                        self.display = *k;
                    }
                }
            });
            if ui.button("Clear bake").clicked() {
                self.baked = None;
                self.bake_gen += 1;
            }
        }
        egui::CollapsingHeader::new("Material & light").default_open(false).show(ui, |ui| {
            let p = &mut self.pbr;
            ui.horizontal(|ui| {
                ui.color_edit_button_rgb(&mut p.base_color);
                ui.checkbox(&mut p.use_color_map, "Colour map");
            });
            ui.add(egui::Slider::new(&mut p.metallic, 0.0..=1.0).text("Metal"));
            ui.add(egui::Slider::new(&mut p.roughness, 0.04..=1.0).text("Rough"));
            ui.add(egui::Slider::new(&mut p.normal_strength, 0.0..=1.0).text("Bumps"));
            ui.add(egui::Slider::new(&mut p.ao_strength, 0.0..=1.0).text("AO"));
            light_sliders(ui, p);
            if ui.button("Reset").clicked() {
                *p = crate::pbr::Pbr::default();
            }
        });
    }

    pub(super) fn select_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (e, name) in [(Elem::Vertex, "Points"), (Elem::Edge, "Edges"), (Elem::Face, "Faces")] {
                if ui.selectable_label(self.elem == e, name).clicked() && self.elem != e {
                    self.elem = e;
                    self.sel.clear();
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Drag").color(DIM));
            ui.selectable_value(&mut self.sel_xform, 0, "Move");
            ui.selectable_value(&mut self.sel_xform, 1, "Scale").on_hover_text("Or Ctrl-drag");
            ui.selectable_value(&mut self.sel_xform, 2, "Rotate").on_hover_text("Or Ctrl+Shift-drag");
        });
        let n = self.sel.len(self.elem);
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{n} selected")).color(DIM));
            if ui.small_button("All").clicked() {
                let m = if self.stage == Stage::Sculpt { &self.target } else { &self.edit };
                edit_ops::select_all(m, &mut self.sel, self.elem);
            }
            if ui.small_button("None").clicked() {
                self.sel.clear();
            }
            if ui.small_button("Grow").clicked() {
                let mut s = std::mem::take(&mut self.sel);
                edit_ops::grow(if self.stage == Stage::Sculpt { &self.target } else { &self.edit }, &mut s, self.elem);
                self.sel = s;
            }
        });
        ui.horizontal_wrapped(|ui| {
            let e = self.elem;
            if ui.add_enabled(n > 0, egui::Button::new("Delete")).clicked() {
                self.edit_sel(|m, s, e| { let n = edit_ops::delete(m, s, e); s.clear(); format!("Deleted {n} faces") });
            }
            if ui.add_enabled(e != Elem::Face && n >= 2, egui::Button::new("Merge")).on_hover_text("Collapse to the centre").clicked() {
                self.edit_sel(|m, s, e| { let v = s.touched_verts(m, e); edit_ops::merge_center(m, &v); s.clear(); "Merged".into() });
            }
            if ui.add_enabled(e == Elem::Edge && n > 0, egui::Button::new("Dissolve")).on_hover_text("Remove edges, joining their faces").clicked() {
                self.edit_sel(|m, s, _| { let k = edit_ops::dissolve_edges(m, &s.edges); s.clear(); format!("Dissolved {k} edges") });
            }
            if ui.add_enabled(e != Elem::Face && n >= 2, egui::Button::new("Fill")).on_hover_text("Face through the selection (2 edges: bridge)").clicked() {
                self.edit_sel(|m, s, e| {
                    let v = s.touched_verts(m, e);
                    if v.len() == 4 && e == Elem::Edge && s.edges.len() == 2 {
                        let es: Vec<(u32, u32)> = s.edges.iter().copied().collect();
                        edit_ops::bridge(m, es[0], es[1]);
                        return "Bridged".into();
                    }
                    if edit_ops::fill(m, &v) { "Filled".into() } else { "Pick 3+ points".into() }
                });
            }
            if ui.add_enabled(n > 0, egui::Button::new("Flip")).clicked() {
                self.edit_sel(|m, s, e| { let f = s.covered_faces(m, e); edit_ops::flip(m, &f); format!("Flipped {}", f.len()) });
            }
        });
        ui.horizontal(|ui| {
            let size = self.model_size;
            if ui.add_enabled(n > 0, egui::Button::new("Extrude")).clicked() {
                let d = self.extrude_dist * size;
                self.edit_sel(|m, s, e| { let f = s.covered_faces(m, e); let top = edit_ops::extrude(m, &f, d); s.clear(); s.faces = top; format!("Extruded {}", f.len()) });
                self.elem = Elem::Face;
            }
            ui.add(egui::Slider::new(&mut self.extrude_dist, -0.3..=0.3).show_value(false));
        });
        ui.horizontal(|ui| {
            if ui.add_enabled(n > 0, egui::Button::new("Inset")).clicked() {
                let a = self.inset_amount;
                self.edit_sel(|m, s, e| { let f = s.covered_faces(m, e); let inner = edit_ops::inset(m, &f, a); s.clear(); s.faces = inner; format!("Inset {}", f.len()) });
                self.elem = Elem::Face;
            }
            ui.add(egui::Slider::new(&mut self.inset_amount, 0.02..=0.9).show_value(false));
        });
        ui.separator();
    }

    pub(super) fn texture_panel(&mut self, ui: &mut egui::Ui) {
        if self.painter.surf.is_none() {
            ui.label(RichText::new("Needs a retopo mesh with UVs.").color(DIM));
            if ui.button("Try again").clicked() {
                self.ensure_paint_surface();
            }
            return;
        }
        let mut changed = false;
        let tool = self.tool();
        if matches!(tool, Tool::Paint | Tool::Erase | Tool::PaintMask) {
            ui.add(egui::Slider::new(&mut self.brush.hardness, 0.0..=0.95).text("Hardness"));
        }
        if matches!(tool, Tool::Paint | Tool::Picker) {
            Self::section(ui, "Brush paints");
            let b = &mut self.brush;
            egui::Grid::new("brushmat").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                ui.checkbox(&mut b.chan[0], "Colour");
                ui.color_edit_button_rgb(&mut b.color);
                ui.end_row();
                for (k, name, v) in [(1usize, "Rough", &mut b.rough), (2, "Metal", &mut b.metal), (3, "Height", &mut b.height)] {
                    ui.checkbox(&mut b.chan[k], name);
                    ui.add(egui::Slider::new(v, 0.0..=1.0).show_value(false));
                    ui.end_row();
                }
            });
        }
        Self::section(ui, "Layers");
        let mut act: Option<u8> = None;
        ui.horizontal(|ui| {
            let a = self.painter.active;
            let len = self.painter.layers.len();
            ui.spacing_mut().item_spacing.x = 2.0;
            let small = |app: &App, ui: &mut egui::Ui, icon, en, tip: &str| {
                let s = app.hit() * 0.72;
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(s), if en { Sense::click() } else { Sense::hover() });
                if resp.hovered() && en {
                    ui.painter().rect_filled(rect, CornerRadius::same(8), Color32::from_white_alpha(20));
                }
                icons::draw(ui.painter(), rect.shrink(s * 0.22), icon, if en { INK } else { Color32::from_white_alpha(50) });
                resp.on_hover_text(tip).clicked()
            };
            if small(self, ui, Icon::Plus, true, "New paint layer") { act = Some(0); }
            if small(self, ui, Icon::Layer, true, "New fill layer") { act = Some(1); }
            if small(self, ui, Icon::Duplicate, true, "Duplicate") { act = Some(2); }
            if small(self, ui, Icon::Up, a + 1 < len, "Move up") { act = Some(3); }
            if small(self, ui, Icon::Down, a > 0, "Move down") { act = Some(4); }
            if small(self, ui, Icon::Trash, len > 1, "Delete layer") { act = Some(5); }
        });
        if let Some(k) = act {
            match k {
                0 | 1 => self.add_layer(k == 1),
                _ => {
                    self.snapshot_paint();
                    let a = self.painter.active;
                    let l = &mut self.painter.layers;
                    match k {
                        2 => { let mut c = l[a].clone(); c.name += " copy"; l.insert(a + 1, c); self.painter.active = a + 1; }
                        3 => { l.swap(a, a + 1); self.painter.active = a + 1; }
                        4 => { l.swap(a, a - 1); self.painter.active = a - 1; }
                        _ => { l.remove(a); self.painter.active = a.saturating_sub(1); }
                    }
                    changed = true;
                }
            }
        }
        // the stack, top first
        for i in (0..self.painter.layers.len()).rev() {
            let active = self.painter.active == i;
            let h = if self.touch_ui { 40.0 } else { 30.0 };
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click());
            let p = ui.painter();
            p.rect_filled(rect, CornerRadius::same(9), if active { ACCENT.linear_multiply(0.3) } else if resp.hovered() { Color32::from_white_alpha(10) } else { Color32::TRANSPARENT });
            let l = &self.painter.layers[i];
            // swatch: the fill colour, or a brush mark for paint layers
            let sw = Rect::from_center_size(Pos2::new(rect.left() + h * 0.7, rect.center().y), Vec2::splat(h * 0.62));
            match &l.fill {
                Some(m) => { p.rect_filled(sw, CornerRadius::same(6), Color32::from_rgb(to8(m.color[0]), to8(m.color[1]), to8(m.color[2]))); }
                None => { p.rect_stroke(sw, CornerRadius::same(6), Stroke::new(1.0, DIM), egui::StrokeKind::Inside); icons::draw(p, sw.shrink(3.0), Icon::Brush, DIM); }
            }
            let mut name = l.name.clone();
            if l.gen.kind != paint::Gen::None || l.mask.is_some() {
                name += "  ◑";
            }
            p.text(Pos2::new(sw.right() + 8.0, rect.center().y), Align2::LEFT_CENTER, name, egui::FontId::proportional(if self.touch_ui { 15.0 } else { 13.0 }), if l.visible { INK } else { DIM });
            let eye = Rect::from_center_size(Pos2::new(rect.right() - h * 0.55, rect.center().y), Vec2::splat(h * 0.6));
            icons::draw(p, eye, Icon::Eye, if l.visible { INK } else { Color32::from_white_alpha(40) });
            if resp.clicked() {
                if resp.interact_pointer_pos().is_some_and(|q| eye.expand(6.0).contains(q)) {
                    self.painter.layers[i].visible ^= true;
                    changed = true;
                } else {
                    self.painter.active = i;
                }
            }
        }
        let a = self.painter.active;
        let mut img_pick = false;
        if let Some(l) = self.painter.layers.get_mut(a) {
            Self::section(ui, "Layer");
            ui.text_edit_singleline(&mut l.name);
            changed |= ui.add(egui::Slider::new(&mut l.opacity, 0.0..=1.0).text("Opacity")).changed();
            egui::ComboBox::from_id_salt("blend").selected_text(format!("{:?}", l.blend)).show_ui(ui, |ui| {
                for b in paint::Blend::ALL {
                    changed |= ui.selectable_value(&mut l.blend, b, format!("{b:?}")).changed();
                }
            });
            ui.horizontal(|ui| {
                for (k, name) in ["Col", "Rough", "Metal", "Height"].iter().enumerate() {
                    changed |= ui.toggle_value(&mut l.chan[k], *name).changed();
                }
            });
            if let Some(m) = &mut l.fill {
                ui.horizontal(|ui| {
                    changed |= ui.color_edit_button_rgb(&mut m.color).changed();
                    ui.label(RichText::new("fill").color(DIM));
                });
                changed |= ui.add(egui::Slider::new(&mut m.rough, 0.0..=1.0).text("Rough")).changed();
                changed |= ui.add(egui::Slider::new(&mut m.metal, 0.0..=1.0).text("Metal")).changed();
                changed |= ui.add(egui::Slider::new(&mut m.height, 0.0..=1.0).text("Height")).changed();
                egui::CollapsingHeader::new("Variation").default_open(false).show(ui, |ui| {
                    changed |= ui.add(egui::Slider::new(&mut m.color_var, 0.0..=1.0).text("Colour")).changed();
                    changed |= ui.add(egui::Slider::new(&mut m.height_var, 0.0..=1.0).text("Bumps")).changed();
                    changed |= ui.add(egui::Slider::new(&mut m.scale, 1.0..=200.0).logarithmic(true).text("Scale")).changed();
                });
            }
            let g = &mut l.gen;
            egui::ComboBox::from_id_salt("smartmask").selected_text(format!("Mask: {}", g.kind.label())).width(200.0).show_ui(ui, |ui| {
                for k in paint::Gen::ALL {
                    changed |= ui.selectable_value(&mut g.kind, k, k.label()).changed();
                }
            });
            if g.kind != paint::Gen::None {
                changed |= ui.add(egui::Slider::new(&mut g.level, 0.0..=1.0).text("Amount")).changed();
                changed |= ui.add(egui::Slider::new(&mut g.soft, 0.01..=1.0).text("Soft")).changed();
                changed |= ui.add(egui::Slider::new(&mut g.breakup, 0.0..=1.0).text("Breakup")).changed();
                changed |= ui.add(egui::Slider::new(&mut g.scale, 1.0..=100.0).logarithmic(true).text("Scale")).changed();
                changed |= ui.checkbox(&mut g.invert, "Invert").changed();
            }
            if l.fill.is_some() {
                ui.horizontal(|ui| {
                    if ui.button(if l.image.is_some() { "Change image…" } else { "Image…" }).on_hover_text("Project a picture onto the model from three sides (tinted by the fill colour)").clicked() {
                        img_pick = true;
                    }
                    if l.image.is_some() && ui.button("Remove image").clicked() {
                        l.image = None;
                        changed = true;
                    }
                });
            }
            if l.mask.is_some() && ui.button("Clear painted mask").clicked() {
                l.mask = None;
                changed = true;
            }
        }
        if img_pick {
            self.request_import(ImportKind::LayerImage, ui.ctx());
        }
        Self::section(ui, "Smart material");
        egui::ComboBox::from_id_salt("smart").selected_text(paint::SMART[self.smart_pick].name).width(ui.available_width() - 8.0).show_ui(ui, |ui| {
            for (k, s) in paint::SMART.iter().enumerate() {
                ui.selectable_value(&mut self.smart_pick, k, s.name);
            }
        });
        egui::CollapsingHeader::new("Texture set").default_open(false).show(ui, |ui| {
            ui.horizontal(|ui| {
                for r in [512usize, 1024, 2048] {
                    if ui.selectable_label(self.paint_res == r, r.to_string()).on_hover_text("Texture size (paint is kept)").clicked() && self.paint_res != r {
                        self.paint_res = r;
                        self.ensure_paint_surface();
                    }
                }
            });
            changed |= ui.add(egui::Slider::new(&mut self.painter.bump, 0.0..=20.0).text("Bump")).changed();
            ui.checkbox(&mut self.show_material, "Lit material");
            if ui.button("Re-read mesh & bake").clicked() {
                self.painter.surf = None;
                self.ensure_paint_surface();
            }
            light_sliders(ui, &mut self.pbr);
        });
        if changed {
            self.painter.composite_all(&mut self.scene.tex.lock().unwrap());
        }
    }
}

fn light_sliders(ui: &mut egui::Ui, p: &mut crate::pbr::Pbr) {
    ui.add(egui::Slider::new(&mut p.light_azimuth, -180.0..=180.0).text("Light angle"));
    ui.add(egui::Slider::new(&mut p.light_elevation, -10.0..=90.0).text("Light height"));
    ui.add(egui::Slider::new(&mut p.light_intensity, 0.0..=8.0).text("Light"));
    ui.add(egui::Slider::new(&mut p.ambient, 0.0..=2.0).text("Sky"));
    ui.add(egui::Slider::new(&mut p.exposure, 0.1..=4.0).logarithmic(true).text("Exposure"));
}

fn short(n: usize) -> String {
    if n >= 1_000_000 { format!("{:.1}M", n as f32 / 1e6) } else if n >= 10_000 { format!("{:.0}k", n as f32 / 1e3) } else { n.to_string() }
}
