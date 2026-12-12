//! Importers: other profilers' output -> `Profile`.

mod build;
mod chrome;
mod collapsed;
mod cpuprofile;
pub mod json;
mod speedscope;

use std::path::{Path, PathBuf};

use flamegraph_format::Profile;
use serde_json::Value;

#[derive(Default)]
pub struct Options {
    pub title: Option<String>,
    /// `build`: folder of Clang -ftime-trace JSON files.
    pub time_trace: Option<PathBuf>,
    /// `collapsed`: nanoseconds per sample.
    pub sample_ns: Option<u64>,
}

pub const KINDS: &[&str] = &["build", "chrome", "collapsed", "speedscope", "cpuprofile", "json", "auto"];

pub fn import(kind: &str, path: &Path, o: &Options) -> Result<Profile, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("profile").to_string();
    let mut p = match kind {
        "collapsed" => collapsed::parse(&text, o.sample_ns.unwrap_or(1_000_000))?,
        "auto" => return auto(&text, path, o),
        _ => {
            let v = parse_json(&text, path)?;
            match kind {
                "build" => build::parse(&v, o.time_trace.as_deref())?,
                "chrome" => chrome::parse(&v)?,
                "speedscope" => speedscope::parse(&v)?,
                "cpuprofile" => cpuprofile::parse(&v)?,
                "json" => json::parse(&v)?,
                _ => return Err(format!("unknown import kind '{kind}' (expected one of: {})", KINDS.join(", "))),
            }
        }
    };
    finish_title(&mut p, o, &stem);
    Ok(p)
}

/// Guesses the kind from the content.
fn auto(text: &str, path: &Path, o: &Options) -> Result<Profile, String> {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("profile").to_string();
    let trimmed = text.trim_start();
    let mut p = if trimmed.starts_with('{') || trimmed.starts_with('[') {
        let v = parse_json(text, path)?;
        if v.get("format").and_then(Value::as_str) == Some(json::FORMAT) {
            json::parse(&v)?
        } else if v.get("$schema").and_then(Value::as_str).is_some_and(|s| s.contains("speedscope")) {
            speedscope::parse(&v)?
        } else if v.get("nodes").is_some() && v.get("samples").is_some() {
            cpuprofile::parse(&v)?
        } else if v.get("traceEvents").is_some() || v.is_array() {
            if o.time_trace.is_some() || looks_like_build(&v) { build::parse(&v, o.time_trace.as_deref())? } else { chrome::parse(&v)? }
        } else {
            return Err(format!("{}: unrecognised JSON profile", path.display()));
        }
    } else {
        collapsed::parse(text, o.sample_ns.unwrap_or(1_000_000))?
    };
    finish_title(&mut p, o, &stem);
    Ok(p)
}

fn looks_like_build(v: &Value) -> bool {
    chrome::events(v).iter().take(50).any(|e| e.pointer("/args/target").is_some())
}

fn finish_title(p: &mut Profile, o: &Options, stem: &str) {
    if let Some(t) = &o.title {
        p.title = t.clone();
    } else if p.title.is_empty() {
        p.title = stem.to_string();
    }
}

fn parse_json(text: &str, path: &Path) -> Result<Value, String> {
    serde_json::from_str(text).map_err(|e| format!("{}: invalid JSON: {e}", path.display()))
}
