//! Build traces: a Chrome trace with one complete event per build step
//! (`name` = "<KIND> <path>", `cat` = compile/link/archive/pch/..., `args.target`,
//! `args.output`), optionally merged with Clang `-ftime-trace` files.
//!
//! Tree: all steps -> target -> source folders -> file -> includes/(codegen),
//! or target -> "<KIND> <basename>" for steps that are not compiles.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use flamegraph_format::{Builder, Profile};
use serde_json::Value;

use super::chrome::{events, num, process_name, us_to_ns};

pub fn parse(v: &Value, time_trace: Option<&Path>) -> Result<Profile, String> {
    let traces = match time_trace {
        Some(dir) => index_traces(dir)?,
        None => HashMap::new(),
    };
    let mut b = Builder::new(&process_name(v).map(|n| format!("Build: {n}")).unwrap_or_default());
    b.set_root_name("all steps");
    let header = b.category("header");
    let codegen = b.category("codegen");
    let (mut first, mut last, mut count) = (f64::MAX, 0f64, 0usize);
    for e in events(v) {
        if e.get("ph").and_then(Value::as_str) != Some("X") {
            continue;
        }
        let (Some(ts), Some(dur)) = (num(e, "ts"), num(e, "dur")) else { continue };
        let name = e.get("name").and_then(Value::as_str).unwrap_or("?");
        let cat = e.get("cat").and_then(Value::as_str).unwrap_or("");
        let target = e.pointer("/args/target").and_then(Value::as_str).unwrap_or("(project)");
        first = first.min(ts);
        last = last.max(ts + dur);
        count += 1;

        let path = step_path(target, name, cat);
        let step_ns = us_to_ns(dur);
        let at = b.add_stack(&path, step_ns, 1);
        b.set_detail(at, name);

        let output = e.pointer("/args/output").and_then(Value::as_str);
        let Some(file) = output.and_then(|o| find_trace(&traces, target, o)) else { continue };
        let Ok(text) = std::fs::read_to_string(file) else { continue };
        let Some(t) = parse_time_trace(&text) else { continue };
        if t.total_us == 0 || step_ns == 0 {
            continue;
        }
        // Scale the trace to the step (they differ by process start-up).
        let f = (step_ns as f64 / (t.total_us as f64 * 1000.0)).min(1.0);
        let scaled = |us: u64| (us as f64 * 1000.0 * f) as u64;
        let mut node_of = Vec::with_capacity(t.includes.len());
        for inc in &t.includes {
            let parent = match inc.parent {
                Some(p) => node_of[p],
                None => at,
            };
            let label = header_label(&inc.path);
            let k = b.child(parent, &label);
            b.add_time(k, scaled(inc.us), 1, false);
            b.set_category(k, header);
            if label != inc.path {
                b.set_detail(k, &inc.path);
            }
            node_of.push(k);
        }
        if t.backend_us > 0 {
            let k = b.child(at, "(codegen)");
            b.add_time(k, scaled(t.backend_us), 1, false);
            b.set_category(k, codegen);
            b.set_detail(k, "optimization and code generation");
        }
    }
    if count == 0 {
        return Err("no build steps (complete \"X\" events) found".into());
    }
    b.set_wall_ns(Some(us_to_ns(last - first)));
    Ok(b.finish())
}

/// target, then the source path's folders and file for compiles, or one
/// frame ("LINK app") for other steps.
fn step_path(target: &str, name: &str, cat: &str) -> Vec<String> {
    let mut path = vec![target.to_string()];
    let (kind, rest) = name.split_once(' ').unwrap_or((name, ""));
    if cat == "compile" && !rest.is_empty() {
        path.extend(rest.split('/').filter(|s| !s.is_empty()).map(str::to_string));
    } else if rest.is_empty() {
        path.push(kind.to_string());
    } else {
        let base = rest.rsplit('/').next().unwrap_or(rest);
        path.push(format!("{kind} {base}"));
    }
    path
}

/// `<target>/<stem>` and `<stem>` -> trace file, for every `*.json` under `dir`.
fn index_traces(dir: &Path) -> Result<HashMap<String, PathBuf>, String> {
    let mut out = HashMap::new();
    let mut stack = vec![dir.to_path_buf()];
    if !dir.is_dir() {
        return Err(format!("time-trace folder not found: {}", dir.display()));
    }
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|e| e == "json") {
                let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
                let parent = p.parent().and_then(|x| x.file_name()).and_then(|s| s.to_str()).unwrap_or("");
                out.insert(format!("{parent}/{stem}"), p.clone());
                out.entry(stem).or_insert(p);
            }
        }
    }
    Ok(out)
}

fn find_trace<'a>(traces: &'a HashMap<String, PathBuf>, target: &str, output: &str) -> Option<&'a PathBuf> {
    let base = output.rsplit('/').next()?;
    let stem = base.rsplit_once('.').map_or(base, |(s, _)| s);
    traces.get(&format!("{target}/{stem}")).or_else(|| traces.get(stem))
}

struct Include {
    path: String,
    ts: u64,
    us: u64,
    parent: Option<usize>,
}

struct TimeTrace {
    total_us: u64,
    backend_us: u64,
    includes: Vec<Include>,
}

fn parse_time_trace(text: &str) -> Option<TimeTrace> {
    let v: Value = serde_json::from_str(text).ok()?;
    let mut t = TimeTrace { total_us: 0, backend_us: 0, includes: Vec::new() };
    let mut sources: Vec<(u64, u64, String)> = Vec::new();
    let mut any = false;
    // Newer Clang writes "Source" as async begin/end pairs ("b"/"e", details on
    // the begin) instead of complete "X" events: (ts, is_end, id, detail).
    let mut async_src: Vec<(u64, bool, String, Option<String>)> = Vec::new();
    for e in v.get("traceEvents")?.as_array()? {
        let ph = e.get("ph").and_then(Value::as_str).unwrap_or("");
        let name = e.get("name").and_then(Value::as_str).unwrap_or("");
        if (ph == "b" || ph == "e") && name == "Source" {
            let id = e.get("id").map(Value::to_string).unwrap_or_default();
            let detail = e.pointer("/args/detail").and_then(Value::as_str).filter(|d| !d.is_empty()).map(normalize);
            async_src.push((num(e, "ts").unwrap_or(0.0) as u64, ph == "e", id, detail));
            continue;
        }
        if ph != "X" {
            continue;
        }
        let dur = num(e, "dur").unwrap_or(0.0) as u64;
        match name {
            "ExecuteCompiler" => {
                t.total_us = t.total_us.max(dur);
                any = true;
            }
            "Backend" => t.backend_us += dur,
            "Source" => {
                if let Some(d) = e.pointer("/args/detail").and_then(Value::as_str).filter(|d| !d.is_empty()) {
                    sources.push((num(e, "ts").unwrap_or(0.0) as u64, dur, normalize(d)));
                }
            }
            _ => {}
        }
    }
    if !any {
        return None;
    }
    // Pair async begins and ends per id, in time order (an end before a begin at the same time).
    async_src.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
    let mut begun: std::collections::HashMap<String, Vec<(u64, Option<String>)>> = std::collections::HashMap::new();
    for (ts, is_end, id, detail) in async_src {
        if !is_end {
            begun.entry(id).or_default().push((ts, detail));
        } else if let Some((start, Some(path))) = begun.get_mut(&id).and_then(Vec::pop) {
            sources.push((start, ts.saturating_sub(start), path));
        }
    }
    // Nest by time: an include is inside the one open when it started.
    sources.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
    let mut open: Vec<usize> = Vec::new();
    for (ts, dur, path) in sources {
        while let Some(&o) = open.last() {
            let (ots, odur) = (t.includes[o].ts, t.includes[o].us);
            if ts >= ots + odur || ts + dur > ots + odur {
                open.pop();
            } else {
                break;
            }
        }
        t.includes.push(Include { path, ts, us: dur, parent: open.last().copied() });
        open.push(t.includes.len() - 1);
    }
    Some(t)
}

/// "/a/b/../c.h" -> "/a/c.h"
fn normalize(path: &str) -> String {
    let abs = path.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for p in path.split(['/', '\\']) {
        match p {
            "" | "." => {}
            ".." if parts.last().is_some_and(|l| *l != "..") => {
                parts.pop();
            }
            _ => parts.push(p),
        }
    }
    let joined = parts.join("/");
    if abs { format!("/{joined}") } else { joined }
}

/// Short header label: the part after the last "/include/", else the path.
fn header_label(path: &str) -> String {
    match path.rfind("/include/") {
        Some(i) if i + 9 < path.len() => path[i + 9..].to_string(),
        _ => path.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths() {
        assert_eq!(step_path("cli", "CXX src/cli/build.cpp", "compile"), ["cli", "src", "cli", "build.cpp"]);
        assert_eq!(step_path("app", "LINK out/debug/bin/app", "link"), ["app", "LINK app"]);
        assert_eq!(normalize("/usr/lib/llvm-18/bin/../include/c++/v1/span"), "/usr/lib/llvm-18/include/c++/v1/span");
        assert_eq!(header_label("/usr/lib/llvm-18/include/c++/v1/span"), "c++/v1/span");
        assert_eq!(header_label("src/cli/cli.hpp"), "src/cli/cli.hpp");
    }

    #[test]
    fn time_trace_complete_and_async_sources() {
        // Clang 18: complete events.
        let x = r#"{"traceEvents":[
            {"ph":"X","ts":10,"dur":9000,"name":"ExecuteCompiler"},
            {"ph":"X","ts":8000,"dur":500,"name":"Backend"},
            {"ph":"X","ts":100,"dur":5000,"name":"Source","args":{"detail":"/usr/include/vector"}},
            {"ph":"X","ts":200,"dur":3000,"name":"Source","args":{"detail":"/usr/include/bits/a.h"}}]}"#;
        // Clang 20+: async begin/end pairs sharing one id, details on the begin.
        let be = r#"{"traceEvents":[
            {"ph":"X","ts":10,"dur":9000,"name":"ExecuteCompiler"},
            {"ph":"b","id":0,"ts":100,"name":"Source","args":{"detail":"C:\\VC\\include\\vector"}},
            {"ph":"b","id":0,"ts":200,"name":"Source","args":{"detail":"C:\\VC\\include\\xmemory"}},
            {"ph":"e","id":0,"ts":3200,"name":"Source"},
            {"ph":"e","id":0,"ts":5100,"name":"Source"},
            {"ph":"b","id":0,"ts":5100,"name":"Source","args":{"detail":"src/a.h"}},
            {"ph":"e","id":0,"ts":5600,"name":"Source"}]}"#;
        let a = parse_time_trace(x).unwrap();
        assert_eq!(a.backend_us, 500);
        assert_eq!(a.includes.len(), 2);
        assert_eq!((a.includes[1].us, a.includes[1].parent), (3000, Some(0)));
        let b = parse_time_trace(be).unwrap();
        let got: Vec<_> = b.includes.iter().map(|i| (i.path.as_str(), i.us, i.parent)).collect();
        assert_eq!(got, [("C:/VC/include/vector", 5000, None), ("C:/VC/include/xmemory", 3000, Some(0)), ("src/a.h", 500, None)]);
    }
}
