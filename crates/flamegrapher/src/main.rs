// On Windows this binary is the GUI-subsystem `flamegrapherw.exe` (no console
// window when a .flamegraph is double-clicked). The `flamegrapher.exe` console
// shim (src/bin/flamegrapher-cli.rs) forwards terminal commands to it.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod color;
mod export;
mod graph;
mod import;
mod layout;
mod settings;
mod theme;
mod transform;
mod view;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use flamegraph_format::{decode, diff, encode, Profile};

const USAGE: &str = "flamegrapher — fast flame graph viewer and converter

Usage:
  flamegrapher                              open the window (start screen and settings)
  flamegrapher <file>                       open a flame graph in a window
  flamegrapher open <file>                  same
  flamegrapher convert <file> <svg|html|png|json|flamegraph> [-o <out>] [--width <px>] [--min-width <px>]
  flamegrapher import <kind> <input> [-o <out>] [--title <title>] [--time-trace <dir>] [--sample-ns <ns>]
  flamegrapher info <file>                  print title, time and steps
  flamegrapher diff <before> <after> [-o <out.flamegraph>]   compare two runs (opens a window without -o)

<file> is a .flamegraph, or any input `import` understands (detected automatically).
Import kinds: build, chrome, collapsed, speedscope, cpuprofile, json, auto.
Output defaults to the input name with the new extension.
";

fn main() -> ExitCode {
    let start = Instant::now();
    #[cfg(windows)]
    attach_parent_console();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(args, start) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("flamegrapher: {e}");
            #[cfg(windows)]
            gui_error(&e);
            ExitCode::FAILURE
        }
    }
}

fn run(args: Vec<String>, start: Instant) -> Result<(), String> {
    let mut a = Args::new(args);
    let Some(cmd) = a.positional() else {
        a.done()?;
        return view::run(None, view::Options { bench_startup: None });
    };
    match cmd.as_str() {
        "-h" | "--help" | "help" => {
            print!("{USAGE}");
            Ok(())
        }
        "-V" | "--version" | "version" => {
            println!("flamegrapher {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "open" => {
            let file = a.positional().ok_or("open: missing <file>")?;
            open(&file, &mut a, start)
        }
        "info" => {
            let file = a.positional().ok_or("info: missing <file>")?;
            a.done()?;
            let p = load(Path::new(&file))?;
            println!("title: {}", p.title);
            println!("{}", layout::summary(&p));
            println!("frames: {}, max depth: {}", p.nodes.len(), p.max_depth());
            Ok(())
        }
        "convert" => convert(&mut a),
        "import" => import_cmd(&mut a),
        "diff" => {
            let before = a.positional().ok_or("diff: missing <before>")?;
            let after = a.positional().ok_or("diff: missing <after>")?;
            let out = a.option("-o")?;
            a.done()?;
            let d = diff(&load(Path::new(&before))?, &load(Path::new(&after))?);
            match out {
                Some(o) => write_out(Path::new(&o), &encode(&d)),
                None => view::run(Some(view::Opened { profile: d, path: None }), view::Options { bench_startup: None }),
            }
        }
        file if !file.starts_with('-') => open(file, &mut a, start),
        other => Err(format!("unknown command '{other}'\n\n{USAGE}")),
    }
}

fn open(file: &str, a: &mut Args, start: Instant) -> Result<(), String> {
    let bench = a.flag("--bench-startup");
    a.done()?;
    let p = load(Path::new(file))?;
    if bench {
        println!("loaded {} frames in {:.1} ms", p.nodes.len(), start.elapsed().as_secs_f64() * 1000.0);
    }
    let opened = view::Opened { profile: p, path: Some(PathBuf::from(file)) };
    view::run(Some(opened), view::Options { bench_startup: bench.then_some(start) })
}

fn convert(a: &mut Args) -> Result<(), String> {
    let file = a.positional().ok_or("convert: missing <file>")?;
    let fmt = a.positional().ok_or("convert: missing format (svg, html, png, json or flamegraph)")?.to_lowercase();
    let out = a.option("-o")?;
    let width: Option<u32> = a.option("--width")?.map(|w| w.parse().map_err(|_| format!("bad --width '{w}'"))).transpose()?;
    let min_width: f64 = a.option("--min-width")?.map(|w| w.parse().map_err(|_| format!("bad --min-width '{w}'"))).transpose()?.unwrap_or(0.1);
    a.done()?;
    let p = load(Path::new(&file))?;
    let ext = match fmt.as_str() {
        "svg" | "html" | "png" | "json" | "flamegraph" => fmt.as_str(),
        "htm" => "html",
        _ => return Err(format!("unknown format '{fmt}' (expected svg, html, png, json or flamegraph)")),
    };
    let o = export::Options { width: width.unwrap_or(if ext == "png" { 1920 } else { 1200 }), min_width };
    let bytes = match ext {
        "svg" => export::svg::render(&p, &o).into_bytes(),
        "html" => export::html::render(&p).into_bytes(),
        "png" => export::png::render(&p, &o)?,
        "json" => serde_json::to_vec(&import::json::to_json(&p)).map_err(|e| e.to_string())?,
        _ => encode(&p),
    };
    let out = out.map(PathBuf::from).unwrap_or_else(|| Path::new(&file).with_extension(ext));
    write_out(&out, &bytes)
}

fn import_cmd(a: &mut Args) -> Result<(), String> {
    let kind = a.positional().ok_or_else(|| format!("import: missing <kind> ({})", import::KINDS.join(", ")))?;
    let input = a.positional().ok_or("import: missing <input>")?;
    let out = a.option("-o")?;
    let o = import::Options {
        title: a.option("--title")?,
        time_trace: a.option("--time-trace")?.map(PathBuf::from),
        sample_ns: a.option("--sample-ns")?.map(|s| s.parse().map_err(|_| format!("bad --sample-ns '{s}'"))).transpose()?,
    };
    a.done()?;
    let p = import::import(&kind, Path::new(&input), &o)?;
    let out = out.map(PathBuf::from).unwrap_or_else(|| Path::new(&input).with_extension("flamegraph"));
    write_out(&out, &encode(&p))
}

/// Reads a .flamegraph, or imports anything else by guessing its kind.
pub(crate) fn load(path: &Path) -> Result<Profile, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    if bytes.starts_with(b"FLMG") {
        return decode(&bytes).map_err(|e| format!("{}: {e}", path.display()));
    }
    import::import("auto", path, &import::Options::default())
}

fn write_out(path: &Path, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    println!("wrote {} ({})", path.display(), human_size(bytes.len()));
    Ok(())
}

fn human_size(n: usize) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1024 * 1024 {
        format!("{:.1} KB", n as f64 / 1024.0)
    } else {
        format!("{:.1} MB", n as f64 / 1048576.0)
    }
}

/// Minimal argument scanner: positionals in order, `--opt value`, `--opt=value`, flags.
struct Args {
    items: Vec<Option<String>>,
}

impl Args {
    fn new(v: Vec<String>) -> Self {
        Args { items: v.into_iter().map(Some).collect() }
    }
    fn positional(&mut self) -> Option<String> {
        let mut skip_next = false;
        for i in 0..self.items.len() {
            let Some(s) = &self.items[i] else { continue };
            if skip_next {
                skip_next = false;
                continue;
            }
            if s.starts_with("--") && !s.contains('=') && Self::takes_value(s) || s == "-o" {
                skip_next = true;
                continue;
            }
            if s.starts_with("--") && s.len() > 2 && !matches!(s.as_str(), "--help" | "--version") {
                continue;
            }
            return self.items[i].take();
        }
        None
    }
    fn takes_value(s: &str) -> bool {
        matches!(s, "--width" | "--min-width" | "--title" | "--time-trace" | "--sample-ns")
    }
    fn option(&mut self, name: &str) -> Result<Option<String>, String> {
        for i in 0..self.items.len() {
            let Some(s) = self.items[i].clone() else { continue };
            if s == name {
                self.items[i] = None;
                let v = self.items.get_mut(i + 1).and_then(Option::take).ok_or(format!("{name} needs a value"))?;
                return Ok(Some(v));
            }
            if let Some(v) = s.strip_prefix(name).and_then(|r| r.strip_prefix('=')) {
                self.items[i] = None;
                return Ok(Some(v.to_string()));
            }
        }
        Ok(None)
    }
    fn flag(&mut self, name: &str) -> bool {
        for it in &mut self.items {
            if it.as_deref() == Some(name) {
                *it = None;
                return true;
            }
        }
        false
    }
    fn done(&self) -> Result<(), String> {
        match self.items.iter().flatten().next() {
            Some(s) => Err(format!("unexpected argument '{s}'")),
            None => Ok(()),
        }
    }
}

/// Lets the GUI-subsystem binary print to the terminal it was started from.
#[cfg(windows)]
fn attach_parent_console() {
    unsafe extern "system" {
        fn AttachConsole(pid: u32) -> i32;
        fn GetStdHandle(n: u32) -> isize;
    }
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    unsafe {
        let h = GetStdHandle(STD_OUTPUT_HANDLE);
        if h == 0 || h == -1 {
            AttachConsole(u32::MAX);
        }
    }
}

/// When double-clicked there is no terminal: show errors in a message box.
#[cfg(windows)]
fn gui_error(msg: &str) {
    unsafe extern "system" {
        fn GetStdHandle(n: u32) -> isize;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }
    unsafe {
        if GetStdHandle(-12i32 as u32) != 0 {
            return;
        }
        let w = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        MessageBoxW(0, w(msg).as_ptr(), w("Flamegrapher").as_ptr(), 0x10);
    }
}

#[cfg(test)]
mod tests {
    use super::Args;

    #[test]
    fn args() {
        let mut a = Args::new(["x.flamegraph", "png", "-o", "out.png", "--width=800"].map(String::from).to_vec());
        assert_eq!(a.positional().as_deref(), Some("x.flamegraph"));
        assert_eq!(a.positional().as_deref(), Some("png"));
        assert_eq!(a.option("-o").unwrap().as_deref(), Some("out.png"));
        assert_eq!(a.option("--width").unwrap().as_deref(), Some("800"));
        assert!(a.done().is_ok());
    }
}
