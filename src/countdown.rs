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

/// The widget as an SVG document (470 x 400 design units).
pub fn svg(m: &Moment) -> String {
    let (vb, logo_d) = logo_path();
    let gold = "#ffd166";
    let mut s = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">
<defs>
  <linearGradient id="num" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#ffffff"/><stop offset=".45" stop-color="#bff5e6"/><stop offset="1" stop-color="#2bb59a"/>
  </linearGradient>
  <filter id="glow" x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="9"/></filter>
  <filter id="soft" x="-30%" y="-60%" width="160%" height="220%"><feGaussianBlur stdDeviation="6"/></filter>
</defs>
"##
    );
    match m {
        Moment::Countdown { days, hours, minutes, .. } => {
            let days = format!("{days:02}");
            s += &format!(
                r##"<text x="12" y="52" font-family="Great Vibes" font-size="56" fill="{gold}" filter="url(#soft)" opacity=".45">Yangi yilgacha</text>
<text x="12" y="52" font-family="Great Vibes" font-size="56" fill="{gold}">Yangi yilgacha</text>
<text x="0" y="234" font-family="{NUM_FONT}" font-weight="200" font-size="190" letter-spacing="-6" fill="#2bb59a" filter="url(#glow)" opacity=".45">{days}</text>
<text x="0" y="234" font-family="{NUM_FONT}" font-weight="200" font-size="190" letter-spacing="-6" fill="url(#num)">{days}</text>
<path d="M-4 96 Q4 74 26 80 Q38 68 58 78 Q72 70 88 80 Q96 88 108 82 Q124 68 144 78 Q160 70 176 80 Q192 72 206 82 Q218 88 216 96 Q192 102 162 98 Q142 104 112 99 Q88 104 62 99 Q32 104 -4 96z" fill="#f4f9ff"/>
<circle cx="32" cy="101" r="3" fill="#f4f9ff"/><circle cx="132" cy="103" r="2.5" fill="#f4f9ff"/><circle cx="188" cy="101" r="2" fill="#f4f9ff"/>
<path d="M226 104v26M213 117h26M217 108l18 18M235 108l-18 18" stroke="{gold}" stroke-width="1.6" stroke-linecap="round"/>
<text x="250" y="178" font-family="{UI_FONT}" font-weight="600" font-size="26" letter-spacing="10" fill="#ffffff">KUN</text>
<rect x="250.5" y="196.5" width="86" height="31" rx="15.5" fill="none" stroke="#7ee8cf" stroke-opacity=".4"/>
<text x="293.5" y="217" text-anchor="middle" font-family="{UI_FONT}" font-size="15" fill="#bfe9de">{hours:02} soat</text>
<rect x="346.5" y="196.5" width="104" height="31" rx="15.5" fill="none" stroke="#7ee8cf" stroke-opacity=".4"/>
<text x="398.5" y="217" text-anchor="middle" font-family="{UI_FONT}" font-size="15" fill="#bfe9de">{minutes:02} daqiqa</text>
<text x="450" y="300" text-anchor="end" font-family="Great Vibes" font-size="48" fill="{gold}" filter="url(#soft)" opacity=".45">qoldi</text>
<text x="450" y="300" text-anchor="end" font-family="Great Vibes" font-size="48" fill="{gold}">qoldi</text>
"##
            );
        }
        Moment::Celebrate { year } => {
            s += &format!(
                r##"<text x="235" y="120" text-anchor="middle" font-family="Great Vibes" font-size="72" fill="{gold}" filter="url(#soft)" opacity=".5">Yangi yil muborak!</text>
<text x="235" y="120" text-anchor="middle" font-family="Great Vibes" font-size="72" fill="{gold}">Yangi yil muborak!</text>
<text x="235" y="270" text-anchor="middle" font-family="{NUM_FONT}" font-weight="200" font-size="150" fill="#2bb59a" filter="url(#glow)" opacity=".45">{year}</text>
<text x="235" y="270" text-anchor="middle" font-family="{NUM_FONT}" font-weight="200" font-size="150" fill="url(#num)">{year}</text>
"##
            );
        }
    }
    let year = match m {
        Moment::Countdown { year, .. } | Moment::Celebrate { year } => *year,
    };
    // Signature pill, right-aligned.
    s += &format!(
        r##"<rect x="186.5" y="330.5" width="243" height="55" rx="27.5" fill="#06101f" fill-opacity=".45" stroke="{gold}" stroke-opacity=".35"/>
<svg x="200" y="339" width="34" height="38" viewBox="{vb}"><path fill="#1B8AEE" fill-rule="evenodd" d="{logo_d}"/></svg>
<text x="246" y="356" font-family="{UI_FONT}" font-weight="600" font-size="13" letter-spacing="4" fill="#ffffff">GEOINFOCOM</text>
<text x="246" y="374" font-family="{UI_FONT}" font-size="12" fill="#bfe9de">{year} · yangi marralar sari</text>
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
