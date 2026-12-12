use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use flamegraph_format::Profile;
use tiny_skia::{Color, Paint, Pixmap, Rect, Transform};

use super::Options;
use crate::{color, layout};

const PAD: f32 = 10.0;
const FRAME: f32 = 17.0;
const TOP: f32 = 56.0;
const BOTTOM: f32 = 12.0;

/// A static PNG of the whole graph (light theme).
pub fn render(p: &Profile, o: &Options) -> Result<Vec<u8>, String> {
    let w = o.width.max(200) as f32;
    let total = p.total_time().max(1) as f64;
    let xs = layout::offsets(p, false);
    let nodes = layout::visible(p, f64::from(w - 2.0 * PAD), o.min_width);
    let max_depth = nodes.iter().map(|&i| p.nodes[i].depth).max().unwrap_or(0) as f32;
    let h = TOP + (max_depth + 1.0) * FRAME + BOTTOM;
    let mut pix = Pixmap::new(w as u32, h as u32).ok_or("image too large")?;
    pix.fill(Color::from_rgba8(246, 246, 238, 255));
    let font = FontRef::try_from_slice(epaint_default_fonts::UBUNTU_LIGHT).map_err(|e| e.to_string())?;

    let scale = f64::from(w - 2.0 * PAD) / total;
    let mut paint = Paint::default();
    for &i in &nodes {
        let n = &p.nodes[i];
        let px = PAD + (xs[i] as f64 * scale) as f32;
        let pw = (n.time as f64 * scale) as f32;
        let y = h - BOTTOM - (n.depth as f32 + 1.0) * FRAME;
        let c = if i == 0 {
            color::ROOT
        } else if p.is_diff {
            color::diff(n.before_time, n.time)
        } else {
            color::frame(p.name(i), p.category_name(n.category))
        };
        paint.set_color_rgba8(c.0, c.1, c.2, 255);
        if let Some(r) = Rect::from_xywh(px, y, (pw - 1.0).max(0.5), FRAME - 1.0) {
            pix.fill_rect(r, &paint, Transform::identity(), None);
        }
        let label = layout::fit_label(p.name(i), f64::from(pw), 6.5);
        if !label.is_empty() {
            text(&mut pix, &font, &label, px + 3.0, y + FRAME - 5.0, 12.0);
        }
    }
    let title = if p.title.is_empty() { "Flame graph" } else { &p.title };
    text(&mut pix, &font, title, PAD, 24.0, 18.0);
    text(&mut pix, &font, &layout::summary(p), PAD, 44.0, 13.0);
    pix.encode_png().map_err(|e| e.to_string())
}

/// Draws dark text with its baseline at `y`.
fn text(pix: &mut Pixmap, font: &FontRef<'_>, s: &str, x: f32, y: f32, size: f32) {
    let sf = font.as_scaled(PxScale::from(size));
    let (pw, ph) = (pix.width() as i32, pix.height() as i32);
    let data = pix.data_mut();
    let mut caret = x;
    let mut prev = None;
    for ch in s.chars() {
        let id = sf.glyph_id(ch);
        if let Some(pr) = prev {
            caret += sf.kern(pr, id);
        }
        let g = id.with_scale_and_position(PxScale::from(size), ab_glyph::point(caret, y));
        caret += sf.h_advance(id);
        prev = Some(id);
        let Some(outline) = font.outline_glyph(g) else { continue };
        let b = outline.px_bounds();
        outline.draw(|gx, gy, cov| {
            let (px, py) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
            if px < 0 || py < 0 || px >= pw || py >= ph {
                return;
            }
            let o = ((py * pw + px) * 4) as usize;
            let a = cov.clamp(0.0, 1.0) * 0.9;
            for c in &mut data[o..o + 3] {
                *c = (f32::from(*c) * (1.0 - a) + 20.0 * a) as u8;
            }
        });
    }
}
