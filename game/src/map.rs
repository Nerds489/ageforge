//! The world drawn: a PNG for the world's folder and colored half-blocks for the terminal.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use world::people::NONE;
use world::state::State;
use world::tables::{COLORS, TIER_WORDS};

use crate::pages::Ref;

pub const TERRAIN_COLORS: [[u8; 3]; 7] = [[36, 70, 120], [150, 178, 92], [46, 110, 56], [150, 136, 96], [125, 120, 116], [82, 104, 74], [214, 194, 132]];

pub fn realm_color(st: &State, k: usize) -> [u8; 3] {
    if k >= st.realms.len() { return [255, 255, 255]; }
    let c = st.realms[k].color;
    if c == [0, 0, 0] { COLORS[st.realms[k].people.min(3)] } else { c }
}

/// The realm holding each cell (-1 for none).
pub fn owner_realm(st: &State) -> Vec<i64> {
    st.owner.v.iter().map(|&o| if o < 0 { -1 } else { st.towns[o as usize].realm as i64 }).collect()
}

/// One color per map cell: terrain, mana's violet, corrupted land, the realm's tint, and its borders darkened.
pub fn cell_colors(st: &State) -> Vec<[u8; 3]> { cell_colors_with(st, &owner_realm(st)) }

/// The same, with the owner of each cell already counted (`owner_realm`).
fn cell_colors_with(st: &State, f: &[i64]) -> Vec<[u8; 3]> {
    let (h, w) = (st.map.h, st.map.w);
    let mut out = Vec::with_capacity(h * w);
    for r in 0..h {
        for c in 0..w {
            let i = r * w + c;
            let t = st.map.terrain.v[i].max(0) as usize;
            let mut col = TERRAIN_COLORS[t.min(6)].map(|x| x as f64);
            let mm = ((st.map.mana.v[i] - 0.45) * 2.0).clamp(0.0, 1.0);
            for (k, v) in [170.0, 90.0, 230.0].iter().enumerate() { col[k] = col[k] * (1.0 - 0.55 * mm) + v * 0.55 * mm; }
            if st.corrupted.v[i] { for (k, v) in [90.0, 0.0, 60.0].iter().enumerate() { col[k] = col[k] * 0.4 + v * 0.6; } }
            if f[i] >= 0 {
                let rc = realm_color(st, f[i] as usize);
                for k in 0..3 { col[k] = col[k] * 0.55 + rc[k] as f64 * 0.45; }
                let edge = (c + 1 < w && f[i + 1] != f[i]) || (r + 1 < h && f[i + w] != f[i]);
                if edge { for k in 0..3 { col[k] *= 0.55; } }
            }
            out.push(col.map(|x| x.clamp(0.0, 255.0) as u8));
        }
    }
    out
}

// ---------------------------------------------------------------- a 3 by 5 pixel font for the PNG's labels
fn glyph(ch: char) -> [u8; 5] {
    match ch.to_ascii_uppercase() {
        'A' => [2, 5, 7, 5, 5], 'B' => [6, 5, 6, 5, 6], 'C' => [3, 4, 4, 4, 3], 'D' => [6, 5, 5, 5, 6], 'E' => [7, 4, 6, 4, 7],
        'F' => [7, 4, 6, 4, 4], 'G' => [3, 4, 5, 5, 3], 'H' => [5, 5, 7, 5, 5], 'I' => [7, 2, 2, 2, 7], 'J' => [1, 1, 1, 5, 2],
        'K' => [5, 5, 6, 5, 5], 'L' => [4, 4, 4, 4, 7], 'M' => [5, 7, 7, 5, 5], 'N' => [6, 5, 5, 5, 5], 'O' => [2, 5, 5, 5, 2],
        'P' => [6, 5, 6, 4, 4], 'Q' => [2, 5, 5, 6, 3], 'R' => [6, 5, 6, 5, 5], 'S' => [3, 4, 2, 1, 6], 'T' => [7, 2, 2, 2, 2],
        'U' => [5, 5, 5, 5, 7], 'V' => [5, 5, 5, 5, 2], 'W' => [5, 5, 7, 7, 5], 'X' => [5, 5, 2, 5, 5], 'Y' => [5, 5, 2, 2, 2],
        'Z' => [7, 1, 2, 4, 7], '0' => [7, 5, 5, 5, 7], '1' => [2, 6, 2, 2, 7], '2' => [6, 1, 2, 4, 7], '3' => [6, 1, 2, 1, 6],
        '4' => [5, 5, 7, 1, 1], '5' => [7, 4, 6, 1, 6], '6' => [3, 4, 6, 5, 2], '7' => [7, 1, 2, 2, 2], '8' => [2, 5, 2, 5, 2],
        '9' => [2, 5, 3, 1, 6], '-' => [0, 0, 7, 0, 0], ',' => [0, 0, 0, 2, 4], '.' => [0, 0, 0, 0, 2], ':' => [0, 2, 0, 2, 0],
        '(' => [1, 2, 2, 2, 1], ')' => [4, 2, 2, 2, 4], '\'' => [2, 2, 0, 0, 0], '/' => [1, 1, 2, 4, 4], '+' => [0, 2, 7, 2, 0],
        _ => [0, 0, 0, 0, 0],
    }
}

struct Canvas { w: usize, h: usize, px: Vec<[u8; 3]> }

impl Canvas {
    fn set(&mut self, x: i64, y: i64, c: [u8; 3]) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h { self.px[y as usize * self.w + x as usize] = c; }
    }
    /// A straight line, one pixel wide.
    fn line(&mut self, a: (i64, i64), b: (i64, i64), c: [u8; 3]) {
        let steps = (b.0 - a.0).abs().max((b.1 - a.1).abs()).max(1);
        for i in 0..=steps { self.set(a.0 + (b.0 - a.0) * i / steps, a.1 + (b.1 - a.1) * i / steps, c); }
    }
    fn rect(&mut self, x0: i64, y0: i64, x1: i64, y1: i64, fill: [u8; 3], edge: Option<[u8; 3]>) {
        for y in y0..=y1 { for x in x0..=x1 {
            let on_edge = x == x0 || x == x1 || y == y0 || y == y1;
            self.set(x, y, if on_edge { edge.unwrap_or(fill) } else { fill });
        } }
    }
    fn disc(&mut self, cx: i64, cy: i64, r: f64, fill: [u8; 3], edge: Option<[u8; 3]>) {
        let ri = r.ceil() as i64;
        for y in -ri..=ri { for x in -ri..=ri {
            let d = ((x * x + y * y) as f64).sqrt();
            if d <= r { self.set(cx + x, cy + y, if d > r - 1.0 { edge.unwrap_or(fill) } else { fill }); }
        } }
    }
    fn text(&mut self, x: i64, y: i64, s: &str, c: [u8; 3], scale: i64) {
        let mut cx = x;
        for ch in s.chars() {
            let g = glyph(ch);
            for (row, bits) in g.iter().enumerate() {
                for col in 0..3 {
                    if bits & (4 >> col) != 0 {
                        for dy in 0..scale { for dx in 0..scale { self.set(cx + col as i64 * scale + dx, y + row as i64 * scale + dy, c); } }
                    }
                }
            }
            cx += 4 * scale;
        }
    }
}

/// The world as a PNG: the land and its realms, towns, ruins, monsters and hosts, with a header.
pub fn write_png(st: &State, path: &Path, seed: u64) -> std::io::Result<()> {
    let (h, w) = (st.map.h, st.map.w);
    let px = (1600 / w).clamp(2, 7);
    let top = 64usize;
    let mut cv = Canvas { w: w * px, h: h * px + top, px: vec![[18, 18, 24]; w * px * (h * px + top)] };
    let cells = cell_colors(st);
    for r in 0..h { for c in 0..w {
        let col = cells[r * w + c];
        for dy in 0..px { for dx in 0..px { cv.px[(top + r * px + dy) * cv.w + c * px + dx] = col; } }
    } }
    let at = |p: (usize, usize)| ((p.1 * px + px / 2) as i64, (p.0 * px + px / 2 + top) as i64);
    let cal = st.monsters.iter().find(|m| m.alive && m.kind == "calamity").map(|m| m.name.clone());
    let head = format!("REALM OF AGES - YEAR {} (SEED {seed})   HIGHEST TIER EVER CAST: {}{}", st.year, TIER_WORDS[st.world_tier.clamp(0, 10) as usize],
                       cal.map(|n| format!("   CALAMITY: {n}")).unwrap_or_default());
    cv.text(8, 6, &head, [235, 235, 235], 2);
    let mut big: Vec<usize> = (0..st.realms.len()).filter(|&k| !st.realms[k].extinct).collect();
    let towns_of = |k: usize| st.towns.iter().filter(|t| t.alive && t.realm == k).count();
    big.sort_by_key(|&k| std::cmp::Reverse(towns_of(k)));
    let col_w = (cv.w / 6) as i64;
    for (n, &k) in big.iter().take(6).enumerate() {
        let pop: f64 = st.towns.iter().filter(|t| t.alive && t.realm == k).map(|t| t.pop).sum();
        let c = realm_color(st, k);
        let name: String = st.realms[k].name.chars().take(30).collect();
        cv.text(8 + n as i64 * col_w, 26, &name, c, 2);
        cv.text(8 + n as i64 * col_w, 42, &format!("{} TOWNS, {:.0}K", towns_of(k), pop / 1000.0), c, 2);
    }
    for r in &st.ruins {
        let (x, y) = at(r.pos);
        let c = if r.loot.is_empty() { [200, 200, 200] } else { [255, 215, 0] };
        for d in -3..=3 { cv.set(x + d, y + d, c); cv.set(x + d, y - d, c); }
    }
    for l in st.map.lands.iter().filter(|l| l.kind == "continent") {
        let (x, y) = at(l.center);
        cv.text(x - 20, y, &l.name.to_uppercase(), [250, 250, 250], 2);
    }
    // the busiest lanes of the year, under the towns: a line from the seller to the buyer, coloured by the kind of good
    for l in st.trade.lanes.iter().rev() {
        let (Some(a), Some(b)) = (st.towns.get(l.from), st.towns.get(l.to)) else { continue };
        let c = match world::goods::GOODS.get(l.good as usize).map(|d| d.class) {
            Some(world::goods::Class::Food) => [230, 210, 120], Some(world::goods::Class::Luxury) => [220, 130, 220], Some(world::goods::Class::Strategic) => [230, 90, 90],
            Some(world::goods::Class::Arcane) => [120, 200, 255], Some(world::goods::Class::Made) => [200, 200, 200], _ => [150, 200, 150] };
        cv.line(at(a.pos), at(b.pos), c);
    }
    for t in st.towns.iter().filter(|t| t.alive) {
        let (x, y) = at(t.pos);
        let rad = 1.5 + t.pop.sqrt() / 20.0;
        let c = realm_color(st, t.realm);
        if t.capital {
            let r = rad.round() as i64 + 1;
            cv.rect(x - r, y - r, x + r, y + r, c, Some([255, 255, 255]));
            cv.text(x + r + 3, y - 4, &t.name, [255, 255, 255], 1);
        } else { cv.disc(x, y, rad, c, Some([0, 0, 0])); }
    }
    for a in &st.armies {
        let (x, y) = at(a.pos);
        let c = if a.realm != NONE { realm_color(st, a.realm) } else { [255, 255, 255] };
        let r = 3 + ((a.men / (1000.0 * world::war::MUSTER)).sqrt() * 2.0).min(8.0) as i64;
        cv.rect(x - r, y - r / 2, x + r, y + r / 2, c, Some([0, 0, 0]));
    }
    for m in st.monsters.iter().filter(|m| m.alive) {
        let (x, y) = at(m.pos);
        match m.kind {
            "dragon" => { for d in 0..9i64 { for e in -(d / 2)..=(d / 2) { cv.set(x + e, y - 4 + d, [230, 30, 20]); } } }
            "calamity" => { cv.disc(x, y, 9.0, [10, 10, 10], Some([255, 40, 40])); cv.text(x + 12, y - 4, m.name.split(',').next().unwrap_or(""), [255, 80, 80], 1); }
            "demon" => cv.rect(x - 4, y - 4, x + 4, y + 4, [255, 120, 0], Some([0, 0, 0])),
            "wraith" => cv.disc(x, y, 4.0, [235, 235, 255], Some([0, 0, 0])),
            _ if m.sea => cv.disc(x, y, 4.0, [40, 230, 230], Some([0, 0, 0])),
            _ => cv.disc(x, y, 3.0, [110, 70, 30], Some([0, 0, 0])),
        }
    }
    let file = BufWriter::new(File::create(path)?);
    let mut enc = png::Encoder::new(file, cv.w as u32, cv.h as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut wr = enc.write_header().map_err(std::io::Error::other)?;
    let data: Vec<u8> = cv.px.iter().flat_map(|p| p.iter().copied()).collect();
    wr.write_image_data(&data).map_err(std::io::Error::other)?;
    Ok(())
}


// ---------------------------------------------------------------- the map in the terminal

/// How the map is fitted to a pane of `nc` columns by `nr` rows of terminal cells, two half blocks to a row. Each
/// axis is scaled on its own, so the map fills the pane at any size: a small world is drawn larger, a large one
/// smaller, and no strip is left blank beside it. A world with no cells, or a pane with no room, fits as empty.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Fit { pub w: usize, pub h: usize, pub nc: usize, pub nr: usize }

impl Fit {
    pub fn new(w: usize, h: usize, cols: usize, rows: usize) -> Fit {
        if w == 0 || h == 0 || cols == 0 || rows == 0 { Fit { w, h, nc: 0, nr: 0 } } else { Fit { w, h, nc: cols, nr: rows } }
    }
    pub fn is_empty(&self) -> bool { self.nc == 0 || self.nr == 0 }
    /// The map column drawn in display column `c`: the one under its centre.
    fn col(&self, c: usize) -> usize { ((2 * c + 1) * self.w / (2 * self.nc)).min(self.w - 1) }
    /// The map row drawn in half row `y` (two half rows to a display row).
    fn half(&self, y: usize) -> usize { ((2 * y + 1) * self.h / (4 * self.nr)).min(self.h - 1) }
    /// The map cell a display cell stands for: the one under its centre, as (row, column).
    pub fn cell_of(&self, at: (usize, usize)) -> (usize, usize) { (((2 * at.0 + 1) * self.h / (2 * self.nr)).min(self.h - 1), self.col(at.1)) }
    /// The display cell a map cell is drawn in, as (row, column).
    pub fn at(&self, p: (usize, usize)) -> (usize, usize) {
        (((2 * p.0 + 1) * self.nr / (2 * self.h)).min(self.nr - 1), ((2 * p.1 + 1) * self.nc / (2 * self.w)).min(self.nc - 1))
    }
}

/// One terminal cell of the map: the upper and lower half colours, and a symbol drawn over them if any.
pub struct TermCell { pub top: [u8; 3], pub bottom: [u8; 3], pub symbol: Option<(char, [u8; 3])> }

/// A living town, as the Map tab keeps it.
#[derive(Clone)]
pub struct Pin { pub town: usize, pub pos: (usize, usize), pub name: String, pub realm: usize, pub seat: bool, pub pop: f64 }

/// What the Map tab keeps of the world from one build of the map to the next, so the cursor's line and Enter read
/// it without waiting on the world while years run. Taking it changes nothing in the world.
#[derive(Clone, Default)]
pub struct Look {
    pub w: usize,
    pub h: usize,
    terrain: Vec<i8>,
    owner: Vec<i32>,
    land: Vec<i32>,
    sea: Vec<i32>,
    corrupt: Vec<bool>,
    pub towns: Vec<Pin>,
    realms: Vec<(String, [u8; 3])>,
    /// The cells each realm holds.
    pub held: Vec<usize>,
    lands: Vec<String>,
    seas: Vec<(usize, String)>,
}

/// How far from the cell under the cursor (in map cells, each way) Enter still finds a town that is not drawn on it.
pub const REACH: usize = 2;

/// The words for the map's terrain codes (`world::tables` OCEAN to DESERT).
pub const TERRAIN_WORDS: [&str; 7] = ["sea", "plains", "forest", "hills", "mountains", "swamp", "desert"];

/// How a piece of the cursor's line is drawn: plain, quiet, in a realm's colour, or as the door Enter goes through.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone { Plain, Muted, Realm(usize), Door(Ref) }

fn dist2(a: (usize, usize), b: (usize, usize)) -> usize { a.0.abs_diff(b.0).pow(2) + a.1.abs_diff(b.1).pow(2) }

/// Eight points of the compass, from `a` looking at `b` (north is up the map).
fn compass(a: (usize, usize), b: (usize, usize)) -> &'static str {
    let (dy, dx) = (a.0 as f64 - b.0 as f64, b.1 as f64 - a.1 as f64);
    const POINTS: [&str; 8] = ["E", "NE", "N", "NW", "W", "SW", "S", "SE"];
    POINTS[((dy.atan2(dx).to_degrees() + 382.5) / 45.0) as usize % 8]
}

impl Look {
    pub fn build(st: &State, owner: &[i64]) -> Look {
        let mut held = vec![0usize; st.realms.len()];
        for &o in owner { if o >= 0 && (o as usize) < held.len() { held[o as usize] += 1; } }
        Look {
            w: st.map.w,
            h: st.map.h,
            terrain: st.map.terrain.v.clone(),
            owner: owner.iter().map(|&o| o as i32).collect(),
            land: st.map.landmass.v.clone(),
            sea: st.map.sea_of.v.clone(),
            corrupt: st.corrupted.v.clone(),
            towns: st.towns.iter().enumerate().filter(|(_, t)| t.alive && t.pos.0 < st.map.h && t.pos.1 < st.map.w)
                .map(|(i, t)| Pin { town: i, pos: t.pos, name: t.name.clone(), realm: t.realm, seat: t.capital, pop: t.pop }).collect(),
            realms: (0..st.realms.len()).map(|k| (st.realms[k].name.clone(), realm_color(st, k))).collect(),
            held,
            lands: st.map.lands.iter().map(|l| l.name.clone()).collect(),
            seas: st.map.sea_names.clone(),
        }
    }

    fn i(&self, p: (usize, usize)) -> usize { p.0 * self.w + p.1 }

    pub fn realm_name(&self, k: usize) -> &str { self.realms.get(k).map(|r| r.0.as_str()).unwrap_or("-") }
    pub fn realm_color(&self, k: usize) -> [u8; 3] { self.realms.get(k).map(|r| r.1).unwrap_or([255, 255, 255]) }

    /// The name on a door the map opens.
    pub fn title(&self, to: Ref) -> String {
        match to {
            Ref::Town(t) => self.towns.iter().find(|p| p.town == t).map(|p| p.name.clone()).unwrap_or_else(|| "-".into()),
            Ref::Realm(k) => self.realm_name(k).to_string(),
            _ => "-".into(),
        }
    }

    /// The realms holding land, the most land first (the legend's order).
    pub fn legend(&self) -> Vec<usize> {
        let mut ks: Vec<usize> = (0..self.held.len()).filter(|&k| self.held[k] > 0).collect();
        ks.sort_by_key(|&k| (std::cmp::Reverse(self.held[k]), k));
        ks
    }

    /// Where the cursor starts: the seat of the realm holding the most land, else the middle of the map.
    pub fn start(&self) -> (usize, usize) {
        self.legend().iter().find_map(|&k| self.towns.iter().find(|t| t.seat && t.realm == k)).map(|t| t.pos).unwrap_or((self.h / 2, self.w / 2))
    }

    /// The living town nearest a map cell (the lowest id of those as near).
    pub fn nearest(&self, p: (usize, usize)) -> Option<&Pin> { self.towns.iter().min_by_key(|t| (dist2(t.pos, p), t.town)) }

    /// A town drawn on a display cell (or standing on the map cell it shows): `prefer` when it is one of them (the
    /// seat whose name was clicked, where two seats share a display cell), else the seat first, then the most people,
    /// then the lowest id.
    pub fn town_on(&self, fit: Fit, at: (usize, usize), prefer: Option<usize>) -> Option<&Pin> {
        if fit.is_empty() || fit.w != self.w || fit.h != self.h { return None; }
        let cell = fit.cell_of(at);
        let on = || self.towns.iter().filter(move |t| fit.at(t.pos) == at || t.pos == cell);
        on().find(|t| Some(t.town) == prefer)
            .or_else(|| on().min_by(|a, b| b.seat.cmp(&a.seat).then(b.pop.total_cmp(&a.pop)).then(a.town.cmp(&b.town))))
    }

    /// The town Enter opens from a display cell: one drawn on it, else the nearest town when it is within two map
    /// cells (each way) of the cell under the cursor. Never a town further off than the nearest the cursor's line
    /// names.
    pub fn town_at(&self, fit: Fit, at: (usize, usize), prefer: Option<usize>) -> Option<&Pin> {
        if fit.is_empty() || fit.w != self.w || fit.h != self.h { return None; }
        let cell = fit.cell_of(at);
        self.town_on(fit, at, prefer).or_else(|| self.nearest(cell).filter(|t| t.pos.0.abs_diff(cell.0) <= REACH && t.pos.1.abs_diff(cell.1) <= REACH))
    }

    /// What Enter opens from a display cell: the town there or next to it, else the realm holding the land, else
    /// nothing (the open sea, or land no realm holds).
    pub fn pick(&self, fit: Fit, at: (usize, usize), prefer: Option<usize>) -> Option<Ref> {
        if let Some(t) = self.town_at(fit, at, prefer) { return Some(Ref::Town(t.town)); }
        if fit.is_empty() || fit.w != self.w || fit.h != self.h { return None; }
        let o = self.owner[self.i(fit.cell_of(at))];
        (o >= 0).then_some(Ref::Realm(o as usize))
    }

    /// The cursor's line, in pieces: the land and what it is, the realm holding it, what Enter opens, the nearest town
    /// and how far when Enter opens something else, and where it is (row, column, as the Wars tab gives a host's
    /// place). What Enter opens comes before the nearest town, so a narrow window cuts the line after it.
    pub fn here(&self, fit: Fit, at: (usize, usize), prefer: Option<usize>) -> Vec<(String, Tone)> {
        if fit.is_empty() || fit.w != self.w || fit.h != self.h { return vec![("No land to show.".into(), Tone::Muted)]; }
        let p = fit.cell_of(at);
        let i = self.i(p);
        let t = self.terrain[i].clamp(0, 6) as usize;
        let mut place = if t == 0 {
            self.seas.iter().find(|x| x.0 as i32 == self.sea[i]).map(|x| x.1.clone()).unwrap_or_else(|| "the open sea".into())
        } else {
            match self.lands.get(self.land[i].max(0) as usize).filter(|_| self.land[i] >= 0) { Some(l) => format!("{} on {l}", TERRAIN_WORDS[t]), None => TERRAIN_WORDS[t].to_string() }
        };
        if self.corrupt[i] { place += ", corrupted"; }
        let sep = || (" · ".to_string(), Tone::Muted);
        let mut out = vec![(place, Tone::Plain), sep()];
        let o = self.owner[i];
        out.push(if o >= 0 { (self.realm_name(o as usize).to_string(), Tone::Realm(o as usize)) } else { ("no realm".into(), Tone::Muted) });
        out.push(sep());
        let to = self.pick(fit, at, prefer);
        match to {
            Some(to) => { out.push(("Enter: ".into(), Tone::Muted)); out.push((self.title(to), Tone::Door(to))); }
            None => out.push(("nothing here to open".into(), Tone::Muted)),
        }
        out.push(sep());
        // the nearest town, unless it is the town Enter opens (said once is enough)
        match self.town_on(fit, at, prefer).or_else(|| self.nearest(p)) {
            Some(n) if to == Some(Ref::Town(n.town)) => {}
            Some(n) if n.pos == p || fit.at(n.pos) == at => { out.push((format!("{} is here", n.name), Tone::Plain)); out.push(sep()); }
            Some(n) => {
                let d = (dist2(n.pos, p) as f64).sqrt().round().max(1.0) as usize;
                out.push((format!("{} {d} cell{} {}", n.name, if d == 1 { "" } else { "s" }, compass(p, n.pos)), Tone::Plain));
                out.push(sep());
            }
            None => { out.push(("no towns".into(), Tone::Muted)); out.push(sep()); }
        }
        out.push((format!("at {}, {}", p.0, p.1), Tone::Muted));
        out
    }
}

/// A seat's name placed on the map: its first display cell and the seat it names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label { pub row: usize, pub col: usize, pub text: String, pub town: usize }

impl Label {
    /// The cells it covers on its row.
    pub fn width(&self) -> usize { self.text.chars().count() }
}

/// Seat names placed where they fit, the realms holding most land first. Each tries the row of its seat to the
/// right of it and then to the left, then the rows above and below starting at its column and then ending at it.
/// A place is taken only when every cell of it is on the map, holds no symbol and no other name, and the cells
/// either side of it on its row hold no name (so two names never run together). A name that finds no place is left
/// off.
pub fn place_labels(cells: &[Vec<TermCell>], fit: Fit, seats: &[(usize, (usize, usize), String)]) -> Vec<Label> {
    const FREE: u8 = 0;
    const NAME: u8 = 2;
    let (nr, nc) = (fit.nr, fit.nc);
    if fit.is_empty() || cells.len() < nr || cells.iter().any(|r| r.len() < nc) { return vec![]; }
    let mut taken: Vec<Vec<u8>> = cells.iter().take(nr).map(|r| r.iter().take(nc).map(|c| if c.symbol.is_some() { 1 } else { FREE }).collect()).collect();
    let mut out = vec![];
    for (town, pos, name) in seats {
        let len = name.chars().count();
        if len == 0 || len > nc || pos.0 >= fit.h || pos.1 >= fit.w { continue; }
        let (r, c) = fit.at(*pos);
        let (r, c, n) = (r as i64, c as i64, len as i64);
        let tries = [(r, c + 1), (r, c - n), (r - 1, c), (r + 1, c), (r - 1, c + 1 - n), (r + 1, c + 1 - n)];
        let fits = |&(y, x): &(i64, i64), taken: &Vec<Vec<u8>>| {
            if y < 0 || x < 0 || y as usize >= nr || x as usize + len > nc { return false; }
            let (y, x) = (y as usize, x as usize);
            (x..x + len).all(|i| taken[y][i] == FREE) && (x == 0 || taken[y][x - 1] != NAME) && (x + len >= nc || taken[y][x + len] != NAME)
        };
        if let Some(&(y, x)) = tries.iter().find(|t| fits(t, &taken)) {
            let (y, x) = (y as usize, x as usize);
            for i in x..x + len { taken[y][i] = NAME; }
            out.push(Label { row: y, col: x, text: name.clone(), town: *town });
        }
    }
    out
}

/// The Map tab's picture: the cells, how they fit the pane, the seat names placed on them, the realms for the
/// legend, and what the cursor reads.
#[derive(Default)]
pub struct View { pub cells: Vec<Vec<TermCell>>, pub fit: Fit, pub labels: Vec<Label>, pub legend: Vec<usize>, pub look: Look }

/// The map fitted to `cols` by `rows` terminal cells, two map rows to a cell (half blocks).
///
/// When a good is chosen on the Trade tab its markets are marked: `$` where it is sold from, `!` where less than
/// half the want of it is met. Seats, hosts and monsters are drawn over them, and the seats' names beside them.
pub fn view(st: &State, cols: usize, rows: usize, good: Option<usize>) -> View {
    let (h, w) = (st.map.h, st.map.w);
    let owner = owner_realm(st);
    let look = Look::build(st, &owner);
    let legend = look.legend();
    let fit = Fit::new(w, h, cols, rows);
    if fit.is_empty() { return View { cells: vec![], fit, labels: vec![], legend, look }; }
    let colours = cell_colors_with(st, &owner);
    let mut cells: Vec<Vec<TermCell>> = (0..fit.nr).map(|r| (0..fit.nc).map(|c| {
        let x = fit.col(c);
        TermCell { top: colours[fit.half(2 * r) * w + x], bottom: colours[fit.half(2 * r + 1) * w + x], symbol: None }
    }).collect()).collect();
    let mut mark = |p: (usize, usize), ch: char, col: [u8; 3]| {
        if p.0 < h && p.1 < w { let (r, c) = fit.at(p); cells[r][c].symbol = Some((ch, col)); }
    };
    if let Some(g) = good.filter(|&g| g < world::goods::G) {
        for m in st.trade.markets.iter().filter(|m| st.towns.get(m.town).is_some_and(|t| t.alive)) {
            if m.sold.0[g] > 0.0 { mark(st.towns[m.town].pos, '$', [120, 230, 120]); }
            else if m.demand.0[g] > 0.0 && m.supply.0[g] < 0.5 { mark(st.towns[m.town].pos, '!', [255, 120, 90]); }
        }
    }
    for a in &st.armies { mark(a.pos, '⚔', [255, 255, 255]); }
    for m in st.monsters.iter().filter(|m| m.alive && matches!(m.kind, "dragon" | "calamity" | "demon")) {
        mark(m.pos, if m.kind == "calamity" { '✸' } else if m.kind == "dragon" { '▲' } else { '◆' }, if m.kind == "calamity" { [255, 60, 60] } else { [255, 140, 40] });
    }
    for t in st.towns.iter().filter(|t| t.alive && t.capital) { mark(t.pos, '♛', [255, 255, 255]); }
    let rank: Vec<usize> = { let mut r = vec![usize::MAX; look.held.len()]; for (n, &k) in legend.iter().enumerate() { r[k] = n; } r };
    let mut seats: Vec<&Pin> = look.towns.iter().filter(|t| t.seat).collect();
    seats.sort_by_key(|t| (rank.get(t.realm).copied().unwrap_or(usize::MAX), t.town));
    let seats: Vec<(usize, (usize, usize), String)> = seats.into_iter().map(|t| (t.town, t.pos, t.name.clone())).collect();
    let labels = place_labels(&cells, fit, &seats);
    View { cells, fit, labels, legend, look }
}

/// The Map tab's cursor: the display cell it is on, the fit it was placed for, and the map cell under it, which
/// carries it over a change of size. While the fit holds, the display cell is what counts, so a step never sticks
/// where several display cells show one map cell. `prefer` is the seat whose name put it there, opened before any
/// other seat drawn on the same display cell; any move forgets it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cursor { pub at: (usize, usize), pub fit: Fit, pub cell: Option<(usize, usize)>, pub prefer: Option<usize> }

impl Cursor {
    /// Fitted to the map as drawn now: where it was on the same fit, else on the display cell of its map cell (or of
    /// `start` the first time), always on the map.
    pub fn fit(&mut self, fit: Fit, start: impl FnOnce() -> (usize, usize)) {
        if fit.is_empty() { self.fit = fit; return; }
        if self.fit == fit && self.cell.is_some() { self.at = (self.at.0.min(fit.nr - 1), self.at.1.min(fit.nc - 1)); return; }
        let c = self.cell.unwrap_or_else(start);
        let c = (c.0.min(fit.h - 1), c.1.min(fit.w - 1));
        self.cell = Some(c);
        self.at = fit.at(c);
        self.fit = fit;
    }

    /// `n` steps of (`dr`, `dc`): each goes on to the next map cell (one display cell when the map is drawn smaller
    /// than it is, as many as show one map cell when it is drawn larger), and stops at the map's edge.
    pub fn step(&mut self, dr: i64, dc: i64, n: usize) {
        let f = self.fit;
        if f.is_empty() { return; }
        self.prefer = None;
        for _ in 0..n {
            let from = f.cell_of(self.at);
            loop {
                let (r, c) = (self.at.0 as i64 + dr, self.at.1 as i64 + dc);
                if r < 0 || c < 0 || r >= f.nr as i64 || c >= f.nc as i64 { break; }
                self.at = (r as usize, c as usize);
                if f.cell_of(self.at) != from { break; }
            }
        }
        self.cell = Some(f.cell_of(self.at));
    }

    /// Straight to a display cell, kept on the map.
    pub fn put(&mut self, at: (usize, usize)) {
        let f = self.fit;
        if f.is_empty() { return; }
        self.prefer = None;
        self.at = (at.0.min(f.nr - 1), at.1.min(f.nc - 1));
        self.cell = Some(f.cell_of(self.at));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pane sizes from none at all to far larger than the world, by way of the default terminal's map.
    const PANES: [(usize, usize); 7] = [(0, 0), (1, 1), (5, 90), (78, 12), (158, 36), (400, 100), (1000, 3)];
    const WORLDS: [(usize, usize); 6] = [(480, 270), (240, 135), (640, 360), (16, 16), (7, 3), (1, 1)];

    /// Every display cell stands for a cell of the map and every map cell is drawn on the pane; drawn smaller than
    /// it is, a display cell's own map cell is drawn in that display cell. A pane or a world with no room is empty.
    #[test]
    fn the_fit_fills_the_pane_and_keeps_to_the_map() {
        for (w, h) in WORLDS {
            for (cols, rows) in PANES {
                let f = Fit::new(w, h, cols, rows);
                assert_eq!(f.is_empty(), cols == 0 || rows == 0, "{w}x{h} in {cols}x{rows}");
                if f.is_empty() { continue; }
                assert_eq!((f.nc, f.nr), (cols, rows), "the map does not fill a {cols}x{rows} pane");
                for r in 0..f.nr { for c in 0..f.nc {
                    let p = f.cell_of((r, c));
                    assert!(p.0 < h && p.1 < w && f.half(2 * r) < h && f.half(2 * r + 1) < h && f.col(c) < w);
                    if cols <= w && rows <= h { assert_eq!(f.at(p), (r, c), "{w}x{h} in {cols}x{rows}: display cell {r},{c}"); }
                } }
                for p in [(0, 0), (h - 1, w - 1), (0, w - 1), (h - 1, 0), (h / 2, w / 2)] { let d = f.at(p); assert!(d.0 < f.nr && d.1 < f.nc); }
            }
        }
        assert!(Fit::new(0, 0, 80, 20).is_empty() && Fit::new(10, 0, 80, 20).is_empty());
    }

    /// The cursor goes to every edge and corner and no further, one map cell a step whether the map is drawn smaller
    /// or larger than it is, and a new size puts it back on its own map cell.
    #[test]
    fn the_cursor_moves_and_stops_at_every_edge_and_corner() {
        for (w, h, cols, rows) in [(480, 270, 158, 36), (480, 270, 78, 12), (16, 16, 158, 36), (7, 3, 40, 10), (1, 1, 30, 9), (240, 135, 1, 1)] {
            let f = Fit::new(w, h, cols, rows);
            let mut c = Cursor::default();
            c.step(1, 1, 5); // no fit yet: nothing moves, nothing breaks
            c.fit(f, || (h / 2, w / 2));
            assert_eq!(c.cell, Some((h / 2, w / 2)));
            let far = 10 * (w + h + cols + rows);
            for (dr, dc, want) in [(-1, 0, None), (0, -1, Some((0, 0))), (0, 1, Some((0, cols - 1))), (1, 0, Some((rows - 1, cols - 1))), (0, -1, Some((rows - 1, 0))), (-1, 0, Some((0, 0)))] {
                c.step(dr, dc, far);
                if let Some(want) = want { assert_eq!(c.at, want, "{w}x{h} in {cols}x{rows}"); }
                let before = c.at;
                c.step(dr, dc, 3);
                assert_eq!(c.at, before, "the cursor left the map at {before:?}");
                assert_eq!(c.cell, Some(f.cell_of(c.at)));
            }
            // from the left edge to the right one a step at a time: every map column shown, each once, in order
            c.put((0, 0));
            let mut seen = vec![f.cell_of(c.at).1];
            loop { let (at, cell) = (c.at, c.cell); c.step(0, 1, 1); if c.at == at { break; } else if c.cell != cell { seen.push(f.cell_of(c.at).1); } }
            let shown: std::collections::BTreeSet<usize> = (0..cols).map(|x| f.cell_of((0, x)).1).collect();
            assert_eq!(seen, shown.into_iter().collect::<Vec<_>>(), "{w}x{h} in {cols}x{rows}");
            // and back, and down: no step sticks on a map cell drawn wider or taller than one display cell (at the edge
            // the last step may slide along the edge's own map cell, which changes nothing that is drawn)
            let moves = |c: &mut Cursor, dr: i64, dc: i64| {
                let mut n = 0;
                loop { let (at, cell) = (c.at, c.cell); c.step(dr, dc, 1); if c.at == at { break; } else if c.cell != cell { n += 1; } }
                n
            };
            let n = moves(&mut c, 0, -1);
            assert_eq!((c.at.1, n), (0, seen.len() - 1));
            c.put((0, 0));
            let down = moves(&mut c, 1, 0);
            let rows_shown: std::collections::BTreeSet<usize> = (0..rows).map(|y| f.cell_of((y, 0)).0).collect();
            assert_eq!(down, rows_shown.len() - 1);
            // a new size: back on its own map cell
            c.put((rows / 2, cols / 3));
            let cell = c.cell.unwrap();
            let g = Fit::new(w, h, cols / 2 + 1, rows + 3);
            c.fit(g, || (0, 0));
            assert_eq!((c.cell, c.at), (Some(cell), g.at(cell)));
            c.fit(Fit::new(w, h, 0, 0), || (0, 0));
            c.step(1, 1, 3);
            c.put((5, 5));
        }
    }

    fn crowded() -> (Vec<Vec<TermCell>>, Fit) {
        let f = Fit::new(60, 20, 30, 10);
        let mut cells: Vec<Vec<TermCell>> = (0..10).map(|_| (0..30).map(|_| TermCell { top: [0; 3], bottom: [0; 3], symbol: None }).collect()).collect();
        for (r, c) in [(4, 10), (5, 13), (5, 11), (0, 0), (9, 29)] { cells[r][c].symbol = Some(('♛', [255; 3])); }
        (cells, f)
    }

    /// Two names never share a cell or run together, none covers a symbol or leaves the map, and a crowd of seats
    /// keeps the names that fit.
    fn check_labels(cells: &[Vec<TermCell>], f: Fit, labels: &[Label]) {
        for (i, a) in labels.iter().enumerate() {
            assert!(a.row < f.nr && a.col + a.width() <= f.nc, "{a:?} leaves the map");
            assert!((a.col..a.col + a.width()).all(|x| cells[a.row][x].symbol.is_none()), "{a:?} covers a symbol");
            for b in &labels[i + 1..] {
                assert!(a.row != b.row || a.col + a.width() < b.col || b.col + b.width() < a.col, "{a:?} and {b:?} touch");
            }
        }
    }

    #[test]
    fn seat_names_never_overlap() {
        let (cells, f) = crowded();
        let seats: Vec<(usize, (usize, usize), String)> = [(8, 20), (8, 24), (10, 22), (9, 21), (8, 22), (0, 0), (19, 59), (8, 20), (12, 40)].iter().enumerate()
            .map(|(i, &p)| (i, p, ["Velm", "Ostmark", "Aster", "Halwick", "Ny", "Corner", "Far", "Velm Again", "A Name Far Too Long To Fit Beside Anything At All"][i].to_string())).collect();
        let labels = place_labels(&cells, f, &seats);
        check_labels(&cells, f, &labels);
        assert!(labels.len() >= 5 && labels.len() < seats.len(), "{labels:?}");
        assert_eq!(labels[0], Label { row: 4, col: 11, text: "Velm".into(), town: 0 }, "the first seat does not take the place to its right");
        assert!(place_labels(&cells, Fit::default(), &seats).is_empty() && place_labels(&[], f, &seats).is_empty());
        // a real world, at every pane size: the same rules, and names placed where there is room
        let (s, i) = world::engine::seed_state(3);
        let mut st = State::new_world(120, 68, s, i);
        st.run_years(40);
        for (cols, rows) in PANES {
            let v = view(&st, cols, rows, None);
            assert_eq!((v.cells.len(), v.cells.first().map(|r| r.len()).unwrap_or(0)), (v.fit.nr, v.fit.nc));
            check_labels(&v.cells, v.fit, &v.labels);
            if cols >= 78 && rows >= 12 { assert!(!v.labels.is_empty(), "no seat is named at {cols}x{rows}"); }
        }
    }

    /// A world with no cells, a pane with no room, and the smallest world: nothing to pick, no panic, words that say so.
    #[test]
    fn an_empty_or_tiny_world_reads_and_picks_safely() {
        let look = Look::default();
        assert_eq!(look.here(Fit::default(), (0, 0), None), vec![("No land to show.".to_string(), Tone::Muted)]);
        assert!(look.pick(Fit::new(4, 4, 10, 10), (3, 3), None).is_none() && look.nearest((0, 0)).is_none() && look.legend().is_empty());
        assert_eq!(look.start(), (0, 0));
        let (s, i) = world::engine::seed_state(5);
        let st = State::new_world(16, 16, s, i);
        for (cols, rows) in PANES {
            let v = view(&st, cols, rows, Some(0));
            let mut c = Cursor::default();
            c.fit(v.fit, || v.look.start());
            for at in [(0, 0), (usize::MAX / 4, usize::MAX / 4), (0, usize::MAX / 4), (usize::MAX / 4, 0)] {
                c.put(at);
                let words: String = v.look.here(v.fit, c.at, None).into_iter().map(|p| p.0).collect();
                assert!(!words.is_empty());
                if let Some(to) = v.look.pick(v.fit, c.at, None) { assert_ne!(v.look.title(to), "-"); }
            }
        }
    }

    /// Eight points of the compass, north up the map.
    /// Two seats drawn on one display cell: the one with more people is opened, unless the cursor was put there by the
    /// other's name (`Cursor::prefer`, forgotten on any move), and the cursor's line names what Enter opens. A town
    /// within two map cells of the cursor is opened from a cell it is not drawn on; one four cells off is not, and the
    /// realm holding the land is.
    #[test]
    fn a_named_seat_is_opened_where_two_share_a_cell_and_a_near_town_is_reached() {
        let (w, h) = (40usize, 20usize);
        let n = w * h;
        let look = Look { w, h, terrain: vec![1; n], owner: vec![0; n], land: vec![0; n], sea: vec![-1; n], corrupt: vec![false; n],
            towns: vec![Pin { town: 0, pos: (4, 4), name: "Ash".into(), realm: 0, seat: true, pop: 900.0 },
                        Pin { town: 1, pos: (4, 5), name: "Birch".into(), realm: 1, seat: true, pop: 400.0 },
                        Pin { town: 2, pos: (15, 30), name: "Cedar".into(), realm: 0, seat: false, pop: 100.0 }],
            realms: vec![("the Kingdom of Ash".into(), [200, 0, 0]), ("the Kingdom of Birch".into(), [0, 200, 0])], held: vec![n, 0],
            lands: vec!["Ullund".into()], seas: vec![] };
        let words = |fit: Fit, at: (usize, usize), prefer: Option<usize>| look.here(fit, at, prefer).into_iter().map(|p| p.0).collect::<String>();
        // drawn at a quarter of its size, Ash and Birch share display cell (1, 1)
        let small = Fit::new(w, h, 10, 5);
        assert_eq!((small.at((4, 4)), small.at((4, 5))), ((1, 1), (1, 1)));
        assert_eq!(look.pick(small, (1, 1), None), Some(Ref::Town(0)), "the seat with more people");
        assert!(words(small, (1, 1), None).contains("Enter: Ash") && !words(small, (1, 1), None).contains("Birch"), "{}", words(small, (1, 1), None));
        assert_eq!(look.pick(small, (1, 1), Some(1)), Some(Ref::Town(1)), "the seat whose name was clicked");
        assert!(words(small, (1, 1), Some(1)).contains("Enter: Birch"), "{}", words(small, (1, 1), Some(1)));
        assert_eq!(look.pick(small, (1, 1), Some(2)), Some(Ref::Town(0)), "a town not drawn on the cell is no preference");
        for mv in [|c: &mut Cursor| c.step(0, 1, 1), |c: &mut Cursor| c.put((0, 0))] {
            let mut c = Cursor { at: (1, 1), fit: small, cell: Some((6, 6)), prefer: Some(1) };
            mv(&mut c);
            assert_eq!(c.prefer, None, "a move kept the clicked seat");
        }
        // at full width, Cedar two map cells off is opened from a cell it is not drawn on; four cells off it is not
        let full = Fit::new(w, h, 40, 10);
        assert_eq!((full.at((15, 30)), full.cell_of((7, 32)), full.cell_of((7, 34))), ((7, 30), (15, 32), (15, 34)));
        assert_eq!(look.pick(full, (7, 32), None), Some(Ref::Town(2)));
        assert!(words(full, (7, 32), None).contains("Enter: Cedar"), "{}", words(full, (7, 32), None));
        assert_eq!(look.pick(full, (7, 34), None), Some(Ref::Realm(0)));
        let far = words(full, (7, 34), None);
        assert!(far.contains("Enter: the Kingdom of Ash") && far.contains("Cedar 4 cells"), "{far}");
    }

    #[test]
    fn the_compass_points_the_right_way() {
        let o = (10, 10);
        for (p, want) in [((10, 15), "E"), ((5, 15), "NE"), ((2, 10), "N"), ((5, 5), "NW"), ((10, 1), "W"), ((15, 5), "SW"), ((19, 10), "S"), ((15, 15), "SE")] {
            assert_eq!(compass(o, p), want, "{p:?}");
        }
    }
}
