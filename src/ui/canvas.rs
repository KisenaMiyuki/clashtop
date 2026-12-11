//! Drawing on the character grid. Mirrors the mockup's grid helpers: every
//! string is measured with [`crate::text::width`], so borders never shift.

use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};

use crate::app::{Click, Hit};
use crate::text::{self, Glyph};
use crate::theme::{Palette, Rgb, Theme};

/// A run of text in one color.
#[derive(Debug, Clone)]
pub struct Part {
    pub text: String,
    pub fg: Rgb,
    pub bold: bool,
    /// Where a line or border segment draws this part, a click does this.
    pub click: Option<Click>,
}

pub fn p(text: impl Into<String>, fg: Rgb) -> Part {
    Part {
        text: text.into(),
        fg,
        bold: false,
        click: None,
    }
}

pub fn pb(text: impl Into<String>, fg: Rgb) -> Part {
    Part {
        text: text.into(),
        fg,
        bold: true,
        click: None,
    }
}

impl Part {
    pub fn on(mut self, c: Click) -> Part {
        self.click = Some(c);
        self
    }
}

/// Gives every part the same click.
pub fn on_all(parts: Vec<Part>, c: Click) -> Vec<Part> {
    parts.into_iter().map(|p| p.on(c)).collect()
}

pub fn parts_width(parts: &[Part]) -> usize {
    parts.iter().map(|p| text::width(&p.text)).sum()
}

pub struct Canvas<'a> {
    pub buf: &'a mut Buffer,
    pub pal: &'a Palette,
    pub t: &'static Theme,
    pub w: u16,
    pub h: u16,
    /// Click targets registered while drawing.
    pub hits: Vec<Hit>,
}

const SKIP: &str = "";

impl<'a> Canvas<'a> {
    pub fn new(buf: &'a mut Buffer, pal: &'a Palette) -> Canvas<'a> {
        let area = buf.area;
        Canvas {
            buf,
            pal,
            t: pal.t,
            w: area.width,
            h: area.height,
            hits: Vec::new(),
        }
    }

    /// Makes `[x, x + w) × [y, y + h)` clickable. A later hit wins where
    /// two overlap.
    pub fn hit(&mut self, x: i32, y: i32, w: usize, h: usize, click: Click) {
        if w > 0 && h > 0 {
            self.hits.push(Hit {
                x,
                y,
                w: w as i32,
                h: h as i32,
                click,
            });
        }
    }

    /// Text drawn from `x0` to `x1`, clickable if the part says so.
    fn part_hit(&mut self, p: &Part, x0: i32, x1: i32, y: i32) {
        if let Some(c) = p.click {
            self.hit(x0, y, (x1 - x0).max(0) as usize, 1, c);
        }
    }

    fn col(&self, c: Rgb) -> Color {
        self.pal.c(c)
    }

    fn inside(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && (x as u16) < self.w && (y as u16) < self.h
    }

    #[allow(clippy::too_many_arguments)]
    /// Puts one cell. A wide character also claims the cell to its right;
    /// overwriting half of a wide character blanks the other half.
    pub fn put(
        &mut self,
        x: i32,
        y: i32,
        ch: char,
        cw: usize,
        fg: Option<Rgb>,
        bg: Option<Rgb>,
        bold: bool,
    ) {
        if !self.inside(x, y) {
            return;
        }
        let (ux, uy) = (x as u16, y as u16);
        // break up a wide character this cell is the right half of
        if ux > 0 && self.buf[(ux, uy)].symbol() == SKIP {
            self.buf[(ux - 1, uy)].set_symbol(" ");
        }
        if text::width(self.buf[(ux, uy)].symbol()) == 2 && ux + 1 < self.w {
            self.buf[(ux + 1, uy)].set_symbol(" ");
        }
        if cw == 2 && ux + 1 >= self.w {
            // no room for the right half
            self.put(x, y, ' ', 1, fg, bg, bold);
            return;
        }
        let fgc = fg.map(|c| self.col(c));
        let bgc = bg.map(|c| self.col(c));
        {
            let cell = &mut self.buf[(ux, uy)];
            cell.set_char(ch);
            if let Some(f) = fgc {
                cell.set_fg(f);
            }
            if let Some(b) = bgc {
                cell.set_bg(b);
            }
            if bold {
                cell.modifier.insert(Modifier::BOLD);
            } else {
                cell.modifier.remove(Modifier::BOLD);
            }
        }
        if cw == 2 {
            let nx = ux + 1;
            if text::width(self.buf[(nx, uy)].symbol()) == 2 && nx + 1 < self.w {
                self.buf[(nx + 1, uy)].set_symbol(" ");
            }
            let cell = &mut self.buf[(nx, uy)];
            cell.set_symbol(SKIP);
            if let Some(b) = bgc {
                cell.set_bg(b);
            }
        }
    }

    pub fn put_char(&mut self, x: i32, y: i32, ch: char, fg: Rgb) {
        self.put(x, y, ch, text::char_width(ch).max(1), Some(fg), None, false);
    }

    /// Draws text from `x`; returns the x after it. Flags become badges.
    pub fn tx(&mut self, x: i32, y: i32, s: &str, fg: Rgb, bold: bool) -> i32 {
        self.tx_bg(x, y, s, fg, None, bold)
    }

    pub fn tx_bg(
        &mut self,
        mut x: i32,
        y: i32,
        s: &str,
        fg: Rgb,
        bg: Option<Rgb>,
        bold: bool,
    ) -> i32 {
        for g in text::glyphs(s) {
            if x >= self.w as i32 {
                break;
            }
            match g {
                Glyph::Char(c, w) => self.put(x, y, c, w, Some(fg), bg, bold),
                Glyph::Badge(cc) => self.badge(x, y, cc),
            }
            x += g.width() as i32;
        }
        x
    }

    /// Text cut or padded to exactly `w` cells.
    pub fn tx_fit(&mut self, x: i32, y: i32, s: &str, w: usize, fg: Rgb, bold: bool) -> i32 {
        self.tx(x, y, &text::fit_left(s, w), fg, bold)
    }

    pub fn tx_right(&mut self, x: i32, y: i32, s: &str, w: usize, fg: Rgb, bold: bool) -> i32 {
        self.tx(x, y, &text::fit_right(s, w), fg, bold)
    }

    /// A two-cell country-code badge.
    pub fn badge(&mut self, x: i32, y: i32, cc: [char; 2]) {
        let (fg, bg) = (self.t.bg, self.t.accent2);
        self.put(x, y, cc[0], 1, Some(fg), Some(bg), true);
        self.put(x + 1, y, cc[1], 1, Some(fg), Some(bg), true);
    }

    /// Parts on one line, cut with `…` to at most `w` cells. Returns the width used.
    pub fn line(&mut self, x: i32, y: i32, w: usize, parts: &[Part]) -> usize {
        let total = parts_width(parts);
        if total <= w {
            let mut cx = x;
            for p in parts {
                let x0 = cx;
                cx = self.tx(cx, y, &p.text, p.fg, p.bold);
                self.part_hit(p, x0, cx, y);
            }
            return total;
        }
        if w == 0 {
            return 0;
        }
        let mut budget = w - 1;
        let mut cx = x;
        let mut last = self.t.dim;
        for p in parts {
            let pw = text::width(&p.text);
            last = p.fg;
            let x0 = cx;
            if pw <= budget {
                cx = self.tx(cx, y, &p.text, p.fg, p.bold);
                self.part_hit(p, x0, cx, y);
                budget -= pw;
            } else {
                let cut = text::truncate(&p.text, budget + 1);
                let cut = cut.trim_end_matches('…');
                cx = self.tx(cx, y, cut, p.fg, p.bold);
                self.part_hit(p, x0, cx + 1, y);
                break;
            }
        }
        self.tx(cx, y, "…", last, false);
        w
    }

    /// Parts aligned to the right end of `[x, x + w)`.
    pub fn rline(&mut self, x: i32, y: i32, w: usize, parts: &[Part]) -> usize {
        let pw = parts_width(parts).min(w);
        self.line(x + (w - pw) as i32, y, pw, parts)
    }

    pub fn bg_row(&mut self, x: i32, y: i32, w: usize, bg: Rgb) {
        let c = self.col(bg);
        for i in x..x + w as i32 {
            if self.inside(i, y) {
                self.buf[(i as u16, y as u16)].set_bg(c);
            }
        }
    }

    /// Clears a rectangle to the theme background.
    pub fn fill(&mut self, x: i32, y: i32, w: u16, h: u16) {
        let (fg, bg) = (self.col(self.t.fg), self.col(self.t.bg));
        for j in y..y + h as i32 {
            // a wide character cut by either edge loses its other half too, or the
            // terminal would still draw it across the edge
            if self.inside(x, j) && x > 0 && self.buf[(x as u16, j as u16)].symbol() == SKIP {
                self.buf[(x as u16 - 1, j as u16)].set_symbol(" ");
            }
            let r = x + w as i32;
            if self.inside(r, j) && self.buf[(r as u16, j as u16)].symbol() == SKIP {
                self.buf[(r as u16, j as u16)].set_symbol(" ");
            }
            for i in x..x + w as i32 {
                if self.inside(i, j) {
                    let cell = &mut self.buf[(i as u16, j as u16)];
                    cell.set_symbol(" ");
                    cell.set_fg(fg);
                    cell.set_bg(bg);
                    cell.modifier = Modifier::empty();
                }
            }
        }
    }

    pub fn clear_all(&mut self) {
        self.fill(0, 0, self.w, self.h);
    }

    /// A rounded box, its inside cleared.
    pub fn frame(&mut self, x: i32, y: i32, w: u16, h: u16, col: Rgb) {
        if w < 2 || h < 2 {
            return;
        }
        self.fill(x, y, w, h);
        let (r, b) = (x + w as i32 - 1, y + h as i32 - 1);
        self.put_char(x, y, '╭', col);
        self.put_char(r, y, '╮', col);
        self.put_char(x, b, '╰', col);
        self.put_char(r, b, '╯', col);
        for i in x + 1..r {
            self.put_char(i, y, '─', col);
            self.put_char(i, b, '─', col);
        }
        for j in y + 1..b {
            self.put_char(x, j, '│', col);
            self.put_char(r, j, '│', col);
        }
    }

    /// A border segment `┐parts┌` (top) or `┘parts└` (bottom). Returns its width.
    pub fn seg(&mut self, x: i32, y: i32, parts: &[Part], col: Rgb, bottom: bool) -> usize {
        self.put_char(x, y, if bottom { '┘' } else { '┐' }, col);
        let mut cx = x + 1;
        for p in parts {
            let x0 = cx;
            cx = self.tx(cx, y, &p.text, p.fg, p.bold);
            self.part_hit(p, x0, cx, y);
        }
        self.put_char(cx, y, if bottom { '└' } else { '┌' }, col);
        (cx + 1 - x) as usize
    }

    #[allow(clippy::too_many_arguments)]
    /// A box with a title, right-side segments and bottom key hints. Segments
    /// that don't fit are dropped from the end, never drawn over the border.
    pub fn boxed(&mut self, x: i32, y: i32, w: u16, h: u16, col: Rgb, title: &[Part], o: BoxOpts) {
        self.frame(x, y, w, h, col);
        let right_edge = x + w as i32 - 2;
        let mut lx = x + 2;
        if !title.is_empty() && parts_width(title) + 2 <= w.saturating_sub(4) as usize {
            lx += self.seg(lx, y, title, col, false) as i32 + 1;
        }
        let mut rx = right_edge;
        for s in o.right.iter().rev() {
            let sw = parts_width(s) as i32 + 2;
            if rx - sw < lx {
                break;
            }
            self.seg(rx - sw, y, s, col, false);
            rx -= sw + 1;
        }
        let by = y + h as i32 - 1;
        let mut bx = x + 2;
        for s in &o.bottom {
            let sw = parts_width(s) as i32 + 2;
            if bx + sw > right_edge {
                break;
            }
            self.seg(bx, by, s, col, true);
            bx += sw + 1;
        }
        let mut rx = right_edge;
        for s in o.bottom_right.iter().rev() {
            let sw = parts_width(s) as i32 + 2;
            if rx - sw < bx {
                break;
            }
            self.seg(rx - sw, by, s, col, true);
            rx -= sw + 1;
        }
    }

    /// A horizontal meter of `■` cells, colored along a gradient or solid.
    pub fn meter(
        &mut self,
        x: i32,
        y: i32,
        w: usize,
        frac: f64,
        stops: Option<&[Rgb; 3]>,
        solid: Option<Rgb>,
    ) {
        let n = if frac > 0.0 {
            ((frac.clamp(0.0, 1.0) * w as f64).round() as usize).max(1)
        } else {
            0
        };
        for i in 0..w {
            let c = if i < n {
                match (solid, stops) {
                    (Some(s), _) => s,
                    (None, Some(st)) => crate::theme::grad(
                        st,
                        if w > 1 {
                            i as f64 / (w - 1) as f64
                        } else {
                            0.0
                        },
                    ),
                    _ => self.t.fg,
                }
            } else {
                self.t.meter_bg
            };
            self.put_char(x + i as i32, y, '■', c);
        }
    }

    /// A braille graph, two samples per cell, newest at the right. `invert`
    /// grows downward from the top edge.
    #[allow(clippy::too_many_arguments)]
    pub fn graph(
        &mut self,
        x: i32,
        y: i32,
        w: usize,
        h: usize,
        data: &[f64],
        max: f64,
        stops: &[Rgb; 3],
        invert: bool,
    ) {
        const LB: [u32; 4] = [0x01, 0x02, 0x04, 0x40];
        const RB: [u32; 4] = [0x08, 0x10, 0x20, 0x80];
        let n = data.len() as i64;
        let dots = (h * 4) as f64;
        let level = |v: f64| -> usize {
            if v > 0.0 && max > 0.0 {
                ((v / max * dots).round() as usize).max(1)
            } else {
                0
            }
        };
        for cx in 0..w {
            let i1 = n - 2 * w as i64 + 2 * cx as i64;
            let v1 = if i1 >= 0 { data[i1 as usize] } else { 0.0 };
            let v2 = if i1 + 1 >= 0 && i1 + 1 < n {
                data[(i1 + 1) as usize]
            } else {
                0.0
            };
            let (h1, h2) = (level(v1), level(v2));
            for r in 0..h {
                let mut bits = 0u32;
                for j in 0..4 {
                    let lvl = if invert {
                        r * 4 + j
                    } else {
                        (h - 1 - r) * 4 + (3 - j)
                    };
                    if lvl < h1 {
                        bits |= LB[j];
                    }
                    if lvl < h2 {
                        bits |= RB[j];
                    }
                }
                if bits != 0 {
                    let f = (if invert { r } else { h - 1 - r }) as f64 / (h.max(2) - 1) as f64;
                    let ch = char::from_u32(0x2800 + bits).unwrap_or(' ');
                    let c = crate::theme::grad(stops, f);
                    self.put(x + cx as i32, y + r as i32, ch, 1, Some(c), None, false);
                }
            }
        }
    }

    pub fn symbol_at(&self, x: i32, y: i32) -> &str {
        if self.inside(x, y) {
            self.buf[(x as u16, y as u16)].symbol()
        } else {
            ""
        }
    }
}

#[derive(Default)]
pub struct BoxOpts {
    pub right: Vec<Vec<Part>>,
    pub bottom: Vec<Vec<Part>>,
    pub bottom_right: Vec<Vec<Part>>,
}

/// Columns for a table: fixed ones are dropped by priority (highest number
/// first) until everything fits; flex columns share what is left.
#[derive(Debug, Clone)]
pub struct Col {
    pub id: &'static str,
    pub title: String,
    pub w: usize,
    pub flex: usize,
    pub min: usize,
    pub pri: u8,
    pub right: bool,
    pub x: usize,
}

impl Col {
    pub fn fixed(id: &'static str, title: impl Into<String>, w: usize, pri: u8) -> Col {
        Col {
            id,
            title: title.into(),
            w,
            flex: 0,
            min: 0,
            pri,
            right: false,
            x: 0,
        }
    }
    pub fn flex(id: &'static str, title: impl Into<String>, flex: usize, min: usize) -> Col {
        Col {
            id,
            title: title.into(),
            w: 0,
            flex,
            min,
            pri: 0,
            right: false,
            x: 0,
        }
    }
    pub fn right(mut self) -> Col {
        self.right = true;
        self
    }
}

pub fn layout_cols(cols: Vec<Col>, w: usize) -> Vec<Col> {
    let mut use_: Vec<Col> = cols;
    let need = |u: &[Col]| {
        u.iter()
            .map(|c| if c.flex > 0 { c.min } else { c.w })
            .sum::<usize>()
            + u.len().saturating_sub(1)
    };
    while need(&use_) > w {
        let cand = use_
            .iter()
            .enumerate()
            .filter(|(_, c)| c.flex == 0 && c.pri > 0)
            .max_by_key(|(_, c)| c.pri)
            .map(|(i, _)| i);
        match cand {
            Some(i) => {
                use_.remove(i);
            }
            None => break,
        }
    }
    let fixed: usize = use_
        .iter()
        .map(|c| if c.flex > 0 { 0 } else { c.w })
        .sum::<usize>()
        + use_.len().saturating_sub(1);
    let tf: usize = use_.iter().map(|c| c.flex).sum();
    let rem = w.saturating_sub(fixed);
    let mut left = rem;
    let nflex = use_.iter().filter(|c| c.flex > 0).count();
    let mut k = 0;
    for c in use_.iter_mut().filter(|c| c.flex > 0) {
        k += 1;
        c.w = if k == nflex {
            left
        } else {
            rem * c.flex / tf.max(1)
        };
        left -= c.w;
    }
    let mut cx = 0;
    for c in use_.iter_mut() {
        c.x = cx;
        cx += c.w + 1;
    }
    use_
}

/// First visible row so the selection stays near the middle.
pub fn scroll_to(sel: usize, vis: usize, len: usize) -> usize {
    if vis == 0 {
        return 0;
    }
    sel.saturating_sub(vis / 2).min(len.saturating_sub(vis))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{DEFAULT, Palette};
    use ratatui::layout::Rect;

    fn row(buf: &Buffer, y: u16) -> String {
        (0..buf.area.width)
            .map(|x| buf[(x, y)].symbol().to_string())
            .collect()
    }

    #[test]
    fn wide_text_keeps_borders() {
        let pal = Palette {
            t: &DEFAULT,
            truecolor: true,
        };
        let mut buf = Buffer::empty(Rect::new(0, 0, 20, 3));
        let mut c = Canvas::new(&mut buf, &pal);
        c.frame(0, 0, 20, 3, DEFAULT.fg);
        let w = c.line(1, 1, 18, &[p("🇭🇰 香港 01 IEPL extra long", DEFAULT.fg)]);
        assert_eq!(w, 18);
        assert_eq!(text::width(&row(&buf, 1)), 20);
        assert!(row(&buf, 1).ends_with("│"));
        assert!(row(&buf, 1).starts_with("│HK 香港"));
    }

    #[test]
    fn box_over_wide_text_keeps_its_border() {
        let pal = Palette {
            t: &DEFAULT,
            truecolor: true,
        };
        let mut buf = Buffer::empty(Rect::new(0, 0, 12, 3));
        let mut c = Canvas::new(&mut buf, &pal);
        c.tx(0, 1, "バックグラウンド", DEFAULT.fg, false);
        // the box edge at x = 5 lands on the right half of グ (cells 4-5)
        c.frame(5, 0, 5, 3, DEFAULT.fg);
        let r = row(&buf, 1);
        assert_eq!(text::width(&r), 12, "{r:?}");
        assert!(r.starts_with("バッ │   │"), "{r:?}");
    }

    #[test]
    fn clickable_parts_register_where_drawn() {
        use crossterm::event::KeyCode;
        let pal = Palette {
            t: &DEFAULT,
            truecolor: true,
        };
        let mut buf = Buffer::empty(Rect::new(0, 0, 30, 3));
        let mut c = Canvas::new(&mut buf, &pal);
        let y = Click::Key(KeyCode::Char('y'));
        // "ab" then a clickable "yes", then a clickable part cut by the width
        c.line(
            2,
            1,
            8,
            &[
                p("ab", DEFAULT.fg),
                p("yes", DEFAULT.fg).on(y),
                p("long", DEFAULT.fg).on(Click::Inside),
            ],
        );
        let spans: Vec<_> = c.hits.iter().map(|h| (h.x, h.y, h.w, h.click)).collect();
        assert_eq!(spans, vec![(4, 1, 3, y), (7, 1, 3, Click::Inside)]);
        // a border segment: the corners are not part of it
        c.hits.clear();
        c.seg(
            0,
            0,
            &on_all(vec![pb("y", DEFAULT.hi), p(" yes", DEFAULT.fg)], y),
            DEFAULT.fg,
            false,
        );
        let spans: Vec<_> = c.hits.iter().map(|h| (h.x, h.w)).collect();
        assert_eq!(spans, vec![(1, 1), (2, 4)]);
    }

    #[test]
    fn columns_drop_by_priority() {
        let cols = layout_cols(
            vec![
                Col::flex("host", "host", 1, 10),
                Col::fixed("a", "a", 8, 2),
                Col::fixed("b", "b", 8, 1),
            ],
            25,
        );
        let ids: Vec<_> = cols.iter().map(|c| c.id).collect();
        assert_eq!(ids, vec!["host", "b"]);
        assert_eq!(cols[0].w + cols[1].w + 1, 25);
    }
}
