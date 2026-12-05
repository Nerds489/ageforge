//! The Map tab: a cursor on the map, a line telling what is under it, Enter through the doors, a legend of realm
//! colours and the seats' names. Looking changes nothing in the world: all of it reads the picture and the snapshot
//! kept since the map was last built (`map::view`), never the world itself.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::Frame;
use world::state::State;

use super::{notify, App};
use crate::kit::*;
use crate::map::{self, Tone};
use crate::pages::{self, Ref};

/// The Map tab's place in `TABS`.
pub(super) const MAP: usize = 8;
/// How many cells a step with Shift goes.
const FAST: usize = 8;

/// The cursor, whether the map has the arrow keys, and where the map was last drawn (for the mouse).
#[derive(Default)]
pub(super) struct MapTab {
    pub cur: map::Cursor,
    /// The map has taken the arrow keys: Left and Right move the cursor instead of changing tab.
    pub held: bool,
    area: Rect,
}

/// Rows of the pane under the map: the cursor's line, the legend and the symbols' key from six rows, the cursor's
/// line alone from three, none under that. Returns (map rows, rows under it).
pub(super) fn layout(height: u16) -> (u16, u16) {
    let under = if height >= 6 { 3 } else if height >= 3 { 1 } else { 0 };
    (height - under, under)
}

/// The keys the footer shows while the map has the focus: while it has the arrows and while it has not, with years
/// running and without (Esc stops a run before it lets go of the map, so Tab lets go while years run). `space` is
/// the space bar's word as the footer gives it everywhere (watch, stop or Stop).
pub(super) fn keys(held: bool, running: bool, space: (&'static str, &'static str)) -> Vec<(&'static str, &'static str)> {
    match (held, running) {
        (true, false) => vec![("←↑↓→", "move"), ("shift", "×8"), ("enter", "open"), ("esc", "let go"), space, ("^q", "Quit")],
        (true, true) => vec![("←↑↓→", "move"), ("enter", "open"), ("esc", "Stop"), ("tab", "let go"), space, ("^q", "Quit")],
        (false, false) => vec![("↑↓", "take the map"), ("enter", "open"), ("1-9", "advance"), space, ("←→", "tabs"), ("^q", "Quit"), ("tab", "pane")],
        (false, true) => vec![("↑↓", "take the map"), ("esc", "Stop"), space, ("- +", "pace"), ("←→", "tabs"), ("^q", "Quit")],
    }
}

fn rgb(c: [u8; 3]) -> Color { Color::Rgb(c[0], c[1], c[2]) }

/// The map's cells as lines, the seats' names written over them.
fn lines(v: &map::View) -> Vec<Line<'static>> {
    let mut rows: Vec<Vec<Span<'static>>> = v.cells.iter().map(|row| row.iter().map(|c| match c.symbol {
        Some((ch, col)) => Span::styled(ch.to_string(), Style::default().fg(rgb(col)).bg(rgb(c.bottom)).add_modifier(Modifier::BOLD)),
        None => Span::styled("▀", Style::default().fg(rgb(c.top)).bg(rgb(c.bottom))),
    }).collect()).collect();
    for l in &v.labels {
        for (i, ch) in l.text.chars().enumerate() {
            let (Some(row), Some(cell)) = (rows.get_mut(l.row), v.cells.get(l.row).and_then(|r| r.get(l.col + i))) else { continue };
            // white on a darkened copy of the land beneath, so the name reads on any colour and the realm shows through
            let bg = [0, 1, 2].map(|k| ((cell.top[k] as u16 + cell.bottom[k] as u16) * 2 / 10) as u8);
            if let Some(s) = row.get_mut(l.col + i) { *s = Span::styled(ch.to_string(), Style::default().fg(Color::White).bg(rgb(bg)).add_modifier(Modifier::BOLD)); }
        }
    }
    rows.into_iter().map(Line::from).collect()
}

impl App {
    /// Build the map for the pane `body` (on a new year, an act, or a resize; never on a keypress).
    pub(super) fn build_map(&mut self, st: &State, body: Rect) {
        let (rows, _) = layout(body.height);
        let v = map::view(st, body.width.saturating_sub(2) as usize, rows as usize, self.trade_good());
        self.views.map = lines(&v);
        self.views.map_view = Some(v);
        self.views.map_size = (body.width, body.height);
    }

    /// A key on the Map tab, before the world's own bindings. Returns true when the map took it.
    pub(super) fn map_key(&mut self, k: KeyEvent) -> bool {
        // leaving the tab or the map's focus lets go of the map; a page opened from it does not (the page has the focus
        // while it is open), so Esc from the page comes back to the map as it was held, whatever keys the page was given
        if self.tab != MAP { self.map_tab.held = false; return false; }
        if !self.trail.is_empty() { return false; }
        if self.ui.focus != "map" { self.map_tab.held = false; return false; }
        let (shift, held) = (k.modifiers.contains(KeyModifiers::SHIFT), self.map_tab.held);
        let n = if shift { FAST } else { 1 };
        let c = &mut self.map_tab.cur;
        let half = (c.fit.nr / 2).max(1);
        match k.code {
            // until the map is taken, Left and Right change tab as they do everywhere
            KeyCode::Left | KeyCode::Right if !held && !shift => return false,
            KeyCode::Left => c.step(0, -1, n),
            KeyCode::Right => c.step(0, 1, n),
            KeyCode::Up => c.step(-1, 0, n),
            KeyCode::Down => c.step(1, 0, n),
            KeyCode::PageUp => c.put((c.at.0.saturating_sub(half), c.at.1)),
            KeyCode::PageDown => c.put((c.at.0 + half, c.at.1)),
            KeyCode::Home => c.put((c.at.0, 0)),
            KeyCode::End => c.put((c.at.0, usize::MAX / 4)),
            KeyCode::Enter => { self.map_tab.held = true; self.map_open(); return true; }
            KeyCode::Esc if held => { self.map_tab.held = false; return true; }
            KeyCode::Tab | KeyCode::BackTab => { self.map_tab.held = false; return false; }
            _ => return false,
        }
        self.map_tab.held = true;
        true
    }

    /// Enter on the map: the town on the cursor or next to it, else the realm holding the land.
    fn map_open(&mut self) {
        let Some(v) = &self.views.map_view else { return };
        match v.look.pick(self.map_tab.cur.fit, self.map_tab.cur.at, self.map_tab.cur.prefer) {
            Some(to) => self.open(to),
            None => notify(&mut self.toasts, "The open sea, or land no realm holds: nothing here has a page of its own.", false),
        }
    }

    /// A click on the map puts the cursor there (on a seat's name, on its seat) and gives the map the arrows; a click
    /// on the cursor's own cell opens it, as a second click on a row does. Returns true when the click was the map's.
    pub(super) fn map_click(&mut self, m: &MouseEvent) -> bool {
        if self.tab != MAP || !self.trail.is_empty() || self.ui.open.is_some() || !matches!(m.kind, MouseEventKind::Down(MouseButton::Left)) { return false; }
        let a = self.map_tab.area;
        if !a.contains(Position { x: m.column, y: m.row }) { return false; }
        let mut at = ((m.row - a.y) as usize, (m.column - a.x) as usize);
        // a click on a seat's name is a click on its seat, and that seat is the one opened where another shares its cell
        let mut named = None;
        if let Some(v) = &self.views.map_view {
            let col = at.1;
            if let Some(l) = v.labels.iter().find(|l| l.row == at.0 && col >= l.col && col < l.col + l.width()) {
                if let Some(t) = v.look.towns.iter().find(|t| t.town == l.town) { at = v.fit.at(t.pos); named = Some(t.town); }
            }
        }
        self.ui.focus = "map".into();
        self.map_tab.held = true;
        let fit = self.views.map_view.as_ref().map(|v| v.fit).unwrap_or_default();
        let c = &mut self.map_tab.cur;
        if c.at == at && c.fit == fit && (named.is_none() || c.prefer == named) { self.map_open(); }
        else { c.put(at); c.prefer = named; }
        true
    }

    /// The Map tab: the map, the cursor on it, and under it the cursor's line, the legend and the symbols' key.
    pub(super) fn draw_map(&mut self, f: &mut Frame, r: Rect) {
        // where a click reaches the map: nowhere until this frame draws it
        self.map_tab.area = Rect::default();
        self.ui.pane(f, r, "map");
        if self.ui.focus != "map" { self.map_tab.held = false; }
        let r = r.intersection(f.area());
        if r.width < 3 || r.height == 0 { return; }
        let (rows, under) = layout(r.height);
        let (x0, width) = (r.x + 1, r.width.saturating_sub(2));
        for (i, l) in self.views.map.iter().enumerate().take(rows as usize) { f.buffer_mut().set_line(x0, r.y + i as u16, l, width); }
        let Some(v) = &self.views.map_view else {
            if under > 0 { f.buffer_mut().set_stringn(x0, r.y + rows, "Drawing the map...", width as usize, Style::default().fg(MUTED)); }
            return;
        };
        // the map as last built (while years run it can be a frame behind a resize): the part of it on the pane
        let cur = &mut self.map_tab.cur;
        cur.fit(v.fit, || v.look.start());
        let area = Rect { x: x0, y: r.y, width: v.fit.nc.min(u16::MAX as usize) as u16, height: v.fit.nr.min(u16::MAX as usize) as u16 }
            .intersection(Rect { x: x0, y: r.y, width, height: rows });
        self.map_tab.area = area;
        if !v.fit.is_empty() && area.width > 0 && area.height > 0 {
            // every display cell showing the cursor's map cell (one, unless the map is drawn larger than it is)
            let fit = v.fit;
            let cell = fit.cell_of(cur.at);
            let (ry, rx) = (fit.nr / fit.h + 1, fit.nc / fit.w + 1);
            let held = self.map_tab.held;
            let buf = f.buffer_mut();
            for y in cur.at.0.saturating_sub(ry)..=(cur.at.0 + ry).min(fit.nr - 1) {
                for x in cur.at.1.saturating_sub(rx)..=(cur.at.1 + rx).min(fit.nc - 1) {
                    let p = Position { x: area.x + x as u16, y: area.y + y as u16 };
                    if fit.cell_of((y, x)) != cell || !area.contains(p) || !buf.area.contains(p) { continue; }
                    let c = &mut buf[p];
                    // a seat, host or monster under the cursor keeps its symbol; land and names show the cross
                    if !v.cells.get(y).and_then(|row| row.get(x)).is_some_and(|tc| tc.symbol.is_some()) { c.set_symbol("╋"); }
                    c.set_style(if held { Style::default().fg(Color::Black).bg(ACCENT).add_modifier(Modifier::BOLD) } else { Style::default().fg(ACCENT).add_modifier(Modifier::BOLD) });
                }
            }
        }
        if under == 0 { return; }
        // the cursor's line
        let spans: Vec<Span> = v.look.here(cur.fit, cur.at, cur.prefer).into_iter().map(|(t, tone)| {
            let st = match tone {
                Tone::Plain => Style::default().fg(TEXT),
                Tone::Muted => Style::default().fg(MUTED),
                Tone::Realm(k) => Style::default().fg(rgb(v.look.realm_color(k))).add_modifier(Modifier::BOLD),
                Tone::Door(to) => pages::door_style(to),
            };
            Span::styled(t, st)
        }).collect();
        f.buffer_mut().set_line(x0, r.y + rows, &Line::from(spans), width);
        if under < 3 { return; }
        // the legend: the realms holding most land first, as many as fit; each is a door to its realm
        let (y, end) = (r.y + rows + 1, x0 + width);
        let mut x = x0;
        for (n, &k) in v.legend.iter().enumerate() {
            let name = v.look.realm_name(k);
            let w = name.chars().count() as u16 + 2;
            let rest = v.legend.len() - n;
            let more = format!("+{} more", rest);
            // room for this one, and for the count of the rest after it unless it is the last
            let need = w + if rest > 1 { 2 + more.len() as u16 } else { 0 };
            if x + need > end {
                if x + more.len() as u16 <= end { f.buffer_mut().set_stringn(x, y, &more, (end - x) as usize, Style::default().fg(MUTED)); }
                break;
            }
            let buf = f.buffer_mut();
            buf.set_string(x, y, "■ ", Style::default().fg(rgb(v.look.realm_color(k))));
            buf.set_string(x + 2, y, name, Style::default().fg(TEXT));
            self.doors.push(vec![Ref::Realm(k)]);
            self.ui.hits.push((Rect { x, y, width: w, height: 1 }, format!("door:{}", self.doors.len() - 1)));
            x += w + 2;
        }
        // the symbols' key, and where the whole map is on disk
        let marks = self.trade_good().map(|g| format!("$ sells {0}  ! lacks {0}  ", world::goods::GOODS[g].name)).unwrap_or_default();
        if let Some(s) = &self.s {
            let key = format!("♛ seat  ⚔ host  ▲ dragon  ◆ demon  ✸ calamity  {marks} Full map: {}", s.dir.join("maps").join("latest.png").display());
            f.buffer_mut().set_stringn(x0, r.y + rows + 2, key, width as usize, Style::default().fg(MUTED));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{lk, Session};
    use crossterm::event::KeyEventKind;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    use std::path::PathBuf;
    use std::sync::atomic::Ordering;
    use std::sync::Arc;
    use std::time::Duration;

    /// From no window at all to a large one, by way of the default 80 x 24 and the sizes either side of each limit.
    const WINDOWS: [(u16, u16); 12] = [(0, 0), (1, 1), (20, 5), (52, 10), (71, 30), (72, 19), (72, 20), (80, 24), (80, 29), (100, 30), (160, 48), (200, 60)];

    fn screen(app: &mut App, w: u16, h: u16) -> String {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        t.draw(|f| app.draw(f)).unwrap();
        let buf = t.backend().buffer().clone();
        (0..h).map(|y| (0..w).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>() + "\n").collect()
    }

    fn draw(app: &mut App, w: u16, h: u16) { screen(app, w, h); }

    fn key(app: &mut App, code: KeyCode, mods: KeyModifiers) { app.key(KeyEvent { code, modifiers: mods, kind: KeyEventKind::Press, state: crossterm::event::KeyEventState::NONE }); }
    fn press(app: &mut App, code: KeyCode) { key(app, code, KeyModifiers::NONE); }

    fn click(app: &mut App, x: u16, y: u16) {
        app.mouse(MouseEvent { kind: MouseEventKind::Down(MouseButton::Left), column: x, row: y, modifiers: KeyModifiers::NONE });
        draw(app, 160, 48);
    }

    /// A world of `w` by `h` with `years` of history, open on its Map tab at 160 x 48.
    fn grown(tag: &str, w: usize, h: usize, years: i64) -> (PathBuf, Arc<Session>, App) {
        let dir = std::env::temp_dir().join(format!("ageforge-map-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let s = Session::create(&dir, tag, 3, w, h).unwrap();
        s.advance(years, false);
        while s.running.load(Ordering::SeqCst) { std::thread::sleep(Duration::from_millis(20)); }
        let mut app = App::new();
        app.enter_world(s.clone());
        draw(&mut app, 160, 48);
        app.toasts.clear();
        app.modal = super::super::Modal::None; // a run of ten years or more ends on the desk's digest: closed, as Esc would
        app.set_tab(MAP);
        draw(&mut app, 160, 48);
        (dir, s, app)
    }

    /// What the world holds that looking at the map could have changed: its year, its record and the acts on it.
    fn untouched(s: &Session, app: &App) -> (i64, usize, u64) { (s.world.lock().unwrap().year, lk(&s.events).len(), app.acts) }

    /// Left and Right change tab until the map is taken; Up, Down or Shift with an arrow take it, and then every arrow
    /// moves the cursor; Esc or Tab let it go. None of it changes the world.
    #[test]
    fn the_map_takes_the_arrows_only_once_taken() {
        let (dir, s, mut app) = grown("keys", 240, 135, 30);
        let before = untouched(&s, &app);
        assert_eq!((app.ui.focus.as_str(), app.map_tab.held), ("map", false));
        press(&mut app, KeyCode::Right);
        assert_eq!(app.tab, MAP + 1, "Right on a map not taken did not change tab");
        app.set_tab(MAP);
        draw(&mut app, 160, 48);
        // the cursor starts on a seat, away from the top and left edges of a grown world
        app.map_tab.cur.put((10, 10));
        let at = app.map_tab.cur.at;
        press(&mut app, KeyCode::Down);
        assert!(app.map_tab.held && app.tab == MAP && app.map_tab.cur.at == (at.0 + 1, at.1));
        press(&mut app, KeyCode::Right);
        press(&mut app, KeyCode::Left);
        press(&mut app, KeyCode::Left);
        assert_eq!((app.tab, app.map_tab.cur.at), (MAP, (at.0 + 1, at.1 - 1)), "a taken map's Left and Right did not move the cursor");
        key(&mut app, KeyCode::Up, KeyModifiers::SHIFT);
        assert_eq!(app.map_tab.cur.at, (at.0 + 1 - FAST, at.1 - 1));
        press(&mut app, KeyCode::Home);
        press(&mut app, KeyCode::PageUp);
        assert_eq!(app.map_tab.cur.at, (0, 0));
        press(&mut app, KeyCode::End);
        assert_eq!(app.map_tab.cur.at.1, app.map_tab.cur.fit.nc - 1);
        press(&mut app, KeyCode::Esc);
        assert!(!app.map_tab.held && app.tab == MAP && app.trail.is_empty());
        press(&mut app, KeyCode::Right);
        assert_eq!(app.tab, MAP + 1, "Right after Esc let go of the map did not change tab");
        // Tab hands the focus on and lets go; Shift with an arrow takes the map
        app.set_tab(MAP);
        draw(&mut app, 160, 48);
        key(&mut app, KeyCode::Right, KeyModifiers::SHIFT);
        assert!(app.map_tab.held && app.tab == MAP);
        press(&mut app, KeyCode::Tab);
        assert!(app.ui.focus != "map" && !app.map_tab.held);
        press(&mut app, KeyCode::Left);
        assert_eq!(app.tab, MAP - 1);
        // leaving the tab lets go, and coming back finds the cursor where it was
        app.set_tab(MAP);
        draw(&mut app, 160, 48);
        assert!(!app.map_tab.held && app.map_tab.cur.at.1 == app.map_tab.cur.fit.nc - 1);
        assert_eq!(untouched(&s, &app), before, "looking at the map changed the world");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Enter on a town opens that town's page, on open land the page of the realm holding it, on the open sea nothing;
    /// Esc comes back to the map with the cursor where it was. The cursor's line names what Enter opens.
    #[test]
    fn enter_opens_the_town_under_the_cursor_and_else_the_realm() {
        let (dir, s, mut app) = grown("enter", 240, 135, 40);
        let before = untouched(&s, &app);
        let fit = app.views.map_view.as_ref().unwrap().fit;
        let (town, name, land, realm, sea) = {
            let st = s.world.lock().unwrap();
            let alive: Vec<usize> = (0..st.towns.len()).filter(|&t| st.towns[t].alive).collect();
            let pos = |t: usize| st.towns[t].pos;
            let on = |t: usize, d: (usize, usize)| fit.at(pos(t)) == d || pos(t) == fit.cell_of(d);
            let near = |t: usize, p: (usize, usize)| pos(t).0.abs_diff(p.0) <= map::REACH && pos(t).1.abs_diff(p.1) <= map::REACH;
            let town = *alive.iter().find(|&&t| { let d = fit.at(pos(t)); alive.iter().filter(|&&u| on(u, d)).count() == 1 }).expect("no town stands alone on the map");
            let cells: Vec<(usize, usize)> = (0..fit.nr).flat_map(|r| (0..fit.nc).map(move |c| (r, c))).collect();
            let clear = |d: (usize, usize)| alive.iter().all(|&u| !on(u, d) && !near(u, fit.cell_of(d)));
            let land = *cells.iter().find(|&&d| { let p = fit.cell_of(d); st.owner.at(p.0, p.1) >= 0 && clear(d) }).expect("no realm holds land away from its towns");
            let p = fit.cell_of(land);
            let realm = st.towns[st.owner.at(p.0, p.1) as usize].realm;
            let sea = *cells.iter().find(|&&d| { let p = fit.cell_of(d); st.map.terrain.at(p.0, p.1) == 0 && st.owner.at(p.0, p.1) < 0 && clear(d) }).expect("no open sea");
            (town, st.towns[town].name.clone(), land, realm, sea)
        };
        app.map_tab.cur.put(fit.at(s.world.lock().unwrap().towns[town].pos));
        let text = screen(&mut app, 160, 48);
        // what Enter opens is said once: the town is not named again as the nearest
        assert!(text.contains(&format!("Enter: {name}")) && !text.contains(&format!("{name} is here")), "{text}");
        let at = app.map_tab.cur.at;
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.trail.last().map(|c| c.to), Some(Ref::Town(town)));
        let text = screen(&mut app, 160, 48);
        assert!(text.contains("Map › ") && app.page.as_ref().is_some_and(|p| p.1.of == Ref::Town(town)), "{text}");
        // keys pressed on the page are the page's, and Esc comes back to the map as it was held
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::End);
        press(&mut app, KeyCode::Esc);
        draw(&mut app, 160, 48);
        assert!(app.trail.is_empty() && app.ui.focus == "map" && app.map_tab.cur.at == at && app.map_tab.held, "the page let go of the map");
        app.map_tab.cur.put(land);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.trail.last().map(|c| c.to), Some(Ref::Realm(realm)), "Enter on a realm's open land did not open the realm");
        press(&mut app, KeyCode::Esc);
        app.map_tab.cur.put(sea);
        draw(&mut app, 160, 48);
        press(&mut app, KeyCode::Enter);
        assert!(app.trail.is_empty() && app.toasts.iter().any(|t| t.text.contains("nothing here has a page")), "Enter on the open sea opened something");
        assert_eq!(untouched(&s, &app), before, "looking at the map changed the world");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The footer gives the map's keys only while the map has the focus. While years run, Esc stops them before it
    /// would let go of the map, so the footer gives Esc as Stop and Tab as the way to let go.
    #[test]
    fn the_footer_gives_the_keys_the_map_has_now() {
        let (dir, s, mut app) = grown("footer", 240, 135, 10);
        let foot = |app: &mut App| screen(app, 160, 48).lines().last().unwrap_or_default().to_string();
        assert!(foot(&mut app).contains(" take the map "), "{}", foot(&mut app));
        press(&mut app, KeyCode::Tab);
        let f = foot(&mut app);
        assert!(app.ui.focus != "map" && !f.contains("take the map"), "the footer gave the map's keys to another pane: {f}");
        app.ui.focus = "map".into();
        press(&mut app, KeyCode::Down);
        let f = foot(&mut app);
        assert!(app.map_tab.held && f.contains(" move ") && f.contains(" esc  let go "), "{f}");
        s.running.store(true, Ordering::SeqCst);
        let f = foot(&mut app);
        assert!(f.contains(" esc  Stop ") && f.contains(" tab  let go ") && f.contains(" move "), "{f}");
        press(&mut app, KeyCode::Esc);
        assert!(s.stop.load(Ordering::SeqCst) && app.map_tab.held, "Esc while years run did not stop them, or let go of the map");
        press(&mut app, KeyCode::Tab);
        assert!(!app.map_tab.held, "Tab while years run did not let go of the map");
        s.running.store(false, Ordering::SeqCst);
        s.stop.store(false, Ordering::SeqCst);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A click puts the cursor on the map, a second on the same cell opens it, and a realm in the legend is a door.
    #[test]
    fn a_click_moves_the_cursor_a_second_opens_and_the_legend_opens_a_realm() {
        let (dir, s, mut app) = grown("click", 240, 135, 40);
        let before = untouched(&s, &app);
        let (fit, area) = (app.views.map_view.as_ref().unwrap().fit, app.map_tab.area);
        assert_eq!((area.width as usize, area.height as usize), (fit.nc, fit.nr), "the map does not fill its pane");
        assert_eq!(area.width, 160 - 46 - 2, "the map leaves a strip beside it");
        let v = app.views.map_view.as_ref().unwrap();
        let d = (0..fit.nr).flat_map(|r| (0..fit.nc).map(move |c| (r, c))).find(|&d| v.look.pick(fit, d, None).is_some() && v.labels.iter().all(|l| l.row != d.0)).unwrap();
        let want = v.look.pick(fit, d, None);
        let first = v.legend[0];
        click(&mut app, area.x + d.1 as u16, area.y + d.0 as u16);
        assert!(app.trail.is_empty() && app.map_tab.held && app.map_tab.cur.at == d);
        click(&mut app, area.x + d.1 as u16, area.y + d.0 as u16);
        assert_eq!(app.trail.last().map(|c| c.to), want, "a second click on the cursor did not open what it names");
        press(&mut app, KeyCode::Esc);
        draw(&mut app, 160, 48);
        // a click on a seat's name puts the cursor on the seat, and a second opens that seat, not another on its cell
        let v = app.views.map_view.as_ref().unwrap();
        let l = v.labels.iter().find(|l| l.col + l.width() < fit.nc).cloned().expect("no seat is named on the map");
        let seat = v.fit.at(v.look.towns.iter().find(|t| t.town == l.town).unwrap().pos);
        click(&mut app, area.x + l.col as u16, area.y + l.row as u16);
        assert_eq!((app.trail.len(), app.map_tab.cur.at, app.map_tab.cur.prefer), (0, seat, Some(l.town)), "a click on {:?} did not go to its seat", l.text);
        click(&mut app, area.x + (l.col + l.width() - 1) as u16, area.y + l.row as u16);
        assert_eq!(app.trail.last().map(|c| c.to), Some(Ref::Town(l.town)), "a second click on {:?} did not open it", l.text);
        press(&mut app, KeyCode::Esc);
        draw(&mut app, 160, 48);
        // a window too small for the screens draws a notice, and a click where the map was does nothing
        let (cur, held) = (app.map_tab.cur, app.map_tab.held);
        draw(&mut app, 60, 15);
        app.mouse(MouseEvent { kind: MouseEventKind::Down(MouseButton::Left), column: area.x + 2, row: area.y + 2, modifiers: KeyModifiers::NONE });
        assert_eq!((app.map_tab.cur, app.map_tab.held, app.trail.len()), (cur, held, 0), "a click on a window too small for the map moved it");
        draw(&mut app, 160, 48);
        // the legend's first realm holds the most land, and a click on it opens it
        let (r, _) = app.ui.hits.iter().find(|(r, id)| id.starts_with("door:") && r.y == area.y + area.height + 1).cloned().expect("the legend has no door");
        click(&mut app, r.x, r.y);
        assert_eq!(app.trail.last().map(|c| c.to), Some(Ref::Realm(first)));
        assert_eq!(untouched(&s, &app), before, "clicking the map changed the world");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The map, its cursor at every corner and edge, taken or not, at every window size, for a grown world and for
    /// the smallest a world can be; and a frame drawn before the map is built. Nothing may index outside the screen,
    /// and the footer keeps its Quit at 80 columns.
    #[test]
    fn the_map_draws_at_any_size_with_the_cursor_anywhere() {
        for (tag, w, h, years) in [("anysize", 240, 135, 20), ("tiny", 16, 16, 5)] {
            let (dir, _s, mut app) = grown(tag, w, h, years);
            const FAR: usize = usize::MAX / 4;
            for (ww, wh) in WINDOWS {
                for held in [false, true] {
                    for at in [(0, 0), (0, FAR), (FAR, 0), (FAR, FAR), (FAR, 3), (3, FAR), (2, 2)] {
                        draw(&mut app, ww, wh);
                        app.map_tab.held = held;
                        app.map_tab.cur.put(at);
                        draw(&mut app, ww, wh);
                        for k in [KeyCode::Down, KeyCode::Right, KeyCode::PageDown, KeyCode::End] { key(&mut app, k, KeyModifiers::SHIFT); press(&mut app, k); }
                        draw(&mut app, ww, wh);
                        app.set_tab(MAP);
                    }
                }
            }
            for held in [false, true] {
                draw(&mut app, 80, 24);
                app.map_tab.held = held;
                let text = screen(&mut app, 80, 24);
                // the cursor's line, cut at the window's edge (where it is comes last, as it matters least)
                assert!(text.lines().last().is_some_and(|l| l.contains("Quit")) && text.lines().any(|l| l.matches(" · ").count() >= 3), "{text}");
            }
            // a frame with no map built yet: a notice, and keys that do nothing
            app.views.map_view = None;
            app.views.map.clear();
            let text = screen(&mut app, 80, 24);
            assert!(text.contains("Drawing the map"), "{text}");
            for k in [KeyCode::Enter, KeyCode::Down, KeyCode::Right] { press(&mut app, k); }
            assert!(app.trail.is_empty());
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
