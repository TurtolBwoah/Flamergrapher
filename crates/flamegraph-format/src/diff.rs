use crate::{Builder, Profile};

/// Merges `before` and `after` by full name path into one diff profile:
/// `time`/`steps` hold the after values, `before_time`/`before_steps` the before values.
pub fn diff(before: &Profile, after: &Profile) -> Profile {
    let mut b = Builder::new(&format!("{} vs {}", before.title, after.title));
    if before.title == after.title {
        b.set_title(&after.title);
    }
    b.mark_diff();
    b.set_wall_ns(after.wall_ns);
    b.set_root_name(after.name(0));
    // Before first so the after run's details and categories win.
    copy(&mut b, before, 0, 0, true);
    copy(&mut b, after, 0, 0, false);
    b.finish()
}

fn copy(b: &mut Builder, p: &Profile, src: usize, dst: usize, is_before: bool) {
    let n = &p.nodes[src];
    if is_before {
        b.add_before_time(dst, n.time, n.steps);
    } else {
        b.add_time(dst, n.time, n.steps, false);
    }
    if let Some(d) = p.detail(src) {
        b.set_detail(dst, d);
    }
    if n.category != 0 {
        let c = b.category(p.category_name(n.category));
        b.set_category(dst, c);
    }
    for k in p.children(src) {
        let child = b.child(dst, p.name(k));
        copy(b, p, k, child, is_before);
    }
}
