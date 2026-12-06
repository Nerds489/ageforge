//! The look and feel of the game, after the Textual interface it began as: a header, a footer of key bindings,
//! buttons in rows (green to go, blue for god mode, amber to stop, red for what cannot be undone), input boxes,
//! drop-down selects, striped tables, tabs underlined in amber, a progress bar, and notices that slide in at the top
//! right. Everything can be clicked; Tab and Shift+Tab move between controls; Enter or Space presses a button.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::Frame;
use serde_json::Value;

// ---------------------------------------------------------------- the theme (Textual's dark theme)
pub const BG: Color = Color::Rgb(18, 18, 18);
pub const SURFACE: Color = Color::Rgb(30, 30, 30);
pub const PANEL: Color = Color::Rgb(36, 41, 47);
pub const BOOST: Color = Color::Rgb(44, 44, 48);
pub const TEXT: Color = Color::Rgb(224, 224, 224);
pub const MUTED: Color = Color::Rgb(138, 138, 138);
pub const PRIMARY: Color = Color::Rgb(1, 120, 212);
pub const ACCENT: Color = Color::Rgb(255, 166, 43);
pub const SUCCESS: Color = Color::Rgb(78, 191, 113);
pub const WARNING: Color = Color::Rgb(255, 166, 43);
pub const ERROR: Color = Color::Rgb(186, 60, 91);
pub const MAGENTA: Color = Color::Rgb(200, 80, 200);

#[derive(Clone, Copy, PartialEq)]
pub enum Variant { Default, Success, Primary, Warning, Error }

fn shade(c: Color, f: f64) -> Color {
    if let Color::Rgb(r, g, b) = c { let s = |x: u8| ((x as f64 * f).clamp(0.0, 255.0)) as u8; Color::Rgb(s(r), s(g), s(b)) } else { c }
}

fn variant_colors(v: Variant) -> (Color, Color) {
    match v {
        Variant::Default => (Color::Rgb(58, 58, 64), TEXT),
        Variant::Success => (SUCCESS, Color::Rgb(16, 16, 16)),
        Variant::Primary => (PRIMARY, Color::White),
        Variant::Warning => (WARNING, Color::Rgb(16, 16, 16)),
        Variant::Error => (ERROR, Color::White),
    }
}

/// A drop-down: one choice (or several, as a checklist), with a search line when it is long.
#[derive(Clone)]
pub struct Select {
    pub prompt: String,
    pub opts: Vec<(String, Value, String)>, // label, value, help
    pub sel: Option<usize>,
    pub multi: bool,
    pub checked: Vec<bool>,
    pub query: String,
    pub hl: usize,
}

impl Select {
    pub fn new(prompt: &str, opts: Vec<(String, Value, String)>) -> Select {
        let n = opts.len();
        Select { prompt: prompt.into(), opts, sel: None, multi: false, checked: vec![false; n], query: String::new(), hl: 0 }
    }
    pub fn with(mut self, v: Value) -> Select { self.sel = self.opts.iter().position(|o| o.1 == v); self }
    pub fn first(mut self) -> Select { if !self.opts.is_empty() { self.sel = Some(0); } self }
    pub fn checklist(prompt: &str, opts: Vec<(String, Value, String)>, on: &[Value]) -> Select {
        let mut s = Select::new(prompt, opts);
        s.multi = true;
        s.checked = s.opts.iter().map(|o| on.contains(&o.1)).collect();
        s
    }
    pub fn value(&self) -> Option<Value> { self.sel.map(|i| self.opts[i].1.clone()) }
    pub fn values(&self) -> Vec<Value> { (0..self.opts.len()).filter(|&i| self.checked[i]).map(|i| self.opts[i].1.clone()).collect() }
    pub fn shown(&self) -> String {
        if self.multi {
            let names: Vec<&str> = (0..self.opts.len()).filter(|&i| self.checked[i]).map(|i| self.opts[i].0.split(" (").next().unwrap_or("")).collect();
            if names.is_empty() { String::new() } else { names.join(", ") }
        } else { self.sel.map(|i| self.opts[i].0.clone()).unwrap_or_default() }
    }
    fn visible(&self) -> Vec<usize> {
        let q = self.query.to_lowercase();
        (0..self.opts.len()).filter(|&i| q.is_empty() || self.opts[i].0.to_lowercase().contains(&q)).collect()
    }
}

pub struct Toast { pub text: String, pub error: bool, pub at: Instant }

/// The controls of one screen: their states, where they were drawn, and which has the focus.
#[derive(Default)]
pub struct Ui {
    pub focus: String,
    pub order: Vec<String>,
    pub hits: Vec<(Rect, String)>,
    pub inputs: HashMap<String, String>,
    pub selects: HashMap<String, Select>,
    pub open: Option<String>,
    drop_rect: Option<Rect>,
    pub scroll: HashMap<String, usize>,
    pub cursor: HashMap<String, usize>,
    /// For each reader, the first of its lines on screen; a control that has one is a reader.
    pub tops: HashMap<String, usize>,
    /// How many lines each reader had when last drawn, so one read from the bottom stays with the newest.
    seen: HashMap<String, usize>,
    /// The first row each list and table drew, so a click lands on the row under the pointer.
    starts: HashMap<String, usize>,
}

/// A run of text in a reader's line. One with a `link` is a door: a click on any part of it presses `door:<link>`.
#[derive(Clone)]
pub struct Seg { pub text: String, pub style: Style, pub link: Option<usize> }

impl Seg {
    pub fn new(text: impl Into<String>, style: Style) -> Seg { Seg { text: text.into(), style, link: None } }
    pub fn plain(text: impl Into<String>) -> Seg { Seg::new(text, Style::default().fg(TEXT)) }
    pub fn dim(text: impl Into<String>) -> Seg { Seg::new(text, Style::default().fg(MUTED)) }
    pub fn door(text: impl Into<String>, style: Style, link: usize) -> Seg { Seg { text: text.into(), style, link: Some(link) } }
}

/// A line of runs folded to a width, broken between words; a door that folds is a door on both rows.
pub fn flow(segs: Vec<Seg>, width: usize) -> Vec<Vec<Seg>> {
    let w = width.max(10);
    let mut rows: Vec<Vec<Seg>> = vec![vec![]];
    let mut n = 0;
    let mut put = |text: String, style: Style, link: Option<usize>, rows: &mut Vec<Vec<Seg>>| {
        let mut text = text;
        loop {
            let len = text.chars().count();
            if n + len <= w { if len > 0 { n += len; rows.last_mut().unwrap().push(Seg { text, style, link }); } return; }
            if n > 0 { rows.push(vec![]); n = 0; continue; }
            // longer than a whole row: cut it
            let head: String = text.chars().take(w).collect();
            let rest: String = text.chars().skip(w).collect();
            rows.last_mut().unwrap().push(Seg { text: head, style, link });
            rows.push(vec![]);
            text = rest;
        }
    };
    for s in segs {
        let mut word = String::new();
        for ch in s.text.chars() {
            word.push(ch);
            if ch == ' ' { put(std::mem::take(&mut word), s.style, s.link, &mut rows); }
        }
        if !word.is_empty() { put(word, s.style, s.link, &mut rows); }
    }
    if rows.len() > 1 && rows.last().is_some_and(|r| r.is_empty()) { rows.pop(); }
    rows
}

pub enum Act { None, Pressed(String), Changed(String), Scrolled }

impl Ui {
    pub fn begin(&mut self) { self.order.clear(); self.hits.clear(); }
    /// The part of a control's rectangle that is on the screen, or None when none of it is. Every widget draws
    /// through this, so a layout that runs past the terminal's edge loses rows instead of ending the game.
    fn on_screen(f: &Frame, r: Rect) -> Option<Rect> {
        let c = r.intersection(f.area());
        if c.width == 0 || c.height == 0 { None } else { Some(c) }
    }
    /// The same for a control with a border: it needs its three rows, or it is left out.
    fn boxed_on_screen(f: &Frame, r: Rect) -> Option<Rect> { Self::on_screen(f, r).filter(|c| c.height >= 3 && c.width >= 6) }
    /// A region that takes the focus and the arrow keys without being one of the widgets below (the map).
    pub fn pane(&mut self, f: &mut Frame, r: Rect, id: &str) { if let Some(r) = Self::on_screen(f, r) { self.reg(id, r, true); } }
    fn reg(&mut self, id: &str, r: Rect, focusable: bool) {
        self.hits.push((r, id.to_string()));
        if focusable { self.order.push(id.to_string()); }
        if self.focus.is_empty() && focusable { self.focus = id.to_string(); }
    }
    pub fn focused(&self, id: &str) -> bool { self.focus == id }
    pub fn input(&self, id: &str) -> String { self.inputs.get(id).cloned().unwrap_or_default() }
    pub fn set_input(&mut self, id: &str, v: &str) { self.inputs.insert(id.into(), v.into()); }
    pub fn sel(&self, id: &str) -> Option<Value> { self.selects.get(id).and_then(|s| s.value()) }
    pub fn checked(&self, id: &str) -> Vec<Value> { self.selects.get(id).map(|s| s.values()).unwrap_or_default() }
    pub fn scroll_of(&self, id: &str) -> usize { self.scroll.get(id).copied().unwrap_or(0) }
    pub fn cursor_of(&self, id: &str) -> usize { self.cursor.get(id).copied().unwrap_or(0) }

    // ---------------------------------------------------------------- drawing
    pub fn button(&mut self, f: &mut Frame, r: Rect, id: &str, label: &str, v: Variant) {
        let Some(r) = Self::on_screen(f, r) else { return };
        self.reg(id, r, true);
        let (bg, fg) = variant_colors(v);
        let focus = self.focused(id);
        let bg = if focus { shade(bg, 1.25) } else { bg };
        let buf = f.buffer_mut();
        fill(buf, r, bg);
        if r.height >= 3 {
            for x in r.x..r.x + r.width {
                buf[(x, r.y)].set_symbol("▔").set_style(Style::default().fg(shade(bg, 1.45)).bg(bg));
                buf[(x, r.y + r.height - 1)].set_symbol("▁").set_style(Style::default().fg(shade(bg, 0.55)).bg(bg));
            }
        }
        let style = Style::default().fg(fg).bg(bg).add_modifier(Modifier::BOLD).add_modifier(if focus { Modifier::UNDERLINED } else { Modifier::empty() });
        center(buf, r, r.y + r.height / 2, label, style);
    }

    pub fn text_input(&mut self, f: &mut Frame, r: Rect, id: &str, placeholder: &str) {
        let Some(r) = Self::boxed_on_screen(f, r) else { return };
        self.reg(id, r, true);
        let focus = self.focused(id);
        boxed(f.buffer_mut(), r, if focus { ACCENT } else { Color::Rgb(70, 70, 76) }, SURFACE);
        let v = self.input(id);
        let inner = inner1(r);
        let buf = f.buffer_mut();
        if v.is_empty() {
            buf.set_stringn(inner.x, inner.y, placeholder, inner.width as usize, Style::default().fg(MUTED).bg(SURFACE));
            if focus { buf.set_string(inner.x, inner.y, "▏", Style::default().fg(ACCENT).bg(SURFACE)); }
        } else {
            let w = inner.width as usize;
            let shown: String = if v.chars().count() + 1 > w { v.chars().skip(v.chars().count() + 1 - w).collect() } else { v.clone() };
            buf.set_stringn(inner.x, inner.y, &shown, w, Style::default().fg(TEXT).bg(SURFACE));
            if focus { let x = inner.x + shown.chars().count() as u16; if x < inner.x + inner.width { buf.set_string(x, inner.y, "▏", Style::default().fg(ACCENT).bg(SURFACE)); } }
        }
    }

    /// A box of several lines of text (its id starts `ta:`): Enter starts a new line, and the lines are wrapped to the
    /// box, the newest shown when they outgrow it.
    pub fn text_area(&mut self, f: &mut Frame, r: Rect, id: &str, placeholder: &str) {
        let Some(r) = Self::boxed_on_screen(f, r) else { return };
        self.reg(id, r, true);
        let focus = self.focused(id);
        boxed(f.buffer_mut(), r, if focus { ACCENT } else { Color::Rgb(70, 70, 76) }, SURFACE);
        let v = self.input(id);
        let inner = inner1(r);
        let (w, h) = (inner.width.max(1) as usize, inner.height as usize);
        let buf = f.buffer_mut();
        if v.is_empty() {
            for (i, l) in placeholder.split('\n').take(h).enumerate() { buf.set_stringn(inner.x, inner.y + i as u16, l, w, Style::default().fg(MUTED).bg(SURFACE)); }
            if focus { buf.set_string(inner.x, inner.y, "▏", Style::default().fg(ACCENT).bg(SURFACE)); }
            return;
        }
        // each line of the text, cut into rows as wide as the box (the last row keeps a cell for the cursor)
        let mut rows: Vec<String> = vec![];
        for line in v.split('\n') {
            let cs: Vec<char> = line.chars().collect();
            if cs.is_empty() { rows.push(String::new()); continue; }
            for chunk in cs.chunks(w) { rows.push(chunk.iter().collect()); }
        }
        if rows.last().is_some_and(|l| l.chars().count() >= w) { rows.push(String::new()); }
        let first = rows.len().saturating_sub(h);
        for (i, l) in rows[first..].iter().enumerate() { buf.set_stringn(inner.x, inner.y + i as u16, l, w, Style::default().fg(TEXT).bg(SURFACE)); }
        if focus {
            let last = rows.len() - first - 1;
            let x = inner.x + rows.last().map(|l| l.chars().count()).unwrap_or(0) as u16;
            if x < inner.x + inner.width && last < h { buf.set_string(x, inner.y + last as u16, "▏", Style::default().fg(ACCENT).bg(SURFACE)); }
        }
    }

    pub fn select(&mut self, f: &mut Frame, r: Rect, id: &str) {
        let Some(r) = Self::boxed_on_screen(f, r) else { return };
        self.reg(id, r, true);
        let focus = self.focused(id);
        boxed(f.buffer_mut(), r, if focus { ACCENT } else { Color::Rgb(70, 70, 76) }, SURFACE);
        let Some(s) = self.selects.get(id) else { return };
        let inner = inner1(r);
        let shown = s.shown();
        let (t, st) = if shown.is_empty() { (s.prompt.clone(), Style::default().fg(MUTED).bg(SURFACE)) } else { (shown, Style::default().fg(TEXT).bg(SURFACE)) };
        let buf = f.buffer_mut();
        buf.set_stringn(inner.x, inner.y, &t, inner.width.saturating_sub(2) as usize, st);
        buf.set_string(inner.x + inner.width.saturating_sub(1), inner.y, if self.open.as_deref() == Some(id) { "▲" } else { "▼" }, Style::default().fg(if focus { ACCENT } else { MUTED }).bg(SURFACE));
        if self.open.as_deref() == Some(id) { self.drop_rect = Some(r); }
    }

    /// The open drop-down, drawn over everything else.
    pub fn dropdown(&mut self, f: &mut Frame) {
        let (Some(id), Some(anchor)) = (self.open.clone(), self.drop_rect.take()) else { return };
        let Some(s) = self.selects.get(&id) else { return };
        let area = f.area();
        let vis = s.visible();
        let want = (vis.len() as u16 + 2 + if s.opts.len() > 8 { 1 } else { 0 } + if s.multi { 1 } else { 0 }).min(18);
        let below = area.height.saturating_sub(anchor.y + anchor.height);
        let y = if below >= want.min(8) { anchor.y + anchor.height } else { anchor.y.saturating_sub(want) };
        let h = want.min(if below >= want.min(8) { below } else { anchor.y }).max(3);
        let w = anchor.width.max(36).min(area.width.saturating_sub(anchor.x));
        let r = Rect { x: anchor.x, y, width: w, height: h }.intersection(area);
        if r.height < 3 || r.width < 6 { return; }
        let buf = f.buffer_mut();
        boxed(buf, r, ACCENT, PANEL);
        let inner = inner1(r);
        let mut row = inner.y;
        if s.opts.len() > 8 {
            buf.set_stringn(inner.x, row, format!("search: {}▏", s.query), inner.width as usize, Style::default().fg(ACCENT).bg(PANEL));
            row += 1;
        }
        let rows = ((inner.y + inner.height).saturating_sub(row) as usize).saturating_sub(if s.multi { 1 } else { 0 });
        let start = s.hl.saturating_sub(rows.saturating_sub(1));
        for (n, &i) in vis.iter().enumerate().skip(start).take(rows) {
            let on = n == s.hl;
            let mark = if s.multi { if s.checked[i] { "[x] " } else { "[ ] " } } else if Some(i) == s.sel { "● " } else { "  " };
            let st = if on { Style::default().fg(Color::White).bg(PRIMARY).add_modifier(Modifier::BOLD) } else { Style::default().fg(TEXT).bg(PANEL) };
            buf.set_stringn(inner.x, row, format!("{mark}{:<w$}", s.opts[i].0, w = inner.width as usize), inner.width as usize, st);
            self.hits.push((Rect { x: inner.x, y: row, width: inner.width, height: 1 }, format!("{id}#{n}")));
            row += 1;
        }
        if s.multi { buf.set_stringn(inner.x, inner.y + inner.height - 1, "Space ticks · Enter or Esc closes", inner.width as usize, Style::default().fg(MUTED).bg(PANEL)); }
        if let Some(&i) = vis.get(s.hl) {
            let help = &s.opts[i].2;
            if !help.is_empty() && r.y + r.height < area.height {
                let hr = Rect { x: r.x, y: r.y + r.height, width: r.width, height: 1 };
                buf.set_stringn(hr.x, hr.y, format!(" {help}"), hr.width as usize, Style::default().fg(Color::Black).bg(ACCENT));
            }
        }
    }

    /// A list you can pick from (an OptionList).
    pub fn option_list(&mut self, f: &mut Frame, r: Rect, id: &str, items: &[String]) {
        let Some(r) = Self::boxed_on_screen(f, r) else { return };
        self.reg(id, r, true);
        let focus = self.focused(id);
        boxed(f.buffer_mut(), r, if focus { ACCENT } else { Color::Rgb(70, 70, 76) }, SURFACE);
        let inner = inner1(r);
        let cur = self.cursor_of(id).min(items.len().saturating_sub(1));
        self.cursor.insert(id.into(), cur); // kept in range, so End and a held Down do not run the cursor past the list
        let h = inner.height as usize;
        let start = cur.saturating_sub(h.saturating_sub(1));
        self.starts.insert(id.into(), start);
        let buf = f.buffer_mut();
        for (n, it) in items.iter().enumerate().skip(start).take(h) {
            let y = inner.y + (n - start) as u16;
            let st = if n == cur { Style::default().fg(Color::White).bg(if focus { PRIMARY } else { Color::Rgb(50, 60, 80) }).add_modifier(Modifier::BOLD) } else { Style::default().fg(TEXT).bg(SURFACE) };
            buf.set_stringn(inner.x, y, format!("{:<w$}", it, w = inner.width as usize), inner.width as usize, st);
        }
    }

    /// A table with a bold header, zebra stripes and (optionally) a row cursor.
    pub fn table(&mut self, f: &mut Frame, r: Rect, id: &str, header: &[&str], rows: &[Vec<String>], widths: &[u16], cursor: bool) {
        let Some(r) = Self::on_screen(f, r) else { return };
        self.reg(id, r, true);
        let buf = f.buffer_mut();
        fill(buf, r, BG);
        let mut x = r.x;
        let cols: Vec<(u16, u16)> = widths.iter().map(|&w| { let c = (x, w); x += w + 1; c }).collect();
        let line = |buf: &mut Buffer, y: u16, cells: &[String], st: Style| {
            fill(buf, Rect { x: r.x, y, width: r.width, height: 1 }, st.bg.unwrap_or(BG));
            for (i, c) in cells.iter().enumerate() {
                if let Some(&(cx, w)) = cols.get(i) { if cx < r.x + r.width { buf.set_stringn(cx, y, c, (w as usize).min((r.x + r.width - cx) as usize), st); } }
            }
        };
        let head: Vec<String> = header.iter().map(|h| h.to_string()).collect();
        line(buf, r.y, &head, Style::default().fg(ACCENT).bg(PANEL).add_modifier(Modifier::BOLD));
        let h = r.height.saturating_sub(1) as usize;
        let cur = self.cursor_of(id).min(rows.len().saturating_sub(1));
        let start = if cursor { cur.saturating_sub(h.saturating_sub(1)) } else { self.scroll_of(id).min(rows.len().saturating_sub(h.min(rows.len()))) };
        if cursor { if self.cursor.contains_key(id) { self.cursor.insert(id.into(), cur); } } else if self.scroll.contains_key(id) { self.scroll.insert(id.into(), start); }
        self.starts.insert(id.into(), start);
        let focus = self.focused(id);
        for (n, row) in rows.iter().enumerate().skip(start).take(h) {
            let y = r.y + 1 + (n - start) as u16;
            let st = if cursor && n == cur && focus { Style::default().fg(Color::White).bg(PRIMARY) }
                     else if n % 2 == 1 { Style::default().fg(TEXT).bg(Color::Rgb(28, 28, 32)) } else { Style::default().fg(TEXT).bg(BG) };
            line(buf, y, row, st);
        }
    }

    /// Lines you can walk: a cursor line, and names in the lines that are doors. Only the lines on screen are asked
    /// for, so it reads a list of any length. `from_bottom` starts at the newest line and stays with it as more
    /// arrive. Returns the doors on the cursor's line.
    pub fn reader(&mut self, f: &mut Frame, r: Rect, id: &str, n: usize, from_bottom: bool, line: &mut dyn FnMut(usize) -> Vec<Seg>) -> Vec<usize> {
        let Some(r) = Self::on_screen(f, r) else { return vec![] };
        self.reg(id, r, true);
        fill(f.buffer_mut(), r, BG);
        let before = self.seen.insert(id.to_string(), n);
        if n == 0 { self.cursor.insert(id.into(), 0); self.tops.insert(id.into(), 0); return vec![]; }
        let last = n - 1;
        let fresh = !self.tops.contains_key(id);
        let mut cur = match self.cursor.get(id) { Some(&c) if !fresh || !from_bottom => c.min(last), _ => if from_bottom { last } else { 0 } };
        if from_bottom && before.is_some_and(|b| b > 0 && b < n && cur == b - 1) { cur = last; }
        self.cursor.insert(id.into(), cur);
        let (w, h) = (r.width.saturating_sub(1) as usize, r.height as usize);
        let mut top = if fresh { cur } else { self.tops[id].min(cur) };
        let mut shown: std::collections::VecDeque<(usize, Vec<Vec<Seg>>)> = Default::default();
        let (mut used, mut next) = (0, top);
        let mut fill_down = |shown: &mut std::collections::VecDeque<(usize, Vec<Vec<Seg>>)>, used: &mut usize, next: &mut usize| {
            while *next < n && *used < h { let fl = flow(line(*next), w); *used += fl.len(); shown.push_back((*next, fl)); *next += 1; }
        };
        fill_down(&mut shown, &mut used, &mut next);
        if cur >= next { shown.clear(); top = cur; used = 0; next = cur; fill_down(&mut shown, &mut used, &mut next); }
        // the cursor's line is shown whole: lines leave the top until it is
        while shown.front().is_some_and(|x| x.0 < cur) && shown.iter().take_while(|x| x.0 <= cur).map(|x| x.1.len()).sum::<usize>() > h {
            used -= shown.pop_front().unwrap().1.len();
            top += 1;
            fill_down(&mut shown, &mut used, &mut next);
        }
        // rows to spare (the end of the list, or a first look): earlier lines come back in
        while used < h && top > 0 {
            let fl = flow(line(top - 1), w);
            if used + fl.len() > h { break; }
            used += fl.len();
            top -= 1;
            shown.push_front((top, fl));
        }
        self.tops.insert(id.into(), top);
        let focus = self.focused(id);
        let buf = f.buffer_mut();
        let mut here = vec![];
        let mut y = r.y;
        'draw: for (li, rows) in shown {
            for row in rows {
                if y >= r.y + r.height { break 'draw; }
                let on = li == cur;
                let bg = if on { if focus { Color::Rgb(40, 52, 78) } else { BOOST } } else { BG };
                if on { fill(buf, Rect { x: r.x, y, width: r.width.saturating_sub(1), height: 1 }, bg); }
                self.hits.push((Rect { x: r.x, y, width: r.width.saturating_sub(1), height: 1 }, format!("{id}@{li}")));
                let mut x = r.x;
                for s in row {
                    let len = s.text.chars().count() as u16;
                    let room = (r.x + r.width.saturating_sub(1)).saturating_sub(x);
                    if room == 0 { break; }
                    buf.set_stringn(x, y, &s.text, room as usize, s.style.bg(bg));
                    if let Some(k) = s.link {
                        self.hits.push((Rect { x, y, width: len.min(room), height: 1 }, format!("door:{k}")));
                        if on && !here.contains(&k) { here.push(k); }
                    }
                    x += len.min(room);
                }
                y += 1;
            }
        }
        if n > 1 && r.width > 1 && (top > 0 || next < n) {
            let pos = (cur as f64 / last as f64 * (h - 1) as f64) as u16;
            for yy in 0..h as u16 { buf[(r.x + r.width - 1, r.y + yy)].set_symbol(if yy == pos { "█" } else { "│" }).set_style(Style::default().fg(if yy == pos { ACCENT } else { Color::Rgb(60, 60, 60) })); }
        }
        here
    }

    pub fn label(&self, f: &mut Frame, r: Rect, text: &str, st: Style) {
        if let Some(r) = Self::on_screen(f, Rect { height: r.height.max(1), ..r }) { f.buffer_mut().set_stringn(r.x, r.y, text, r.width as usize, st); }
    }

    // ---------------------------------------------------------------- input
    /// A key for the focused control. Returns what happened; Tab and Shift+Tab are handled here.
    pub fn key(&mut self, k: KeyEvent) -> Act {
        if let Some(id) = self.open.clone() {
            let s = self.selects.get_mut(&id).unwrap();
            let vis = s.visible();
            match k.code {
                KeyCode::Esc => { self.open = None; return if s.multi { Act::Changed(id) } else { Act::None }; }
                KeyCode::Up => s.hl = s.hl.saturating_sub(1),
                KeyCode::Down => s.hl = (s.hl + 1).min(vis.len().saturating_sub(1)),
                KeyCode::PageUp => s.hl = s.hl.saturating_sub(12),
                KeyCode::PageDown => s.hl = (s.hl + 12).min(vis.len().saturating_sub(1)),
                KeyCode::Char(' ') if s.multi => { if let Some(&i) = vis.get(s.hl) { s.checked[i] = !s.checked[i]; } }
                KeyCode::Enter => {
                    if s.multi { self.open = None; return Act::Changed(id); }
                    if let Some(&i) = vis.get(s.hl) { s.sel = Some(i); }
                    self.open = None;
                    return Act::Changed(id);
                }
                KeyCode::Backspace => { s.query.pop(); s.hl = 0; }
                KeyCode::Char(c) => { s.query.push(c); s.hl = 0; }
                _ => {}
            }
            return Act::None;
        }
        match k.code {
            KeyCode::Tab => { self.move_focus(1); return Act::None; }
            KeyCode::BackTab => { self.move_focus(-1); return Act::None; }
            _ => {}
        }
        let id = self.focus.clone();
        if id.starts_with("ta:") {
            let v = self.inputs.entry(id.clone()).or_default();
            match k.code {
                KeyCode::Backspace => { v.pop(); }
                KeyCode::Enter => v.push('\n'),
                KeyCode::Char(c) => v.push(c),
                _ => return Act::None,
            }
            return Act::Changed(id);
        }
        if self.inputs.contains_key(&id) || id.starts_with("in:") {
            let v = self.inputs.entry(id.clone()).or_default();
            match k.code {
                KeyCode::Backspace => { v.pop(); return Act::Changed(id); }
                KeyCode::Char(c) => { v.push(c); return Act::Changed(id); }
                KeyCode::Enter => return Act::Pressed(id),
                _ => return Act::None,
            }
        }
        if self.selects.contains_key(&id) {
            if matches!(k.code, KeyCode::Enter | KeyCode::Char(' ') | KeyCode::Down) {
                let s = self.selects.get_mut(&id).unwrap();
                s.query.clear();
                s.hl = s.sel.unwrap_or(0);
                self.open = Some(id);
            }
            return Act::None;
        }
        match k.code {
            KeyCode::Enter | KeyCode::Char(' ') if !self.cursor.contains_key(&id) && !self.scroll.contains_key(&id) => Act::Pressed(id),
            KeyCode::Enter => Act::Pressed(id),
            KeyCode::Up => { self.nudge(&id, -1); Act::Scrolled }
            KeyCode::Down => { self.nudge(&id, 1); Act::Scrolled }
            KeyCode::PageUp => { self.nudge(&id, -15); Act::Scrolled }
            KeyCode::PageDown => { self.nudge(&id, 15); Act::Scrolled }
            KeyCode::Home => { self.jump(&id, false); Act::Scrolled }
            KeyCode::End => { self.jump(&id, true); Act::Scrolled }
            _ => Act::None,
        }
    }

    /// Lists move their cursor; logs and tables move their scroll (logs that read from the bottom scroll back).
    fn nudge(&mut self, id: &str, d: i64) {
        if let Some(c) = self.cursor.get_mut(id) { *c = (*c as i64 + d).max(0) as usize; return; }
        // Only what scrolls has a scroll position. Giving one to whatever had the focus turned an arrowed-at button
        // into something Space and the mouse no longer pressed.
        let Some(s) = self.scroll.get_mut(id) else { return };
        *s = (*s as i64 + if id.ends_with("<") { -d } else { d }).max(0) as usize;
    }

    /// Home and End: the first or last row of a list, the top or bottom of anything that scrolls.
    fn jump(&mut self, id: &str, end: bool) {
        const FAR: usize = usize::MAX / 4; // brought back into range when the control is next drawn
        if let Some(c) = self.cursor.get_mut(id) { *c = if end { FAR } else { 0 }; return; }
        if let Some(s) = self.scroll.get_mut(id) { *s = if end != id.ends_with('<') { FAR } else { 0 }; }
    }

    pub fn move_focus(&mut self, d: i64) {
        if self.order.is_empty() { return; }
        let i = self.order.iter().position(|x| *x == self.focus).map(|i| i as i64).unwrap_or(-1);
        let n = self.order.len() as i64;
        self.focus = self.order[(i + d).rem_euclid(n) as usize].clone();
    }

    pub fn mouse(&mut self, m: MouseEvent) -> Act {
        let inside = |r: &Rect| m.column >= r.x && m.column < r.x + r.width && m.row >= r.y && m.row < r.y + r.height;
        let hit = self.hits.iter().rev().find(|(r, _)| inside(r)).map(|(r, id)| (*r, id.clone()));
        match m.kind {
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let d = if matches!(m.kind, MouseEventKind::ScrollUp) { -3 } else { 3 };
                if let Some(id) = self.open.clone() { let s = self.selects.get_mut(&id).unwrap(); s.hl = (s.hl as i64 + d).max(0) as usize; return Act::None; }
                // over a reader the wheel moves its cursor, whether the pointer is on a door, a line or the space under them
                let under = self.hits.iter().rev().find(|(r, id)| inside(r) && !id.starts_with("door:")).map(|(_, id)| id.split('@').next().unwrap_or("").to_string());
                if let Some(id) = under { self.nudge(&id, d); return Act::Scrolled; }
                Act::None
            }
            MouseEventKind::Down(MouseButton::Left) => {
                let Some((r, id)) = hit else { self.open = None; return Act::None };
                if let Some((sid, n)) = id.split_once('#') {
                    let s = self.selects.get_mut(sid).unwrap();
                    let vis = s.visible();
                    if let Some(&i) = vis.get(n.parse::<usize>().unwrap_or(0)) {
                        s.hl = n.parse().unwrap_or(0);
                        if s.multi { s.checked[i] = !s.checked[i]; return Act::None; }
                        s.sel = Some(i);
                    }
                    self.open = None;
                    return Act::Changed(sid.to_string());
                }
                if self.open.is_some() { self.open = None; }
                // a door is pressed where it stands; the focus stays with the reader it is in
                if id.starts_with("door:") { return Act::Pressed(id); }
                // a reader's line: the first click moves the cursor to it, a click on the cursor's line opens it
                if let Some((base, n)) = id.split_once('@') {
                    let n: usize = n.parse().unwrap_or(0);
                    self.focus = base.to_string();
                    return if self.cursor.insert(base.to_string(), n) == Some(n) { Act::Pressed(base.to_string()) } else { Act::Changed(base.to_string()) };
                }
                self.focus = id.clone();
                if self.tops.contains_key(&id) { return Act::None; }
                if self.selects.contains_key(&id) {
                    let s = self.selects.get_mut(&id).unwrap();
                    s.query.clear();
                    s.hl = s.sel.unwrap_or(0);
                    self.open = Some(id);
                    return Act::None;
                }
                if self.cursor.contains_key(&id) {
                    // (a table that had scrolled used to pick the row under the one clicked: its first row was guessed)
                    let start = self.starts.get(&id).copied().unwrap_or(0);
                    let row = (m.row.saturating_sub(r.y + 1)) as usize + start;
                    // the first click picks a row; a click on the row already picked opens it, as Enter does
                    return if self.cursor.insert(id.clone(), row) == Some(row) { Act::Pressed(id) } else { Act::Changed(id) };
                }
                if self.inputs.contains_key(&id) || self.scroll.contains_key(&id) { return Act::None; }
                Act::Pressed(id)
            }
            _ => Act::None,
        }
    }
}

// ---------------------------------------------------------------- painting helpers
pub fn fill(buf: &mut Buffer, r: Rect, bg: Color) {
    let r = r.intersection(buf.area);
    // reset first: set_style patches colours but keeps bold and underline, which then bled through a dialog's border
    for y in r.y..r.y + r.height { for x in r.x..r.x + r.width { buf[(x, y)].reset(); buf[(x, y)].set_symbol(" ").set_style(Style::default().bg(bg)); } }
}

/// Textual's "tall" border: thin bars above and below, thick on the left.
pub fn boxed(buf: &mut Buffer, r: Rect, border: Color, bg: Color) {
    let r = r.intersection(buf.area);
    if r.width < 2 || r.height < 2 { return; }
    fill(buf, r, bg);
    let st = Style::default().fg(border).bg(bg);
    for x in r.x..r.x + r.width { buf[(x, r.y)].set_symbol("▔").set_style(st); buf[(x, r.y + r.height - 1)].set_symbol("▁").set_style(st); }
    for y in r.y..r.y + r.height { buf[(r.x, y)].set_symbol("▊").set_style(st); buf[(r.x + r.width - 1, y)].set_symbol("▎").set_style(st); }
}

pub fn inner1(r: Rect) -> Rect { Rect { x: r.x + 2, y: r.y + 1, width: r.width.saturating_sub(4), height: r.height.saturating_sub(2) } }

pub fn center(buf: &mut Buffer, r: Rect, y: u16, text: &str, st: Style) {
    let w = text.chars().count() as u16;
    let x = r.x + r.width.saturating_sub(w) / 2;
    buf.set_stringn(x, y, text, r.width as usize, st);
}

/// A modal's frame: a thick border in its color over the dimmed screen.
pub fn modal(f: &mut Frame, r: Rect, color: Color) -> Rect {
    let buf = f.buffer_mut();
    let area = buf.area;
    for y in area.y..area.y + area.height { for x in area.x..area.x + area.width {
        let c = &mut buf[(x, y)];
        let st = c.style();
        c.set_style(st.fg(shade(st.fg.unwrap_or(TEXT), 0.45)).bg(shade(st.bg.unwrap_or(BG), 0.5)));
    } }
    fill(buf, r, SURFACE);
    let st = Style::default().fg(color).bg(SURFACE);
    for x in r.x..r.x + r.width { buf[(x, r.y)].set_symbol("▀").set_style(Style::default().fg(color).bg(shade(BG, 0.5))); buf[(x, r.y + r.height - 1)].set_symbol("▄").set_style(Style::default().fg(color).bg(shade(BG, 0.5))); }
    for y in r.y..r.y + r.height { buf[(r.x, y)].set_symbol("█").set_style(st); buf[(r.x + r.width - 1, y)].set_symbol("█").set_style(st); }
    Rect { x: r.x + 3, y: r.y + 1, width: r.width.saturating_sub(6), height: r.height.saturating_sub(2) }
}

pub fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    Rect { x: area.x + (area.width - w) / 2, y: area.y + (area.height - h) / 2, width: w, height: h }
}

pub fn header(f: &mut Frame, r: Rect, title: &str, sub: &str) {
    let buf = f.buffer_mut();
    fill(buf, r, PANEL);
    buf.set_string(r.x + 1, r.y, "⭘", Style::default().fg(TEXT).bg(PANEL));
    let t = if sub.is_empty() { title.to_string() } else { format!("{title} — {sub}") };
    center(buf, r, r.y, &t, Style::default().fg(TEXT).bg(PANEL));
}

/// The footer: the bindings that work here, key in amber.
pub fn footer(f: &mut Frame, r: Rect, keys: &[(&str, &str)]) {
    let buf = f.buffer_mut();
    fill(buf, r, PANEL);
    let mut spans: Vec<Span> = vec![];
    for (k, d) in keys {
        spans.push(Span::styled(format!(" {k} "), Style::default().fg(Color::Black).bg(ACCENT).add_modifier(Modifier::BOLD)));
        spans.push(Span::styled(format!(" {d} "), Style::default().fg(TEXT).bg(PANEL)));
    }
    buf.set_line(r.x, r.y, &Line::from(spans), r.width);
}

/// Tabs, the active one underlined in amber. Returns where each tab was drawn, for clicks.
pub fn tabs(f: &mut Frame, r: Rect, names: &[&str], active: usize, ui: &mut Ui) {
    let r = r.intersection(f.area());
    if r.width < 4 || r.height < 2 { return; }
    let buf = f.buffer_mut();
    fill(buf, r, BG);
    // When the bar is too narrow for every tab it slides, so the open one is always on it (it used to drop the last
    // ones, open or not), and a mark at either end says there are more.
    let room = r.width.saturating_sub(2);
    let mut first = 0;
    while first < active.min(names.len().saturating_sub(1)) && (first..=active).map(|i| names[i].chars().count() as u16 + 3).sum::<u16>() > room { first += 1; }
    let mut x = r.x + 1;
    let mut shown = first;
    for (i, n) in names.iter().enumerate().skip(first) {
        let w = n.chars().count() as u16 + 2;
        if x + w > r.x + r.width { break; }
        let on = i == active;
        buf.set_string(x, r.y, format!(" {n} "), Style::default().fg(if on { TEXT } else { MUTED }).bg(BG).add_modifier(if on { Modifier::BOLD } else { Modifier::empty() }));
        for xx in x..x + w { buf[(xx, r.y + 1)].set_symbol(if on { "━" } else { "─" }).set_style(Style::default().fg(if on { ACCENT } else { Color::Rgb(60, 60, 60) }).bg(BG)); }
        ui.hits.push((Rect { x, y: r.y, width: w, height: 2 }, format!("tab:{i}")));
        x += w + 1;
        shown = i + 1;
    }
    for xx in x.min(r.x + r.width)..r.x + r.width { buf[(xx, r.y + 1)].set_symbol("─").set_style(Style::default().fg(Color::Rgb(60, 60, 60)).bg(BG)); }
    let more = Style::default().fg(ACCENT).bg(BG).add_modifier(Modifier::BOLD);
    if first > 0 { buf[(r.x, r.y)].set_symbol("‹").set_style(more); }
    if shown < names.len() { buf[(r.x + r.width - 1, r.y)].set_symbol("›").set_style(more); }
}

pub fn progress(f: &mut Frame, r: Rect, ratio: Option<f64>, eta: Option<Duration>) {
    let buf = f.buffer_mut();
    fill(buf, r, BG);
    let bw = r.width.saturating_sub(22).min(60);
    match ratio {
        Some(p) => {
            let done = (p.clamp(0.0, 1.0) * bw as f64) as u16;
            for x in 0..bw { buf[(r.x + 1 + x, r.y)].set_symbol("━").set_style(Style::default().fg(if x < done { ACCENT } else { Color::Rgb(60, 60, 60) }).bg(BG)); }
            let e = eta.map(|d| { let s = d.as_secs(); format!("{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60) }).unwrap_or_else(|| "--:--:--".into());
            buf.set_string(r.x + bw + 3, r.y, format!("{:>3.0}%  {e}", p * 100.0), Style::default().fg(TEXT).bg(BG));
        }
        None => {
            for x in 0..bw { buf[(r.x + 1 + x, r.y)].set_symbol("━").set_style(Style::default().fg(Color::Rgb(60, 60, 60)).bg(BG)); }
            buf.set_string(r.x + bw + 3, r.y, "  --%  --:--:--", Style::default().fg(MUTED).bg(BG));
        }
    }
}

pub fn toasts(f: &mut Frame, list: &mut Vec<Toast>) {
    list.retain(|t| t.at.elapsed() < Duration::from_secs(6));
    let area = f.area();
    // stacked up from the bottom right, above the footer, as Textual shows them
    let mut bottom = area.y + area.height.saturating_sub(2);
    for t in list.iter().rev().take(5) {
        let w = 52u16.min(area.width.saturating_sub(2));
        if w < 12 { break; }
        let lines = wrap_lines(vec![Line::from(t.text.clone())], w - 4);
        let h = lines.len() as u16 + 2;
        if bottom < area.y + h { break; }
        let r = Rect { x: area.x + area.width - w - 1, y: bottom - h, width: w, height: h };
        let buf = f.buffer_mut();
        fill(buf, r, PANEL);
        let edge = if t.error { ERROR } else { PRIMARY };
        for yy in r.y..r.y + r.height { buf[(r.x, yy)].set_symbol("▌").set_style(Style::default().fg(edge).bg(PANEL)); }
        for (n, l) in lines.iter().enumerate() { buf.set_line(r.x + 2, r.y + 1 + n as u16, l, w - 3); }
        bottom = r.y.saturating_sub(1);
    }
}

/// Lines folded to a width, keeping their styles.
pub fn wrap_lines(lines: Vec<Line<'static>>, width: u16) -> Vec<Line<'static>> {
    let w = width.max(10) as usize;
    let mut out = vec![];
    for l in lines {
        let total: usize = l.spans.iter().map(|s| s.content.chars().count()).sum();
        if total <= w { out.push(l); continue; }
        let mut cur: Vec<Span<'static>> = vec![];
        let mut n = 0;
        for sp in l.spans {
            let st = sp.style;
            let mut word_buf = String::new();
            for ch in sp.content.chars() {
                word_buf.push(ch);
                n += 1;
                if n >= w {
                    // break at the last space if there is one in this chunk
                    if let Some(p) = word_buf.rfind(' ') {
                        let rest = word_buf.split_off(p + 1);
                        cur.push(Span::styled(word_buf.clone(), st));
                        out.push(Line::from(std::mem::take(&mut cur)));
                        word_buf = rest;
                        n = word_buf.chars().count();
                    } else {
                        cur.push(Span::styled(word_buf.clone(), st));
                        out.push(Line::from(std::mem::take(&mut cur)));
                        word_buf.clear();
                        n = 0;
                    }
                }
            }
            if !word_buf.is_empty() { cur.push(Span::styled(word_buf, st)); }
        }
        if !cur.is_empty() { out.push(Line::from(cur)); }
    }
    out
}

/// Markdown as Textual's Markdown widget shows it: headings bold and colored, bullets, and tables lined up.
pub fn markdown(text: &str) -> Vec<Line<'static>> {
    let mut out: Vec<Line<'static>> = vec![];
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    let inline = |s: &str| -> Line<'static> {
        let mut spans = vec![];
        for (n, part) in s.split("**").enumerate() {
            if part.is_empty() { continue; }
            let part = part.replace('*', "");
            spans.push(if n % 2 == 1 { Span::styled(part, Style::default().fg(TEXT).add_modifier(Modifier::BOLD)) } else { Span::styled(part, Style::default().fg(TEXT)) });
        }
        Line::from(spans)
    };
    while i < lines.len() {
        let l = lines[i];
        if let Some(h) = l.strip_prefix("# ") {
            out.push(Line::from(Span::styled(h.replace("**", ""), Style::default().fg(ACCENT).add_modifier(Modifier::BOLD | Modifier::UNDERLINED))));
        } else if let Some(h) = l.strip_prefix("## ") {
            out.push(Line::from(Span::styled(h.replace("**", ""), Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))));
        } else if let Some(h) = l.strip_prefix("### ") {
            out.push(Line::from(Span::styled(h.replace("**", ""), Style::default().fg(Color::Rgb(255, 200, 120)).add_modifier(Modifier::BOLD))));
        } else if l.starts_with('|') {
            // a table: gather it, size its columns, draw it lined up
            let mut rows: Vec<Vec<String>> = vec![];
            while i < lines.len() && lines[i].starts_with('|') {
                let cells: Vec<String> = lines[i].trim().trim_matches('|').split('|').map(|c| c.trim().replace("**", "")).collect();
                if !cells.iter().all(|c| c.chars().all(|ch| ch == '-' || ch == ':')) { rows.push(cells); }
                i += 1;
            }
            let ncol = rows.iter().map(|r| r.len()).max().unwrap_or(0);
            let widths: Vec<usize> = (0..ncol).map(|c| rows.iter().map(|r| r.get(c).map(|x| x.chars().count()).unwrap_or(0)).max().unwrap_or(0).min(40)).collect();
            for (n, r) in rows.iter().enumerate() {
                let cells: Vec<String> = (0..ncol).map(|c| { let v: String = r.get(c).cloned().unwrap_or_default().chars().take(40).collect(); format!("{v:<w$}", w = widths[c]) }).collect();
                let st = if n == 0 { Style::default().fg(ACCENT).bg(PANEL).add_modifier(Modifier::BOLD) } else if n % 2 == 0 { Style::default().fg(TEXT).bg(Color::Rgb(28, 28, 32)) } else { Style::default().fg(TEXT) };
                out.push(Line::from(Span::styled(cells.join("  "), st)));
            }
            continue;
        } else if let Some(b) = l.strip_prefix("- ") {
            let mut line = inline(b);
            line.spans.insert(0, Span::styled(" • ", Style::default().fg(ACCENT)));
            out.push(line);
        } else if let Some(b) = l.strip_prefix("  - ") {
            let mut line = inline(b);
            line.spans.insert(0, Span::styled("     ◦ ", Style::default().fg(ACCENT)));
            out.push(line);
        } else {
            out.push(inline(l));
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyModifiers;

    fn key(c: KeyCode) -> KeyEvent { KeyEvent::new(c, KeyModifiers::NONE) }

    /// An arrow key or the wheel on a button used to give it a scroll position, after which Space and the mouse no
    /// longer pressed it for as long as the world stayed open.
    #[test]
    fn an_arrow_on_a_button_leaves_it_a_button() {
        let mut ui = Ui { focus: "go".into(), order: vec!["go".into()], ..Default::default() };
        ui.hits.push((Rect { x: 0, y: 0, width: 10, height: 3 }, "go".into()));
        let click = MouseEvent { kind: MouseEventKind::Down(MouseButton::Left), column: 2, row: 1, modifiers: KeyModifiers::NONE };
        let wheel = MouseEvent { kind: MouseEventKind::ScrollDown, column: 2, row: 1, modifiers: KeyModifiers::NONE };
        ui.key(key(KeyCode::Down));
        assert!(matches!(ui.key(key(KeyCode::Char(' '))), Act::Pressed(id) if id == "go"));
        assert!(matches!(ui.mouse(click), Act::Pressed(id) if id == "go"));
        ui.mouse(wheel);
        assert!(matches!(ui.mouse(click), Act::Pressed(id) if id == "go"));
    }

    /// Home shows the oldest line of a log that reads from the bottom, End the newest.
    #[test]
    fn home_and_end_reach_both_ends_of_a_log() {
        let mut ui = Ui { focus: "log<".into(), order: vec!["log<".into()], ..Default::default() };
        ui.scroll.insert("log<".into(), 3);
        ui.key(key(KeyCode::Home));
        assert!(ui.scroll_of("log<") > 1000);
        ui.key(key(KeyCode::End));
        assert_eq!(ui.scroll_of("log<"), 0);
    }
}
