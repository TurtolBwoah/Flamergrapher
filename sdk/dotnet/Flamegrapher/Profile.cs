using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Text;

namespace Flamegrapher;

/// <summary>A merged flame graph tree written as a .flamegraph file (see docs/format.md).
/// Node 0 is the root; times are nanoseconds. Output is uncompressed (the viewer reads both).</summary>
public sealed class Profile
{
    private sealed class Node
    {
        public int Name, Detail, Category, Parent;
        public ulong Time, Steps;
        public readonly Dictionary<int, int> Kids = new();
    }

    private readonly List<string> _strings = new() { "" };
    private readonly Dictionary<string, int> _index = new() { [""] = 0 };
    private readonly List<int> _categories = new();
    private readonly List<Node> _nodes = new();
    private readonly object _lock = new();
    private readonly Stopwatch _clock = Stopwatch.StartNew();
    [ThreadStatic] private static Stack<(Profile, int node, long start)>? _spans;

    public string Title { get; set; }
    /// <summary>Wall-clock nanoseconds of the run; defaults to time since construction.</summary>
    public ulong? WallNs { get; set; }

    public Profile(string title = "", string rootName = "all")
    {
        Title = title;
        _nodes.Add(new Node { Name = Intern(rootName) });
    }

    private int Intern(string s)
    {
        if (!_index.TryGetValue(s, out var i)) { i = _strings.Count; _strings.Add(s); _index[s] = i; }
        return i;
    }

    public void SetRootName(string name) { lock (_lock) _nodes[0].Name = Intern(name); }

    public int Category(string name)
    {
        if (string.IsNullOrEmpty(name)) return 0;
        lock (_lock)
        {
            var s = Intern(name);
            var i = _categories.IndexOf(s);
            if (i < 0) { _categories.Add(s); i = _categories.Count - 1; }
            return i + 1;
        }
    }

    public int Child(int parent, string name)
    {
        lock (_lock)
        {
            var s = Intern(name);
            if (!_nodes[parent].Kids.TryGetValue(s, out var k))
            {
                k = _nodes.Count;
                _nodes.Add(new Node { Name = s, Parent = parent });
                _nodes[parent].Kids[s] = k;
            }
            return k;
        }
    }

    /// <summary>Adds time and steps to <paramref name="node"/>, and to its ancestors when <paramref name="propagate"/>.</summary>
    public void Add(int node, ulong ns, ulong steps = 1, bool propagate = false)
    {
        lock (_lock)
        {
            while (true)
            {
                var n = _nodes[node];
                n.Time += ns; n.Steps += steps;
                if (!propagate || node == 0) return;
                node = n.Parent;
            }
        }
    }

    /// <summary>Adds one sample to the root and every frame on <paramref name="path"/>.</summary>
    public int AddStack(IEnumerable<string> path, ulong ns, ulong steps = 1)
    {
        var at = 0;
        foreach (var name in path) at = Child(at, name);
        Add(at, ns, steps, propagate: true);
        return at;
    }

    public void SetDetail(int node, string? detail) { lock (_lock) _nodes[node].Detail = string.IsNullOrEmpty(detail) ? 0 : Intern(detail!); }
    public void SetCategory(int node, string category) { var c = Category(category); lock (_lock) _nodes[node].Category = c; }

    /// <summary>Times a block: <c>using (prof.Span("load")) { ... }</c>.</summary>
    public IDisposable Span(string name)
    {
        _spans ??= new();
        var parent = 0;
        foreach (var s in _spans) if (s.Item1 == this) { parent = s.node; break; }
        _spans.Push((this, Child(parent, name), _clock.ElapsedTicks));
        return new SpanEnd(this);
    }

    private sealed class SpanEnd : IDisposable
    {
        private Profile? _p;
        public SpanEnd(Profile p) => _p = p;
        public void Dispose()
        {
            var p = _p; _p = null;
            if (p == null || _spans == null || _spans.Count == 0) return;
            var (_, node, start) = _spans.Pop();
            var ns = (ulong)((_clock(p) - start) * (1e9 / Stopwatch.Frequency));
            p.Add(node, ns, 0);
            p.Add(node, 0, 1, propagate: true);
            var outer = false;
            foreach (var s in _spans) if (s.Item1 == p) { outer = true; break; }
            if (!outer) p.Add(0, ns, 0);
        }
        private static long _clock(Profile p) => p._clock.ElapsedTicks;
    }

    public byte[] ToBytes()
    {
        lock (_lock)
        {
            WallNs ??= (ulong)(_clock.ElapsedTicks * (1e9 / Stopwatch.Frequency));
            var o = new MemoryStream();
            o.Write(new byte[] { (byte)'F', (byte)'L', (byte)'M', (byte)'G', 1, 0 }, 0, 6);
            Var(o, (ulong)(_strings.Count - 1));
            for (var i = 1; i < _strings.Count; i++) Str(o, _strings[i]);
            Str(o, Title);
            Var(o, WallNs.HasValue ? WallNs.Value + 1 : 0);
            Var(o, (ulong)_categories.Count);
            foreach (var c in _categories) Var(o, (ulong)c);
            Var(o, (ulong)_nodes.Count);
            var stack = new Stack<int>();
            stack.Push(0);
            while (stack.Count > 0)
            {
                var n = _nodes[stack.Pop()];
                var kids = new List<int>(n.Kids.Values);
                kids.Sort((a, b) =>
                {
                    var c = _nodes[b].Time.CompareTo(_nodes[a].Time);
                    return c != 0 ? c : string.CompareOrdinal(_strings[_nodes[a].Name], _strings[_nodes[b].Name]);
                });
                foreach (var v in new[] { (ulong)n.Name, (ulong)n.Detail, (ulong)n.Category, n.Time, n.Steps, (ulong)kids.Count }) Var(o, v);
                for (var i = kids.Count - 1; i >= 0; i--) stack.Push(kids[i]);
            }
            return o.ToArray();
        }
    }

    public void Write(string path) => File.WriteAllBytes(path, ToBytes());

    private static void Var(Stream o, ulong v)
    {
        while (v >= 0x80) { o.WriteByte((byte)(v | 0x80)); v >>= 7; }
        o.WriteByte((byte)v);
    }

    private static void Str(Stream o, string s)
    {
        var b = Encoding.UTF8.GetBytes(s);
        Var(o, (ulong)b.Length);
        o.Write(b, 0, b.Length);
    }
}
