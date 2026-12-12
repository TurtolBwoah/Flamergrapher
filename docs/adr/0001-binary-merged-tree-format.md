# 1. A binary, merged-tree file format

Status: accepted, 2026-12-12

## Context

Build flame graphs were shipped as interactive SVGs: one `<g>` with a tooltip string per frame. A 31,735-frame build came to 15 MB and took seconds to open. We need files under about 1 MB that parse in milliseconds.

## Decision

`.flamegraph` stores a **merged** tree (identical stacks combined, like a classic flame graph), not a timeline. Strings are interned once. Nodes are varints in pre-order with a child count. The body is zstd-compressed. Self time is derived, not stored. Diff profiles add a before column, marked by a flag bit.

## Consequences

- The 15 MB example is 207 KB and decodes in ~3 ms into flat arrays.
- Timelines (when each call happened) are lost. A flame chart view would need a new format version.
- Simple writers (the C/Python SDKs) can skip compression. A flag bit tells readers.
