//! Derived views of a profile: the inverted (bottom-up) graph, the
//! callers/callees "sandwich" of one function, and per-function totals.

use std::collections::HashMap;

use flamegraph_format::{Builder, Profile};

/// Steps counted in `n` itself, not in its children.
pub fn self_steps(p: &Profile, n: usize) -> u64 {
    let kids: u64 = p.children(n).map(|c| p.nodes[c].steps).sum();
    p.nodes[n].steps.saturating_sub(kids)
}

/// Copies the detail and category of `src` in `p` onto builder node `n`.
fn annotate(b: &mut Builder, n: usize, p: &Profile, src: usize) {
    if let Some(d) = p.detail(src) {
        b.set_detail(n, d);
    }
    let c = b.category(p.category_name(p.nodes[src].category));
    b.set_category(n, c);
}

/// Walks `names` from the builder root, annotating each frame from the matching source node.
fn push_path(b: &mut Builder, p: &Profile, path: &[usize]) -> usize {
    let mut at = b.root();
    for &src in path {
        at = b.child(at, p.name(src));
        annotate(b, at, p, src);
    }
    at
}

/// The bottom-up graph: each frame's self time is charged to its stack read
/// from the leaf down, so the widest roots are where time is actually spent.
pub fn inverted(p: &Profile) -> Profile {
    let mut b = Builder::new(&format!("{} (inverted)", p.title));
    b.set_wall_ns(p.wall_ns);
    for i in 1..p.nodes.len() {
        let t = p.self_time(i);
        let s = self_steps(p, i);
        if t == 0 && s == 0 {
            continue;
        }
        let mut path = p.path(i);
        path.remove(0);
        path.reverse();
        let n = push_path(&mut b, p, &path);
        b.add_time(n, t, s, true);
    }
    b.finish()
}

/// Calls of function `name` that are not inside another call of it, so
/// recursion is not counted twice.
pub fn outermost(p: &Profile, name: u32) -> Vec<usize> {
    let mut out = Vec::new();
    let mut i = 1;
    while i < p.nodes.len() {
        if p.nodes[i].name == name {
            out.push(i);
            i = p.nodes[i].end as usize;
        } else {
            i += 1;
        }
    }
    out
}

/// Who calls `name` (root = the function, children = its callers, read
/// upwards) and what it calls (root = the function, its callees merged over
/// every call site).
pub fn sandwich(p: &Profile, name: u32) -> (Profile, Profile) {
    let label = p.str(name).to_string();
    let mut callers = Builder::new(&format!("Callers of {label}"));
    let mut callees = Builder::new(&format!("Callees of {label}"));
    callers.set_root_name(&label);
    callees.set_root_name(&label);
    for o in outermost(p, name) {
        if callers.time(0) == 0 && callees.time(0) == 0 {
            annotate(&mut callers, 0, p, o);
            annotate(&mut callees, 0, p, o);
        }
        // Callers: the path above `o`, nearest caller first, without the root.
        let mut up = p.path(o);
        up.pop();
        up.remove(0);
        up.reverse();
        let n = push_path(&mut callers, p, &up);
        callers.add_time(n, p.nodes[o].time, p.nodes[o].steps, true);
        // Callees: every frame under `o`, by its path relative to `o`.
        let mut rel: Vec<usize> = Vec::new();
        for d in o..p.nodes[o].end as usize {
            let depth = (p.nodes[d].depth - p.nodes[o].depth) as usize;
            rel.truncate(depth.saturating_sub(1));
            if d != o {
                rel.push(d);
            }
            let n = push_path(&mut callees, p, &rel);
            callees.add_time(n, p.self_time(d), self_steps(p, d), true);
        }
    }
    (callers.finish(), callees.finish())
}

/// Totals for one function name across the whole profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FnStat {
    pub name: u32,
    /// Sum of self time over every frame with this name.
    pub self_time: u64,
    /// Inclusive time, counting nested (recursive) calls once.
    pub total_time: u64,
    /// Number of frames (distinct call paths) with this name.
    pub frames: u64,
    pub steps: u64,
}

/// One [`FnStat`] per distinct frame name (the root excluded), widest self time first.
pub fn functions(p: &Profile) -> Vec<FnStat> {
    let mut by: HashMap<u32, FnStat> = HashMap::new();
    let mut open: HashMap<u32, u32> = HashMap::new();
    let mut stack: Vec<usize> = Vec::new();
    for i in 1..p.nodes.len() {
        while let Some(&top) = stack.last() {
            if p.nodes[top].end as usize <= i {
                *open.get_mut(&p.nodes[top].name).unwrap() -= 1;
                stack.pop();
            } else {
                break;
            }
        }
        let n = &p.nodes[i];
        let st = by.entry(n.name).or_insert(FnStat { name: n.name, self_time: 0, total_time: 0, frames: 0, steps: 0 });
        st.self_time += p.self_time(i);
        st.frames += 1;
        let depth_in = open.entry(n.name).or_insert(0);
        if *depth_in == 0 {
            st.total_time += n.time;
            st.steps += n.steps;
        }
        *depth_in += 1;
        stack.push(i);
    }
    let mut v: Vec<FnStat> = by.into_values().collect();
    v.sort_by(|a, b| b.self_time.cmp(&a.self_time).then(b.total_time.cmp(&a.total_time)).then(a.name.cmp(&b.name)));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Profile {
        let mut b = Builder::new("t");
        b.add_stack(&["main", "a", "leaf"], 30, 3);
        b.add_stack(&["main", "b", "leaf"], 10, 1);
        b.add_stack(&["main", "a"], 5, 1);
        b.add_stack(&["main", "rec", "rec", "leaf"], 7, 1);
        b.finish()
    }

    fn find(p: &Profile, path: &[&str]) -> Option<usize> {
        let mut at = 0;
        for name in path {
            at = p.children(at).find(|&c| p.name(c) == *name)?;
        }
        Some(at)
    }

    #[test]
    fn inverted_charges_self_time_to_leaves() {
        let p = inverted(&sample());
        assert_eq!(p.total_time(), 52);
        let leaf = find(&p, &["leaf"]).unwrap();
        assert_eq!(p.nodes[leaf].time, 47);
        assert_eq!(p.nodes[find(&p, &["leaf", "a", "main"]).unwrap()].time, 30);
        assert_eq!(p.nodes[find(&p, &["a", "main"]).unwrap()].time, 5);
    }

    #[test]
    fn sandwich_merges_call_sites() {
        let p = sample();
        let leaf = p.strings.iter().position(|s| s == "leaf").unwrap() as u32;
        let (callers, callees) = sandwich(&p, leaf);
        assert_eq!(callers.total_time(), 47);
        assert_eq!(p_name(&callers, 0), "leaf");
        assert_eq!(callers.nodes[find(&callers, &["a", "main"]).unwrap()].time, 30);
        assert_eq!(callers.nodes[find(&callers, &["rec", "rec", "main"]).unwrap()].time, 7);
        assert_eq!(callees.total_time(), 47);
        assert_eq!(callees.nodes.len(), 1);

        let rec = p.strings.iter().position(|s| s == "rec").unwrap() as u32;
        let (callers, callees) = sandwich(&p, rec);
        assert_eq!(callers.total_time(), 7, "recursion counted once");
        assert_eq!(callees.nodes[find(&callees, &["rec", "leaf"]).unwrap()].time, 7);
    }

    fn p_name(p: &Profile, n: usize) -> &str {
        p.name(n)
    }

    #[test]
    fn function_totals_count_recursion_once() {
        let p = sample();
        let f = functions(&p);
        let get = |n: &str| f.iter().find(|s| p.str(s.name) == n).unwrap().clone();
        assert_eq!(f[0].name, get("leaf").name);
        assert_eq!(get("leaf").self_time, 47);
        assert_eq!(get("leaf").frames, 3);
        assert_eq!(get("rec").total_time, 7);
        assert_eq!(get("rec").frames, 2);
        assert_eq!(get("main").total_time, 52);
        assert_eq!(get("a").self_time, 5);
    }
}
