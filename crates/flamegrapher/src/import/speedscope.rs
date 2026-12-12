//! speedscope's file format (https://www.speedscope.app/file-format-schema.json):
//! evented and sampled profiles.

use flamegraph_format::{Builder, Profile};
use serde_json::Value;

fn unit_ns(unit: &str) -> f64 {
    match unit {
        "nanoseconds" => 1.0,
        "microseconds" => 1e3,
        "milliseconds" => 1e6,
        "seconds" => 1e9,
        _ => 1.0,
    }
}

pub fn parse(v: &Value) -> Result<Profile, String> {
    let frames: Vec<String> = v
        .pointer("/shared/frames")
        .and_then(Value::as_array)
        .ok_or("speedscope: missing shared.frames")?
        .iter()
        .map(|f| f.get("name").and_then(Value::as_str).unwrap_or("?").to_string())
        .collect();
    let frame = |i: &Value| i.as_u64().and_then(|i| frames.get(i as usize)).cloned().unwrap_or_else(|| "?".into());
    let profiles = v.get("profiles").and_then(Value::as_array).ok_or("speedscope: missing profiles")?;
    let mut b = Builder::new(v.get("name").and_then(Value::as_str).unwrap_or(""));
    let multi = profiles.len() > 1;
    for p in profiles {
        let f = unit_ns(p.get("unit").and_then(Value::as_str).unwrap_or("none"));
        let base = if multi { b.child(0, p.get("name").and_then(Value::as_str).unwrap_or("profile")) } else { 0 };
        match p.get("type").and_then(Value::as_str) {
            Some("evented") => {
                let mut stack: Vec<(usize, f64)> = Vec::new();
                for e in p.get("events").and_then(Value::as_array).into_iter().flatten() {
                    let at = e.get("at").and_then(Value::as_f64).unwrap_or(0.0);
                    match e.get("type").and_then(Value::as_str) {
                        Some("O") => {
                            let parent = stack.last().map_or(base, |s| s.0);
                            let n = b.child(parent, &frame(e.get("frame").unwrap_or(&Value::Null)));
                            stack.push((n, at));
                        }
                        Some("C") => {
                            if let Some((n, start)) = stack.pop() {
                                let ns = ((at - start).max(0.0) * f) as u64;
                                b.add_time(n, ns, 0, false);
                                b.add_time(n, 0, 1, true);
                                if stack.is_empty() {
                                    b.add_time(base, ns, 0, true);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            Some("sampled") => {
                let samples = p.get("samples").and_then(Value::as_array).ok_or("speedscope: sampled profile without samples")?;
                let weights = p.get("weights").and_then(Value::as_array);
                for (i, s) in samples.iter().enumerate() {
                    let w = weights.and_then(|w| w.get(i)).and_then(Value::as_f64).unwrap_or(1.0);
                    let mut at = base;
                    for fr in s.as_array().into_iter().flatten() {
                        at = b.child(at, &frame(fr));
                    }
                    b.add_time(at, (w * f) as u64, 1, true);
                }
            }
            other => return Err(format!("speedscope: unsupported profile type {other:?}")),
        }
    }
    Ok(b.finish())
}
