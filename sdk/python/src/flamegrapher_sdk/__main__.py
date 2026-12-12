"""python -m flamegrapher_sdk script.py [args...] -> script.flamegraph"""

import os
import runpy
import sys

from . import record


def main() -> int:
    if len(sys.argv) < 2 or sys.argv[1] in ("-h", "--help"):
        print("usage: python -m flamegrapher_sdk [-o out.flamegraph] script.py [args...]")
        return 0 if len(sys.argv) >= 2 else 2
    args = sys.argv[1:]
    out = None
    if args[0] == "-o" and len(args) >= 3:
        out, args = args[1], args[2:]
    script = args[0]
    out = out or os.path.splitext(os.path.basename(script))[0] + ".flamegraph"
    sys.argv = args
    sys.path.insert(0, os.path.dirname(os.path.abspath(script)))
    with record(f"python {os.path.basename(script)}") as prof:
        try:
            runpy.run_path(script, run_name="__main__")
        except SystemExit:
            pass
    prof.write(out)
    print(f"wrote {out}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
