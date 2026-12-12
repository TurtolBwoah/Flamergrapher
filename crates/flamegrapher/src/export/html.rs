use flamegraph_format::Profile;

use super::xml_escape;

const VIEWER_JS: &str = include_str!("../../assets/viewer.js");

/// A single self-contained interactive page (no network access needed).
pub fn render(p: &Profile) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>{title} — Flamegrapher</title>
<style>
:root{{color-scheme:light dark}}
body{{margin:0;font:13px system-ui,-apple-system,"Segoe UI",sans-serif;background:#f6f6f2;color:#222}}
@media (prefers-color-scheme:dark){{body{{background:#1d1d1f;color:#ddd}}#fg-crumbs a{{color:#8ab4ff}}#fg-tip{{background:#2b2b2e;border-color:#555}}}}
header{{padding:10px 14px 6px}}
#fg-title{{font-size:18px;font-weight:600;margin:0 0 4px}}
#fg-stats{{opacity:.85}}
#fg-bar{{display:flex;gap:10px;align-items:center;margin-top:6px}}
#fg-crumbs{{flex:1;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}}
#fg-crumbs a{{color:#1558b0;text-decoration:none}}
#fg-search{{width:220px;padding:3px 6px}}
main{{padding:0 14px 14px}}
#fg-canvas{{display:block;cursor:pointer}}
#fg-tip{{position:absolute;display:none;pointer-events:none;background:#fff;border:1px solid #bbb;border-radius:4px;padding:6px 8px;max-width:520px;box-shadow:0 2px 8px rgba(0,0,0,.2);word-break:break-all}}
</style></head><body>
<header><h1 id="fg-title"></h1><div id="fg-stats"></div>
<div id="fg-bar"><div id="fg-crumbs"></div><input id="fg-search" placeholder="Search (Ctrl+F)"></div></header>
<main><canvas id="fg-canvas"></canvas></main><div id="fg-tip"></div>
<script id="fg-data" type="application/json">{data}</script>
<script>{js}</script>
</body></html>
"#,
        title = xml_escape(&p.title),
        data = super::data_blob(p),
        js = VIEWER_JS
    )
}
