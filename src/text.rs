//! Cell-width text handling. Every string clashtop draws goes through the same
//! width function, so truncation, padding and column layout always agree with
//! what the renderer puts on the grid.

use unicode_width::UnicodeWidthChar;

const RI_START: u32 = 0x1F1E6;
const RI_END: u32 = 0x1F1FF;

pub fn is_regional(c: char) -> bool {
    (RI_START..=RI_END).contains(&(c as u32))
}

/// Letter for a regional indicator symbol (🇭 → 'H').
pub fn regional_letter(c: char) -> char {
    char::from_u32('A' as u32 + (c as u32 - RI_START)).unwrap_or('?')
}

/// Characters that are never drawn: the emoji variation selector (its width
/// differs between terminals), zero-width joiners and control characters.
pub fn is_dropped(c: char) -> bool {
    matches!(c, '\u{FE0E}' | '\u{FE0F}' | '\u{200B}'..='\u{200F}' | '\u{2060}') || c.is_control()
}

/// Width of one character in cells, as the renderer draws it.
pub fn char_width(c: char) -> usize {
    if is_dropped(c) {
        return 0;
    }
    c.width().unwrap_or(0)
}

/// One drawable piece of text: a plain character or a flag drawn as a
/// two-cell country-code badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Glyph {
    Char(char, usize),
    Badge([char; 2]),
}

impl Glyph {
    pub fn width(&self) -> usize {
        match self {
            Glyph::Char(_, w) => *w,
            Glyph::Badge(_) => 2,
        }
    }
}

/// Splits text into glyphs. A pair of regional indicators becomes a badge; a
/// lone one is shown as `?`. Zero-width characters are dropped.
pub fn glyphs(s: &str) -> Vec<Glyph> {
    let mut out = Vec::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if is_regional(c) {
            if let Some(&n) = it.peek() {
                if is_regional(n) {
                    it.next();
                    out.push(Glyph::Badge([regional_letter(c), regional_letter(n)]));
                    continue;
                }
            }
            out.push(Glyph::Char('?', 1));
            continue;
        }
        let w = char_width(c);
        if w == 0 {
            continue;
        }
        out.push(Glyph::Char(c, w));
    }
    out
}

/// Cells the string takes when drawn.
pub fn width(s: &str) -> usize {
    glyphs(s).iter().map(Glyph::width).sum()
}

/// The text with flags turned into their letters, for matching filters
/// (`/hk` finds `🇭🇰 香港 01`).
pub fn plain(s: &str) -> String {
    glyphs(s)
        .into_iter()
        .map(|g| match g {
            Glyph::Char(c, _) => c.to_string(),
            Glyph::Badge([a, b]) => format!("{a}{b}"),
        })
        .collect()
}

/// Country code of the first flag in a name, if any.
pub fn flag_code(s: &str) -> Option<String> {
    glyphs(s).into_iter().find_map(|g| match g {
        Glyph::Badge([a, b]) => Some(format!("{a}{b}")),
        _ => None,
    })
}

/// Cuts to at most `w` cells, ending in `…` when something was cut. Never
/// splits a wide character.
pub fn truncate(s: &str, w: usize) -> String {
    if w == 0 {
        return String::new();
    }
    if width(s) <= w {
        return s.to_string();
    }
    let mut out = String::new();
    let mut cur = 0;
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        let (piece, cw) = if is_regional(c) && it.peek().is_some_and(|n| is_regional(*n)) {
            let n = it.next().unwrap_or(c);
            (format!("{c}{n}"), 2)
        } else {
            (c.to_string(), char_width(c))
        };
        if cur + cw > w - 1 {
            break;
        }
        out.push_str(&piece);
        cur += cw;
    }
    out.push('…');
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Right,
}

/// Exactly `w` cells: cut with `…` or padded with spaces.
pub fn fit(s: &str, w: usize, align: Align) -> String {
    let t = truncate(s, w);
    let pad = w.saturating_sub(width(&t));
    match align {
        Align::Left => format!("{t}{}", " ".repeat(pad)),
        Align::Right => format!("{}{t}", " ".repeat(pad)),
    }
}

pub fn fit_left(s: &str, w: usize) -> String {
    fit(s, w, Align::Left)
}

pub fn fit_right(s: &str, w: usize) -> String {
    fit(s, w, Align::Right)
}

/// Bytes as `12.3 MiB`.
pub fn fmt_bytes(b: f64, dec: usize) -> String {
    const U: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut v = b.max(0.0);
    let mut i = 0;
    while v >= 1024.0 && i < 4 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{} {}", v.round() as u64, U[0])
    } else if v >= 100.0 {
        format!("{:.0} {}", v, U[i])
    } else {
        format!("{:.*} {}", dec, v, U[i])
    }
}

pub fn fmt_speed(b: f64) -> String {
    format!("{}/s", fmt_bytes(b, 1))
}

/// Compact form for the header and tables: `512B`, `1.2K`, `34M`.
pub fn fmt_short(b: f64) -> String {
    const U: [&str; 4] = ["B", "K", "M", "G"];
    let mut v = b.max(0.0);
    let mut i = 0;
    while v >= 1024.0 && i < 3 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{}{}", v.round() as u64, U[0])
    } else if v >= 10.0 {
        format!("{:.0}{}", v, U[i])
    } else {
        format!("{:.1}{}", v, U[i])
    }
}

/// Age as `42s`, `17m`, `3h05`.
pub fn fmt_age(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s < 60 {
        format!("{s}s")
    } else if s < 3600 {
        format!("{}m", s / 60)
    } else if s < 86400 * 2 {
        format!("{}h{:02}", s / 3600, s % 3600 / 60)
    } else {
        format!("{}d", s / 86400)
    }
}

/// Uptime as `3d 04:12`.
pub fn fmt_uptime(secs: u64) -> String {
    format!("{}d {:02}:{:02}", secs / 86400, secs % 86400 / 3600, secs % 3600 / 60)
}

/// A rounded maximum for graph scales, at least `floor`.
pub fn nice_max(v: f64, floor: f64, base: f64) -> f64 {
    let v = (v * 1.08).max(floor);
    let u = if base == 1024.0 { 1024f64.powf((v.ln() / 1024f64.ln()).floor()) } else { 1.0 };
    let n = v / u;
    for m in [1.0, 2.0, 2.5, 5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 200.0, 250.0, 500.0, 1000.0] {
        if m >= n {
            return m * u;
        }
    }
    1024.0 * u
}

pub const SPINNER: [char; 10] = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];

pub fn spinner(ms: u128) -> char {
    SPINNER[(ms / 80 % 10) as usize]
}

pub const SUPERSCRIPT: [&str; 7] = ["⁰", "¹", "²", "³", "⁴", "⁵", "⁶"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths() {
        assert_eq!(width("abc"), 3);
        assert_eq!(width("香港"), 4);
        assert_eq!(width("🇭🇰 香港 01"), 2 + 1 + 4 + 3);
        assert_eq!(width("☁️"), width("☁"));
        assert_eq!(width("🚀"), 2);
    }

    #[test]
    fn truncation_keeps_width() {
        let s = "🇯🇵 日本 02 Osaka";
        for w in 1..20 {
            let f = fit_left(s, w);
            assert_eq!(width(&f), w, "{f:?}");
        }
        assert_eq!(truncate("香港香港", 4), "香…");
        assert_eq!(fit_right("ab", 4), "  ab");
    }

    #[test]
    fn plain_form() {
        assert_eq!(plain("🇭🇰 香港 01"), "HK 香港 01");
        assert_eq!(flag_code("x 🇯🇵"), Some("JP".into()));
    }

    #[test]
    fn formats() {
        assert_eq!(fmt_bytes(0.0, 1), "0 B");
        assert_eq!(fmt_bytes(1536.0, 1), "1.5 KiB");
        assert_eq!(fmt_short(3.0 * 1024.0 * 1024.0), "3.0M");
        assert_eq!(fmt_age(3700.0), "1h01");
        assert_eq!(nice_max(1000.0, 64.0 * 1024.0, 1024.0), 100.0 * 1024.0);
    }
}
