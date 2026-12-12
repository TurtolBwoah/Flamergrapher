use std::collections::HashMap;

use crate::{Node, Profile};

struct BNode {
    name: u32,
    detail: u32,
    category: u32,
    time: u64,
    steps: u64,
    before_time: u64,
    before_steps: u64,
    parent: usize,
    kids: HashMap<u32, usize>,
}

/// Builds a [`Profile`] from stacks. Identical paths are merged; children are
/// sorted widest first when finished.
pub struct Builder {
    title: String,
    wall_ns: Option<u64>,
    strings: Vec<String>,
    index: HashMap<String, u32>,
    categories: Vec<u32>,
    nodes: Vec<BNode>,
    is_diff: bool,
}

impl Builder {
    pub fn new(title: &str) -> Self {
        let mut b = Builder {
            title: title.to_string(),
            wall_ns: None,
            strings: vec![String::new()],
            index: HashMap::from([(String::new(), 0)]),
            categories: Vec::new(),
            nodes: Vec::new(),
            is_diff: false,
        };
        let root = b.intern("all");
        b.nodes.push(BNode::new(root, 0));
        b
    }

    pub fn set_title(&mut self, title: &str) {
        self.title = title.to_string();
    }
    pub fn set_wall_ns(&mut self, wall: Option<u64>) {
        self.wall_ns = wall;
    }
    pub fn set_root_name(&mut self, name: &str) {
        self.nodes[0].name = self.intern(name);
    }
    pub fn mark_diff(&mut self) {
        self.is_diff = true;
    }

    pub fn intern(&mut self, s: &str) -> u32 {
        if let Some(&i) = self.index.get(s) {
            return i;
        }
        let i = self.strings.len() as u32;
        self.strings.push(s.to_string());
        self.index.insert(s.to_string(), i);
        i
    }

    /// The category index for `name`, adding it if new.
    pub fn category(&mut self, name: &str) -> u32 {
        if name.is_empty() {
            return 0;
        }
        let s = self.intern(name);
        if let Some(p) = self.categories.iter().position(|&c| c == s) {
            return p as u32 + 1;
        }
        self.categories.push(s);
        self.categories.len() as u32
    }

    /// The root node index (always 0).
    pub fn root(&self) -> usize {
        0
    }

    /// The child of `parent` called `name`, created if missing.
    pub fn child(&mut self, parent: usize, name: &str) -> usize {
        let s = self.intern(name);
        if let Some(&k) = self.nodes[parent].kids.get(&s) {
            return k;
        }
        let k = self.nodes.len();
        self.nodes.push(BNode::new(s, parent));
        self.nodes[parent].kids.insert(s, k);
        k
    }

    /// The node at `path` below the root, created if missing (no time added).
    pub fn node_for<S: AsRef<str>>(&mut self, path: &[S]) -> usize {
        path.iter().fold(0, |at, name| self.child(at, name.as_ref()))
    }

    /// Adds one sample: `time` and `steps` go to the root and every frame on `path`.
    pub fn add_stack<S: AsRef<str>>(&mut self, path: &[S], time: u64, steps: u64) -> usize {
        let n = self.node_for(path);
        self.add_time(n, time, steps, true);
        n
    }

    /// Adds `time` and `steps` to node `n`, and to its ancestors when `propagate`.
    pub fn add_time(&mut self, mut n: usize, time: u64, steps: u64, propagate: bool) {
        loop {
            let node = &mut self.nodes[n];
            node.time = node.time.saturating_add(time);
            node.steps = node.steps.saturating_add(steps);
            if !propagate || n == 0 {
                break;
            }
            n = node.parent;
        }
    }

    pub fn add_before_time(&mut self, n: usize, time: u64, steps: u64) {
        let node = &mut self.nodes[n];
        node.before_time = node.before_time.saturating_add(time);
        node.before_steps = node.before_steps.saturating_add(steps);
    }

    pub fn set_detail(&mut self, n: usize, detail: &str) {
        self.nodes[n].detail = if detail.is_empty() { 0 } else { self.intern(detail) };
    }
    pub fn set_category(&mut self, n: usize, category: u32) {
        self.nodes[n].category = category;
    }
    pub fn time(&self, n: usize) -> u64 {
        self.nodes[n].time
    }

    /// Flattens into pre-order, widest child first (ties by name).
    pub fn finish(self) -> Profile {
        let mut out: Vec<Node> = Vec::with_capacity(self.nodes.len());
        // (builder index, parent out index, depth); end fixed up after.
        let mut stack = vec![(0usize, 0u32, 0u32)];
        let mut open: Vec<usize> = Vec::new(); // out indices whose subtree is still open
        while let Some((b, parent, depth)) = stack.pop() {
            while let Some(&o) = open.last() {
                if out[o].depth >= depth {
                    out[o].end = out.len() as u32;
                    open.pop();
                } else {
                    break;
                }
            }
            let n = &self.nodes[b];
            let me = out.len() as u32;
            out.push(Node {
                name: n.name,
                detail: n.detail,
                category: n.category,
                time: n.time,
                steps: n.steps,
                before_time: n.before_time,
                before_steps: n.before_steps,
                depth,
                parent,
                end: 0,
            });
            open.push(me as usize);
            let mut kids: Vec<usize> = n.kids.values().copied().collect();
            let strings = &self.strings;
            let nodes = &self.nodes;
            kids.sort_by(|&a, &b| {
                let (x, y) = (&nodes[a], &nodes[b]);
                y.time
                    .max(y.before_time)
                    .cmp(&x.time.max(x.before_time))
                    .then_with(|| strings[x.name as usize].cmp(&strings[y.name as usize]))
            });
            for &k in kids.iter().rev() {
                stack.push((k, me, depth + 1));
            }
        }
        let total = out.len() as u32;
        for o in open {
            out[o].end = total;
        }
        Profile {
            title: self.title,
            wall_ns: self.wall_ns,
            strings: self.strings,
            categories: self.categories,
            nodes: out,
            is_diff: self.is_diff,
        }
    }
}

impl BNode {
    fn new(name: u32, parent: usize) -> Self {
        BNode {
            name,
            detail: 0,
            category: 0,
            time: 0,
            steps: 0,
            before_time: 0,
            before_steps: 0,
            parent,
            kids: HashMap::new(),
        }
    }
}
