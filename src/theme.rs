//! Color themes. Colors are kept as RGB and mapped to the terminal's depth
//! when drawn: truecolor as is, otherwise the nearest xterm-256 color.

use ratatui::style::Color;

pub type Rgb = (u8, u8, u8);

#[derive(Debug, Clone)]
pub struct Theme {
    pub name: &'static str,
    pub bg: Rgb,
    pub fg: Rgb,
    pub title: Rgb,
    pub hi: Rgb,
    pub dim: Rgb,
    pub gtext: Rgb,
    pub div: Rgb,
    pub sel_bg: Rgb,
    pub sel_fg: Rgb,
    pub sel_dim: Rgb,
    pub meter_bg: Rgb,
    pub box_traffic: Rgb,
    pub box_core: Rgb,
    pub box_proxy: Rgb,
    pub box_conn: Rgb,
    pub box_log: Rgb,
    pub box_profile: Rgb,
    pub box_rule: Rgb,
    pub box_pop: Rgb,
    pub g_down: [Rgb; 3],
    pub g_up: [Rgb; 3],
    pub g_meter: [Rgb; 3],
    pub ok: Rgb,
    pub warn: Rgb,
    pub err: Rgb,
    pub info: Rgb,
    pub accent: Rgb,
    pub accent2: Rgb,
}

const fn h(x: u32) -> Rgb {
    ((x >> 16) as u8, (x >> 8) as u8, x as u8)
}

pub const DEFAULT: Theme = Theme {
    name: "default",
    bg: h(0x0e1014),
    fg: h(0xcbcdd1),
    title: h(0xeeeeee),
    hi: h(0xd0584a),
    dim: h(0x555b64),
    gtext: h(0x6a717b),
    div: h(0x2c3037),
    sel_bg: h(0x6a2f2f),
    sel_fg: h(0xffffff),
    sel_dim: h(0x24272d),
    meter_bg: h(0x2a2e35),
    box_traffic: h(0x5048b0),
    box_core: h(0x3d7b46),
    box_proxy: h(0x8a882e),
    box_conn: h(0x923535),
    box_log: h(0x2f6f8a),
    box_profile: h(0x7a4f9a),
    box_rule: h(0x9a6230),
    box_pop: h(0xa0a4aa),
    g_down: [h(0x2b2470), h(0x5d52bd), h(0xc6bff2)],
    g_up: [h(0x5c1060), h(0x8f4d93), h(0xecc4ec)],
    g_meter: [h(0x50f095), h(0xf2e266), h(0xfa1e1e)],
    ok: h(0x5fd38d),
    warn: h(0xe8c547),
    err: h(0xef5b5b),
    info: h(0x6cb6eb),
    accent: h(0xd9a95f),
    accent2: h(0x8fc0dd),
};

pub const GRUVBOX: Theme = Theme {
    name: "gruvbox-dark",
    bg: h(0x1d2021),
    fg: h(0xebdbb2),
    title: h(0xfbf1c7),
    hi: h(0xfb4934),
    dim: h(0x665c54),
    gtext: h(0x7c6f64),
    div: h(0x3c3836),
    sel_bg: h(0x504945),
    sel_fg: h(0xfbf1c7),
    sel_dim: h(0x2f2c2a),
    meter_bg: h(0x3c3836),
    box_traffic: h(0x83a598),
    box_core: h(0xb8bb26),
    box_proxy: h(0xfabd2f),
    box_conn: h(0xfb4934),
    box_log: h(0x8ec07c),
    box_profile: h(0xd3869b),
    box_rule: h(0xfe8019),
    box_pop: h(0xa89984),
    g_down: [h(0x0b5563), h(0x458588), h(0x83a598)],
    g_up: [h(0x7a3562), h(0xb16286), h(0xd3869b)],
    g_meter: [h(0xb8bb26), h(0xfabd2f), h(0xfb4934)],
    ok: h(0xb8bb26),
    warn: h(0xfabd2f),
    err: h(0xfb4934),
    info: h(0x83a598),
    accent: h(0xfe8019),
    accent2: h(0x8ec07c),
};

pub const NORD: Theme = Theme {
    name: "nord",
    bg: h(0x2e3440),
    fg: h(0xd8dee9),
    title: h(0xeceff4),
    hi: h(0xbf616a),
    dim: h(0x4c566a),
    gtext: h(0x616e88),
    div: h(0x3b4252),
    sel_bg: h(0x4c566a),
    sel_fg: h(0xeceff4),
    sel_dim: h(0x363c4a),
    meter_bg: h(0x3b4252),
    box_traffic: h(0x81a1c1),
    box_core: h(0xa3be8c),
    box_proxy: h(0xebcb8b),
    box_conn: h(0xbf616a),
    box_log: h(0x88c0d0),
    box_profile: h(0xb48ead),
    box_rule: h(0xd08770),
    box_pop: h(0xd8dee9),
    g_down: [h(0x3b5470), h(0x5e81ac), h(0x88c0d0)],
    g_up: [h(0x5e4a63), h(0x8f6f8f), h(0xc9a3c6)],
    g_meter: [h(0xa3be8c), h(0xebcb8b), h(0xbf616a)],
    ok: h(0xa3be8c),
    warn: h(0xebcb8b),
    err: h(0xbf616a),
    info: h(0x88c0d0),
    accent: h(0xd08770),
    accent2: h(0x88c0d0),
};

pub const TOKYO: Theme = Theme {
    name: "tokyo-night",
    bg: h(0x1a1b26),
    fg: h(0xc0caf5),
    title: h(0xe0e6ff),
    hi: h(0xf7768e),
    dim: h(0x414868),
    gtext: h(0x565f89),
    div: h(0x292e42),
    sel_bg: h(0x364a82),
    sel_fg: h(0xffffff),
    sel_dim: h(0x232433),
    meter_bg: h(0x292e42),
    box_traffic: h(0x7aa2f7),
    box_core: h(0x9ece6a),
    box_proxy: h(0xe0af68),
    box_conn: h(0xf7768e),
    box_log: h(0x7dcfff),
    box_profile: h(0xbb9af7),
    box_rule: h(0xff9e64),
    box_pop: h(0xa9b1d6),
    g_down: [h(0x2a3a6b), h(0x7aa2f7), h(0xb4c8ff)],
    g_up: [h(0x4a2f6b), h(0xbb9af7), h(0xe0ccff)],
    g_meter: [h(0x9ece6a), h(0xe0af68), h(0xf7768e)],
    ok: h(0x9ece6a),
    warn: h(0xe0af68),
    err: h(0xf7768e),
    info: h(0x7dcfff),
    accent: h(0xff9e64),
    accent2: h(0x7dcfff),
};

pub const DAYLIGHT: Theme = Theme {
    name: "daylight",
    bg: h(0xf3f5f7),
    fg: h(0x2b3038),
    title: h(0x0d1117),
    hi: h(0xc0392b),
    dim: h(0x9aa2ac),
    gtext: h(0x87909b),
    div: h(0xd3d9df),
    sel_bg: h(0xcfdcec),
    sel_fg: h(0x0d1117),
    sel_dim: h(0xe3e8ee),
    meter_bg: h(0xdde2e8),
    box_traffic: h(0x5b52c4),
    box_core: h(0x2f8a4a),
    box_proxy: h(0x9a7d12),
    box_conn: h(0xb23b3b),
    box_log: h(0x1f7aa0),
    box_profile: h(0x8a4fb0),
    box_rule: h(0xb0651f),
    box_pop: h(0x59616b),
    g_down: [h(0xc3bdf0), h(0x7d72d6), h(0x352b98)],
    g_up: [h(0xefc2eb), h(0xb866b4), h(0x761c74)],
    g_meter: [h(0x25a35b), h(0xd19b12), h(0xd63333)],
    ok: h(0x1d9152),
    warn: h(0xa87b06),
    err: h(0xc93030),
    info: h(0x1f6fb2),
    accent: h(0x9c560f),
    accent2: h(0x24708f),
};

pub const BUILT_IN: [&Theme; 5] = [&DEFAULT, &GRUVBOX, &NORD, &TOKYO, &DAYLIGHT];

pub fn by_name(name: &str) -> &'static Theme {
    BUILT_IN
        .iter()
        .copied()
        .find(|t| t.name == name)
        .unwrap_or(&DEFAULT)
}

/// Whether the terminal reports truecolor support.
pub fn env_truecolor() -> bool {
    std::env::var("COLORTERM")
        .map(|v| v == "truecolor" || v == "24bit")
        .unwrap_or(false)
}

/// Maps a color to the nearest of the xterm 6×6×6 cube or the gray ramp.
pub fn to_256(c: Rgb) -> u8 {
    const LV: [i32; 6] = [0, 95, 135, 175, 215, 255];
    let (r, g, b) = (c.0 as i32, c.1 as i32, c.2 as i32);
    let ix = |x: i32| -> usize {
        if x < 48 {
            0
        } else if x < 115 {
            1
        } else {
            ((x - 35) / 40) as usize
        }
    };
    let (ir, ig, ib) = (ix(r), ix(g), ix(b));
    let (cr, cg, cb) = (LV[ir], LV[ig], LV[ib]);
    let avg = (r + g + b) / 3;
    let gi = ((avg - 8 + 5) / 10).clamp(0, 23);
    let gv = 8 + 10 * gi;
    let d1 = (r - cr).pow(2) + (g - cg).pow(2) + (b - cb).pow(2);
    let d2 = (r - gv).pow(2) + (g - gv).pow(2) + (b - gv).pow(2);
    if d1 <= d2 {
        (16 + 36 * ir + 6 * ig + ib) as u8
    } else {
        (232 + gi) as u8
    }
}

/// Theme plus the color depth it is drawn in.
#[derive(Debug, Clone)]
pub struct Palette {
    pub t: &'static Theme,
    pub truecolor: bool,
}

impl Palette {
    pub fn c(&self, rgb: Rgb) -> Color {
        if self.truecolor {
            Color::Rgb(rgb.0, rgb.1, rgb.2)
        } else {
            Color::Indexed(to_256(rgb))
        }
    }
}

pub fn grad(stops: &[Rgb; 3], f: f64) -> Rgb {
    let f = f.clamp(0.0, 1.0);
    let p = (f * 200.0).round() / 200.0 * 2.0;
    let i = (p.floor() as usize).min(1);
    let k = p - i as f64;
    let (a, b) = (stops[i], stops[i + 1]);
    let m = |x: u8, y: u8| (x as f64 + (y as f64 - x as f64) * k).round() as u8;
    (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantize() {
        assert_eq!(to_256((0, 0, 0)), 16);
        assert_eq!(to_256((255, 255, 255)), 231);
        assert_eq!(to_256((128, 128, 128)), 244);
        assert_eq!(grad(&DEFAULT.g_meter, 0.0), DEFAULT.g_meter[0]);
        assert_eq!(grad(&DEFAULT.g_meter, 1.0), DEFAULT.g_meter[2]);
    }
}
