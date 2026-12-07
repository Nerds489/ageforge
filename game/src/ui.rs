//! The game's screens, laid out as the Textual interface was: the home screen, the new-world dialog, the world with
//! its control buttons and tabs, god mode, the character editor and the confirm dialog.
//!
//! Screens read the world only between years (`try_lock`) and keep what they drew, so switching tabs while years
//! run never waits on the world and never sees it mid-step.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::execute;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::{DefaultTerminal, Frame};
use serde_json::{json, Value};
use world::state::State;
use world::tables::*;

use crate::events::CATEGORIES;
use crate::god;
use crate::kit::*;
use crate::pages::{self, Ref};
use crate::news::{self, Letter, Weight};
use crate::session::{list_worlds, lk, pace_words, Opening, Session, CANCELLED, PACES, PRESETS, SIZES};

mod agents_tab;
mod map_tab;

/// Under this the screens are not drawn at all: a notice says so (thirteen buttons need the width, the home screen and
/// the dialogs the height).
const MIN_COLS: u16 = 72;
const MIN_ROWS: u16 = 20;

/// New tabs go last, so every tab before them keeps its number: "Trade" is the twelfth, "Agents" the thirteenth and
/// "Live" (the played, followed as their years run) the fourteenth.
const TABS: [&str; 14] = ["Realms", "Chronicle", "Transactions", "Economy", "Guild", "Wars", "People", "Tracked", "Map", "Books", "Minds", "Trade", "Agents", "Live"];
const BOOKS: [&str; 17] = ["summary.md", "realms.md", "dynasties.md", "legends.md", "myths.md", "world.md", "magic.md", "seas.md", "pirates.md",
                           "trade.md", "society.md", "works.md", "dungeons.md", "bestiary.md", "calibration.md", "tracked.md", "minds.md"];

fn cat_color(c: &str) -> Color {
    match c {
        "god" => Color::Magenta, "war" => Color::Red, "politics" => Color::Yellow, "economy" => Color::Green, "people" => Color::Cyan,
        "lives" => Color::White, "culture" => Color::LightBlue, "heart" => Color::LightMagenta, "magic" => Color::Rgb(190, 120, 255),
        "monsters" => Color::LightRed, "heroes" => Color::LightYellow, "sea" => Color::Blue, "faith" => Color::LightCyan,
        "crime" => Color::Rgb(180, 180, 180), "nature" => Color::LightGreen, "trade" => Color::Rgb(205, 170, 90), _ => Color::Rgb(128, 128, 128),
    }
}

/// Buttons in a row, each as wide as its label needs, squeezed to fit the row.
fn button_row(r: Rect, labels: &[&str]) -> Vec<Rect> {
    let want: Vec<u16> = labels.iter().map(|l| (l.chars().count() as u16 + 4).max(10)).collect();
    let total: u16 = want.iter().sum::<u16>() + labels.len() as u16;
    let scale = if total > r.width { r.width as f64 / total as f64 } else { 1.0 };
    let mut x = r.x;
    want.iter().map(|&w| { let w = ((w as f64 * scale) as u16).max(4); let rr = Rect { x, y: r.y, width: w, height: 3.min(r.height) }; x += w + 1; rr }).collect()
}

/// Equal parts across a row.
fn parts(r: Rect, n: usize) -> Vec<Rect> {
    let w = (r.width.saturating_sub(n as u16 - 1)) / n as u16;
    (0..n).map(|i| Rect { x: r.x + i as u16 * (w + 1), y: r.y, width: w, height: r.height }).collect()
}

fn notify(t: &mut Vec<Toast>, text: impl Into<String>, error: bool) { t.push(Toast { text: text.into(), error, at: Instant::now() }); }

enum Modal { None, NewWorld, Confirm, God, Edit(usize), Pick(Vec<Ref>), News, Find, Seat(Option<u64>), Orders(usize) }

/// A row of the Tracked tab: a house followed, or a life.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kept { House(usize), Life(usize) }

/// A world being opened on a thread of its own: the screen shows how far its replay has come, and Esc calls it off.
struct Job { handle: std::thread::JoinHandle<Result<Arc<Session>, String>>, progress: Arc<Opening>, name: String, started: Instant }

/// A page gone through: what it is of, its name once built, and the line the cursor was left on.
struct Crumb { to: Ref, title: String, line: usize }

/// Where the chronicle's cursor is sent: to a year, or on by so many years (back when negative).
enum Go { Year(i64), Step(i64) }

struct App {
    ui: Ui,
    toasts: Vec<Toast>,
    modal: Modal,
    mui: Ui,
    worlds: Vec<(PathBuf, Value)>,
    opening: Option<Job>,
    s: Option<Arc<Session>>,
    tab: usize,
    acts: u64,
    views: Views,
    run_started: Option<Instant>,
    god_scroll: u16,
    dice: god::Dice,
    quit: bool,
    /// The window is under the smallest size the screens are laid out for: only a notice is drawn, and no key but
    /// quit is taken, so nothing can be pressed unseen.
    small: bool,
    /// The pages gone through from the open tab; the last is the one shown, and none means the tab itself.
    trail: Vec<Crumb>,
    /// The page shown, and the stamp of the world it was built from.
    page: Option<(i64, pages::Page)>,
    /// Every name that opens a page, as the world stood at that stamp, and when it was last gathered.
    names: Option<(i64, pages::Names)>,
    names_at: Option<Instant>,
    /// The doors drawn in this frame (who each may lead to), and for each reader the doors on its cursor's line.
    doors: Vec<Vec<Ref>>,
    here: std::collections::HashMap<&'static str, Vec<usize>>,
    /// The control that had the focus when the first page was opened; Esc on the last page hands it back.
    back_focus: String,
    /// The finder (`/`): everything it looks through, gathered when it opened, and what the query finds (and how many
    /// in all, when there are more than are shown).
    finder: Option<pages::Finder>,
    found: (Vec<(Ref, String)>, usize),
    /// The Map tab's cursor, and whether the map has the arrow keys.
    map_tab: map_tab::MapTab,
    /// How far the seat screen and the orders screen are scrolled.
    form_scroll: u16,
    /// What the orders screen shows of the person being played (`State::hand_view`), as it stood when last read.
    orders_view: Value,
}

#[derive(Default)]
struct Views {
    built: [i64; TABS.len()],
    status: String,
    realms: Vec<Vec<String>>,
    ledger: Vec<Vec<String>>,
    tx: Vec<(i64, f64, String)>,
    econ: Vec<Vec<String>>,
    classes: Vec<Vec<String>>,
    rich: Vec<Vec<String>>,
    parties: Vec<Vec<String>>,
    quests: Vec<Vec<String>>,
    hall: Vec<String>,
    wars: Vec<String>,
    people: Vec<(usize, String)>,
    /// The Tracked tab: its list (houses followed, then lives), the row whose story is shown, and that story.
    tracked_rows: Vec<(Kept, String)>,
    tracked_pick: Option<Kept>,
    tracked: Vec<Line<'static>>,
    sheet: (usize, String),
    map: Vec<Line<'static>>,
    map_size: (u16, u16),
    /// What the map was drawn from: its cells, their fit to the pane, the seats' names, the legend, and what the
    /// cursor reads (kept with the map, so moving the cursor never waits on the world).
    map_view: Option<crate::map::View>,
    book: (usize, String),
    minds: String,
    /// The Trade tab: the line above its tables, the price history of the good chosen, and its three tables.
    trade_head: String,
    trade_past: String,
    trade_good: Option<usize>,
    tgoods: Vec<Vec<String>>,
    tlanes: Vec<Vec<String>>,
    trealms: Vec<Vec<String>>,
    /// One line for the Guild tab: the deed each people's guild rates highest today (`world::explain`).
    guild_minds: String,
    /// The Agents tab: each seat's id, the person it plays and its row; the story of the seat picked; when it was read.
    seats: Vec<(u64, Option<usize>, Vec<String>)>,
    seat_detail: Vec<String>,
    seats_at: Option<Instant>,
    /// The Live tab: the played (person, row), the picked one's dossier, and when it was read.
    live_rows: Vec<(usize, String)>,
    live: Vec<agents_tab::LiveLine>,
    live_at: Option<Instant>,
    last: Option<Instant>,
    /// The chronicle tab: the filter last drawn, how many events it has weighed, the events it picked (their
    /// places in the session's list) and their lines. A frame weighs only the events that came since the last one.
    chron_key: Option<(String, bool, String)>,
    chron_seen: usize,
    chron_picked: Vec<usize>,
    /// Where the chronicle's cursor is to go when the tab is next drawn.
    chron_go: Option<Go>,
}

impl Views {
    /// Bring the chronicle tab's pick up to date: every event that passes the filter, oldest first, by its place in
    /// the session's list. Events are only ever added, so with the same filter only the new ones are weighed; a
    /// changed filter (or a shorter list) is searched whole. The tab draws only the lines on screen, so the pick
    /// holds the whole chronicle, not its newest 1,500 entries.
    fn chronicle(&mut self, ev: &[crate::session::Event], cat: &str, major: bool, q: &str) {
        let pass = |e: &crate::session::Event| (cat == "all" || e.cat == cat) && (!major || e.major) && (q.is_empty() || e.text.to_lowercase().contains(q));
        let same = self.chron_key.as_ref().is_some_and(|k| k.0 == cat && k.1 == major && k.2 == q) && ev.len() >= self.chron_seen;
        if same {
            for (i, e) in ev.iter().enumerate().skip(self.chron_seen) { if pass(e) { self.chron_picked.push(i); } }
        } else {
            self.chron_picked = ev.iter().enumerate().filter(|(_, e)| pass(e)).map(|(i, _)| i).collect();
            self.chron_key = Some((cat.to_string(), major, q.to_string()));
        }
        self.chron_seen = ev.len();
    }
}

/// The search box of the chronicle: `year:412` sends the cursor to that year and filters nothing.
fn chron_query(raw: &str) -> (String, Option<i64>) {
    let raw = raw.to_lowercase();
    match raw.strip_prefix("year:") { Some(y) => (String::new(), y.trim().parse().ok()), None => (raw, None) }
}

pub fn run() -> std::io::Result<()> {
    let mut term = ratatui::init();
    // The terminal's own hook puts the screen back when the game panics. The mouse has to be handed back too, or
    // every click in the shell afterwards prints escape codes.
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| { let _ = execute!(std::io::stdout(), DisableMouseCapture); prev(info); }));
    if let Err(e) = execute!(std::io::stdout(), EnableMouseCapture) { ratatui::restore(); return Err(e); }
    let res = main_loop(&mut term);
    let _ = execute!(std::io::stdout(), DisableMouseCapture);
    ratatui::restore();
    res
}

fn main_loop(term: &mut DefaultTerminal) -> std::io::Result<()> {
    let mut app = App::new();
    while !app.quit {
        app.poll_opening();
        term.draw(|f| app.draw(f))?;
        if !event::poll(Duration::from_millis(100))? { continue; }
        match event::read()? {
            Event::Key(k) if k.kind == KeyEventKind::Press => app.key(k),
            Event::Mouse(m) => app.mouse(m),
            _ => {}
        }
    }
    Ok(())
}

impl App {
    fn new() -> App {
        let mut app = App { ui: Ui::default(), toasts: vec![], modal: Modal::None, mui: Ui::default(), worlds: list_worlds(), opening: None, s: None, tab: 0,
                            acts: 0, views: Views { built: [-1; TABS.len()], ..Default::default() }, run_started: None, god_scroll: 0, dice: god::Dice::new(), quit: false,
                            small: false, trail: vec![], page: None, names: None, names_at: None, doors: vec![], here: Default::default(), back_focus: String::new(),
                            finder: None, found: (vec![], 0), map_tab: Default::default(), form_scroll: 0, orders_view: Value::Null };
        app.ui.cursor.insert("worlds".into(), 0);
        app
    }

    /// The world being opened, once its replay is done (or was called off, or failed).
    fn poll_opening(&mut self) {
        if !self.opening.as_ref().is_some_and(|j| j.handle.is_finished()) { return; }
        match self.opening.take().unwrap().handle.join() {
            Ok(Ok(s)) => self.enter_world(s),
            Ok(Err(e)) if e == CANCELLED => notify(&mut self.toasts, "Opening cancelled. Nothing was changed.", false),
            Ok(Err(e)) => notify(&mut self.toasts, format!("Cannot open it: {e}"), true),
            Err(_) => notify(&mut self.toasts, "Opening the world failed.", true),
        }
    }

    fn enter_world(&mut self, s: Arc<Session>) {
        let last_time = lk(&s.desk).digest.as_ref().is_some_and(|d| d.again);
        self.s = Some(s);
        self.tab = 0;
        self.views = Views { built: [-1; TABS.len()], ..Default::default() };
        self.ui = Ui::default();
        (self.trail, self.page, self.names) = (vec![], None, None);
        self.map_tab = Default::default();
        // every table has a row cursor, so Enter opens the page of what the row names; the logs and the books are
        // readers, which make their own cursor when first drawn
        for id in ["realms", "people-list", "tracked-list", "books", "ledger", "econ", "classes", "rich", "parties", "quests", "tgoods", "tlanes", "trealms", "seats", "live-list"] { self.ui.cursor.insert(id.into(), 0); }
        // someone is at the keyboard: a seat of theirs that is due stops the run for its orders
        if let Some(s) = &self.s { s.table.keyboard.store(true, Ordering::SeqCst); }
        self.ui.selects.insert("trade-good".into(), Select::new("all goods", std::iter::once(("all goods".to_string(), json!(-1), String::new()))
            .chain(world::goods::GOODS.iter().enumerate().map(|(g, d)| (d.name.to_string(), json!(g), d.class.name().to_string()))).collect()).first());
        self.ui.selects.insert("chron-cat".into(), Select::new("all kinds", std::iter::once(("all kinds".to_string(), json!("all"), String::new())).chain(CATEGORIES.iter().map(|c| (c.to_string(), json!(c), String::new()))).collect()).first());
        self.ui.selects.insert("chron-level".into(), Select::new("major only", vec![("major only".into(), json!("major"), String::new()), ("everything".into(), json!("all"), String::new())]).first());
        self.ui.focus = "realms".into(); // not a time button: a stray Enter must not cost a century
        // a reopened world starts on what happened last time
        if last_time { self.open_news(false); }
    }

    /// The news desk: the digest of the last run, the letters, and what stops a watched run (opened on that
    /// checklist when `stops`).
    fn open_news(&mut self, stops: bool) {
        let Some(s) = self.s.clone() else { return };
        let on: Vec<Value> = lk(&s.desk).watch.on.iter().map(|k| json!(k)).collect();
        self.mui = Ui::default();
        self.mui.selects.insert("stops".into(), Select::checklist("nothing: a watched run goes on until you stop it", news::STOPS.iter().map(|x| (x.1.to_string(), json!(x.0), String::new())).collect(), &on));
        self.mui.focus = if stops { "stops" } else { "letters" }.into();
        if stops { self.mui.open = Some("stops".into()); }
        self.modal = Modal::News;
    }

    fn leave_world(&mut self) {
        if let Some(s) = &self.s { s.save(); }
        self.s = None;
        (self.trail, self.page, self.names) = (vec![], None, None);
        self.ui = Ui::default();
        self.ui.cursor.insert("worlds".into(), 0);
        self.worlds = list_worlds();
    }

    fn running(&self) -> bool { self.s.as_ref().is_some_and(|s| s.running.load(Ordering::SeqCst)) }

    // ---------------------------------------------------------------- input
    fn key(&mut self, k: KeyEvent) {
        if k.code == KeyCode::Char('q') && k.modifiers.contains(KeyModifiers::CONTROL) {
            if self.running() { notify(&mut self.toasts, "Wait for the years to finish, or press Stop.", false); } else {
                if let Some(j) = &self.opening { j.progress.cancel.store(true, Ordering::SeqCst); }
                if self.s.is_some() { self.leave_world(); }
                self.quit = true;
            }
            return;
        }
        if self.small { return; }
        if !matches!(self.modal, Modal::None) {
            if k.code == KeyCode::Esc && self.mui.open.is_none() { self.modal = Modal::None; return; }
            if let Modal::God = self.modal {
                if self.mui.open.is_none() && matches!(k.code, KeyCode::PageUp | KeyCode::PageDown) {
                    self.god_scroll = if k.code == KeyCode::PageUp { self.god_scroll.saturating_sub(10) } else { self.god_scroll + 10 };
                    return;
                }
            }
            if let Modal::Seat(_) | Modal::Orders(_) = self.modal {
                if self.mui.open.is_none() && matches!(k.code, KeyCode::PageUp | KeyCode::PageDown) {
                    self.form_scroll = if k.code == KeyCode::PageUp { self.form_scroll.saturating_sub(10) } else { self.form_scroll + 10 };
                    return;
                }
            }
            if let Modal::Find = self.modal {
                // the arrows walk the results and Enter opens one while the box keeps the keys typed
                let step = match k.code { KeyCode::Up => -1, KeyCode::Down => 1, KeyCode::PageUp => -10, KeyCode::PageDown => 10, _ => 0 };
                if step != 0 {
                    let last = self.found.0.len().saturating_sub(1) as i64;
                    self.mui.cursor.insert("found".into(), (self.mui.cursor_of("found") as i64 + step).clamp(0, last) as usize);
                    return;
                }
                if k.code == KeyCode::Enter { self.find_open(); return; }
                if matches!(k.code, KeyCode::Char(_) | KeyCode::Backspace) { self.mui.focus = "in:find".into(); }
            }
            let act = self.mui.key(k);
            self.modal_act(act);
            return;
        }
        if self.s.is_none() {
            // while a world is being opened only Esc is taken: it calls the opening off
            if let Some(j) = &self.opening { if k.code == KeyCode::Esc { j.progress.cancel.store(true, Ordering::SeqCst); } return; }
            let act = self.ui.key(k);
            self.home_act(act);
            return;
        }
        // the world: bindings first, unless typing into a box or choosing from a list
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        // On a page Esc (or Backspace) goes back the way you came, one page at a time, then to the tab as it was.
        if !self.trail.is_empty() && self.ui.open.is_none() && matches!(k.code, KeyCode::Esc | KeyCode::Backspace) { self.back(); return; }
        if k.code == KeyCode::Esc && self.ui.open.is_none() && self.running() { self.press("stop"); return; }
        if k.code == KeyCode::Char('g') && ctrl { self.press("god"); return; }
        // the news desk and what stops time: Ctrl+l and Ctrl+n anywhere, plain l and n where letters are not typed
        if ctrl && self.ui.open.is_none() && matches!(k.code, KeyCode::Char('l' | 'n')) { self.open_news(k.code == KeyCode::Char('n')); return; }
        // the finder: Ctrl+f anywhere, even while typing in a box; / where letters are not typed
        if ctrl && self.ui.open.is_none() && k.code == KeyCode::Char('f') { self.open_find(); return; }
        // On the two tabs with a search box, a letter typed anywhere goes into the box. A name begun while the list had
        // the focus used to fire whatever its letters and digits were bound to (g opened god mode, 5 ran a century).
        if self.ui.open.is_none() && !ctrl && !self.ui.focus.starts_with("in:") && self.trail.is_empty() {
            if let (Some(sid), KeyCode::Char(c)) = (match self.tab { 1 => Some("in:chron"), 6 => Some("in:people"), _ => None }, k.code) {
                if c.is_alphabetic() || c == ':' || c == '#' { self.ui.focus = sid.to_string(); }
            }
        }
        let typing = self.ui.focus.starts_with("in:") || self.ui.open.is_some();
        if !typing && self.map_key(k) { return; }
        if !typing {
            match k.code {
                KeyCode::Char(c @ '1'..='9') => { self.press(&format!("fwd{}", PRESETS[(c as u8 - b'1') as usize])); return; }
                KeyCode::Char('g') => { self.press("god"); return; }
                // the pace of time: - slows it, = or + quickens it, while years run or before
                KeyCode::Char(c @ ('-' | '=' | '+')) => { self.set_pace(if c == '-' { 1 } else { -1 }); return; }
                KeyCode::Char('l') => { self.open_news(false); return; }
                KeyCode::Char('n') => { self.open_news(true); return; }
                KeyCode::Char('/') => { self.open_find(); return; }
                // follow: the house or the person whose page is open, or the row picked on the Tracked tab
                KeyCode::Char('f') if !self.trail.is_empty() || self.tab == 7 => { self.follow_here(); return; }
                // the Agents tab: seat someone, give orders, edit, pause, remove
                KeyCode::Char(c @ ('a' | 'o' | 'e' | 'p' | 'x')) if self.tab == agents_tab::AGENTS && self.trail.is_empty() => { self.agents_key(c); return; }
                // Space watches (or stops the run), unless a button has the focus: there it presses the button
                KeyCode::Char(' ') if !(self.ui.focus.starts_with("fwd") || matches!(self.ui.focus.as_str(), "stop" | "god" | "end" | "close" | "track" | "untrack" | "edit")) => { self.press("watch"); return; }
                KeyCode::Left => { self.set_tab((self.tab + TABS.len() - 1) % TABS.len()); return; }
                KeyCode::Right => { self.set_tab((self.tab + 1) % TABS.len()); return; }
                // the chronicle: a decade back or on, a century with the shifted key
                KeyCode::Char(c @ ('[' | ']' | '{' | '}')) if self.tab == 1 && self.trail.is_empty() => {
                    self.views.chron_go = Some(Go::Step(match c { '[' => -10, ']' => 10, '{' => -100, _ => 100 }));
                    self.ui.focus = "chron".into();
                    return;
                }
                _ => {}
            }
        }
        let act = self.ui.key(k);
        self.world_act(act);
    }

    fn mouse(&mut self, m: crossterm::event::MouseEvent) {
        if self.s.is_none() && self.opening.is_some() { return; }
        // a window too small for the screens draws only a notice: nothing on it can be clicked
        if self.small { return; }
        if !matches!(self.modal, Modal::None) {
            if let Modal::God = self.modal {
                if matches!(m.kind, event::MouseEventKind::ScrollUp | event::MouseEventKind::ScrollDown) && self.mui.open.is_none() {
                    self.god_scroll = if matches!(m.kind, event::MouseEventKind::ScrollUp) { self.god_scroll.saturating_sub(3) } else { self.god_scroll + 3 };
                    return;
                }
            }
            if let Modal::Seat(_) | Modal::Orders(_) = self.modal {
                if matches!(m.kind, event::MouseEventKind::ScrollUp | event::MouseEventKind::ScrollDown) && self.mui.open.is_none() {
                    self.form_scroll = if matches!(m.kind, event::MouseEventKind::ScrollUp) { self.form_scroll.saturating_sub(3) } else { self.form_scroll + 3 };
                    return;
                }
            }
            let act = self.mui.mouse(m);
            self.modal_act(act);
            return;
        }
        if self.s.is_some() && self.map_click(&m) { return; }
        let act = self.ui.mouse(m);
        if self.s.is_none() { self.home_act(act) } else { self.world_act(act) }
    }

    fn set_tab(&mut self, t: usize) {
        self.tab = t;
        (self.trail, self.page) = (vec![], None);
        self.map_tab.held = false;
        // Every tab hands the focus to its own first pane, never to a time button: Enter after an arrow key used to
        // run a hundred years on five of the eleven tabs.
        self.ui.focus = match t { 0 => "realms", 1 => "chron", 2 => "ledger", 3 => "econ", 4 => "parties", 5 => "wars", 6 => "people-list", 7 => "tracked-list", 8 => "map", 9 => "books", 11 => "tgoods", 12 => "seats", 13 => "live-list", _ => "minds" }.to_string();
    }

    fn home_act(&mut self, act: Act) {
        if let Act::Pressed(id) = act {
            match id.as_str() {
                "new" => {
                    if self.opening.is_some() { notify(&mut self.toasts, "A world is being opened. Wait for it, then start another.", false); return; }
                    self.mui = Ui::default();
                    self.mui.set_input("in:name", "");
                    self.mui.set_input("in:seed", "1");
                    self.mui.selects.insert("size".into(), Select::new("size", SIZES.iter().enumerate().map(|(i, s)| (s.0.to_string(), json!(i), String::new())).collect()).with(json!(1)));
                    self.mui.focus = "in:name".into();
                    self.modal = Modal::NewWorld;
                }
                "load" | "worlds" => {
                    if self.opening.is_some() { return; }
                    let i = self.ui.cursor_of("worlds");
                    let Some((dir, meta)) = self.worlds.get(i).cloned() else { notify(&mut self.toasts, "Pick a world first.", false); return };
                    let progress = Arc::new(Opening::default());
                    progress.of.store(meta["year"].as_i64().unwrap_or(0), Ordering::SeqCst);
                    let p = Arc::clone(&progress);
                    self.opening = Some(Job { handle: std::thread::spawn(move || Session::load_with(&dir, &p)), progress, name: meta["name"].as_str().unwrap_or("the world").to_string(), started: Instant::now() });
                }
                "quit" => self.quit = true,
                _ => {}
            }
        }
    }

    fn press(&mut self, id: &str) { self.world_act(Act::Pressed(id.to_string())); }

    // ---------------------------------------------------------------- pages
    /// Go through a door: its page is shown over the open tab, and Esc comes back.
    fn open(&mut self, to: Ref) {
        if self.trail.last().is_some_and(|c| c.to == to) { return; }
        match self.trail.last_mut() { Some(c) => c.line = self.ui.cursor_of("page"), None => self.back_focus = self.ui.focus.clone() }
        if self.trail.len() >= 40 { self.trail.remove(0); }
        self.trail.push(Crumb { to, title: String::new(), line: 0 });
        self.show_page(0);
    }

    fn show_page(&mut self, line: usize) {
        self.ui.cursor.insert("page".into(), line);
        self.ui.tops.remove("page");
        self.ui.focus = "page".into();
        self.page = None;
        self.views.last = None; // built on the next frame, not after the wait between looks at a running world
    }

    /// Back the way you came: the page before this one at the line you left it on, or the tab as it was.
    fn back(&mut self) {
        self.trail.pop();
        match self.trail.last().map(|c| c.line) {
            Some(line) => self.show_page(line),
            None => { self.page = None; self.ui.focus = std::mem::take(&mut self.back_focus); }
        }
    }

    /// Open what a line names: the one thing, or a list to choose from when it names several.
    fn open_from(&mut self, mut cands: Vec<Ref>) {
        match cands.len() {
            0 => notify(&mut self.toasts, "Nothing on this line has a page of its own.", false),
            1 => self.open(cands[0]),
            _ => {
                cands.truncate(40);
                self.mui = Ui::default();
                self.mui.cursor.insert("pick".into(), 0);
                self.mui.focus = "pick".into();
                self.modal = Modal::Pick(cands);
            }
        }
    }

    /// Everything the doors on a reader's cursor line may lead to.
    fn doors_here(&self, id: &str) -> Vec<Ref> {
        let mut out = vec![];
        for &k in self.here.get(id).map(|v| v.as_slice()).unwrap_or(&[]) {
            for r in self.doors.get(k).map(|v| v.as_slice()).unwrap_or(&[]) { if !out.contains(r) { out.push(*r); } }
        }
        out
    }

    /// Everyone and everything a table row names, in any of its cells.
    fn named_in_row(&self, rows: &[Vec<String>], id: &str) -> Vec<Ref> {
        let (Some(row), Some((_, names))) = (rows.get(self.ui.cursor_of(id)), &self.names) else { return vec![] };
        let mut out = vec![];
        for cell in row { for (_, _, cands) in names.find(cell) { for r in cands { if !out.contains(&r) { out.push(r); } } } }
        out
    }

    /// The good chosen on the Trade tab, if one is.
    fn trade_good(&self) -> Option<usize> {
        self.ui.sel("trade-good").and_then(|v| v.as_i64()).filter(|&g| g >= 0 && (g as usize) < world::goods::G).map(|g| g as usize)
    }

    /// The realm a table row is about, from the name in its first cell.
    fn realm_of_row(&self, rows: &[Vec<String>], id: &str) -> Vec<Ref> {
        let (Some(row), Some((_, names))) = (rows.get(self.ui.cursor_of(id)), &self.names) else { return vec![] };
        names.realms_named(row.first().map(|s| s.as_str()).unwrap_or(""))
    }

    /// Step the pace of time: +1 is slower, -1 quicker, within `PACES`.
    fn set_pace(&mut self, step: i64) {
        let Some(s) = self.s.clone() else { return };
        let now = s.pace.load(Ordering::SeqCst) as i64;
        let next = (now + step).clamp(0, PACES.len() as i64 - 1) as usize;
        s.pace.store(next, Ordering::SeqCst);
        let edge = if next as i64 == now { if step > 0 { " (the slowest)" } else { " (the fastest)" } } else { "" };
        notify(&mut self.toasts, format!("Time runs at {}{edge}.", pace_words(next)), false);
    }

    fn world_act(&mut self, act: Act) {
        let s = self.s.clone().unwrap();
        match act {
            Act::Pressed(id) => {
                if let Some(t) = id.strip_prefix("tab:") { self.set_tab(t.parse().unwrap_or(0)); return; }
                if let Some(n) = id.strip_prefix("fwd") {
                    let n: i64 = n.parse().unwrap_or(100);
                    if self.running() { notify(&mut self.toasts, "Already running.", false); return; }
                    if s.ended() { notify(&mut self.toasts, "This world has ended.", false); return; }
                    s.advance(n, false);
                    self.run_started = Some(Instant::now());
                    notify(&mut self.toasts, format!("Moving the world forward {n} year{}...", if n == 1 { "" } else { "s" }), false);
                    return;
                }
                let sel_char = self.views.people.get(self.ui.cursor_of("people-list")).map(|x| x.0);
                match id.as_str() {
                    "watch" => {
                        if self.running() { s.stop.store(true, Ordering::SeqCst); notify(&mut self.toasts, "Stopping at the end of this year...", false); }
                        else if s.ended() { notify(&mut self.toasts, "This world has ended.", false); }
                        else {
                            s.advance(i64::MAX / 4, true);
                            self.run_started = Some(Instant::now());
                            notify(&mut self.toasts, "Watching: time runs until something worth stopping for happens. Space or Esc stops it.", false);
                        }
                    }
                    "stop" => { s.stop.store(true, Ordering::SeqCst); notify(&mut self.toasts, "Stopping at the end of this year...", false); }
                    "god" => { if self.running() { notify(&mut self.toasts, "Wait for the years to finish first.", false); } else { self.open_god(); } }
                    "end" => { if !self.running() { self.mui = Ui::default(); self.mui.focus = "no".into(); self.modal = Modal::Confirm; } }
                    "close" => { if self.running() { notify(&mut self.toasts, "Wait for the years to finish, or press Stop.", false); } else { self.leave_world(); } }
                    "track" | "untrack" => {
                        if self.running() { return; }
                        let Some(c) = sel_char else { notify(&mut self.toasts, "Pick someone in the list first.", false); return };
                        self.god_act("track", serde_json::Map::from_iter([("c".into(), json!(c)), ("on".into(), json!(id == "track"))]));
                    }
                    "edit" => {
                        if self.running() { notify(&mut self.toasts, "Wait for the years to finish first.", false); return; }
                        let Some(c) = sel_char else { notify(&mut self.toasts, "Pick someone in the list first.", false); return };
                        self.open_edit(c);
                    }
                    // doors: Enter (or a second click) on a row or a line opens the page of what it names
                    "realms" => { if let Some(k) = self.views.realms.get(self.ui.cursor_of("realms")).and_then(|r| r[0].parse().ok()) { self.open(Ref::Realm(k)); } }
                    "people-list" => { if let Some(c) = sel_char { self.open(Ref::Person(c)); } }
                    "tracked-list" => { if let Some(to) = self.tracked_ref() { self.open(to); } }
                    "rich" => { if let Some(c) = self.views.rich.get(self.ui.cursor_of("rich")).and_then(|r| r.last()).and_then(|c| c.parse().ok()) { self.open(Ref::Person(c)); } }
                    "ledger" => { let c = self.realm_of_row(&self.views.ledger, "ledger"); self.open_from(c); }
                    "econ" => { let c = self.realm_of_row(&self.views.econ, "econ"); self.open_from(c); }
                    "classes" => { let c = self.realm_of_row(&self.views.classes, "classes"); self.open_from(c); }
                    "parties" => { let c = self.named_in_row(&self.views.parties, "parties"); self.open_from(c); }
                    "quests" => { let c = self.named_in_row(&self.views.quests, "quests"); self.open_from(c); }
                    "tgoods" => { let c = self.named_in_row(&self.views.tgoods, "tgoods"); self.open_from(c); }
                    "tlanes" => { let c = self.named_in_row(&self.views.tlanes, "tlanes"); self.open_from(c); }
                    "trealms" => { let c = self.realm_of_row(&self.views.trealms, "trealms"); self.open_from(c); }
                    "page" | "chron" | "wars" | "tracked" | "desk" | "tx" | "hall" | "sheet" | "book" | "minds" => { let c = self.doors_here(&id); self.open_from(c); }
                    x if x == "seats" || x.starts_with("seat-") => self.agents_pressed(x),
                    "live-list" | "live" => { if let Some(&(c, _)) = self.views.live_rows.get(self.ui.cursor_of("live-list")) { self.open(Ref::Person(c)); } }
                    _ => {
                        if let Some(c) = id.strip_prefix("door:").and_then(|k| k.parse::<usize>().ok()).and_then(|k| self.doors.get(k).cloned()) { self.open_from(c); }
                    }
                }
            }
            Act::Changed(id) => {
                if id == "in:people" { self.ui.cursor.insert("people-list".into(), 0); self.views.built[6] = -1; }
                if id == "people-list" || id == "books" || id == "tracked-list" || id == "seats" || id == "live-list" { self.views.built[self.tab] = -1; }
                // another good: its towns and its lanes, from the top; the map marks it too
                if id == "trade-good" { self.views.built[11] = -1; self.views.built[8] = -1; for t in ["tgoods", "tlanes"] { self.ui.cursor.insert(t.into(), 0); self.ui.tops.remove(t); } }
                // a changed filter starts again at the newest entry; a year typed into the box sends the cursor there
                if id == "chron-cat" || id == "chron-level" || id == "in:chron" { self.ui.cursor.remove("chron"); self.ui.tops.remove("chron"); }
                if id == "in:chron" { if let (_, Some(y)) = chron_query(&self.ui.input("in:chron")) { self.views.chron_go = Some(Go::Year(y)); } }
            }
            Act::Scrolled => { if matches!(self.ui.focus.as_str(), "people-list" | "books" | "tracked-list" | "seats" | "live-list") { self.views.built[self.tab] = -1; } }
            Act::None => {}
        }
    }

    /// What the row picked on the Tracked tab opens.
    fn tracked_ref(&self) -> Option<Ref> {
        self.views.tracked_rows.get(self.ui.cursor_of("tracked-list")).map(|r| match r.0 { Kept::House(h) => Ref::House(h), Kept::Life(c) => Ref::Person(c) })
    }

    /// `f`: follow the house or the person whose page is open (or the row picked on the Tracked tab), or stop
    /// following them. Either way it is written into the world's record.
    fn follow_here(&mut self) {
        let Some(s) = self.s.clone() else { return };
        let to = match self.trail.last() { Some(c) => Some(c.to), None => self.tracked_ref() };
        let Some(to) = to else { notify(&mut self.toasts, "Nothing to follow here: open a house's or a person's page, then press f.", false); return };
        if self.running() { notify(&mut self.toasts, "Wait for the years to finish, or press Stop.", false); return; }
        match to {
            Ref::House(h) => {
                let on = !s.follows().iter().any(|f| f.house == h);
                match s.follow_house(h, on) {
                    Ok(t) => { notify(&mut self.toasts, t, false); self.acts += 1; self.views.built = [-1; TABS.len()]; }
                    Err(e) => notify(&mut self.toasts, e, true),
                }
            }
            Ref::Person(c) => {
                let Some((tracked, alive)) = s.world.try_lock().ok().and_then(|st| st.chars.get(c).map(|ch| (ch.tracked, ch.alive))) else { return };
                if !tracked && !alive { notify(&mut self.toasts, "They are dead: there is no life left to follow. Their page tells what is known of it.", false); return; }
                self.god_act("track", serde_json::Map::from_iter([("c".into(), json!(c)), ("on".into(), json!(!tracked))]));
            }
            _ => notify(&mut self.toasts, "Only a house or a person can be followed.", false),
        }
    }

    /// The finder: everything with a page, by name. What it looks through is gathered now, between two years.
    fn open_find(&mut self) {
        let Some(s) = self.s.clone() else { return };
        s.want_view.store(true, Ordering::SeqCst);
        let finder = pages::Finder::build(&lk(&s.world));
        s.want_view.store(false, Ordering::SeqCst);
        self.finder = Some(finder);
        self.found = (vec![], 0);
        self.mui = Ui::default();
        self.mui.set_input("in:find", "");
        self.mui.cursor.insert("found".into(), 0);
        self.mui.focus = "in:find".into();
        self.modal = Modal::Find;
    }

    /// The finder's pick opens its page, through the same door as a name on any page.
    fn find_open(&mut self) {
        let Some(&(to, _)) = self.found.0.get(self.mui.cursor_of("found")) else { return };
        self.modal = Modal::None;
        self.finder = None;
        self.open(to);
    }

    fn god_act(&mut self, act: &str, args: serde_json::Map<String, Value>) -> bool {
        let s = self.s.clone().unwrap();
        match s.god(act, args) {
            // an act that answers with a bare number (a new person's id) has said nothing a player can read
            Ok(t) => { if !t.chars().all(|c| c.is_ascii_digit()) { notify(&mut self.toasts, t, false); } self.acts += 1; self.views.built = [-1; TABS.len()]; true }
            Err(e) => { notify(&mut self.toasts, e, true); false }
        }
    }

    // ---------------------------------------------------------------- god mode and the editor
    fn open_god(&mut self) {
        let s = self.s.clone().unwrap();
        let Ok(st) = s.world.try_lock() else { return };
        let realms = god::realm_opts(&st);
        let mut u = Ui::default();
        u.selects.insert("ra".into(), Select::new("Realm A", realms.clone()));
        u.selects.insert("rb".into(), Select::new("Realm B", realms.clone()));
        u.selects.insert("land".into(), Select::new("Continent", god::land_opts(&st)));
        u.selects.insert("cul".into(), Select::new("People", god::people_opts()));
        u.selects.insert("gov".into(), Select::new("Government", ["tribal", "clan", "feudal", "republic", "theocracy", "administrative"].iter().map(|g| (g.to_string(), json!(g), String::new())).collect()));
        u.selects.insert("mon".into(), Select::new("Monster", ["troll", "wraith", "demon", "dragon"].iter().map(|g| (g.to_string(), json!(g), String::new())).collect()));
        u.selects.insert("town".into(), Select::new("Town (type to search)", god::town_opts(&st)));
        u.selects.insert("good".into(), Select::new("Good", god::good_opts()));
        u.selects.insert("sea".into(), Select::new("Sea", god::sea_opts(&st)));
        u.set_input("in:amt", "");
        person_form(&mut u, realms);
        u.focus = "ra".into();
        self.mui = u;
        self.god_scroll = 0;
        self.modal = Modal::God;
    }
}

/// The controls for making a person: god mode's, and the seat screen's for a newcomer designed by hand.
fn person_form(u: &mut Ui, realms: Vec<god::Opt>) {
        u.set_input("in:cname", "");
        u.selects.insert("cpeople".into(), Select::new("People", god::people_opts()));
        u.selects.insert("csex".into(), Select::new("Sex", vec![("woman".into(), json!(true), String::new()), ("man".into(), json!(false), String::new())]));
        u.set_input("in:cage", "20");
        u.selects.insert("crealm".into(), Select::new("Realm", realms));
        u.selects.insert("cclass".into(), Select::new("Class", god::class_opts(true)));
        u.set_input("in:clevel", "1");
        u.set_input("in:cprow", "");
        u.set_input("in:ctal", "");
        u.set_input("in:cgold", "0");
        u.set_input("in:cattrs", "");
        u.selects.insert("cpers".into(), Select::checklist("personality (up to four)", god::personality_opts(), &[]));
        u.selects.insert("cgen".into(), Select::checklist("genetic / bloodlines", god::gene_opts(false), &[]));
        u.selects.insert("clat".into(), Select::checklist("hidden (latent) bloodlines", god::gene_opts(true), &[]));
        u.selects.insert("chero".into(), Select::new("hero?", vec![("hero".into(), json!(true), String::new()), ("not a hero".into(), json!(false), String::new())]).first());
        u.selects.insert("corigin".into(), Select::new("Origin", god::origin_opts()));
        u.selects.insert("cambition".into(), Select::new("Ambition", god::ambition_opts()));
        u.selects.insert("cpreset".into(), Select::new("Start from a preset...", god::ARCHETYPES.iter().map(|a| (a.0.to_string(), json!(a.0), format!("{} level {}", a.1, a.2))).collect()));
        u.set_input("in:cstory", "");
}

impl App {
    fn open_edit(&mut self, c: usize) {
        let s = self.s.clone().unwrap();
        let Ok(st) = s.world.try_lock() else { return };
        let ch = &st.chars[c];
        let mut u = Ui::default();
        let mut stats: Vec<god::Opt> = ATTRS.iter().enumerate().map(|(i, a)| (format!("{a} (now {:.0})", ch.attrs[i]), json!(a), String::new())).collect();
        for (k, v) in [("prowess", ch.prowess), ("talent", ch.talent), ("level", ch.level as f64), ("renown", ch.renown), ("gold", ch.gold), ("stress", ch.stress), ("happy", ch.happy), ("health", ch.health)] {
            stats.push((format!("{k} (now {v:.0})"), json!(k), String::new()));
        }
        for (i, sk) in SKILLS.iter().enumerate() { stats.push((format!("skill: {sk} (now {:.0})", ch.skills[i]), json!(sk), String::new())); }
        u.selects.insert("stat".into(), Select::new("Stat", stats));
        u.set_input("in:sval", "");
        let mut traits = god::personality_opts();
        traits.extend(god::gene_opts(false));
        let have: Vec<String> = ch.personality.iter().map(|&p| PERSONALITY[p].to_string()).chain(ch.genetic.iter().map(|&g| GENETIC[g].to_string())).collect();
        for t in traits.iter_mut() { if have.iter().any(|h| h.as_str() == t.1) { t.0 = format!("✓ {}", t.0); } }
        u.selects.insert("trait".into(), Select::new("Trait (✓ = has it)", traits));
        u.selects.insert("cls".into(), Select::new("Class", god::class_opts(true)));
        u.set_input("in:relic", "");
        u.selects.insert("rar".into(), Select::new("rarity", RARITY.iter().enumerate().map(|(i, r)| (r.to_string(), json!(i), String::new())).collect()).with(json!(5)));
        u.selects.insert("other".into(), Select::new("another person (type to search)", god::char_opts(&st)));
        u.focus = "stat".into();
        self.mui = u;
        self.modal = Modal::Edit(c);
    }

    fn modal_act(&mut self, act: Act) {
        match self.modal {
            Modal::NewWorld => {
                if let Act::Pressed(id) = act {
                    if id == "cancel" { self.modal = Modal::None; return; }
                    if id == "ok" || id.starts_with("in:") {
                        let name = { let n = self.mui.input("in:name"); if n.trim().is_empty() { "Untitled World".to_string() } else { n.trim().to_string() } };
                        let seed: u64 = self.mui.input("in:seed").trim().parse().unwrap_or(1);
                        let (_, w, h) = SIZES[self.mui.sel("size").and_then(|v| v.as_u64()).unwrap_or(1) as usize];
                        notify(&mut self.toasts, "The world wakes...", false);
                        match Session::new(&name, seed, w, h) {
                            Ok(s) => { self.modal = Modal::None; self.enter_world(s); }
                            Err(e) => notify(&mut self.toasts, e.to_string(), true),
                        }
                    }
                }
            }
            Modal::Confirm => {
                if let Act::Pressed(id) = act {
                    if id == "yes" { let s = self.s.clone().unwrap(); s.end(); self.acts += 1; self.views.built = [-1; TABS.len()]; notify(&mut self.toasts, "The world has ended. Its books are written.", false); }
                    self.modal = Modal::None;
                }
            }
            Modal::God => self.god_pressed(act),
            Modal::Edit(c) => self.edit_pressed(c, act),
            Modal::Seat(id) => self.seat_pressed(id, act),
            Modal::Orders(c) => self.orders_pressed(c, act),
            Modal::News => match act {
                // Enter on a letter (or a click on a name in one) leaves the desk for the page of what it names
                Act::Pressed(id) if id == "letters" || id.starts_with("door:") => {
                    let c = if id == "letters" { self.doors_here("letters") } else { id[5..].parse::<usize>().ok().and_then(|k| self.doors.get(k).cloned()).unwrap_or_default() };
                    if !c.is_empty() { self.modal = Modal::None; }
                    self.open_from(c);
                }
                Act::Changed(id) if id == "stops" => {
                    let keys: Vec<String> = self.mui.checked("stops").iter().filter_map(|v| v.as_str().map(String::from)).collect();
                    if let Some(s) = &self.s { s.set_watch(news::Watch::from_keys(&keys)); }
                }
                _ => {}
            },
            Modal::Find => match act {
                Act::Changed(id) if id == "in:find" => {
                    self.found = self.finder.as_ref().map(|x| x.find(&self.mui.input("in:find"), FOUND)).unwrap_or_default();
                    self.mui.cursor.insert("found".into(), 0);
                }
                Act::Pressed(id) if id == "found" || id == "in:find" => self.find_open(),
                _ => {}
            },
            Modal::Pick(_) => {
                if matches!(&act, Act::Pressed(id) if id == "pick") {
                    let Modal::Pick(cands) = std::mem::replace(&mut self.modal, Modal::None) else { return };
                    if let Some(&to) = cands.get(self.mui.cursor_of("pick")) { self.open(to); }
                }
            }
            Modal::None => {}
        }
    }

    fn god_pressed(&mut self, act: Act) {
        let id = match act {
            Act::Pressed(id) => id,
            Act::Changed(id) => {
                if id == "cpreset" { self.apply_preset(); }
                if id == "cpers" { tidy_personality(self.mui.selects.get_mut("cpers").unwrap()); }
                return;
            }
            _ => return,
        };
        if id == "close" { self.modal = Modal::None; return; }
        if id.starts_with("in:") { return; }
        let u = &self.mui;
        let num = |s: String, d: f64| s.trim().parse::<f64>().unwrap_or(d);
        let (a, b, land, cul) = (u.sel("ra"), u.sel("rb"), u.sel("land"), u.sel("cul"));
        let (town, good, sea) = (u.sel("town"), u.sel("good"), u.sel("sea"));
        let amt = num(u.input("in:amt"), 0.0);
        let years = |d: i64| json!(if amt >= 1.0 { amt as i64 } else { d });
        let need_a = ["monster", "plague", "famine", "bless", "gold", "govset", "break", "curse", "smite", "war", "peace", "embargo"];
        if ["close", "glut"].contains(&id.as_str()) && town.is_none() { notify(&mut self.toasts, "pick a town first", true); return; }
        if ["glut", "blightl", "blights"].contains(&id.as_str()) && good.is_none() { notify(&mut self.toasts, "pick a good first", true); return; }
        if need_a.contains(&id.as_str()) && a.is_none() { notify(&mut self.toasts, "pick Realm A first", true); return; }
        let m = |pairs: Vec<(&str, Value)>| serde_json::Map::from_iter(pairs.into_iter().map(|(k, v)| (k.to_string(), v)));
        let (act, args) = match id.as_str() {
            "calamity" | "wcalamity" => { let Some(l) = land else { notify(&mut self.toasts, "pick a continent", true); return }; ("wake_calamity", m(vec![("lid", l), ("world", json!(id == "wcalamity"))])) }
            "monster" => ("loose_monster", m(vec![("kind", u.sel("mon").unwrap_or(json!("dragon"))), ("kid", a.unwrap())])),
            "plague" => ("send_plague", m(vec![("kid", a.unwrap()), ("great", json!(true))])),
            "famine" => ("set_harvest", m(vec![("kid", a.unwrap()), ("mult", json!(0.35)), ("years", json!(if amt > 0.0 { amt as i64 } else { 3 }))])),
            "bless" => ("set_harvest", m(vec![("kid", a.unwrap()), ("mult", json!(1.6)), ("years", json!(if amt > 0.0 { amt as i64 } else { 10 }))])),
            "gold" => ("grant_gold", m(vec![("kid", a.unwrap()), ("amount", json!(if amt > 0.0 { amt } else { 1000.0 }))])),
            "war" | "peace" => {
                if b.is_none() || b == a { notify(&mut self.toasts, "pick two different realms", true); return; }
                (if id == "war" { "declare_war" } else { "impose_peace" }, m(vec![("a", a.unwrap()), ("b", b.unwrap())]))
            }
            "govset" => ("change_government", m(vec![("kid", a.unwrap()), ("gov", u.sel("gov").unwrap_or(json!("feudal")))])),
            "embargo" => {
                if b.is_none() || b == a { notify(&mut self.toasts, "pick two different realms", true); return; }
                ("embargo", m(vec![("realm", a.unwrap()), ("on", b.unwrap()), ("years", years(10))]))
            }
            "close" => ("close_road", m(vec![("town", town.unwrap()), ("years", years(5))])),
            "glut" => ("glut", m(vec![("town", town.unwrap()), ("good", good.unwrap()), ("loads", json!(if amt > 0.0 { amt } else { 1000.0 }))])),
            "blightl" => { let Some(l) = land else { notify(&mut self.toasts, "pick a continent", true); return }; ("blight", m(vec![("good", good.unwrap()), ("lid", l), ("years", years(5))])) }
            "blights" => { let Some(x) = sea else { notify(&mut self.toasts, "pick a sea", true); return }; ("blight", m(vec![("good", good.unwrap()), ("sea", x), ("years", years(5))])) }
            "era" | "golden" => { let Some(c) = cul else { notify(&mut self.toasts, "pick a people", true); return }; (if id == "era" { "raise_era" } else { "golden_age" }, m(vec![("culture", c)])) }
            "break" => { let Some(l) = land else { notify(&mut self.toasts, "pick a continent", true); return }; ("break_realm", m(vec![("kid", a.unwrap()), ("lid", l)])) }
            "curse" => {
                let s = self.s.clone().unwrap();
                let h = crate::session::lk(&s.world).realms[a.clone().unwrap().as_u64().unwrap_or(0) as usize].house;
                if h == world::people::NONE { notify(&mut self.toasts, "that realm has no ruling house", true); return; }
                ("curse_house", m(vec![("hid", json!(h))]))
            }
            "smite" => {
                let s = self.s.clone().unwrap();
                let cap = { let st = crate::session::lk(&s.world); st.capital_of(a.clone().unwrap().as_u64().unwrap_or(0) as usize) };
                if cap == world::people::NONE { notify(&mut self.toasts, "no seat", true); return; }
                ("smite_town", m(vec![("town", json!(cap))]))
            }
            "create" => match self.person_args() { Ok(args) => ("create_character", args), Err(e) => { notify(&mut self.toasts, e, true); return } },
            _ => return,
        };
        if self.god_act(act, args) && act == "create_character" {
            notify(&mut self.toasts, "They walk into the world, tracked.", false);
        }
    }

    fn person_args(&self) -> Result<serde_json::Map<String, Value>, String> {
        let u = &self.mui;
        let (Some(people), Some(realm)) = (u.sel("cpeople"), u.sel("crealm")) else { return Err("pick a people and a realm".into()) };
        let num = |k: &str| u.input(k).trim().parse::<f64>().ok();
        let mut a = serde_json::Map::new();
        a.insert("name".into(), Value::String({ let n = u.input("in:cname"); if n.trim().is_empty() { "Nameless".to_string() } else { n.trim().to_string() } }));
        a.insert("people".into(), people);
        a.insert("female".into(), u.sel("csex").unwrap_or(json!(false)));
        a.insert("age".into(), json!(num("in:cage").unwrap_or(20.0) as i64));
        a.insert("realm".into(), realm);
        if let Some(c) = u.sel("cclass") { a.insert("cls".into(), c); }
        a.insert("level".into(), json!(num("in:clevel").unwrap_or(1.0) as i64));
        if let Some(p) = num("in:cprow") { a.insert("prowess".into(), json!(p)); }
        if let Some(t) = num("in:ctal") { a.insert("talent".into(), json!(t)); }
        a.insert("gold".into(), json!(num("in:cgold").unwrap_or(0.0)));
        let at = u.input("in:cattrs");
        if !at.trim().is_empty() {
            let vals: Vec<f64> = at.split(',').map(|x| x.trim().parse().unwrap_or(5.0)).collect();
            a.insert("attrs".into(), Value::Object(ATTRS.iter().zip(vals).map(|(k, v)| (k.to_string(), json!(v))).collect()));
        }
        let pers = u.checked("cpers");
        if !pers.is_empty() { a.insert("personality".into(), Value::Array(pers)); }
        a.insert("genetic".into(), Value::Array(u.checked("cgen")));
        a.insert("latent".into(), Value::Array(u.checked("clat")));
        a.insert("hero".into(), u.sel("chero").unwrap_or(json!(true)));
        if let Some(o) = u.sel("corigin") { a.insert("origin".into(), o); }
        if let Some(am) = u.sel("cambition") { if !am.is_null() { a.insert("ambition".into(), am); } }
        let story = u.input("in:cstory");
        if !story.trim().is_empty() { a.insert("origin_story".into(), json!(story)); }
        a.insert("track".into(), json!(true));
        Ok(a)
    }

    /// A preset fills in the person's calling, stats, traits, origin and ambition (and a name if none is set).
    fn apply_preset(&mut self) {
        let Some(p) = self.mui.sel("cpreset").and_then(|v| v.as_str().map(String::from)) else { return };
        let Some(&(_, cls, lvl, stats, pers, genes, origin, amb, hero)) = god::ARCHETYPES.iter().find(|a| a.0 == p) else { return };
        let u = &mut self.mui;
        if let Some(s) = u.selects.get_mut("cclass") { *s = s.clone().with(json!(cls)); }
        u.set_input("in:clevel", &lvl.to_string());
        u.set_input("in:cattrs", &stats.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(","));
        if let Some(s) = u.selects.get_mut("cpers") { for i in 0..s.opts.len() { let v = s.opts[i].1.clone(); s.checked[i] = pers.iter().any(|p| *p == v); } }
        if let Some(s) = u.selects.get_mut("cgen") { for i in 0..s.opts.len() { let v = s.opts[i].1.clone(); s.checked[i] = genes.iter().any(|g| *g == v); } }
        if let Some(s) = u.selects.get_mut("corigin") { *s = s.clone().with(json!(origin)); }
        if let Some(s) = u.selects.get_mut("cambition") { *s = s.clone().with(json!(amb)); }
        if let Some(s) = u.selects.get_mut("chero") { *s = s.clone().with(json!(hero)); }
        if u.input("in:cname").trim().is_empty() {
            let people = u.sel("cpeople").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let fe = u.sel("csex").and_then(|v| v.as_bool()).unwrap_or(false);
            let n = god::random_name(&mut self.dice, people, fe);
            self.mui.set_input("in:cname", &n);
        }
        notify(&mut self.toasts, format!("{p}: filled in. Change anything before you create them."), false);
    }

    fn edit_pressed(&mut self, c: usize, act: Act) {
        let Act::Pressed(id) = act else { return };
        if id == "close" { self.modal = Modal::None; return; }
        if id.starts_with("in:") { return; }
        let u = &self.mui;
        let m = |pairs: Vec<(&str, Value)>| { let mut x = serde_json::Map::from_iter(pairs.into_iter().map(|(k, v)| (k.to_string(), v))); x.insert("c".into(), json!(c)); x };
        let (act, args) = match id.as_str() {
            "setstat" => {
                let Some(st) = u.sel("stat") else { notify(&mut self.toasts, "pick a stat", true); return };
                let Ok(v) = u.input("in:sval").trim().parse::<f64>() else { notify(&mut self.toasts, "type a value", true); return };
                ("set_stat", m(vec![("key", st), ("value", json!(v))]))
            }
            "addtrait" | "deltrait" => { let Some(t) = u.sel("trait") else { notify(&mut self.toasts, "pick a trait", true); return }; ("set_trait", m(vec![("trait", t), ("on", json!(id == "addtrait"))])) }
            "addclass" => { let Some(cl) = u.sel("cls") else { notify(&mut self.toasts, "pick a class", true); return }; ("set_class", m(vec![("cls", cl)])) }
            "give" => ("give_item", m(vec![("name", Value::String({ let n = u.input("in:relic"); if n.trim().is_empty() { "a nameless relic".to_string() } else { n } })), ("rarity", u.sel("rar").unwrap_or(json!(5)))])),
            "marry" | "love" => {
                let Some(o) = u.sel("other") else { notify(&mut self.toasts, "pick another person", true); return };
                let mut x = serde_json::Map::new(); x.insert("a".into(), json!(c)); x.insert("b".into(), o);
                (if id == "marry" { "marry" } else { "make_love" }, x)
            }
            "track" | "untrack" => ("track", m(vec![("on", json!(id == "track"))])),
            "hero" => ("make_hero", m(vec![])),
            "crown" => ("crown_character", m(vec![])),
            "immortal" => ("make_immortal", m(vec![("on", json!(true))])),
            "concord" => ("name_concord", m(vec![])),
            "custom" => { let on = self.s.as_ref().unwrap().world.lock().map(|st| !st.chars[c].custom).unwrap_or(true); ("make_custom", m(vec![("on", json!(on))])) }
            "kill" => ("strike_down", m(vec![])),
            "raise" => ("raise_dead", m(vec![])),
            _ => return,
        };
        self.god_act(act, args);
        if matches!(id.as_str(), "addtrait" | "deltrait" | "setstat") { let f = self.mui.focus.clone(); self.open_edit(c); self.mui.focus = f; }
    }

    // ---------------------------------------------------------------- drawing
    fn draw(&mut self, f: &mut Frame) {
        let area = f.area();
        fill(f.buffer_mut(), area, BG);
        self.small = area.width < MIN_COLS || area.height < MIN_ROWS;
        if self.small {
            self.ui.begin();
            self.mui.begin();
            let lines = [format!("Realm of Ages needs a window of {MIN_COLS} x {MIN_ROWS}; this one is {} x {}.", area.width, area.height), "Make it larger to go on. Ctrl+q quits.".to_string()];
            for (i, l) in lines.iter().enumerate() { if (i as u16) < area.height { f.buffer_mut().set_stringn(area.x, area.y + i as u16, l, area.width as usize, Style::default().fg(TEXT).bg(BG)); } }
            return;
        }
        self.ui.begin();
        self.doors.clear();
        self.here.clear();
        if self.s.is_none() { self.draw_home(f, area); } else { self.draw_world(f, area); }
        if matches!(self.modal, Modal::None) { self.ui.dropdown(f); } else { self.draw_modal(f, area); }
        toasts(f, &mut self.toasts);
    }

    fn draw_home(&mut self, f: &mut Frame, area: Rect) {
        header(f, Rect { height: 1, ..area }, "Realm of Ages", "");
        let w = 80.min(area.width);
        let x = area.x + (area.width - w) / 2;
        let col = |y: u16, h: u16| Rect { x, y, width: w, height: h };
        // The title, the list, one row of buttons: it fits the smallest window the game takes (it used to need 30 rows
        // and ended the game on a default 80 x 24 terminal).
        let list_h = area.height.saturating_sub(12).clamp(4, 14);
        let top = area.y + 1 + area.height.saturating_sub(list_h + 11) / 2;
        if self.worlds.is_empty() && (self.ui.focus.is_empty() || self.ui.focus == "worlds") { self.ui.focus = "new".into(); }
        let buf = f.buffer_mut();
        center(buf, col(top, 1), top, "REALM OF AGES", Style::default().fg(TEXT).add_modifier(Modifier::BOLD));
        center(buf, col(top, 1), top + 1, "A world that runs a century at a time, for as long as you let it.", Style::default().fg(TEXT));
        self.ui.label(f, col(top + 3, 1), if self.worlds.is_empty() { "No worlds yet. Start one: it takes about a second." } else { "Saved worlds (Enter opens the one picked):" }, Style::default().fg(TEXT));
        let items: Vec<String> = self.worlds.iter().map(|(_, m)| {
            let state = if m["ended"].as_bool().unwrap_or(false) { "ended".to_string() } else { format!("year {}", m["year"].as_i64().unwrap_or(0)) };
            let old = if m["engine"].as_str() != Some("rust") { ", old engine: read its books on disk" }
                      else if m["rules"].as_i64().unwrap_or(1) != crate::session::RULES_VERSION { ", other rules: read its books on disk" } else { "" };
            format!("{}  ({state}, seed {}{old})", m["name"].as_str().unwrap_or("?"), m["seed"])
        }).collect();
        self.ui.option_list(f, col(top + 4, list_h), "worlds", &items);
        let by = top + 5 + list_h;
        self.ui.button(f, Rect { x, y: by, width: 19, height: 3 }, "new", "Start new world", Variant::Success);
        self.ui.button(f, Rect { x: x + 20, y: by, width: 23, height: 3 }, "load", "Load selected world", Variant::Primary);
        self.ui.button(f, Rect { x: x + 44, y: by, width: 10, height: 3 }, "quit", "Quit", Variant::Error);
        let keys: &[(&str, &str)] = if self.opening.is_some() { &[("esc", "Cancel the opening"), ("^q", "Quit")] } else { &[("^q", "Quit"), ("tab", "next"), ("enter", "press")] };
        footer(f, Rect { y: area.y + area.height - 1, height: 1, ..area }, keys);
        // A world being opened: its replay counted year by year, where there used to be a still screen.
        if let Some(job) = &self.opening {
            let (y, of) = (job.progress.year.load(Ordering::SeqCst), job.progress.of.load(Ordering::SeqCst));
            let inner = modal(f, centered(area, 66, 9), ACCENT);
            let st = Style::default().fg(TEXT).bg(SURFACE);
            self.ui.label(f, inner, &format!("Opening {}", job.name), st.add_modifier(Modifier::BOLD));
            let line = if job.progress.cancel.load(Ordering::SeqCst) { "Calling it off at the end of this year...".to_string() } else { format!("Replaying its record: year {y} of {of}") };
            self.ui.label(f, Rect { y: inner.y + 2, height: 1, ..inner }, &line, st);
            let eta = (y > 0 && of > y).then(|| job.started.elapsed().mul_f64((of - y) as f64 / y as f64));
            if inner.height > 4 && inner.width > 30 { progress(f, Rect { y: inner.y + 4, height: 1, ..inner }, (of > 0).then(|| y as f64 / of as f64), eta); }
            self.ui.label(f, Rect { y: inner.y + 6, height: 1, ..inner }, "Esc cancels. Nothing is written until the replay is done.", st.fg(MUTED));
        }
    }

    fn stamp(&self) -> i64 { self.s.as_ref().unwrap().year_now.load(Ordering::SeqCst) * 1_000_000 + self.acts as i64 }

    /// Rebuild what the open tab shows, when the world moved and it is free (never waits on a year being run).
    fn refresh(&mut self, body: Rect) {
        let s = self.s.clone().unwrap();
        let stamp = self.stamp();
        let map_resized = self.tab == 8 && self.views.map_size != (body.width, body.height);
        let need_tab = self.views.built[self.tab] != stamp || map_resized;
        // The names are gathered again when the world has moved. That reads every person of note with the world
        // held, so while years run it is done every five seconds at most: a name five years stale still opens.
        let need_names = self.names.as_ref().is_none_or(|n| n.0 != stamp)
            && !(self.running() && self.names.is_some() && self.names_at.is_some_and(|t| t.elapsed() < Duration::from_secs(5)));
        let need_page = self.trail.last().is_some_and(|c| self.page.as_ref().is_none_or(|p| p.0 != stamp || p.1.of != c.to));
        if !need_tab && !need_names && !need_page { return; }
        if self.running() && self.views.last.is_some_and(|t| t.elapsed() < Duration::from_millis(900)) { return; }
        // The years thread takes the world back the moment it lets go, so a bare try_lock here almost never landed and
        // a tab opened during a run stayed as it was, or blank, until the run ended. Ask, and it waits between years.
        let Ok(st) = s.world.try_lock() else { if self.running() { s.want_view.store(true, Ordering::SeqCst); } return };
        s.want_view.store(false, Ordering::SeqCst);
        self.views.last = Some(Instant::now());
        self.views.status = status_line(&st);
        if need_names { self.names = Some((stamp, pages::Names::build(&st))); self.names_at = Some(Instant::now()); }
        if let (true, Some(c), Some((_, names))) = (need_page, self.trail.last_mut(), &self.names) {
            let page = pages::build(&st, &s.follows(), c.to, &crate::session::lk(&s.events), names);
            c.title = page.title.clone();
            self.page = Some((stamp, page));
        }
        if !need_tab { return; }
        match self.tab {
            0 => self.views.realms = crate::sheet::realm_rows(&st),
            2 => { self.views.ledger = crate::sheet::ledger_rows(&st, st.year - 100); self.views.tx = crate::sheet::tx_lines(&st, 1500); }
            3 => { self.views.econ = crate::sheet::econ_rows(&st); self.views.classes = crate::sheet::class_rows(&st); self.views.rich = crate::sheet::rich_rows(&st, 40); }
            4 => {
                self.views.parties = crate::sheet::party_rows(&st); self.views.quests = crate::sheet::quest_rows(&st); self.views.hall = crate::sheet::hall_log(&st, 400);
                self.views.guild_minds = guild_minds_line(&st);
            }
            5 => self.views.wars = crate::sheet::war_lines(&st),
            6 => {
                self.views.people = people_list(&st, &self.ui.input("in:people"));
                let i = self.ui.cursor_of("people-list").min(self.views.people.len().saturating_sub(1));
                self.ui.cursor.insert("people-list".into(), i);
                if let Some(&(c, _)) = self.views.people.get(i) {
                    if self.views.sheet.0 != c { self.ui.cursor.insert("sheet".into(), 0); self.ui.tops.remove("sheet"); }
                    self.views.sheet = (c, crate::sheet::sheet(&st, c));
                }
            }
            7 => {
                let follows = s.follows();
                self.views.tracked_rows = tracked_rows(&st, &follows);
                let i = self.ui.cursor_of("tracked-list").min(self.views.tracked_rows.len().saturating_sub(1));
                self.ui.cursor.insert("tracked-list".into(), i);
                let pick = self.views.tracked_rows.get(i).map(|r| r.0);
                // another row: its story opens at its newest line
                if pick != self.views.tracked_pick { self.ui.cursor.remove("tracked"); self.ui.tops.remove("tracked"); self.views.tracked_pick = pick; }
                self.views.tracked = match pick {
                    Some(Kept::House(h)) => follows.iter().find(|f| f.house == h).map(|f| saga_lines(&st, f)).unwrap_or_default(),
                    Some(Kept::Life(c)) => life_lines(&st, c),
                    None => vec![],
                };
            }
            8 => self.build_map(&st, body),
            9 => {
                let i = self.ui.cursor_of("books").min(BOOKS.len() - 1);
                self.ui.cursor.insert("books".into(), i);
                let t = std::fs::read_to_string(s.dir.join(BOOKS[i])).unwrap_or_else(|_| "_Not written yet: move the world forward first._".into());
                if self.views.book.0 != i { self.ui.cursor.insert("book".into(), 0); self.ui.tops.remove("book"); }
                self.views.book = (i, t.chars().take(300_000).collect());
            }
            10 => self.views.minds = crate::books::minds_book(&st).join("\n"),
            11 => {
                let good = self.trade_good();
                self.views.trade_good = good;
                self.views.trade_head = crate::sheet::trade_head(&st);
                self.views.trade_past = good.map(|g| crate::sheet::price_history(&st, g, 256)).unwrap_or_default();
                self.views.tgoods = crate::sheet::goods_rows(&st, good);
                self.views.tlanes = crate::sheet::lane_rows(&st, good);
                self.views.trealms = crate::sheet::trade_rows(&st);
            }
            agents_tab::AGENTS => self.build_agents(&st),
            agents_tab::LIVE => self.build_live(&st),
            _ => {}
        }
        self.views.built[self.tab] = stamp;
    }

    fn draw_world(&mut self, f: &mut Frame, area: Rect) {
        let s = self.s.clone().unwrap();
        let y0 = area.y;
        // a window 140 columns wide or more keeps the letters beside every tab
        let side_w = if area.width >= 140 { 46 } else { 0 };
        let body = Rect { x: area.x, y: y0 + 8, width: area.width - side_w, height: area.height.saturating_sub(9) };
        self.refresh(body);
        let msg = crate::session::lk(&s.message).take();
        if let Some(msg) = msg {
            self.acts += 1;
            self.views.built = [-1; TABS.len()];
            self.run_started = None;
            // A run of ten years or more, or one that stopped for something, ends on the desk's digest; a short one
            // on a notice, as before.
            let card = { let mut d = lk(&s.desk); std::mem::take(&mut d.fresh) && d.digest.as_ref().is_some_and(|g| g.why.is_some() || g.to - g.from >= 10) };
            if card && matches!(self.modal, Modal::None) { self.open_news(false); } else { notify(&mut self.toasts, msg, false); }
        }
        // a run that stopped for a seat at the keyboard opens its orders
        self.poll_your_turn();
        header(f, Rect { y: y0, height: 1, ..area }, "Realm of Ages", &s.name());
        let year = s.year_now.load(Ordering::SeqCst);
        let ended = if s.ended() { " ENDED" } else { "" };
        let status = Rect { y: y0 + 1, height: 1, ..area };
        fill(f.buffer_mut(), status, BOOST);
        // The vital signs stay up while years run (they are read between years); the year counts in amber beside them.
        let running_now = self.running();
        // while years run they come from the desk, which the years thread writes every year: no wait for the world
        let (pulse, headline) = { let d = lk(&s.desk); (if running_now { d.pulse.clone() } else { String::new() }, d.headline.clone()) };
        if !pulse.is_empty() { self.views.status = pulse; }
        f.buffer_mut().set_line(status.x + 1, status.y, &Line::from(vec![
            Span::styled(format!("{}{ended}", s.name()), Style::default().fg(TEXT).bg(BOOST).add_modifier(Modifier::BOLD)),
            Span::styled(format!("   Year {year}   "), Style::default().fg(if running_now { ACCENT } else { TEXT }).bg(BOOST).add_modifier(Modifier::BOLD)),
            Span::styled(match s.pace.load(Ordering::SeqCst) { 0 => String::new(), p => format!("{}   ", pace_words(p)) }, Style::default().fg(WARNING).bg(BOOST)),
            Span::styled(self.views.status.clone(), Style::default().fg(TEXT).bg(BOOST))]), area.width.saturating_sub(2));
        // the controls
        let labels: Vec<String> = PRESETS.iter().map(|&n| crate::session::preset_label(n)).collect();
        let mut all: Vec<&str> = labels.iter().map(|x| x.as_str()).collect();
        all.extend(["Stop", "God mode", "End world", "Close"]);
        let rects = button_row(Rect { x: area.x, y: y0 + 2, width: area.width, height: 3 }, &all);
        for (i, n) in PRESETS.iter().enumerate() { self.ui.button(f, rects[i], &format!("fwd{n}"), &labels[i], Variant::Success); }
        let n = PRESETS.len();
        self.ui.button(f, rects[n], "stop", "Stop", Variant::Warning);
        self.ui.button(f, rects[n + 1], "god", "God mode", Variant::Primary);
        self.ui.button(f, rects[n + 2], "end", "End world", Variant::Error);
        self.ui.button(f, rects[n + 3], "close", "Close", Variant::Default);
        let running = self.running();
        let (d, t) = (s.done.load(Ordering::SeqCst), s.total.load(Ordering::SeqCst));
        let ratio = if t > 0 { Some(d as f64 / t as f64) } else { None };
        // (a watched run has no end set, so no time left to tell)
        let eta = self.run_started.filter(|_| running && d > 0 && t > d).map(|st| st.elapsed().mul_f64((t - d) as f64 / d as f64));
        // the progress bar keeps the left of its row; the newest entry that matters has the rest
        let watching = running && s.watching.load(Ordering::SeqCst);
        let head = match &headline {
            Some(h) => Some((format!("{}  {}", h.year, h.text), if h.weight == Weight::Stop { ERROR } else { ACCENT })),
            None if watching => Some(("watching: time stops when something happens".to_string(), MUTED)),
            None => None,
        };
        let pw = if head.is_some() && area.width >= 60 { 46 } else { area.width };
        progress(f, Rect { y: y0 + 5, height: 1, width: pw, ..area }, ratio, eta);
        if let (Some((text, color)), true) = (head, pw < area.width) { self.ui.label(f, Rect { x: area.x + pw, y: y0 + 5, width: area.width - pw - 1, height: 1 }, &text, Style::default().fg(color)); }
        tabs(f, Rect { y: y0 + 6, height: 2, ..area }, &TABS, self.tab, &mut self.ui);
        if self.trail.is_empty() { self.draw_tab(f, body); } else { self.draw_page(f, body); }
        if side_w > 0 && body.height > 1 {
            let side = Rect { x: body.x + body.width + 1, width: side_w - 1, ..body };
            self.ui.label(f, side, "LETTERS  (l opens the news desk)", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD));
            let lines = letter_lines(&lk(&s.desk).letters.iter().cloned().collect::<Vec<Letter>>());
            self.linked(f, Rect { y: side.y + 1, height: side.height - 1, ..side }, "desk", &lines, false);
        }
        // The keys that work now, and few enough of them to fit 80 columns (eleven entries used to push quit off the end).
        let (news, find) = if matches!(self.tab, 1 | 6) && self.trail.is_empty() { ("^l", "^f") } else { ("l", "/") };
        let space = ("space", if watching { "Stop" } else if running_now { "stop" } else { "watch" });
        let map_keys;
        let follows = self.trail.last().is_some_and(|c| matches!(c.to, Ref::House(_) | Ref::Person(_))) || (self.trail.is_empty() && self.tab == 7);
        let keys: &[(&str, &str)] = if !self.trail.is_empty() && follows { &[("enter", "open"), ("esc", "back"), ("f", "follow"), (find, "find"), space, (news, "news"), ("^q", "Quit"), ("↑↓", "line")] }
                                    else if !self.trail.is_empty() { &[("enter", "open"), ("esc", "back"), (find, "find"), space, (news, "news"), ("^q", "Quit"), ("↑↓ Home End", "line")] }
                                    else if self.tab == agents_tab::AGENTS && self.trail.is_empty() && !running_now { &[("a", "seat"), ("o", "orders"), ("e", "edit"), ("p", "pause"), ("x", "remove"), ("enter", "page"), space, ("←→", "tabs"), ("^q", "Quit")] }
                                    else if self.tab == 1 && !running_now { &[("enter", "open"), ("[ ] { }", "decade century"), (find, "find"), space, (news, "news"), ("^q", "Quit"), ("←→", "tabs")] }
                                    else if self.tab == map_tab::MAP && self.ui.focus == "map" && self.trail.is_empty() { map_keys = map_tab::keys(self.map_tab.held, running_now, space); &map_keys }
                                    else if running_now { &[("esc", "Stop"), space, ("- +", "pace"), (find, "find"), (news, "news"), ("←→", "tabs"), ("^q", "Quit"), ("↑↓ Home End", "scroll")] }
                                    else if follows { &[("enter", "open"), ("f", "follow or stop"), (find, "find"), space, (news, "news"), ("←→", "tabs"), ("^q", "Quit"), ("tab", "pane")] }
                                    else { &[("1-9", "advance"), space, (find, "find"), ("- +", "pace"), (news, "news"), ("←→", "tabs"), ("^q", "Quit"), ("^g", "God"), ("tab", "pane")] };
        footer(f, Rect { y: area.y + area.height - 1, height: 1, ..area }, keys);
    }

    /// The page at the end of the trail, over the open tab: a line of where you are, then its lines.
    fn draw_page(&mut self, f: &mut Frame, r: Rect) {
        if r.height == 0 { return; }
        let mut crumb = TABS[self.tab].to_string();
        for c in &self.trail { crumb += " › "; crumb += if c.title.is_empty() { "..." } else { &c.title }; }
        let room = (r.width as usize).saturating_sub(13);
        let n = crumb.chars().count();
        if n > room { crumb = format!("…{}", crumb.chars().skip(n + 1 - room.max(1)).collect::<String>()); }
        fill(f.buffer_mut(), Rect { height: 1, ..r }, PANEL);
        self.ui.label(f, Rect { x: r.x + 1, height: 1, width: r.width.saturating_sub(1), ..r }, &crumb, Style::default().fg(TEXT).bg(PANEL));
        if r.width > 12 { self.ui.label(f, Rect { x: r.x + r.width - 10, height: 1, width: 10, ..r }, " esc back ", Style::default().fg(MUTED).bg(PANEL)); }
        let body = Rect { y: r.y + 1, height: r.height - 1, ..r };
        let Some((_, page)) = self.page.as_ref().filter(|p| self.trail.last().is_some_and(|c| c.to == p.1.of)) else {
            self.ui.label(f, body, " Opening the page...", Style::default().fg(MUTED));
            return;
        };
        let doors = &mut self.doors;
        let here = self.ui.reader(f, body, "page", page.lines.len(), false, &mut |n| page.lines[n].iter().map(|s| {
            let mut s = s.clone();
            if let Some(k) = s.link { doors.push(page.doors[k].clone()); s.link = Some(doors.len() - 1); }
            s
        }).collect());
        self.here.insert("page", here);
    }

    /// A reader over plain lines, with the names in them made doors.
    fn linked(&mut self, f: &mut Frame, r: Rect, id: &'static str, lines: &[Line<'static>], from_bottom: bool) {
        let (doors, names) = (&mut self.doors, self.names.as_ref().map(|n| &n.1));
        let here = self.ui.reader(f, r, id, lines.len(), from_bottom, &mut |n| match names {
            Some(names) => names.link_line(&lines[n], doors),
            None => lines[n].spans.iter().map(|s| Seg::new(s.content.to_string(), s.style)).collect(),
        });
        self.here.insert(id, here);
    }

    fn draw_tab(&mut self, f: &mut Frame, r: Rect) {
        let lbl = |f: &mut Frame, y: u16, t: &str| f.buffer_mut().set_stringn(r.x + 1, y, t, r.width as usize - 2, Style::default().fg(TEXT));
        match self.tab {
            0 => self.ui.table(f, r, "realms", &["id", "Realm", "People", "Rank", "Rule", "Ruler", "Towns", "Population", "Gold", "Army", "At war with"], &self.views.realms, &[4, 32, 8, 10, 14, 30, 6, 11, 9, 8, 40], true),
            1 => {
                let row = Rect { height: 3, ..r };
                let sw = 50.min(row.width.saturating_sub(62));
                self.ui.select(f, Rect { width: 30, ..row }, "chron-cat");
                self.ui.text_input(f, Rect { x: row.x + 31, width: sw, ..row }, "in:chron", "search...");
                self.ui.select(f, Rect { x: row.x + 32 + sw, width: 30, ..row }, "chron-level");
                let s = self.s.clone().unwrap();
                let ev = crate::session::lk(&s.events);
                let cat = self.ui.sel("chron-cat").and_then(|v| v.as_str().map(String::from)).unwrap_or_else(|| "all".into());
                let major = self.ui.sel("chron-level").and_then(|v| v.as_str().map(String::from)).unwrap_or_else(|| "major".into()) == "major";
                let (q, _) = chron_query(&self.ui.input("in:chron"));
                self.views.chronicle(&ev, &cat, major, &q);
                let picked = &self.views.chron_picked;
                if let Some(go) = self.views.chron_go.take() {
                    let at = picked.get(self.ui.cursor_of("chron").min(picked.len().saturating_sub(1))).map(|&i| ev[i].year).unwrap_or(0);
                    let year = match go { Go::Year(y) => y, Go::Step(d) if d < 0 => (at - 1).div_euclid(-d) * -d, Go::Step(d) => (at.div_euclid(d) + 1) * d };
                    self.ui.cursor.insert("chron".into(), picked.partition_point(|&i| ev[i].year < year).min(picked.len().saturating_sub(1)));
                    if !self.ui.tops.contains_key("chron") { self.ui.tops.insert("chron".into(), 0); }
                }
                // where the cursor stands in the whole pick, at the right of the filter row when there is room for it
                let at = picked.get(self.ui.cursor_of("chron").min(picked.len().saturating_sub(1))).map(|&i| format!("year {}, ", ev[i].year)).unwrap_or_default();
                let count = format!("{at}{} entries", picked.len());
                let cx = row.x + 63 + sw;
                if cx + count.chars().count() as u16 <= row.x + row.width { self.ui.label(f, Rect { x: cx, y: row.y + 1, width: row.width - (cx - row.x), height: 1 }, &count, Style::default().fg(MUTED)); }
                let (doors, names) = (&mut self.doors, self.names.as_ref().map(|n| &n.1));
                let here = self.ui.reader(f, Rect { y: r.y + 3, height: r.height.saturating_sub(3), ..r }, "chron", picked.len(), true, &mut |n| {
                    let e = &ev[picked[n]];
                    let mut line = vec![Seg::dim(format!("{:>5}  ", e.year)), Seg::new(format!("[{}] ", e.cat), Style::default().fg(cat_color(e.cat)))];
                    let style = if e.major { Style::default().fg(TEXT).add_modifier(Modifier::BOLD) } else { Style::default().fg(TEXT) };
                    let text = e.text.replace("**", "");
                    match names { Some(names) => names.link(&text, style, doors, &mut line), None => line.push(Seg::new(text, style)) }
                    line
                });
                self.here.insert("chron", here);
            }
            2 => {
                lbl(f, r.y, "Each crown's treasury over the last 100 years (in, out, by kind), then notable dealings:");
                let th = (self.views.ledger.len() as u16 + 1).min(r.height / 2).max(3);
                self.ui.table(f, Rect { y: r.y + 1, height: th, ..r }, "ledger", &["Realm", "Income", "Spending", "Taxes", "Loot", "Tribute", "Armies", "Court", "Interest", "Treasury now"], &self.views.ledger, &[34, 10, 10, 10, 9, 9, 9, 9, 9, 12], true);
                let lines: Vec<Line<'static>> = self.views.tx.iter().map(|(y, a, t)| Line::from(vec![Span::styled(format!("{y:>5}  "), Style::default().fg(MUTED)),
                    Span::styled(format!("{a:>+10.0}  "), Style::default().fg(if *a > 0.0 { Color::Green } else { Color::Red })), Span::styled(t.clone(), Style::default().fg(TEXT))])).collect();
                self.linked(f, Rect { y: r.y + 2 + th, height: r.height.saturating_sub(2 + th), ..r }, "tx", &lines, true);
            }
            3 => {
                let h = r.height.saturating_sub(3) / 3;
                lbl(f, r.y, "Realms: stage, output, gold in circulation, crown debt and credit, work, poverty, trade");
                self.ui.table(f, Rect { y: r.y + 1, height: h, ..r }, "econ", &["Realm", "Stage", "Output", "Gold about", "Crown debt", "Rate", "Credit", "Jobless", "Poverty", "Middle class", "Trade partners", "Top scroll", "Monster stores", "Bound dead"], &self.views.econ, &[28, 9, 9, 10, 10, 6, 7, 8, 8, 12, 14, 14, 14, 10], true);
                lbl(f, r.y + 1 + h, "Classes in each realm: people, income a head, poverty, and what they own (land, houses, stock, coin)");
                self.ui.table(f, Rect { y: r.y + 2 + h, height: h, ..r }, "classes", &["Realm", "Class", "People", "Share", "Income a head", "Poor", "Land", "Houses", "Stock", "Coin", "Owns a head", "Share of wealth"], &self.views.classes, &[28, 7, 9, 6, 14, 6, 9, 9, 9, 9, 12, 15], true);
                lbl(f, r.y + 2 + 2 * h, "The richest people in the world, by everything they own");
                self.ui.table(f, Rect { y: r.y + 3 + 2 * h, height: r.height.saturating_sub(3 + 2 * h), ..r }, "rich", &["Person", "Realm", "Net worth", "Gold in hand", "Work", "#"], &self.views.rich, &[40, 18, 12, 12, 16, 7], true);
            }
            11 => {
                // the good chosen, and beside it the size of the network and that good's price through all the years kept
                let row = Rect { height: 3.min(r.height), ..r };
                self.ui.select(f, Rect { width: 30.min(row.width), ..row }, "trade-good");
                if r.width > 36 && r.height > 2 {
                    let (x, room) = (r.x + 32, r.width as usize - 34);
                    f.buffer_mut().set_stringn(x, r.y, &self.views.trade_head, room, Style::default().fg(TEXT));
                    let past = match self.views.trade_good { Some(g) if !self.views.trade_past.is_empty() => format!("The price of {} since the first market: {}", world::goods::GOODS[g].name, tail(&self.views.trade_past, room.saturating_sub(48))),
                                                            _ => "Choose a good to see its towns, its lanes and its price through the ages. Prices are gold for a thousand loads.".to_string() };
                    f.buffer_mut().set_stringn(x, r.y + 1, &past, room, Style::default().fg(MUTED));
                }
                let r = Rect { y: r.y + row.height, height: r.height - row.height, ..r };
                let lbl = |f: &mut Frame, y: u16, t: &str| f.buffer_mut().set_stringn(r.x + 1, y, t, (r.width as usize).saturating_sub(2), Style::default().fg(TEXT));
                let h = r.height.saturating_sub(3) / 3;
                let (head, widths) = crate::sheet::goods_head(self.views.trade_good);
                lbl(f, r.y, if self.views.trade_good.is_some() { "Every town with a price for it, the dearest first: its price against its own norm, what it holds, and whom it buys from" }
                            else { "The goods of the world: the price now, where each is cheapest and dearest, what was made and what was sold from town to town" });
                self.ui.table(f, Rect { y: r.y + 1, height: h, ..r }, "tgoods", head, &self.views.tgoods, widths, true);
                lbl(f, r.y + 1 + h, "The busiest lanes this year: who sold to whom, by what way, and what the tolls and the losses on it came to");
                self.ui.table(f, Rect { y: r.y + 2 + h, height: h, ..r }, "tlanes", &["From", "To", "By", "Good", "Loads", "Worth", "Tolls", "Lost"], &self.views.tlanes, &[24, 24, 36, 16, 9, 9, 8, 6], true);
                lbl(f, r.y + 2 + 2 * h, "Realms: sold to and bought from other realms, the tolls and carriage they took, and the strategic goods their seats lack");
                self.ui.table(f, Rect { y: r.y + 3 + 2 * h, height: r.height.saturating_sub(3 + 2 * h), ..r }, "trealms", &["Realm", "Sold", "Bought", "Balance", "Customs", "Freight", "Chief export", "Chief import", "Lacks"], &self.views.trealms, &[38, 9, 9, 9, 9, 9, 16, 16, 44], true);
            }
            4 => {
                // the guilds' minds in a line, then the hall below it (a window too short for both keeps the hall)
                let r = if r.height >= GUILD_LINE_ROWS {
                    let line = self.views.guild_minds.clone();
                    f.buffer_mut().set_stringn(r.x + 1, r.y, &line, r.width as usize - 2, Style::default().fg(MUTED));
                    Rect { y: r.y + 1, height: r.height - 1, ..r }
                } else { r };
                let h = r.height.saturating_sub(3) / 3;
                lbl(f, r.y, "The Wardens' Hall: parties, by seal");
                self.ui.table(f, Rect { y: r.y + 1, height: h, ..r }, "parties", &["Party", "Seal", "Members", "Quests done", "Lost", "Formed", "Who"], &self.views.parties, &[28, 10, 8, 11, 5, 7, 70], true);
                lbl(f, r.y + 1 + h, "The quest board");
                self.ui.table(f, Rect { y: r.y + 2 + h, height: h, ..r }, "quests", &["Seal", "Kind", "Quest", "Reward", "Posted", "Expires"], &self.views.quests, &[10, 12, 64, 8, 7, 8], true);
                lbl(f, r.y + 2 + 2 * h, "Lately done, failed or fled");
                let lines: Vec<Line<'static>> = self.views.hall.iter().map(|l| Line::from(Span::styled(l.clone(), Style::default().fg(if l.contains("failed") { Color::Red } else if l.contains("done") || l.contains("slain") { Color::Green } else { TEXT })))).collect();
                self.linked(f, Rect { y: r.y + 3 + 2 * h, height: r.height.saturating_sub(3 + 2 * h), ..r }, "hall", &lines, true);
            }
            5 => {
                let lines: Vec<Line<'static>> = self.views.wars.iter().map(|l| if !l.is_empty() && l.chars().all(|c| !c.is_lowercase()) { Line::from(Span::styled(l.clone(), Style::default().fg(Color::Red).add_modifier(Modifier::BOLD))) } else { Line::from(Span::styled(l.clone(), Style::default().fg(TEXT))) }).collect();
                self.linked(f, r, "wars", &lines, false);
            }
            6 => {
                let lw = 60.min(r.width / 2);
                let left = Rect { width: lw, ..r };
                self.ui.text_input(f, Rect { height: 3, ..left }, "in:people", "name or id (prefix dead: to include the dead)");
                let items: Vec<String> = self.views.people.iter().map(|x| x.1.clone()).collect();
                self.ui.option_list(f, Rect { y: left.y + 3, height: left.height.saturating_sub(6), ..left }, "people-list", &items);
                let br = button_row(Rect { y: left.y + left.height.saturating_sub(3), height: 3, ..left }, &["Track", "Untrack", "Edit (god)"]);
                self.ui.button(f, br[0], "track", "Track", Variant::Default);
                self.ui.button(f, br[1], "untrack", "Untrack", Variant::Default);
                self.ui.button(f, br[2], "edit", "Edit (god)", Variant::Primary);
                let right = Rect { x: r.x + lw + 1, width: r.width.saturating_sub(lw + 1), ..r };
                let text = if self.views.people.is_empty() { String::new() } else { self.views.sheet.1.clone() };
                self.linked(f, right, "sheet", &markdown(&text), false);
            }
            7 => {
                // what is followed on the left, the story of the one picked on the right
                let lw = 44.min(r.width * 2 / 5);
                let items: Vec<String> = self.views.tracked_rows.iter().map(|x| x.1.clone()).collect();
                self.ui.option_list(f, Rect { width: lw, ..r }, "tracked-list", &items);
                let right = Rect { x: r.x + lw + 1, width: r.width.saturating_sub(lw + 1), ..r };
                let lines = if self.views.tracked.is_empty() {
                    vec![Line::from("No one is followed. Press f on a house's page to follow the house, its head and each heir after them; f on a person's page (or Track on the People tab) follows one life.")]
                } else { self.views.tracked.clone() };
                self.linked(f, right, "tracked", &lines, true);
            }
            8 => self.draw_map(f, r),
            9 => {
                let left = Rect { width: 24, ..r };
                let items: Vec<String> = BOOKS.iter().map(|b| b.to_string()).collect();
                self.ui.option_list(f, left, "books", &items);
                let right = Rect { x: r.x + 25, width: r.width.saturating_sub(25), ..r };
                let text = self.views.book.1.clone();
                self.linked(f, right, "book", &markdown(&text), false);
            }
            10 => {
                let text = self.views.minds.clone();
                self.linked(f, r, "minds", &markdown(&text), false);
            }
            agents_tab::AGENTS => self.draw_agents(f, r),
            agents_tab::LIVE => self.draw_live(f, r),
            _ => {}
        }
    }

    fn draw_modal(&mut self, f: &mut Frame, area: Rect) {
        self.mui.begin();
        match self.modal {
            Modal::NewWorld => {
                let inner = modal(f, centered(area, 70, 19), ACCENT);
                self.mui.label(f, inner, "A new world", Style::default().fg(TEXT).bg(SURFACE).add_modifier(Modifier::BOLD));
                self.mui.text_input(f, Rect { y: inner.y + 2, height: 3, ..inner }, "in:name", "World name");
                self.mui.text_input(f, Rect { y: inner.y + 5, height: 3, ..inner }, "in:seed", "Seed (a number)");
                self.mui.select(f, Rect { y: inner.y + 8, height: 3, ..inner }, "size");
                let br = button_row(Rect { y: inner.y + 12, height: 3, ..inner }, &["Create", "Cancel"]);
                self.mui.button(f, br[0], "ok", "Create", Variant::Success);
                self.mui.button(f, br[1], "cancel", "Cancel", Variant::Default);
            }
            Modal::Confirm => {
                let inner = modal(f, centered(area, 64, 9), ACCENT);
                self.mui.label(f, inner, "End this world for good? Its books and logs stay on disk.", Style::default().fg(TEXT).bg(SURFACE));
                let br = button_row(Rect { y: inner.y + 3, height: 3, ..inner }, &["Yes", "No"]);
                self.mui.button(f, br[0], "yes", "Yes", Variant::Error);
                self.mui.button(f, br[1], "no", "No", Variant::Default);
            }
            Modal::God => self.draw_god(f, area),
            Modal::Edit(c) => self.draw_edit(f, area, c),
            Modal::Seat(id) => self.draw_seat(f, area, id),
            Modal::Orders(c) => self.draw_orders(f, area, c),
            Modal::News => {
                let Some(s) = self.s.clone() else { return };
                let (digest, letters) = { let d = lk(&s.desk); (d.digest.clone(), d.letters.iter().cloned().collect::<Vec<Letter>>()) };
                let inner = modal(f, centered(area, 112.min(area.width.saturating_sub(2)), 40.min(area.height.saturating_sub(2))), ACCENT);
                let st = Style::default().fg(TEXT).bg(SURFACE);
                self.mui.label(f, inner, "The news desk", st.add_modifier(Modifier::BOLD));
                let mut y = inner.y + 1;
                let told = digest.map(|d| d.lines()).unwrap_or_else(|| vec!["No years have run since this world was opened. Space watches: time runs until something happens.".to_string()]);
                for (n, l) in wrap_lines(told.into_iter().map(Line::from).collect(), inner.width).into_iter().enumerate() {
                    if y + 6 >= inner.y + inner.height { break; }
                    let text: String = l.spans.iter().map(|s| s.content.as_ref()).collect();
                    self.mui.label(f, Rect { y, height: 1, ..inner }, &text, if n == 0 { st.fg(ACCENT) } else { st });
                    y += 1;
                }
                let bottom = inner.y + inner.height;
                let lines = if letters.is_empty() { vec![Line::from(Span::styled("No letters yet. The entries that matter are kept here as the years run.", Style::default().fg(MUTED)))] } else { letter_lines(&letters) };
                // the letters are read with the modal's own controls, so its Tab and Enter reach them
                std::mem::swap(&mut self.ui, &mut self.mui);
                self.linked(f, Rect { y: y + 1, height: bottom.saturating_sub(y + 6), ..inner }, "letters", &lines, false);
                std::mem::swap(&mut self.ui, &mut self.mui);
                self.mui.label(f, Rect { y: bottom.saturating_sub(5), height: 1, ..inner }, "A watched run (Space) stops when:", st.fg(MUTED));
                self.mui.select(f, Rect { y: bottom.saturating_sub(4), height: 3, ..inner }, "stops");
                self.mui.label(f, Rect { y: bottom.saturating_sub(1), height: 1, ..inner }, "Enter opens what a letter names · Tab: what stops time · Esc closes", st.fg(MUTED));
            }
            Modal::Find => {
                let inner = modal(f, centered(area, 100.min(area.width.saturating_sub(2)), 32.min(area.height.saturating_sub(2))), ACCENT);
                let st = Style::default().fg(TEXT).bg(SURFACE);
                self.mui.label(f, inner, "Find a person, a house, a town or a realm by name", st.add_modifier(Modifier::BOLD));
                self.mui.text_input(f, Rect { y: inner.y + 1, height: 3, ..inner }, "in:find", "any part of a name...");
                let (found, total) = (&self.found.0, self.found.1);
                let say = if self.mui.input("in:find").trim().is_empty() { "Type any part of a name; each find says what it is, so namesakes are told apart.".to_string() }
                          else if total == 0 { "Nothing by that name.".to_string() }
                          else if total > found.len() { format!("{total} found; the best {} are shown.", found.len()) } else { format!("{total} found.") };
                self.mui.label(f, Rect { y: inner.y + 4, height: 1, ..inner }, &say, st.fg(MUTED));
                let items: Vec<String> = found.iter().map(|x| x.1.clone()).collect();
                self.mui.option_list(f, Rect { y: inner.y + 5, height: inner.height.saturating_sub(6), ..inner }, "found", &items);
                self.mui.label(f, Rect { y: inner.y + inner.height.saturating_sub(1), height: 1, ..inner }, "↑↓ choose · Enter opens its page · Esc closes", st.fg(MUTED));
            }
            Modal::Pick(ref cands) => {
                let inner = modal(f, centered(area, 78, cands.len() as u16 + 7), ACCENT);
                self.mui.label(f, inner, "This name could be any of these. Which one?", Style::default().fg(TEXT).bg(SURFACE).add_modifier(Modifier::BOLD));
                let items: Vec<String> = cands.iter().map(|&c| self.names.as_ref().map(|n| n.1.label(c)).unwrap_or_default()).collect();
                self.mui.option_list(f, Rect { y: inner.y + 2, height: inner.height.saturating_sub(3), ..inner }, "pick", &items);
                self.mui.label(f, Rect { y: inner.y + inner.height.saturating_sub(1), height: 1, ..inner }, "Enter opens · Esc closes", Style::default().fg(MUTED).bg(SURFACE));
            }
            Modal::None => {}
        }
        self.mui.dropdown(f);
    }

    fn draw_god(&mut self, f: &mut Frame, area: Rect) {
        let outer = Rect { x: area.x + area.width / 40, y: area.y + area.height / 20, width: area.width * 95 / 100, height: area.height * 9 / 10 };
        let inner = modal(f, outer, MAGENTA);
        let inner = Rect { width: inner.width.saturating_sub(2), ..inner };
        let u = &mut self.mui;
        let label = |f: &mut Frame, r: Rect, t: &str, st: Style| { f.buffer_mut().set_stringn(r.x, r.y, t, r.width as usize, st.bg(SURFACE)); };
        // each row is drawn only when it is wholly in view
        let mut rows: Vec<FormRow> = vec![];
        rows.push((1, Box::new(move |f, r, _| label(f, r, "GOD MODE  (every act is written into the chronicle)", Style::default().fg(MAGENTA).add_modifier(Modifier::BOLD)))));
        rows.push((1, Box::new(move |f, r, _| label(f, r, "The world", Style::default().fg(TEXT).add_modifier(Modifier::BOLD)))));
        rows.push((3, Box::new(|f, r, u| { let p = parts(r, 3); u.select(f, p[0], "ra"); u.select(f, p[1], "rb"); u.select(f, p[2], "land"); })));
        rows.push((3, Box::new(|f, r, u| { let p = parts(r, 4); u.select(f, p[0], "cul"); u.select(f, p[1], "gov"); u.select(f, p[2], "mon"); u.text_input(f, p[3], "in:amt", "amount / loads / years"); })));
        rows.push((3, Box::new(|f, r, u| { let p = parts(r, 3); u.select(f, p[0], "town"); u.select(f, p[1], "good"); u.select(f, p[2], "sea"); })));
        let button_rows: [Vec<(&'static str, &'static str, Variant)>; 4] = [
            vec![("calamity", "Wake calamity (continent)", Variant::Default), ("wcalamity", "World calamity", Variant::Default), ("monster", "Loose monster on A", Variant::Default), ("plague", "Plague on A", Variant::Default), ("famine", "Famine on A", Variant::Default), ("bless", "Bless harvest of A", Variant::Default)],
            vec![("gold", "Gold to A", Variant::Default), ("war", "A declares war on B", Variant::Default), ("peace", "Peace A and B", Variant::Default), ("govset", "Set A's government", Variant::Default), ("era", "Raise people's era", Variant::Default), ("golden", "Golden age for people", Variant::Default)],
            vec![("break", "Break A on continent", Variant::Error), ("curse", "Curse A's ruling house", Variant::Error), ("smite", "Smite A's seat", Variant::Error)],
            vec![("embargo", "A embargoes B", Variant::Default), ("close", "Close town's roads", Variant::Default), ("glut", "Glut town with good", Variant::Default),
                 ("blightl", "Blight good on continent", Variant::Default), ("blights", "Blight good by sea", Variant::Default)],
        ];
        for bs in button_rows {
            rows.push((3, Box::new(move |f, r, u| { let labels: Vec<&str> = bs.iter().map(|b| b.1).collect(); let rr = button_row(r, &labels); for (i, b) in bs.iter().enumerate() { u.button(f, rr[i], b.0, b.1, b.2); } })));
        }
        rows.push((1, Box::new(move |f, r, _| label(f, r, "Make a person (tracked by default; pick traits and bloodlines from the lists, or start from a preset)", Style::default().fg(TEXT).add_modifier(Modifier::BOLD)))));
        rows.push((3, Box::new(|f, r, u| { let p = parts(r, 5); u.text_input(f, p[0], "in:cname", "Name"); u.select(f, p[1], "cpeople"); u.select(f, p[2], "csex"); u.text_input(f, p[3], "in:cage", "Age"); u.select(f, p[4], "crealm"); })));
        rows.push((3, Box::new(|f, r, u| { let p = parts(r, 5); u.select(f, p[0], "cclass"); u.text_input(f, p[1], "in:clevel", "Level"); u.text_input(f, p[2], "in:cprow", "Prowess"); u.text_input(f, p[3], "in:ctal", "Talent 0-10"); u.text_input(f, p[4], "in:cgold", "Gold"); })));
        rows.push((3, Box::new(|f, r, u| { let p = parts(r, 2); u.text_input(f, p[0], "in:cattrs", "dip,mar,ste,intr,lrn,lore e.g. 12,10,8,6,14,9"); u.select(f, p[1], "cpers"); })));
        rows.push((3, Box::new(|f, r, u| { let p = parts(r, 3); u.select(f, p[0], "cgen"); u.select(f, p[1], "clat"); u.select(f, p[2], "chero"); })));
        rows.push((3, Box::new(|f, r, u| { let p = parts(r, 4); u.select(f, p[0], "corigin"); u.select(f, p[1], "cambition"); u.select(f, p[2], "cpreset"); u.text_input(f, p[3], "in:cstory", "their story (optional)"); })));
        rows.push((1, Box::new(move |f, r, _| label(f, r, "Lists open on click or Enter; type to search them. Checklists: Space ticks, Enter closes. Opposite traits cancel.", Style::default().fg(MUTED)))));
        rows.push((3, Box::new(|f, r, u| { let rr = button_row(r, &["Create person", "Close"]); u.button(f, rr[0], "create", "Create person", Variant::Success); u.button(f, rr[1], "close", "Close", Variant::Default); })));
        // every control, in Tab order, and the row each sits on, so Tab reaches controls scrolled out of view
        const ROW_IDS: [&[&str]; 17] = [&[], &[], &["ra", "rb", "land"], &["cul", "gov", "mon", "in:amt"], &["town", "good", "sea"],
            &["calamity", "wcalamity", "monster", "plague", "famine", "bless"], &["gold", "war", "peace", "govset", "era", "golden"], &["break", "curse", "smite"],
            &["embargo", "close", "glut", "blightl", "blights"], &[],
            &["in:cname", "cpeople", "csex", "in:cage", "crealm"], &["cclass", "in:clevel", "in:cprow", "in:ctal", "in:cgold"], &["in:cattrs", "cpers"],
            &["cgen", "clat", "chero"], &["corigin", "cambition", "cpreset", "in:cstory"], &[], &["create", "close"]];
        scroll_form(f, outer, inner, rows, &ROW_IDS, &mut self.god_scroll, u, MAGENTA);
    }

    fn draw_edit(&mut self, f: &mut Frame, area: Rect, c: usize) {
        // Six bands of controls. A short window closes the gaps between them and takes the whole height, so all six
        // are on screen from 24 rows up (it used to end the game under 27).
        let tight = area.height < 30;
        let outer = if tight { Rect { x: area.x + area.width / 40, y: area.y, width: area.width * 95 / 100, height: area.height.saturating_sub(1) } }
                    else { Rect { x: area.x + area.width / 40, y: area.y + area.height / 20, width: area.width * 95 / 100, height: (area.height * 9 / 10).min(28) } };
        let inner = modal(f, outer, MAGENTA);
        let name = self.s.as_ref().and_then(|s| s.world.try_lock().ok().map(|st| crate::sheet::full_name(&st, c))).unwrap_or_default();
        let u = &mut self.mui;
        f.buffer_mut().set_stringn(inner.x, inner.y, format!("GOD MODE: {name} (#{c})"), inner.width as usize, Style::default().fg(MAGENTA).bg(SURFACE).add_modifier(Modifier::BOLD));
        let mut y = inner.y + if tight { 1 } else { 2 };
        let mut row = |h: u16| { let r = Rect { x: inner.x, y, width: inner.width, height: h }; y += h + if tight { 0 } else { 1 }; r };
        let r = row(3); let p = parts(r, 3);
        u.select(f, p[0], "stat"); u.text_input(f, p[1], "in:sval", "value"); u.button(f, Rect { width: 14.min(p[2].width), ..p[2] }, "setstat", "Set stat", Variant::Success);
        let r = row(3); let p = parts(r, 3);
        u.select(f, p[0], "trait"); u.button(f, Rect { width: 16.min(p[1].width), ..p[1] }, "addtrait", "Give trait", Variant::Success); u.button(f, Rect { width: 16.min(p[2].width), ..p[2] }, "deltrait", "Take trait", Variant::Warning);
        let r = row(3); let p = parts(r, 5);
        u.select(f, p[0], "cls"); u.button(f, p[1], "addclass", "Add class", Variant::Default); u.text_input(f, p[2], "in:relic", "relic name"); u.select(f, p[3], "rar"); u.button(f, p[4], "give", "Give relic", Variant::Default);
        let r = row(3); let p = parts(r, 3);
        u.select(f, p[0], "other"); u.button(f, p[1], "marry", "Marry them", Variant::Default); u.button(f, p[2], "love", "Make them fall in love", Variant::Default);
        let r = row(3);
        let bs = [("track", "Track"), ("untrack", "Untrack"), ("hero", "Make hero"), ("crown", "Crown in their realm"), ("immortal", "Make ageless"), ("concord", "Name the Concord")];
        let rr = button_row(r, &bs.iter().map(|b| b.1).collect::<Vec<_>>());
        for (i, b) in bs.iter().enumerate() { u.button(f, rr[i], b.0, b.1, Variant::Default); }
        let r = row(3);
        let rr = button_row(r, &["Make custom", "Strike down", "Raise from the dead", "Close"]);
        u.button(f, rr[0], "custom", "Make custom", Variant::Primary);
        u.button(f, rr[1], "kill", "Strike down", Variant::Error);
        u.button(f, rr[2], "raise", "Raise from the dead", Variant::Warning);
        u.button(f, rr[3], "close", "Close", Variant::Default);
    }
}

/// A row of a tall form: its height, and what draws it.
type FormRow<'a> = (u16, Box<dyn FnMut(&mut Frame, Rect, &mut Ui) + 'a>);

/// A tall form in a modal (god mode, the seat screen): rows of controls, each drawn only when wholly in view, kept
/// scrolled so the focused control shows, with a bar on the right when it scrolls. `ids` names each row's controls in
/// Tab order, one entry a row, so Tab reaches a control scrolled out of view.
#[allow(clippy::too_many_arguments)]
fn scroll_form(f: &mut Frame, outer: Rect, inner: Rect, rows: Vec<FormRow>, ids: &[&[&str]], scroll: &mut u16, u: &mut Ui, color: Color) {
    let bottom = (inner.y + inner.height) as i32;
    let heights: Vec<i32> = rows.iter().map(|(h, _)| *h as i32).collect();
    let total: i32 = heights.iter().map(|h| h + 1).sum();
    let max = (total - inner.height as i32).max(0);
    if let Some(ri) = ids.iter().position(|ids| ids.contains(&u.focus.as_str())).filter(|&ri| ri < heights.len()) {
        let top: i32 = heights[..ri].iter().map(|h| h + 1).sum();
        let s = *scroll as i32;
        if top < s { *scroll = top as u16; }
        if top + heights[ri] > s + inner.height as i32 { *scroll = (top + heights[ri] - inner.height as i32).clamp(0, max) as u16; }
    }
    if *scroll as i32 > max { *scroll = max as u16; }
    let mut y = inner.y as i32 - *scroll as i32;
    for (h, mut draw) in rows {
        let h = h as i32;
        if y >= inner.y as i32 && y + h <= bottom { draw(f, Rect { x: inner.x, y: y as u16, width: inner.width, height: h as u16 }, u); }
        y += h + 1;
    }
    u.order = ids.iter().flat_map(|ids| ids.iter().map(|x| x.to_string())).collect();
    let max = max as u16;
    if max > 0 && inner.height > 0 {
        let buf = f.buffer_mut();
        let x = outer.x + outer.width - 3;
        for yy in 0..inner.height { buf[(x, inner.y + yy)].set_symbol("│").set_style(Style::default().fg(Color::Rgb(70, 70, 70)).bg(SURFACE)); }
        let pos = inner.y + (*scroll as u32 * (inner.height as u32 - 1) / max as u32) as u16;
        buf[(x, pos)].set_symbol("█").set_style(Style::default().fg(color).bg(SURFACE));
    }
}

/// Opposites cancel, and four personality traits at most.
fn tidy_personality(s: &mut Select) {
    let mut kept: Vec<usize> = vec![];
    for i in 0..s.opts.len() {
        if !s.checked[i] { continue; }
        let opp = PERSONALITY.iter().position(|p| *p == s.opts[i].1).map(|j| PERSONALITY[j ^ 1]);
        if kept.iter().any(|&k| opp.is_some_and(|o| o == s.opts[k].1)) || kept.len() >= 4 { s.checked[i] = false; continue; }
        kept.push(i);
    }
}

/// The letters as lines: a mark in the colour of its weight, the year, the kind, the text.
fn letter_lines(letters: &[Letter]) -> Vec<Line<'static>> {
    letters.iter().map(|l| {
        let stop = l.weight == Weight::Stop;
        Line::from(vec![Span::styled("● ", Style::default().fg(if stop { ERROR } else { ACCENT })), Span::styled(format!("{:>4}  ", l.year), Style::default().fg(MUTED)),
                        Span::styled(format!("[{}] ", l.kind), Style::default().fg(cat_color(l.kind))),
                        Span::styled(l.text.clone(), if stop { Style::default().fg(TEXT).add_modifier(Modifier::BOLD) } else { Style::default().fg(TEXT) })])
    }).collect()
}

pub(crate) fn status_line(st: &State) -> String {
    let towns = st.towns.iter().filter(|t| t.alive).count();
    let pop: f64 = st.towns.iter().filter(|t| t.alive).map(|t| t.pop).sum();
    let realms = st.realms.iter().filter(|k| !k.extinct).count();
    let living = st.living.iter().filter(|&&c| st.chars[c].alive).count();
    let heroes = st.living.iter().filter(|&&c| st.chars[c].alive && st.chars[c].hero).count();
    let monsters = st.monsters.iter().filter(|m| m.alive).count();
    let cal = st.monsters.iter().filter(|m| m.alive && m.kind == "calamity").count();
    let tracked = st.chars.iter().filter(|c| c.tracked).count();
    format!("Population {pop:.0} in {towns} towns   Realms {realms}   Wars {}   Notables {living}   Heroes {heroes}   Monsters {monsters} (calamities {cal})   Tracked {tracked}", st.wars.len())
}

fn people_list(st: &State, query: &str) -> Vec<(usize, String)> {
    let q = query.to_lowercase();
    let dead = q.starts_with("dead:");
    let q = q.trim_start_matches("dead:").trim().to_string();
    let mut ids: Vec<usize> = if dead { (0..st.chars.len()).collect() } else { st.living.iter().copied().filter(|&c| st.chars[c].alive).collect() };
    if !q.is_empty() { ids.retain(|&c| crate::sheet::full_name(st, c).to_lowercase().contains(&q) || q.parse::<usize>().ok() == Some(c)); }
    let score = |c: usize| { let ch = &st.chars[c]; ch.renown + if ch.tracked { 5000.0 } else { 0.0 } + if ch.ruled.is_some_and(|r| r.2.is_none()) { 3000.0 } else { 0.0 } };
    ids.sort_by(|&a, &b| score(b).total_cmp(&score(a)));
    ids.truncate(60);
    ids.into_iter().map(|c| {
        let ch = &st.chars[c];
        let tag = if ch.tracked { " ★" } else { "" };
        let ruler = if ch.ruled.is_some_and(|r| r.2.is_none()) { " ♛" } else { "" };
        (c, format!("{}{ruler}{tag}  ({}, {}, lv {}, #{c})", crate::sheet::full_name(st, c), PEOPLES[ch.people],
                    if ch.alive { ch.age(st.year).to_string() } else { format!("died {}", ch.died.unwrap_or(0)) }, ch.level))
    }).collect()
}

/// The Guild tab gives its first row to the guilds' minds only when it has at least this many rows.
const GUILD_LINE_ROWS: u16 = 10;

/// The guilds' minds in one line for the Guild tab: the deed each people's guild rates highest for its living
/// heroes, by the deed's short name, or "nothing yet" for a guild that still rates every deed alike.
fn guild_minds_line(st: &State) -> String {
    let each: Vec<String> = st.hero_guilds.iter().enumerate().filter_map(|(p, g)| {
        let e = st.explain(world::explain::MindOf::Guild(p))?;
        let (top, last) = (e.leanings.first()?, e.leanings.last()?);
        Some(format!("{}: {}", PEOPLES[g.people.min(3)], if top.strength > last.strength { top.name } else { "nothing yet" }))
    }).collect();
    format!("What each guild's mind rates highest for its heroes today: {}. The Minds tab tells why.", each.join(" · "))
}

/// The most finds the finder lists; it says how many there were in all.
const FOUND: usize = 200;

/// The Tracked tab's list: the houses followed, then the lives tracked that are not already a head of one of them
/// (the living first). Each row says what it is and where it stands.
fn tracked_rows(st: &State, follows: &[news::Follow]) -> Vec<(Kept, String)> {
    let mut out = vec![];
    let in_house: std::collections::HashSet<usize> = follows.iter().flat_map(|f| f.heads.iter().map(|h| h.0)).collect();
    for f in follows {
        let head = if f.head == world::people::NONE { "the line has ended".to_string() } else { format!("head: {}", crate::sheet::full_name(st, f.head)) };
        out.push((Kept::House(f.house), format!("⌂ {}  ({head}; since {})", news::house_name(st, f.house), f.since)));
    }
    let mut lives: Vec<usize> = st.chars.iter().filter(|c| c.tracked && !in_house.contains(&c.id)).map(|c| c.id).collect();
    lives.sort_by_key(|&c| (!st.chars[c].alive, c));
    for c in lives {
        let ch = &st.chars[c];
        let state = if ch.alive { format!("aged {}", ch.age(st.year)) } else { format!("died {}", ch.died.unwrap_or(0)) };
        out.push((Kept::Life(c), format!("★ {}  ({state})", crate::sheet::full_name(st, c))));
    }
    out
}

/// A journal's lines, as the Tracked tab shows them.
fn journal_lines(st: &State, c: usize, out: &mut Vec<Line<'static>>) {
    let Some(ch) = st.chars.get(c) else { out.push(Line::from(Span::styled("  Their life has passed out of the world's memory.", Style::default().fg(MUTED)))); return };
    let fate = if ch.alive { format!(", aged {}", ch.age(st.year)) } else { format!(" (died {}: {})", ch.died.unwrap_or(0), ch.cause.clone().unwrap_or_default()) };
    out.push(Line::from(Span::styled(format!("{}{fate}", crate::sheet::full_name(st, c)), Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD))));
    for (y, cat, t) in &ch.journal {
        out.push(Line::from(vec![Span::styled(format!("{y:>5}  "), Style::default().fg(MUTED)), Span::styled(format!("[{cat}] "), Style::default().fg(cat_color(cat))), Span::styled(t.replace("**", ""), Style::default().fg(TEXT))]));
    }
}

/// One life, as followed.
fn life_lines(st: &State, c: usize) -> Vec<Line<'static>> {
    let mut out = vec![];
    journal_lines(st, c, &mut out);
    out
}

/// A house's saga: who heads it, the reigns of its blood oldest first, then each head followed in turn, with the
/// letter that brought them in and their life as it was followed.
fn saga_lines(st: &State, f: &news::Follow) -> Vec<Line<'static>> {
    let head_style = Style::default().fg(ACCENT).add_modifier(Modifier::BOLD);
    let mut out = vec![Line::from(Span::styled(news::capital(&format!("{}, followed since year {}", news::house_name(st, f.house), f.since)), Style::default().fg(MAGENTA).add_modifier(Modifier::BOLD)))];
    out.push(Line::from(if f.head == world::people::NONE { "No one of the house is left living: the line has ended.".to_string() }
                        else { format!("Its head now: {}, aged {}.", crate::sheet::full_name(st, f.head), st.chars[f.head].age(st.year)) }));
    let mut reigns: Vec<(i64, Option<i64>, usize, usize)> = vec![];
    for (k, r) in st.realms.iter().enumerate() {
        for g in &r.reigns { if st.chars.get(g.id).is_some_and(|c| c.house == f.house) { reigns.push((g.start, g.end, g.id, k)); } }
    }
    reigns.sort_by_key(|g| (g.0, g.2));
    if !reigns.is_empty() {
        out.push(Line::from(""));
        out.push(Line::from(Span::styled(format!("REIGNS OF ITS BLOOD ({}, oldest first)", reigns.len()), head_style)));
        for (a, b, c, k) in reigns {
            let years = match b { Some(e) => format!("{a} to {e}"), None => format!("{a} to now") };
            out.push(Line::from(vec![Span::styled(format!("  {years:<14}"), Style::default().fg(MUTED)), Span::styled(crate::sheet::full_name(st, c), Style::default().fg(TEXT)),
                                     Span::styled("  of ", Style::default().fg(MUTED)), Span::styled(st.realms[k].name.clone(), Style::default().fg(TEXT))]));
        }
    }
    out.push(Line::from(""));
    out.push(Line::from(Span::styled(format!("THE HEADS YOU HAVE FOLLOWED ({})", f.heads.iter().filter(|h| h.0 != world::people::NONE).count()), head_style)));
    for (c, y, letter) in &f.heads {
        out.push(Line::from(""));
        out.push(Line::from(vec![Span::styled("● ", Style::default().fg(ERROR)), Span::styled(format!("{y:>4}  "), Style::default().fg(MUTED)),
                                 Span::styled(letter.clone(), Style::default().fg(TEXT).add_modifier(Modifier::BOLD))]));
        if *c != world::people::NONE { journal_lines(st, *c, &mut out); }
    }
    out
}

/// The last `n` characters of a line of blocks (the newest years).
fn tail(s: &str, n: usize) -> String { let len = s.chars().count(); s.chars().skip(len.saturating_sub(n)).collect() }

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    /// From no window at all to a large one, by way of the default 80 x 24 and the sizes either side of each limit.
    const WINDOWS: [(u16, u16); 12] = [(0, 0), (1, 1), (20, 5), (52, 10), (71, 30), (72, 19), (72, 20), (80, 24), (80, 29), (100, 30), (160, 48), (200, 60)];

    fn draw_at(app: &mut App, w: u16, h: u16) {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        t.draw(|f| app.draw(f)).unwrap();
    }

    /// The home screen used to end the game in any window under 30 rows.
    #[test]
    fn the_home_screen_draws_at_any_size() {
        let mut app = App::new();
        for (w, h) in WINDOWS { draw_at(&mut app, w, h); }
        app.modal = Modal::NewWorld;
        for (w, h) in WINDOWS { draw_at(&mut app, w, h); }
    }

    /// Every tab, god mode and the editor, at every size: none may index outside the screen.
    #[test]
    fn every_world_screen_draws_at_any_size() {
        let dir = std::env::temp_dir().join(format!("ageforge-draw-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let s = Session::create(&dir, "draw", 3, 240, 135).unwrap();
        let mut app = App::new();
        app.enter_world(s);
        for (w, h) in WINDOWS {
            for t in 0..TABS.len() { app.set_tab(t); draw_at(&mut app, w, h); }
            app.open_god();
            draw_at(&mut app, w, h);
            app.open_edit(0);
            draw_at(&mut app, w, h);
            app.modal = Modal::Confirm;
            draw_at(&mut app, w, h);
            app.modal = Modal::None;
            // the finder, empty and with a query, over a world that has had no years
            app.open_find();
            draw_at(&mut app, w, h);
            for c in "an".chars() { press(&mut app, KeyCode::Char(c)); }
            draw_at(&mut app, w, h);
            app.modal = Modal::None;
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A tab opened while years run is filled in during the run, not after it. The years thread used to take the
    /// world back the moment it let go, so the screen's try_lock never landed.
    ///
    /// The hand-over is measured in years of the run, not in seconds, so the speed of the machine does not enter into
    /// it: once a screen has asked for the world (`want_view`), the tab must be rebuilt within `YEARS_TO_WAIT` years,
    /// and that must happen twice. With the hand-over working it takes one or two years. With it broken the tab is
    /// rebuilt only when a draw happens to fall on a save, hundreds of years after it asked. A rebuild that lands
    /// before the years thread has first taken the world shows year 0 and is not counted. The run is far longer than
    /// the test needs and is stopped at the second hand-over, so a slow or busy machine makes this test slower, never
    /// red; `LIMIT` is there only so that a world that is never handed over fails here instead of hanging.
    #[test]
    fn a_tab_fills_in_while_years_run() {
        const LIMIT: Duration = Duration::from_secs(60);
        const YEARS_TO_WAIT: i64 = 25;
        const HAND_OVERS: usize = 2;
        let dir = std::env::temp_dir().join(format!("ageforge-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let s = Session::create(&dir, "live", 5, 240, 135).unwrap();
        let mut app = App::new();
        app.enter_world(s.clone());
        app.set_tab(5);
        s.advance(100_000, false);
        let t0 = Instant::now();
        let (mut asked, mut waits): (Option<i64>, Vec<i64>) = (None, vec![]);
        while waits.len() < HAND_OVERS && s.running.load(Ordering::SeqCst) && t0.elapsed() < LIMIT {
            let before = app.views.built[5];
            draw_at(&mut app, 100, 30);
            let now = s.year_now.load(Ordering::SeqCst);
            // the stamp of a built tab is its year times a million, plus the acts of the gods so far
            if app.views.built[5] != before && app.views.built[5] >= 1_000_000 { waits.push(now - asked.take().unwrap_or(now)); }
            else if asked.is_none() && s.want_view.load(Ordering::SeqCst) { asked = Some(now); }
            std::thread::sleep(Duration::from_millis(5));
        }
        let ran_out = !s.running.load(Ordering::SeqCst);
        s.stop.store(true, Ordering::SeqCst);
        while s.running.load(Ordering::SeqCst) { std::thread::sleep(Duration::from_millis(20)); }
        let reached = s.year_now.load(Ordering::SeqCst);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!ran_out, "the run ended at year {reached} before the Wars tab was handed the world {HAND_OVERS} times");
        assert_eq!(waits.len(), HAND_OVERS, "the Wars tab was rebuilt {} time(s) during {reached} years of a run ({:.0} s)", waits.len(), t0.elapsed().as_secs_f64());
        assert!(waits.iter().all(|&w| w <= YEARS_TO_WAIT), "the Wars tab waited {waits:?} years for the world after asking; the years thread is to hand it over within {YEARS_TO_WAIT}");
    }

    /// The People list gives the dead the year they died, not an age that kept counting after it.
    #[test]
    fn the_dead_do_not_age_in_the_people_list() {
        let dir = std::env::temp_dir().join(format!("ageforge-dead-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let s = Session::create(&dir, "dead", 3, 96, 54).unwrap();
        s.advance(30, false);
        while s.running.load(Ordering::SeqCst) { std::thread::sleep(Duration::from_millis(20)); }
        let st = s.world.lock().unwrap();
        let (dead, line) = people_list(&st, "dead:").into_iter().find(|(c, _)| !st.chars[*c].alive).expect("no dead in the dead: list");
        assert!(line.contains(&format!("died {}", st.chars[dead].died.unwrap_or(0))), "{line}");
        drop(st);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Arriving on a tab never leaves the focus on a time button.
    #[test]
    fn no_tab_parks_the_focus_on_a_time_button() {
        let mut app = App::new();
        for t in 0..TABS.len() { app.set_tab(t); assert!(!app.ui.focus.starts_with("fwd"), "tab {t} focuses {}", app.ui.focus); }
    }

    fn press(app: &mut App, code: KeyCode) { app.key(KeyEvent::new(code, KeyModifiers::NONE)); }

    fn screen(app: &mut App, w: u16, h: u16) -> String {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        t.draw(|f| app.draw(f)).unwrap();
        let buf = t.backend().buffer().clone();
        (0..h).map(|y| (0..w).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>() + "\n").collect()
    }

    /// A small world with some history in it, open on its Realms tab.
    fn grown(tag: &str, years: i64) -> (std::path::PathBuf, Arc<Session>, App) {
        let dir = std::env::temp_dir().join(format!("ageforge-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let s = Session::create(&dir, tag, 3, 240, 135).unwrap();
        s.advance(years, false);
        while s.running.load(Ordering::SeqCst) { std::thread::sleep(Duration::from_millis(20)); }
        let mut app = App::new();
        app.enter_world(s.clone());
        draw_at(&mut app, 80, 24);
        app.toasts.clear();
        app.modal = Modal::None; // a run of ten years or more ends on the desk's digest: closed, as Esc would
        (dir, s, app)
    }

    /// The first line of the open page at or after `from` that holds a door of the kind asked for.
    /// The Agents tab, the seat screen (new and editing) and the orders screen draw at every size, and the tab's keys
    /// open them: a seats a program or the player, e edits the seat picked, o opens its person's orders.
    #[test]
    fn the_agents_tab_and_its_screens_draw_at_any_size() {
        let (dir, s, mut app) = grown("seats", 12);
        let mut me = crate::agents::Spec::program("Me", "", "Rule well.\nFeed the poor.");
        me.kind = crate::agents::Kind::Keyboard;
        let c = crate::agents::seat(&s, me, crate::agents::Pick::Living, &mut app.dice).unwrap();
        let id = lk(&s.table.seats)[0].id;
        for (w, h) in WINDOWS {
            app.set_tab(agents_tab::AGENTS);
            draw_at(&mut app, w, h);
            app.open_seat(None);
            draw_at(&mut app, w, h);
            app.open_seat(Some(id));
            draw_at(&mut app, w, h);
            app.open_orders(c);
            draw_at(&mut app, w, h);
            app.modal = Modal::None;
        }
        app.set_tab(agents_tab::AGENTS);
        draw_at(&mut app, 160, 48);
        assert!(screen(&mut app, 160, 48).contains("you, at the keyboard"), "the seat is not on the tab");
        // the Live tab follows the played without being asked, at every size
        for (w, h) in WINDOWS { app.set_tab(agents_tab::LIVE); draw_at(&mut app, w, h); }
        app.set_tab(agents_tab::LIVE);
        draw_at(&mut app, 160, 48);
        draw_at(&mut app, 160, 48);
        let live = screen(&mut app, 160, 48);
        assert!(live.contains("THE SEAT") && live.contains("THEIR LIFE"), "the Live tab does not follow the played: {live}");
        app.set_tab(agents_tab::AGENTS);
        press(&mut app, KeyCode::Char('a'));
        assert!(matches!(app.modal, Modal::Seat(None)), "a did not open the seat screen");
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('e'));
        assert!(matches!(app.modal, Modal::Seat(Some(x)) if x == id), "e did not open the seat to edit");
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('o'));
        assert!(matches!(app.modal, Modal::Orders(x) if x == c), "o did not open the orders");
        // a line in the journal, given from the screen, is an order in the record
        app.mui.set_input("in:ojournal", "Written at the keyboard.");
        app.orders_pressed(c, Act::Pressed("oj".into()));
        assert_eq!(lk(&s.meta)["ops"].as_array().unwrap().last().unwrap()[1], "journal");
        // the prompt box keeps its lines
        app.open_seat(None);
        app.mui.focus = "ta:sprompt".into();
        for k in [KeyCode::Char('a'), KeyCode::Enter, KeyCode::Char('b')] { press(&mut app, k); }
        assert_eq!(app.mui.input("ta:sprompt"), "a\nb");
        app.modal = Modal::None;
        drop(app);
        drop(s);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn line_with(app: &App, from: usize, want: fn(&Ref) -> bool) -> usize {
        let page = &app.page.as_ref().expect("no page is built").1;
        (from..page.lines.len()).find(|&n| page.lines[n].iter().any(|s| s.link.is_some_and(|k| page.doors[k].iter().any(want)))).expect("the page has no such door")
    }

    /// Every page, and the list of namesakes, at every size: none may index outside the screen.
    #[test]
    fn every_page_draws_at_any_size() {
        let (dir, s, mut app) = grown("pages", 40);
        let (realm, house, town, person) = { let st = s.world.lock().unwrap(); let k = (0..st.realms.len()).find(|&k| !st.realms[k].extinct).unwrap(); (k, st.realms[k].house, st.capital_of(k), st.realms[k].ruler) };
        for to in [Ref::Realm(realm), Ref::House(house), Ref::Town(town), Ref::Person(person)] {
            app.set_tab(0);
            app.open(to);
            for (w, h) in WINDOWS { draw_at(&mut app, w, h); }
            assert!(app.page.as_ref().is_some_and(|p| p.1.of == to && p.1.lines.len() > 3), "{to:?} has no page");
            // walked to its last line and back to its first, at the smallest and the default window
            for (w, h) in [(72, 20), (80, 24)] { press(&mut app, KeyCode::End); draw_at(&mut app, w, h); press(&mut app, KeyCode::Home); draw_at(&mut app, w, h); }
        }
        app.open_from(vec![Ref::Realm(realm), Ref::Town(town), Ref::Person(person)]);
        assert!(matches!(app.modal, Modal::Pick(_)));
        for (w, h) in WINDOWS { draw_at(&mut app, w, h); }
        // every tab's lines and rows are walked from either end, at every size
        app.modal = Modal::None;
        for t in 0..TABS.len() {
            app.set_tab(t);
            for (w, h) in WINDOWS { draw_at(&mut app, w, h); press(&mut app, KeyCode::Home); draw_at(&mut app, w, h); press(&mut app, KeyCode::End); draw_at(&mut app, w, h); }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Open a door, follow a link, come back with Esc: each step lands where it should, and the last Esc hands the
    /// tab back as it was.
    #[test]
    fn a_door_opens_a_link_is_followed_and_esc_comes_back() {
        let (dir, _s, mut app) = grown("doors", 40);
        assert_eq!(app.ui.focus, "realms");
        press(&mut app, KeyCode::Down);
        let realm: usize = app.views.realms[1][0].parse().unwrap();
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.trail.len(), 1);
        let text = screen(&mut app, 80, 24);
        assert_eq!(app.page.as_ref().map(|p| p.1.of), Some(Ref::Realm(realm)));
        assert!(text.contains("Realms › ") && text.contains("Ruler") && text.contains("esc back"), "{text}");
        // down to the ruler's line and through it
        let line = line_with(&app, 0, |r| matches!(r, Ref::Person(_)));
        for _ in 0..line { press(&mut app, KeyCode::Down); }
        draw_at(&mut app, 80, 24);
        press(&mut app, KeyCode::Enter);
        draw_at(&mut app, 80, 24);
        assert_eq!(app.trail.len(), 2);
        assert!(matches!(app.page.as_ref().map(|p| p.1.of), Some(Ref::Person(_))));
        assert_eq!(app.ui.cursor_of("page"), 0);
        // and on to that person's house, three pages deep
        let house = line_with(&app, 0, |r| matches!(r, Ref::House(_)));
        for _ in 0..house { press(&mut app, KeyCode::Down); }
        draw_at(&mut app, 80, 24);
        press(&mut app, KeyCode::Enter);
        let text = screen(&mut app, 80, 24);
        assert_eq!(app.trail.len(), 3);
        assert!(matches!(app.page.as_ref().map(|p| p.1.of), Some(Ref::House(_))), "{text}");
        // back, one page at a time, to the line each was left on
        press(&mut app, KeyCode::Esc);
        draw_at(&mut app, 80, 24);
        assert_eq!((app.trail.len(), app.ui.cursor_of("page")), (2, house));
        press(&mut app, KeyCode::Backspace);
        draw_at(&mut app, 80, 24);
        assert_eq!((app.trail.len(), app.ui.cursor_of("page")), (1, line));
        assert_eq!(app.page.as_ref().map(|p| p.1.of), Some(Ref::Realm(realm)));
        press(&mut app, KeyCode::Esc);
        draw_at(&mut app, 80, 24);
        assert!(app.trail.is_empty() && app.page.is_none());
        assert_eq!((app.ui.focus.as_str(), app.ui.cursor_of("realms")), ("realms", 1));
        // an arrow to another tab closes the pages
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Right);
        assert!(app.trail.is_empty() && app.tab == 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A click on a name goes through it; a click on a row picks it and a second opens it.
    #[test]
    fn a_click_opens_a_door() {
        use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
        let (dir, _s, mut app) = grown("click", 40);
        let click = |app: &mut App, x: u16, y: u16| { app.mouse(MouseEvent { kind: MouseEventKind::Down(MouseButton::Left), column: x, row: y, modifiers: KeyModifiers::NONE }); draw_at(app, 80, 24); };
        // the third row of the Realms table (the header is the body's first row)
        click(&mut app, 10, 8 + 3);
        assert!(app.trail.is_empty());
        assert_eq!(app.ui.cursor_of("realms"), 2);
        click(&mut app, 10, 8 + 3);
        assert_eq!(app.trail.len(), 1);
        let (r, _) = app.ui.hits.iter().find(|(_, id)| id.starts_with("door:")).cloned().expect("the page shows no door");
        click(&mut app, r.x, r.y);
        assert_eq!(app.trail.len(), 2, "a click on a door did not go through it");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The chronicle travels: a year typed into its box, a decade with a bracket, and Enter on a line opens what it names.
    #[test]
    fn the_chronicle_goes_to_a_year_and_opens_what_a_line_names() {
        let (dir, s, mut app) = grown("travel", 60);
        app.set_tab(1);
        draw_at(&mut app, 80, 24);
        let year_at = |app: &App| { let ev = crate::session::lk(&s.events); ev[app.views.chron_picked[app.ui.cursor_of("chron")]].year };
        assert_eq!(app.ui.cursor_of("chron"), app.views.chron_picked.len() - 1, "the chronicle does not open on its newest entry");
        for c in "year:20".chars() { press(&mut app, KeyCode::Char(c)); }
        draw_at(&mut app, 80, 24);
        assert_eq!(year_at(&app), 20);
        app.ui.focus = "chron".into();
        press(&mut app, KeyCode::Char(']'));
        draw_at(&mut app, 80, 24);
        assert_eq!(year_at(&app), 30);
        press(&mut app, KeyCode::Char('['));
        press(&mut app, KeyCode::Char('['));
        draw_at(&mut app, 80, 24);
        draw_at(&mut app, 80, 24);
        assert!(year_at(&app) <= 20);
        // year 0 crowns the first rulers: the line names a person, a house and a realm
        press(&mut app, KeyCode::Home);
        draw_at(&mut app, 80, 24);
        assert!(app.doors_here("chron").len() >= 2, "the first line of the chronicle names nobody");
        press(&mut app, KeyCode::Enter);
        draw_at(&mut app, 80, 24);
        let Modal::Pick(cands) = &app.modal else { panic!("a line that names several did not offer a list") };
        let first = cands[0];
        press(&mut app, KeyCode::Enter);
        draw_at(&mut app, 80, 24);
        assert_eq!(app.trail.last().map(|c| c.to), Some(first));
        press(&mut app, KeyCode::Esc);
        assert!(app.trail.is_empty() && app.ui.focus == "chron");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Every page of a grown world: no door leads to something the world does not hold, and none is empty.
    #[test]
    fn no_page_holds_a_door_to_nowhere() {
        let (dir, s, app) = grown("sound", 80);
        let st = s.world.lock().unwrap();
        let names = &app.names.as_ref().unwrap().1;
        let ev = crate::session::lk(&s.events);
        let mut all: Vec<Ref> = (0..st.realms.len()).map(Ref::Realm).chain(st.houses.ids().map(Ref::House)).collect();
        all.extend((0..st.towns.len()).step_by(7).map(Ref::Town));
        all.extend(st.living.iter().copied().take(150).map(Ref::Person));
        all.extend((0..st.chars.len()).step_by(97).map(Ref::Person));
        let t0 = Instant::now();
        for &to in &all {
            let page = pages::build(&st, &s.follows(), to, &ev, names);
            assert!(page.lines.len() >= 3 && !page.title.is_empty(), "{to:?} has an empty page");
            for d in &page.doors { assert!(!d.is_empty() && d.iter().all(|&r| pages::exists(&st, r)), "{to:?} holds a door to nowhere: {d:?}"); }
            for l in &page.lines { for seg in l { assert!(seg.link.is_none_or(|k| k < page.doors.len())); } }
        }
        assert!(t0.elapsed() < Duration::from_millis(40) * all.len() as u32, "{} pages took {:?}", all.len(), t0.elapsed());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The news desk, what stops time, and the card of a world being opened, at every size; a letter opens what it
    /// names; a reopened world starts on its last run; Esc calls an opening off.
    #[test]
    fn the_news_desk_and_the_opening_card_draw_at_any_size() {
        let (dir, s, mut app) = grown("desk", 60);
        assert!(!lk(&s.desk).letters.is_empty(), "sixty years left no letter");
        assert!(lk(&s.desk).digest.as_ref().is_some_and(|d| (d.from, d.to) == (0, 60)));
        for stops in [false, true] { app.open_news(stops); for (w, h) in WINDOWS { draw_at(&mut app, w, h); } app.modal = Modal::None; }
        press(&mut app, KeyCode::Char('l'));
        assert!(matches!(app.modal, Modal::News));
        let text = screen(&mut app, 80, 24);
        assert!(text.contains("The news desk") && text.contains("Years 0 to 60"), "{text}");
        let mut opened = false;
        let letters = lk(&s.desk).letters.len();
        for _ in 0..letters {
            draw_at(&mut app, 80, 24);
            if !app.doors_here("letters").is_empty() { press(&mut app, KeyCode::Enter); opened = true; break; }
            press(&mut app, KeyCode::Down);
        }
        assert!(opened && (matches!(app.modal, Modal::Pick(_)) || app.trail.len() == 1), "no letter opened a page");
        app.modal = Modal::None;
        // what stops time is kept with the world
        app.open_news(true);
        draw_at(&mut app, 80, 24);
        press(&mut app, KeyCode::Char(' '));
        press(&mut app, KeyCode::Enter);
        assert!(!lk(&s.desk).watch.followed(), "unticking the first line of the checklist changed nothing");
        app.modal = Modal::None;
        // closed and opened again from the home screen: the card counts the years, then the desk tells the last run
        app.leave_world();
        drop(s);
        let meta: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("meta.json")).unwrap()).unwrap();
        assert_eq!(meta["watch"].as_array().map(|a| a.len()), Some(news::Watch::default().on.len() - 1));
        let reopen = |app: &mut App| { app.worlds = vec![(dir.clone(), meta.clone())]; app.ui.cursor.insert("worlds".into(), 0); app.home_act(Act::Pressed("load".into())); assert!(app.opening.is_some()); };
        reopen(&mut app);
        for (w, h) in WINDOWS { draw_at(&mut app, w, h); }
        assert!(screen(&mut app, 80, 24).contains("Opening desk"));
        let t0 = Instant::now();
        while app.s.is_none() && t0.elapsed() < Duration::from_secs(120) { app.poll_opening(); draw_at(&mut app, 80, 24); }
        assert!(app.s.is_some(), "the world did not open");
        assert!(matches!(app.modal, Modal::News), "a reopened world does not start on its last run");
        let text = screen(&mut app, 80, 24);
        assert!(text.contains("Last time: years 0 to 60"), "{text}");
        app.modal = Modal::None;
        app.leave_world();
        // and called off with Esc: no world is entered, and the home screen says so (without its snapshot, so the
        // world has a replay to call off)
        let _ = std::fs::remove_file(dir.join(crate::session::SNAPSHOT));
        reopen(&mut app);
        press(&mut app, KeyCode::Esc);
        let t0 = Instant::now();
        while app.opening.is_some() && t0.elapsed() < Duration::from_secs(120) { app.poll_opening(); draw_at(&mut app, 80, 24); }
        assert!(app.s.is_none() && app.toasts.iter().any(|t| t.text.contains("cancelled")), "Esc did not call the opening off");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Space starts a watched run and Space stops it; on a button Space still presses the button.
    #[test]
    fn space_watches_and_space_stops() {
        let (dir, s, mut app) = grown("space", 3);
        press(&mut app, KeyCode::Char(' '));
        assert!(s.running.load(Ordering::SeqCst) && s.watching.load(Ordering::SeqCst), "Space did not start a watched run");
        let t0 = Instant::now();
        while s.running.load(Ordering::SeqCst) && s.year_now.load(Ordering::SeqCst) < 8 && t0.elapsed() < Duration::from_secs(60) { draw_at(&mut app, 80, 24); }
        for (w, h) in WINDOWS { draw_at(&mut app, w, h); }
        // (a run that has already stopped for the news is not started again: its digest is up, and takes the key)
        draw_at(&mut app, 80, 24);
        if s.running.load(Ordering::SeqCst) { press(&mut app, KeyCode::Char(' ')); }
        let t0 = Instant::now();
        while s.running.load(Ordering::SeqCst) && t0.elapsed() < Duration::from_secs(60) { draw_at(&mut app, 80, 24); }
        assert!(!s.running.load(Ordering::SeqCst), "Space did not stop the watched run");
        draw_at(&mut app, 80, 24);
        let year = s.year_now.load(Ordering::SeqCst);
        assert!(year > 3 && lk(&s.desk).digest.as_ref().is_some_and(|d| (d.from, d.to) == (3, year)));
        app.modal = Modal::None;
        app.ui.focus = "close".into();
        press(&mut app, KeyCode::Char(' '));
        assert!(app.s.is_none(), "Space on the Close button did not press it");
        let _ = std::fs::remove_dir_all(&dir);
    }

    use crate::session::Event;

    /// What a search of the whole list finds: every event that passes, oldest first, by its place in the list.
    fn whole(ev: &[Event], cat: &str, major: bool, q: &str) -> Vec<usize> {
        ev.iter().enumerate().filter(|(_, e)| (cat == "all" || e.cat == cat) && (!major || e.major) && (q.is_empty() || e.text.to_lowercase().contains(q))).map(|(i, _)| i).collect()
    }

    /// The Trade tab of a grown world lists every good, narrows to the one chosen, and its rows are doors; a town's
    /// page has its market and a realm's its trade.
    #[test]
    fn the_trade_tab_lists_the_goods_and_its_rows_are_doors() {
        let (dir, s, mut app) = grown("trade", 40);
        app.set_tab(TABS.iter().position(|&t| t == "Trade").unwrap());
        let text = screen(&mut app, 160, 48);
        assert_eq!(app.ui.focus, "tgoods");
        assert_eq!(app.views.tgoods.len(), world::goods::G, "{text}");
        assert!(text.contains("grain") && text.contains("markets") && text.contains("Chief export"), "{text}");
        assert!(!app.views.tlanes.is_empty() && !app.views.trealms.is_empty(), "nothing was sold in forty years\n{text}");
        // one good: a row a market, and the map marks its sellers
        let salt = world::goods::SALT;
        let at = app.ui.selects["trade-good"].opts.iter().position(|o| o.1 == json!(salt)).unwrap();
        app.ui.selects.get_mut("trade-good").unwrap().sel = Some(at);
        app.world_act(Act::Changed("trade-good".into()));
        let text = screen(&mut app, 160, 48);
        let markets = s.world.lock().unwrap().trade.markets.iter().filter(|m| m.price.0[salt] > 0.0).count();
        assert!(markets > 0 && app.views.tgoods.len() == markets, "{markets} markets price salt and {} are listed\n{text}", app.views.tgoods.len());
        assert!(app.views.tlanes.iter().all(|r| r[3] == "salt"), "{:?}", app.views.tlanes);
        // a row names its town, its realm and the town it buys from: Enter offers them, and the town's page has its market
        press(&mut app, KeyCode::Enter);
        assert!(app.page.is_some() || matches!(app.modal, Modal::Pick(_)), "Enter on a market's row opened nothing");
        app.modal = Modal::None;
        let named = app.named_in_row(&app.views.tgoods, "tgoods");
        let Some(&Ref::Town(town)) = named.iter().find(|r| matches!(r, Ref::Town(_))) else { panic!("a market's row names no town: {named:?}") };
        app.set_tab(TABS.len() - 1);
        app.open(Ref::Town(town));
        draw_at(&mut app, 160, 48);
        let said = |app: &App| app.page.as_ref().map(|p| p.1.lines.iter().map(|l| l.iter().map(|s| s.text.as_str()).collect::<String>()).collect::<Vec<_>>().join("\n")).unwrap_or_default();
        assert!(said(&app).contains("MARKET"), "{}", said(&app));
        // a realm's trade is counted with the year's markets, so one founded later in the year has none until the
        // next, and one that ended since has no page section for it: the town's realm when it traded and stands,
        // else a standing realm that traded
        let realm = { let w = s.world.lock().unwrap();
                      let traded = |k: usize| w.realm_trade(k).is_some() && !w.realms[k].extinct;
                      let k = w.towns[town].realm;
                      if traded(k) { k } else { w.trade.realms.iter().map(|r| r.realm).find(|&k| traded(k)).expect("no standing realm traded in forty years") } };
        app.open(Ref::Realm(realm));
        draw_at(&mut app, 160, 48);
        assert!(said(&app).contains("TRADE"), "{}", said(&app));
        app.set_tab(8);
        let map = screen(&mut app, 160, 48);
        assert!(map.contains('$'), "no seller of salt is marked on the map\n{map}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The kept pick shows what a search of the whole list would, as events arrive and as the filter changes.
    #[test]
    fn the_chronicle_tab_keeps_up_with_a_whole_search() {
        let cats = ["war", "people", "magic", "god"];
        let words = ["A Dragon wakes", "the **harvest** fails", "Peace of Ÿr", "a child is born", "DRAGON tribute"];
        let mut ev: Vec<Event> = vec![];
        let mut v = Views::default();
        let filters = [("all", true, ""), ("all", false, ""), ("war", false, ""), ("all", false, "dragon"), ("magic", true, "peace of ÿ"), ("all", false, "zzz"), ("all", false, "dragon")];
        let mut n = 0u64;
        for round in 0..40 {
            let (cat, major, q) = filters[round % filters.len()];
            for step in 0..3 {
                // none, a few, or a great many new events between two frames
                let add = [0, 7, 900][(round + step) % 3];
                for _ in 0..add {
                    n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    let k = (n >> 33) as usize;
                    ev.push(Event { year: (ev.len() / 9) as i64, cat: cats[k % 4], major: k.is_multiple_of(5), text: format!("{} ({k})", words[k % 5]) });
                }
                v.chronicle(&ev, cat, major, q);
                assert_eq!(v.chron_picked, whole(&ev, cat, major, q), "round {round}, step {step}: {cat} {major} {q:?} over {} events", ev.len());
            }
        }
        // a list that became shorter (another world's) is searched whole
        ev.truncate(100);
        v.chronicle(&ev, "all", false, "dragon");
        assert_eq!(v.chron_picked, whole(&ev, "all", false, "dragon"));
    }

    /// The Guild tab names what each guild's mind favours, from the first year (when none has learnt anything) on.
    #[test]
    fn the_guild_tab_names_what_each_guild_favours() {
        let (s, i) = world::engine::seed_state(3);
        let mut st = State::new_world(120, 68, s, i);
        assert_eq!(guild_minds_line(&st), "What each guild's mind rates highest for its heroes today: Humans: nothing yet · Elves: nothing yet · Dwarves: nothing yet · Orcs: nothing yet. The Minds tab tells why.");
        st.run_years(150);
        let line = guild_minds_line(&st);
        for (p, people) in PEOPLES.iter().enumerate() {
            let top = st.explain(world::explain::MindOf::Guild(p)).unwrap().top().unwrap().name;
            assert!(world::heroes::DEEDS.contains(&top) && line.contains(&format!("{people}: {top}")), "{line}");
        }
    }

    /// The text of the open page, line by line.
    fn page_text(app: &App) -> Vec<String> {
        app.page.as_ref().map(|p| p.1.lines.iter().map(|l| l.iter().map(|s| s.text.as_str()).collect::<String>()).collect()).unwrap_or_default()
    }

    /// `f` on a house's page follows the house and on a person's page the life; the Tracked tab lists both on the left
    /// and tells the one picked on the right (the house's saga with its letters); every row opens its page; `f` on
    /// the list stops following; and it all draws at every size, a house whose line has ended included.
    #[test]
    fn a_house_is_followed_from_its_page_and_told_on_the_tracked_tab() {
        let (dir, s, mut app) = grown("follow", 40);
        let (h, other) = { let st = s.world.lock().unwrap();
                           let k = (0..st.realms.len()).find(|&k| !st.realms[k].extinct && st.chars[st.realms[k].ruler].house != world::people::NONE).unwrap();
                           let h = st.chars[st.realms[k].ruler].house;
                           (h, st.living.iter().copied().find(|&c| st.chars[c].alive && st.chars[c].house != h).unwrap()) };
        app.open(Ref::House(h));
        draw_at(&mut app, 80, 24);
        assert!(page_text(&app).iter().any(|l| l.starts_with("Press f to follow this house")), "{:#?}", page_text(&app));
        assert!(screen(&mut app, 80, 24).contains(" f  follow "), "the page's keys do not name f");
        press(&mut app, KeyCode::Char('f'));
        draw_at(&mut app, 80, 24);
        let head = s.follows().first().map(|f| f.head).expect("f on a house's page followed nothing");
        assert!(page_text(&app).iter().any(|l| l.starts_with("You follow this house")), "{:#?}", page_text(&app));
        assert!(lk(&s.world).chars[head].tracked);
        // and a life, from its own page
        app.open(Ref::Person(other));
        draw_at(&mut app, 80, 24);
        press(&mut app, KeyCode::Char('f'));
        assert!(lk(&s.world).chars[other].tracked, "f on a person's page did not follow them");
        // the head struck down: the saga has a succession to tell
        assert!(s.god("strike_down", serde_json::Map::from_iter([("c".to_string(), json!(head))])).is_ok());
        app.acts += 1;
        app.set_tab(7);
        assert_eq!(app.ui.focus, "tracked-list");
        let text = screen(&mut app, 120, 40);
        assert_eq!(app.views.tracked_rows.first().map(|r| r.0), Some(Kept::House(h)), "{:?}", app.views.tracked_rows);
        assert!(app.views.tracked_rows.iter().any(|r| r.0 == Kept::Life(other)), "{:?}", app.views.tracked_rows);
        assert!(!app.views.tracked_rows.iter().any(|r| r.0 == Kept::Life(head)), "a head of a house followed is listed twice");
        assert!(text.contains("THE HEADS YOU HAVE FOLLOWED (2)") || app.views.tracked.iter().any(|l| l.to_string().starts_with("THE HEADS YOU HAVE FOLLOWED (2)")), "{text}");
        assert!(app.views.tracked.iter().any(|l| l.to_string().contains("was struck down by the gods")), "the saga lacks the succession letter");
        for (w, hh) in WINDOWS { draw_at(&mut app, w, hh); press(&mut app, KeyCode::Home); draw_at(&mut app, w, hh); press(&mut app, KeyCode::End); draw_at(&mut app, w, hh); }
        // Tab goes from the list to the story and back
        app.set_tab(7);
        draw_at(&mut app, 80, 24);
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.ui.focus, "tracked");
        press(&mut app, KeyCode::BackTab);
        assert_eq!(app.ui.focus, "tracked-list");
        // every row is a door: the person's row opens their page, and Esc comes back to the list
        let row = app.views.tracked_rows.iter().position(|r| r.0 == Kept::Life(other)).unwrap();
        for _ in 0..row { press(&mut app, KeyCode::Down); }
        draw_at(&mut app, 80, 24);
        assert_eq!(app.views.tracked_pick, Some(Kept::Life(other)));
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.trail.last().map(|c| c.to), Some(Ref::Person(other)));
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.ui.focus, "tracked-list");
        press(&mut app, KeyCode::Home);
        draw_at(&mut app, 80, 24);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.trail.last().map(|c| c.to), Some(Ref::House(h)));
        press(&mut app, KeyCode::Esc);
        // a house with no one left living: its line has ended, and its page and saga still draw
        let members: Vec<usize> = { let st = lk(&s.world); st.living.iter().copied().filter(|&c| st.chars[c].alive && st.chars[c].house == h).collect() };
        for c in members { let _ = s.god("strike_down", serde_json::Map::from_iter([("c".to_string(), json!(c))])); }
        app.acts += 1;
        app.views.built = [-1; TABS.len()];
        assert_eq!(s.follows()[0].head, world::people::NONE, "the line did not end with its last member");
        draw_at(&mut app, 80, 24);
        assert!(app.views.tracked.iter().any(|l| l.to_string().contains("the line has ended")));
        for (w, hh) in WINDOWS { draw_at(&mut app, w, hh); }
        app.open(Ref::House(h));
        for (w, hh) in WINDOWS { draw_at(&mut app, w, hh); }
        assert!(page_text(&app).iter().any(|l| l.contains("none of its blood is left living")), "{:#?}", page_text(&app));
        press(&mut app, KeyCode::Esc);
        // f on the house's row stops following it
        press(&mut app, KeyCode::Home);
        press(&mut app, KeyCode::Char('f'));
        assert!(s.follows().is_empty(), "f on the Tracked tab did not stop following the house");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `/` finds a person, a house, a town and a realm by name, each told apart by what it is, and Enter opens its page;
    /// Esc closes the finder; Ctrl+f opens it while typing in a search box.
    #[test]
    fn the_finder_finds_a_person_a_house_a_town_and_a_realm_and_opens_each() {
        let (dir, s, mut app) = grown("find", 40);
        let targets = { let st = s.world.lock().unwrap();
                        let k = (0..st.realms.len()).find(|&k| !st.realms[k].extinct && st.chars[st.realms[k].ruler].house != world::people::NONE).unwrap();
                        let (c, h, t) = (st.realms[k].ruler, st.chars[st.realms[k].ruler].house, st.capital_of(k));
                        [(Ref::Person(c), crate::sheet::full_name(&st, c)), (Ref::House(h), st.houses[h].name.clone()), (Ref::Town(t), st.towns[t].name.clone()), (Ref::Realm(k), st.realms[k].name.clone())] };
        for (to, name) in targets.iter() {
            app.set_tab(0);
            press(&mut app, KeyCode::Char('/'));
            assert!(matches!(app.modal, Modal::Find), "/ did not open the finder");
            for c in name.chars() { press(&mut app, KeyCode::Char(c)); }
            let text = screen(&mut app, 100, 30);
            let at = app.found.0.iter().position(|f| f.0 == *to).unwrap_or_else(|| panic!("{name} ({to:?}) was not found: {:?}\n{text}", app.found));
            let what = match to { Ref::Person(_) => "person: ", Ref::House(_) => "house of the ", Ref::Town(_) => "town of ", Ref::Realm(_) => "realm, " };
            assert!(app.found.0[at].1.starts_with(name.as_str()) && app.found.0[at].1.contains(what), "{:?}", app.found.0[at]);
            eprintln!("{name}: {} found; {:?}", app.found.1, app.found.0[at].1);
            for _ in 0..at { press(&mut app, KeyCode::Down); }
            press(&mut app, KeyCode::Enter);
            assert!(matches!(app.modal, Modal::None), "Enter did not close the finder");
            assert_eq!(app.trail.last().map(|c| c.to), Some(*to), "Enter did not open what was found");
            draw_at(&mut app, 80, 24);
            assert!(app.page.as_ref().is_some_and(|p| p.1.of == *to));
        }
        // from a page, at every size, and Esc closes it with the page still open
        press(&mut app, KeyCode::Char('/'));
        for c in targets[2].1.chars().take(3) { press(&mut app, KeyCode::Char(c)); }
        for (w, h) in WINDOWS { draw_at(&mut app, w, h); }
        press(&mut app, KeyCode::Esc);
        assert!(matches!(app.modal, Modal::None) && !app.trail.is_empty());
        // nothing found says so
        press(&mut app, KeyCode::Char('/'));
        for c in "zzqxj".chars() { press(&mut app, KeyCode::Char(c)); }
        assert!(app.found.0.is_empty() && screen(&mut app, 100, 30).contains("Nothing by that name."));
        press(&mut app, KeyCode::Enter);
        assert!(matches!(app.modal, Modal::Find), "Enter with nothing found closed the finder");
        press(&mut app, KeyCode::Esc);
        // typing in the chronicle's box, / is a letter of the search and Ctrl+f still finds
        app.set_tab(1);
        press(&mut app, KeyCode::Char('a'));
        assert_eq!(app.ui.focus, "in:chron");
        press(&mut app, KeyCode::Char('/'));
        assert!(matches!(app.modal, Modal::None) && app.ui.input("in:chron") == "a/");
        app.key(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL));
        assert!(matches!(app.modal, Modal::Find), "Ctrl+f did not open the finder from the search box");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
