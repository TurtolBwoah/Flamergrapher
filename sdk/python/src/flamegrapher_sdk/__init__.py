"""Write .flamegraph files (merged flame graph trees) for the Flamegrapher viewer.

The file format is documented in docs/format.md of the Flamegrapher repository.
"""

from __future__ import annotations

import functools
import os
import sys
import threading
import time
from contextlib import contextmanager
from typing import Iterable, Iterator, Optional

__all__ = ["Profile", "record", "encode"]
__version__ = "0.1.0"

_MAGIC = b"FLMG"
_VERSION = 1


def _compressor():
    try:
        from compression import zstd  # Python 3.14+

        return lambda b: zstd.compress(b, level=9)
    except ImportError:
        pass
    try:
        import zstandard  # type: ignore

        return zstandard.ZstdCompressor(level=9).compress
    except ImportError:
        return None


class _Node:
    __slots__ = ("name", "detail", "category", "time", "steps", "parent", "kids")

    def __init__(self, name: int, parent: int):
        self.name = name
        self.detail = 0
        self.category = 0
        self.time = 0
        self.steps = 0
        self.parent = parent
        self.kids: dict[int, int] = {}


class Profile:
    """A merged call tree. Node 0 is the root; times are in nanoseconds."""

    def __init__(self, title: str = "", root_name: str = "all"):
        self.title = title
        self.wall_ns: Optional[int] = None
        self._strings: list[str] = [""]
        self._index: dict[str, int] = {"": 0}
        self._categories: list[int] = []
        self._nodes: list[_Node] = [_Node(self._intern(root_name), 0)]
        self._lock = threading.Lock()
        self._local = threading.local()
        self._started = time.perf_counter_ns()

    # ---- building -------------------------------------------------------
    def _intern(self, s: str) -> int:
        i = self._index.get(s)
        if i is None:
            i = len(self._strings)
            self._strings.append(s)
            self._index[s] = i
        return i

    def set_root_name(self, name: str) -> None:
        self._nodes[0].name = self._intern(name)

    def category(self, name: str) -> int:
        """The category id for `name` ("header", "io", "gc", ...); 0 for ""."""
        if not name:
            return 0
        s = self._intern(name)
        if s not in self._categories:
            self._categories.append(s)
        return self._categories.index(s) + 1

    def child(self, parent: int, name: str) -> int:
        """The child of `parent` called `name`, created if missing."""
        s = self._intern(name)
        p = self._nodes[parent]
        k = p.kids.get(s)
        if k is None:
            k = len(self._nodes)
            self._nodes.append(_Node(s, parent))
            p.kids[s] = k
        return k

    def node(self, path: Iterable[str]) -> int:
        at = 0
        for name in path:
            at = self.child(at, name)
        return at

    def add(self, node: int, ns: int, steps: int = 1, propagate: bool = False) -> None:
        """Adds time/steps to `node` (and every ancestor when `propagate`)."""
        while True:
            n = self._nodes[node]
            n.time += int(ns)
            n.steps += int(steps)
            if not propagate or node == 0:
                return
            node = n.parent

    def add_stack(self, path: Iterable[str], ns: int, steps: int = 1) -> int:
        """Adds one sample to the root and every frame on `path`."""
        n = self.node(path)
        self.add(n, ns, steps, propagate=True)
        return n

    def set_detail(self, node: int, detail: str) -> None:
        self._nodes[node].detail = self._intern(detail) if detail else 0

    def set_category(self, node: int, category: int | str) -> None:
        self._nodes[node].category = self.category(category) if isinstance(category, str) else category

    # ---- live spans -----------------------------------------------------
    def _stack(self) -> list:
        st = getattr(self._local, "stack", None)
        if st is None:
            st = self._local.stack = []
        return st

    def span(self, name: str, detail: str = "", category: str = ""):
        """Times a block (`with prof.span("x"):`) or a function (`@prof.span("x")`)."""
        return _Span(self, name, detail, category)

    def _enter(self, name: str, detail: str, category: str) -> None:
        st = self._stack()
        with self._lock:
            n = self.child(st[-1][0] if st else 0, name)
            if detail:
                self.set_detail(n, detail)
            if category:
                self.set_category(n, category)
        st.append((n, time.perf_counter_ns()))

    def _exit(self) -> None:
        st = self._stack()
        if not st:
            return
        n, start = st.pop()
        ns = time.perf_counter_ns() - start
        with self._lock:
            self.add(n, ns, 0)
            self.add(n, 0, 1, propagate=True)
            if not st:
                self.add(0, ns, 0)

    # ---- output ---------------------------------------------------------
    def to_bytes(self, compress: bool = True) -> bytes:
        return encode(self, compress)

    def write(self, path: str | os.PathLike, compress: bool = True) -> None:
        if self.wall_ns is None:
            self.wall_ns = time.perf_counter_ns() - self._started
        data = self.to_bytes(compress)
        with open(path, "wb") as f:
            f.write(data)


class _Span:
    def __init__(self, prof: Profile, name: str, detail: str, category: str):
        self.prof, self.name, self.detail, self.category = prof, name, detail, category

    def __enter__(self):
        self.prof._enter(self.name, self.detail, self.category)
        return self

    def __exit__(self, *exc):
        self.prof._exit()
        return False

    def __call__(self, fn):
        @functools.wraps(fn)
        def wrapper(*a, **kw):
            with self.prof.span(self.name, self.detail, self.category):
                return fn(*a, **kw)

        return wrapper


def _varint(out: bytearray, v: int) -> None:
    v = int(v)
    if v < 0:
        raise ValueError("negative value in .flamegraph")
    while v >= 0x80:
        out.append((v & 0x7F) | 0x80)
        v >>= 7
    out.append(v)


def _str(out: bytearray, s: str) -> None:
    b = s.encode("utf-8")
    _varint(out, len(b))
    out += b


def encode(p: Profile, compress: bool = True) -> bytes:
    """Serialises `p` to the .flamegraph byte format."""
    body = bytearray()
    _varint(body, len(p._strings) - 1)
    for s in p._strings[1:]:
        _str(body, s)
    _str(body, p.title)
    _varint(body, 0 if p.wall_ns is None else p.wall_ns + 1)
    _varint(body, len(p._categories))
    for c in p._categories:
        _varint(body, c)
    nodes = p._nodes
    strings = p._strings
    _varint(body, len(nodes))
    stack = [0]
    while stack:
        n = nodes[stack.pop()]
        kids = sorted(n.kids.values(), key=lambda k: (-nodes[k].time, strings[nodes[k].name]))
        for v in (n.name, n.detail, n.category, n.time, n.steps, len(kids)):
            _varint(body, v)
        stack.extend(reversed(kids))
    comp = _compressor() if compress else None
    if comp is not None:
        return _MAGIC + bytes([_VERSION, 1]) + comp(bytes(body))
    return _MAGIC + bytes([_VERSION, 0]) + bytes(body)


@contextmanager
def record(title: str = "", include_builtins: bool = False) -> Iterator[Profile]:
    """Records every Python call on this thread into a Profile (exact stacks, not sampling)."""
    prof = Profile(title, root_name="all")
    stack: list[tuple[int, int]] = []
    clock = time.perf_counter_ns

    def label(frame) -> str:
        code = frame.f_code
        qual = getattr(code, "co_qualname", code.co_name)
        return f"{qual} ({os.path.basename(code.co_filename)}:{code.co_firstlineno})"

    def hook(frame, event, arg):
        if event == "call" or (include_builtins and event == "c_call"):
            name = label(frame) if event == "call" else f"{getattr(arg, '__qualname__', arg)} (builtin)"
            n = prof.child(stack[-1][0] if stack else 0, name)
            if event == "call" and not prof._nodes[n].detail:
                prof.set_detail(n, frame.f_code.co_filename)
            stack.append((n, clock()))
        elif event == "return" or (include_builtins and event in ("c_return", "c_exception")):
            if stack:
                n, start = stack.pop()
                ns = clock() - start
                prof.add(n, ns, 0)
                prof.add(n, 0, 1, propagate=True)
                if not stack:
                    prof.add(0, ns, 0)

    start = clock()
    old = sys.getprofile()
    sys.setprofile(hook)
    try:
        yield prof
    finally:
        sys.setprofile(old)
        now = clock()
        while stack:  # frames still open when recording stopped
            n, s = stack.pop()
            prof.add(n, now - s, 0)
            prof.add(n, 0, 1, propagate=True)
            if not stack:
                prof.add(0, now - s, 0)
        prof.wall_ns = now - start
