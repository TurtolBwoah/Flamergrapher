//! Flamegrapher's own JSON form: the lossless, human-readable twin of
//! `.flamegraph` (see docs/format.md). Used by `convert ... json` and `import json`.

use flamegraph_format::{Builder, Profile};
use serde_json::{json, Map, Value};

pub const FORMAT: &str = "flamegrapher-json";

pub fn to_json(p: &Profile) -> Value {
    fn node(p: &Profile, n: usize) -> Value {
        let x = &p.nodes[n];
        let mut m = Map::new();
        m.insert("name".into(), p.name(n).into());
        if let Some(d) = p.detail(n) {
            m.insert("detail".into(), d.into());
        }
        if x.category != 0 {
            m.insert("category".into(), p.category_name(x.category).into());
        }
        m.insert("time_ns".into(), x.time.into());
        m.insert("steps".into(), x.steps.into());
        if p.is_diff {
            m.insert("before_time_ns".into(), x.before_time.into());
            m.insert("before_steps".into(), x.before_steps.into());
        }
        let kids: Vec<Value> = p.children(n).map(|c| node(p, c)).collect();
        if !kids.is_empty() {
            m.insert("children".into(), kids.into());
        }
        Value::Object(m)
    }
    let mut v = json!({ "format": FORMAT, "version": 1, "title": p.title, "diff": p.is_diff });
    if let Some(w) = p.wall_ns {
        v["wall_ns"] = w.into();
    }
    if !p.nodes.is_empty() {
        v["root"] = node(p, 0);
    }
    v
}

pub fn parse(v: &Value) -> Result<Profile, String> {
    if v.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err(format!("not a {FORMAT} document"));
    }
    let root = v.get("root").ok_or("missing root")?;
    let mut b = Builder::new(v.get("title").and_then(Value::as_str).unwrap_or(""));
    b.set_wall_ns(v.get("wall_ns").and_then(Value::as_u64));
    if v.get("diff").and_then(Value::as_bool) == Some(true) {
        b.mark_diff();
    }
    fn walk(b: &mut Builder, v: &Value, n: usize) -> Result<(), String> {
        let num = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0);
        b.add_time(n, num("time_ns"), num("steps"), false);
        b.add_before_time(n, num("before_time_ns"), num("before_steps"));
        if let Some(d) = v.get("detail").and_then(Value::as_str) {
            b.set_detail(n, d);
        }
        if let Some(c) = v.get("category").and_then(Value::as_str) {
            let c = b.category(c);
            b.set_category(n, c);
        }
        for c in v.get("children").and_then(Value::as_array).into_iter().flatten() {
            let name = c.get("name").and_then(Value::as_str).ok_or("node without name")?;
            let k = b.child(n, name);
            walk(b, c, k)?;
        }
        Ok(())
    }
    if let Some(name) = root.get("name").and_then(Value::as_str) {
        b.set_root_name(name);
    }
    walk(&mut b, root, 0)?;
    Ok(b.finish())
}
