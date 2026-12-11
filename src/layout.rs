//! Where things go on a screen of a given size (all in physical pixels).

use crate::{countdown, decor};

pub struct Layout {
    /// Countdown widget: top-left corner and pixels per design unit.
    pub countdown_x: i32,
    pub countdown_y: i32,
    pub countdown_scale: f32,
    /// Top garland: pixels per design unit and window height.
    pub garland_scale: f32,
    pub garland_h: u32,
}

/// Height of the top garland's window in design units (wire + swinging bulbs).
pub const GARLAND_H: f32 = 140.0;

impl Layout {
    pub fn new(w: u32, h: u32) -> Layout {
        // Same proportions as the mockup on a 1280x800 screen.
        let ui = (w as f32 / 1280.0).min(h as f32 / 800.0);
        let garland_scale = w as f32 / 1280.0;
        Layout {
            countdown_x: (w as f32 - (countdown::W + 60.0) * ui).round() as i32,
            countdown_y: (92.0 * ui).max(GARLAND_H * 0.55 * garland_scale).round() as i32,
            countdown_scale: ui,
            garland_scale,
            garland_h: (GARLAND_H * garland_scale).ceil() as u32,
        }
    }
}

impl Layout {
    /// First row below the countdown widget.
    pub fn countdown_bottom(&self) -> u32 {
        (self.countdown_y as f32 + countdown::H * self.countdown_scale).ceil() as u32
    }
}

/// The taskbar strip: pixels per design unit for a taskbar of the given height.
pub fn taskbar_scale(taskbar_h: u32) -> f32 {
    (taskbar_h as f32 / 48.0).clamp(0.75, 3.0)
}

/// Strip window rectangle (x, y, w, h) for a taskbar at the bottom.
pub fn taskbar_strip(left: i32, top: i32, width: u32, taskbar_h: u32) -> (i32, i32, u32, u32) {
    let k = taskbar_scale(taskbar_h);
    let h = (decor::STRIP_H * k).ceil() as u32;
    (left, top - (decor::EDGE * k).round() as i32, width, h)
}
