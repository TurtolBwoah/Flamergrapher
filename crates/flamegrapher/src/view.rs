//! The window: menu bar, start screen, flame graph / inverted / functions /
//! callers-and-callees tabs, search, status bar, and the Settings window.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Key, Modifiers, Rect, RichText, Sense, Ui,
};
use flamegraph_format::{encode, format_duration as dur, Profile};

use crate::graph::{self, Action, Graph, Look, Nav};
use crate::settings::{self, Order, Settings};
use crate::theme::{c32, Theme};
use crate::transform::{self, FnStat};
use crate::{export, import, layout};

const ICON_RGBA: &[u8] = include_bytes!("../../../assets/icon_rgba64.bin");

pub struct Options {
    /// Print the time to the first painted frame and exit.
    pub bench_startup: Option<Instant>,
}

/// A profile to show at startup, and the file it came from.
pub struct Opened {
    pub profile: Profile,
    pub path: Option<PathBuf>,
}

pub fn run(opened: Option<Opened>, o: Options) -> Result<(), String> {
    let title = window_title(opened.as_ref().map(|d| &d.profile));
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(&title)
            .with_app_id("flamegrapher")
            .with_inner_size([1280.0, 780.0])
            .with_drag_and_drop(true)
            .with_icon(egui::IconData { rgba: ICON_RGBA.to_vec(), width: 64, height: 64 }),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "flamegrapher",
        native,
        Box::new(move |cc| {
            install_fonts(&cc.egui_ctx);
            Ok(Box::new(Viewer::new(opened, o)))
        }),
    )
    .map_err(|e| e.to_string())
}

fn window_title(p: Option<&Profile>) -> String {
    match p {
        Some(p) if !p.title.is_empty() => format!("{} — Flamegrapher", p.title),
        Some(_) => "Flame graph — Flamegrapher".into(),
        None => "Flamegrapher".into(),
    }
}

fn install_fonts(ctx: &egui::Context) {
    let mut f = FontDefinitions::empty();
    f.font_data.insert("ui".into(), Arc::new(FontData::from_static(epaint_default_fonts::UBUNTU_LIGHT)));
    f.families.insert(FontFamily::Proportional, vec!["ui".into()]);
    f.families.insert(FontFamily::Monospace, vec!["ui".into()]);
    ctx.set_fonts(f);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab {
    Flame,
    Inverted,
    Functions,
    Sandwich,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FnSort {
    SelfTime,
    Total,
    Frames,
    Name,
}

struct Sandwich {
    name: String,
    callers: Graph,
    callees: Graph,
}

/// An open profile and everything derived from it.
struct Doc {
    path: Option<PathBuf>,
    main: Graph,
    inverted: Option<Graph>,
    functions: Option<Vec<FnStat>>,
    sandwich: Option<Sandwich>,
    tab: Tab,
    side_by_side: bool,
    fn_sort: FnSort,
    fn_desc: bool,
    fn_filter: String,
    /// Sorted, filtered rows of `functions`, and what they were computed for.
    fn_rows: Vec<usize>,
    fn_rows_key: Option<(FnSort, bool, String)>,
    fn_selected: Option<u32>,
}

impl Doc {
    fn new(p: Profile, path: Option<PathBuf>, order: Order) -> Self {
        Doc {
            path,
            main: Graph::new(p, order),
            inverted: None,
            functions: None,
            sandwich: None,
            tab: Tab::Flame,
            side_by_side: false,
            fn_sort: FnSort::SelfTime,
            fn_desc: true,
            fn_filter: String::new(),
            fn_rows: Vec::new(),
            fn_rows_key: None,
            fn_selected: None,
        }
    }

    fn set_tab(&mut self, tab: Tab, order: Order) {
        match tab {
            Tab::Inverted if self.main.p.is_diff => return,
            Tab::Inverted if self.inverted.is_none() => self.inverted = Some(Graph::new(transform::inverted(&self.main.p), order)),
            Tab::Functions if self.functions.is_none() => self.functions = Some(transform::functions(&self.main.p)),
            Tab::Sandwich if self.sandwich.is_none() => return,
            _ => {}
        }
        self.tab = tab;
    }

    fn open_sandwich(&mut self, name: &str, order: Order) {
        let Some(idx) = self.main.name_index(name) else { return };
        let (callers, callees) = transform::sandwich(&self.main.p, idx);
        self.sandwich = Some(Sandwich { name: name.to_string(), callers: Graph::new(callers, order), callees: Graph::new(callees, order) });
        self.tab = Tab::Sandwich;
    }

    /// The graph that keys and search navigation act on.
    fn primary(&mut self) -> Option<&mut Graph> {
        match self.tab {
            Tab::Flame => Some(&mut self.main),
            Tab::Inverted => self.inverted.as_mut(),
            Tab::Sandwich => self.sandwich.as_mut().map(|s| &mut s.callees),
            Tab::Functions => None,
        }
    }

    fn graphs_mut(&mut self) -> impl Iterator<Item = &mut Graph> {
        let (callers, callees) = match &mut self.sandwich {
            Some(s) => (Some(&mut s.callers), Some(&mut s.callees)),
            None => (None, None),
        };
        std::iter::once(&mut self.main).chain(self.inverted.as_mut()).chain(callers).chain(callees)
    }
}

/// Deferred work, run after the panels are drawn.
enum Cmd {
    Open(PathBuf),
    Reload,
    Close,
    Export(&'static str),
    Tab(Tab),
    Sandwich(String),
    Search(String),
    Toast(String),
}

struct Viewer {
    doc: Option<Doc>,
    settings: Settings,
    saved: Settings,
    changed_at: Option<Instant>,
    settings_win: settings::Window,
    theme: Theme,
    applied: Option<(Theme, f32)>,
    search: String,
    focus_search: bool,
    match_cursor: isize,
    match_label: Option<String>,
    open_path: String,
    error: Option<String>,
    toast: Option<(String, Instant)>,
    help_open: bool,
    /// Frame hovered last frame (its name outlines matching frames) and its description.
    hover: Option<(String, String)>,
    cmds: Vec<Cmd>,
    bench: Option<Instant>,
    frames_painted: u32,
}

impl Viewer {
    fn new(opened: Option<Opened>, o: Options) -> Self {
        let mut settings = Settings::load();
        let doc = opened.map(|d| {
            if let Some(p) = &d.path {
                settings.add_recent(p);
            }
            Doc::new(d.profile, d.path, settings.order)
        });
        let mut win = settings::Window::default();
        win.open = settings.show_on_startup && o.bench_startup.is_none();
        Viewer {
            doc,
            saved: Settings::load(),
            theme: settings.active_theme(),
            settings,
            changed_at: None,
            settings_win: win,
            applied: None,
            search: String::new(),
            focus_search: false,
            match_cursor: 0,
            match_label: None,
            open_path: String::new(),
            error: None,
            toast: None,
            help_open: false,
            hover: None,
            cmds: Vec::new(),
            bench: o.bench_startup,
            frames_painted: 0,
        }
    }

    fn toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    fn apply_theme(&mut self, ctx: &egui::Context) {
        self.theme = self.settings.active_theme();
        let want = (self.theme.clone(), self.settings.ui_scale);
        if self.applied.as_ref() != Some(&want) {
            let which = if self.theme.dark { egui::Theme::Dark } else { egui::Theme::Light };
            ctx.set_theme(which);
            ctx.set_visuals_of(which, self.theme.visuals());
            ctx.set_zoom_factor(self.settings.ui_scale);
            self.applied = Some(want);
        }
    }

    /// Saves settings shortly after the last change, so dragging a colour picker
    /// does not write the file every frame.
    fn autosave(&mut self, ctx: &egui::Context) {
        if self.settings == self.saved {
            self.changed_at = None;
            return;
        }
        let at = *self.changed_at.get_or_insert_with(Instant::now);
        if at.elapsed() > Duration::from_millis(600) {
            if let Err(e) = self.settings.save() {
                self.toast(format!("Could not save settings: {e}"));
            }
            self.saved = self.settings.clone();
            self.changed_at = None;
        } else {
            ctx.request_repaint_after(Duration::from_millis(650));
        }
    }

    fn open(&mut self, path: &Path, ctx: &egui::Context) {
        match crate::load(path) {
            Ok(p) => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Title(window_title(Some(&p))));
                self.settings.add_recent(path);
                self.doc = Some(Doc::new(p, Some(path.to_path_buf()), self.settings.order));
                self.error = None;
                self.match_label = None;
                self.toast(format!("Opened {}", path.display()));
            }
            Err(e) => {
                self.error = Some(e.clone());
                self.toast(e);
            }
        }
    }

    fn export(&mut self, ext: &'static str) {
        let Some(doc) = &self.doc else { return };
        let (p, suffix) = match doc.tab {
            Tab::Inverted => (doc.inverted.as_ref().map_or(&doc.main.p, |g| &g.p), "-inverted"),
            _ => (&doc.main.p, ""),
        };
        let base = doc.path.clone().unwrap_or_else(|| {
            let name: String = p.title.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
            PathBuf::from(if name.trim_matches('-').is_empty() { "flamegraph".to_string() } else { name })
        });
        let stem = base.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "flamegraph".into());
        let mut out = base.with_file_name(format!("{stem}{suffix}.{ext}"));
        if Some(&out) == doc.path.as_ref() {
            out = base.with_file_name(format!("{stem}-export.{ext}"));
        }
        let o = export::Options { width: if ext == "png" { 1920 } else { 1200 }, min_width: 0.1 };
        let bytes = match ext {
            "svg" => Ok(export::svg::render(p, &o).into_bytes()),
            "html" => Ok(export::html::render(p).into_bytes()),
            "png" => export::png::render(p, &o),
            "json" => serde_json::to_vec(&import::json::to_json(p)).map_err(|e| e.to_string()),
            _ => Ok(encode(p)),
        };
        let res = bytes.and_then(|b| std::fs::write(&out, b).map_err(|e| e.to_string()));
        match res {
            Ok(()) => self.toast(format!("Saved {}", out.display())),
            Err(e) => self.toast(format!("Export failed: {e}")),
        }
    }

    fn run_cmds(&mut self, ctx: &egui::Context) {
        let order = self.settings.order;
        for cmd in std::mem::take(&mut self.cmds) {
            match cmd {
                Cmd::Open(p) => self.open(&p, ctx),
                Cmd::Reload => {
                    if let Some(p) = self.doc.as_ref().and_then(|d| d.path.clone()) {
                        let tab = self.doc.as_ref().map(|d| d.tab);
                        self.open(&p, ctx);
                        if let (Some(d), Some(t)) = (&mut self.doc, tab) {
                            d.set_tab(t, order);
                        }
                    } else {
                        self.toast("Nothing to reload: this profile has no file");
                    }
                }
                Cmd::Close => {
                    self.doc = None;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Title(window_title(None)));
                }
                Cmd::Export(ext) => self.export(ext),
                Cmd::Tab(t) => {
                    if let Some(d) = &mut self.doc {
                        d.set_tab(t, order);
                    }
                }
                Cmd::Sandwich(name) => {
                    if let Some(d) = &mut self.doc {
                        d.open_sandwich(&name, order);
                    }
                }
                Cmd::Search(name) => {
                    self.search = name;
                    self.match_cursor = 0;
                    self.match_label = None;
                    if let Some(d) = &mut self.doc
                        && d.tab == Tab::Functions
                    {
                        d.tab = Tab::Flame;
                    }
                }
                Cmd::Toast(m) => self.toast(m),
            }
        }
    }

    fn take_actions(&mut self, actions: Vec<Action>) {
        for a in actions {
            self.cmds.push(match a {
                Action::Sandwich(n) => Cmd::Sandwich(n),
                Action::Search(n) => Cmd::Search(n),
                Action::Toast(m) => Cmd::Toast(m),
            });
        }
    }

    // ---- input ----

    fn keys(&mut self, ctx: &egui::Context) {
        let cmd = |i: &mut egui::InputState, k: Key| i.consume_key(Modifiers::COMMAND, k);
        let (find, settings, reload, close) = ctx.input_mut(|i| (cmd(i, Key::F), cmd(i, Key::Comma), i.consume_key(Modifiers::NONE, Key::F5), cmd(i, Key::W)));
        if find {
            self.focus_search = true;
        }
        if settings {
            self.settings_win.open = !self.settings_win.open;
        }
        if reload {
            self.cmds.push(Cmd::Reload);
        }
        if close {
            self.cmds.push(Cmd::Close);
        }
        let (f3, shift) = ctx.input(|i| (i.key_pressed(Key::F3), i.modifiers.shift));
        if f3 {
            self.next_match(if shift { -1 } else { 1 });
        }
        if ctx.input(|i| i.key_pressed(Key::F1)) {
            self.help_open = !self.help_open;
        }
        let typing = ctx.memory(|m| m.focused().is_some());
        if typing {
            return;
        }
        let pressed = |k: Key| ctx.input(|i| i.key_pressed(k) && !i.modifiers.command);
        let order = self.settings.order;
        if pressed(Key::I) {
            self.settings.icicle = !self.settings.icicle;
        }
        for (k, t) in [(Key::Num1, Tab::Flame), (Key::Num2, Tab::Inverted), (Key::Num3, Tab::Functions), (Key::Num4, Tab::Sandwich)] {
            if pressed(k) {
                self.cmds.push(Cmd::Tab(t));
            }
        }
        let icicle = self.settings.icicle;
        let Some(doc) = &mut self.doc else { return };
        if pressed(Key::D) && doc.main.p.is_diff {
            doc.side_by_side = !doc.side_by_side;
        }
        if doc.tab == Tab::Functions {
            return;
        }
        let sandwich = doc.tab == Tab::Sandwich;
        let Some(g) = doc.primary() else { return };
        if pressed(Key::Escape) || pressed(Key::Backspace) {
            if !g.back() && g.selected.take().is_none() && sandwich {
                doc.set_tab(Tab::Functions, order);
            }
            return;
        }
        if pressed(Key::Home) {
            g.home();
        }
        if pressed(Key::Enter)
            && let Some(n) = g.selected
        {
            g.zoom_to(n);
        }
        // In the callees half and in icicle mode the root is at the top.
        let down_is_child = icicle || sandwich;
        let nav = [
            (Key::ArrowUp, if down_is_child { Nav::Parent } else { Nav::Child }),
            (Key::ArrowDown, if down_is_child { Nav::Child } else { Nav::Parent }),
            (Key::ArrowLeft, Nav::Prev),
            (Key::ArrowRight, Nav::Next),
        ];
        for (k, n) in nav {
            if pressed(k) {
                g.navigate(n);
            }
        }
        if pressed(Key::Plus) || pressed(Key::Equals) {
            g.zoom_by(0.7, 0.5);
        }
        if pressed(Key::Minus) {
            g.zoom_by(1.0 / 0.7, 0.5);
        }
    }

    fn next_match(&mut self, step: isize) {
        let Some(g) = self.doc.as_mut().and_then(Doc::primary) else { return };
        self.match_cursor += step;
        match g.show_match(self.match_cursor - 1) {
            Some((i, n)) => self.match_label = Some(format!("{i}/{n}")),
            None => self.match_label = None,
        }
    }

    fn handle_drops(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if let Some(p) = dropped.into_iter().next() {
            self.cmds.push(Cmd::Open(p));
        }
    }

    // ---- panels ----

    fn menu_bar(&mut self, ui: &mut Ui) {
        egui::containers::menu::MenuBar::new().ui(ui, |ui| {
            let has_doc = self.doc.is_some();
            let has_path = self.doc.as_ref().is_some_and(|d| d.path.is_some());
            ui.menu_button("File", |ui| {
                ui.add_enabled_ui(!self.settings.recent.is_empty(), |ui| {
                    ui.menu_button("Open recent", |ui| {
                        for r in self.settings.recent.clone() {
                            if ui.button(&r).clicked() {
                                self.cmds.push(Cmd::Open(PathBuf::from(&r)));
                                ui.close();
                            }
                        }
                    });
                });
                if ui.add_enabled(has_path, egui::Button::new("Reload").shortcut_text("F5")).clicked() {
                    self.cmds.push(Cmd::Reload);
                    ui.close();
                }
                ui.add_enabled_ui(has_doc, |ui| {
                    ui.menu_button("Export", |ui| {
                        for (label, ext) in [("SVG", "svg"), ("Interactive HTML", "html"), ("PNG", "png"), ("JSON", "json"), (".flamegraph", "flamegraph")] {
                            if ui.button(label).clicked() {
                                self.cmds.push(Cmd::Export(ext));
                                ui.close();
                            }
                        }
                        ui.label(RichText::new("Saved next to the open file").weak());
                    });
                });
                if ui.add_enabled(has_doc, egui::Button::new("Close").shortcut_text("Ctrl+W")).clicked() {
                    self.cmds.push(Cmd::Close);
                    ui.close();
                }
                ui.separator();
                if ui.button("Quit").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button("View", |ui| {
                ui.add_enabled_ui(has_doc, |ui| {
                    for (label, t, key) in [
                        ("Flame graph", Tab::Flame, "1"),
                        ("Inverted (bottom-up)", Tab::Inverted, "2"),
                        ("Functions", Tab::Functions, "3"),
                        ("Callers and callees", Tab::Sandwich, "4"),
                    ] {
                        if ui.add(egui::Button::new(label).shortcut_text(key)).clicked() {
                            self.cmds.push(Cmd::Tab(t));
                            ui.close();
                        }
                    }
                });
                ui.separator();
                ui.checkbox(&mut self.settings.icicle, "Icicle (root at top)  I");
                ui.menu_button("Sibling order", |ui| {
                    ui.radio_value(&mut self.settings.order, Order::Widest, "Widest first");
                    ui.radio_value(&mut self.settings.order, Order::Name, "Alphabetical");
                });
                ui.menu_button("Colour by", |ui| {
                    ui.radio_value(&mut self.settings.color_mode, settings::ColorMode::Name, "Name and category");
                    ui.radio_value(&mut self.settings.color_mode, settings::ColorMode::SelfTime, "Self time");
                });
                ui.menu_button("Theme", |ui| {
                    for t in self.settings.themes() {
                        ui.radio_value(&mut self.settings.theme, t.name.clone(), &t.name);
                    }
                });
                if let Some(d) = &mut self.doc
                    && d.main.p.is_diff
                {
                    ui.checkbox(&mut d.side_by_side, "Diff side by side  D");
                }
                ui.separator();
                if ui.add_enabled(has_doc, egui::Button::new("Reset zoom").shortcut_text("Home")).clicked() {
                    if let Some(g) = self.doc.as_mut().and_then(Doc::primary) {
                        g.home();
                    }
                    ui.close();
                }
            });
            if ui.button("Settings").on_hover_text("Ctrl+,").clicked() {
                self.settings_win.open = !self.settings_win.open;
            }
            ui.menu_button("Help", |ui| {
                if ui.add(egui::Button::new("Keyboard shortcuts").shortcut_text("F1")).clicked() {
                    self.help_open = true;
                    ui.close();
                }
                ui.label(RichText::new(format!("Flamegrapher {}", env!("CARGO_PKG_VERSION"))).weak());
            });
        });
    }

    fn header(&mut self, ui: &mut Ui) {
        let Some(doc) = &mut self.doc else { return };
        ui.add_space(4.0);
        let title = if doc.main.p.title.is_empty() { "Flame graph".to_string() } else { doc.main.p.title.clone() };
        ui.horizontal(|ui| {
            ui.heading(title);
            ui.add_space(12.0);
            let tabs = [(Tab::Flame, "Flame graph"), (Tab::Inverted, "Inverted"), (Tab::Functions, "Functions"), (Tab::Sandwich, "Callers / callees")];
            for (t, label) in tabs {
                let enabled = match t {
                    Tab::Inverted => !doc.main.p.is_diff,
                    Tab::Sandwich => doc.sandwich.is_some(),
                    _ => true,
                };
                let hint = match t {
                    Tab::Sandwich if !enabled => "Right-click a frame or double-click a function to see its callers and callees",
                    Tab::Inverted if !enabled => "Not available for diff profiles",
                    _ => "",
                };
                let r = ui.add_enabled(enabled, egui::Button::selectable(doc.tab == t, label));
                let r = if hint.is_empty() { r } else { r.on_disabled_hover_text(hint) };
                if r.clicked() {
                    self.cmds.push(Cmd::Tab(t));
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if doc.tab != Tab::Functions {
                    if ui.small_button("›").on_hover_text("Next match (Enter, F3)").clicked() {
                        self.match_cursor += 1;
                        self.match_label = doc.primary().and_then(|g| g.show_match(self.match_cursor - 1)).map(|(i, n)| format!("{i}/{n}"));
                    }
                    if ui.small_button("‹").on_hover_text("Previous match (Shift+Enter, Shift+F3)").clicked() {
                        self.match_cursor -= 1;
                        self.match_label = doc.primary().and_then(|g| g.show_match(self.match_cursor - 1)).map(|(i, n)| format!("{i}/{n}"));
                    }
                    if let Some(l) = &self.match_label {
                        ui.label(l);
                    }
                    let case = &mut self.settings.search_case_sensitive;
                    if ui.selectable_label(*case, "Aa").on_hover_text("Match case").clicked() {
                        *case = !*case;
                    }
                    let r = ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Search (Ctrl+F)").desired_width(220.0));
                    if self.focus_search {
                        r.request_focus();
                        self.focus_search = false;
                    }
                    if r.changed() {
                        self.match_cursor = 0;
                        self.match_label = None;
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        let back = ui.input(|i| i.modifiers.shift);
                        self.match_cursor += if back { -1 } else { 1 };
                        self.match_label = doc.primary().and_then(|g| g.show_match(self.match_cursor - 1)).map(|(i, n)| format!("{i}/{n}"));
                        r.request_focus();
                    }
                    if r.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                        self.search.clear();
                        self.match_label = None;
                    }
                }
            });
        });
        ui.label(stats_line(doc));
        ui.horizontal_wrapped(|ui| {
            if doc.main.p.is_diff && doc.tab == Tab::Flame {
                let label = if doc.side_by_side { "Merged view (D)" } else { "Side by side (D)" };
                if ui.button(label).clicked() {
                    doc.side_by_side = !doc.side_by_side;
                }
            }
            if let Some(g) = doc.primary() {
                let path = g.p.path(g.view.focus);
                let mut target = None;
                for (k, &n) in path.iter().enumerate() {
                    if k > 0 {
                        ui.label("›");
                    }
                    if ui.link(g.p.name(n)).clicked() {
                        target = Some(n);
                    }
                }
                if let Some(n) = target {
                    g.zoom_to(n);
                }
            }
        });
        ui.add_space(4.0);
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let toast = self.toast.as_ref().filter(|(m, t)| !m.is_empty() && t.elapsed() < Duration::from_secs(4));
            if let Some((m, t)) = toast {
                ui.label(RichText::new(m).strong());
                ui.ctx().request_repaint_after(Duration::from_secs(4).saturating_sub(t.elapsed()));
            } else if let Some((_, d)) = &self.hover {
                ui.label(d);
            } else if self.doc.is_some() {
                ui.label(RichText::new("Click to zoom · right-click for more · Ctrl+wheel to zoom · drag to pan · arrows to move").weak());
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new("F1 shortcuts · Ctrl+, settings").weak());
            });
        });
    }

    fn look(&self) -> Look<'_> {
        Look {
            theme: &self.theme,
            settings: &self.settings,
            palette: self.theme.palette(),
            icicle: self.settings.icicle,
            diff_colors: false,
            hover_name: if self.settings.highlight_same_name { self.hover.as_ref().map(|(n, _)| n.as_str()) } else { None },
        }
    }

    fn graph_area(&mut self, ui: &mut Ui) {
        let Some(mut doc) = self.doc.take() else { return };
        let mut hovered: Option<(String, String)> = None;
        let mut actions = Vec::new();
        let search = self.search.clone();
        let case = self.settings.search_case_sensitive;
        let order = self.settings.order;
        for g in doc.graphs_mut() {
            g.set_order(order);
        }
        if let Some(g) = doc.primary() {
            g.search(&search, case);
        }
        if let Some(s) = &mut doc.sandwich {
            s.callers.search(&search, case);
        }
        let tooltips = self.settings.tooltips;
        let row_h = self.settings.row_height;
        let mut note = |g: &Graph, n: Option<usize>| {
            if let Some(n) = n {
                hovered = Some((g.p.name(n).to_string(), g.describe(n)));
            }
        };
        match doc.tab {
            Tab::Functions => self.functions_table(ui, &mut doc),
            Tab::Sandwich if doc.sandwich.is_some() => {
                let s = doc.sandwich.as_mut().unwrap();
                let full = ui.available_rect_before_wrap();
                let label_h = 18.0;
                let half = (full.height() - 2.0 * label_h) / 2.0;
                let top = Rect::from_min_size(full.min + vec2(0.0, label_h), vec2(full.width(), half));
                let bottom = Rect::from_min_size(pos2(full.left(), top.bottom() + label_h), vec2(full.width(), half));
                let tc = ui.visuals().text_color();
                let font = FontId::proportional(13.0);
                ui.painter().text(full.min, Align2::LEFT_TOP, format!("Callers of {} (read upwards)", s.name), font.clone(), tc);
                ui.painter().text(pos2(full.left(), top.bottom() + 2.0), Align2::LEFT_TOP, format!("Callees of {}", s.name), font, tc);
                let r1 = ui.interact(top, ui.make_persistent_id("callers"), Sense::click_and_drag());
                let r2 = ui.interact(bottom, ui.make_persistent_id("callees"), Sense::click_and_drag());
                let look = Look { icicle: false, ..self.look() };
                let h1 = graph::draw(ui, top, &s.callers, &look, false);
                let look = Look { icicle: true, ..self.look() };
                let h2 = graph::draw(ui, bottom, &s.callees, &look, false);
                ui.allocate_rect(full, Sense::hover());
                actions.extend(graph::interact(ui, &r1, top, &mut s.callers, h1, tooltips));
                actions.extend(graph::interact(ui, &r2, bottom, &mut s.callees, h2, tooltips));
                note(&s.callers, h1);
                note(&s.callees, h2);
            }
            Tab::Flame if doc.side_by_side && doc.main.p.is_diff => {
                let full = ui.available_rect_before_wrap();
                let half = full.height() / 2.0 - 12.0;
                let top = Rect::from_min_size(full.min + vec2(0.0, 16.0), vec2(full.width(), half - 16.0));
                let bottom = Rect::from_min_size(pos2(full.left(), top.bottom() + 26.0), vec2(full.width(), half - 10.0));
                let tc = ui.visuals().text_color();
                ui.painter().text(full.min, Align2::LEFT_TOP, "Before", FontId::proportional(13.0), tc);
                ui.painter().text(pos2(full.left(), top.bottom() + 8.0), Align2::LEFT_TOP, "After", FontId::proportional(13.0), tc);
                let resp = ui.allocate_rect(full, Sense::click_and_drag());
                let look = self.look();
                let h1 = graph::draw(ui, top, &doc.main, &look, true);
                let h2 = graph::draw(ui, bottom, &doc.main, &look, false);
                let h = h1.or(h2);
                actions.extend(graph::interact(ui, &resp, full, &mut doc.main, h, tooltips));
                note(&doc.main, h);
            }
            _ => {
                let diff_colors = doc.main.p.is_diff && doc.tab == Tab::Flame;
                let look = Look { diff_colors, ..self.look() };
                let icicle = look.icicle;
                let g = if doc.tab == Tab::Inverted { doc.inverted.as_mut().unwrap() } else { &mut doc.main };
                let content_h = (g.max_depth as f32 + 1.0) * row_h;
                egui::ScrollArea::vertical().stick_to_bottom(!icicle).auto_shrink([false, false]).show(ui, |ui| {
                    let w = ui.available_width();
                    let h = content_h.max(ui.available_height());
                    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click_and_drag());
                    let hov = graph::draw(ui, rect, g, &look, false);
                    actions.extend(graph::interact(ui, &resp, rect, g, hov, tooltips));
                    note(g, hov);
                });
            }
        }
        self.hover = hovered;
        self.doc = Some(doc);
        self.take_actions(actions);
    }

    fn functions_table(&mut self, ui: &mut Ui, doc: &mut Doc) {
        let Some(stats) = &doc.functions else { return };
        let p = &doc.main.p;
        let key = (doc.fn_sort, doc.fn_desc, doc.fn_filter.to_lowercase());
        if doc.fn_rows_key.as_ref() != Some(&key) {
            let f = &key.2;
            let mut rows: Vec<usize> = (0..stats.len()).filter(|&i| f.is_empty() || p.str(stats[i].name).to_lowercase().contains(f)).collect();
            rows.sort_by(|&a, &b| {
                let (x, y) = (&stats[a], &stats[b]);
                let o = match doc.fn_sort {
                    FnSort::SelfTime => x.self_time.cmp(&y.self_time),
                    FnSort::Total => x.total_time.cmp(&y.total_time),
                    FnSort::Frames => x.frames.cmp(&y.frames),
                    FnSort::Name => p.str(y.name).cmp(p.str(x.name)),
                };
                if doc.fn_desc { o.reverse() } else { o }
            });
            doc.fn_rows = rows;
            doc.fn_rows_key = Some(key);
        }
        ui.horizontal(|ui| {
            ui.label("Filter");
            ui.add(egui::TextEdit::singleline(&mut doc.fn_filter).hint_text("function name").desired_width(260.0));
            ui.label(RichText::new(format!("{} of {} functions · double-click for callers and callees · right-click for more", doc.fn_rows.len(), stats.len())).weak());
        });
        ui.add_space(4.0);
        let total = p.total_time().max(1) as f64;
        let cols: [(f32, &str, Option<FnSort>); 6] = [
            (0.0, "Self", Some(FnSort::SelfTime)),
            (190.0, "Total", Some(FnSort::Total)),
            (330.0, "Self %", None),
            (400.0, "Total %", None),
            (470.0, "Frames", Some(FnSort::Frames)),
            (550.0, "Name", Some(FnSort::Name)),
        ];
        let row_h = 20.0;
        let (hrect, _) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::hover());
        for (k, (x, label, sort)) in cols.iter().enumerate() {
            let next = cols.get(k + 1).map_or(hrect.right(), |c| hrect.left() + c.0);
            let r = Rect::from_min_max(pos2(hrect.left() + x, hrect.top()), pos2(next, hrect.bottom()));
            let resp = ui.interact(r, ui.make_persistent_id(("fn-col", k)), if sort.is_some() { Sense::click() } else { Sense::hover() });
            let color = if resp.hovered() && sort.is_some() { ui.visuals().strong_text_color() } else { ui.visuals().text_color() };
            let text = ui.painter().text(pos2(r.left() + 4.0, r.center().y), Align2::LEFT_CENTER, *label, FontId::proportional(13.0), color);
            if *sort == Some(doc.fn_sort) {
                // The bundled font has no arrow glyphs: draw the sort triangle.
                let (x, y) = (text.right() + 9.0, r.center().y);
                let pts = if doc.fn_desc { [pos2(x - 4.0, y - 2.0), pos2(x + 4.0, y - 2.0), pos2(x, y + 3.0)] } else { [pos2(x - 4.0, y + 2.0), pos2(x + 4.0, y + 2.0), pos2(x, y - 3.0)] };
                ui.painter().add(egui::Shape::convex_polygon(pts.to_vec(), color, egui::Stroke::NONE));
            }
            if resp.clicked()
                && let Some(s) = sort
            {
                if doc.fn_sort == *s {
                    doc.fn_desc = !doc.fn_desc;
                } else {
                    doc.fn_sort = *s;
                    doc.fn_desc = *s != FnSort::Name;
                }
            }
        }
        ui.separator();
        let theme = &self.theme;
        let mut cmds = Vec::new();
        let mut selected = doc.fn_selected;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, row_h, doc.fn_rows.len(), |ui, range| {
            for r in range {
                let st = &stats[doc.fn_rows[r]];
                let name = p.str(st.name);
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
                let painter = ui.painter_at(rect);
                if selected == Some(st.name) {
                    painter.rect_filled(rect, 2.0, ui.visuals().selection.bg_fill);
                } else if resp.hovered() {
                    painter.rect_filled(rect, 2.0, ui.visuals().widgets.hovered.weak_bg_fill);
                }
                // A bar behind the self time shows its share.
                let share = st.self_time as f64 / total;
                let bar = Rect::from_min_size(rect.min + vec2(2.0, 3.0), vec2((180.0 * share.sqrt()) as f32, row_h - 6.0));
                painter.rect_filled(bar, 2.0, c32(theme.heat_hot).gamma_multiply(0.55));
                let tc = ui.visuals().text_color();
                let font = FontId::proportional(13.0);
                let cells = [
                    dur(st.self_time),
                    dur(st.total_time),
                    format!("{:.1}%", 100.0 * share),
                    format!("{:.1}%", 100.0 * st.total_time as f64 / total),
                    st.frames.to_string(),
                    name.to_string(),
                ];
                for (k, text) in cells.into_iter().enumerate() {
                    painter.text(pos2(rect.left() + cols[k].0 + 6.0, rect.center().y), Align2::LEFT_CENTER, text, font.clone(), tc);
                }
                if resp.clicked() {
                    selected = Some(st.name);
                }
                if resp.double_clicked() {
                    cmds.push(Cmd::Sandwich(name.to_string()));
                }
                resp.context_menu(|ui| {
                    if ui.button("Callers and callees").clicked() {
                        cmds.push(Cmd::Sandwich(name.to_string()));
                        ui.close();
                    }
                    if ui.button("Highlight in flame graph").clicked() {
                        cmds.push(Cmd::Search(name.to_string()));
                        ui.close();
                    }
                    if ui.button("Copy name").clicked() {
                        ui.ctx().copy_text(name.to_string());
                        ui.close();
                    }
                });
            }
        });
        doc.fn_selected = selected;
        self.cmds.extend(cmds);
    }

    fn start_screen(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.18).min(140.0));
            ui.label(RichText::new("Flamegrapher").size(34.0).strong());
            ui.label(RichText::new("Drop a .flamegraph, Chrome trace, collapsed stacks, speedscope or .cpuprofile file onto this window").weak());
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                let w = 520.0_f32.min(ui.available_width() - 120.0);
                ui.add_space(((ui.available_width() - w - 90.0) / 2.0).max(0.0));
                let r = ui.add(egui::TextEdit::singleline(&mut self.open_path).hint_text("…or paste a file path").desired_width(w));
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if (ui.button("Open").clicked() || enter) && !self.open_path.trim().is_empty() {
                    let p = self.open_path.trim().trim_matches('"').to_string();
                    self.cmds.push(Cmd::Open(PathBuf::from(p)));
                }
            });
            if let Some(e) = &self.error {
                ui.add_space(6.0);
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            ui.add_space(20.0);
            if !self.settings.recent.is_empty() {
                ui.label(RichText::new("Recent").strong());
                ui.add_space(4.0);
                for r in self.settings.recent.clone() {
                    let exists = Path::new(&r).exists();
                    let resp = ui.add_enabled(exists, egui::Link::new(&r));
                    if resp.clicked() {
                        self.cmds.push(Cmd::Open(PathBuf::from(&r)));
                    }
                }
                ui.add_space(20.0);
            }
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 230.0).max(0.0) / 2.0);
                if ui.button("Settings and themes").clicked() {
                    self.settings_win.open = true;
                }
                if ui.button("Keyboard shortcuts").clicked() {
                    self.help_open = true;
                }
            });
        });
    }

    fn drop_overlay(&self, ctx: &egui::Context) {
        if ctx.input(|i| i.raw.hovered_files.is_empty()) {
            return;
        }
        let screen = ctx.content_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("drop")));
        painter.rect_filled(screen, 0.0, Color32::from_black_alpha(160));
        painter.text(screen.center(), Align2::CENTER_CENTER, "Drop to open", FontId::proportional(28.0), Color32::WHITE);
    }

    fn help_window(&mut self, ctx: &egui::Context) {
        egui::Window::new("Keyboard shortcuts").open(&mut self.help_open).collapsible(false).resizable(false).show(ctx, |ui| {
            egui::Grid::new("keys").num_columns(2).spacing([24.0, 6.0]).striped(true).show(ui, |ui| {
                for (k, what) in [
                    ("Click", "zoom into a frame"),
                    ("Right-click", "frame menu: callers/callees, highlight, copy"),
                    ("Ctrl+wheel, + / −", "zoom horizontally"),
                    ("Drag", "pan"),
                    ("Arrow keys", "move the selection (parent, child, siblings)"),
                    ("Enter", "zoom into the selection"),
                    ("Esc / Backspace", "back"),
                    ("Home", "zoom out to the root"),
                    ("Ctrl+F", "search"),
                    ("Enter / F3, Shift+Enter / Shift+F3", "next / previous match"),
                    ("1 2 3 4", "flame graph, inverted, functions, callers/callees"),
                    ("I", "flip between flame and icicle"),
                    ("D", "diff files: merged / side by side"),
                    ("F5", "reload the file"),
                    ("Ctrl+W", "close the file (back to the start screen)"),
                    ("Ctrl+,", "settings and themes"),
                    ("F1", "this window"),
                ] {
                    ui.strong(k);
                    ui.label(what);
                    ui.end_row();
                }
            });
        });
    }
}

fn stats_line(doc: &mut Doc) -> String {
    let tab = doc.tab;
    let Some(g) = doc.primary() else {
        return layout::summary(&doc.main.p);
    };
    let p = &g.p;
    let n = g.view.focus;
    let mut s = if n == 0 {
        if tab == Tab::Flame { layout::summary(p) } else { format!("{}: {} · {} steps", p.name(0), dur(p.total_time()), p.total_steps()) }
    } else {
        let x = &p.nodes[n];
        let mut s = format!("{}: {} total · {} self · {} steps · {}", p.name(n), dur(x.time), dur(p.self_time(n)), x.steps, g.pct(x.time));
        if p.is_diff {
            s += &format!(" · {}", g.delta(n));
        }
        s
    };
    if let Some(m) = &g.matches {
        s += &format!(" · matches: {} ({}) in {} places", dur(m.total), g.pct(m.total), m.hits.len());
    }
    s
}

impl eframe::App for Viewer {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.apply_theme(&ctx);
        self.handle_drops(&ctx);
        self.keys(&ctx);

        egui::Panel::top("menu").show(ui, |ui| self.menu_bar(ui));
        if self.doc.is_some() {
            egui::Panel::top("header").show(ui, |ui| self.header(ui));
        }
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        let frame = egui::Frame::central_panel(ui.style()).fill(c32(self.theme.background));
        egui::CentralPanel::default_margins().frame(frame).show(ui, |ui| {
            if self.doc.is_some() {
                self.graph_area(ui);
            } else {
                self.start_screen(ui);
            }
        });

        self.settings_win.show(&ctx, &mut self.settings);
        self.help_window(&ctx);
        self.drop_overlay(&ctx);
        self.run_cmds(&ctx);
        self.autosave(&ctx);

        if let Some(start) = self.bench {
            self.frames_painted += 1;
            if self.frames_painted == 1 {
                println!("first frame after {:.1} ms", start.elapsed().as_secs_f64() * 1000.0);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.settings != self.saved {
            let _ = self.settings.save();
        }
    }
}
