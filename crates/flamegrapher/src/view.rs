//! The interactive window: click-to-zoom flame graph with breadcrumbs,
//! Ctrl+wheel zoom, drag to pan, search and a diff mode.

use std::sync::Arc;
use std::time::Instant;

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Key, Rect, Sense, Stroke, Ui,
};
use flamegraph_format::{format_duration as dur, Profile};

use crate::{color, layout};

const H: f32 = 18.0;
const ICON_RGBA: &[u8] = include_bytes!("../../../assets/icon_rgba64.bin");

pub struct Options {
    /// Print the time to the first painted frame and exit.
    pub bench_startup: Option<Instant>,
}

pub fn run(p: Profile, o: Options) -> Result<(), String> {
    let title = format!("{} — Flamegrapher", if p.title.is_empty() { "Flame graph" } else { &p.title });
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(&title)
            .with_app_id("flamegrapher")
            .with_inner_size([1280.0, 780.0])
            .with_icon(egui::IconData { rgba: ICON_RGBA.to_vec(), width: 64, height: 64 }),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "flamegrapher",
        native,
        Box::new(move |cc| {
            install_fonts(&cc.egui_ctx);
            Ok(Box::new(Viewer::new(p, o)))
        }),
    )
    .map_err(|e| e.to_string())
}

fn install_fonts(ctx: &egui::Context) {
    let mut f = FontDefinitions::empty();
    f.font_data.insert("ui".into(), Arc::new(FontData::from_static(epaint_default_fonts::UBUNTU_LIGHT)));
    f.families.insert(FontFamily::Proportional, vec!["ui".into()]);
    f.families.insert(FontFamily::Monospace, vec!["ui".into()]);
    ctx.set_fonts(f);
}

#[derive(Clone, Copy, PartialEq)]
struct View {
    focus: usize,
    /// Visible window inside the focus frame, as fractions 0..1.
    f0: f64,
    f1: f64,
}

struct Viewer {
    p: Profile,
    xs: Vec<u64>,
    xs_before: Vec<u64>,
    max_depth: u32,
    view: View,
    history: Vec<View>,
    search: String,
    matches: Option<(Vec<bool>, u64)>,
    focus_search: bool,
    side_by_side: bool,
    bench: Option<Instant>,
    frames_painted: u32,
}

impl Viewer {
    fn new(p: Profile, o: Options) -> Self {
        let xs = layout::offsets(&p, false);
        let xs_before = if p.is_diff { layout::offsets(&p, true) } else { Vec::new() };
        let max_depth = p.max_depth();
        Viewer {
            p,
            xs,
            xs_before,
            max_depth,
            view: View { focus: 0, f0: 0.0, f1: 1.0 },
            history: Vec::new(),
            search: String::new(),
            matches: None,
            focus_search: false,
            side_by_side: false,
            bench: o.bench_startup,
            frames_painted: 0,
        }
    }

    fn go(&mut self, v: View) {
        if v != self.view {
            self.history.push(self.view);
            self.view = v;
        }
    }
    fn zoom_to(&mut self, n: usize) {
        self.go(View { focus: n, f0: 0.0, f1: 1.0 });
    }
    fn back(&mut self) {
        if let Some(v) = self.history.pop() {
            self.view = v;
        }
    }

    fn run_search(&mut self) {
        let q = self.search.to_lowercase();
        if q.is_empty() {
            self.matches = None;
            return;
        }
        let p = &self.p;
        let mut set = vec![false; p.nodes.len()];
        let mut total = 0;
        // Ancestors that matched, to avoid counting nested matches twice.
        let mut inside_until = 0usize;
        for i in 0..p.nodes.len() {
            let hit = p.name(i).to_lowercase().contains(&q) || p.detail(i).is_some_and(|d| d.to_lowercase().contains(&q));
            if hit {
                set[i] = true;
                if i >= inside_until {
                    total += p.nodes[i].time;
                    inside_until = p.nodes[i].end as usize;
                }
            }
        }
        self.matches = Some((set, total));
    }

    fn pct(&self, t: u64) -> String {
        format!("{:.1}%", 100.0 * t as f64 / self.p.total_time().max(1) as f64)
    }

    fn delta(&self, n: usize) -> String {
        let (b, a) = (self.p.nodes[n].before_time, self.p.nodes[n].time);
        let sign = if a >= b { "+" } else { "−" };
        let rel = if b > 0 { format!(", {}{:.1}%", if a >= b { "+" } else { "" }, (a as f64 - b as f64) * 100.0 / b as f64) } else { String::new() };
        format!("{} → {} ({sign}{}{rel})", dur(b), dur(a), dur(a.abs_diff(b)))
    }

    fn stats_line(&self) -> String {
        let p = &self.p;
        let n = self.view.focus;
        let mut s = if n == 0 {
            layout::summary(p)
        } else {
            let x = &p.nodes[n];
            let mut s = format!(
                "{}: {} total · {} self · {} steps · {}",
                p.name(n),
                dur(x.time),
                dur(p.self_time(n)),
                x.steps,
                self.pct(x.time)
            );
            if p.is_diff {
                s += &format!(" · {}", self.delta(n));
            }
            s
        };
        if let Some((_, t)) = &self.matches {
            s += &format!(" · matches: {} ({})", dur(*t), self.pct(*t));
        }
        s
    }

    fn header(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        let title = if self.p.title.is_empty() { "Flame graph".to_string() } else { self.p.title.clone() };
        ui.heading(title);
        ui.label(self.stats_line());
        ui.horizontal(|ui| {
            let path = self.p.path(self.view.focus);
            let mut target = None;
            for (k, &n) in path.iter().enumerate() {
                if k > 0 {
                    ui.label("›");
                }
                if ui.link(self.p.name(n)).clicked() {
                    target = Some(n);
                }
            }
            if let Some(n) = target {
                self.zoom_to(n);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.p.is_diff {
                    let label = if self.side_by_side { "Merged view (D)" } else { "Side by side (D)" };
                    if ui.button(label).clicked() {
                        self.side_by_side = !self.side_by_side;
                    }
                }
                let r = ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Search (Ctrl+F)").desired_width(220.0));
                if self.focus_search {
                    r.request_focus();
                    self.focus_search = false;
                }
                if r.changed() {
                    self.run_search();
                }
                if r.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                    self.search.clear();
                    self.run_search();
                }
            });
        });
        ui.add_space(4.0);
    }

    /// Draws one flame graph into `rect` (root at the bottom). Returns the hovered frame.
    fn flame(&self, ui: &Ui, rect: Rect, before: bool) -> Option<usize> {
        let p = &self.p;
        let painter = ui.painter_at(rect);
        let width_of = |i: usize| if before { p.nodes[i].before_time } else { p.nodes[i].time };
        let xs = if before { &self.xs_before } else { &self.xs };
        let View { focus, f0, f1 } = self.view;
        let span = width_of(focus).max(1) as f64;
        let x0 = xs[focus] as f64 + f0 * span;
        let scale = f64::from(rect.width()) / ((f1 - f0) * span);
        let hover_pos = ui.input(|i| i.pointer.hover_pos()).filter(|p| rect.contains(*p));
        let mut hovered = None;
        let dark = ui.visuals().dark_mode;
        let font = FontId::proportional(12.0);

        let mut frame = |i: usize, px: f32, pw: f32, faded: bool| {
            let y = rect.bottom() - (p.nodes[i].depth as f32 + 1.0) * H;
            if y + H < rect.top() {
                return;
            }
            let r = Rect::from_min_size(pos2(rect.left() + px, y), vec2((pw - 1.0).max(0.5), H - 1.0));
            let n = &p.nodes[i];
            let c = if self.matches.as_ref().is_some_and(|(s, _)| s[i]) {
                color::SEARCH
            } else if i == 0 {
                color::ROOT
            } else if p.is_diff && !self.side_by_side {
                color::diff(n.before_time, n.time)
            } else {
                color::frame(p.name(i), p.category_name(n.category))
            };
            let mut fill = Color32::from_rgb(c.0, c.1, c.2);
            let dim = faded || self.matches.as_ref().is_some_and(|(s, _)| !s[i]);
            if dim {
                fill = fill.gamma_multiply(if dark { 0.45 } else { 0.55 });
            }
            painter.rect_filled(r, 2.0, fill);
            if let Some(hp) = hover_pos {
                if r.contains(hp) {
                    hovered = Some(i);
                    painter.rect_stroke(r, 2.0, Stroke::new(1.0, Color32::BLACK), egui::StrokeKind::Inside);
                }
            }
            if pw > 30.0 {
                let label = layout::fit_label(p.name(i), f64::from(pw), 6.6);
                if !label.is_empty() {
                    painter.with_clip_rect(r).text(
                        pos2(r.left() + 3.0, r.center().y),
                        Align2::LEFT_CENTER,
                        label,
                        font.clone(),
                        Color32::BLACK,
                    );
                }
            }
        };

        // Ancestors of the focus span the full width, faded.
        let mut a = focus;
        while a != 0 {
            a = p.nodes[a].parent as usize;
            frame(a, 0.0, rect.width(), true);
        }
        let end = p.nodes[focus].end as usize;
        let mut i = focus;
        let w = f64::from(rect.width());
        while i < end {
            let px = (xs[i] as f64 - x0) * scale;
            let pw = width_of(i) as f64 * scale;
            if pw < 0.35 || px >= w || px + pw <= 0.0 {
                i = p.nodes[i].end as usize;
                continue;
            }
            let (cx, cw) = (px.max(-2.0), (px + pw).min(w + 2.0) - px.max(-2.0));
            frame(i, cx as f32, cw as f32, false);
            i += 1;
        }
        hovered
    }

    fn tooltip(&self, ui: &mut Ui, n: usize) {
        let p = &self.p;
        let x = &p.nodes[n];
        ui.strong(p.name(n));
        ui.label(format!("{} ({}) · self {} · {} steps", dur(x.time), self.pct(x.time), dur(p.self_time(n)), x.steps));
        if p.is_diff {
            ui.label(self.delta(n));
        }
        if let Some(d) = p.detail(n).filter(|d| *d != p.name(n)) {
            ui.label(egui::RichText::new(d).italics());
        }
    }

    fn graph_area(&mut self, ui: &mut Ui) {
        let content_h = (self.max_depth as f32 + 1.0) * H;
        if self.side_by_side && self.p.is_diff {
            let full = ui.available_rect_before_wrap();
            let half = full.height() / 2.0 - 12.0;
            let top = Rect::from_min_size(full.min + vec2(0.0, 14.0), vec2(full.width(), half - 14.0));
            let bottom = Rect::from_min_size(pos2(full.left(), top.bottom() + 24.0), vec2(full.width(), half - 10.0));
            ui.painter().text(full.min, Align2::LEFT_TOP, "Before", FontId::proportional(13.0), ui.visuals().text_color());
            ui.painter().text(pos2(full.left(), top.bottom() + 8.0), Align2::LEFT_TOP, "After", FontId::proportional(13.0), ui.visuals().text_color());
            let resp = ui.allocate_rect(full, Sense::click_and_drag());
            let h1 = self.flame(ui, top, true);
            let h2 = self.flame(ui, bottom, false);
            self.interact(ui, &resp, full, h1.or(h2));
            return;
        }
        egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
            let w = ui.available_width();
            let h = content_h.max(ui.available_height());
            let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click_and_drag());
            let hovered = self.flame(ui, rect, false);
            self.interact(ui, &resp, rect, hovered);
        });
    }

    fn interact(&mut self, ui: &mut Ui, resp: &egui::Response, rect: Rect, hovered: Option<usize>) {
        if let Some(n) = hovered {
            resp.clone().on_hover_ui_at_pointer(|ui| self.tooltip(ui, n));
            if resp.clicked() {
                self.zoom_to(n);
            }
        }
        let View { focus, f0, f1 } = self.view;
        // egui reports Ctrl+wheel and pinch as zoom_delta.
        let zoom = ui.input(|i| i.zoom_delta());
        let factor = if zoom != 1.0 { 1.0 / f64::from(zoom) } else { 1.0 };
        if factor != 1.0 && resp.hovered() {
            let t = ui.input(|i| i.pointer.hover_pos()).map_or(0.5, |p| f64::from((p.x - rect.left()) / rect.width()));
            let span = (f1 - f0) * factor;
            let span = span.clamp(1e-9, 1.0);
            let anchor = f0 + t * (f1 - f0);
            let mut n0 = anchor - t * span;
            n0 = n0.clamp(0.0, 1.0 - span);
            self.view = View { focus, f0: n0, f1: n0 + span };
        }
        if resp.dragged() {
            let dx = f64::from(resp.drag_delta().x / rect.width());
            let span = f1 - f0;
            let n0 = (f0 - dx * span).clamp(0.0, 1.0 - span);
            self.view = View { focus, f0: n0, f1: n0 + span };
        }
    }
}

impl eframe::App for Viewer {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let typing = ui.ctx().memory(|m| m.focused().is_some());
        ui.input_mut(|i| {
            if i.consume_key(egui::Modifiers::COMMAND, Key::F) {
                self.focus_search = true;
            }
        });
        if !typing {
            let (esc, bs, d, home) =
                ui.input(|i| (i.key_pressed(Key::Escape), i.key_pressed(Key::Backspace), i.key_pressed(Key::D), i.key_pressed(Key::Home)));
            if esc || bs {
                self.back();
            }
            if d && self.p.is_diff {
                self.side_by_side = !self.side_by_side;
            }
            if home {
                self.go(View { focus: 0, f0: 0.0, f1: 1.0 });
            }
        }
        egui::Panel::top("header").show(ui, |ui| self.header(ui));
        egui::CentralPanel::default_margins().show(ui, |ui| self.graph_area(ui));

        if let Some(start) = self.bench {
            self.frames_painted += 1;
            if self.frames_painted == 1 {
                println!("first frame after {:.1} ms", start.elapsed().as_secs_f64() * 1000.0);
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}
