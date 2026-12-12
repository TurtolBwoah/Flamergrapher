# Writing .flamegraph from your tools

## C / C++

Copy `sdk/c/flamegrapher.h` into your project. In one source file:

```c
#define FLAMEGRAPHER_IMPLEMENTATION
#define FG_USE_ZSTD            /* optional: compress (link zstd) */
#include "flamegrapher.h"
```

A build tool that knows each step's duration:

```c
fg_writer *w = fg_new("Build: myproject (debug)");
fg_set_root_name(w, "all steps");
fg_set_wall_ns(w, wall_ns);                       /* elapsed time of the build */
uint32_t header = fg_category(w, "header");
for (each step) {
    const char *path[] = {target, "src", "cli", "build.cpp"};
    uint32_t n = fg_add_stack(w, path, 4, step_ns, 1);   /* root + every frame on the path */
    fg_set_detail(w, n, "CXX src/cli/build.cpp");
    uint32_t h = fg_child(w, n, "vector");              /* nested data: add to this frame only */
    fg_add(w, h, header_ns, 1, 0);
    fg_set_category(w, h, header);
}
fg_write_file(w, "out/debug/build.flamegraph");
fg_free(w);
```

Live timing in a single-threaded program: `fg_begin(w, "load"); … fg_end(w);`.

## Python

```sh
pip install flamegrapher-sdk
```

```python
from flamegrapher_sdk import Profile, record

prof = Profile("Data import")
with prof.span("load"):
    ...
prof.write("import.flamegraph")

with record("whole script") as p:   # every Python call, exact stacks
    main()
p.write("script.flamegraph")
```

`python -m flamegrapher_sdk script.py` profiles a script.

## JavaScript / TypeScript

```js
import { Profile } from 'flamegrapher-sdk';
const prof = new Profile('Bundle');
await prof.span('build', async () => { /* ... */ });
await prof.write('bundle.flamegraph');
```

## C# / .NET

```csharp
var prof = new Flamegrapher.Profile("Import job");
using (prof.Span("load")) { /* ... */ }
prof.Write("import.flamegraph");
```

## Rust

Use the `flamegraph-format` crate: `Builder::new(title)`, `add_stack`, `child`, `add_time`, `finish()`, then `encode(&profile)`.

## Anything else

Write the JSON twin (see [format.md](format.md)) and run `flamegrapher import json file.json`. You can also emit Chrome trace JSON or collapsed stacks and import those.

## Offering to install the viewer

A tool can check `flamegrapher --version` and, when it is missing, run the installer for the user:

- Windows: `powershell -ExecutionPolicy Bypass -c "irm https://raw.githubusercontent.com/TurtolBwoah/Flamergrapher/main/scripts/install.ps1 | iex"`
- macOS / Linux: `curl -fsSL https://raw.githubusercontent.com/TurtolBwoah/Flamergrapher/main/scripts/install.sh | sh`
