# Glossary

**Profile**: one `.flamegraph` document: a title, an optional wall time, and a tree of frames.

**Frame** (node): one box in the flame graph. It has a name, an optional detail line, a category, a time and a step count. Frames with the same path (the names from the root) are merged.

**Root**: the bottom frame that spans everything (e.g. "all steps"). Its time is the profile's work time.

**Time**: a frame's inclusive (total) time in nanoseconds, its own plus its children's. **Self time** is time minus the children's times. It is computed and never stored.

**Work time**: the root's time, i.e. the sum of all step durations. With parallel jobs it is larger than the wall time.

**Wall time**: elapsed clock time of the run, when the producer knows it. It is shown next to work time.

**Step**: one unit counted by a frame: a build step, a call, or a sample. A frame's step count includes its descendants' steps.

**Category**: a short label ("header", "codegen", "io", …) that picks a frame's colour family. Category 0 is the default.

**Detail**: an extra line shown in tooltips, e.g. a header's full path or a step's command description.

**Diff profile**: a profile made by `flamegrapher diff`. Each frame also carries a **before** time and step count. Widths use the after values.

**Focus**: the frame the viewer is zoomed into. Its ancestors are drawn full width and faded, its subtree fills the view.

**Selection**: the frame picked by a click or the arrow keys, outlined in the viewer. Enter zooms into it.

**Inverted graph** (bottom-up): a profile rebuilt so each frame's self time is charged to its stack read from the leaf down. The widest roots are where time is actually spent.

**Sandwich** (callers and callees): two graphs for one function name. Callers has the function as its root and its callers above it. Callees merges everything the function calls over all its call sites. Recursive calls are counted once.

**Theme**: the viewer's colours: window chrome plus a **palette**, a low and high colour for each of the five category families. Exports always use the classic palette.

**Settings**: viewer preferences and custom themes, saved as `settings.json` in the user's config folder.
