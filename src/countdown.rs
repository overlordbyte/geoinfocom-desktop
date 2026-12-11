//! "Yangi yilgacha 20 KUN qoldi" with the Geoinfocom signature under it.

use crate::render;
use resvg::tiny_skia::{Pixmap, Transform};

/// Size of the widget in design units.
pub const W: f32 = 470.0;
pub const H: f32 = 400.0;

const LOGO: &str = include_str!("../assets/logo.svg");

/// Local calendar time, enough to count down to midnight of 1 January.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

/// What the widget shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Moment {
    Countdown { year: i32, days: u32, hours: u32, minutes: u32 },
    Celebrate { year: i32 },
}

fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    // Howard Hinnant's algorithm.
    let y = if m <= 2 { y - 1 } else { y } as i64;
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn moment(now: LocalTime) -> Moment {
    if now.month == 1 && now.day == 1 {
        return Moment::Celebrate { year: now.year };
    }
    let now_s = days_from_civil(now.year, now.month, now.day) * 86400
        + (now.hour * 3600 + now.minute * 60 + now.second) as i64;
    let target = days_from_civil(now.year + 1, 1, 1) * 86400;
    // Round up to the minute, like a wall clock counting down.
    let left = ((target - now_s).max(0) + 59) / 60;
    Moment::Countdown {
        year: now.year + 1,
        days: (left / 1440) as u32,
        hours: ((left % 1440) / 60) as u32,
        minutes: (left % 60) as u32,
    }
}

/// Current local time (UTC on platforms where we do not ask the OS for the zone).
pub fn now_local() -> LocalTime {
    #[cfg(windows)]
    {
        crate::platform::local_time()
    }
    #[cfg(not(windows))]
    {
        use std::time::{SystemTime, UNIX_EPOCH};
        let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0) + 5 * 3600;
        let days = secs.div_euclid(86400);
        let rem = secs.rem_euclid(86400);
        let (y, m, d) = civil_from_days(days);
        LocalTime { year: y, month: m, day: d, hour: (rem / 3600) as u32, minute: ((rem % 3600) / 60) as u32, second: (rem % 60) as u32 }
    }
}

#[allow(dead_code)]
fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    ((if m <= 2 { y + 1 } else { y }) as i32, m, d)
}

fn logo_path() -> (&'static str, &'static str) {
    let vb = LOGO.split("viewBox=\"").nth(1).and_then(|s| s.split('"').next()).unwrap_or("0 0 400 444");
    let d = LOGO.split(" d=\"").nth(1).and_then(|s| s.split('"').next()).unwrap_or("");
    (vb, d)
}

const NUM_FONT: &str = "'Segoe UI Light', 'Segoe UI', 'Inter', 'DejaVu Sans', sans-serif";
const UI_FONT: &str = "'Segoe UI', 'Inter', 'DejaVu Sans', sans-serif";

/// Approximate advance of one digit of the big number, in design units.
const DIGIT_W: f32 = 84.0;

/// The widget as an SVG document (470 x 400 design units): a dark glass card, so the
/// text stays readable over the aurora and the mountains.
pub fn svg(m: &Moment) -> String {
    let (vb, logo_d) = logo_path();
    let gold = "#ffd166";
    let mut s = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">
<defs>
  <linearGradient id="card" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#0d2238" stop-opacity=".80"/><stop offset="1" stop-color="#050d1a" stop-opacity=".88"/>
  </linearGradient>
  <linearGradient id="edge" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#ffffff" stop-opacity=".28"/><stop offset="1" stop-color="#ffffff" stop-opacity=".06"/>
  </linearGradient>
  <linearGradient id="num" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#ffffff"/><stop offset=".7" stop-color="#e6fbf5"/><stop offset="1" stop-color="#9eead6"/>
  </linearGradient>
  <filter id="shadow" x="-20%" y="-20%" width="140%" height="140%"><feGaussianBlur stdDeviation="10"/></filter>
  <filter id="glow" x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="8"/></filter>
</defs>
<rect x="16" y="22" width="440" height="368" rx="30" fill="#000814" opacity=".55" filter="url(#shadow)"/>
<rect x="12.5" y="14.5" width="445" height="371" rx="28" fill="url(#card)" stroke="url(#edge)"/>
<path d="M40 15 Q60 2 84 9 Q100 -1 122 8 Q138 1 156 10 Q170 15 180 15 Z" fill="#f4f9ff"/>
<path d="M300 15 Q318 4 338 10 Q356 1 378 9 Q396 4 412 12 Q420 15 428 15 Z" fill="#f4f9ff" opacity=".9"/>
"##
    );
    match m {
        Moment::Countdown { days, hours, minutes, .. } => {
            let digits = days.to_string();
            let kun_x = 42.0 + digits.len() as f32 * DIGIT_W + 12.0;
            s += &format!(
                r##"<text x="42" y="84" font-family="Great Vibes" font-size="50" fill="{gold}">Yangi yilgacha</text>
<path d="M412 52v22M401 63h22M404.5 55.5l15 15M419.5 55.5l-15 15" stroke="{gold}" stroke-width="1.6" stroke-linecap="round"/>
<text x="38" y="232" font-family="{NUM_FONT}" font-weight="300" font-size="150" letter-spacing="-4" fill="#5fe0c0" filter="url(#glow)" opacity=".35">{digits}</text>
<text x="38" y="232" font-family="{NUM_FONT}" font-weight="300" font-size="150" letter-spacing="-4" fill="url(#num)">{digits}</text>
<text x="{kun_x}" y="232" font-family="{UI_FONT}" font-weight="600" font-size="26" letter-spacing="8" fill="#ffffff">KUN</text>
<rect x="42" y="256" width="100" height="34" rx="17" fill="#ffffff" fill-opacity=".08" stroke="#7ee8cf" stroke-opacity=".35"/>
<text x="92" y="279" text-anchor="middle" font-family="{UI_FONT}" font-size="16" fill="#e2f7f1">{hours:02} soat</text>
<rect x="152" y="256" width="118" height="34" rx="17" fill="#ffffff" fill-opacity=".08" stroke="#7ee8cf" stroke-opacity=".35"/>
<text x="211" y="279" text-anchor="middle" font-family="{UI_FONT}" font-size="16" fill="#e2f7f1">{minutes:02} daqiqa</text>
<text x="428" y="290" text-anchor="end" font-family="Great Vibes" font-size="48" fill="{gold}">qoldi</text>
"##
            );
        }
        Moment::Celebrate { year } => {
            s += &format!(
                r##"<text x="235" y="96" text-anchor="middle" font-family="Great Vibes" font-size="60" fill="{gold}">Yangi yil muborak!</text>
<text x="235" y="262" text-anchor="middle" font-family="{NUM_FONT}" font-weight="300" font-size="140" fill="#5fe0c0" filter="url(#glow)" opacity=".35">{year}</text>
<text x="235" y="262" text-anchor="middle" font-family="{NUM_FONT}" font-weight="300" font-size="140" fill="url(#num)">{year}</text>
"##
            );
        }
    }
    let year = match m {
        Moment::Countdown { year, .. } | Moment::Celebrate { year } => *year,
    };
    // Signature row at the bottom of the card.
    s += &format!(
        r##"<line x1="42" y1="314.5" x2="428" y2="314.5" stroke="#ffffff" stroke-opacity=".12"/>
<svg x="42" y="327" width="30" height="34" viewBox="{vb}"><path fill="#1B8AEE" fill-rule="evenodd" d="{logo_d}"/></svg>
<text x="84" y="343" font-family="{UI_FONT}" font-weight="600" font-size="13" letter-spacing="4" fill="#ffffff">GEOINFOCOM</text>
<text x="84" y="361" font-family="{UI_FONT}" font-size="12" fill="#a9d8cc">{year} · yangi marralar sari</text>
</svg>"##
    );
    s
}

/// Renders the widget at `scale` pixels per design unit.
pub fn render(m: &Moment, scale: f32) -> Pixmap {
    let tree = render::parse(&svg(m));
    render::render(&tree, (W * scale).ceil() as u32, (H * scale).ceil() as u32, Transform::from_scale(scale, scale))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> LocalTime {
        LocalTime { year: y, month: mo, day: d, hour: h, minute: mi, second: 0 }
    }

    #[test]
    fn counts_down_to_new_year() {
        assert_eq!(moment(t(2026, 12, 11, 18, 0)), Moment::Countdown { year: 2027, days: 20, hours: 6, minutes: 0 });
        assert_eq!(moment(t(2026, 12, 31, 23, 59)), Moment::Countdown { year: 2027, days: 0, hours: 0, minutes: 1 });
        assert_eq!(moment(t(2027, 1, 1, 0, 0)), Moment::Celebrate { year: 2027 });
        assert_eq!(moment(t(2027, 1, 2, 0, 0)), Moment::Countdown { year: 2028, days: 364, hours: 0, minutes: 0 });
    }

    #[test]
    fn civil_roundtrip() {
        let d = days_from_civil(2026, 12, 11);
        assert_eq!(civil_from_days(d), (2026, 12, 11));
    }
}
