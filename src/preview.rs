//! `geoinfocom-desktop --preview out.png [WIDTHxHEIGHT]` renders one complete frame
//! (wallpaper, aurora, countdown, garlands, taskbar snow) to a PNG, on any OS.
//! Used to check the look without a Windows desktop.

use crate::garland::{Config, Garland};
use crate::layout::{self, Layout};
use crate::scene::Scene;
use crate::{countdown, decor, render};
use resvg::tiny_skia::{FilterQuality, Paint, Pixmap, PixmapPaint, Rect, Transform};

pub fn run(out: &str, w: u32, h: u32) -> Result<(), String> {
    let lay = Layout::new(w, h);
    let scene = Scene::new(w, h, lay.countdown_bottom());
    let mut frame = scene.still.clone();

    // Moving aurora band, scaled back up like Windows does.
    let (bw, bh) = scene.band_size();
    let mut band = Pixmap::new(bw, bh).unwrap();
    scene.draw_band(7.0, &mut band);
    let k = 1.0 / scene.band_scale;
    frame.draw_pixmap(
        0,
        0,
        band.as_ref(),
        &PixmapPaint { quality: FilterQuality::Bicubic, ..Default::default() },
        Transform::from_scale(k, k),
        None,
    );
    render::blit(&mut frame, &scene.front_band, 0, 0, 1.0);

    let now = countdown::now_local();
    let widget = countdown::render(&countdown::moment(now), lay.countdown_scale);
    render::blit(&mut frame, &widget, lay.countdown_x, lay.countdown_y, 1.0);

    // Top garland after it has settled for a few seconds in the breeze.
    let mut g = Garland::new(Config::top(w as f32 / lay.garland_scale));
    for _ in 0..150 {
        g.step();
    }
    g.draw(&mut frame, lay.garland_scale, 0.0);

    // A dark taskbar with snow and lights.
    let tb_h = (48.0 * (h as f32 / 1080.0).max(1.0)).round() as u32;
    let tb_top = h - tb_h;
    let mut bar = Paint::default();
    bar.set_color_rgba8(10, 22, 36, 240);
    frame.fill_rect(Rect::from_xywh(0.0, tb_top as f32, w as f32, tb_h as f32).unwrap(), &bar, Transform::identity(), None);
    let (sx, sy, sw, _sh) = layout::taskbar_strip(0, tb_top as i32, w, tb_h);
    let ks = layout::taskbar_scale(tb_h);
    let snow = decor::render_snow(sw, ks);
    render::blit(&mut frame, &snow, sx, sy, 1.0);
    let mut tg = Garland::new(Config::taskbar(sw as f32 / ks));
    for _ in 0..150 {
        tg.step();
    }
    let mut strip = Pixmap::new(sw, (decor::STRIP_H * ks).ceil() as u32).unwrap();
    tg.draw(&mut strip, ks, 0.0);
    render::blit(&mut frame, &strip, sx, sy, 1.0);

    frame.save_png(out).map_err(|e| e.to_string())
}

/// `--bench WxH`: average cost of one aurora frame and one garland frame.
pub fn bench(w: u32, h: u32) {
    use std::time::Instant;
    let lay = Layout::new(w, h);
    let t0 = Instant::now();
    let scene = Scene::new(w, h, lay.countdown_bottom());
    println!("scene build: {:?}", t0.elapsed());
    let (bw, bh) = scene.band_size();
    let mut band = Pixmap::new(bw, bh).unwrap();
    let t0 = Instant::now();
    for i in 0..30 {
        scene.draw_band(i as f32 * 0.1, &mut band);
    }
    println!("aurora band {bw}x{bh}: {:?}/frame", t0.elapsed() / 30);
    let mut g = Garland::new(Config::top(w as f32 / lay.garland_scale));
    let mut pm = Pixmap::new(w, lay.garland_h).unwrap();
    let t0 = Instant::now();
    for _ in 0..30 {
        g.step();
        g.step();
        pm.fill(resvg::tiny_skia::Color::TRANSPARENT);
        g.draw(&mut pm, lay.garland_scale, 0.0);
    }
    println!("garland {w}x{}: {:?}/frame", lay.garland_h, t0.elapsed() / 30);
}
