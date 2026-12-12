# flamegrapher-sdk

Write `.flamegraph` files from Python, then open them with `flamegrapher <file>`.

```python
from flamegrapher_sdk import Profile

prof = Profile("Nightly import")
with prof.span("load"):
    with prof.span("parse"):
        ...
@prof.span("render")
def render(): ...

prof.write("import.flamegraph")
```

Record every Python call automatically:

```python
from flamegrapher_sdk import record

with record("My script") as prof:
    main()
prof.write("my_script.flamegraph")
```

Or from the command line: `python -m flamegrapher_sdk script.py [args...]` writes `script.flamegraph`.

Build trees directly with `child`, `add`, `add_stack`, `set_detail` and `category`; see the docstrings.
Files are zstd-compressed on Python 3.14+ (or with `pip install flamegrapher-sdk[zstd]`), otherwise written uncompressed. The viewer reads both.
