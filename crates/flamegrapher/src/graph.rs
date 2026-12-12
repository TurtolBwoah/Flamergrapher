//! One drawable flame graph: a profile with its layout, zoom history,
//! selection and search matches, plus drawing and mouse handling.

use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Stroke, Ui};
use flamegraph_format::{format_duration as dur, Profile};

use crate::settings::{ColorMode, Order, Settings};
use crate::theme::{c32, Theme};
use crate::{color, layout};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct View {
    pub focus: usize,
    /// Visible window inside the focus frame, as fractions 0..1.
    pub f0: f64,
    pub f1: f64,
}

impl View {
    pub const ROOT: View = View { focus: 0, f0: 0.0, f1: 1.0 };
}

pub struct Matches {
    pub set: Vec<bool>,
    /// Time of the outermost matches (nested matches are not counted twice).
    pub total: u64,
    /// The outermost matching frames, in pre-order.
    pub hits: Vec<usize>,
    key: (String, bool),
}

/// Keyboard moves through the tree.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Nav {
    Parent,
    Child,
    Prev,
    Next,
}

pub struct Graph {
    pub p: Profile,
    xs: Vec<u64>,
    xs_before: Vec<u64>,
    order: Order,
    self_time: Vec<u64>,
    max_self: u64,
    pub max_depth: u32,
    pub view: View,
    history: Vec<View>,
    pub selected: Option<usize>,
    pub matches: Option<Matches>,
    /// The frame a context menu was opened on.
    menu_node: Option<usize>,
}

/// What a click or menu asked the app to do beyond this graph.
pub enum Action {
    Sandwich(String),
    Search(String),
    Toast(String),
}

impl Graph {
    pub fn new(p: Profile, order: Order) -> Self {
        let self_time: Vec<u64> = (0..p.nodes.len()).map(|i| p.self_time(i)).collect();
        let max_self = self_time.iter().skip(1).copied().max().unwrap_or(0);
        let max_depth = p.max_depth();
        let mut g = Graph {
            p,
            xs: Vec::new(),
            xs_before: Vec::new(),
            order,
            self_time,
            max_self,
            max_depth,
            view: View::ROOT,
            history: Vec::new(),
            selected: None,
            matches: None,
            menu_node: None,
        };
        g.layout();
        g
    }

    fn layout(&mut self) {
        let f = if self.order == Order::Name { layout::offsets_by_name } else { layout::offsets };
        self.xs = f(&self.p, false);
        self.xs_before = if self.p.is_diff { f(&self.p, true) } else { Vec::new() };
    }

    pub fn set_order(&mut self, order: Order) {
        if order != self.order {
            self.order = order;
            self.layout();
        }
    }

    pub fn go(&mut self, v: View) {
        if v != self.view {
            self.history.push(self.view);
            self.view = v;
        }
    }
    pub fn zoom_to(&mut self, n: usize) {
        self.go(View { focus: n, f0: 0.0, f1: 1.0 });
    }
    pub fn back(&mut self) -> bool {
        self.history.pop().map(|v| self.view = v).is_some()
    }
    pub fn home(&mut self) {
        self.go(View::ROOT);
    }
    /// Zooms the visible window by `factor` (< 1 zooms in) around fraction `t` of the width.
    pub fn zoom_by(&mut self, factor: f64, t: f64) {
        let View { focus, f0, f1 } = self.view;
        let span = ((f1 - f0) * factor).clamp(1e-9, 1.0);
        let anchor = f0 + t * (f1 - f0);
        let n0 = (anchor - t * span).clamp(0.0, 1.0 - span);
        self.view = View { focus, f0: n0, f1: n0 + span };
    }
    fn pan(&mut self, dx: f64) {
        let View { focus, f0, f1 } = self.view;
        let span = f1 - f0;
        let n0 = (f0 - dx * span).clamp(0.0, 1.0 - span);
        self.view = View { focus, f0: n0, f1: n0 + span };
    }

    pub fn pct(&self, t: u64) -> String {
        format!("{:.1}%", 100.0 * t as f64 / self.p.total_time().max(1) as f64)
    }

    pub fn name_index(&self, name: &str) -> Option<u32> {
        self.p.strings.iter().position(|s| s == name).map(|i| i as u32)
    }

    /// Re-runs the search when the query or case setting changed.
    pub fn search(&mut self, q: &str, case: bool) {
        if q.is_empty() {
            self.matches = None;
            return;
        }
        let key = (q.to_string(), case);
        if self.matches.as_ref().is_some_and(|m| m.key == key) {
            return;
        }
        let p = &self.p;
        let fold = |s: &str| if case { s.to_string() } else { s.to_lowercase() };
        let q = fold(q);
        // Names repeat a lot: test each string once.
        let hit_str: Vec<bool> = p.strings.iter().map(|s| !s.is_empty() && fold(s).contains(&q)).collect();
        let mut set = vec![false; p.nodes.len()];
        let mut hits = Vec::new();
        let mut total = 0;
        let mut inside_until = 0usize;
        for (i, n) in p.nodes.iter().enumerate() {
            if hit_str[n.name as usize] || (n.detail != 0 && hit_str[n.detail as usize]) {
                set[i] = true;
                if i >= inside_until {
                    total += n.time;
                    hits.push(i);
                    inside_until = n.end as usize;
                }
            }
        }
        self.matches = Some(Matches { set, total, hits, key });
    }

    /// Zooms to the `k`-th outermost match (wrapping); returns its number and the count.
    pub fn show_match(&mut self, k: isize) -> Option<(usize, usize)> {
        let hits = &self.matches.as_ref()?.hits;
        if hits.is_empty() {
            return None;
        }
        let count = hits.len();
        let i = k.rem_euclid(count as isize) as usize;
        let n = hits[i];
        self.selected = Some(n);
        self.zoom_to(n);
        Some((i + 1, count))
    }

    fn is_ancestor(&self, a: usize, n: usize) -> bool {
        a <= n && n < self.p.nodes[a].end as usize
    }

    /// Moves the selection and scrolls/zooms so it stays visible.
    pub fn navigate(&mut self, nav: Nav) {
        let p = &self.p;
        let cur = self.selected.unwrap_or(self.view.focus);
        let next = if self.selected.is_none() {
            cur
        } else {
            match nav {
                Nav::Parent => p.nodes[cur].parent as usize,
                Nav::Child => p.children(cur).next().unwrap_or(cur),
                Nav::Prev | Nav::Next => {
                    if cur == 0 {
                        0
                    } else {
                        let mut sib: Vec<usize> = p.children(p.nodes[cur].parent as usize).collect();
                        sib.sort_by_key(|&s| self.xs[s]);
                        let k = sib.iter().position(|&s| s == cur).unwrap_or(0);
                        let k = if nav == Nav::Prev { k.saturating_sub(1) } else { (k + 1).min(sib.len() - 1) };
                        sib[k]
                    }
                }
            }
        };
        self.selected = Some(next);
        let focus = self.view.focus;
        if !self.is_ancestor(focus, next) && !self.is_ancestor(next, focus) {
            self.zoom_to(p.nodes[next].parent as usize);
        } else if self.is_ancestor(focus, next) && next != focus {
            // Inside the zoom: make sure it is in the horizontal window.
            let span = self.p.nodes[focus].time.max(1) as f64;
            let a = (self.xs[next] - self.xs[focus]) as f64 / span;
            let b = a + self.p.nodes[next].time as f64 / span;
            if b < self.view.f0 || a > self.view.f1 {
                self.view.f0 = 0.0;
                self.view.f1 = 1.0;
            }
        }
    }

    /// "name\nparent\n...\nroot": the stack from `n` down to the root.
    pub fn stack_text(&self, n: usize) -> String {
        let mut path: Vec<&str> = self.p.path(n).into_iter().map(|i| self.p.name(i)).collect();
        path.reverse();
        path.join("\n")
    }

    pub fn delta(&self, n: usize) -> String {
        let (b, a) = (self.p.nodes[n].before_time, self.p.nodes[n].time);
        let sign = if a >= b { "+" } else { "−" };
        let rel = if b > 0 { format!(", {}{:.1}%", if a >= b { "+" } else { "" }, (a as f64 - b as f64) * 100.0 / b as f64) } else { String::new() };
        format!("before {}, after {} ({sign}{}{rel})", dur(b), dur(a), dur(a.abs_diff(b)))
    }

    /// One line about frame `n` for the status bar.
    pub fn describe(&self, n: usize) -> String {
        let x = &self.p.nodes[n];
        let mut s = format!("{} · {} ({}) · self {} · {} steps", self.p.name(n), dur(x.time), self.pct(x.time), dur(self.self_time[n]), x.steps);
        let focus = self.view.focus;
        if focus != 0 && self.is_ancestor(focus, n) {
            let f = self.p.nodes[focus].time.max(1) as f64;
            s += &format!(" · {:.1}% of {}", 100.0 * x.time as f64 / f, self.p.name(focus));
        }
        if self.p.is_diff {
            s += &format!(" · {}", self.delta(n));
        }
        s
    }

    fn tooltip(&self, ui: &mut Ui, n: usize) {
        let p = &self.p;
        let x = &p.nodes[n];
        ui.strong(p.name(n));
        ui.label(format!("{} ({}) · self {} · {} steps", dur(x.time), self.pct(x.time), dur(self.self_time[n]), x.steps));
        let focus = self.view.focus;
        if focus != 0 && self.is_ancestor(focus, n) {
            let f = p.nodes[focus].time.max(1) as f64;
            ui.label(format!("{:.1}% of {}", 100.0 * x.time as f64 / f, p.name(focus)));
        }
        if p.is_diff {
            ui.label(self.delta(n));
        }
        let cat = p.category_name(x.category);
        if !cat.is_empty() {
            ui.label(format!("category: {cat}"));
        }
        if let Some(d) = p.detail(n).filter(|d| *d != p.name(n)) {
            ui.label(egui::RichText::new(d).italics());
        }
    }
}

/// How to paint a graph this frame.
pub struct Look<'a> {
    pub theme: &'a Theme,
    pub settings: &'a Settings,
    pub palette: color::Palette,
    /// Root at the top.
    pub icicle: bool,
    /// Colour by before/after change instead of by name.
    pub diff_colors: bool,
    /// Name to outline everywhere (the hovered frame's name).
    pub hover_name: Option<&'a str>,
}

/// Draws `g` into `rect`. Returns the hovered frame.
pub fn draw(ui: &Ui, rect: Rect, g: &Graph, look: &Look, before: bool) -> Option<usize> {
    let p = &g.p;
    let (t, s) = (look.theme, look.settings);
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, c32(t.background));
    let visible = rect.intersect(ui.clip_rect());
    let h = s.row_height;
    let width_of = |i: usize| if before { p.nodes[i].before_time } else { p.nodes[i].time };
    let xs = if before { &g.xs_before } else { &g.xs };
    let View { focus, f0, f1 } = g.view;
    let span = width_of(focus).max(1) as f64;
    let x0 = xs[focus] as f64 + f0 * span;
    let scale = f64::from(rect.width()) / ((f1 - f0) * span);
    let hover_pos = ui.input(|i| i.pointer.hover_pos()).filter(|p| visible.contains(*p));
    let mut hovered = None;
    let font = FontId::proportional(s.font_size);
    let char_px = f64::from(s.font_size) * 0.55;
    let label_color = c32(t.frame_text);
    let same = look.hover_name.and_then(|n| g.name_index(n));
    let corner = t.corner_radius;
    let gap = if h >= 14.0 { 1.0 } else { 0.0 };

    let mut frame = |i: usize, px: f32, pw: f32, faded: bool| {
        let depth = p.nodes[i].depth as f32;
        let y = if look.icicle { rect.top() + depth * h } else { rect.bottom() - (depth + 1.0) * h };
        if y + h < visible.top() || y > visible.bottom() {
            return;
        }
        let r = Rect::from_min_size(pos2(rect.left() + px, y), vec2((pw - 1.0).max(0.5), h - gap));
        let n = &p.nodes[i];
        let matched = g.matches.as_ref().map(|m| m.set[i]);
        let mut fill = if matched == Some(true) {
            c32(t.search)
        } else if i == 0 {
            c32(t.root)
        } else if look.diff_colors {
            t.diff(color::diff_ratio(n.before_time, n.time))
        } else {
            match s.color_mode {
                ColorMode::Name => {
                    let c = color::frame_in(&look.palette, p.name(i), p.category_name(n.category));
                    Color32::from_rgb(c.0, c.1, c.2)
                }
                ColorMode::SelfTime => t.heat((g.self_time[i] as f64 / g.max_self.max(1) as f64).sqrt()),
            }
        };
        if faded || matched == Some(false) {
            fill = mix(c32(t.background), fill, t.fade);
        }
        painter.rect_filled(r, corner, fill);
        if g.selected == Some(i) {
            painter.rect_stroke(r, corner, Stroke::new(2.0, c32(t.selected)), egui::StrokeKind::Inside);
        } else if same == Some(n.name) && i != 0 {
            painter.rect_stroke(r, corner, Stroke::new(1.0, c32(t.selected).gamma_multiply(0.7)), egui::StrokeKind::Inside);
        }
        if let Some(hp) = hover_pos
            && r.contains(hp)
        {
            hovered = Some(i);
            painter.rect_stroke(r, corner, Stroke::new(1.0, label_color), egui::StrokeKind::Inside);
        }
        if pw > 2.0 * char_px as f32 + 10.0 {
            let label = layout::fit_label(p.name(i), f64::from(pw), char_px);
            if !label.is_empty() {
                painter.with_clip_rect(r.intersect(visible)).text(pos2(r.left() + 3.0, r.center().y), Align2::LEFT_CENTER, label, font.clone(), label_color);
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

/// `a` blended toward `b` by `k` (0 = a, 1 = b).
fn mix(a: Color32, b: Color32, k: f32) -> Color32 {
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * k.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Mouse handling for a drawn graph: click to zoom, Ctrl+wheel to zoom,
/// drag to pan, right-click for the frame menu.
pub fn interact(ui: &mut Ui, resp: &egui::Response, rect: Rect, g: &mut Graph, hovered: Option<usize>, tooltips: bool) -> Vec<Action> {
    let mut actions = Vec::new();
    if let Some(n) = hovered {
        if tooltips && !resp.context_menu_opened() {
            resp.clone().on_hover_ui_at_pointer(|ui| g.tooltip(ui, n));
        }
        if resp.clicked() {
            g.selected = Some(n);
            g.zoom_to(n);
        }
        if resp.secondary_clicked() {
            g.menu_node = Some(n);
        }
    } else if resp.clicked() {
        g.selected = None;
    }
    resp.context_menu(|ui| {
        let Some(n) = g.menu_node else {
            ui.close();
            return;
        };
        let name = g.p.name(n).to_string();
        ui.label(egui::RichText::new(&name).strong());
        ui.separator();
        if ui.button("Zoom to frame").clicked() {
            g.selected = Some(n);
            g.zoom_to(n);
            ui.close();
        }
        if n != 0 && ui.button("Zoom to parent").clicked() {
            g.zoom_to(g.p.nodes[n].parent as usize);
            ui.close();
        }
        if n != 0 && ui.button("Callers and callees").clicked() {
            actions.push(Action::Sandwich(name.clone()));
            ui.close();
        }
        if ui.button("Highlight all with this name").clicked() {
            actions.push(Action::Search(name.clone()));
            ui.close();
        }
        ui.separator();
        if ui.button("Copy name").clicked() {
            ui.ctx().copy_text(name.clone());
            actions.push(Action::Toast(format!("Copied \"{name}\"")));
            ui.close();
        }
        if ui.button("Copy stack").clicked() {
            ui.ctx().copy_text(g.stack_text(n));
            actions.push(Action::Toast("Copied the stack".into()));
            ui.close();
        }
        if let Some(d) = g.p.detail(n).map(str::to_string)
            && ui.button("Copy detail").clicked()
        {
            ui.ctx().copy_text(d);
            actions.push(Action::Toast("Copied the detail".into()));
            ui.close();
        }
        if ui.button("Copy summary").clicked() {
            ui.ctx().copy_text(g.describe(n));
            actions.push(Action::Toast("Copied the summary".into()));
            ui.close();
        }
    });
    // egui reports Ctrl+wheel and pinch as zoom_delta.
    let zoom = ui.input(|i| i.zoom_delta());
    if zoom != 1.0 && resp.hovered() {
        let t = ui.input(|i| i.pointer.hover_pos()).map_or(0.5, |p| f64::from((p.x - rect.left()) / rect.width()));
        g.zoom_by(1.0 / f64::from(zoom), t);
    }
    if resp.dragged_by(egui::PointerButton::Primary) {
        g.pan(f64::from(resp.drag_delta().x / rect.width()));
    }
    actions
}

#[cfg(test)]
mod tests {
    use super::*;
    use flamegraph_format::Builder;

    fn graph() -> Graph {
        let mut b = Builder::new("t");
        b.add_stack(&["main", "a", "x"], 30, 1);
        b.add_stack(&["main", "b"], 20, 1);
        b.add_stack(&["main", "c", "x"], 10, 1);
        Graph::new(b.finish(), Order::Widest)
    }

    #[test]
    fn search_counts_outermost_and_cycles() {
        let mut g = graph();
        g.search("X", false);
        let m = g.matches.as_ref().unwrap();
        assert_eq!(m.total, 40);
        assert_eq!(m.hits.len(), 2);
        g.search("X", true);
        assert!(g.matches.as_ref().unwrap().hits.is_empty());
        g.search("x", true);
        assert_eq!(g.show_match(0), Some((1, 2)));
        assert_eq!(g.show_match(2), Some((1, 2)));
        assert_eq!(g.show_match(-1), Some((2, 2)));
        assert_eq!(g.view.focus, g.selected.unwrap());
    }

    #[test]
    fn keyboard_navigation() {
        let mut g = graph();
        g.navigate(Nav::Child);
        assert_eq!(g.selected, Some(0));
        g.navigate(Nav::Child);
        g.navigate(Nav::Child);
        let a = g.selected.unwrap();
        assert_eq!(g.p.name(a), "a");
        g.navigate(Nav::Next);
        assert_eq!(g.p.name(g.selected.unwrap()), "b");
        g.navigate(Nav::Next);
        g.navigate(Nav::Next);
        assert_eq!(g.p.name(g.selected.unwrap()), "c");
        g.navigate(Nav::Prev);
        assert_eq!(g.p.name(g.selected.unwrap()), "b");
        g.navigate(Nav::Parent);
        assert_eq!(g.p.name(g.selected.unwrap()), "main");

        // Moving to a frame outside the zoom zooms out to its parent.
        g.zoom_to(a);
        g.selected = Some(a);
        g.navigate(Nav::Next);
        assert_eq!(g.p.name(g.view.focus), "main");
    }

    #[test]
    fn alphabetical_order_relayouts() {
        let mut g = graph();
        let main = g.p.children(0).next().unwrap();
        let first = |g: &Graph| g.p.children(main).min_by_key(|&c| g.xs[c]).map(|c| g.p.name(c).to_string());
        assert_eq!(first(&g).as_deref(), Some("a"));
        g.set_order(Order::Name);
        let c = g.p.children(main).find(|&c| g.p.name(c) == "c").unwrap();
        let b = g.p.children(main).find(|&c| g.p.name(c) == "b").unwrap();
        assert!(g.xs[b] < g.xs[c]);
    }
}
