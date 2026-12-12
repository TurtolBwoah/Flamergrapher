//! Viewer themes: window colours plus the flame graph palette. Built-in themes
//! ship with the app; custom ones live in the settings file. Exports always use
//! the classic palette, so files look the same for everyone.

use eframe::egui::{self, Color32, Stroke};
use serde::{Deserialize, Serialize};

use crate::color::{self, Rgb};

pub type C = [u8; 3];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub name: String,
    /// Base the window chrome on egui's dark (true) or light widgets.
    pub dark: bool,
    /// Behind the flame graph.
    pub background: C,
    /// Menus, header, status bar and windows.
    pub panel: C,
    pub text: C,
    /// Links, selection, focused inputs.
    pub accent: C,
    /// Labels drawn on frames.
    pub frame_text: C,
    /// Low and high colour of each family: hot, yellow, aqua, green, purple.
    pub families: [[C; 2]; 5],
    pub root: C,
    pub search: C,
    /// Outline of the selected frame.
    pub selected: C,
    /// Diff colours: unchanged, slower (grew) and faster (shrank).
    pub diff_same: C,
    pub diff_slower: C,
    pub diff_faster: C,
    /// "Self time" colour mode: frames with no self time, and the hottest frame.
    pub heat_cold: C,
    pub heat_hot: C,
    /// Brightness of faded frames (ancestors of the zoom, search misses), 0..1.
    pub fade: f32,
    pub corner_radius: f32,
}

fn classic_families() -> [[C; 2]; 5] {
    color::CLASSIC.map(|[a, b]| [rgb(a), rgb(b)])
}

fn rgb(c: Rgb) -> C {
    [c.0, c.1, c.2]
}

impl Default for Theme {
    fn default() -> Self {
        Theme {
            name: "Classic dark".into(),
            dark: true,
            background: [27, 27, 27],
            panel: [32, 32, 32],
            text: [210, 210, 210],
            accent: [90, 170, 255],
            frame_text: [0, 0, 0],
            families: classic_families(),
            root: [240, 72, 60],
            search: [230, 0, 230],
            selected: [255, 255, 255],
            diff_same: [255, 255, 255],
            diff_slower: [255, 55, 55],
            diff_faster: [55, 55, 255],
            heat_cold: [250, 230, 160],
            heat_hot: [200, 20, 20],
            fade: 0.45,
            corner_radius: 2.0,
        }
    }
}

/// The themes that ship with the app. The first is the default.
pub fn builtin() -> Vec<Theme> {
    let dark = Theme::default();
    let light = Theme {
        name: "Classic light".into(),
        dark: false,
        background: [250, 250, 250],
        panel: [240, 240, 240],
        text: [30, 30, 30],
        accent: [0, 100, 200],
        selected: [0, 0, 0],
        fade: 0.55,
        ..dark.clone()
    };
    let ocean = Theme {
        name: "Ocean".into(),
        background: [14, 22, 33],
        panel: [20, 30, 44],
        text: [200, 220, 235],
        accent: [80, 200, 230],
        families: [
            [[30, 110, 190], [90, 190, 250]],
            [[60, 160, 170], [120, 220, 220]],
            [[40, 150, 130], [100, 210, 180]],
            [[70, 170, 110], [130, 220, 160]],
            [[110, 110, 210], [170, 160, 250]],
        ],
        root: [240, 120, 80],
        search: [255, 210, 60],
        selected: [255, 255, 255],
        heat_cold: [170, 210, 240],
        heat_hot: [20, 70, 160],
        ..dark.clone()
    };
    let forest = Theme {
        name: "Forest".into(),
        background: [20, 26, 20],
        panel: [28, 36, 28],
        text: [215, 225, 205],
        accent: [150, 210, 110],
        families: [
            [[90, 150, 50], [170, 210, 90]],
            [[190, 170, 70], [230, 210, 120]],
            [[60, 150, 130], [110, 200, 170]],
            [[50, 130, 70], [110, 190, 120]],
            [[150, 120, 80], [200, 165, 120]],
        ],
        root: [200, 110, 60],
        search: [240, 80, 200],
        heat_cold: [220, 230, 170],
        heat_hot: [60, 120, 30],
        ..dark.clone()
    };
    let mono = Theme {
        name: "Monochrome".into(),
        dark: false,
        background: [255, 255, 255],
        panel: [245, 245, 245],
        text: [20, 20, 20],
        accent: [60, 60, 60],
        families: [
            [[150, 150, 150], [215, 215, 215]],
            [[170, 170, 170], [225, 225, 225]],
            [[140, 140, 140], [200, 200, 200]],
            [[160, 160, 160], [210, 210, 210]],
            [[130, 130, 130], [190, 190, 190]],
        ],
        root: [100, 100, 100],
        search: [255, 200, 0],
        selected: [0, 0, 0],
        heat_cold: [235, 235, 235],
        heat_hot: [60, 60, 60],
        fade: 0.6,
        ..dark.clone()
    };
    let solarized = Theme {
        name: "Solarized dark".into(),
        background: [0, 43, 54],
        panel: [7, 54, 66],
        text: [147, 161, 161],
        accent: [38, 139, 210],
        families: [
            [[203, 75, 22], [220, 160, 40]],
            [[181, 137, 0], [220, 190, 60]],
            [[42, 161, 152], [100, 200, 190]],
            [[133, 153, 0], [180, 200, 60]],
            [[108, 113, 196], [170, 150, 220]],
        ],
        root: [220, 50, 47],
        search: [211, 54, 130],
        selected: [253, 246, 227],
        diff_same: [238, 232, 213],
        heat_cold: [238, 232, 213],
        heat_hot: [220, 50, 47],
        ..dark.clone()
    };
    let contrast = Theme {
        name: "High contrast".into(),
        background: [0, 0, 0],
        panel: [0, 0, 0],
        text: [255, 255, 255],
        accent: [255, 255, 0],
        families: [
            [[255, 80, 0], [255, 170, 0]],
            [[255, 230, 0], [255, 255, 120]],
            [[0, 220, 255], [140, 240, 255]],
            [[0, 255, 100], [160, 255, 180]],
            [[220, 100, 255], [240, 180, 255]],
        ],
        root: [255, 0, 0],
        search: [0, 120, 255],
        selected: [255, 255, 255],
        fade: 0.3,
        corner_radius: 0.0,
        ..dark.clone()
    };
    vec![dark, light, ocean, forest, solarized, mono, contrast]
}

pub fn c32(c: C) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

impl Theme {
    pub fn palette(&self) -> color::Palette {
        self.families.map(|[a, b]| [Rgb(a[0], a[1], a[2]), Rgb(b[0], b[1], b[2])])
    }

    /// Colour of a diff frame from its signed change ratio (-1..1).
    pub fn diff(&self, ratio: f64) -> Color32 {
        let same = Rgb(self.diff_same[0], self.diff_same[1], self.diff_same[2]);
        let to = if ratio >= 0.0 { self.diff_slower } else { self.diff_faster };
        let to = Rgb(to[0], to[1], to[2]);
        let c = color::lerp(same, to, ratio.abs().sqrt());
        Color32::from_rgb(c.0, c.1, c.2)
    }

    /// Colour for the "self time" mode, `t` = 0 (cold) .. 1 (hottest).
    pub fn heat(&self, t: f64) -> Color32 {
        let (a, b) = (self.heat_cold, self.heat_hot);
        let c = color::lerp(Rgb(a[0], a[1], a[2]), Rgb(b[0], b[1], b[2]), t);
        Color32::from_rgb(c.0, c.1, c.2)
    }

    /// Window chrome for this theme.
    pub fn visuals(&self) -> egui::Visuals {
        let mut v = if self.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        let (panel, text, accent) = (c32(self.panel), c32(self.text), c32(self.accent));
        v.panel_fill = panel;
        v.window_fill = panel;
        v.faint_bg_color = shift(panel, 8);
        v.extreme_bg_color = shift(panel, -14);
        v.override_text_color = Some(text);
        v.hyperlink_color = accent;
        v.selection.bg_fill = accent.gamma_multiply(0.45);
        v.selection.stroke = Stroke::new(1.0, text);
        v.widgets.noninteractive.bg_fill = panel;
        v.widgets.noninteractive.weak_bg_fill = panel;
        v.widgets.noninteractive.bg_stroke.color = shift(panel, 30);
        for (w, d) in [(&mut v.widgets.inactive, 20), (&mut v.widgets.hovered, 36), (&mut v.widgets.active, 50), (&mut v.widgets.open, 28)] {
            w.bg_fill = shift(panel, d);
            w.weak_bg_fill = shift(panel, d);
        }
        v.widgets.hovered.bg_stroke.color = accent;
        v.widgets.active.bg_stroke.color = accent;
        v.window_stroke.color = shift(panel, 30);
        v
    }
}

/// Moves a colour `d` steps away from the panel's lightness: lighter on dark
/// panels, darker on light ones, so widgets always stand out.
fn shift(c: Color32, d: i32) -> Color32 {
    let light = u32::from(c.r()) + u32::from(c.g()) + u32::from(c.b()) > 384;
    let d = if light { -d } else { d };
    let f = |x: u8| (i32::from(x) + d).clamp(0, 255) as u8;
    Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtins_have_unique_names_and_round_trip() {
        let all = builtin();
        let mut names: Vec<_> = all.iter().map(|t| t.name.clone()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), all.len());
        for t in &all {
            let json = serde_json::to_string(t).unwrap();
            assert_eq!(&serde_json::from_str::<Theme>(&json).unwrap(), t);
        }
        // Missing fields fall back to the defaults.
        let t: Theme = serde_json::from_str(r#"{"name":"Mine","root":[1,2,3]}"#).unwrap();
        assert_eq!(t.root, [1, 2, 3]);
        assert_eq!(t.families, classic_families());
    }

    #[test]
    fn diff_colours_reach_the_ends() {
        let t = Theme::default();
        assert_eq!(t.diff(0.0), c32(t.diff_same));
        assert_eq!(t.diff(1.0), c32(t.diff_slower));
        assert_eq!(t.diff(-1.0), c32(t.diff_faster));
    }
}
