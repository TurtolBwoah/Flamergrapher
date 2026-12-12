//! Frame colours, shared by the viewer and every export so they always match.
//! The category picks the hue family and a hash of the name picks the shade,
//! so a frame keeps its colour between runs.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn css(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }
}

pub const ROOT: Rgb = Rgb(240, 72, 60);
pub const SEARCH: Rgb = Rgb(230, 0, 230);

fn fnv(name: &str) -> u32 {
    let mut h: u32 = 2_166_136_261;
    for b in name.bytes() {
        h = (h ^ u32::from(b)).wrapping_mul(16_777_619);
    }
    h
}

/// The five colour families a category can pick, in palette order.
pub const FAMILIES: [&str; 5] = ["Hot", "Yellow", "Aqua", "Green", "Purple"];

/// Low and high end of each family; a name's hash picks a point between them
/// per channel. This is the classic palette the exports and `viewer.js` use.
pub type Palette = [[Rgb; 2]; 5];

pub const CLASSIC: Palette = [
    [Rgb(205, 0, 0), Rgb(255, 230, 55)],
    [Rgb(195, 195, 50), Rgb(235, 235, 110)],
    [Rgb(50, 165, 165), Rgb(110, 220, 220)],
    [Rgb(50, 180, 50), Rgb(110, 235, 110)],
    [Rgb(170, 100, 190), Rgb(220, 150, 245)],
];

/// Which family (index into a [`Palette`]) a category belongs to.
pub fn family(category: &str) -> usize {
    match category.to_ascii_lowercase().as_str() {
        "header" | "include" | "codegen" | "parse" => 1,
        "io" | "wait" | "idle" | "sleep" | "network" => 2,
        "gc" | "memory" | "alloc" => 3,
        "kernel" | "system" | "native" => 4,
        _ => 0,
    }
}

/// The colour of a normal frame, in the classic palette.
pub fn frame(name: &str, category: &str) -> Rgb {
    frame_in(&CLASSIC, name, category)
}

/// The colour of a normal frame in any palette.
pub fn frame_in(palette: &Palette, name: &str, category: &str) -> Rgb {
    let h = fnv(name);
    let [lo, hi] = palette[family(category)];
    let mix = |l: u8, h: u8, t: u32| (i32::from(l) + (i32::from(h) - i32::from(l)) * t as i32 / 255) as u8;
    Rgb(mix(lo.0, hi.0, h & 0xff), mix(lo.1, hi.1, (h >> 8) & 0xff), mix(lo.2, hi.2, (h >> 16) & 0xff))
}

/// Linear blend from `a` (t = 0) to `b` (t = 1).
pub fn lerp(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (f64::from(x) + (f64::from(y) - f64::from(x)) * t).round() as u8;
    Rgb(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

/// The colour of a diff frame: red = slower, blue = faster, pale = unchanged.
pub fn diff(before: u64, after: u64) -> Rgb {
    let big = before.max(after);
    if big == 0 {
        return Rgb(220, 220, 220);
    }
    let r = (after as f64 - before as f64) / big as f64; // -1..1
    let k = (r.abs().sqrt() * 200.0) as u8;
    if r >= 0.0 { Rgb(255, 255 - k, 255 - k) } else { Rgb(255 - k, 255 - k, 255) }
}

/// Signed diff ratio for themed colouring: -1 (gone) .. 0 (same) .. 1 (new).
pub fn diff_ratio(before: u64, after: u64) -> f64 {
    let big = before.max(after);
    if big == 0 { 0.0 } else { (after as f64 - before as f64) / big as f64 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_and_family_based() {
        assert_eq!(frame("main", ""), frame("main", ""));
        let y = frame("stdio.h", "header");
        assert!(y.0 >= 195 && y.1 >= 195);
        assert_eq!(diff(10, 10), Rgb(255, 255, 255));
        assert!(diff(0, 10).1 < 100);
        assert!(diff(10, 0).2 == 255 && diff(10, 0).0 < 100);
    }

    #[test]
    fn classic_palette_matches_the_old_formula() {
        for name in ["main", "parse", "stdio.h", "x"] {
            let h = fnv(name);
            let (a, b, c) = (h & 0xff, (h >> 8) & 0xff, (h >> 16) & 0xff);
            let hot = Rgb((205 + a * 50 / 255) as u8, (b * 230 / 255) as u8, (c * 55 / 255) as u8);
            assert_eq!(frame(name, ""), hot);
            let aqua = Rgb((50 + a * 60 / 255) as u8, (165 + b * 55 / 255) as u8, (165 + c * 55 / 255) as u8);
            assert_eq!(frame(name, "io"), aqua);
        }
    }
}
