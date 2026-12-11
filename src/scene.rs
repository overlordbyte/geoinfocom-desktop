//! The winter landscape: sky, three aurora curtains and the foreground
//! (moon, Santa's sleigh, mountains, frozen lake, forest, deer, tree, snowman).
//!
//! Everything except the aurora is static. The aurora only moves in the upper part of
//! the screen, so each frame redraws just that band, at a reduced resolution
//! (the aurora is a soft blur anyway), and Windows scales it up for free.

use crate::render::{self, Fit};
use resvg::tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};

const SKY: &str = include_str!("../assets/scene/sky.svg");
const FRONT: &str = include_str!("../assets/scene/front.svg");
const AURORA: [&str; 3] = [
    include_str!("../assets/scene/aurora_a.svg"),
    include_str!("../assets/scene/aurora_b.svg"),
    include_str!("../assets/scene/aurora_c.svg"),
];

/// The aurora svg files are 1440 design units wide and start 80 units left of the canvas.
const AURORA_X: f32 = -80.0;
/// Bottom edge of the aurora's box in design units: it sways around this line.
const AURORA_BASE: f32 = 520.0;
/// Lowest design row the aurora (with its blur) can reach.
const AURORA_BOTTOM: f32 = 560.0;
/// Width of the reduced-resolution aurora band in pixels.
const BAND_W: f32 = 720.0;

/// One slow, natural sway: `keys` are values at 0%, 50% and 100%, played back and forth.
struct Track {
    period: f32,
    tx: [f32; 3],
    sy: [f32; 3],
    skew_deg: [f32; 3],
    opacity: [f32; 3],
}

const TRACKS: [Track; 3] = [
    Track { period: 26.0, tx: [-30.0, 10.0, 35.0], sy: [0.96, 1.06, 0.98], skew_deg: [-2.0, 1.0, 3.0], opacity: [0.85, 1.0, 0.9] },
    Track { period: 19.0, tx: [40.0, -10.0, -45.0], sy: [1.05, 0.92, 1.1], skew_deg: [0.0, 0.0, 0.0], opacity: [0.6, 1.0, 0.7] },
    Track { period: 13.0, tx: [-20.0, 15.0, 30.0], sy: [1.0, 1.0, 1.0], skew_deg: [0.0, 0.0, 0.0], opacity: [0.35, 0.9, 0.5] },
];

fn key(v: &[f32; 3], p: f32) -> f32 {
    if p < 0.5 {
        v[0] + (v[1] - v[0]) * (p / 0.5)
    } else {
        v[1] + (v[2] - v[1]) * ((p - 0.5) / 0.5)
    }
}

struct Pose {
    tx: f32,
    sy: f32,
    skew: f32,
    opacity: f32,
}

fn pose(track: &Track, t: f32) -> Pose {
    // Eases in and out, then plays backwards (like CSS `alternate`).
    let p = 0.5 - 0.5 * (std::f32::consts::PI * t / track.period).cos();
    Pose {
        tx: key(&track.tx, p),
        sy: key(&track.sy, p),
        skew: key(&track.skew_deg, p).to_radians().tan(),
        opacity: key(&track.opacity, p),
    }
}

pub struct Scene {
    #[cfg_attr(not(windows), allow(dead_code))]
    pub width: u32,
    /// Full-resolution still picture (aurora at rest). Also used as the Windows wallpaper.
    pub still: Pixmap,
    /// Screen rows `0..band_h` move; everything below is always `still`.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub band_h: u32,
    /// The moving band is drawn at this fraction of the screen resolution.
    pub band_scale: f32,
    band_fit: Fit,
    sky: Pixmap,
    aurora: Vec<Pixmap>,
    /// Full-resolution stars and foreground for rows `0..band_h`, drawn over the moving
    /// aurora (premultiplied, transparent where the sky shows through).
    pub front_band: Pixmap,
}

impl Scene {
    /// `min_band_h`: the moving band covers at least this many rows (e.g. down to the
    /// bottom of the countdown, which is drawn into the same layer).
    pub fn new(width: u32, height: u32, min_band_h: u32) -> Scene {
        let fit = Fit::cover(width, height);
        let band_h = ((fit.oy + AURORA_BOTTOM * fit.scale).ceil().max(1.0) as u32)
            .max(min_band_h)
            .min(height);

        // The sky and the aurora are soft gradients and blurs: drawing them at a reduced
        // resolution and letting Windows scale them up looks the same and costs far less.
        let band_scale = (BAND_W / width as f32).min(1.0);
        let bw = ((width as f32 * band_scale).round() as u32).max(1);
        let bh = ((band_h as f32 * band_scale).round() as u32).max(1);
        let band_fit = Fit {
            scale: fit.scale * band_scale,
            ox: fit.ox * band_scale,
            oy: fit.oy * band_scale,
        };

        // The stars stay sharp: they go with the full-resolution foreground layer,
        // while the soft sky gradient goes with the reduced-resolution aurora.
        let stars_at = SKY.find("<g fill=\"#ffffff\">").unwrap_or(SKY.len() - "</svg>".len());
        let sky_tree = render::parse(&format!("{}</svg>", &SKY[..stars_at]));
        let defs_end = SKY.find("</defs>").map(|i| i + "</defs>".len()).unwrap_or(0);
        let stars_tree = render::parse(&format!("{}{}", &SKY[..defs_end], &SKY[stars_at..]));
        let front_tree = render::parse(FRONT);
        let aurora_trees: Vec<_> = AURORA.iter().map(|s| render::parse(s)).collect();

        // Full-resolution still.
        let mut still = render::render(&sky_tree, width, height, fit.transform());
        for (i, tree) in aurora_trees.iter().enumerate() {
            let layer = render_aurora(tree, fit.scale);
            draw_aurora(&mut still, &layer, &fit, &pose(&TRACKS[i], 0.0));
        }
        let mut front_full = render::render(&stars_tree, width, height, fit.transform());
        resvg::render(&front_tree, fit.transform(), &mut front_full.as_mut());
        render::blit(&mut still, &front_full, 0, 0, 1.0);
        let front_band = front_full
            .clone_rect(resvg::tiny_skia::IntRect::from_xywh(0, 0, width, band_h).unwrap())
            .unwrap();

        Scene {
            width,
            still,
            band_h,
            band_scale,
            band_fit,
            sky: render::render(&sky_tree, bw, bh, band_fit.transform()),
            aurora: aurora_trees
                .iter()
                .map(|t| render_aurora(t, band_fit.scale))
                .collect(),
            front_band,
        }
    }

    /// Draws the sky and the aurora at time `t` (seconds) into `out` (sized `band_size()`,
    /// i.e. reduced resolution). `front_band` goes on top after scaling up.
    pub fn draw_band(&self, t: f32, out: &mut Pixmap) {
        out.as_mut().data_mut().copy_from_slice(self.sky.data());
        for (i, layer) in self.aurora.iter().enumerate() {
            draw_aurora(out, layer, &self.band_fit, &pose(&TRACKS[i], t));
        }
    }

    pub fn band_size(&self) -> (u32, u32) {
        (self.sky.width(), self.sky.height())
    }
}

fn render_aurora(tree: &resvg::usvg::Tree, scale: f32) -> Pixmap {
    let w = (1440.0 * scale).ceil() as u32;
    let h = (AURORA_BOTTOM * scale).ceil() as u32 + 1;
    render::render(tree, w, h, Transform::from_scale(scale, scale))
}

fn draw_aurora(dst: &mut Pixmap, layer: &Pixmap, fit: &Fit, pose: &Pose) {
    let s = fit.scale;
    let cx = layer.width() as f32 / 2.0;
    let cy = AURORA_BASE * s;
    let ts = Transform::from_translate(fit.ox + (AURORA_X + pose.tx) * s, fit.oy)
        .pre_translate(cx, cy)
        .pre_concat(Transform::from_row(1.0, 0.0, pose.skew, 1.0, 0.0, 0.0))
        .pre_scale(1.0, pose.sy)
        .pre_translate(-cx, -cy);
    let paint = PixmapPaint {
        opacity: pose.opacity,
        quality: FilterQuality::Bilinear,
        ..Default::default()
    };
    dst.draw_pixmap(0, 0, layer.as_ref(), &paint, ts, None);
}
