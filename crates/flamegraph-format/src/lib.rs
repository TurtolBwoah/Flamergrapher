//! The `.flamegraph` file format: a merged call tree stored as interned
//! strings plus varint-encoded nodes in pre-order, optionally zstd-compressed.
//! See `docs/format.md` for the byte-level specification.

mod builder;
mod codec;
mod diff;
mod varint;

pub use builder::Builder;
pub use codec::{decode, encode, encode_with, Compression, Error};
pub use diff::diff;

/// One frame of the merged tree. Nodes are stored in pre-order, so a node's
/// subtree is the index range `index..end`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Node {
    /// String index of the frame name.
    pub name: u32,
    /// String index of the detail line (0 = none).
    pub detail: u32,
    /// Category index (0 = default; others index `Profile::categories`).
    pub category: u32,
    /// Total (inclusive) time in nanoseconds.
    pub time: u64,
    /// Number of steps (calls, samples, build steps) inside this frame.
    pub steps: u64,
    /// Diff files only: the "before" time and steps.
    pub before_time: u64,
    pub before_steps: u64,
    /// Depth below the root (root = 0).
    pub depth: u32,
    /// Index of the parent node (root points at itself).
    pub parent: u32,
    /// One past the last node of this subtree.
    pub end: u32,
}

/// A whole `.flamegraph` document.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    pub title: String,
    /// Wall-clock time of the run in nanoseconds, when known.
    pub wall_ns: Option<u64>,
    /// Interned strings. Index 0 is always the empty string.
    pub strings: Vec<String>,
    /// Category names, as string indices. Category 0 is the implicit default
    /// and is not listed here; category `c` is `categories[c - 1]`.
    pub categories: Vec<u32>,
    /// Pre-order nodes; `nodes[0]` is the root.
    pub nodes: Vec<Node>,
    /// True when nodes carry before/after columns (made by `diff`).
    pub is_diff: bool,
}

impl Profile {
    pub fn str(&self, i: u32) -> &str {
        self.strings.get(i as usize).map(String::as_str).unwrap_or("")
    }
    pub fn name(&self, n: usize) -> &str {
        self.str(self.nodes[n].name)
    }
    pub fn detail(&self, n: usize) -> Option<&str> {
        let d = self.nodes[n].detail;
        (d != 0).then(|| self.str(d))
    }
    pub fn category_name(&self, c: u32) -> &str {
        if c == 0 { "" } else { self.categories.get(c as usize - 1).map(|&s| self.str(s)).unwrap_or("") }
    }
    pub fn root(&self) -> Option<&Node> {
        self.nodes.first()
    }
    /// Total work time (root time) in nanoseconds.
    pub fn total_time(&self) -> u64 {
        self.root().map_or(0, |r| r.time)
    }
    pub fn total_steps(&self) -> u64 {
        self.root().map_or(0, |r| r.steps)
    }
    /// Direct children of node `n`, in stored order (widest first).
    pub fn children(&self, n: usize) -> Children<'_> {
        Children { nodes: &self.nodes, next: n + 1, end: self.nodes[n].end as usize }
    }
    /// Time spent in `n` itself, not in its children.
    pub fn self_time(&self, n: usize) -> u64 {
        let kids: u64 = self.children(n).map(|c| self.nodes[c].time).sum();
        self.nodes[n].time.saturating_sub(kids)
    }
    /// Names from the root to `n`, root first.
    pub fn path(&self, mut n: usize) -> Vec<usize> {
        let mut out = vec![n];
        while n != 0 {
            n = self.nodes[n].parent as usize;
            out.push(n);
        }
        out.reverse();
        out
    }
    pub fn max_depth(&self) -> u32 {
        self.nodes.iter().map(|n| n.depth).max().unwrap_or(0)
    }
}

pub struct Children<'a> {
    nodes: &'a [Node],
    next: usize,
    end: usize,
}

impl Iterator for Children<'_> {
    type Item = usize;
    fn next(&mut self) -> Option<usize> {
        if self.next >= self.end {
            return None;
        }
        let i = self.next;
        self.next = self.nodes[i].end as usize;
        Some(i)
    }
}

/// Human-readable duration: `983 ms`, `30.00 s`, `3m29s`, `1h02m`.
pub fn format_duration(ns: u64) -> String {
    let us = ns / 1_000;
    if ns < 1_000 {
        format!("{ns} ns")
    } else if us < 1_000 {
        format!("{:.1} µs", ns as f64 / 1e3)
    } else if us < 10_000 {
        format!("{:.1} ms", ns as f64 / 1e6)
    } else if us < 1_000_000 {
        format!("{} ms", us / 1_000)
    } else if us < 60_000_000 {
        format!("{:.2} s", ns as f64 / 1e9)
    } else if us < 3_600_000_000 {
        format!("{}m{:02}s", us / 60_000_000, (us / 1_000_000) % 60)
    } else {
        format!("{}h{:02}m", us / 3_600_000_000, (us / 60_000_000) % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Profile {
        let mut b = Builder::new("Sample");
        let header = b.category("header");
        b.add_stack(&["main", "load", "parse"], 30, 1);
        b.add_stack(&["main", "load"], 10, 1);
        b.add_stack(&["main", "render"], 50, 2);
        let n = b.node_for(&["main", "load", "parse", "a.h"]);
        b.set_detail(n, "/usr/include/a.h");
        b.set_category(n, header);
        b.add_time(n, 5, 1, false);
        let mut p = b.finish();
        p.wall_ns = Some(70);
        p
    }

    #[test]
    fn builder_sums_and_sorts() {
        let p = sample();
        assert_eq!(p.total_time(), 90);
        assert_eq!(p.total_steps(), 4);
        let main = p.children(0).next().unwrap();
        assert_eq!(p.name(main), "main");
        let kids: Vec<_> = p.children(main).map(|c| p.name(c).to_string()).collect();
        assert_eq!(kids, ["render", "load"]);
        let load = p.children(main).nth(1).unwrap();
        assert_eq!(p.self_time(load), 10);
        assert_eq!(p.nodes[load].steps, 2);
    }

    #[test]
    fn round_trip_both_compressions() {
        let p = sample();
        for c in [Compression::None, Compression::Zstd] {
            let bytes = encode_with(&p, c);
            assert_eq!(decode(&bytes).unwrap(), p);
        }
    }

    #[test]
    fn rejects_garbage() {
        assert!(decode(b"nope").is_err());
        assert!(decode(b"FLMG\x01\x00\xff").is_err());
        let mut bytes = encode_with(&sample(), Compression::None);
        bytes.truncate(bytes.len() - 3);
        assert!(decode(&bytes).is_err());
    }

    #[test]
    fn diff_merges_by_path() {
        let before = sample();
        let mut b = Builder::new("After");
        b.add_stack(&["main", "render"], 20, 2);
        b.add_stack(&["main", "new"], 5, 1);
        let after = b.finish();
        let d = diff(&before, &after);
        assert!(d.is_diff);
        assert_eq!(d.total_time(), 25);
        assert_eq!(d.nodes[0].before_time, 90);
        let main = d.children(0).next().unwrap();
        let names: Vec<_> = d.children(main).map(|c| (d.name(c).to_string(), d.nodes[c].time, d.nodes[c].before_time)).collect();
        assert!(names.contains(&("render".into(), 20, 50)));
        assert!(names.contains(&("new".into(), 5, 0)));
        assert!(names.contains(&("load".into(), 0, 40)));
        let bytes = encode(&d);
        assert_eq!(decode(&bytes).unwrap(), d);
    }

    #[test]
    fn durations() {
        assert_eq!(format_duration(983_930_000), "983 ms");
        assert_eq!(format_duration(26_767_000_000), "26.77 s");
        assert_eq!(format_duration(209_643_000_000), "3m29s");
    }
}
