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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Family {
    Hot,
    Yellow,
    Aqua,
    Green,
    Purple,
}

fn family(category: &str) -> Family {
    match category.to_ascii_lowercase().as_str() {
        "header" | "include" | "codegen" | "parse" => Family::Yellow,
        "io" | "wait" | "idle" | "sleep" | "network" => Family::Aqua,
        "gc" | "memory" | "alloc" => Family::Green,
        "kernel" | "system" | "native" => Family::Purple,
        _ => Family::Hot,
    }
}

/// The colour of a normal frame.
pub fn frame(name: &str, category: &str) -> Rgb {
    let h = fnv(name);
    let (a, b, c) = (h & 0xff, (h >> 8) & 0xff, (h >> 16) & 0xff);
    match family(category) {
        Family::Hot => Rgb((205 + a * 50 / 255) as u8, (b * 230 / 255) as u8, (c * 55 / 255) as u8),
        Family::Yellow => Rgb((195 + a * 40 / 255) as u8, (195 + b * 40 / 255) as u8, (50 + c * 60 / 255) as u8),
        Family::Aqua => Rgb((50 + a * 60 / 255) as u8, (165 + b * 55 / 255) as u8, (165 + c * 55 / 255) as u8),
        Family::Green => Rgb((50 + a * 60 / 255) as u8, (180 + b * 55 / 255) as u8, (50 + c * 60 / 255) as u8),
        Family::Purple => Rgb((170 + a * 50 / 255) as u8, (100 + b * 50 / 255) as u8, (190 + c * 55 / 255) as u8),
    }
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
}
