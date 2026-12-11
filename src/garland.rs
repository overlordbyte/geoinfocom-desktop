//! A string of Christmas lights with real physics.
//!
//! The wire is a chain of points (Verlet integration with fixed segment lengths) hanging
//! between anchors. Every bulb is a small pendulum attached to a point of the wire.
//! A gentle, gusty breeze moves both, and the mouse cursor pushes them when it passes by.

use resvg::tiny_skia::{
    Color, FillRule, FilterQuality, GradientStop, LineCap, LineJoin, Paint, PathBuilder, Pixmap,
    PixmapPaint, Point, RadialGradient, Rect, SpreadMode, Stroke, Transform,
};
use std::cell::RefCell;

/// Bulb colours: (bulb, glow).
const COLORS: [(u32, u32); 4] = [
    (0xff5d73, 0xff5d73),
    (0xffd166, 0xffd166),
    (0x4cc9f0, 0x4cc9f0),
    (0x7ee8cf, 0x7ee8cf),
];

#[derive(Clone, Copy)]
pub struct Config {
    /// Width covered by the garland, in design units.
    pub width: f32,
    /// Number of hanging swags between anchors.
    pub swags: usize,
    /// Wire segments per swag.
    pub segments: usize,
    /// How far the middle of a swag hangs below its anchors (design units).
    pub sag: f32,
    /// Height of the anchors (design units).
    pub anchor_y: f32,
    /// Bulbs per swag.
    pub bulbs_per_swag: usize,
    /// 1.0 = the size used on the top of the screen.
    pub bulb_size: f32,
    /// Strength of the breeze.
    pub wind: f32,
}

impl Config {
    /// The big garland across the top of the screen.
    pub fn top(width: f32) -> Config {
        let swags = ((width / 427.0).round() as usize).max(2);
        Config {
            width,
            swags,
            segments: 20,
            sag: 28.0,
            anchor_y: 8.0,
            bulbs_per_swag: 11,
            bulb_size: 1.0,
            wind: 1.0,
        }
    }

    /// The small garland along the top edge of the taskbar.
    pub fn taskbar(width: f32) -> Config {
        let swags = ((width / 190.0).round() as usize).max(3);
        Config {
            width,
            swags,
            segments: 10,
            sag: 6.0,
            anchor_y: 3.0,
            bulbs_per_swag: 6,
            bulb_size: 0.6,
            wind: 0.7,
        }
    }
}

struct Node {
    x: f32,
    y: f32,
    px: f32,
    py: f32,
    vx: f32,
    prev_vx: f32,
    fixed: bool,
}

struct Bulb {
    node: usize,
    angle: f32,
    vel: f32,
    color: usize,
}

pub struct Garland {
    cfg: Config,
    /// All swags' nodes in one list; swag `s` uses `s * (segments + 1) ..`.
    nodes: Vec<Node>,
    rest: f32,
    bulbs: Vec<Bulb>,
    t: f32,
    #[cfg_attr(not(windows), allow(dead_code))]
    mouse: Option<(f32, f32)>,
    sprites: RefCell<Option<(f32, Vec<Pixmap>)>>,
}

impl Garland {
    pub fn new(cfg: Config) -> Garland {
        let span = cfg.width / cfg.swags as f32;
        let seg = cfg.segments;
        // Wire length of a parabolic swag with this sag.
        let length = span + 8.0 * cfg.sag * cfg.sag / (3.0 * span);
        let mut nodes = Vec::new();
        let mut bulbs = Vec::new();
        for s in 0..cfg.swags {
            let base = nodes.len();
            for i in 0..=seg {
                let t = i as f32 / seg as f32;
                let x = s as f32 * span + t * span;
                let y = cfg.anchor_y + 4.0 * cfg.sag * t * (1.0 - t);
                nodes.push(Node { x, y, px: x, py: y, vx: 0.0, prev_vx: 0.0, fixed: i == 0 || i == seg });
            }
            let n = cfg.bulbs_per_swag;
            for k in 0..n {
                let i = 1 + ((k as f32) * (seg as f32 - 2.0) / (n as f32 - 1.0).max(1.0)).round() as usize;
                bulbs.push(Bulb { node: base + i.min(seg - 1), angle: 0.0, vel: 0.0, color: (s * n + k) % COLORS.len() });
            }
        }
        Garland { cfg, nodes, rest: length / seg as f32, bulbs, t: 0.0, mouse: None, sprites: RefCell::new(None) }
    }

    fn wind_at(&self, x: f32) -> f32 {
        let t = self.t;
        let gust = 0.55 + 0.45 * (t * 0.21).sin() * (t * 0.077 + 1.3).sin();
        let base = (t * 0.9 + x * 0.006).sin()
            + 0.55 * (t * 2.3 + x * 0.017).sin()
            + 0.25 * (t * 4.1 + x * 0.031).sin();
        self.cfg.wind * 0.028 * gust * base
    }

    /// Feeds the cursor position (design units, relative to the garland), or `None` when
    /// the cursor is far away.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn pointer(&mut self, pos: Option<(f32, f32)>) {
        let Some((mx, my)) = pos else {
            self.mouse = None;
            return;
        };
        if let Some((lx, ly)) = self.mouse {
            let (vx, vy) = (mx - lx, my - ly);
            if vx != 0.0 || vy != 0.0 {
                let reach = 26.0 * self.cfg.bulb_size.max(0.6);
                for nd in self.nodes.iter_mut().filter(|n| !n.fixed) {
                    let (dx, dy) = (nd.x - mx, nd.y - my);
                    let d = (dx * dx + dy * dy).sqrt();
                    if d < reach {
                        let f = 1.0 - d / reach;
                        nd.px -= (vx * 0.18 * f).clamp(-6.0, 6.0);
                        nd.py -= (vy * 0.18 * f).clamp(-6.0, 6.0);
                    }
                }
                let len = 18.0 * self.cfg.bulb_size;
                let hit = 20.0 * self.cfg.bulb_size.max(0.6);
                for b in &mut self.bulbs {
                    let nd = &self.nodes[b.node];
                    let (bx, by) = (nd.x + b.angle.sin() * len, nd.y + b.angle.cos() * len);
                    let (dx, dy) = (mx - bx, my - by);
                    if dx * dx + dy * dy < hit * hit {
                        b.vel += (vx * 0.006 / self.cfg.bulb_size.max(0.5)).clamp(-0.12, 0.12);
                    }
                }
            }
        }
        self.mouse = Some((mx, my));
    }

    /// Advances the simulation by one tick (about 1/30 s).
    pub fn step(&mut self) {
        self.t += 0.033;
        const GRAVITY: f32 = 0.32;
        for i in 0..self.nodes.len() {
            if self.nodes[i].fixed {
                continue;
            }
            let w = self.wind_at(self.nodes[i].x);
            let nd = &mut self.nodes[i];
            let vx = (nd.x - nd.px) * 0.982;
            let vy = (nd.y - nd.py) * 0.982;
            nd.px = nd.x;
            nd.py = nd.y;
            nd.x += vx + w;
            nd.y += vy + GRAVITY * self.cfg.sag.min(28.0) / 28.0 + w * 0.25;
            nd.prev_vx = nd.vx;
            nd.vx = vx;
        }
        let per = self.cfg.segments + 1;
        for _ in 0..10 {
            for s in 0..self.cfg.swags {
                for i in s * per..s * per + self.cfg.segments {
                    let (a, b) = (&self.nodes[i], &self.nodes[i + 1]);
                    let (dx, dy) = (b.x - a.x, b.y - a.y);
                    let d = (dx * dx + dy * dy).sqrt().max(1e-4);
                    let diff = (d - self.rest) / d * 0.5;
                    let (ox, oy) = (dx * diff, dy * diff);
                    if !self.nodes[i].fixed {
                        self.nodes[i].x += ox;
                        self.nodes[i].y += oy;
                    }
                    if !self.nodes[i + 1].fixed {
                        self.nodes[i + 1].x -= ox;
                        self.nodes[i + 1].y -= oy;
                    }
                }
            }
        }
        for bi in 0..self.bulbs.len() {
            let nd = &self.nodes[self.bulbs[bi].node];
            let acc = nd.vx - nd.prev_vx;
            let w = self.wind_at(nd.x);
            let b = &mut self.bulbs[bi];
            b.vel += -0.03 * b.angle.sin() - 0.05 * acc + w * 0.06;
            b.vel *= 0.965;
            b.angle += b.vel;
            if b.angle.abs() > 1.2 {
                b.angle = 1.2f32.copysign(b.angle);
                b.vel *= -0.4;
            }
        }
    }

    /// Draws the garland into `pm`, mapping design units with `scale` (pixels per unit).
    pub fn draw(&self, pm: &mut Pixmap, scale: f32, offset_y: f32) {
        let base = Transform::from_row(scale, 0.0, 0.0, scale, 0.0, offset_y);
        let per = self.cfg.segments + 1;
        let thick = (self.cfg.bulb_size * 3.0).max(1.6);

        // Wire: a smooth curve through the nodes of each swag.
        let mut pb = PathBuilder::new();
        for s in 0..self.cfg.swags {
            let ns = &self.nodes[s * per..(s + 1) * per];
            pb.move_to(ns[0].x, ns[0].y);
            for i in 1..ns.len() - 1 {
                let (mx, my) = ((ns[i].x + ns[i + 1].x) / 2.0, (ns[i].y + ns[i + 1].y) / 2.0);
                pb.quad_to(ns[i].x, ns[i].y, mx, my);
            }
            let last = &ns[ns.len() - 1];
            pb.line_to(last.x, last.y);
        }
        if let Some(path) = pb.finish() {
            let mut stroke = Stroke { width: thick, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
            pm.stroke_path(&path, &paint(0x183a2c, 1.0), &stroke, base, None);
            stroke.width = thick / 3.0;
            pm.stroke_path(&path, &paint(0x2c5a44, 0.7), &stroke, base, None);
        }

        // Bulbs: each colour is drawn once into a small sprite, then placed and rotated.
        let px = scale * self.cfg.bulb_size;
        let mut cache = self.sprites.borrow_mut();
        if cache.as_ref().map(|(k, _)| *k) != Some(px) {
            *cache = Some((px, COLORS.iter().map(|c| bulb_sprite(*c, px)).collect()));
        }
        let sprites = &cache.as_ref().unwrap().1;
        let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() };
        for b in &self.bulbs {
            let nd = &self.nodes[b.node];
            let ts = base
                .pre_translate(nd.x, nd.y - 2.0)
                .pre_rotate(b.angle.to_degrees())
                .pre_scale(1.0 / scale, 1.0 / scale)
                .pre_translate(-SPRITE_OX * px - 1.0, -SPRITE_OY * px - 1.0);
            pm.draw_pixmap(0, 0, sprites[b.color].as_ref(), &paint, ts, None);
        }
    }
}

/// Bulb sprite box in bulb units: x in -18..18, y in -1..35 (the socket hangs at 0,0).
const SPRITE_OX: f32 = 18.0;
const SPRITE_OY: f32 = 1.0;
const SPRITE_W: f32 = 36.0;
const SPRITE_H: f32 = 36.0;

/// One bulb with its glow, cord and socket, `px` pixels per bulb unit, 1 px margin.
fn bulb_sprite((color, glow): (u32, u32), px: f32) -> Pixmap {
    let w = (SPRITE_W * px).ceil() as u32 + 2;
    let h = (SPRITE_H * px).ceil() as u32 + 2;
    let mut pm = Pixmap::new(w, h).unwrap();
    let ts = Transform::from_translate(SPRITE_OX * px + 1.0, SPRITE_OY * px + 1.0).pre_scale(px, px);
    // Glow.
    if let Some(shader) = RadialGradient::new(
        Point::from_xy(0.0, 17.0),
        0.0,
        Point::from_xy(0.0, 17.0),
        18.0,
        vec![
            GradientStop::new(0.0, rgba(glow, 0.55)),
            GradientStop::new(1.0, rgba(glow, 0.0)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    ) {
        let p = Paint { shader, anti_alias: true, ..Default::default() };
        if let Some(r) = Rect::from_xywh(-18.0, -1.0, 36.0, 36.0) {
            pm.fill_rect(r, &p, ts, None);
        }
    }
    // Cord and socket.
    if let Some(r) = Rect::from_xywh(-0.75, 0.0, 1.5, 4.0) {
        pm.fill_rect(r, &paint(0x183a2c, 1.0), ts, None);
    }
    if let Some(r) = Rect::from_xywh(-3.0, 4.0, 6.0, 5.0) {
        pm.fill_rect(r, &paint(0x2a3a2f, 1.0), ts, None);
    }
    // Bulb: a slightly pointed oval.
    let mut pb = PathBuilder::new();
    pb.move_to(0.0, 8.5);
    pb.cubic_to(4.5, 8.5, 6.2, 13.0, 6.0, 17.5);
    pb.cubic_to(5.8, 22.5, 3.2, 26.0, 0.0, 26.0);
    pb.cubic_to(-3.2, 26.0, -5.8, 22.5, -6.0, 17.5);
    pb.cubic_to(-6.2, 13.0, -4.5, 8.5, 0.0, 8.5);
    pb.close();
    if let Some(path) = pb.finish() {
        pm.fill_path(&path, &paint(color, 1.0), FillRule::Winding, ts, None);
    }
    // Highlight.
    let mut pb = PathBuilder::new();
    pb.push_oval(Rect::from_xywh(-3.6, 11.5, 2.4, 6.0).unwrap());
    if let Some(path) = pb.finish() {
        pm.fill_path(&path, &paint(0xffffff, 0.45), FillRule::Winding, ts, None);
    }
    pm
}

fn rgba(hex: u32, a: f32) -> Color {
    Color::from_rgba8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, (a * 255.0) as u8)
}

fn paint(hex: u32, a: f32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(rgba(hex, a));
    p.anti_alias = true;
    p
}
