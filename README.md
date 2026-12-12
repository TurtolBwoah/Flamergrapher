# Flamegrapher

A fast, small flame graph viewer and converter built around the compact `.flamegraph` file format.

- **Opens instantly.** A 31,000-frame build profile parses in ~3 ms, and the window paints its first frame in ~0.2 s.
- **Small files.** The same profile is 207 KB as `.flamegraph`, compared with 15 MB as an interactive SVG.
- **Interactive.** Click a block to zoom into it, step back along the breadcrumbs, Ctrl+wheel to zoom, drag to pan, and Ctrl+F to search. The header shows the title, total time (work and wall clock) and step count, or the stats of the block you zoomed into.
- **Converts** to SVG, a single-file interactive HTML page, PNG and JSON.
- **Diffs** two runs: `flamegrapher diff before.flamegraph after.flamegraph`.
- **Imports** build traces (Chrome trace + Clang `-ftime-trace`), Chrome/Perfetto JSON, collapsed stacks (perf, inferno, py-spy), speedscope and `.cpuprofile`.
- **SDKs** for C (single header), Python, JavaScript/TypeScript, C# and Rust, so your own tools can write `.flamegraph` directly.

## Install

| Platform | |
|---|---|
| Windows | Run `flamegrapher-setup.exe` from the [latest release](https://github.com/TurtolBwoah/Flamergrapher/releases/latest), or `powershell -c "irm https://raw.githubusercontent.com/TurtolBwoah/Flamergrapher/main/scripts/install.ps1 \| iex"` |
| macOS | `Flamegrapher.dmg`, or `curl -fsSL https://raw.githubusercontent.com/TurtolBwoah/Flamergrapher/main/scripts/install.sh \| sh` |
| Linux | `.deb` / AppImage, or the same `install.sh` one-liner |

Every installer puts `flamegrapher` on your PATH and makes double-clicking a `.flamegraph` file open it.

## Use

```sh
flamegrapher build.flamegraph                 # open a window (same as: flamegrapher open build.flamegraph)
flamegrapher convert build.flamegraph html    # -> build.html  (also svg, png, json)
flamegrapher convert build.flamegraph svg --width 1600 --min-width 0.5
flamegrapher import build trace.json --time-trace out/time-trace --title "Nightly build"
flamegrapher import collapsed perf.folded --sample-ns 10000000
flamegrapher info build.flamegraph
flamegrapher diff before.flamegraph after.flamegraph
```

See [docs/cli.md](docs/cli.md) for every option and [docs/integrate.md](docs/integrate.md) for writing `.flamegraph` from your own tools.

## Viewer keys

| | |
|---|---|
| Click | zoom into a block |
| Esc / Backspace | back |
| Home | zoom out to the root |
| Ctrl+wheel, drag | free zoom and pan |
| Ctrl+F | search (matches are highlighted and their time is summed) |
| D | diff files: toggle merged / side-by-side |

## Build from source

```sh
cargo build --release      # target/release/flamegrapher (+ flamegrapher-cli on Windows)
cargo test --workspace
```

Layout: `crates/flamegraph-format` (the file format; also the Rust SDK), `crates/flamegrapher` (viewer + CLI), `sdk/` (C and Python), `installer/`, `scripts/`.
