//! Viewer settings, saved as JSON in the user's config folder, and the
//! Settings window that edits them.

use std::path::{Path, PathBuf};

use eframe::egui::{self, vec2, RichText, Ui};
use serde::{Deserialize, Serialize};

use crate::color::FAMILIES;
use crate::theme::{self, c32, Theme};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColorMode {
    /// Category picks the family, the name picks the shade.
    Name,
    /// Hotter colour for more self time.
    SelfTime,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Order {
    /// Widest sibling first (the stored order).
    Widest,
    /// Alphabetical, like flamegraph.pl.
    Name,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Name of the active theme (built-in or custom).
    pub theme: String,
    pub custom_themes: Vec<Theme>,
    pub show_on_startup: bool,
    /// Root at the top (icicle) instead of the bottom (flame).
    pub icicle: bool,
    pub order: Order,
    pub color_mode: ColorMode,
    pub row_height: f32,
    pub font_size: f32,
    pub ui_scale: f32,
    pub highlight_same_name: bool,
    pub tooltips: bool,
    pub search_case_sensitive: bool,
    /// Most recent first.
    pub recent: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: Theme::default().name,
            custom_themes: Vec::new(),
            show_on_startup: true,
            icicle: false,
            order: Order::Widest,
            color_mode: ColorMode::Name,
            row_height: 18.0,
            font_size: 12.0,
            ui_scale: 1.0,
            highlight_same_name: true,
            tooltips: true,
            search_case_sensitive: false,
            recent: Vec::new(),
        }
    }
}

const MAX_RECENT: usize = 10;

/// Where settings.json lives: %APPDATA%\Flamegrapher, ~/Library/Application
/// Support/Flamegrapher, or $XDG_CONFIG_HOME/flamegrapher (~/.config).
pub fn config_dir() -> Option<PathBuf> {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(windows) {
        env("APPDATA").map(|d| d.join("Flamegrapher"))
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Application Support/Flamegrapher"))
    } else {
        env("XDG_CONFIG_HOME").or_else(|| env("HOME").map(|h| h.join(".config"))).map(|d| d.join("flamegrapher"))
    }
}

fn settings_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("settings.json"))
}

impl Settings {
    /// Loads settings; a missing or unreadable file gives the defaults.
    pub fn load() -> Self {
        settings_path().map(|p| Self::load_from(&p)).unwrap_or_default()
    }

    fn load_from(path: &Path) -> Self {
        std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = settings_path().ok_or("no config folder")?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| e.to_string())
    }

    /// Every theme the user can pick: built-ins first, then custom ones.
    pub fn themes(&self) -> Vec<Theme> {
        let mut all = theme::builtin();
        all.extend(self.custom_themes.iter().cloned());
        all
    }

    /// The active theme, or the default if its name no longer exists.
    pub fn active_theme(&self) -> Theme {
        self.custom_themes
            .iter()
            .find(|t| t.name == self.theme)
            .cloned()
            .or_else(|| theme::builtin().into_iter().find(|t| t.name == self.theme))
            .unwrap_or_default()
    }

    pub fn add_recent(&mut self, path: &Path) {
        let p = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let s = p.to_string_lossy().trim_start_matches(r"\\?\").to_string();
        self.recent.retain(|r| *r != s);
        self.recent.insert(0, s);
        self.recent.truncate(MAX_RECENT);
    }

    fn is_builtin(name: &str) -> bool {
        theme::builtin().iter().any(|t| t.name == name)
    }

    /// A theme name not used yet, based on `base`.
    fn fresh_name(&self, base: &str) -> String {
        let base = base.trim_end_matches(" (custom)").to_string() + " (custom)";
        let taken = |n: &str| self.themes().iter().any(|t| t.name == n);
        if !taken(&base) {
            return base;
        }
        (2..).map(|i| format!("{base} {i}")).find(|n| !taken(n)).unwrap()
    }

    /// Renames custom theme `from`, keeping names unique and non-empty.
    fn rename_custom(&mut self, from: &str, to: &str) -> Result<(), String> {
        let to = to.trim();
        if to.is_empty() {
            return Err("A theme needs a name".into());
        }
        if self.themes().iter().any(|t| t.name == to) {
            return Err(format!("There is already a theme called \"{to}\""));
        }
        let t = self.custom_themes.iter_mut().find(|t| t.name == from).ok_or("Built-in themes cannot be renamed")?;
        t.name = to.to_string();
        if self.theme == from {
            self.theme = to.to_string();
        }
        Ok(())
    }

    /// Adds `t` as a custom theme (renamed if its name is taken) and selects it.
    fn add_custom(&mut self, mut t: Theme) {
        if t.name.trim().is_empty() || self.themes().iter().any(|x| x.name == t.name) {
            t.name = self.fresh_name(if t.name.trim().is_empty() { "Theme" } else { &t.name });
        }
        self.theme = t.name.clone();
        self.custom_themes.push(t);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Appearance,
    Graph,
    General,
}

/// State of the Settings window that is not saved.
#[derive(Default)]
pub struct Window {
    pub open: bool,
    tab: Tab,
    import_text: String,
    message: Option<String>,
    /// Name being typed for the active custom theme, and which theme it is for.
    rename: String,
    rename_for: String,
}

impl Window {
    pub fn show(&mut self, ctx: &egui::Context, s: &mut Settings) {
        let mut open = self.open;
        egui::Window::new("Settings")
            .open(&mut open)
            .default_size([560.0, 600.0])
            .collapsible(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.tab, Tab::Appearance, "Appearance");
                    ui.selectable_value(&mut self.tab, Tab::Graph, "Graph");
                    ui.selectable_value(&mut self.tab, Tab::General, "General");
                });
                ui.separator();
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match self.tab {
                    Tab::Appearance => self.appearance(ui, s),
                    Tab::Graph => graph_tab(ui, s),
                    Tab::General => general_tab(ui, s),
                });
            });
        self.open = open;
    }

    fn appearance(&mut self, ui: &mut Ui, s: &mut Settings) {
        ui.strong("Theme");
        let themes = s.themes();
        for t in &themes {
            ui.horizontal(|ui| {
                swatch(ui, t);
                let builtin = Settings::is_builtin(&t.name);
                let label = if builtin { RichText::new(&t.name) } else { RichText::new(&t.name).italics() };
                if ui.selectable_label(s.theme == t.name, label).clicked() {
                    s.theme = t.name.clone();
                }
            });
        }
        ui.add_space(6.0);
        let active = s.active_theme();
        let builtin = Settings::is_builtin(&active.name);
        ui.horizontal(|ui| {
            if ui.button("Duplicate").on_hover_text("Make an editable copy of this theme").clicked() {
                let mut t = active.clone();
                t.name = s.fresh_name(&active.name);
                s.add_custom(t);
            }
            if !builtin && ui.button("Delete").clicked() {
                s.custom_themes.retain(|t| t.name != active.name);
                s.theme = Theme::default().name;
            }
            if ui.button("Copy as JSON").on_hover_text("Share this theme: paste it into Import on another machine").clicked() {
                ui.ctx().copy_text(serde_json::to_string_pretty(&active).unwrap_or_default());
                self.message = Some(format!("Copied \"{}\" to the clipboard", active.name));
            }
        });
        ui.add_space(6.0);

        if builtin {
            ui.label(RichText::new("Built-in themes are read-only. Press Duplicate to make one you can edit.").weak());
        } else {
            if self.rename_for != active.name {
                self.rename_for = active.name.clone();
                self.rename = active.name.clone();
            }
            ui.horizontal(|ui| {
                ui.label("Name");
                let r = ui.text_edit_singleline(&mut self.rename);
                if r.lost_focus() && self.rename.trim() != active.name {
                    match s.rename_custom(&active.name, &self.rename) {
                        Ok(()) => self.rename_for = s.theme.clone(),
                        Err(e) => {
                            self.message = Some(e);
                            self.rename = active.name.clone();
                        }
                    }
                }
            });
            if let Some(t) = s.custom_themes.iter_mut().find(|t| t.name == active.name) {
                theme_editor(ui, t);
            }
        }

        ui.add_space(10.0);
        ui.collapsing("Import a theme", |ui| {
            ui.label("Paste theme JSON (from Copy as JSON):");
            ui.add(egui::TextEdit::multiline(&mut self.import_text).desired_rows(4).desired_width(f32::INFINITY).code_editor());
            if ui.button("Import").clicked() {
                match serde_json::from_str::<Theme>(&self.import_text) {
                    Ok(t) => {
                        s.add_custom(t);
                        self.import_text.clear();
                        self.message = Some(format!("Imported \"{}\"", s.theme));
                    }
                    Err(e) => self.message = Some(format!("Not a theme: {e}")),
                }
            }
        });
        if let Some(m) = &self.message {
            ui.add_space(4.0);
            ui.label(RichText::new(m).italics());
        }
    }
}

/// A small strip of the theme's colours.
fn swatch(ui: &mut Ui, t: &Theme) {
    let (rect, _) = ui.allocate_exact_size(vec2(96.0, 16.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 2.0, c32(t.background));
    let cols = [t.root, t.families[0][0], t.families[0][1], t.families[1][1], t.families[2][1], t.families[3][1], t.families[4][1]];
    let w = (rect.width() - 4.0) / cols.len() as f32;
    for (k, c) in cols.iter().enumerate() {
        let r = egui::Rect::from_min_size(rect.min + vec2(2.0 + k as f32 * w, 3.0), vec2(w - 1.0, rect.height() - 6.0));
        p.rect_filled(r, 1.0, c32(*c));
    }
}

fn theme_editor(ui: &mut Ui, t: &mut Theme) {
    ui.checkbox(&mut t.dark, "Dark widgets");
    let color = |ui: &mut Ui, label: &str, c: &mut theme::C| {
        ui.label(label);
        ui.color_edit_button_srgb(c);
    };
    ui.add_space(4.0);
    ui.strong("Window");
    egui::Grid::new("theme-window").num_columns(4).spacing([12.0, 6.0]).show(ui, |ui| {
        color(ui, "Background", &mut t.background);
        color(ui, "Panels", &mut t.panel);
        ui.end_row();
        color(ui, "Text", &mut t.text);
        color(ui, "Accent", &mut t.accent);
        ui.end_row();
    });
    ui.add_space(4.0);
    ui.strong("Frames");
    egui::Grid::new("theme-frames").num_columns(4).spacing([12.0, 6.0]).show(ui, |ui| {
        color(ui, "Label text", &mut t.frame_text);
        color(ui, "Root", &mut t.root);
        ui.end_row();
        color(ui, "Search match", &mut t.search);
        color(ui, "Selection", &mut t.selected);
        ui.end_row();
    });
    ui.horizontal(|ui| {
        ui.label("Fade");
        ui.add(egui::Slider::new(&mut t.fade, 0.1..=1.0));
        ui.label("Corners");
        ui.add(egui::Slider::new(&mut t.corner_radius, 0.0..=6.0));
    });
    ui.add_space(4.0);
    ui.strong("Palette").on_hover_text("Each category family blends from its low to its high colour; the frame name picks the point.");
    egui::Grid::new("theme-palette").num_columns(3).spacing([12.0, 6.0]).show(ui, |ui| {
        for (k, fam) in FAMILIES.iter().enumerate() {
            ui.label(*fam);
            ui.color_edit_button_srgb(&mut t.families[k][0]);
            ui.color_edit_button_srgb(&mut t.families[k][1]);
            ui.end_row();
        }
    });
    ui.add_space(4.0);
    ui.strong("Diff and self-time colours");
    egui::Grid::new("theme-diff").num_columns(6).spacing([12.0, 6.0]).show(ui, |ui| {
        color(ui, "Unchanged", &mut t.diff_same);
        color(ui, "Slower", &mut t.diff_slower);
        color(ui, "Faster", &mut t.diff_faster);
        ui.end_row();
        color(ui, "Cold", &mut t.heat_cold);
        color(ui, "Hot", &mut t.heat_hot);
        ui.end_row();
    });
    if ui.button("Reset palette to classic").clicked() {
        t.families = Theme::default().families;
    }
}

fn graph_tab(ui: &mut Ui, s: &mut Settings) {
    egui::Grid::new("graph-settings").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
        ui.label("Orientation");
        ui.horizontal(|ui| {
            ui.radio_value(&mut s.icicle, false, "Flame (root at bottom)");
            ui.radio_value(&mut s.icicle, true, "Icicle (root at top)");
        });
        ui.end_row();
        ui.label("Sibling order");
        ui.horizontal(|ui| {
            ui.radio_value(&mut s.order, Order::Widest, "Widest first");
            ui.radio_value(&mut s.order, Order::Name, "Alphabetical");
        });
        ui.end_row();
        ui.label("Colour by");
        ui.horizontal(|ui| {
            ui.radio_value(&mut s.color_mode, ColorMode::Name, "Name and category");
            ui.radio_value(&mut s.color_mode, ColorMode::SelfTime, "Self time");
        });
        ui.end_row();
        ui.label("Row height");
        ui.add(egui::Slider::new(&mut s.row_height, 12.0..=36.0).suffix(" px"));
        ui.end_row();
        ui.label("Label size");
        ui.add(egui::Slider::new(&mut s.font_size, 8.0..=22.0).suffix(" px"));
        ui.end_row();
    });
    ui.add_space(6.0);
    ui.checkbox(&mut s.highlight_same_name, "Outline every frame with the hovered frame's name");
    ui.checkbox(&mut s.tooltips, "Show tooltips");
    ui.checkbox(&mut s.search_case_sensitive, "Case-sensitive search");
}

fn general_tab(ui: &mut Ui, s: &mut Settings) {
    ui.checkbox(&mut s.show_on_startup, "Show this window when Flamegrapher starts");
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label("Interface scale");
        ui.add(egui::Slider::new(&mut s.ui_scale, 0.6..=2.0).step_by(0.05).fixed_decimals(2));
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(format!("{} recent files", s.recent.len()));
        if ui.add_enabled(!s.recent.is_empty(), egui::Button::new("Clear")).clicked() {
            s.recent.clear();
        }
    });
    ui.add_space(6.0);
    if let Some(p) = settings_path() {
        ui.label(RichText::new(format!("Saved in {}", p.display())).weak());
    }
    ui.add_space(6.0);
    if ui.button("Reset all settings").on_hover_text("Custom themes and recent files are kept").clicked() {
        let keep = (std::mem::take(&mut s.custom_themes), std::mem::take(&mut s.recent));
        *s = Settings { custom_themes: keep.0, recent: keep.1, ..Settings::default() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_files_and_unknown_themes_fall_back() {
        let s: Settings = serde_json::from_str(r#"{"icicle":true,"theme":"Gone"}"#).unwrap();
        assert!(s.icicle);
        assert!(s.show_on_startup);
        assert_eq!(s.active_theme(), Theme::default());
        let s = Settings { theme: "Ocean".into(), ..Settings::default() };
        assert_eq!(s.active_theme().name, "Ocean");
    }

    #[test]
    fn custom_theme_names_stay_unique() {
        let mut s = Settings::default();
        s.add_custom(Theme::default());
        s.add_custom(Theme::default());
        assert_eq!(s.custom_themes[0].name, "Classic dark (custom)");
        assert_eq!(s.custom_themes[1].name, "Classic dark (custom) 2");
        assert_eq!(s.theme, "Classic dark (custom) 2");
        assert_eq!(s.active_theme().name, s.theme);
    }

    #[test]
    fn renames_reject_clashes() {
        let mut s = Settings::default();
        s.add_custom(Theme::default());
        let name = s.theme.clone();
        assert!(s.rename_custom(&name, "Ocean").is_err());
        assert!(s.rename_custom(&name, "  ").is_err());
        assert!(s.rename_custom("Ocean", "Mine").is_err());
        s.rename_custom(&name, " Mine ").unwrap();
        assert_eq!(s.theme, "Mine");
        assert_eq!(s.active_theme().name, "Mine");
    }

    #[test]
    fn recent_files_dedupe_and_cap() {
        let mut s = Settings::default();
        for i in 0..15 {
            s.add_recent(Path::new(&format!("no-such-{i}.flamegraph")));
        }
        s.add_recent(Path::new("no-such-3.flamegraph"));
        assert_eq!(s.recent.len(), MAX_RECENT);
        assert!(s.recent[0].ends_with("no-such-3.flamegraph"));
        assert_eq!(s.recent.iter().filter(|r| r.ends_with("no-such-3.flamegraph")).count(), 1);
    }
}
