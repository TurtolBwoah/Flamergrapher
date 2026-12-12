# Command line

```
flamegrapher <file>
flamegrapher open <file> [--bench-startup]
flamegrapher convert <file> <svg|html|png|json|flamegraph> [-o <out>] [--width <px>] [--min-width <px>]
flamegrapher import <kind> <input> [-o <out>] [--title <title>] [--time-trace <dir>] [--sample-ns <ns>]
flamegrapher info <file>
flamegrapher diff <before> <after> [-o <out.flamegraph>]
flamegrapher --version | --help
```

Paths are relative to the current directory. `<file>` can be a `.flamegraph` or anything `import` understands; its kind is detected automatically. Without `-o`, output goes next to the input with the new extension.

## convert

| Format | Output |
|---|---|
| `html` | One self-contained interactive page (canvas): click to zoom, breadcrumbs, search, tooltips. Full data, no pruning. |
| `svg` | Interactive SVG (click to zoom, hover details). Frames narrower than `--min-width` px (default **0.1**) at `--width` (default 1200) are left out. |
| `png` | Static image, `--width` default 1920. Same pruning. |
| `json` | Lossless JSON twin (see [format.md](format.md)). |
| `flamegraph` | Re-encode, e.g. to compress a file written uncompressed by an SDK. |

## import kinds

| Kind | Input |
|---|---|
| `build` | Chrome trace with one `X` event per build step (`name` "KIND path", `cat` compile/link/…, `args.target`, `args.output`). `--time-trace <dir>` adds Clang `-ftime-trace` includes and codegen under each compile. A trace is matched by `<target>/<output stem>.json`, then by `<output stem>.json`. |
| `chrome` | Any Chrome/Perfetto trace JSON (`X` and `B`/`E` events), nested per thread. |
| `collapsed` | `a;b;c 123` lines (perf + stackcollapse, inferno, py-spy raw). Each count is `--sample-ns` (default 1 ms). |
| `speedscope` | speedscope JSON (evented and sampled profiles). |
| `cpuprofile` | Chrome DevTools / `node --cpu-prof`. |
| `json` | Flamegrapher's JSON twin. |
| `auto` | Detect from content (the default for `open`/`convert` on non-`.flamegraph` input). |

## Windows

The installer ships `flamegrapher.exe`, a small console front end for terminals, and `flamegrapherw.exe`, the app, which has no console window. `flamegrapher open` returns at once and leaves the window running.
