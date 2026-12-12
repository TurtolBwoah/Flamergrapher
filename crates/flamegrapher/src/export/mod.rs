//! Exports: .flamegraph -> svg / html / png / json.

pub mod html;
pub mod png;
pub mod svg;

use flamegraph_format::Profile;

pub struct Options {
    pub width: u32,
    /// Frames narrower than this many pixels (at `width`) are left out of svg/png.
    pub min_width: f64,
}

/// The compact data blob the HTML viewer reads: strings, categories and a
/// flat node array `[name, detail, category, time, steps, children, (before_time, before_steps)]`.
pub fn data_blob(p: &Profile) -> String {
    let mut n = Vec::with_capacity(p.nodes.len() * if p.is_diff { 8 } else { 6 });
    for (i, x) in p.nodes.iter().enumerate() {
        n.extend([u64::from(x.name), u64::from(x.detail), u64::from(x.category), x.time, x.steps, p.children(i).count() as u64]);
        if p.is_diff {
            n.extend([x.before_time, x.before_steps]);
        }
    }
    let cats: Vec<&str> = p.categories.iter().map(|&c| p.str(c)).collect();
    let v = serde_json::json!({ "t": p.title, "w": p.wall_ns, "d": p.is_diff, "s": p.strings, "c": cats, "n": n });
    // Safe inside <script>: no "</" can close the tag early.
    v.to_string().replace("</", "<\\/")
}

pub fn xml_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            c if (c as u32) < 0x20 && c != '\t' && c != '\n' => o.push('?'),
            c => o.push(c),
        }
    }
    o
}
