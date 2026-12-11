//! Small settings file and app folders: `%LOCALAPPDATA%\GeoinfocomDesktop`.

use std::path::PathBuf;

pub fn app_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("GeoinfocomDesktop");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// User choices from the tray menu, plus what we need to put the old wallpaper back.
#[derive(Clone, Debug)]
pub struct Settings {
    pub garland: bool,
    pub taskbar: bool,
    pub aurora: bool,
    pub autostart: bool,
    pub auto_update: bool,
    /// Copy of the user's own wallpaper, and its registry style, restored on exit.
    pub original_wallpaper: String,
    pub original_style: String,
    pub original_tile: String,
    pub saved_original: bool,
    /// False until the first start has set things up (autostart on by default).
    pub initialized: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            garland: true,
            taskbar: true,
            aurora: true,
            autostart: true,
            auto_update: true,
            original_wallpaper: String::new(),
            original_style: String::new(),
            original_tile: String::new(),
            saved_original: false,
            initialized: false,
        }
    }
}

fn path() -> PathBuf {
    app_dir().join("settings.ini")
}

impl Settings {
    pub fn load() -> Settings {
        let mut s = Settings::default();
        let Ok(text) = std::fs::read_to_string(path()) else { return s };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            let b = v == "1";
            match k {
                "garland" => s.garland = b,
                "taskbar" => s.taskbar = b,
                "aurora" => s.aurora = b,
                "autostart" => s.autostart = b,
                "auto_update" => s.auto_update = b,
                "original_wallpaper" => s.original_wallpaper = v.to_string(),
                "original_style" => s.original_style = v.to_string(),
                "original_tile" => s.original_tile = v.to_string(),
                "saved_original" => s.saved_original = b,
                "initialized" => s.initialized = b,
                _ => {}
            }
        }
        s
    }

    pub fn save(&self) {
        let b = |v: bool| if v { "1" } else { "0" };
        let text = format!(
            "garland={}\ntaskbar={}\naurora={}\nautostart={}\nauto_update={}\noriginal_wallpaper={}\noriginal_style={}\noriginal_tile={}\nsaved_original={}\ninitialized={}\n",
            b(self.garland),
            b(self.taskbar),
            b(self.aurora),
            b(self.autostart),
            b(self.auto_update),
            self.original_wallpaper,
            self.original_style,
            self.original_tile,
            b(self.saved_original),
            b(self.initialized),
        );
        let _ = std::fs::write(path(), text);
    }
}
