//! Horizontal positions shared by the viewer and the exports.

use flamegraph_format::Profile;

/// Start offset of every node, in the root's time units. Children sit side by
/// side from their parent's left edge. With `before`, uses the before column.
pub fn offsets(p: &Profile, before: bool) -> Vec<u64> {
    let w = |i: usize| if before { p.nodes[i].before_time } else { p.nodes[i].time };
    let mut x = vec![0u64; p.nodes.len()];
    let mut next = vec![0u64; p.nodes.len()];
    for i in 1..p.nodes.len() {
        let par = p.nodes[i].parent as usize;
        x[i] = next[par].max(x[par]);
        next[par] = x[i] + w(i);
        next[i] = x[i];
    }
    x
}

/// Like [`offsets`], but siblings are laid out alphabetically (as in classic
/// flamegraph.pl) instead of widest first.
pub fn offsets_by_name(p: &Profile, before: bool) -> Vec<u64> {
    let w = |i: usize| if before { p.nodes[i].before_time } else { p.nodes[i].time };
    let mut x = vec![0u64; p.nodes.len()];
    for i in 0..p.nodes.len() {
        let mut kids: Vec<usize> = p.children(i).collect();
        if kids.is_empty() {
            continue;
        }
        kids.sort_by(|&a, &b| p.name(a).cmp(p.name(b)));
        let mut at = x[i];
        for k in kids {
            x[k] = at;
            at += w(k);
        }
    }
    x
}

/// Nodes at least `min_px` wide when the root spans `width_px`, in pre-order.
/// Subtrees under the threshold are skipped whole.
pub fn visible(p: &Profile, width_px: f64, min_px: f64) -> Vec<usize> {
    let total = p.total_time().max(1) as f64;
    let mut out = Vec::new();
    let mut i = 0;
    while i < p.nodes.len() {
        if p.nodes[i].time as f64 * width_px / total < min_px {
            i = p.nodes[i].end as usize;
        } else {
            out.push(i);
            i += 1;
        }
    }
    out
}

/// One label fitted to `px` pixels at `char_px` per character ("" if under 3 chars fit).
pub fn fit_label(name: &str, px: f64, char_px: f64) -> String {
    let n = ((px - 6.0) / char_px).floor();
    if n < 3.0 {
        return String::new();
    }
    let n = n as usize;
    if name.chars().count() <= n { name.to_string() } else { name.chars().take(n - 2).collect::<String>() + ".." }
}

/// The header line under the title: "3m29s work · 57.27 s wall · 146 steps".
pub fn summary(p: &Profile) -> String {
    use flamegraph_format::format_duration as d;
    let mut s = format!("{} work", d(p.total_time()));
    if let Some(w) = p.wall_ns {
        s += &format!(" · {} wall", d(w));
    }
    s += &format!(" · {} steps", p.total_steps());
    if p.is_diff {
        let r = &p.nodes[0];
        s += &format!(" · before {} / {} steps", d(r.before_time), r.before_steps);
    }
    s
}
