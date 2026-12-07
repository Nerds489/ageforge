//! The Agents tab, and its two screens.
//!
//! - **The tab** lists the seats at the table: who sits in each (an agent program, or you at the keyboard), whom it
//!   plays, how often it is asked, how it stands and what it last said; below, the picked seat's prompt, its
//!   person's standing orders, what came of the latest ones, and the talk both ways.
//! - **The seat screen** seats someone: a name, who sits there, the program's command (or one the game ships with),
//!   who they play (someone living at random, a newcomer with a random origin, someone chosen, or a newcomer designed
//!   with god mode's own form), how often they are asked, what happens when their person dies, and the starting
//!   prompt. The same screen edits a seat.
//! - **The orders screen** gives a played person orders by hand. It opens by itself when a run stops for a seat at
//!   the keyboard, and from the tab for any seat (a player may overrule their agent).

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::Frame;
use serde_json::{json, Map, Value};
use world::state::State;

use super::{button_row, notify, parts, person_form, scroll_form, tidy_personality, App, FormRow, Modal};
use crate::agents::{self, Kind, Pick, Spec};
use crate::god;
use crate::kit::*;
use crate::pages::Ref;
use crate::session::lk;

/// The Agents tab's place among the tabs.
pub(super) const AGENTS: usize = 12;

/// Who a new seat plays, as the seat screen offers it.
const PICKS: [(&str, &str); 4] = [
    ("living", "Someone grown and alive, at random"),
    ("newcomer", "A newcomer with a random people, calling and origin"),
    ("person", "Someone alive, chosen below"),
    ("design", "A newcomer you design below"),
];

/// The leanings the orders screen offers on each question of rule.
const LEANS: [(&str, f64); 5] = [("strongly against (-1)", -1.0), ("against (-0.5)", -0.5), ("neither way (0)", 0.0), ("for (+0.5)", 0.5), ("strongly for (+1)", 1.0)];

impl App {
    // ---------------------------------------------------------------- the tab

    /// The tab's rows and the picked seat's story, read from the table and the world between years.
    pub(super) fn build_agents(&mut self, st: &State) {
        let s = self.s.clone().unwrap();
        let Ok(seats) = s.table.seats.try_lock() else { return };
        let y = st.year;
        self.views.seats = seats.iter().map(|seat| {
            let (plays, age) = match seat.spec.person {
                Some(c) if st.chars.has(c) => (crate::sheet::full_name(st, c), if st.chars[c].alive { st.chars[c].age(y).to_string() } else { "dead".into() }),
                Some(c) => (format!("person {c}"), "-".into()),
                None => ("(no one)".into(), "-".into()),
            };
            let who = match seat.spec.kind {
                Kind::Keyboard => "you, at the keyboard".to_string(),
                Kind::Program => program_label(&seat.spec.command),
            };
            let who = if seat.spec.immersive { format!("{who} (immersive)") } else { who };
            let every = if seat.spec.every == 1 { "every year".into() } else { format!("every {} years", seat.spec.every) };
            (seat.id, seat.spec.person, vec![seat.spec.name.clone(), plays, age, who, every, seat.status.clone(), seat.said.clone()])
        }).collect();
        let i = self.ui.cursor_of("seats").min(self.views.seats.len().saturating_sub(1));
        self.ui.cursor.insert("seats".into(), i);
        let mut d: Vec<String> = vec![];
        if let Some(seat) = self.views.seats.get(i).and_then(|r| seats.iter().find(|x| x.id == r.0)) {
            d.push(format!("{} — {}", seat.spec.name, if seat.spec.kind == Kind::Keyboard { "you play this seat yourself".to_string() } else { format!("runs: {}", seat.spec.command) }));
            d.push(format!("Asked {}; it has {} s to answer; when its person dies it {}. {} turns so far.",
                           if seat.spec.every == 1 { "every year".to_string() } else { format!("every {} years", seat.spec.every) }, seat.spec.timeout_s,
                           if seat.spec.heir { "plays their heir" } else { "retires" }, seat.turns));
            d.push(String::new());
            d.push("Starting prompt:".into());
            if seat.spec.prompt.trim().is_empty() { d.push("  (none)".into()); } else { d.extend(seat.spec.prompt.lines().map(|l| format!("  {l}"))); }
            if let Some(c) = seat.spec.person {
                if let Some(h) = st.hands.get(&c) {
                    d.push(String::new());
                    let deed = h.deed.map(|x| world::heroes::DEEDS[x as usize]).unwrap_or("their guild's choice");
                    let pol: Vec<String> = world::minds::POLICY.iter().zip(h.policy.iter()).filter_map(|(q, l)| l.map(|l| format!("{q} {l:+.1}"))).collect();
                    d.push(format!("Standing orders: deed {deed}; leanings {}", if pol.is_empty() { "their house's doctrine".to_string() } else { pol.join(", ") }));
                    for (yy, t) in h.log.iter().rev().take(6) { d.push(format!("  {yy}: {t}")); }
                }
            }
            if !seat.last.is_empty() { d.push(String::new()); d.push("What came of its latest orders:".into()); d.extend(seat.last.iter().map(|l| format!("  {l}"))); }
            if !seat.private.is_empty() {
                d.push(String::new());
                d.push(format!("Private journal (never part of the world; kept in agents/{}.private.jsonl):", agents::file_name(&seat.spec.name)));
                for (yy, t) in seat.private.iter().rev().take(20).rev() { d.push(format!("  {yy}: {t}")); }
            }
            d.push(String::new());
            d.push(format!("Talk (newest last; its program's own log is agents/{}.log in the world's folder):", agents::file_name(&seat.spec.name)));
            d.extend(seat.talk.iter().rev().take(200).rev().cloned());
        }
        self.views.seat_detail = d;
        self.views.seats_at = Some(std::time::Instant::now());
    }

    pub(super) fn draw_agents(&mut self, f: &mut Frame, r: Rect) {
        // a seat's status changes while its program thinks, with no year passing: read the table again twice a second
        if self.views.seats_at.is_none_or(|t| t.elapsed() > std::time::Duration::from_millis(500)) { self.views.built[AGENTS] = -1; }
        if r.height < 4 { return; }
        let paused = self.selected_seat().and_then(|id| self.s.as_ref().and_then(|s| lk(&s.table.seats).iter().find(|x| x.id == id).map(|x| x.spec.paused))).unwrap_or(false);
        let labels = ["Seat someone", "Orders", "Edit seat", if paused { "Resume" } else { "Pause" }, "Remove seat"];
        let ids = ["seat-add", "seat-orders", "seat-edit", "seat-pause", "seat-remove"];
        let rr = button_row(Rect { height: 3, ..r }, &labels);
        for (i, id) in ids.iter().enumerate() { self.ui.button(f, rr[i], id, labels[i], if i == 0 { Variant::Success } else if i == 4 { Variant::Error } else { Variant::Default }); }
        let s = self.s.clone().unwrap();
        let waiting = lk(&s.table.waiting).as_ref().map(|(who, t)| format!("Waiting for {who} ({} s)", t.elapsed().as_secs()));
        let note = lk(&s.table.unreadable).clone();
        let line = note.map(|n| (n, ERROR)).or(waiting.map(|w| (w, ACCENT)))
            .unwrap_or_else(|| (if self.views.seats.is_empty() { "No one is seated. Press a to seat an agent program (or yourself) as a person of this world.".to_string() }
                                else { "Seats are asked before each year that they are due; their orders go into the world's record.".to_string() }, MUTED));
        self.ui.label(f, Rect { y: r.y + 3, height: 1, ..r }, &line.0, Style::default().fg(line.1));
        let rest = Rect { y: r.y + 4, height: r.height.saturating_sub(4), ..r };
        let th = (self.views.seats.len() as u16 + 3).clamp(4, (rest.height / 2).max(4)).min(rest.height);
        let rows: Vec<Vec<String>> = self.views.seats.iter().map(|x| x.2.clone()).collect();
        self.ui.table(f, Rect { height: th, ..rest }, "seats", &["Seat", "Plays", "Age", "Who sits there", "Asked", "How it stands", "Last words"], &rows, &[18, 30, 5, 26, 14, 36, 60], true);
        let below = Rect { y: rest.y + th, height: rest.height.saturating_sub(th), ..rest };
        if below.height > 1 {
            let detail = self.views.seat_detail.clone();
            self.ui.reader(f, below, "seat-talk", detail.len(), true, &mut |i| vec![Seg::plain(detail[i].clone())]);
        }
    }

    /// The seat on the tab's cursor.
    fn selected_seat(&self) -> Option<u64> { self.views.seats.get(self.ui.cursor_of("seats")).map(|x| x.0) }

    pub(super) fn agents_key(&mut self, c: char) {
        let id = match c { 'a' => "seat-add", 'o' => "seat-orders", 'e' => "seat-edit", 'p' => "seat-pause", _ => "seat-remove" };
        self.agents_pressed(id);
    }

    pub(super) fn agents_pressed(&mut self, id: &str) {
        let Some(s) = self.s.clone() else { return };
        if id == "seats" {
            if let Some(c) = self.views.seats.get(self.ui.cursor_of("seats")).and_then(|x| x.1) { self.open(Ref::Person(c)); }
            return;
        }
        if self.running() { notify(&mut self.toasts, "Wait for the years to finish, or press Stop.", false); return; }
        if id == "seat-add" { self.open_seat(None); return; }
        let Some(seat) = self.selected_seat() else { notify(&mut self.toasts, "No seat is picked: press a to seat someone.", false); return };
        match id {
            "seat-orders" => match self.views.seats.iter().find(|x| x.0 == seat).and_then(|x| x.1) {
                Some(c) => self.open_orders(c),
                None => notify(&mut self.toasts, "This seat plays no one now.", false),
            },
            "seat-edit" => self.open_seat(Some(seat)),
            "seat-pause" => {
                let now = lk(&s.table.seats).iter().find(|x| x.id == seat).map(|x| x.spec.paused).unwrap_or(false);
                s.table.set_paused(seat, !now);
                s.table.save();
                notify(&mut self.toasts, if now { "Resumed: it is asked again when it is due." } else { "Paused: its person's standing orders hold." }, false);
            }
            "seat-remove" => {
                if let Some(spec) = s.table.remove(seat) {
                    s.table.save();
                    // the person goes back to their own nature
                    if let Some(c) = spec.person { let _ = s.order("release", Map::from_iter([("c".to_string(), json!(c))])); }
                    self.acts += 1;
                    notify(&mut self.toasts, format!("{} has left the table.", spec.name), false);
                }
            }
            _ => {}
        }
        self.views.built[AGENTS] = -1;
    }

    /// A run that stopped for a seat at the keyboard opens that seat's orders.
    pub(super) fn poll_your_turn(&mut self) {
        let Some(s) = self.s.clone() else { return };
        if self.running() { return; }
        let Some(id) = lk(&s.table.your_turn).take() else { return };
        let person = lk(&s.table.seats).iter().find(|x| x.id == id).and_then(|x| x.spec.person);
        if let Some(c) = person { self.open_orders(c); notify(&mut self.toasts, "Your turn: give your orders, then move the world on.", false); }
    }

    // ---------------------------------------------------------------- the seat screen

    pub(super) fn open_seat(&mut self, edit: Option<u64>) {
        let s = self.s.clone().unwrap();
        let Ok(st) = s.world.try_lock() else { return };
        let mut u = Ui::default();
        let spec = edit.and_then(|id| lk(&s.table.seats).iter().find(|x| x.id == id).map(|x| x.spec.clone()));
        let spec = spec.unwrap_or_else(|| {
            let n = lk(&s.table.seats).len() + 1;
            Spec::program(&format!("Seat {n}"), "", "")
        });
        u.set_input("in:sname", &spec.name);
        u.selects.insert("skind".into(), Select::new("Who sits there", vec![
            ("an agent program".into(), json!("program"), "a command the game runs and talks to".into()),
            ("you, at the keyboard".into(), json!("keyboard"), "the run stops when it is your turn".into())]).with(json!(if spec.kind == Kind::Keyboard { "keyboard" } else { "program" })));
        let presets = agents::presets();
        u.selects.insert("spreset".into(), Select::new("A program the game ships with...", presets.iter().map(|p| (p.0.clone(), json!(p.1), p.2.clone())).collect()));
        // a new seat starts on the first program the game ships with, if it has one
        let cmd = if edit.is_none() && spec.command.is_empty() { presets.first().map(|p| p.1.clone()).unwrap_or_default() } else { spec.command.clone() };
        u.set_input("in:scmd", &cmd);
        u.set_input("ta:sprompt", &spec.prompt);
        u.set_input("in:severy", &spec.every.to_string());
        u.set_input("in:stimeout", &spec.timeout_s.to_string());
        u.selects.insert("sdeath".into(), Select::new("When their person dies", vec![
            ("play their heir".into(), json!(true), "whoever took their throne, if of their house; else their eldest child".into()),
            ("leave the table".into(), json!(false), String::new())]).with(json!(spec.heir)));
        u.selects.insert("simmersive".into(), Select::new("What they are told", vec![
            ("everything: levels, scores, ids".into(), json!(false), "the full picture, as the game's screens show it".into()),
            ("immersive: only what a person would know".into(), json!(true), "a dispatch in plain words; no numbers, no game words".into())]).with(json!(spec.immersive)));
        if edit.is_none() {
            u.selects.insert("spick".into(), Select::new("Who they play", PICKS.iter().map(|p| (p.1.to_string(), json!(p.0), String::new())).collect()).first());
            u.selects.insert("sperson".into(), Select::new("someone alive (type to search)", god::char_opts(&st).into_iter().filter(|o| o.1.as_u64().is_none_or(|c| !st.hands.contains_key(&(c as usize)))).collect()));
            person_form(&mut u, god::realm_opts(&st));
        }
        u.focus = "in:sname".into();
        drop(st);
        self.mui = u;
        self.form_scroll = 0;
        self.modal = Modal::Seat(edit);
    }

    pub(super) fn seat_pressed(&mut self, edit: Option<u64>, act: Act) {
        let id = match act {
            Act::Pressed(id) => id,
            Act::Changed(id) => {
                if id == "spreset" {
                    if let Some(cmd) = self.mui.sel("spreset").and_then(|v| v.as_str().map(String::from)) {
                        self.mui.set_input("in:scmd", &cmd);
                        if cmd.is_empty() { self.mui.focus = "in:scmd".into(); }
                    }
                }
                if id == "cpreset" { self.apply_preset(); }
                if id == "cpers" { if let Some(sel) = self.mui.selects.get_mut("cpers") { tidy_personality(sel); } }
                return;
            }
            _ => return,
        };
        if id == "close" { self.modal = Modal::None; return; }
        if id != "sit" { return; }
        let s = self.s.clone().unwrap();
        let u = &self.mui;
        let name = u.input("in:sname").trim().to_string();
        if name.is_empty() { notify(&mut self.toasts, "Give the seat a name.", true); return; }
        if lk(&s.table.seats).iter().any(|x| x.spec.name == name && Some(x.id) != edit) { notify(&mut self.toasts, format!("A seat called {name} is at the table already."), true); return; }
        let kind = if u.sel("skind").and_then(|v| v.as_str().map(String::from)).as_deref() == Some("keyboard") { Kind::Keyboard } else { Kind::Program };
        let command = u.input("in:scmd").trim().to_string();
        if kind == Kind::Program && command.is_empty() { notify(&mut self.toasts, "An agent program needs a command: pick one the game ships with, or type your own.", true); return; }
        let Ok(every) = u.input("in:severy").trim().parse::<i64>().map(|n| n.clamp(1, 1000)) else { notify(&mut self.toasts, "Ask every: a whole number of years.", true); return };
        let Ok(timeout_s) = u.input("in:stimeout").trim().parse::<u64>().map(|n| n.clamp(1, 3600)) else { notify(&mut self.toasts, "Time to answer: a whole number of seconds.", true); return };
        let heir = u.sel("sdeath").and_then(|v| v.as_bool()).unwrap_or(true);
        let immersive = u.sel("simmersive").and_then(|v| v.as_bool()).unwrap_or(false);
        let prompt = u.input("ta:sprompt");
        if let Some(id) = edit {
            s.table.edit(id, |sp| { sp.name = name.clone(); sp.kind = kind; sp.command = command; sp.prompt = prompt; sp.every = every; sp.timeout_s = timeout_s; sp.heir = heir; sp.immersive = immersive; });
            s.table.save();
            self.modal = Modal::None;
            self.views.built[AGENTS] = -1;
            notify(&mut self.toasts, format!("{name}: changed. It hears its prompt again at its next turn."), false);
            return;
        }
        let pick = match u.sel("spick").and_then(|v| v.as_str().map(String::from)).as_deref() {
            Some("newcomer") => Pick::Newcomer,
            Some("person") => match u.sel("sperson").and_then(|v| v.as_u64()) { Some(c) => Pick::Person(c as usize), None => { notify(&mut self.toasts, "Choose someone in the list of the living.", true); return } },
            Some("design") => match self.person_args() { Ok(a) => Pick::Design(a), Err(e) => { notify(&mut self.toasts, e, true); return } },
            _ => Pick::Living,
        };
        let spec = Spec { name: name.clone(), kind, command, prompt, every, heir, timeout_s, paused: false, immersive, person: None };
        match agents::seat(&s, spec, pick, &mut self.dice) {
            Ok(c) => {
                let who = { let st = lk(&s.world); crate::sheet::full_name(&st, c) };
                self.modal = Modal::None;
                self.acts += 1;
                self.views.built = [-1; super::TABS.len()];
                notify(&mut self.toasts, format!("{name} sits down to play {who}. They are asked before the next year runs."), false);
            }
            Err(e) => notify(&mut self.toasts, e, true),
        }
    }

    pub(super) fn draw_seat(&mut self, f: &mut Frame, area: Rect, edit: Option<u64>) {
        let outer = Rect { x: area.x + area.width / 40, y: area.y + area.height / 20, width: area.width * 95 / 100, height: area.height * 9 / 10 };
        let inner = modal(f, outer, ACCENT);
        let inner = Rect { width: inner.width.saturating_sub(2), ..inner };
        let label = |f: &mut Frame, r: Rect, t: &str, st: Style| { f.buffer_mut().set_stringn(r.x, r.y, t, r.width as usize, st.bg(SURFACE)); };
        let bold = Style::default().fg(TEXT).add_modifier(Modifier::BOLD);
        let dim = Style::default().fg(MUTED);
        let mut rows: Vec<FormRow> = vec![];
        let mut ids: Vec<&[&str]> = vec![];
        let title = if edit.is_some() { "EDIT A SEAT" } else { "SEAT SOMEONE AT THE TABLE  (an agent program, or you, plays one person of this world)" };
        rows.push((1, Box::new(move |f, r, _| label(f, r, title, Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))))); ids.push(&[]);
        rows.push((3, Box::new(|f, r, u| { let p = parts(r, 4); u.text_input(f, p[0], "in:sname", "Seat name"); u.select(f, p[1], "skind"); u.select(f, p[2], "spreset"); u.select(f, p[3], "simmersive"); }))); ids.push(&["in:sname", "skind", "spreset", "simmersive"]);
        rows.push((3, Box::new(|f, r, u| u.text_input(f, r, "in:scmd", "Command (run in the world's folder; it speaks tools/agents/PROTOCOL.md)")))); ids.push(&["in:scmd"]);
        if edit.is_none() {
            rows.push((1, Box::new(move |f, r, _| label(f, r, "Who they play", bold)))); ids.push(&[]);
            rows.push((3, Box::new(|f, r, u| { let p = parts(r, 2); u.select(f, p[0], "spick"); u.select(f, p[1], "sperson"); }))); ids.push(&["spick", "sperson"]);
            rows.push((1, Box::new(move |f, r, _| label(f, r, "A newcomer you design (used when \"A newcomer you design below\" is chosen; a preset fills it in)", dim)))); ids.push(&[]);
            rows.push((3, Box::new(|f, r, u| { let p = parts(r, 5); u.text_input(f, p[0], "in:cname", "Name"); u.select(f, p[1], "cpeople"); u.select(f, p[2], "csex"); u.text_input(f, p[3], "in:cage", "Age"); u.select(f, p[4], "crealm"); }))); ids.push(&["in:cname", "cpeople", "csex", "in:cage", "crealm"]);
            rows.push((3, Box::new(|f, r, u| { let p = parts(r, 5); u.select(f, p[0], "cclass"); u.text_input(f, p[1], "in:clevel", "Level"); u.text_input(f, p[2], "in:cprow", "Prowess"); u.text_input(f, p[3], "in:ctal", "Talent 0-10"); u.text_input(f, p[4], "in:cgold", "Gold"); }))); ids.push(&["cclass", "in:clevel", "in:cprow", "in:ctal", "in:cgold"]);
            rows.push((3, Box::new(|f, r, u| { let p = parts(r, 2); u.text_input(f, p[0], "in:cattrs", "dip,mar,ste,intr,lrn,lore e.g. 12,10,8,6,14,9"); u.select(f, p[1], "cpers"); }))); ids.push(&["in:cattrs", "cpers"]);
            rows.push((3, Box::new(|f, r, u| { let p = parts(r, 3); u.select(f, p[0], "cgen"); u.select(f, p[1], "clat"); u.select(f, p[2], "chero"); }))); ids.push(&["cgen", "clat", "chero"]);
            rows.push((3, Box::new(|f, r, u| { let p = parts(r, 4); u.select(f, p[0], "corigin"); u.select(f, p[1], "cambition"); u.select(f, p[2], "cpreset"); u.text_input(f, p[3], "in:cstory", "their story (optional)"); }))); ids.push(&["corigin", "cambition", "cpreset", "in:cstory"]);
        }
        rows.push((1, Box::new(move |f, r, _| label(f, r, "How they play", bold)))); ids.push(&[]);
        rows.push((3, Box::new(|f, r, u| { let p = parts(r, 3); u.text_input(f, p[0], "in:severy", "Ask every N years"); u.text_input(f, p[1], "in:stimeout", "Seconds to answer"); u.select(f, p[2], "sdeath"); }))); ids.push(&["in:severy", "in:stimeout", "sdeath"]);
        rows.push((1, Box::new(move |f, r, _| label(f, r, "Starting prompt: who they are to be, what they want, how they play. Enter starts a new line; @file reads it from a file.", dim)))); ids.push(&[]);
        rows.push((8, Box::new(|f, r, u| u.text_area(f, r, "ta:sprompt", "e.g. You are a cautious elven queen. Keep the realm out of wars it cannot win,\nfeed the poor in hard years, and marry your heirs into strong houses.")))); ids.push(&["ta:sprompt"]);
        let sit = if edit.is_some() { "Save" } else { "Seat them" };
        rows.push((3, Box::new(move |f, r, u| { let rr = button_row(r, &[sit, "Close"]); u.button(f, rr[0], "sit", sit, Variant::Success); u.button(f, rr[1], "close", "Close", Variant::Default); }))); ids.push(&["sit", "close"]);
        scroll_form(f, outer, inner, rows, &ids, &mut self.form_scroll, &mut self.mui, ACCENT);
    }

    // ---------------------------------------------------------------- the orders screen

    pub(super) fn open_orders(&mut self, c: usize) {
        let s = self.s.clone().unwrap();
        let Ok(st) = s.world.try_lock() else { return };
        if !st.hands.contains_key(&c) { notify(&mut self.toasts, "Nobody plays them: seat someone first.", false); return; }
        let v = st.hand_view(c);
        drop(st);
        let keep = if matches!(self.modal, Modal::Orders(x) if x == c) { Some(self.mui.focus.clone()) } else { None };
        let mut u = Ui::default();
        let mut deeds: Vec<god::Opt> = vec![("let their guild choose".into(), Value::Null, String::new())];
        let advice: Vec<(String, f64)> = v["hero_view"]["guild_advice"].as_array().map(|a| a.iter().filter_map(|x| Some((x[0].as_str()?.to_string(), x[1].as_f64()?))).collect()).unwrap_or_default();
        for d in world::heroes::DEEDS {
            let rated = advice.iter().find(|a| a.0 == d).map(|a| format!("their guild rates it {:.2}", a.1)).unwrap_or_default();
            deeds.push((world::agency::deed_words(d).to_string(), json!(d), rated));
        }
        let now = v["orders"]["deed"].clone();
        u.selects.insert("odeed".into(), Select::new("A hero's deed", deeds).with(now));
        let ambitions: Vec<god::Opt> = v["options"]["ambition"].as_array().map(|a| a.iter().filter_map(|x| Some((x[1].as_str()?.to_string(), json!(x[0].as_str()?), String::new()))).collect()).unwrap_or_default();
        u.selects.insert("oamb".into(), Select::new(if ambitions.is_empty() { "no new ambition yet" } else { "Set their heart on..." }, ambitions));
        for (p, q) in world::minds::POLICY.iter().enumerate() {
            let mut opts: Vec<god::Opt> = vec![("their house's doctrine".into(), Value::Null, String::new())];
            opts.extend(LEANS.iter().map(|l| (l.0.to_string(), json!(l.1), String::new())));
            let yours = v["ruler_view"]["policy"][q]["yours"].clone();
            u.selects.insert(format!("op{p}"), Select::new(q, opts).with(yours));
        }
        let wars: Vec<god::Opt> = v["ruler_view"]["neighbours"].as_array().map(|a| a.iter().filter(|n| !n["cause_for_war"].is_null())
            .filter_map(|n| Some((n["name"].as_str()?.chars().take(40).collect(), n["id"].clone(), format!("cause: {}; {} towns, army {}", n["cause_for_war"].as_str()?, n["towns"], n["army_power"])))).collect()).unwrap_or_default();
        u.selects.insert("owar".into(), Select::new(if wars.is_empty() { "no realm to go to war on" } else { "Declare war on..." }, wars));
        let peace: Vec<god::Opt> = v["ruler_view"]["wars"].as_array().map(|a| a.iter()
            .filter_map(|w| Some((w["name"].as_str()?.chars().take(40).collect(), w["with"].clone(), if w["would_take_peace"].as_bool() == Some(true) { "would take peace now".into() } else { "would refuse it now".into() }))).collect()).unwrap_or_default();
        u.selects.insert("opeace".into(), Select::new(if peace.is_empty() { "no war to end" } else { "Offer peace to..." }, peace));
        u.set_input("in:ojournal", "");
        let stance_now = v["orders"]["stance"].clone();
        u.selects.insert("ostance".into(), Select::new("If they come for them", std::iter::once(("as their nature bids".to_string(), Value::Null, String::new()))
            .chain(world::fates::ANSWERS.iter().map(|a| (a.to_string(), json!(a), String::new()))).collect()).with(stance_now));
        u.focus = keep.unwrap_or_else(|| "odeed".into());
        self.mui = u;
        self.orders_view = v;
        if !matches!(self.modal, Modal::Orders(x) if x == c) { self.form_scroll = 0; }
        self.modal = Modal::Orders(c);
    }

    pub(super) fn orders_pressed(&mut self, c: usize, act: Act) {
        let Act::Pressed(id) = act else { return };
        if id == "close" { self.modal = Modal::None; return; }
        let s = self.s.clone().unwrap();
        let u = &self.mui;
        let m = |pairs: Vec<(&str, Value)>| { let mut a = Map::from_iter(pairs.into_iter().map(|(k, v)| (k.to_string(), v))); a.insert("c".into(), json!(c)); a };
        let orders: Vec<(&str, Map<String, Value>)> = match id.as_str() {
            "od" => vec![("deed", m(vec![("deed", u.sel("odeed").unwrap_or(Value::Null))]))],
            "or" => vec![("road", m(vec![]))],
            "oa" => match u.sel("oamb") { Some(a) => vec![("ambition", m(vec![("ambition", a)]))], None => { notify(&mut self.toasts, "Pick an ambition first.", true); return } },
            "op" => {
                // only the questions whose leaning is changed
                let was = &self.orders_view["ruler_view"]["policy"];
                world::minds::POLICY.iter().enumerate().filter_map(|(p, q)| {
                    let now = u.sel(&format!("op{p}")).unwrap_or(Value::Null);
                    (now != was[q]["yours"]).then(|| ("policy", m(vec![("question", json!(q)), ("lean", now)])))
                }).collect()
            }
            "ow" => match u.sel("owar") { Some(o) => vec![("war", m(vec![("on", o)]))], None => { notify(&mut self.toasts, "Pick a realm first.", true); return } },
            "ope" => match u.sel("opeace") { Some(o) => vec![("peace", m(vec![("with", o)]))], None => { notify(&mut self.toasts, "Pick a war first.", true); return } },
            "oj" => { let t = u.input("in:ojournal"); if t.trim().is_empty() { notify(&mut self.toasts, "Write a line first.", true); return; } vec![("journal", m(vec![("text", json!(t))]))] }
            "os" => vec![("stance", m(vec![("stance", u.sel("ostance").unwrap_or(Value::Null))]))],
            "opl" => vec![("plot", m(vec![("on", json!(self.orders_view["orders"]["plotting"].as_bool() != Some(true)))]))],
            _ => return,
        };
        if orders.is_empty() { notify(&mut self.toasts, "No leaning was changed.", false); return; }
        for (act, a) in orders {
            match s.order(act, a) {
                Ok(t) if t.is_empty() => notify(&mut self.toasts, "Written.", false),
                Ok(t) => notify(&mut self.toasts, t, false),
                Err(e) => notify(&mut self.toasts, e, true),
            }
        }
        self.acts += 1;
        self.views.built = [-1; super::TABS.len()];
        self.open_orders(c);
    }

    pub(super) fn draw_orders(&mut self, f: &mut Frame, area: Rect, c: usize) {
        let outer = Rect { x: area.x + area.width / 40, y: area.y + area.height / 20, width: area.width * 95 / 100, height: area.height * 9 / 10 };
        let inner = modal(f, outer, ACCENT);
        let inner = Rect { width: inner.width.saturating_sub(2), ..inner };
        if inner.height < 2 { return; }
        let v = &self.orders_view;
        let seat = v["orders"]["seat"].as_str().unwrap_or("").to_string();
        let head = format!("ORDERS FOR {} (#{c}){}", v["name"].as_str().unwrap_or(""), if seat.is_empty() { String::new() } else { format!(", played by {seat}") });
        f.buffer_mut().set_stringn(inner.x, inner.y, &head, inner.width as usize, Style::default().fg(ACCENT).bg(SURFACE).add_modifier(Modifier::BOLD));
        let lines = view_lines(v);
        // what they know of themself above, the orders below; the controls scroll when the window is short
        let top = (lines.len() as u16).clamp(3, (inner.height.saturating_sub(1)) * 2 / 5);
        let sum = Rect { y: inner.y + 1, height: top, ..inner };
        let l2 = lines.clone();
        self.mui.reader(f, sum, "oview", l2.len(), false, &mut |i| vec![Seg::plain(l2[i].clone())]);
        let form = Rect { y: sum.y + top + 1, height: inner.height.saturating_sub(top + 2), ..inner };
        let hero = v["hero"].as_bool() == Some(true);
        let ruler = !v["ruler_view"].is_null();
        let label = |f: &mut Frame, r: Rect, t: &str, st: Style| { f.buffer_mut().set_stringn(r.x, r.y, t, r.width as usize, st.bg(SURFACE)); };
        let dim = Style::default().fg(MUTED);
        let mut rows: Vec<FormRow> = vec![];
        let mut ids: Vec<&[&str]> = vec![];
        let road = !hero && v["options"]["road"].as_bool() == Some(true);
        let life = if hero { "Their deed each year stands until changed." } else if road { "Not a hero: they may take up the road." } else { "Not a hero." };
        rows.push((1, Box::new(move |f, r, _| label(f, r, life, dim)))); ids.push(&[]);
        rows.push((3, Box::new(move |f, r, u| {
            let p = parts(r, 5);
            u.select(f, p[0], "odeed"); u.button(f, p[1], "od", "Send them", Variant::Default);
            u.select(f, p[2], "oamb"); u.button(f, p[3], "oa", "Set their heart", Variant::Default);
            u.button(f, p[4], "or", "Take the road", if road { Variant::Primary } else { Variant::Default });
        }))); ids.push(&["odeed", "od", "oamb", "oa", "or"]);
        let rule = if ruler { "As ruler: their own leaning on each question, standing in place of their house's doctrine." } else { "They rule nothing; leanings set now hold once they rule." };
        rows.push((1, Box::new(move |f, r, _| label(f, r, rule, dim)))); ids.push(&[]);
        rows.push((3, Box::new(|f, r, u| { let p = parts(r, 3); u.select(f, p[0], "op0"); u.select(f, p[1], "op1"); u.select(f, p[2], "op2"); }))); ids.push(&["op0", "op1", "op2"]);
        rows.push((3, Box::new(|f, r, u| { let p = parts(r, 4); u.select(f, p[0], "op3"); u.select(f, p[1], "op4"); u.select(f, p[2], "op5"); u.button(f, p[3], "op", "Set leanings", Variant::Default); }))); ids.push(&["op3", "op4", "op5", "op"]);
        rows.push((3, Box::new(|f, r, u| {
            let p = parts(r, 4);
            u.select(f, p[0], "owar"); u.button(f, p[1], "ow", "Declare war", Variant::Error);
            u.select(f, p[2], "opeace"); u.button(f, p[3], "ope", "Offer peace", Variant::Default);
        }))); ids.push(&["owar", "ow", "opeace", "ope"]);
        let plotting = v["orders"]["plotting"].as_bool() == Some(true);
        rows.push((3, Box::new(move |f, r, u| {
            let p = parts(r, 4);
            u.select(f, p[0], "ostance"); u.button(f, p[1], "os", "Set their answer", Variant::Default);
            u.button(f, p[2], "opl", if plotting { "Stop plotting" } else { "Plot against the ruler" }, if plotting { Variant::Warning } else { Variant::Default });
        }))); ids.push(&["ostance", "os", "opl"]);
        rows.push((3, Box::new(|f, r, u| {
            let p = parts(r, 4);
            u.text_input(f, Rect { width: p[0].width * 2 + 1, ..p[0] }, "in:ojournal", "a line in their journal, in their voice");
            u.button(f, p[2], "oj", "Write it", Variant::Default); u.button(f, p[3], "close", "Done", Variant::Success);
        }))); ids.push(&["in:ojournal", "oj", "close"]);
        let mut order: Vec<String> = vec!["oview".into()];
        scroll_form(f, outer, form, rows, &ids, &mut self.form_scroll, &mut self.mui, ACCENT);
        order.append(&mut self.mui.order);
        self.mui.order = order;
    }
}

/// A program's command, as short as it can be told: the script or program it runs.
fn program_label(cmd: &str) -> String {
    let script = cmd.split_whitespace().map(|w| w.trim_matches('"')).find(|w| w.ends_with(".py") || w.ends_with(".js") || w.ends_with(".sh") || w.ends_with(".rb"));
    let w = script.or_else(|| cmd.split_whitespace().next()).unwrap_or("");
    std::path::Path::new(w).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| w.to_string())
}

/// What a played person knows of themself (`State::hand_view`), in lines for the orders screen.
fn view_lines(v: &Value) -> Vec<String> {
    let mut out = vec![];
    let s = |x: &Value| x.as_str().map(String::from).unwrap_or_else(|| x.to_string());
    out.push(format!("{}, {} {} of {}; level {} ({}); {} gold, renown {}; health {}/10, hp {}, stress {}",
        s(&v["name"]), s(&v["people"]), s(&v["sex"]), v["age"], v["level"],
        v["classes"].as_array().map(|a| a.iter().map(s).collect::<Vec<_>>().join(", ")).unwrap_or_default(), v["gold"], v["renown"], v["health"], v["hp"], v["stress"]));
    out.push(format!("Home {}; of {} ({}), ruled by {}. Ambition: {}{}.", s(&v["home"]), s(&v["realm"]["name"]), s(&v["realm"]["rank"]), s(&v["realm"]["ruler"]),
        Some(s(&v["ambition"]["now"])).filter(|a| !a.is_empty()).unwrap_or_else(|| "none yet".into()), if v["ambition"]["met"].is_null() { "" } else { " (reached)" }));
    if let Some(h) = v.get("hero_view").filter(|h| !h.is_null()) {
        let adv: Vec<String> = h["guild_advice"].as_array().map(|a| a.iter().take(3).map(|x| format!("{} {}", s(&x[0]), x[1])).collect()).unwrap_or_default();
        out.push(format!("A hero. Ordered deed: {}. Their guild rates highest: {}.", h["deed_ordered"].as_str().unwrap_or("none (the guild chooses)"), adv.join(", ")));
    }
    if let Some(r) = v.get("ruler_view").filter(|r| !r.is_null()) {
        out.push(format!("Rules {} ({}, {}): {} towns, treasury {}, army {}, legitimacy {}, tyranny {}.", s(&r["name"]), s(&r["rank"]), s(&r["government"]), r["towns"], r["treasury"], r["army_power"], r["legitimacy"], r["tyranny"]));
        let pol: Vec<String> = world::minds::POLICY.iter().map(|q| format!("{q}: house {} / yours {} / now {}", r["policy"][q]["house"], r["policy"][q]["yours"], r["policy"][q]["this_year"])).collect();
        out.push(format!("Leanings: {}", pol.join("; ")));
        for w in r["wars"].as_array().into_iter().flatten() {
            out.push(format!("At war with {} since {} (score for you {}; {}).", s(&w["name"]), w["since"], w["score_for_you"], if w["would_take_peace"].as_bool() == Some(true) { "they would take peace" } else { "they would refuse peace" }));
        }
        let causes = r["neighbours"].as_array().map(|a| a.iter().filter(|n| !n["cause_for_war"].is_null()).count()).unwrap_or(0);
        out.push(format!("{} realms in reach; a cause for war on {causes} of them.", r["neighbours"].as_array().map(|a| a.len()).unwrap_or(0)));
    }
    for x in v["orders"]["latest"].as_array().into_iter().flatten() { out.push(format!("  {}: {}", x[0], s(&x[1]))); }
    for x in v["journal"].as_array().into_iter().flatten().take(6) { out.push(format!("  [{}] {}", s(&x[1]), s(&x[2]))); }
    out
}

// ---------------------------------------------------------------- the Live tab

/// The Live tab's place among the tabs: the played, followed as their years run.
pub(super) const LIVE: usize = 13;

/// A line of the Live tab's dossier: its text, and whether it heads a part.
pub(super) type LiveLine = (String, bool);

impl App {
    /// Every played person (whoever plays them: a seat at the table, or a hand left in the world), and the dossier of
    /// the one picked: how they stand, their seat and what it said and wrote for itself, their life, and the realm's
    /// news of them. Read between years, so it keeps up while the years run.
    pub(super) fn build_live(&mut self, st: &State) {
        let s = self.s.clone().unwrap();
        let Ok(seats) = s.table.seats.try_lock() else { return };
        let waiting = lk(&s.table.waiting).clone();
        // the played: every seat's person, then any hand the world holds that no seat plays now
        let mut people: Vec<(usize, Option<u64>)> = seats.iter().filter_map(|x| x.spec.person.map(|c| (c, Some(x.id)))).collect();
        for (c, _) in st.hands_list() { if !people.iter().any(|p| p.0 == c) { people.push((c, None)); } }
        let y = st.year;
        self.views.live_rows = people.iter().map(|&(c, seat)| {
            let seat = seat.and_then(|id| seats.iter().find(|x| x.id == id));
            let mark = match seat {
                Some(x) if waiting.as_ref().is_some_and(|w| w.0.split(", ").any(|n| n == x.spec.name)) => "… ",
                Some(x) if x.spec.paused => "‖ ",
                Some(_) => "● ",
                None => "○ ",
            };
            let life = if st.chars.has(c) && st.chars[c].alive { format!("{}", st.chars[c].age(y)) } else { "dead".into() };
            (c, format!("{mark}{} ({life}){}", crate::sheet::full_name(st, c), seat.map(|x| format!(" — {}", x.spec.name)).unwrap_or_default()))
        }).collect();
        let i = self.ui.cursor_of("live-list").min(self.views.live_rows.len().saturating_sub(1));
        self.ui.cursor.insert("live-list".into(), i);
        let mut d: Vec<LiveLine> = vec![];
        if let Some(&(c, seat)) = people.get(i) {
            let seat = seat.and_then(|id| seats.iter().find(|x| x.id == id));
            let h = |d: &mut Vec<LiveLine>, t: &str| { d.push((String::new(), false)); d.push((t.to_string(), true)); };
            let v = st.hand_view(c);
            let n = |k: &str| v[k].as_f64().unwrap_or(0.0);
            d.push((format!("{} — year {y}", crate::sheet::full_name(st, c)), true));
            if v["alive"].as_bool() == Some(true) {
                d.push((format!("Age {}, {} {}; level {} ({}); magic tier {}; health {:.1}/10, hp {:.0}; gold {:.0}, renown {:.0}; stress {:.0}, happiness {:.0}",
                    v["age"], v["people"].as_str().unwrap_or(""), v["sex"].as_str().unwrap_or(""), v["level"],
                    v["classes"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default(),
                    v["magic_tier"], n("health"), n("hp"), n("gold"), n("renown"), n("stress"), n("happiness")), false));
                d.push((format!("Of {} ({}), ruled by {}; home {}; ambition: {}{}; {}",
                    v["realm"]["name"].as_str().unwrap_or("-"), v["realm"]["rank"].as_str().unwrap_or("-"), v["realm"]["ruler"].as_str().unwrap_or("-"),
                    v["home"].as_str().unwrap_or("-"), v["ambition"]["now"].as_str().filter(|a| !a.is_empty()).unwrap_or("none"),
                    if v["ambition"]["met"].is_null() { "" } else { " (reached)" },
                    if v["hero"].as_bool() == Some(true) { format!("a hero, ordered to {}", v["hero_view"]["deed_ordered"].as_str().unwrap_or("follow the guild")) } else { "not a hero".into() }), false));
                if let Some(r) = v.get("ruler_view").filter(|r| !r.is_null()) {
                    d.push((format!("RULES {}: {} towns, treasury {}, army {}, legitimacy {}, tyranny {}; {} war(s)", r["name"].as_str().unwrap_or(""), r["towns"], r["treasury"], r["army_power"], r["legitimacy"], r["tyranny"],
                                    r["wars"].as_array().map(|a| a.len()).unwrap_or(0)), false));
                }
            } else {
                let ch = &st.chars[c];
                d.push((format!("Died in year {}: {}", ch.died.unwrap_or(0), ch.cause.clone().unwrap_or_default()), false));
            }
            if let Some(x) = seat {
                h(&mut d, "THE SEAT");
                let thinking = waiting.as_ref().filter(|w| w.0.split(", ").any(|n| n == x.spec.name)).map(|w| format!(" — thinking for {} s", w.1.elapsed().as_secs())).unwrap_or_default();
                d.push((format!("{} ({}{}): {}{thinking}", x.spec.name, if x.spec.kind == Kind::Keyboard { "you".to_string() } else { program_label(&x.spec.command) },
                                if x.spec.immersive { ", immersive" } else { "" }, x.status), false));
                if !x.said.is_empty() { d.push((format!("Said: \"{}\"", x.said), false)); }
                for l in &x.last { d.push((format!("  {l}"), false)); }
                if !x.private.is_empty() {
                    h(&mut d, "PRIVATE JOURNAL (never part of the world)");
                    for (yy, t) in x.private.iter().rev().take(12).rev() { d.push((format!("{yy}: {t}"), false)); }
                }
            }
            h(&mut d, "THEIR LIFE");
            if st.chars.has(c) { for (yy, cat, t) in st.chars[c].journal.iter().rev().take(25).rev() { d.push((format!("{yy} [{cat}] {t}"), false)); } }
            // the chronicle's lines that name them, newest last
            let name = if st.chars.has(c) { st.chars[c].name.clone() } else { String::new() };
            if !name.is_empty() {
                let ev = lk(&s.events);
                let said: Vec<String> = ev.iter().rev().filter(|e| e.text.contains(&name)).take(20).map(|e| format!("{} [{}] {}", e.year, e.cat, e.text.replace("**", ""))).collect();
                if !said.is_empty() { h(&mut d, "WHAT THE CHRONICLE SAYS OF THEM"); d.extend(said.into_iter().rev().map(|t| (t, false))); }
            }
        }
        self.views.live = d;
        self.views.live_at = Some(std::time::Instant::now());
    }

    pub(super) fn draw_live(&mut self, f: &mut Frame, r: Rect) {
        // rebuilt twice a second, years running or not: a seat thinks with no year passing
        if self.views.live_at.is_none_or(|t| t.elapsed() > std::time::Duration::from_millis(500)) { self.views.built[LIVE] = -1; }
        if self.views.live_rows.is_empty() {
            self.ui.label(f, Rect { height: 1, ..r }, "No one is played yet. Seat someone on the Agents tab (a): they are followed here as their years run.", Style::default().fg(MUTED));
            return;
        }
        let lw = 40.min(r.width * 2 / 5);
        let items: Vec<String> = self.views.live_rows.iter().map(|x| x.1.clone()).collect();
        self.ui.option_list(f, Rect { width: lw, ..r }, "live-list", &items);
        let right = Rect { x: r.x + lw + 1, width: r.width.saturating_sub(lw + 1), ..r };
        let lines = self.views.live.clone();
        // wrapped to the pane, so long lines (a journal, a private thought) read whole
        let w = right.width.saturating_sub(1).max(10) as usize;
        let mut rows: Vec<LiveLine> = vec![];
        for (t, head) in lines {
            let cs: Vec<char> = t.chars().collect();
            if cs.is_empty() { rows.push((String::new(), head)); continue; }
            for (k, chunk) in cs.chunks(w).enumerate() { rows.push(((if k > 0 { "  " } else { "" }).to_string() + &chunk.iter().collect::<String>(), head)); }
        }
        self.ui.reader(f, right, "live", rows.len(), false, &mut |i| {
            let (t, head) = &rows[i];
            vec![if *head { Seg::new(t.clone(), Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)) } else { Seg::plain(t.clone()) }]
        });
    }
}
