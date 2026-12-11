//! Everything that talks to Windows: windows, the wallpaper, the tray icon, autostart.
//!
//! Layers, from back to front:
//! 1. **Wallpaper**: the still landscape with the countdown, set as the Windows wallpaper.
//!    It is what shows when the live layer cannot run, and on every other monitor.
//! 2. **Live layer**: a window placed *behind the desktop icons* (inside Explorer's
//!    wallpaper window) that redraws the aurora band about ten times a second.
//! 3. **Top garland**: a transparent, click-through window over all apps.
//! 4. **Taskbar strip**: snow and small lights along the top edge of the taskbar.
//!
//! Animation pauses while a full-screen app (game, video, presentation) is in front,
//! and the aurora pauses while a maximised window hides the desktop.

use crate::garland::{Config, Garland};
use crate::layout::{self, Layout};
use crate::scene::Scene;
use crate::settings::{self, Settings};
use crate::{countdown, decor, render, updater, APP_NAME, VERSION};
use resvg::tiny_skia::{Color, Pixmap};
use std::cell::RefCell;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

// ---------------------------------------------------------------------------------------
// Small helpers

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

pub fn local_time() -> countdown::LocalTime {
    let mut st: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut st) };
    countdown::LocalTime {
        year: st.wYear as i32,
        month: st.wMonth as u32,
        day: st.wDay as u32,
        hour: st.wHour as u32,
        minute: st.wMinute as u32,
        second: st.wSecond as u32,
    }
}

fn primary_size() -> (u32, u32) {
    unsafe {
        (
            GetSystemMetrics(SM_CXSCREEN).max(1) as u32,
            GetSystemMetrics(SM_CYSCREEN).max(1) as u32,
        )
    }
}

// ---------------------------------------------------------------------------------------
// GDI bitmap that tiny-skia pixmaps are copied into

struct Dib {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    w: u32,
    h: u32,
}

fn bitmap_info(w: u32, h: u32) -> BITMAPINFO {
    let mut bi: BITMAPINFO = unsafe { std::mem::zeroed() };
    bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = w as i32;
    bi.bmiHeader.biHeight = -(h as i32); // top-down rows, like tiny-skia
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = BI_RGB as u32;
    bi
}

impl Dib {
    fn new(w: u32, h: u32) -> Option<Dib> {
        unsafe {
            let screen = GetDC(null_mut());
            let dc = CreateCompatibleDC(screen);
            ReleaseDC(null_mut(), screen);
            if dc.is_null() {
                return None;
            }
            let bi = bitmap_info(w, h);
            let mut bits: *mut c_void = null_mut();
            let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bmp.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bmp);
            Some(Dib { dc, bmp, old, bits: bits as *mut u8, w, h })
        }
    }

    /// Copies a premultiplied RGBA pixmap of the same size (as premultiplied BGRA).
    fn load(&mut self, pm: &Pixmap) {
        let n = (self.w * self.h * 4) as usize;
        let src = pm.data();
        if src.len() != n {
            return;
        }
        let dst = unsafe { std::slice::from_raw_parts_mut(self.bits, n) };
        for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
            d[0] = s[2];
            d[1] = s[1];
            d[2] = s[0];
            d[3] = s[3];
        }
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}

const BLEND: BLENDFUNCTION = BLENDFUNCTION {
    BlendOp: AC_SRC_OVER as u8,
    BlendFlags: 0,
    SourceConstantAlpha: 255,
    AlphaFormat: AC_SRC_ALPHA as u8,
};

// ---------------------------------------------------------------------------------------
// Window classes and events

const WM_TRAY: u32 = WM_APP + 1;
const WM_UPDATE_READY: u32 = WM_APP + 2;
const TIMER_ID: usize = 1;
/// The timer only wakes the loop; each layer keeps its own frame rate.
const TICK_MS: u32 = 15;

const CMD_GARLAND: usize = 10;
const CMD_TASKBAR: usize = 11;
const CMD_AURORA: usize = 12;
const CMD_AUTOSTART: usize = 13;
const CMD_AUTOUPDATE: usize = 14;
const CMD_CHECK_UPDATE: usize = 15;
const CMD_EXIT: usize = 99;

enum Event {
    Tick,
    TrayMenu,
    Rebuild,
    ExplorerRestarted,
    UpdateReady,
    Paint,
    Quit,
    EndSession,
}

thread_local! {
    static EVENTS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
    static TASKBAR_CREATED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

fn push(e: Event) {
    EVENTS.with(|q| q.borrow_mut().push(e));
}

/// The window procedure only queues events; the main loop owns all state, so nothing
/// here can re-enter it.
unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => push(Event::Tick),
        WM_TRAY => {
            let m = (lp & 0xffff) as u32;
            if m == WM_RBUTTONUP || m == WM_LBUTTONUP || m == WM_CONTEXTMENU {
                push(Event::TrayMenu);
            }
            return 0;
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => push(Event::Rebuild),
        WM_SETTINGCHANGE if wp == SPI_SETWORKAREA as usize => push(Event::Rebuild),
        WM_UPDATE_READY => push(Event::UpdateReady),
        WM_PAINT => push(Event::Paint),
        WM_ENDSESSION if wp != 0 => {
            push(Event::EndSession);
            return 0;
        }
        WM_QUERYENDSESSION => return 1,
        WM_CLOSE => {
            push(Event::Quit);
            return 0;
        }
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_NCHITTEST => return HTTRANSPARENT as LRESULT,
        _ => {
            let tc = TASKBAR_CREATED.with(|c| c.get());
            if tc != 0 && msg == tc {
                push(Event::ExplorerRestarted);
            }
        }
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

const MAIN_CLASS: &str = "GeoinfocomDesktopMain";
const LAYER_CLASS: &str = "GeoinfocomDesktopLayer";

fn register_classes() {
    unsafe {
        let inst = GetModuleHandleW(null());
        let icon = LoadIconW(inst, 1 as _);
        for name in [MAIN_CLASS, LAYER_CLASS] {
            let n = wide(name);
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(wndproc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: inst,
                hIcon: icon,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: n.as_ptr(),
                hIconSm: icon,
            };
            RegisterClassExW(&wc);
        }
    }
}

/// A click-through, always-on-top, per-pixel-alpha window.
struct Overlay {
    hwnd: HWND,
    x: i32,
    y: i32,
    dib: Dib,
    pm: Pixmap,
}

impl Overlay {
    fn new(x: i32, y: i32, w: u32, h: u32) -> Option<Overlay> {
        let dib = Dib::new(w, h)?;
        let pm = Pixmap::new(w, h)?;
        let class = wide(LAYER_CLASS);
        let title = wide(APP_NAME);
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                x,
                y,
                w as i32,
                h as i32,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };
        if hwnd.is_null() {
            return None;
        }
        Some(Overlay { hwnd, x, y, dib, pm })
    }

    /// Sends `self.pm` to the screen.
    fn present(&mut self) {
        self.dib.load(&self.pm);
        let pos = POINT { x: self.x, y: self.y };
        let size = SIZE { cx: self.dib.w as i32, cy: self.dib.h as i32 };
        let src = POINT { x: 0, y: 0 };
        unsafe {
            UpdateLayeredWindow(self.hwnd, null_mut(), &pos, &size, self.dib.dc, &src, 0, &BLEND, ULW_ALPHA);
        }
    }

    fn show(&self, on: bool) {
        unsafe {
            ShowWindow(self.hwnd, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
    }

    fn keep_on_top(&self) {
        unsafe {
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }
}

// ---------------------------------------------------------------------------------------
// Wallpaper

/// Finds where a window must go to sit behind the desktop icons.
/// Returns (parent, window to insert below, if any).
fn find_wallpaper_host() -> Option<(HWND, HWND)> {
    unsafe {
        let progman = FindWindowW(wide("Progman").as_ptr(), null());
        if progman.is_null() {
            return None;
        }
        // Ask Explorer to create the WorkerW window that sits behind the icons.
        let mut res = 0usize;
        SendMessageTimeoutW(progman, 0x052C, 0xD, 0x1, SMTO_NORMAL, 1000, &mut res);
        SendMessageTimeoutW(progman, 0x052C, 0, 0, SMTO_NORMAL, 1000, &mut res);

        // Windows 11 24H2 and later: the icons (SHELLDLL_DefView) live inside Progman and
        // the WorkerW is its child too. Our window goes into Progman, right below the icons.
        let defview = FindWindowExW(progman, null_mut(), wide("SHELLDLL_DefView").as_ptr(), null());
        if !defview.is_null() {
            return Some((progman, defview));
        }

        // Earlier Windows: a top-level WorkerW right after the one holding the icons.
        struct Found(HWND);
        unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> windows_sys::core::BOOL {
            let dv = FindWindowExW(hwnd, null_mut(), wide("SHELLDLL_DefView").as_ptr(), null());
            if !dv.is_null() {
                let worker = FindWindowExW(null_mut(), hwnd, wide("WorkerW").as_ptr(), null());
                if !worker.is_null() {
                    (*(lp as *mut Found)).0 = worker;
                    return 0;
                }
            }
            1
        }
        let mut found = Found(null_mut());
        EnumWindows(Some(each), &mut found as *mut Found as LPARAM);
        if !found.0.is_null() {
            return Some((found.0, null_mut()));
        }
        None
    }
}

/// The aurora band, drawn behind the desktop icons.
struct Live {
    hwnd: HWND,
    w: u32,
    h: u32,
    low: Pixmap,
    low_bgra: Vec<u8>,
    frame: Dib,
    overlay: Dib,
}

impl Live {
    fn new(scene: &Scene) -> Option<Live> {
        let (parent, below) = find_wallpaper_host()?;
        let (w, h) = (scene.width, scene.band_h);
        let (bw, bh) = scene.band_size();
        // Top-left of the primary monitor in the parent's coordinates.
        let mut pt = POINT { x: 0, y: 0 };
        unsafe { MapWindowPoints(null_mut(), parent, &mut pt, 1) };
        let class = wide(LAYER_CLASS);
        let title = wide(APP_NAME);
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | if below.is_null() { 0 } else { WS_EX_LAYERED },
                class.as_ptr(),
                title.as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
                pt.x,
                pt.y,
                w as i32,
                h as i32,
                parent,
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };
        if hwnd.is_null() {
            return None;
        }
        unsafe {
            if !below.is_null() {
                SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
                SetWindowPos(hwnd, below, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
        let live = Live {
            hwnd,
            w,
            h,
            low: Pixmap::new(bw, bh)?,
            low_bgra: vec![0; (bw * bh * 4) as usize],
            frame: Dib::new(w, h)?,
            overlay: Dib::new(w, h)?,
        };
        Some(live)
    }

    fn alive(&self) -> bool {
        unsafe { IsWindow(self.hwnd) != 0 }
    }

    /// Stars, landscape and countdown: changes once a minute.
    fn set_overlay(&mut self, pm: &Pixmap) {
        self.overlay.load(pm);
    }

    fn draw(&mut self, scene: &Scene, t: f32) {
        scene.draw_band(t, &mut self.low);
        for (d, s) in self.low_bgra.chunks_exact_mut(4).zip(self.low.data().chunks_exact(4)) {
            d[0] = s[2];
            d[1] = s[1];
            d[2] = s[0];
            d[3] = 255;
        }
        let (lw, lh) = (self.low.width(), self.low.height());
        let bi = bitmap_info(lw, lh);
        unsafe {
            let dc = self.frame.dc;
            SetStretchBltMode(dc, HALFTONE);
            SetBrushOrgEx(dc, 0, 0, null_mut());
            StretchDIBits(
                dc,
                0,
                0,
                self.w as i32,
                self.h as i32,
                0,
                0,
                lw as i32,
                lh as i32,
                self.low_bgra.as_ptr() as *const c_void,
                &bi,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
            AlphaBlend(dc, 0, 0, self.w as i32, self.h as i32, self.overlay.dc, 0, 0, self.w as i32, self.h as i32, BLEND);
        }
        self.blit();
    }

    fn blit(&self) {
        unsafe {
            let dc = GetDC(self.hwnd);
            if !dc.is_null() {
                BitBlt(dc, 0, 0, self.w as i32, self.h as i32, self.frame.dc, 0, 0, SRCCOPY);
                ReleaseDC(self.hwnd, dc);
            }
        }
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        unsafe {
            if IsWindow(self.hwnd) != 0 {
                DestroyWindow(self.hwnd);
            }
        }
    }
}

const DESKTOP_KEY: &str = "Control Panel\\Desktop";

fn reg_get(key: &str, name: &str) -> String {
    let mut buf = [0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    let ok = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr() as *mut c_void,
            &mut size,
        )
    };
    if ok == 0 {
        from_wide(&buf)
    } else {
        String::new()
    }
}

fn reg_set(key: &str, name: &str, value: &str) {
    unsafe {
        let mut hk: HKEY = null_mut();
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            0,
            null(),
            0,
            KEY_SET_VALUE,
            null(),
            &mut hk,
            null_mut(),
        ) == 0
        {
            let v = wide(value);
            RegSetValueExW(hk, wide(name).as_ptr(), 0, REG_SZ, v.as_ptr() as *const u8, (v.len() * 2) as u32);
            RegCloseKey(hk);
        }
    }
}

fn reg_delete(key: &str, name: &str) {
    unsafe {
        let mut hk: HKEY = null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, wide(key).as_ptr(), 0, KEY_SET_VALUE, &mut hk) == 0 {
            RegDeleteValueW(hk, wide(name).as_ptr());
            RegCloseKey(hk);
        }
    }
}

fn current_wallpaper() -> String {
    let mut buf = [0u16; 1024];
    unsafe {
        SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, buf.as_mut_ptr() as *mut c_void, 0);
    }
    from_wide(&buf)
}

fn apply_wallpaper(path: &str, style: &str, tile: &str) {
    reg_set(DESKTOP_KEY, "WallpaperStyle", style);
    reg_set(DESKTOP_KEY, "TileWallpaper", tile);
    let p = wide(path);
    unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            p.as_ptr() as *mut c_void,
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        );
    }
}

/// Remembers the user's own wallpaper the first time, so it can be put back on exit.
fn save_original_wallpaper(s: &mut Settings) {
    if s.saved_original {
        return;
    }
    let dir = settings::app_dir();
    let cur = current_wallpaper();
    let mut keep = String::new();
    if !cur.is_empty() && !cur.starts_with(&*dir.to_string_lossy()) {
        let ext = Path::new(&cur)
            .extension()
            .map(|e| e.to_string_lossy().to_string())
            .unwrap_or_else(|| "jpg".into());
        let copy = dir.join(format!("original-wallpaper.{ext}"));
        if std::fs::copy(&cur, &copy).is_ok() {
            keep = copy.to_string_lossy().to_string();
        } else {
            keep = cur;
        }
    }
    s.original_wallpaper = keep;
    s.original_style = reg_get(DESKTOP_KEY, "WallpaperStyle");
    s.original_tile = reg_get(DESKTOP_KEY, "TileWallpaper");
    s.saved_original = true;
    s.save();
}

fn restore_wallpaper(s: &mut Settings) {
    if !s.saved_original {
        return;
    }
    let style = if s.original_style.is_empty() { "10" } else { &s.original_style };
    let tile = if s.original_tile.is_empty() { "0" } else { &s.original_tile };
    apply_wallpaper(&s.original_wallpaper, style, tile);
    s.saved_original = false;
    s.save();
}

/// Writes a 24-bit BMP, the format every Windows version accepts as a wallpaper.
fn write_bmp(pm: &Pixmap, path: &Path) -> std::io::Result<()> {
    let (w, h) = (pm.width() as usize, pm.height() as usize);
    let row = (w * 3 + 3) & !3;
    let size = 54 + row * h;
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(size as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&[0u8; 24]);
    let data = pm.data();
    for y in (0..h).rev() {
        let start = out.len();
        for x in 0..w {
            let i = (y * w + x) * 4;
            out.extend_from_slice(&[data[i + 2], data[i + 1], data[i]]);
        }
        out.resize(start + row, 0);
    }
    std::fs::write(path, out)
}

// ---------------------------------------------------------------------------------------
// Autostart, single instance, install location

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_NAME: &str = "GeoinfocomDesktop";

fn set_autostart(on: bool) {
    if on {
        if let Ok(exe) = std::env::current_exe() {
            reg_set(RUN_KEY, RUN_NAME, &format!("\"{}\"", exe.display()));
        }
    } else {
        reg_delete(RUN_KEY, RUN_NAME);
    }
}

/// Holds a named mutex while the app runs. Returns `None` if another copy is running.
fn single_instance(wait: bool) -> Option<HANDLE> {
    let name = wide("Local\\GeoinfocomDesktop.Instance");
    for _ in 0..if wait { 100 } else { 1 } {
        unsafe {
            let h = CreateMutexW(null(), 1, name.as_ptr());
            if !h.is_null() && GetLastError() != ERROR_ALREADY_EXISTS {
                return Some(h);
            }
            if !h.is_null() {
                CloseHandle(h);
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    None
}

/// The app keeps itself in `%LOCALAPPDATA%\GeoinfocomDesktop`, so it keeps working (and
/// updating) after the downloaded file is moved or deleted.
fn installed_path() -> PathBuf {
    settings::app_dir().join("geoinfocom-desktop.exe")
}

/// If started from somewhere else (e.g. Downloads), copies itself into place and starts
/// that copy. Returns true when this process should exit.
fn install_and_relaunch() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let target = installed_path();
    let same = match (exe.canonicalize(), target.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if same {
        return false;
    }
    if target.exists() {
        let old = target.with_extension("old");
        let _ = std::fs::remove_file(&old);
        let _ = std::fs::rename(&target, &old);
    }
    if std::fs::copy(&exe, &target).is_err() {
        return false;
    }
    std::process::Command::new(&target).arg("--installed").spawn().is_ok()
}

// ---------------------------------------------------------------------------------------
// Tray icon

fn tray_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid
}

fn tray_add(hwnd: HWND) {
    let mut nid = tray_data(hwnd);
    nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY;
    nid.hIcon = unsafe { LoadIconW(GetModuleHandleW(null()), 1 as _) };
    let tip = wide(&format!("{APP_NAME} {VERSION}"));
    for (d, s) in nid.szTip.iter_mut().zip(tip.iter()) {
        *d = *s;
    }
    unsafe {
        Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

fn tray_remove(hwnd: HWND) {
    let nid = tray_data(hwnd);
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

fn tray_balloon(hwnd: HWND, title: &str, text: &str) {
    let mut nid = tray_data(hwnd);
    nid.uFlags = NIF_INFO;
    for (d, s) in nid.szInfoTitle.iter_mut().zip(wide(title).iter()) {
        *d = *s;
    }
    for (d, s) in nid.szInfo.iter_mut().zip(wide(text).iter()) {
        *d = *s;
    }
    nid.dwInfoFlags = NIIF_INFO;
    unsafe {
        Shell_NotifyIconW(NIM_MODIFY, &nid);
    }
}

// ---------------------------------------------------------------------------------------
// The app

struct Taskbar {
    overlay: Overlay,
    garland: Garland,
    snow: Pixmap,
    scale: f32,
}

struct App {
    main: HWND,
    settings: Settings,
    width: u32,
    height: u32,
    layout: Layout,
    scene: Scene,
    live: Option<Live>,
    live_failures: u32,
    top: Option<(Overlay, Garland)>,
    taskbar: Option<Taskbar>,
    minute: Option<countdown::Moment>,
    wallpaper_day: u32,
    wallpaper_flip: bool,
    started: Instant,
    last_check: Instant,
    last_garland: Instant,
    last_aurora: Instant,
    physics_acc: f32,
    paused: bool,
    hidden: bool,
    next_update_check: Instant,
    update_running: bool,
    manual_check: bool,
}

static UPDATE_RESULT: std::sync::Mutex<Option<Result<Option<updater::Update>, String>>> =
    std::sync::Mutex::new(None);

impl App {
    fn new(main: HWND, settings: Settings) -> App {
        let (width, height) = primary_size();
        let layout = Layout::new(width, height);
        let scene = Scene::new(width, height, layout.countdown_bottom());
        let now = Instant::now();
        let mut app = App {
            main,
            settings,
            width,
            height,
            layout,
            scene,
            live: None,
            live_failures: 0,
            top: None,
            taskbar: None,
            minute: None,
            wallpaper_day: 0,
            wallpaper_flip: false,
            started: now,
            last_check: now,
            last_garland: now,
            last_aurora: now,
            physics_acc: 0.0,
            paused: false,
            hidden: false,
            next_update_check: now + Duration::from_secs(30),
            update_running: false,
            manual_check: false,
        };
        app.build_layers();
        app
    }

    /// (Re)creates every window for the current screen size.
    fn build_layers(&mut self) {
        let (w, h) = primary_size();
        if (w, h) != (self.width, self.height) {
            self.width = w;
            self.height = h;
            self.layout = Layout::new(w, h);
            self.scene = Scene::new(w, h, self.layout.countdown_bottom());
        }
        self.live = None;
        self.top = None;
        self.taskbar = None;
        self.minute = None;
        self.wallpaper_day = 0;

        // After a few failed attempts the live layer stays off and the wallpaper itself
        // shows the countdown.
        if self.settings.aurora && self.live_failures < 3 {
            self.live = Live::new(&self.scene);
            if self.live.is_none() {
                self.live_failures += 1;
            }
        }
        if self.settings.garland {
            let lay = &self.layout;
            if let Some(o) = Overlay::new(0, 0, w, lay.garland_h) {
                let g = Garland::new(Config::top(w as f32 / lay.garland_scale));
                o.show(true);
                self.top = Some((o, g));
            }
        }
        if self.settings.taskbar {
            self.taskbar = Self::make_taskbar();
        }
        self.refresh_countdown();
        self.draw_all();
    }

    fn make_taskbar() -> Option<Taskbar> {
        let mut abd: APPBARDATA = unsafe { std::mem::zeroed() };
        abd.cbSize = std::mem::size_of::<APPBARDATA>() as u32;
        let state = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut abd) } as u32;
        if state & ABS_AUTOHIDE != 0 {
            return None;
        }
        if unsafe { SHAppBarMessage(ABM_GETTASKBARPOS, &mut abd) } == 0 || abd.uEdge != ABE_BOTTOM {
            return None;
        }
        let rc = abd.rc;
        let (tw, th) = ((rc.right - rc.left).max(1) as u32, (rc.bottom - rc.top).max(1) as u32);
        let (x, y, w, h) = layout::taskbar_strip(rc.left, rc.top, tw, th);
        let scale = layout::taskbar_scale(th);
        let overlay = Overlay::new(x, y, w, h)?;
        overlay.show(true);
        Some(Taskbar {
            overlay,
            garland: Garland::new(Config::taskbar(w as f32 / scale)),
            snow: decor::render_snow(w, scale),
            scale,
        })
    }

    /// Updates the countdown once a minute (in the live layer or in the wallpaper).
    fn refresh_countdown(&mut self) {
        let now = local_time();
        let m = countdown::moment(now);
        if self.minute.as_ref() == Some(&m) {
            return;
        }
        self.minute = Some(m.clone());
        let widget = countdown::render(&m, self.layout.countdown_scale);
        let (cx, cy) = (self.layout.countdown_x, self.layout.countdown_y);

        let live_ok = self.live.as_ref().is_some_and(|l| l.alive());
        if let Some(live) = self.live.as_mut() {
            let mut over = self.scene.front_band.clone();
            render::blit(&mut over, &widget, cx, cy, 1.0);
            live.set_overlay(&over);
        }
        // With the live layer the wallpaper underneath only needs refreshing once a day;
        // without it, the wallpaper itself shows the countdown and follows every minute.
        if live_ok && self.wallpaper_day == now.day {
            return;
        }
        self.wallpaper_day = now.day;
        save_original_wallpaper(&mut self.settings);
        let mut still = self.scene.still.clone();
        render::blit(&mut still, &widget, cx, cy, 1.0);
        // Alternate between two files so Windows notices the change.
        self.wallpaper_flip = !self.wallpaper_flip;
        let dir = settings::app_dir();
        let path = dir.join(if self.wallpaper_flip { "wallpaper-a.bmp" } else { "wallpaper-b.bmp" });
        if write_bmp(&still, &path).is_ok() {
            apply_wallpaper(&path.to_string_lossy(), "10", "0");
        }
    }

    /// Is the screen taken by a full-screen app, or the desktop hidden by a maximised one?
    fn screen_state() -> (bool, bool) {
        unsafe {
            let fg = GetForegroundWindow();
            if fg.is_null() {
                return (false, false);
            }
            let cls = class_name(fg);
            if matches!(cls.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
                return (false, false);
            }
            let mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(mon, &mut mi) == 0 || mi.dwFlags & MONITORINFOF_PRIMARY == 0 {
                return (false, false);
            }
            let mut rc: RECT = std::mem::zeroed();
            GetWindowRect(fg, &mut rc);
            let m = mi.rcMonitor;
            let fullscreen = rc.left <= m.left && rc.top <= m.top && rc.right >= m.right && rc.bottom >= m.bottom;
            let covered = fullscreen || IsZoomed(fg) != 0;
            (fullscreen, covered)
        }
    }

    fn tick(&mut self) {
        let now = Instant::now();

        // Housekeeping twice a second.
        if now - self.last_check >= Duration::from_millis(500) {
            self.last_check = now;
            let (fullscreen, covered) = Self::screen_state();
            if fullscreen != self.hidden {
                self.hidden = fullscreen;
                if let Some((o, _)) = &self.top {
                    o.show(!fullscreen);
                }
                if let Some(t) = &self.taskbar {
                    t.overlay.show(!fullscreen);
                }
            }
            self.paused = covered;
            if !fullscreen {
                if let Some((o, _)) = &self.top {
                    o.keep_on_top();
                }
                if let Some(t) = &self.taskbar {
                    t.overlay.keep_on_top();
                }
            }
            self.refresh_countdown();
            if let Some(live) = &self.live {
                if !live.alive() {
                    // Explorer rebuilt its desktop: attach again.
                    self.live_failures += 1;
                    self.build_layers();
                    return;
                }
            }
            if self.settings.auto_update && now >= self.next_update_check {
                self.next_update_check = now + Duration::from_secs(6 * 3600);
                self.start_update_check(false);
            }
        }

        if self.hidden {
            return;
        }

        // Lights: 30 frames a second while the mouse is near them, 20 in the breeze alone.
        let mut cur = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut cur) };
        let near_top = self.top.as_ref().is_some_and(|(o, _)| cur.y < o.dib.h as i32 + 30);
        let near_bar = self.taskbar.as_ref().is_some_and(|t| cur.y >= t.overlay.y - 20);
        let fps = if near_top || near_bar { 30.0 } else { 20.0 };
        let since = (now - self.last_garland).as_secs_f32();
        if since >= 1.0 / fps - 0.004 {
            self.last_garland = now;
            // Physics runs at a fixed 60 steps per second, whatever the frame rate.
            self.physics_acc += since.min(0.25) * 60.0;
            let steps = (self.physics_acc as u32).min(15);
            self.physics_acc -= steps as f32;
            self.draw_lights(cur, steps);
        }

        // The aurora moves slowly: eight frames a second is plenty.
        if !self.paused && now - self.last_aurora >= Duration::from_millis(121) {
            self.last_aurora = now;
            let t = self.started.elapsed().as_secs_f32();
            if let Some(live) = &mut self.live {
                live.draw(&self.scene, t);
            }
        }
    }

    fn draw_lights(&mut self, cur: POINT, steps: u32) {
        if let Some((o, g)) = &mut self.top {
            let s = self.layout.garland_scale;
            let near = cur.y >= 0 && cur.y < o.dib.h as i32 + 30 && cur.x >= 0 && cur.x < o.dib.w as i32;
            g.pointer(near.then(|| (cur.x as f32 / s, cur.y as f32 / s)));
            for _ in 0..steps {
                g.step();
            }
            o.pm.fill(Color::TRANSPARENT);
            g.draw(&mut o.pm, s, 0.0);
            o.present();
        }
        if let Some(t) = &mut self.taskbar {
            let o = &mut t.overlay;
            let (lx, ly) = (cur.x - o.x, cur.y - o.y);
            let near = ly >= -20 && ly < o.dib.h as i32 + 20 && lx >= 0 && lx < o.dib.w as i32;
            t.garland.pointer(near.then(|| (lx as f32 / t.scale, ly as f32 / t.scale)));
            for _ in 0..steps {
                t.garland.step();
            }
            o.pm.fill(Color::TRANSPARENT);
            render::blit(&mut o.pm, &t.snow, 0, 0, 1.0);
            t.garland.draw(&mut o.pm, t.scale, 0.0);
            o.present();
        }
    }

    fn draw_all(&mut self) {
        let t = self.started.elapsed().as_secs_f32();
        if let Some(live) = &mut self.live {
            live.draw(&self.scene, t);
        }
    }

    fn start_update_check(&mut self, manual: bool) {
        if self.update_running {
            return;
        }
        self.update_running = true;
        self.manual_check = manual;
        let hwnd = self.main as usize;
        std::thread::spawn(move || {
            let r = updater::check();
            *UPDATE_RESULT.lock().unwrap() = Some(r);
            unsafe {
                PostMessageW(hwnd as HWND, WM_UPDATE_READY, 0, 0);
            }
        });
    }

    fn show_menu(&mut self) {
        let s = &self.settings;
        unsafe {
            let menu = CreatePopupMenu();
            let item = |id: usize, text: &str, checked: bool| {
                let flags = MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED };
                AppendMenuW(menu, flags, id, wide(text).as_ptr());
            };
            AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, wide(&format!("{APP_NAME} {VERSION}")).as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            item(CMD_GARLAND, "Yuqoridagi chiroqlar", s.garland);
            item(CMD_TASKBAR, "Pastki panel bezagi", s.taskbar);
            item(CMD_AURORA, "Jonli shimol yog'dusi", s.aurora);
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            item(CMD_AUTOSTART, "Windows bilan birga ishga tushsin", s.autostart);
            item(CMD_AUTOUPDATE, "Avtomatik yangilansin", s.auto_update);
            AppendMenuW(menu, MF_STRING, CMD_CHECK_UPDATE, wide("Yangilanishni tekshirish").as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, CMD_EXIT, wide("Chiqish").as_ptr());

            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            SetForegroundWindow(self.main);
            let cmd = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
                pt.x,
                pt.y,
                0,
                self.main,
                null(),
            ) as usize;
            PostMessageW(self.main, WM_NULL, 0, 0);
            DestroyMenu(menu);
            self.command(cmd);
        }
    }

    fn command(&mut self, cmd: usize) {
        let s = &mut self.settings;
        match cmd {
            CMD_GARLAND => s.garland = !s.garland,
            CMD_TASKBAR => s.taskbar = !s.taskbar,
            CMD_AURORA => s.aurora = !s.aurora,
            CMD_AUTOSTART => {
                s.autostart = !s.autostart;
                set_autostart(s.autostart);
            }
            CMD_AUTOUPDATE => s.auto_update = !s.auto_update,
            CMD_CHECK_UPDATE => {
                self.start_update_check(true);
                return;
            }
            CMD_EXIT => {
                push(Event::Quit);
                return;
            }
            _ => return,
        }
        self.settings.save();
        if matches!(cmd, CMD_GARLAND | CMD_TASKBAR | CMD_AURORA) {
            self.build_layers();
        }
    }

    /// Returns the new program's path when an update is installed and should be started.
    fn update_ready(&mut self) -> Option<PathBuf> {
        self.update_running = false;
        let result = UPDATE_RESULT.lock().unwrap().take()?;
        match result {
            Ok(Some(u)) => match updater::install(&u.file) {
                Ok(exe) => {
                    tray_balloon(self.main, APP_NAME, &format!("Yangi versiya o'rnatildi: {}", u.version));
                    Some(exe)
                }
                Err(e) => {
                    if self.manual_check {
                        tray_balloon(self.main, APP_NAME, &format!("Yangilab bo'lmadi: {e}"));
                    }
                    None
                }
            },
            Ok(None) => {
                if self.manual_check {
                    tray_balloon(self.main, APP_NAME, &format!("Sizda eng so'nggi versiya: {VERSION}"));
                }
                None
            }
            Err(e) => {
                if self.manual_check {
                    tray_balloon(self.main, APP_NAME, &format!("Internetga ulanib bo'lmadi ({e})"));
                }
                // Try again sooner when it failed (e.g. no internet yet).
                self.next_update_check = Instant::now() + Duration::from_secs(30 * 60);
                None
            }
        }
    }

    fn close_layers(&mut self) {
        self.live = None;
        self.top = None;
        self.taskbar = None;
    }
}

pub fn run(args: &[String]) {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let updated = args.iter().any(|a| a == "--updated");
    let installed = args.iter().any(|a| a == "--installed");
    let Some(mutex) = single_instance(updated || installed) else { return };
    if !updated && !installed && install_and_relaunch() {
        unsafe { CloseHandle(mutex) };
        // The installed copy waits for the mutex, which is released when we exit.
        return;
    }
    updater::cleanup();
    let _ = std::fs::remove_file(installed_path().with_extension("old"));

    let mut settings = Settings::load();
    if !settings.initialized {
        settings.initialized = true;
        settings.save();
    }
    set_autostart(settings.autostart);

    register_classes();
    TASKBAR_CREATED.with(|c| c.set(unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) }));
    let main = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            wide(MAIN_CLASS).as_ptr(),
            wide(APP_NAME).as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        )
    };
    if main.is_null() {
        return;
    }
    tray_add(main);
    if !updated {
        tray_balloon(
            main,
            APP_NAME,
            "Yangi yil bezagi ishga tushdi. Sozlamalar: pastki o'ng burchakdagi belgi.",
        );
    }
    let mut app = App::new(main, settings);
    unsafe { SetTimer(main, TIMER_ID, TICK_MS, None) };

    let mut restart: Option<PathBuf> = None;
    let mut restore = true;
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    'outer: loop {
        let r = unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) };
        if r <= 0 {
            break;
        }
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let events: Vec<Event> = EVENTS.with(|q| std::mem::take(&mut *q.borrow_mut()));
        let mut ticked = false;
        for e in events {
            match e {
                Event::Tick if !ticked => {
                    ticked = true;
                    app.tick();
                }
                Event::Tick => {}
                Event::TrayMenu => app.show_menu(),
                Event::Rebuild => app.build_layers(),
                Event::ExplorerRestarted => {
                    app.live_failures = 0;
                    tray_add(main);
                    app.build_layers();
                }
                Event::Paint => {
                    if let Some(l) = &app.live {
                        l.blit();
                    }
                }
                Event::UpdateReady => {
                    if let Some(exe) = app.update_ready() {
                        restart = Some(exe);
                        restore = false;
                        break 'outer;
                    }
                }
                Event::EndSession => {
                    // Keep our wallpaper for the next login; just stop.
                    restore = false;
                    break 'outer;
                }
                Event::Quit => break 'outer,
            }
        }
    }

    unsafe { KillTimer(main, TIMER_ID) };
    app.close_layers();
    tray_remove(main);
    if restore {
        restore_wallpaper(&mut app.settings);
    }
    unsafe {
        DestroyWindow(main);
        CloseHandle(mutex);
    }
    if let Some(exe) = restart {
        let _ = std::process::Command::new(exe).arg("--updated").spawn();
    }
}
