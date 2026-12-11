//! "Yangi yilgacha 20 KUN qoldi" with the Geoinfocom signature under it.

use crate::render;
use resvg::tiny_skia::{Pixmap, Transform};

/// Size of the widget in design units.
pub const W: f32 = 470.0;
pub const H: f32 = 440.0;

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

const UI_FONT: &str = "'Segoe UI', 'Inter', 'DejaVu Sans', sans-serif";

/// A flip-clock style tile with gold edge and a split line, `text` centred.
fn tile(x: f32, y: f32, w: f32, h: f32, text: &str, size: f32) -> String {
    let (cx, mid) = (x + w / 2.0, y + h / 2.0);
    let base = y + h / 2.0 + size * 0.35;
    format!(
        r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="12" fill="url(#tile)" stroke="url(#goldline)" stroke-width="1.5"/>
<rect x="{x2}" y="{y2}" width="{w2}" height="{h2}" rx="10" fill="#ffffff" fill-opacity=".07"/>
<line x1="{x}" y1="{mid}" x2="{x3}" y2="{mid}" stroke="#3a0a10" stroke-width="2" stroke-opacity=".7"/>
<text x="{cx}" y="{base}" text-anchor="middle" font-family="{UI_FONT}" font-weight="700" font-size="{size}" fill="url(#digit)">{text}</text>
<circle cx="{x}" cy="{mid}" r="2.5" fill="#d8a83c"/><circle cx="{x3}" cy="{mid}" r="2.5" fill="#d8a83c"/>
"##,
        x2 = x + 2.0,
        y2 = y + 2.0,
        w2 = w - 4.0,
        h2 = h / 2.0 - 3.0,
        x3 = x + w,
    )
}

/// The widget as an SVG document (470 x 440 design units): a festive dark card with a
/// gold frame, holly, hanging baubles and flip-clock tiles, readable over any background.
pub fn svg(m: &Moment) -> String {
    let (vb, logo_d) = logo_path();
    let gold = "#ffd166";
    let mut s = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">
<defs>
  <linearGradient id="card" x1="0" y1="0" x2="1" y2="1">
    <stop offset="0" stop-color="#0f2a40" stop-opacity=".92"/><stop offset="1" stop-color="#061220" stop-opacity=".94"/>
  </linearGradient>
  <linearGradient id="goldline" x1="0" y1="0" x2="1" y2="1">
    <stop offset="0" stop-color="#fff0b8"/><stop offset=".5" stop-color="#e0ac45"/><stop offset="1" stop-color="#fff0b8"/>
  </linearGradient>
  <linearGradient id="goldtext" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#fff4cc"/><stop offset=".55" stop-color="#ffd166"/><stop offset="1" stop-color="#e09a2c"/>
  </linearGradient>
  <linearGradient id="tile" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#d23a45"/><stop offset="1" stop-color="#7e1520"/>
  </linearGradient>
  <linearGradient id="digit" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#ffffff"/><stop offset="1" stop-color="#ffe7b0"/>
  </linearGradient>
  <radialGradient id="bR" cx=".35" cy=".35"><stop offset="0" stop-color="#ff8a94"/><stop offset="1" stop-color="#b3202d"/></radialGradient>
  <radialGradient id="bG" cx=".35" cy=".35"><stop offset="0" stop-color="#fff0b8"/><stop offset="1" stop-color="#c98a1e"/></radialGradient>
  <radialGradient id="bT" cx=".35" cy=".35"><stop offset="0" stop-color="#a8f5e3"/><stop offset="1" stop-color="#1c8f78"/></radialGradient>
  <filter id="shadow" x="-20%" y="-20%" width="140%" height="140%"><feGaussianBlur stdDeviation="10"/></filter>
  <filter id="glow" x="-30%" y="-60%" width="160%" height="220%"><feGaussianBlur stdDeviation="5"/></filter>
</defs>
<rect x="18" y="24" width="436" height="408" rx="30" fill="#000814" opacity=".6" filter="url(#shadow)"/>
<rect x="12" y="16" width="446" height="410" rx="28" fill="url(#card)" stroke="url(#goldline)" stroke-width="2"/>
<rect x="20" y="24" width="430" height="394" rx="22" fill="none" stroke="#e0ac45" stroke-opacity=".35"/>
<path d="M60 17 Q78 4 100 10 Q116 1 138 9 Q156 3 172 12 Q182 17 190 17 Z" fill="#f4f9ff"/>
<path d="M250 17 Q266 7 284 12 Q298 6 312 14 Q318 17 324 17 Z" fill="#f4f9ff" opacity=".9"/>
<g transform="translate(30 30)">
  <path d="M0 14 C6 2 20 0 30 4 C24 8 26 14 20 16 C14 18 8 14 0 14Z" fill="#1f7a4a"/>
  <path d="M8 22 C10 34 22 40 32 38 C28 32 32 28 28 22 C24 16 16 20 8 22Z" fill="#2a9a5e"/>
  <path d="M2 13 L28 6 M9 23 L30 36" stroke="#0f4d2c" stroke-width="1"/>
  <circle cx="10" cy="17" r="4.5" fill="#e23b4a"/><circle cx="17" cy="20" r="4" fill="#c42a38"/><circle cx="8.5" cy="15.5" r="1.3" fill="#fff" opacity=".7"/>
</g>
<g>
  <line x1="372" y1="17" x2="372" y2="44" stroke="#e0ac45" stroke-width="1"/><circle cx="372" cy="54" r="10" fill="url(#bR)"/><rect x="368" y="41" width="8" height="5" rx="1" fill="#e0ac45"/>
  <line x1="398" y1="17" x2="398" y2="62" stroke="#e0ac45" stroke-width="1"/><circle cx="398" cy="71" r="8" fill="url(#bG)"/><rect x="394.5" y="59" width="7" height="4.5" rx="1" fill="#c98a1e"/>
  <line x1="422" y1="17" x2="422" y2="36" stroke="#e0ac45" stroke-width="1"/><circle cx="422" cy="45" r="9" fill="url(#bT)"/><rect x="418" y="33" width="8" height="5" rx="1" fill="#e0ac45"/>
</g>
"##
    );
    match m {
        Moment::Countdown { days, hours, minutes, .. } => {
            let digits = days.to_string();
            s += &format!(
                r##"<text x="70" y="88" font-family="Great Vibes" font-size="48" fill="{gold}" filter="url(#glow)" opacity=".5">Yangi yilgacha</text>
<text x="70" y="88" font-family="Great Vibes" font-size="48" fill="url(#goldtext)">Yangi yilgacha</text>
"##
            );
            let (tw, gap) = (78.0, 10.0);
            for (k, d) in digits.chars().enumerate() {
                s += &tile(42.0 + k as f32 * (tw + gap), 108.0, tw, 110.0, &d.to_string(), 86.0);
            }
            let kun_x = 42.0 + digits.len() as f32 * (tw + gap) + 6.0;
            s += &format!(
                r##"<text x="{kun_x}" y="214" font-family="{UI_FONT}" font-weight="700" font-size="30" letter-spacing="6" fill="url(#goldtext)">KUN</text>
"##
            );
            s += &tile(42.0, 238.0, 64.0, 50.0, &format!("{hours:02}"), 32.0);
            s += &format!(
                r##"<text x="114" y="272" font-family="{UI_FONT}" font-weight="600" font-size="17" fill="#ffe7b0">soat</text>
"##
            );
            s += &tile(166.0, 238.0, 64.0, 50.0, &format!("{minutes:02}"), 32.0);
            s += &format!(
                r##"<text x="238" y="272" font-family="{UI_FONT}" font-weight="600" font-size="17" fill="#ffe7b0">daqiqa</text>
<text x="434" y="290" text-anchor="end" font-family="Great Vibes" font-size="50" fill="{gold}" filter="url(#glow)" opacity=".5">qoldi</text>
<text x="434" y="290" text-anchor="end" font-family="Great Vibes" font-size="50" fill="url(#goldtext)">qoldi</text>
"##
            );
        }
        Moment::Celebrate { year } => {
            s += &format!(
                r##"<text x="235" y="104" text-anchor="middle" font-family="Great Vibes" font-size="58" fill="url(#goldtext)">Yangi yil muborak!</text>
"##
            );
            let digits = year.to_string();
            let start = 235.0 - (digits.len() as f32 * 88.0 - 10.0) / 2.0;
            for (k, d) in digits.chars().enumerate() {
                s += &tile(start + k as f32 * 88.0, 140.0, 78.0, 110.0, &d.to_string(), 86.0);
            }
        }
    }
    let year = match m {
        Moment::Countdown { year, .. } | Moment::Celebrate { year } => *year,
    };
    // Signature: the logo on a white badge, so its blue always stands out.
    s += &format!(
        r##"<line x1="42" y1="316.5" x2="428" y2="316.5" stroke="url(#goldline)" stroke-opacity=".45"/>
<rect x="42" y="334" width="66" height="66" rx="16" fill="#ffffff"/>
<svg x="52" y="341" width="46" height="52" viewBox="{vb}"><path fill="#1B8AEE" fill-rule="evenodd" d="{logo_d}"/></svg>
<text x="124" y="364" font-family="{UI_FONT}" font-weight="700" font-size="26" letter-spacing="3" fill="#ffffff">GEOINFOCOM</text>
<text x="125" y="390" font-family="{UI_FONT}" font-weight="600" font-size="15" fill="#ffd166">{year} · yangi marralar sari</text>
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
