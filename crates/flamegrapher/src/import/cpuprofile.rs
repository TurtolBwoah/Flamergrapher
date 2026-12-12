//! Chrome DevTools / Node `--cpu-prof` `.cpuprofile` files.

use std::collections::HashMap;

use flamegraph_format::{Builder, Profile};
use serde_json::Value;

pub fn parse(v: &Value) -> Result<Profile, String> {
    let nodes = v.get("nodes").and_then(Value::as_array).ok_or("cpuprofile: missing nodes")?;
    let mut name: HashMap<u64, String> = HashMap::new();
    let mut parent: HashMap<u64, u64> = HashMap::new();
    for n in nodes {
        let id = n.get("id").and_then(Value::as_u64).ok_or("cpuprofile: node without id")?;
        let cf = n.get("callFrame");
        let f = cf.and_then(|c| c.get("functionName")).and_then(Value::as_str).unwrap_or("");
        let url = cf.and_then(|c| c.get("url")).and_then(Value::as_str).unwrap_or("");
        let file = url.rsplit('/').next().unwrap_or("");
        let label = match (f.is_empty(), file.is_empty()) {
            (false, true) => f.to_string(),
            (false, false) => format!("{f} ({file})"),
            (true, false) => format!("(anonymous) ({file})"),
            (true, true) => "(anonymous)".to_string(),
        };
        name.insert(id, label);
        for c in n.get("children").and_then(Value::as_array).into_iter().flatten() {
            if let Some(c) = c.as_u64() {
                parent.insert(c, id);
            }
        }
    }
    let samples = v.get("samples").and_then(Value::as_array).ok_or("cpuprofile: missing samples")?;
    let deltas = v.get("timeDeltas").and_then(Value::as_array);
    let mut weight: HashMap<u64, (f64, u64)> = HashMap::new();
    for (i, s) in samples.iter().enumerate() {
        let Some(id) = s.as_u64() else { continue };
        // A sample lasts until the next one.
        let d = deltas.and_then(|d| d.get(i + 1)).and_then(Value::as_f64).unwrap_or(0.0).max(0.0);
        let w = weight.entry(id).or_default();
        w.0 += d;
        w.1 += 1;
    }
    let mut b = Builder::new("");
    let mut ids: Vec<_> = weight.into_iter().collect();
    ids.sort_by_key(|x| x.0);
    for (id, (us, count)) in ids {
        let mut path = Vec::new();
        let mut at = Some(id);
        while let Some(i) = at {
            path.push(name.get(&i).cloned().unwrap_or_default());
            at = parent.get(&i).copied();
        }
        path.pop(); // "(root)"
        path.reverse();
        if path.is_empty() {
            continue;
        }
        b.add_stack(&path, (us * 1000.0) as u64, count);
    }
    if let (Some(s), Some(e)) = (v.get("startTime").and_then(Value::as_f64), v.get("endTime").and_then(Value::as_f64)) {
        b.set_wall_ns(Some(((e - s).max(0.0) * 1000.0) as u64));
    }
    Ok(b.finish())
}
