// Writes .flamegraph files (see docs/format.md). Works in Node and browsers;
// output is uncompressed (the viewer reads both; `flamegrapher convert x.flamegraph flamegraph` compresses).

const enc = new TextEncoder();

export class Profile {
  constructor(title = '', rootName = 'all') {
    this.title = title;
    this.wallNs = null;
    this._strings = [''];
    this._index = new Map([['', 0]]);
    this._categories = [];
    this._nodes = [];
    this._newNode(this._intern(rootName), 0);
    this._spans = [];
    this._start = now();
  }

  _intern(s) {
    let i = this._index.get(s);
    if (i === undefined) { i = this._strings.length; this._strings.push(s); this._index.set(s, i); }
    return i;
  }
  _newNode(name, parent) {
    this._nodes.push({ name, detail: 0, category: 0, time: 0n, steps: 0n, parent, kids: new Map() });
    return this._nodes.length - 1;
  }
  setRootName(name) { this._nodes[0].name = this._intern(name); }
  category(name) {
    if (!name) return 0;
    const s = this._intern(name);
    let i = this._categories.indexOf(s);
    if (i < 0) { this._categories.push(s); i = this._categories.length - 1; }
    return i + 1;
  }
  child(parent, name) {
    const s = this._intern(name), p = this._nodes[parent];
    let k = p.kids.get(s);
    if (k === undefined) { k = this._newNode(s, parent); p.kids.set(s, k); }
    return k;
  }
  /** Adds time (ns, number or bigint) and steps to `node`, and its ancestors if `propagate`. */
  add(node, ns, steps = 1, propagate = false) {
    const t = BigInt(Math.round(Number(ns))), st = BigInt(steps);
    for (;;) {
      const n = this._nodes[node];
      n.time += t; n.steps += st;
      if (!propagate || node === 0) return;
      node = n.parent;
    }
  }
  addStack(path, ns, steps = 1) {
    let at = 0;
    for (const name of path) at = this.child(at, name);
    this.add(at, ns, steps, true);
    return at;
  }
  setDetail(node, detail) { this._nodes[node].detail = detail ? this._intern(detail) : 0; }
  setCategory(node, cat) { this._nodes[node].category = typeof cat === 'string' ? this.category(cat) : cat; }

  begin(name) {
    const parent = this._spans.length ? this._spans[this._spans.length - 1][0] : 0;
    this._spans.push([this.child(parent, name), now()]);
  }
  end() {
    const s = this._spans.pop();
    if (!s) return;
    const ns = Math.max(0, now() - s[1]);
    this.add(s[0], ns, 0);
    this.add(s[0], 0, 1, true);
    if (!this._spans.length) this.add(0, ns, 0);
  }
  /** Times a sync or async function. */
  span(name, fn) {
    this.begin(name);
    let r;
    try { r = fn(); } catch (e) { this.end(); throw e; }
    if (r && typeof r.then === 'function') return r.finally(() => this.end());
    this.end();
    return r;
  }

  /** The encoded file as a Uint8Array. */
  toBytes() {
    if (this.wallNs === null) this.wallNs = Math.max(0, now() - this._start);
    const out = [];
    const v = (x) => { let n = BigInt(x); while (n >= 0x80n) { out.push(Number(n & 0x7fn) | 0x80); n >>= 7n; } out.push(Number(n)); };
    const str = (s) => { const b = enc.encode(s); v(b.length); for (const c of b) out.push(c); };
    out.push(0x46, 0x4c, 0x4d, 0x47, 1, 0);
    v(this._strings.length - 1);
    for (const s of this._strings.slice(1)) str(s);
    str(this.title);
    v(this.wallNs === null ? 0 : Math.round(this.wallNs) + 1);
    v(this._categories.length);
    for (const c of this._categories) v(c);
    v(this._nodes.length);
    const stack = [0];
    while (stack.length) {
      const n = this._nodes[stack.pop()];
      const kids = [...n.kids.values()].sort((a, b) => {
        const x = this._nodes[a], y = this._nodes[b];
        if (x.time !== y.time) return y.time > x.time ? 1 : -1;
        return this._strings[x.name] < this._strings[y.name] ? -1 : 1;
      });
      for (const x of [n.name, n.detail, n.category, n.time, n.steps, kids.length]) v(x);
      for (let i = kids.length - 1; i >= 0; i--) stack.push(kids[i]);
    }
    return Uint8Array.from(out);
  }
  /** Node only: writes the file. */
  async write(path) {
    const fs = await import('node:fs/promises');
    await fs.writeFile(path, this.toBytes());
  }
}

function now() {
  if (typeof process !== 'undefined' && process.hrtime && process.hrtime.bigint) return Number(process.hrtime.bigint());
  return performance.now() * 1e6;
}
