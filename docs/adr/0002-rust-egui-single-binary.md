# 2. One Rust binary with an egui window

Status: accepted, 2026-12-12

## Context

The viewer must show a window in under 0.3 s and the install must stay small. Web-view shells (Tauri/WebView2) often take 300–600 ms just to start. Electron is 100 MB+.

## Decision

A single Rust binary handles both the CLI and the window. The GUI uses eframe/egui on the glow (OpenGL) backend with one bundled font. Release builds use `opt-level="z"`, LTO, `panic=abort` and `strip`. On Windows the app is built as a GUI-subsystem exe (`flamegrapherw.exe`), and a ~200 KB std-only console shim (`flamegrapher.exe`) forwards terminal commands. Double-clicking then never flashes a console, and terminal output still works.

## Consequences

- ~4 MB app. First frame in ~0.2 s, mostly OpenGL context creation.
- macOS delivers double-clicked files as Apple Events, which winit does not expose. The macOS `.app` is therefore an AppleScript applet that launches the binary with the path.
- HTML/SVG exports need their own small JS viewer, which mirrors the colour rules in `color.rs`.
