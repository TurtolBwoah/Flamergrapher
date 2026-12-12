(function () {
  'use strict';
  var D = JSON.parse(document.getElementById('fg-data').textContent);
  var S = D.s, C = D.c, isDiff = D.d, raw = D.n, per = isDiff ? 8 : 6;
  var N = raw.length / per;
  var name = new Uint32Array(N), det = new Uint32Array(N), cat = new Uint32Array(N);
  var time = new Float64Array(N), steps = new Float64Array(N), bt = new Float64Array(N), bs = new Float64Array(N);
  var depth = new Uint16Array(N), parent = new Uint32Array(N), end = new Uint32Array(N), x = new Float64Array(N);
  var maxDepth = 0, open = [], next = new Float64Array(N);
  for (var i = 0; i < N; i++) {
    var o = i * per;
    name[i] = raw[o]; det[i] = raw[o + 1]; cat[i] = raw[o + 2]; time[i] = raw[o + 3]; steps[i] = raw[o + 4];
    var kids = raw[o + 5];
    if (isDiff) { bt[i] = raw[o + 6]; bs[i] = raw[o + 7]; }
    if (open.length) {
      var top = open[open.length - 1];
      parent[i] = top[0]; depth[i] = depth[top[0]] + 1; top[1]--;
      x[i] = next[top[0]]; next[top[0]] += time[i];
    }
    next[i] = x[i];
    if (depth[i] > maxDepth) maxDepth = depth[i];
    open.push([i, kids]);
    while (open.length && open[open.length - 1][1] === 0) { end[open.pop()[0]] = i + 1; }
  }

  function fmt(ns) {
    var us = ns / 1e3;
    if (ns < 1e3) return ns.toFixed(0) + ' ns';
    if (us < 1e3) return (ns / 1e3).toFixed(1) + ' µs';
    if (us < 1e4) return (ns / 1e6).toFixed(1) + ' ms';
    if (us < 1e6) return Math.floor(us / 1e3) + ' ms';
    if (us < 6e7) return (ns / 1e9).toFixed(2) + ' s';
    if (us < 3.6e9) { var m = Math.floor(us / 6e7), s = Math.floor(us / 1e6) % 60; return m + 'm' + (s < 10 ? '0' : '') + s + 's'; }
    var h = Math.floor(us / 3.6e9), mm = Math.floor(us / 6e7) % 60; return h + 'h' + (mm < 10 ? '0' : '') + mm + 'm';
  }
  function fnv(s) {
    var h = 2166136261;
    for (var i = 0; i < s.length; i++) { var c = s.charCodeAt(i); if (c > 127) c &= 255; h = Math.imul(h ^ c, 16777619) >>> 0; }
    return h;
  }
  function family(c) {
    c = (c || '').toLowerCase();
    if (/^(header|include|codegen|parse)$/.test(c)) return 1;
    if (/^(io|wait|idle|sleep|network)$/.test(c)) return 2;
    if (/^(gc|memory|alloc)$/.test(c)) return 3;
    if (/^(kernel|system|native)$/.test(c)) return 4;
    return 0;
  }
  var colCache = {};
  function color(i) {
    if (i === 0) return 'rgb(240,72,60)';
    if (isDiff) {
      var b = bt[i], a = time[i], big = Math.max(a, b);
      if (!big) return 'rgb(220,220,220)';
      var r = (a - b) / big, k = Math.floor(Math.sqrt(Math.abs(r)) * 200);
      return r >= 0 ? 'rgb(255,' + (255 - k) + ',' + (255 - k) + ')' : 'rgb(' + (255 - k) + ',' + (255 - k) + ',255)';
    }
    var key = name[i] + ':' + cat[i];
    if (colCache[key]) return colCache[key];
    var h = fnv(S[name[i]]), A = h & 255, B = (h >>> 8) & 255, Cc = (h >>> 16) & 255, f = family(cat[i] ? C[cat[i] - 1] : ''), rgb;
    if (f === 1) rgb = [195 + (A * 40 / 255 | 0), 195 + (B * 40 / 255 | 0), 50 + (Cc * 60 / 255 | 0)];
    else if (f === 2) rgb = [50 + (A * 60 / 255 | 0), 165 + (B * 55 / 255 | 0), 165 + (Cc * 55 / 255 | 0)];
    else if (f === 3) rgb = [50 + (A * 60 / 255 | 0), 180 + (B * 55 / 255 | 0), 50 + (Cc * 60 / 255 | 0)];
    else if (f === 4) rgb = [170 + (A * 50 / 255 | 0), 100 + (B * 50 / 255 | 0), 190 + (Cc * 55 / 255 | 0)];
    else rgb = [205 + (A * 50 / 255 | 0), B * 230 / 255 | 0, Cc * 55 / 255 | 0];
    return (colCache[key] = 'rgb(' + rgb.join(',') + ')');
  }

  var cv = document.getElementById('fg-canvas'), ctx = cv.getContext('2d');
  var titleEl = document.getElementById('fg-title'), statsEl = document.getElementById('fg-stats');
  var crumbEl = document.getElementById('fg-crumbs'), tip = document.getElementById('fg-tip'), searchEl = document.getElementById('fg-search');
  titleEl.textContent = D.t || 'Flame graph';
  document.title = (D.t || 'Flame graph') + ' — Flamegrapher';
  var H = 18, focus = 0, history = [], hover = -1, query = '', matched = null, W = 0, rects = [];

  function pct(v) { return time[0] ? (100 * v / time[0]).toFixed(1) + '%' : '0%'; }
  function selfTime(i) { var s = time[i]; for (var k = i + 1; k < end[i]; k = end[k]) s -= time[k]; return Math.max(0, s); }
  function delta(i) { var b = bt[i], a = time[i]; return fmt(b) + ' → ' + fmt(a) + ' (' + (a >= b ? '+' : '−') + fmt(Math.abs(a - b)) + (b ? ', ' + (a >= b ? '+' : '') + ((a - b) * 100 / b).toFixed(1) + '%' : '') + ')'; }

  function header() {
    var s;
    if (focus === 0) {
      s = fmt(time[0]) + ' work' + (D.w != null ? ' · ' + fmt(D.w) + ' wall' : '') + ' · ' + steps[0] + ' steps';
      if (isDiff) s += ' · before ' + fmt(bt[0]) + ' / ' + bs[0] + ' steps';
    } else {
      s = S[name[focus]] + ': ' + fmt(time[focus]) + ' total · ' + fmt(selfTime(focus)) + ' self · ' + steps[focus] + ' steps · ' + pct(time[focus]);
      if (isDiff) s += ' · ' + delta(focus);
    }
    if (matched) s += ' · match: ' + fmt(matched.time) + ' (' + pct(matched.time) + ')';
    statsEl.textContent = s;
    crumbEl.innerHTML = '';
    var path = [], n = focus;
    while (true) { path.unshift(n); if (n === 0) break; n = parent[n]; }
    path.forEach(function (p, k) {
      var a = document.createElement('a');
      a.textContent = S[name[p]]; a.href = '#';
      a.onclick = function (e) { e.preventDefault(); zoom(p); };
      if (k) crumbEl.appendChild(document.createTextNode(' › '));
      crumbEl.appendChild(a);
    });
  }

  function draw() {
    var dpr = window.devicePixelRatio || 1;
    W = cv.parentNode.clientWidth;
    var h = (maxDepth + 1) * H;
    cv.style.width = W + 'px'; cv.style.height = h + 'px';
    cv.width = W * dpr; cv.height = h * dpr;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.font = '12px system-ui, -apple-system, Segoe UI, Verdana, sans-serif';
    ctx.textBaseline = 'middle';
    rects = [];
    var x0 = x[focus], span = time[focus] || 1, scale = W / span;
    function box(i, px, pw, faded) {
      var y = h - (depth[i] + 1) * H;
      var dim = matched && !matched.set[i];
      ctx.globalAlpha = faded ? 0.6 : dim ? 0.35 : 1;
      ctx.fillStyle = matched && matched.set[i] ? 'rgb(230,0,230)' : color(i);
      ctx.fillRect(px, y, Math.max(pw - 1, 0.5), H - 1);
      if (pw > 30) {
        var label = S[name[i]], n = Math.floor((pw - 6) / 6.5);
        if (label.length > n) label = n < 3 ? '' : label.slice(0, n - 2) + '..';
        ctx.fillStyle = '#000'; ctx.fillText(label, px + 3, y + H / 2);
      }
      ctx.globalAlpha = 1;
      rects.push([i, px, y, pw]);
    }
    var a = focus;
    while (a !== 0) { a = parent[a]; box(a, 0, W, true); }
    (function walk(i) {
      var px = (x[i] - x0) * scale, pw = time[i] * scale;
      if (pw < 0.3) return;
      box(i, px, pw, false);
      for (var k = i + 1; k < end[i]; k = end[k]) walk(k);
    })(focus);
    header();
  }

  function zoom(i) { if (i !== focus) { history.push(focus); focus = i; draw(); } }
  function back() { if (history.length) { focus = history.pop(); draw(); } }
  function hit(e) {
    var r = cv.getBoundingClientRect(), mx = e.clientX - r.left, my = e.clientY - r.top;
    for (var k = rects.length - 1; k >= 0; k--) { var q = rects[k]; if (mx >= q[1] && mx < q[1] + q[3] && my >= q[2] && my < q[2] + H) return q[0]; }
    return -1;
  }
  cv.addEventListener('click', function (e) { var i = hit(e); if (i >= 0) zoom(i); });
  cv.addEventListener('mousemove', function (e) {
    var i = hit(e);
    if (i < 0) { tip.style.display = 'none'; return; }
    var t = '<b></b><br>' + fmt(time[i]) + ' (' + pct(time[i]) + ') · self ' + fmt(selfTime(i)) + ' · ' + steps[i] + ' steps';
    if (isDiff) t += '<br>' + delta(i);
    tip.innerHTML = t + (det[i] ? '<br><i></i>' : '');
    tip.querySelector('b').textContent = S[name[i]];
    if (det[i]) tip.querySelector('i').textContent = S[det[i]];
    tip.style.display = 'block';
    tip.style.left = Math.min(e.pageX + 12, document.body.scrollWidth - tip.offsetWidth - 4) + 'px';
    tip.style.top = (e.pageY + 14) + 'px';
  });
  cv.addEventListener('mouseleave', function () { tip.style.display = 'none'; });
  document.addEventListener('keydown', function (e) {
    if ((e.ctrlKey || e.metaKey) && e.key === 'f') { e.preventDefault(); searchEl.focus(); searchEl.select(); return; }
    if (document.activeElement === searchEl) { if (e.key === 'Escape') { searchEl.value = ''; search(''); searchEl.blur(); } return; }
    if (e.key === 'Escape' || e.key === 'Backspace') { e.preventDefault(); back(); }
  });
  function search(q) {
    query = q.toLowerCase();
    if (!query) { matched = null; draw(); return; }
    var set = new Uint8Array(N), total = 0;
    (function walk(i, inside) {
      var hitHere = S[name[i]].toLowerCase().indexOf(query) >= 0 || (det[i] && S[det[i]].toLowerCase().indexOf(query) >= 0);
      if (hitHere) { set[i] = 1; if (!inside) total += time[i]; }
      for (var k = i + 1; k < end[i]; k = end[k]) walk(k, inside || hitHere);
    })(0, false);
    matched = { set: set, time: total };
    draw();
  }
  searchEl.addEventListener('input', function () { search(searchEl.value); });
  window.addEventListener('resize', draw);
  draw();
})();
