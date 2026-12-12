//! Chrome trace event format (trace.json / chrome://tracing / Perfetto JSON).
//! Complete ("X") and begin/end ("B"/"E") events are nested per thread by
//! time and merged by name path.

use std::collections::{BTreeMap, HashMap};

use flamegraph_format::{Builder, Profile};
use serde_json::Value;

pub fn events(v: &Value) -> Vec<&Value> {
    match v {
        Value::Array(a) => a.iter().collect(),
        _ => v.get("traceEvents").and_then(Value::as_array).map(|a| a.iter().collect()).unwrap_or_default(),
    }
}

pub(super) fn num(e: &Value, key: &str) -> Option<f64> {
    e.get(key).and_then(Value::as_f64).filter(|x| x.is_finite() && *x >= 0.0)
}

pub(super) fn us_to_ns(us: f64) -> u64 {
    (us * 1000.0).round() as u64
}

pub(super) fn process_name(v: &Value) -> Option<String> {
    events(v).into_iter().find_map(|e| {
        (e.get("ph").and_then(Value::as_str) == Some("M") && e.get("name").and_then(Value::as_str) == Some("process_name"))
            .then(|| e.pointer("/args/name").and_then(Value::as_str).map(str::to_string))
            .flatten()
    })
}

#[derive(Clone)]
struct Span {
    ts: f64,
    dur: f64,
    name: String,
}

pub fn parse(v: &Value) -> Result<Profile, String> {
    let mut threads: BTreeMap<(i64, i64), Vec<Span>> = BTreeMap::new();
    let mut thread_names: HashMap<(i64, i64), String> = HashMap::new();
    let mut open_b: HashMap<(i64, i64), Vec<(f64, String)>> = HashMap::new();
    for e in events(v) {
        let ph = e.get("ph").and_then(Value::as_str).unwrap_or("");
        let key = (e.get("pid").and_then(Value::as_i64).unwrap_or(0), e.get("tid").and_then(Value::as_i64).unwrap_or(0));
        let name = e.get("name").and_then(Value::as_str).unwrap_or("?").to_string();
        match ph {
            "X" => {
                if let (Some(ts), Some(dur)) = (num(e, "ts"), num(e, "dur")) {
                    threads.entry(key).or_default().push(Span { ts, dur, name });
                }
            }
            "B" => {
                if let Some(ts) = num(e, "ts") {
                    open_b.entry(key).or_default().push((ts, name));
                }
            }
            "E" => {
                if let (Some(ts), Some((start, n))) = (num(e, "ts"), open_b.get_mut(&key).and_then(Vec::pop)) {
                    threads.entry(key).or_default().push(Span { ts: start, dur: (ts - start).max(0.0), name: n });
                }
            }
            "M" if name == "thread_name" => {
                if let Some(n) = e.pointer("/args/name").and_then(Value::as_str) {
                    thread_names.insert(key, n.to_string());
                }
            }
            _ => {}
        }
    }
    if threads.values().all(Vec::is_empty) {
        return Err("no complete (X) or begin/end (B/E) events found".into());
    }
    let mut b = Builder::new(&process_name(v).unwrap_or_default());
    b.set_root_name("all");
    let multi = threads.len() > 1;
    let (mut first, mut last) = (f64::MAX, 0f64);
    for (key, mut spans) in threads {
        spans.sort_by(|a, b| a.ts.total_cmp(&b.ts).then(b.dur.total_cmp(&a.dur)));
        let base = if multi {
            let label = thread_names.get(&key).cloned().unwrap_or_else(|| format!("pid {} tid {}", key.0, key.1));
            b.child(0, &label)
        } else {
            0
        };
        let mut open: Vec<(f64, usize)> = Vec::new(); // (end, node)
        for s in spans {
            first = first.min(s.ts);
            last = last.max(s.ts + s.dur);
            while open.last().is_some_and(|&(end, _)| s.ts >= end) {
                open.pop();
            }
            let parent = open.last().map_or(base, |&(_, n)| n);
            let node = b.child(parent, &s.name);
            let ns = us_to_ns(s.dur);
            b.add_time(node, ns, 0, false);
            b.add_time(node, 0, 1, true);
            if open.is_empty() {
                b.add_time(parent, ns, 0, true);
            }
            open.push((s.ts + s.dur, node));
        }
    }
    if last > first {
        b.set_wall_ns(Some(us_to_ns(last - first)));
    }
    Ok(b.finish())
}
