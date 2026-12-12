use std::fmt::Write;

use flamegraph_format::Profile;

use super::{xml_escape, Options};
use crate::{color, layout};

const PAD: f64 = 10.0;
const FRAME: f64 = 17.0;
const TOP: f64 = 50.0;
const BOTTOM: f64 = 34.0;

const SCRIPT: &str = r#"(function(){var svg=document.documentElement,W=+svg.getAttribute('data-width'),P=10;
var D=JSON.parse(document.getElementById('fg-data').textContent),S=D.s,F=D.f,T=F[0][1];
var gs=Array.prototype.slice.call(document.getElementById('frames').children);
var det=document.getElementById('details'),reset=document.getElementById('reset');
function fmt(ns){var us=ns/1e3;if(us<1e3)return(ns/1e3).toFixed(1)+' µs';if(us<1e4)return(ns/1e6).toFixed(1)+' ms';if(us<1e6)return Math.floor(us/1e3)+' ms';if(us<6e7)return(ns/1e9).toFixed(2)+' s';var m=Math.floor(us/6e7),s=Math.floor(us/1e6)%60;return m+'m'+(s<10?'0':'')+s+'s';}
function info(i){var f=F[i];return S[f[3]]+': '+fmt(f[1])+', '+(100*f[1]/T).toFixed(1)+'% ('+f[5]+' steps)'+(f[4]?' | '+S[f[4]]:'');}
function fit(g,w,i){var t=g.lastChild,n=Math.floor((w-6)/7),nm=S[F[i][3]];t.textContent=n<3?'':(nm.length<=n?nm:nm.substring(0,n-2)+'..');}
function show(x0,x1,dep){var sc=(W-2*P)/(x1-x0);gs.forEach(function(g,i){var f=F[i],x=f[0],w=f[1],d=f[2],r=g.firstChild;
var vis=d<dep?(x<=x0&&x+w>=x1):(x>=x0&&x+w<=x1);if(!vis){g.style.display='none';return;}g.style.display='';
var px=d<dep?P:P+(x-x0)*sc,pw=d<dep?W-2*P:w*sc;r.setAttribute('x',px);r.setAttribute('width',Math.max(0,pw-1));g.lastChild.setAttribute('x',px+3);g.style.opacity=d<dep?0.6:1;fit(g,pw,i);});}
gs.forEach(function(g,i){g.addEventListener('mouseover',function(){det.textContent=info(i);});g.addEventListener('mouseout',function(){det.textContent=' ';});
g.addEventListener('click',function(){var f=F[i];show(f[0],f[0]+f[1],f[2]);reset.style.display='';});});
reset.addEventListener('click',function(){show(0,T,0);reset.style.display='none';});})();"#;

/// A compact interactive SVG: frames narrower than `min_width` px are left out,
/// frame data is embedded once as JSON, and a small script zooms on click.
pub fn render(p: &Profile, o: &Options) -> String {
    let w = f64::from(o.width.max(200));
    let total = p.total_time().max(1) as f64;
    let xs = layout::offsets(p, false);
    let nodes = layout::visible(p, w - 2.0 * PAD, o.min_width);
    let max_depth = nodes.iter().map(|&i| p.nodes[i].depth).max().unwrap_or(0) as f64;
    let h = TOP + (max_depth + 1.0) * FRAME + BOTTOM;
    let scale = (w - 2.0 * PAD) / total;

    // Only the strings the kept frames use, re-indexed.
    let mut remap = vec![u32::MAX; p.strings.len()];
    let mut strings: Vec<&str> = Vec::new();
    let mut idx = |s: u32| -> u32 {
        if remap[s as usize] == u32::MAX {
            remap[s as usize] = strings.len() as u32;
            strings.push(p.str(s));
        }
        remap[s as usize]
    };
    idx(0);

    let mut frames = String::with_capacity(nodes.len() * 120);
    let mut data = String::with_capacity(nodes.len() * 40);
    for (k, &i) in nodes.iter().enumerate() {
        let n = &p.nodes[i];
        let px = PAD + xs[i] as f64 * scale;
        let pw = n.time as f64 * scale;
        let y = h - BOTTOM - f64::from(n.depth + 1) * FRAME;
        let fill = if i == 0 {
            color::ROOT
        } else if p.is_diff {
            color::diff(n.before_time, n.time)
        } else {
            color::frame(p.name(i), p.category_name(n.category))
        };
        let label = layout::fit_label(p.name(i), pw, 7.0);
        let _ = writeln!(
            frames,
            "<g><rect x=\"{px:.1}\" y=\"{y}\" width=\"{:.1}\" height=\"16\" rx=\"2\" fill=\"{}\"/><text x=\"{:.1}\" y=\"{}\">{}</text></g>",
            (pw - 1.0).max(0.0),
            fill.css(),
            px + 3.0,
            y + FRAME - 5.0,
            xml_escape(&label)
        );
        let (ni, di) = (idx(n.name), idx(n.detail));
        let _ = write!(data, "{}[{},{},{},{},{},{}]", if k == 0 { "" } else { "," }, xs[i], n.time, n.depth, ni, di, n.steps);
    }
    let strings_json = serde_json::to_string(&strings).unwrap_or_else(|_| "[]".into());
    let blob = format!("{{\"s\":{strings_json},\"f\":[{data}]}}").replace("]]>", "]]]]><![CDATA[>");
    let mut sub = layout::summary(p);
    if p.nodes.len() > nodes.len() {
        sub += &format!(" · {} tiny frames hidden (< {} px)", p.nodes.len() - nodes.len(), o.min_width);
    }
    format!(
        r##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" data-width="{w}">
<defs><linearGradient id="bg" x1="0" y1="0" x2="0" y2="1"><stop offset="5%" stop-color="#eeeeee"/><stop offset="95%" stop-color="#eeeeb0"/></linearGradient></defs>
<style>text{{font:12px Verdana,'DejaVu Sans',sans-serif;fill:#000}}#frames g{{cursor:pointer}}#frames g:hover rect{{stroke:#000;stroke-width:.5}}#frames text{{pointer-events:none}}#reset{{cursor:pointer}}</style>
<rect width="100%" height="100%" fill="url(#bg)"/>
<text x="{cx}" y="24" text-anchor="middle" style="font-size:17px">{title}</text>
<text x="{cx}" y="40" text-anchor="middle" style="fill:#555">{sub}. Click a frame to zoom.</text>
<text id="reset" x="10" y="24" style="display:none">Reset zoom</text>
<text id="details" x="10" y="{dy}"> </text>
<g id="frames">
{frames}</g>
<script type="application/json" id="fg-data"><![CDATA[{blob}]]></script>
<script type="text/ecmascript"><![CDATA[{SCRIPT}]]></script>
</svg>
"##,
        cx = w / 2.0,
        title = xml_escape(&p.title),
        sub = xml_escape(&sub),
        dy = h - 12.0,
    )
}
