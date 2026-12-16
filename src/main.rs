//! Geoinfocom Desktop: a calm, natural New Year desktop for Windows.
//!
//! * a winter landscape wallpaper with a slowly moving aurora (behind the desktop icons);
//! * "Yangi yilgacha N KUN qoldi" with the Geoinfocom signature;
//! * a string of lights across the top of the screen that sways in a breeze and reacts
//!   to the mouse, and snow with small lights on the taskbar (both click-through);
//! * a tray icon, start with Windows, and automatic updates from GitHub releases.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod countdown;
mod decor;
mod garland;
mod layout;
mod preview;
mod render;
mod scene;

#[cfg(windows)]
mod platform;
#[cfg(windows)]
mod settings;
#[cfg(windows)]
mod updater;

pub const APP_NAME: &str = "Geoinfocom Desktop";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--preview") {
        let out = args.get(i + 1).map(String::as_str).unwrap_or("preview.png");
        let (w, h) = args
            .get(i + 2)
            .and_then(|s| s.split_once('x'))
            .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))
            .unwrap_or((1920, 1080));
        if let Err(e) = preview::run(out, w, h) {
            eprintln!("preview: {e}");
            std::process::exit(1);
        }
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--bench") {
        let (w, h) = args
            .get(i + 1)
            .and_then(|s| s.split_once('x'))
            .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))
            .unwrap_or((1920, 1080));
        preview::bench(w, h);
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--lights") {
        let out = args.get(i + 1).map(String::as_str).unwrap_or("lights.png");
        if let Err(e) = preview::lights_sheet(out) {
            eprintln!("lights: {e}");
            std::process::exit(1);
        }
        return;
    }
    if args.iter().any(|a| a == "--version") {
        println!("{APP_NAME} {VERSION}");
        return;
    }
    #[cfg(windows)]
    platform::run(&args);
    #[cfg(not(windows))]
    eprintln!("{APP_NAME} faqat Windows uchun. Ko'rinishni tekshirish: --preview out.png 1920x1080");
}
