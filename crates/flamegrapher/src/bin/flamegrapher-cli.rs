//! Windows console shim, installed as `flamegrapher.exe` next to the GUI
//! binary `flamegrapherw.exe`. Terminal commands run the GUI binary with its
//! output piped back here; commands that open a window return immediately so
//! the terminal is not blocked. Uses only std, so it stays tiny.

use std::io::{Read, Write};
use std::process::{Command, ExitCode, Stdio};

fn opens_window(args: &[String]) -> bool {
    match args.first().map(String::as_str) {
        None => false,
        Some("open") => !args.iter().any(|a| a == "--bench-startup"),
        Some("diff") => !args.iter().any(|a| a == "-o" || a.starts_with("-o=")),
        Some("convert" | "import" | "info" | "help" | "version") => false,
        Some(a) => !a.starts_with('-'),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let exe = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("flamegrapherw.exe")));
    let Some(gui) = exe.filter(|p| p.exists()) else {
        eprintln!("flamegrapher: flamegrapherw.exe not found next to this program; reinstall Flamegrapher");
        return ExitCode::FAILURE;
    };
    let mut cmd = Command::new(gui);
    cmd.args(&args);
    if opens_window(&args) {
        return match cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
            Ok(_) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("flamegrapher: {e}");
                ExitCode::FAILURE
            }
        };
    }
    let mut child = match cmd.stdin(Stdio::inherit()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("flamegrapher: {e}");
            return ExitCode::FAILURE;
        }
    };
    let mut err = child.stderr.take();
    let t = std::thread::spawn(move || {
        if let Some(e) = err.as_mut() {
            let _ = copy(e, &mut std::io::stderr());
        }
    });
    if let Some(mut o) = child.stdout.take() {
        let _ = copy(&mut o, &mut std::io::stdout());
    }
    let _ = t.join();
    match child.wait() {
        Ok(s) if s.success() => ExitCode::SUCCESS,
        Ok(s) => ExitCode::from(s.code().unwrap_or(1).clamp(1, 255) as u8),
        Err(_) => ExitCode::FAILURE,
    }
}

fn copy(r: &mut impl Read, w: &mut impl Write) -> std::io::Result<()> {
    let mut buf = [0u8; 8192];
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            return w.flush();
        }
        w.write_all(&buf[..n])?;
    }
}
