//! Decorations for the taskbar: a soft layer of snow with small icicles on its top edge,
//! and a small string of lights (see `garland::Config::taskbar`).

use crate::render;
use resvg::tiny_skia::{Pixmap, Transform};

/// Height of the strip in design units; the taskbar's top edge is at `EDGE`.
pub const STRIP_H: f32 = 30.0;
pub const EDGE: f32 = 12.0;

/// Snow lying on the taskbar's top edge, `width` design units long.
pub fn snow_svg(width: f32) -> String {
    let mut top = format!("M0 {e}", e = EDGE + 2.0);
    let mut x = 0.0f32;
    let mut i = 0u32;
    // Soft, irregular drifts.
    while x < width {
        let step = 26.0 + ((i * 37) % 23) as f32;
        let h = 4.0 + ((i * 53) % 5) as f32;
        top += &format!(" Q{:.1} {:.1} {:.1} {:.1}", x + step / 2.0, EDGE - h, x + step, EDGE - 1.0 + ((i * 7) % 3) as f32);
        x += step;
        i += 1;
    }
    let mut icicles = String::new();
    let mut x = 18.0f32;
    let mut i = 0u32;
    while x < width - 10.0 {
        let len = 3.0 + ((i * 29) % 7) as f32;
        let w = 1.6 + ((i * 11) % 3) as f32 * 0.5;
        icicles += &format!(
            "<path d=\"M{:.1} {:.1} L{:.1} {:.1} L{:.1} {:.1}Z\" fill=\"#e8f4fc\" fill-opacity=\".85\"/>",
            x - w, EDGE + 2.0, x, EDGE + 2.0 + len, x + w, EDGE + 2.0
        );
        x += 22.0 + ((i * 41) % 31) as f32;
        i += 1;
    }
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{STRIP_H}" viewBox="0 0 {width} {STRIP_H}">
<defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#ffffff"/><stop offset="1" stop-color="#cfe2f0"/></linearGradient></defs>
<path d="{top} L{width} {e2} L{width} {e3} L0 {e3}Z" fill="url(#s)"/>
<path d="{top}" fill="none" stroke="#ffffff" stroke-width="1" stroke-opacity=".9"/>
{icicles}
</svg>"##,
        e2 = EDGE + 2.0,
        e3 = EDGE + 3.0
    )
}

pub fn render_snow(width_px: u32, scale: f32) -> Pixmap {
    let w = width_px as f32 / scale;
    let tree = render::parse(&snow_svg(w));
    render::render(&tree, width_px, (STRIP_H * scale).ceil() as u32, Transform::from_scale(scale, scale))
}
