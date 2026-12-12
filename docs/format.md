# The `.flamegraph` file format (version 1)

A merged flame graph tree: interned strings plus nodes in pre-order. All integers are unsigned LEB128 varints ("varint") unless stated.

## Header (6 bytes, never compressed)

| Offset | Size | Value |
|---|---|---|
| 0 | 4 | magic `FLMG` |
| 4 | 1 | version, `1` |
| 5 | 1 | flags: bit 0 = body is one zstd frame, bit 1 = diff profile. Other bits must be 0. |

## Body (after decompression if flag bit 0)

```
varint  string_count            strings, not counting the implicit empty string at index 0
repeat string_count: varint len, len bytes of UTF-8
varint  title_len, title bytes  (UTF-8)
varint  wall_ns_plus_1          0 = unknown, otherwise wall-clock ns + 1
varint  category_count
repeat category_count: varint string index of the category name   (category c ≥ 1 is entry c-1)
varint  node_count              ≥ 1; node 0 is the root
repeat node_count, in pre-order (a node, then its children's subtrees in order):
    varint name                 string index
    varint detail               string index, 0 = none
    varint category             0 = default, else 1..category_count
    varint time                 inclusive nanoseconds
    varint steps                inclusive step count
    varint child_count
    (diff profiles only) varint before_time, varint before_steps
```

Rules:

- String indices refer to the table with index 0 = `""`.
- Writers should put children widest first. Readers keep the stored order.
- `time` is inclusive. A frame's children should sum to at most its time; readers clamp self time at 0.
- After `node_count` nodes, the child counts must close every subtree exactly, and no bytes may follow.
- Readers reject unknown versions and flags.

Total work time and total steps are the root's `time` and `steps`.

## JSON twin

`flamegrapher convert x.flamegraph json` writes the same data losslessly. `flamegrapher import json` reads it back:

```json
{
  "format": "flamegrapher-json", "version": 1, "title": "Build", "wall_ns": 57270000000, "diff": false,
  "root": { "name": "all steps", "time_ns": 209643000000, "steps": 146, "children": [
    { "name": "cli", "time_ns": 26767000000, "steps": 10, "detail": "…", "category": "header", "children": [] }
  ] }
}
```

`before_time_ns` / `before_steps` appear on diff profiles.
