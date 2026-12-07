//! The table: seats for agent programs, and for a player at the keyboard, each seat playing one person of the world.
//!
//! **A seat** has a name, a person it plays, a starting prompt, and who sits in it: a program (any command, in any
//! language: a script that asks a language model, a hand-written strategy, a random player) or the player at the
//! keyboard. The seats of a world are kept beside its record, in `agents.json`; who plays whom is in the world itself
//! (`world::agency`), so it is in the record and replays.
//!
//! **A turn.** Before each year the table asks the seats that are due: every `every` years, or sooner when something
//! changes for their person (a crown, a war, a wound, the road). A program is sent a `turn` line and has `timeout_s`
//! seconds to answer with an `orders` line; the orders are given to the world as acts and written into its record,
//! so the world grows the same when it is opened again. A program that does not answer in time, or answers
//! nonsense, gives no orders that year: its person's standing orders hold. A seat at the keyboard stops the run, and
//! the game opens the orders screen for it.
//!
//! **The protocol** is JSON, one object a line, over the program's standard input and output (its standard error goes
//! to `agents/<seat>.log` in the world's folder). `tools/agents/PROTOCOL.md` gives every message; `tools/agents/` has
//! a random player and one that asks Claude.

use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};
use world::people::NONE;
use world::state::State;

use crate::session::{lk, Session};

/// The version of the protocol, sent in `hello`. A change that breaks a program written for it raises it.
pub const PROTOCOL: u64 = 1;
/// The seats of a world, beside its record.
pub const FILE: &str = "agents.json";
/// What a program may order. Seating and unseating are the table's own.
pub const AGENT_ORDERS: [&str; 9] = ["deed", "policy", "road", "ambition", "war", "peace", "journal", "stance", "plot"];
/// The most orders one answer may give.
pub const MAX_ORDERS: usize = 12;
/// The most years a program may ask to be left alone (`sleep`).
pub const MAX_SLEEP: i64 = 100;
/// Lines of talk kept for each seat, for the Agents tab.
const TALK: usize = 400;
/// The longest a seat's words are kept.
const SAY_CHARS: usize = 600;
/// How often a program that died is started again before its seat is paused.
const RESTARTS: u32 = 3;
/// How many turns running a program may leave unanswered before its seat is paused.
pub const MISSES: u32 = 5;

/// Who sits in a seat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind { Program, Keyboard }

/// A seat as it is kept in `agents.json`.
#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    pub name: String,
    pub kind: Kind,
    /// The program's command line, run by the shell in the world's folder.
    pub command: String,
    /// What the seat is told when it sits down: its goals, its character, its style of play. `@file` reads it from
    /// a file (relative to the world's folder).
    pub prompt: String,
    /// Asked every this many years, and sooner when something changes for its person.
    pub every: i64,
    /// When their person dies the seat goes on with their heir; otherwise it retires.
    pub heir: bool,
    /// How long a program has to answer a turn.
    pub timeout_s: u64,
    /// A paused seat is not asked; its person's standing orders hold.
    pub paused: bool,
    /// Told only what a person in the world would know (`immersion`): no levels, scores or ids, a dispatch in prose,
    /// and what came of its decisions in the second person. The game's screens still show everything.
    pub immersive: bool,
    /// The person it plays, once seated.
    pub person: Option<usize>,
}

impl Spec {
    pub fn program(name: &str, command: &str, prompt: &str) -> Spec {
        Spec { name: name.into(), kind: Kind::Program, command: command.into(), prompt: prompt.into(), every: 1, heir: true, timeout_s: 120, paused: false, immersive: false, person: None }
    }

    pub fn to_json(&self) -> Value {
        json!({"name": self.name, "kind": if self.kind == Kind::Keyboard { "keyboard" } else { "program" }, "command": self.command,
               "prompt": self.prompt, "every": self.every, "on_death": if self.heir { "heir" } else { "retire" }, "timeout_s": self.timeout_s,
               "paused": self.paused, "immersive": self.immersive, "person": self.person})
    }

    /// A seat from its JSON: refused, with the reason, when a field is the wrong kind or out of range.
    pub fn from_json(v: &Value) -> Result<Spec, String> {
        let o = v.as_object().ok_or("a seat is a JSON object")?;
        let s = |k: &str| -> Result<String, String> { match o.get(k) { None | Some(Value::Null) => Ok(String::new()), Some(Value::String(x)) => Ok(x.clone()), Some(x) => Err(format!("{k} should be text, not {x}")) } };
        let name = s("name")?.trim().to_string();
        if name.is_empty() { return Err("a seat needs a name".into()); }
        let kind = match s("kind")?.as_str() { "" | "program" => Kind::Program, "keyboard" | "you" => Kind::Keyboard, k => return Err(format!("kind {k}: a seat is a program or the keyboard")) };
        let command = s("command")?;
        if kind == Kind::Program && command.trim().is_empty() { return Err(format!("seat {name}: a program seat needs a command")); }
        let num = |k: &str, d: i64, lo: i64, hi: i64| -> Result<i64, String> {
            match o.get(k) { None | Some(Value::Null) => Ok(d), Some(x) => x.as_i64().filter(|n| (lo..=hi).contains(n)).ok_or(format!("{k} should be a whole number from {lo} to {hi}, not {x}")) }
        };
        let heir = match s("on_death")?.as_str() { "" | "heir" => true, "retire" => false, x => return Err(format!("on_death {x}: it is heir or retire")) };
        let person = match o.get("person") { None | Some(Value::Null) => None, Some(x) => Some(x.as_u64().ok_or(format!("person should be an id, not {x}"))? as usize) };
        Ok(Spec { name, kind, command, prompt: s("prompt")?, every: num("every", 1, 1, 1000)?, heir, timeout_s: num("timeout_s", 120, 1, 3600)? as u64,
                  paused: o.get("paused").and_then(|x| x.as_bool()).unwrap_or(false), immersive: o.get("immersive").and_then(|x| x.as_bool()).unwrap_or(false), person })
    }
}

/// A line from a program.
enum Line { Json(Value), Text(String), Closed }

/// A running program: its process, the line going to it and the lines coming from it.
struct Proc { child: Child, tx: Option<Sender<String>>, rx: Receiver<Line> }

/// A seat at the table, and how it stands now.
pub struct Seat {
    pub id: u64,
    pub spec: Spec,
    pub status: String,
    /// The latest words of whoever sits there (`say`).
    pub said: String,
    /// What came of their latest orders.
    pub last: Vec<String>,
    /// Everything said both ways, newest last, for the Agents tab.
    pub talk: VecDeque<String>,
    /// The year they are next asked.
    pub next: i64,
    /// What their person's situation looked like when they were last told (`signature`): a change asks them sooner.
    sig: String,
    /// The year they were last told the news, so the next turn tells only what is new.
    told: i64,
    pub turns: u64,
    /// Turns left unanswered, running.
    pub misses: u32,
    restarts: u32,
    proc: Option<Proc>,
    /// Its private journal: what it wrote for itself alone (`private` in an answer). It is never part of the world:
    /// it is kept beside the record in `agents/<seat>.private.jsonl`, shown on the Agents tab to whoever watches, and
    /// given back to the seat each turn as its own memory.
    pub private: Vec<(i64, String)>,
    /// What came of its last decisions, told in the second person, for an immersive seat's next dispatch.
    told_back: Vec<String>,
}

impl Seat {
    fn new(id: u64, spec: Spec) -> Seat {
        Seat { id, spec, status: "seated".into(), said: String::new(), last: vec![], talk: VecDeque::new(), next: i64::MIN, sig: String::new(), told: i64::MIN, turns: 0, misses: 0, restarts: 0, proc: None,
               private: vec![], told_back: vec![] }
    }
    fn hear(&mut self, line: String) {
        self.talk.push_back(line.chars().take(4000).collect());
        while self.talk.len() > TALK { self.talk.pop_front(); }
    }
    fn send(&mut self, v: &Value) -> bool {
        let ok = self.proc.as_ref().and_then(|p| p.tx.as_ref()).is_some_and(|tx| tx.send(v.to_string()).is_ok());
        if ok { self.hear(format!("→ {}", short(v))); }
        ok
    }
    fn stop(&mut self) {
        let Some(mut p) = self.proc.take() else { return };
        if let Some(tx) = p.tx.take() { let _ = tx.send(json!({"type": "bye"}).to_string()); }
        // closing the line to it ends its input; a program still running a moment later is ended
        let t = Instant::now();
        while t.elapsed() < Duration::from_millis(800) {
            if matches!(p.child.try_wait(), Ok(Some(_))) { return; }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = p.child.kill();
        let _ = p.child.wait();
    }
}

/// A message for the talk log: its type first, then the message cut short.
fn short(v: &Value) -> String {
    let t = v.to_string();
    let t = if t.chars().count() > 300 { format!("{}…", t.chars().take(300).collect::<String>()) } else { t };
    match v.get("type").and_then(|x| x.as_str()) { Some(k) => format!("{k}: {t}"), None => t }
}

/// The seats of one world.
pub struct Table {
    dir: PathBuf,
    pub seats: Mutex<Vec<Seat>>,
    next_id: AtomicU64,
    /// Set when a run stopped for a seat at the keyboard: its id, for the game to open the orders screen.
    pub your_turn: Mutex<Option<u64>>,
    /// Who the table is waiting on, and since when.
    pub waiting: Mutex<Option<(String, Instant)>>,
    /// Why `agents.json` could not be read, if it could not: then it is not written over.
    pub unreadable: Mutex<Option<String>>,
    /// Someone is at the keyboard to take a turn (the game's screen). Without them (`ageforge run`) a seat at the
    /// keyboard is passed over and its person's standing orders hold.
    pub keyboard: std::sync::atomic::AtomicBool,
    turn: AtomicU64,
}

impl Table {
    /// The seats in a world's folder (none if it has no `agents.json`).
    pub fn load(dir: &Path) -> Table {
        let t = Table { dir: dir.to_path_buf(), seats: Mutex::new(vec![]), next_id: AtomicU64::new(1), your_turn: Mutex::new(None),
                        waiting: Mutex::new(None), unreadable: Mutex::new(None), keyboard: std::sync::atomic::AtomicBool::new(false), turn: AtomicU64::new(0) };
        let path = dir.join(FILE);
        let Ok(text) = fs::read_to_string(&path) else { return t };
        let read = serde_json::from_str::<Value>(&text).map_err(|e| e.to_string()).and_then(|v| {
            let list = v.get("seats").and_then(|s| s.as_array()).cloned().ok_or("it has no list of seats")?;
            list.iter().map(Spec::from_json).collect::<Result<Vec<Spec>, String>>()
        });
        match read {
            Ok(specs) => { for spec in specs { t.add(spec); } }
            Err(e) => *lk(&t.unreadable) = Some(format!("{} could not be read ({e}); it is left as it is", path.display())),
        }
        t
    }

    /// Write the seats beside the record.
    pub fn save(&self) {
        if lk(&self.unreadable).is_some() { return; }
        let seats: Vec<Value> = lk(&self.seats).iter().map(|s| s.spec.to_json()).collect();
        let path = self.dir.join(FILE);
        if seats.is_empty() && !path.exists() { return; }
        let tmp = self.dir.join(format!("{FILE}.tmp"));
        let text = serde_json::to_string_pretty(&json!({"protocol": PROTOCOL, "seats": seats})).unwrap_or_default();
        if fs::write(&tmp, text).is_ok() { let _ = fs::rename(&tmp, &path); }
    }

    pub fn is_empty(&self) -> bool { lk(&self.seats).is_empty() }

    /// Seat someone; returns the seat's id.
    pub fn add(&self, spec: Spec) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let mut seat = Seat::new(id, spec);
        seat.private = read_private(&self.dir, &seat.spec.name);
        lk(&self.seats).push(seat);
        id
    }

    /// Take a seat away (its program is stopped). Returns what it was.
    pub fn remove(&self, id: u64) -> Option<Spec> {
        let mut seats = lk(&self.seats);
        let i = seats.iter().position(|s| s.id == id)?;
        let mut seat = seats.remove(i);
        drop(seats);
        seat.stop();
        Some(seat.spec)
    }

    pub fn set_paused(&self, id: u64, paused: bool) {
        if let Some(s) = lk(&self.seats).iter_mut().find(|s| s.id == id) {
            s.spec.paused = paused;
            s.status = if paused { "paused".into() } else { "seated".into() };
            if paused { s.stop(); } else { (s.misses, s.restarts, s.next) = (0, 0, i64::MIN); }
        }
    }

    /// Change what a seat is told and how often, between runs. A running program is started again, so it hears the
    /// new prompt.
    pub fn edit(&self, id: u64, f: impl FnOnce(&mut Spec)) {
        if let Some(s) = lk(&self.seats).iter_mut().find(|s| s.id == id) { f(&mut s.spec); s.stop(); s.next = i64::MIN; }
    }

    /// End every program (the world is closing).
    pub fn close(&self) { for s in lk(&self.seats).iter_mut() { s.stop(); } }

    // ---------------------------------------------------------------- a turn

    /// Ask the seats that are due for their orders, and give them to the world, before the year runs. Waits for the
    /// programs (each up to its time); a seat at the keyboard that is due stops the run instead, with the reason.
    pub fn consult(&self, s: &Session) -> Result<(), String> {
        if self.is_empty() { return Ok(()); }
        let n = self.turn.fetch_add(1, Ordering::SeqCst) + 1;
        let mut asked: Vec<(u64, Instant)> = vec![];
        {
            let st = lk(&s.world);
            let year = st.year;
            let ev = lk(&s.events);
            let mut seats = lk(&self.seats);
            // a seat at the keyboard first: the run stops for it, and the programs are asked when it goes on
            for seat in seats.iter_mut() {
                if seat.spec.paused || seat.spec.kind != Kind::Keyboard || !self.keyboard.load(Ordering::SeqCst) { continue; }
                let Some(c) = seat.spec.person.filter(|&c| alive(&st, c)) else { continue };
                let sig = signature(&st, c);
                // asked once a year at most: what their own orders changed (the road, a war) asks nothing again
                if seat.told == year { seat.sig = sig; continue; }
                if year < seat.next && sig == seat.sig { continue; }
                seat.next = year + seat.spec.every.max(1);
                seat.sig = sig;
                seat.told = year;
                seat.turns += 1;
                *lk(&self.your_turn) = Some(seat.id);
                return Err(format!("Your turn: {} ({})", crate::sheet::full_name(&st, c), seat.spec.name));
            }
            for seat in seats.iter_mut() {
                if seat.spec.paused || seat.spec.kind != Kind::Program { continue; }
                let Some(c) = seat.spec.person.filter(|&c| alive(&st, c)) else { continue };
                let sig = signature(&st, c);
                if seat.told == year { seat.sig = sig; continue; }
                if year < seat.next && sig == seat.sig { continue; }
                if seat.proc.is_none() && !self.start(seat, s, &st) { continue; }
                drain(seat);
                let news = news_for(&st, &ev, c, seat.told);
                let you = st.hand_view(c);
                let private: Vec<Value> = seat.private.iter().rev().take(PRIVATE_SHOWN).rev().map(|(y, t)| json!([y, t])).collect();
                let turn = if seat.spec.immersive {
                    let view = crate::immersion::view(&st, c, &you);
                    let (mem, heard) = (crate::immersion::memories(&you), crate::immersion::news(&news));
                    let told: Vec<String> = std::mem::take(&mut seat.told_back);
                    let tail: Vec<(i64, String)> = seat.private.iter().rev().take(PRIVATE_SHOWN).rev().cloned().collect();
                    json!({"type": "turn", "turn": n, "year": year, "dispatch": crate::immersion::dispatch(year, &view, &mem, &heard, &told, &tail),
                           "view": view, "memories": mem, "news": heard, "what_came_of_your_decisions": told, "private_journal": private, "timeout_s": seat.spec.timeout_s})
                } else {
                    json!({"type": "turn", "turn": n, "year": year, "you": you, "news": news, "private_journal": private,
                           "every": seat.spec.every, "timeout_s": seat.spec.timeout_s})
                };
                if !seat.send(&turn) { seat.status = "its program is not listening".into(); seat.proc = None; continue; }
                seat.sig = sig;
                seat.told = year;
                seat.turns += 1;
                seat.status = "thinking".into();
                asked.push((seat.id, Instant::now() + Duration::from_secs(seat.spec.timeout_s)));
            }
        }
        if asked.is_empty() { return Ok(()); }
        // the answers, as they come, each seat until its time is up; Stop ends the wait and the orders standing hold
        let names = { let seats = lk(&self.seats); asked.iter().filter_map(|(id, _)| seats.iter().find(|s| s.id == *id).map(|s| s.spec.name.clone())).collect::<Vec<_>>().join(", ") };
        *lk(&self.waiting) = Some((names, Instant::now()));
        let mut answers: Vec<(u64, Value)> = vec![];
        while !asked.is_empty() && !s.stop.load(Ordering::SeqCst) {
            {
                let mut seats = lk(&self.seats);
                asked.retain(|(id, until)| {
                    let Some(seat) = seats.iter_mut().find(|x| x.id == *id) else { return false };
                    match listen(seat, n) {
                        Heard::Orders(v) => { answers.push((*id, v)); false }
                        Heard::Gone => { seat.status = "its program ended".into(); seat.proc = None; false }
                        Heard::Nothing if Instant::now() >= *until => {
                            seat.misses += 1;
                            seat.status = format!("no answer in {} s; standing orders hold", seat.spec.timeout_s);
                            // a program that stopped answering costs every year its whole time: it is paused
                            if seat.misses >= MISSES {
                                seat.spec.paused = true;
                                seat.stop();
                                seat.status = format!("paused: no answer {MISSES} turns running; see agents/{}.log", file_name(&seat.spec.name));
                            }
                            false
                        }
                        Heard::Nothing => true,
                    }
                });
            }
            if !asked.is_empty() { std::thread::sleep(Duration::from_millis(25)); }
        }
        *lk(&self.waiting) = None;
        if answers.is_empty() { return Ok(()); }
        // the orders, given to the world and written into its record
        let mut st = lk(&s.world);
        let year = st.year;
        let mut seats = lk(&self.seats);
        for (id, v) in answers {
            let Some(seat) = seats.iter_mut().find(|x| x.id == id) else { continue };
            let Some(c) = seat.spec.person else { continue };
            seat.misses = 0;
            let mut results = vec![];
            seat.last.clear();
            let orders = v.get("orders").and_then(|o| o.as_array()).cloned().unwrap_or_default();
            for o in orders.iter().take(MAX_ORDERS) {
                let (act, a, r) = give(s, &mut st, c, o);
                let line = match &r { Ok(t) if t.is_empty() => format!("{act}: done"), Ok(t) => t.clone(), Err(e) => format!("{act} refused: {e}") };
                seat.last.push(line);
                if seat.spec.immersive {
                    let told = crate::immersion::outcome(&st, c, &act, &a, &r);
                    seat.told_back.push(told.clone());
                    results.push(match r { Ok(_) => json!({"ok": true, "told": told}), Err(_) => json!({"ok": false, "told": told}) });
                } else {
                    results.push(match r { Ok(t) => json!({"do": act, "ok": true, "said": t}), Err(e) => json!({"do": act, "ok": false, "error": e}) });
                }
            }
            // its private journal: never the world's, kept beside the record for whoever watches
            if let Some(text) = v.get("private").and_then(|x| x.as_str()).map(str::trim).filter(|x| !x.is_empty()) {
                let text: String = text.chars().take(PRIVATE_CHARS).collect();
                write_private(&self.dir, &seat.spec.name, year, &text);
                seat.private.push((year, text));
                if seat.private.len() > PRIVATE_KEPT { seat.private.remove(0); }
            }
            if orders.len() > MAX_ORDERS { results.push(json!({"ok": false, "error": format!("only the first {MAX_ORDERS} orders of a turn are given")})); }
            if let Some(say) = v.get("say").and_then(|x| x.as_str()).filter(|x| !x.trim().is_empty()) { seat.said = say.chars().take(SAY_CHARS).collect(); }
            // what the orders themselves changed does not bring the next turn early
            if alive(&st, c) { seat.sig = signature(&st, c); }
            let sleep = v.get("sleep").and_then(|x| x.as_i64()).unwrap_or(0).clamp(0, MAX_SLEEP);
            seat.next = year + seat.spec.every.max(1).max(sleep);
            seat.status = format!("answered in year {year}; next asked by year {}", seat.next);
            let reply = json!({"type": "results", "turn": n, "year": year, "results": results});
            seat.send(&reply);
        }
        Ok(())
    }

    /// After a year: a seat whose person died goes on with their heir, or retires. Called with the world held.
    pub fn after_year(&self, s: &Session, st: &mut State) {
        if self.is_empty() { return; }
        let mut changed = false;
        let mut seats = lk(&self.seats);
        for seat in seats.iter_mut() {
            let Some(c) = seat.spec.person else { continue };
            if alive(st, c) { continue; }
            let heir = if seat.spec.heir { heir_of(st, c) } else { None };
            let _ = s.order_on(st, "release", args(json!({"c": c})));
            let who = if st.chars.has(c) { crate::sheet::full_name(st, c) } else { format!("person {c}") };
            let why = if st.chars.has(c) { st.chars[c].cause.clone().unwrap_or_default() } else { String::new() };
            let next = heir.and_then(|h| s.order_on(st, "take", args(json!({"c": h, "seat": seat.spec.name}))).ok().map(|_| h));
            seat.send(&json!({"type": "death", "year": st.year, "person": c, "name": who, "cause": why,
                              "next": next.map(|h| json!({"id": h, "name": crate::sheet::full_name(st, h)}))}));
            match next {
                Some(h) => { seat.status = format!("{who} died; plays their heir now"); seat.spec.person = Some(h); seat.next = i64::MIN; seat.sig.clear(); }
                None => { seat.status = format!("{who} died; the seat is empty"); seat.spec.person = None; seat.stop(); }
            }
            seat.hear(format!("· {}", seat.status));
            changed = true;
        }
        drop(seats);
        if changed { self.save(); }
    }

    /// Start a seat's program and greet it. False, with the seat's status saying why, when it cannot be started.
    fn start(&self, seat: &mut Seat, s: &Session, st: &State) -> bool {
        if seat.restarts >= RESTARTS {
            seat.spec.paused = true;
            seat.status = format!("paused: its program ended {RESTARTS} times; see agents/{}.log", file_name(&seat.spec.name));
            return false;
        }
        seat.restarts += 1;
        match spawn(&self.dir, &seat.spec) {
            Ok(p) => seat.proc = Some(p),
            Err(e) => { seat.status = format!("cannot start it: {e}"); seat.spec.paused = seat.restarts >= RESTARTS; return false; }
        }
        let prompt = read_prompt(&self.dir, &seat.spec.prompt);
        let c = seat.spec.person.unwrap_or(NONE);
        let hello = if seat.spec.immersive {
            json!({
                "type": "hello", "protocol": PROTOCOL, "immersive": true, "prompt": prompt.as_ref().map(|p| p.as_str()).unwrap_or(""),
                "name": if alive(st, c) { crate::sheet::full_name(st, c) } else { String::new() }, "year": st.year,
                "decisions": {
                    "work": world::heroes::DEEDS.iter().map(|d| json!([d, crate::immersion::deed_phrase(d)])).collect::<Vec<_>>(),
                    "matters_of_rule": world::minds::POLICY.iter().map(|q| json!([q, crate::immersion::question_phrase(q)])).collect::<Vec<_>>(),
                    "heart": world::lives::AMBITIONS.iter().map(|a| json!([a.0, a.1])).collect::<Vec<_>>(),
                    "if_they_come_for_you": world::fates::ANSWERS,
                    "plot_against_your_ruler": [true, false],
                },
                "answer": {"type": "orders", "orders": [{"do": "deed", "deed": "study"}, {"do": "war", "on": "the name of a realm"}],
                           "say": "what you say aloud (optional)", "private": "what you write for yourself alone (optional)", "sleep": 0},
            })
        } else { json!({
            "type": "hello", "protocol": PROTOCOL, "seat": seat.spec.name, "prompt": prompt.as_ref().map(|p| p.as_str()).unwrap_or(""),
            "world": {"name": s.name(), "seed": s.seed(), "year": st.year},
            "person": {"id": c, "name": if alive(st, c) { crate::sheet::full_name(st, c) } else { String::new() }},
            "orders": world::agency::ORDERS.iter().filter(|o| AGENT_ORDERS.contains(&o.0)).map(|o| json!({"do": o.0, "takes": o.1})).collect::<Vec<_>>(),
            "deeds": world::heroes::DEEDS.iter().map(|d| json!([d, world::agency::deed_words(d)])).collect::<Vec<_>>(),
            "questions": world::minds::POLICY, "ambitions": world::lives::AMBITIONS.iter().map(|a| json!([a.0, a.1])).collect::<Vec<_>>(),
            "answer": {"type": "orders", "orders": [{"do": "deed", "deed": "hunt"}], "say": "a line for the table (optional)",
                       "private": "a private note to itself (optional)", "sleep": 0},
        }) };
        if let Err(e) = &prompt { seat.hear(format!("· the prompt could not be read: {e}")); }
        seat.send(&hello);
        true
    }
}

impl Drop for Table {
    fn drop(&mut self) { self.close(); }
}

/// What a seat heard while it was being waited on.
enum Heard { Orders(Value), Gone, Nothing }

/// Read what a program has said: its answer to turn `n`, or that it is gone, or nothing yet. Lines that are not an
/// answer (its notes, its words, an answer to an older turn) go to the talk log.
fn listen(seat: &mut Seat, n: u64) -> Heard {
    loop {
        let Some(p) = seat.proc.as_mut() else { return Heard::Gone };
        let line = match p.rx.try_recv() { Ok(l) => l, Err(std::sync::mpsc::TryRecvError::Empty) => return Heard::Nothing, Err(_) => Line::Closed };
        match line {
            Line::Closed => { seat.stop(); return Heard::Gone; }
            Line::Text(t) => seat.hear(format!("← {t}")),
            Line::Json(v) => {
                seat.hear(format!("← {}", short(&v)));
                let kind = v.get("type").and_then(|t| t.as_str()).unwrap_or("");
                if kind == "orders" && v.get("turn").and_then(|t| t.as_u64()).is_none_or(|t| t == n) { return Heard::Orders(v); }
                if let Some(say) = v.get("say").and_then(|x| x.as_str()).filter(|_| kind == "say") { seat.said = say.chars().take(SAY_CHARS).collect(); }
            }
        }
    }
}

/// Throw away what a program said since its last turn was answered, so a late answer is not taken for this turn's.
fn drain(seat: &mut Seat) {
    loop {
        let Some(p) = seat.proc.as_mut() else { return };
        match p.rx.try_recv() {
            Ok(Line::Json(v)) => seat.hear(format!("← (late) {}", short(&v))),
            Ok(Line::Text(t)) => seat.hear(format!("← {t}")),
            Ok(Line::Closed) | Err(std::sync::mpsc::TryRecvError::Disconnected) => { seat.stop(); return; }
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
        }
    }
}

/// One order from a program, given to the world in its person's name. Returns the order's name and what came of it.
fn give(s: &Session, st: &mut State, c: usize, o: &Value) -> (String, Map<String, Value>, Result<String, String>) {
    let Some(o) = o.as_object() else { return ("?".into(), Map::new(), Err("an order is a JSON object".into())) };
    let act = o.get("do").and_then(|x| x.as_str()).unwrap_or("").to_string();
    if !AGENT_ORDERS.contains(&act.as_str()) { return (act.clone(), Map::new(), Err(format!("there is no order {act:?}; the orders are {}", AGENT_ORDERS.join(", ")))); }
    let mut a: Map<String, Value> = o.iter().filter(|(k, v)| k.as_str() != "do" && k.as_str() != "c" && !v.is_null()).map(|(k, v)| (k.clone(), v.clone())).collect();
    // a leaning or a deed left out means back to the person's own nature
    if act == "deed" && !a.contains_key("deed") { a.insert("deed".into(), Value::Null); }
    if act == "policy" && !a.contains_key("lean") { a.insert("lean".into(), Value::Null); }
    // a realm may be named rather than numbered: the one of that name nearest to hand
    for key in ["on", "with"] {
        if let Some(name) = a.get(key).and_then(|x| x.as_str()).map(String::from) {
            match realm_named(st, c, &name) {
                Some(k) => { a.insert(key.into(), json!(k)); }
                None => return (act, a, Err(format!("there is no realm called {name}"))),
            }
        }
    }
    a.insert("c".into(), json!(c));
    let r = s.order_on(st, &act, a.clone());
    (act, a, r)
}

/// The realm called `name` (case aside) that person `c` has most to do with: one at war with theirs, then one in
/// reach of it, then any that stands.
fn realm_named(st: &State, c: usize, name: &str) -> Option<usize> {
    let want = name.trim().to_lowercase();
    let want = want.strip_prefix("realm ").unwrap_or(&want).to_string();
    let named: Vec<usize> = (0..st.realms.len()).filter(|&k| st.active(k) && st.realms[k].name.to_lowercase() == want).collect();
    let mine = if alive(st, c) { st.chars[c].realm } else { NONE };
    let at_war = |k: usize| mine < st.realms.len() && st.war[mine][k];
    named.iter().copied().find(|&k| at_war(k)).or_else(|| named.iter().copied().find(|&k| k != mine)).or(named.first().copied())
}

/// The longest private entry kept, the most kept in memory, and how many are given back each turn.
const PRIVATE_CHARS: usize = 4000;
const PRIVATE_KEPT: usize = 200;
const PRIVATE_SHOWN: usize = 8;

fn private_path(dir: &Path, seat: &str) -> PathBuf { dir.join("agents").join(format!("{}.private.jsonl", file_name(seat))) }

/// A seat's private journal, as kept beside the record.
fn read_private(dir: &Path, seat: &str) -> Vec<(i64, String)> {
    let Ok(t) = fs::read_to_string(private_path(dir, seat)) else { return vec![] };
    let mut v: Vec<(i64, String)> = t.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter_map(|x| Some((x["year"].as_i64()?, x["text"].as_str()?.to_string()))).collect();
    if v.len() > PRIVATE_KEPT { v.drain(..v.len() - PRIVATE_KEPT); }
    v
}

fn write_private(dir: &Path, seat: &str, year: i64, text: &str) {
    let _ = fs::create_dir_all(dir.join("agents"));
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(private_path(dir, seat)) { let _ = writeln!(f, "{}", json!({"year": year, "text": text})); }
}

fn args(v: Value) -> Map<String, Value> { v.as_object().cloned().unwrap_or_default() }

pub fn alive(st: &State, c: usize) -> bool { c != NONE && c < st.chars.len() && st.chars.has(c) && st.chars[c].alive }

/// What a person's situation is, in the few things that should bring a turn early when they change: a crown won or
/// lost, the road, another realm, a spouse lost, an ambition reached; for a ruler, a war begun or ended; for a hero,
/// a bad wound. (A realm's wars count for its ruler only: they change most years somewhere.)
fn signature(st: &State, c: usize) -> String {
    let ch = &st.chars[c];
    let rules = st.realm_ruled_by(c);
    let wars = rules.map(|k| (0..st.realms.len()).filter(|&o| st.war[k][o]).count()).unwrap_or(0);
    let spouse = ch.spouse != NONE && alive(st, ch.spouse);
    let hurt = ch.hero && ch.hp < 35.0;
    format!("{rules:?}|{}|{}|{wars}|{hurt}|{spouse}|{}", ch.hero, ch.realm, ch.ambition_met.is_some())
}

/// The chronicle since a seat was last told that names its person or their realm (newest last, twenty at most).
fn news_for(st: &State, ev: &[crate::session::Event], c: usize, since: i64) -> Vec<Value> {
    let ch = &st.chars[c];
    let realm = if ch.realm < st.realms.len() { st.realms[ch.realm].name.clone() } else { String::new() };
    let name = ch.name.clone();
    let mut out: Vec<Value> = ev.iter().rev().take_while(|e| e.year > since).filter(|e| e.major || e.text.contains(&name))
        .filter(|e| e.text.contains(&name) || (!realm.is_empty() && e.text.contains(&realm))).take(20).map(|e| json!([e.year, e.cat, e.text])).collect();
    out.reverse();
    out
}

/// Who a seat goes on with when its person dies: whoever took their throne, if of their house; else their eldest
/// living child, the grown first. Never someone another seat plays.
pub fn heir_of(st: &State, c: usize) -> Option<usize> {
    if !st.chars.has(c) { return None; }
    let ch = &st.chars[c];
    let free = |x: usize| alive(st, x) && !st.hands.contains_key(&x);
    let k = ch.realm;
    if ch.ruled.is_some() && k < st.realms.len() {
        let r = st.realms[k].ruler;
        if r != NONE && r != c && free(r) && st.chars[r].house == ch.house && ch.house != NONE { return Some(r); }
    }
    let y = st.year;
    let mut kids: Vec<usize> = ch.children.iter().copied().filter(|&x| x != c && free(x)).collect();
    kids.sort_by_key(|&x| (!st.chars[x].adult(y), st.chars[x].born, x));
    kids.first().copied()
}

/// A seat's prompt: as written, or read from the file an `@path` names.
fn read_prompt(dir: &Path, prompt: &str) -> Result<String, String> {
    let p = prompt.trim();
    let Some(path) = p.strip_prefix('@') else { return Ok(prompt.to_string()) };
    let path = Path::new(path.trim());
    let path = if path.is_absolute() { path.to_path_buf() } else { dir.join(path) };
    fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))
}

/// A seat's name as a file name.
pub fn file_name(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    let s = s.split('-').filter(|x| !x.is_empty()).collect::<Vec<_>>().join("-");
    if s.is_empty() { "seat".into() } else { s }
}

/// Run a seat's command through the shell, in the world's folder, with its standard error going to its log.
fn spawn(dir: &Path, spec: &Spec) -> Result<Proc, String> {
    let logs = dir.join("agents");
    fs::create_dir_all(&logs).map_err(|e| e.to_string())?;
    let log: File = OpenOptions::new().create(true).append(true).open(logs.join(format!("{}.log", file_name(&spec.name)))).map_err(|e| e.to_string())?;
    let mut cmd = if cfg!(windows) { let mut c = Command::new("cmd"); c.arg("/C").arg(&spec.command); c } else { let mut c = Command::new("sh"); c.arg("-c").arg(&spec.command); c };
    cmd.current_dir(dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::from(log))
        .env("AGEFORGE_SEAT", &spec.name).env("AGEFORGE_WORLD", dir);
    let mut child = cmd.spawn().map_err(|e| format!("{}: {e}", spec.command))?;
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else { let _ = child.kill(); return Err("no pipes to it".into()) };
    let (tx, wrx) = channel::<String>();
    let (rtx, rx) = channel::<Line>();
    let name = file_name(&spec.name);
    std::thread::Builder::new().name(format!("seat-out-{name}")).spawn(move || {
        for line in wrx { if writeln!(stdin, "{line}").and_then(|_| stdin.flush()).is_err() { break; } }
    }).map_err(|e| e.to_string())?;
    std::thread::Builder::new().name(format!("seat-in-{name}")).spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            let t = line.trim();
            if t.is_empty() { continue; }
            let msg = match serde_json::from_str::<Value>(t) { Ok(v) if v.is_object() => Line::Json(v), _ => Line::Text(t.chars().take(2000).collect()) };
            if rtx.send(msg).is_err() { return; }
        }
        let _ = rtx.send(Line::Closed);
    }).map_err(|e| e.to_string())?;
    Ok(Proc { child, tx: Some(tx), rx })
}

// ---------------------------------------------------------------- seating someone

/// Where the programs this game ships with live: `tools/agents` of the game's folder (`AGEFORGE_HOME`, or found
/// above the program itself).
pub fn agents_dir() -> Option<PathBuf> {
    if let Ok(h) = std::env::var("AGEFORGE_HOME") { let p = PathBuf::from(h).join("tools").join("agents"); if p.is_dir() { return Some(p); } }
    let exe = std::env::current_exe().ok()?;
    exe.ancestors().map(|a| a.join("tools").join("agents")).find(|p| p.is_dir())
}

/// The programs this game ships with: (label, command, what it is).
pub fn presets() -> Vec<(String, String, String)> {
    let mut out = vec![];
    if let Some(d) = agents_dir() {
        let py = if cfg!(windows) { "python" } else { "python3" };
        let q = |f: &str| format!("{py} \"{}\"", d.join(f).display());
        out.push(("Claude".into(), q("claude_agent.py"), "asks Claude each turn (pip install anthropic; ant auth login or ANTHROPIC_API_KEY)".into()));
        out.push(("Random player".into(), q("random_agent.py"), "plays at random within the rules: for trying the table out".into()));
    }
    out.push(("Your own command".into(), String::new(), "any program that speaks tools/agents/PROTOCOL.md".into()));
    out
}

/// Who a new seat plays.
#[derive(Clone, Debug)]
pub enum Pick {
    /// Someone grown and alive whom nobody plays, drawn at random.
    Living,
    /// A newcomer with a random people, realm, calling and origin, set down in the world.
    Newcomer,
    /// This person.
    Person(usize),
    /// A newcomer as designed (the arguments of the god act `create_character`).
    Design(Map<String, Value>),
}

impl Pick {
    /// From a seat file's `character`: "random", "newcomer", a number, or an object of `create_character` arguments.
    pub fn from_json(v: &Value) -> Result<Pick, String> {
        match v {
            Value::Null => Ok(Pick::Living),
            Value::String(s) if s == "random" || s == "living" => Ok(Pick::Living),
            Value::String(s) if s == "newcomer" || s == "random-newcomer" => Ok(Pick::Newcomer),
            Value::Number(n) => n.as_u64().map(|c| Pick::Person(c as usize)).ok_or_else(|| format!("character {n}: not a person's id")),
            Value::Object(o) => Ok(Pick::Design(o.clone())),
            _ => Err(format!("character {v}: it is \"random\", \"newcomer\", a person's id, or the design of a person")),
        }
    }
}

/// Find or make the person a new seat plays, then seat them: the acts are the world's (written into its record), and
/// the seat goes on the table. Returns the person. The world must not be running years.
pub fn seat(s: &Session, mut spec: Spec, pick: Pick, dice: &mut crate::god::Dice) -> Result<usize, String> {
    let c = match pick {
        Pick::Person(c) => c,
        Pick::Living => {
            let st = lk(&s.world);
            let y = st.year;
            let free: Vec<usize> = st.living.iter().copied().filter(|&c| alive(&st, c) && st.chars[c].adult(y) && !st.hands.contains_key(&c)).collect();
            if free.is_empty() { return Err("nobody grown is left whom nobody plays".into()); }
            free[dice.below(free.len())]
        }
        Pick::Newcomer => { let a = newcomer(s, dice)?; made(s.god("create_character", a)?)? }
        Pick::Design(mut a) => { a.insert("track".into(), json!(true)); made(s.god("create_character", a)?)? }
    };
    {
        let st = lk(&s.world);
        if !alive(&st, c) { return Err(format!("person {c} is not alive")); }
        if let Some((_, seat)) = st.hands_list().into_iter().find(|(x, _)| *x == c) { return Err(format!("{} is played by {seat} already", crate::sheet::full_name(&st, c))); }
    }
    s.order("take", args(json!({"c": c, "seat": spec.name})))?;
    spec.person = Some(c);
    s.table.add(spec);
    s.table.save();
    Ok(c)
}

/// The id a `create_character` act answers with.
fn made(t: String) -> Result<usize, String> { t.trim().parse().map_err(|_| format!("the person was not made: {t}")) }

/// The arguments for a newcomer drawn at random: a people with a realm standing, one of its realms, a calling from
/// the presets (not the hero of legend), a name of their people, an age just past coming of age, and an origin.
fn newcomer(s: &Session, dice: &mut crate::god::Dice) -> Result<Map<String, Value>, String> {
    let st = lk(&s.world);
    let realms: Vec<usize> = (0..st.realms.len()).filter(|&k| st.active(k) && !st.alive_towns_of(k).is_empty()).collect();
    if realms.is_empty() { return Err("no realm stands to set a newcomer down in".into()); }
    let k = realms[dice.below(realms.len())];
    let people = st.realms[k].people.min(3);
    let female = dice.below(2) == 0;
    let callings: Vec<_> = crate::god::ARCHETYPES.iter().filter(|a| a.0 != "Hero of legend").collect();
    let &&(_, cls, lvl, stats, pers, genes, _, _, hero) = &callings[dice.below(callings.len())];
    let origins = world::lives::ORIGINS;
    let origin = origins[dice.below(origins.len())];
    let age = world::tables::ADULT[people] as i64 + dice.below(12) as i64;
    let mut a = Map::new();
    a.insert("name".into(), json!(crate::god::random_name(dice, people, female)));
    a.insert("people".into(), json!(people));
    a.insert("female".into(), json!(female));
    a.insert("age".into(), json!(age));
    a.insert("realm".into(), json!(k));
    a.insert("cls".into(), json!(cls));
    a.insert("level".into(), json!(lvl.min(8)));
    a.insert("attrs".into(), Value::Object(world::tables::ATTRS.iter().zip(stats.iter()).map(|(n, v)| (n.to_string(), json!(*v as f64))).collect()));
    a.insert("personality".into(), json!(pers));
    a.insert("genetic".into(), json!(genes));
    a.insert("hero".into(), json!(hero));
    a.insert("origin".into(), json!(origin));
    a.insert("track".into(), json!(true));
    Ok(a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use regex::Regex;
    use std::sync::Arc;

    fn world(tag: &str) -> (PathBuf, Arc<Session>) {
        let dir = std::env::temp_dir().join(format!("ageforge-agents-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let s = Session::create(&dir, tag, 5, 120, 68).unwrap();
        s.advance(15, false);
        wait(&s);
        (dir, s)
    }

    fn wait(s: &Arc<Session>) { while s.running.load(Ordering::SeqCst) { std::thread::sleep(Duration::from_millis(20)); } }

    /// A program, in the shell, that answers every turn with the same orders.
    fn answering(orders: &str) -> String {
        format!(r#"while IFS= read -r line; do case "$line" in *'"type":"turn"'*) echo '{{"type":"orders","orders":{orders},"say":"as told","sleep":0}}';; esac; done"#)
    }

    #[test]
    fn a_seat_reads_back_as_it_was_written_and_nonsense_is_refused() {
        let mut a = Spec::program("Alpha", "python3 x.py", "Be bold.\nBe kind.");
        a.every = 7; a.heir = false; a.timeout_s = 9; a.person = Some(12); a.paused = true;
        assert_eq!(Spec::from_json(&a.to_json()).unwrap(), a);
        let mut k = Spec::program("Me", "", ""); k.kind = Kind::Keyboard;
        assert_eq!(Spec::from_json(&k.to_json()).unwrap(), k);
        for bad in [json!(3), json!({}), json!({"name": " "}), json!({"name": "A"}), json!({"name": "A", "command": "x", "every": 0}),
                    json!({"name": "A", "command": "x", "kind": "robot"}), json!({"name": "A", "command": "x", "on_death": "haunt"}),
                    json!({"name": "A", "command": "x", "timeout_s": "soon"}), json!({"name": "A", "command": 4})] {
            assert!(Spec::from_json(&bad).is_err(), "{bad} was taken");
        }
        assert!(matches!(Pick::from_json(&json!("random")), Ok(Pick::Living)));
        assert!(matches!(Pick::from_json(&json!("newcomer")), Ok(Pick::Newcomer)));
        assert!(matches!(Pick::from_json(&json!(42)), Ok(Pick::Person(42))));
        assert!(matches!(Pick::from_json(&json!({"name": "X"})), Ok(Pick::Design(_))));
        assert!(Pick::from_json(&json!(true)).is_err());
        assert_eq!(file_name("The Red Queen!"), "the-red-queen");
        assert_eq!(file_name("***"), "seat");
    }

    #[cfg(unix)]
    #[test]
    fn a_program_plays_its_person_and_the_world_replays_its_orders() {
        let (dir, s) = world("plays");
        let mut dice = crate::god::Dice::seeded(1);
        let spec = Spec::program("Scribe", &answering(r#"[{"do":"journal","text":"A line from the table."},{"do":"fly"}]"#), "Write.");
        let c = seat(&s, spec, Pick::Living, &mut dice).unwrap();
        let mut d2 = Spec::program("Newcomer", &answering("[]"), "");
        d2.every = 2;
        let n = seat(&s, d2, Pick::Newcomer, &mut dice).unwrap();
        assert!(lk(&s.world).hands.contains_key(&c) && lk(&s.world).hands.contains_key(&n));
        assert!(seat(&s, Spec::program("Twice", "true", ""), Pick::Person(c), &mut dice).is_err(), "someone was seated twice");
        s.advance(3, false);
        wait(&s);
        let ops = lk(&s.meta)["ops"].as_array().unwrap().clone();
        let journal: Vec<&Value> = ops.iter().filter(|o| o[0] == "order" && o[1] == "journal").collect();
        let alive_years = { let st = lk(&s.world); if st.chars[c].alive { 3 } else { 1 } };
        assert!(journal.len() >= alive_years.min(1), "no order of the program reached the record: {ops:?}");
        assert!(ops.iter().any(|o| o[0] == "order" && o[1] == "take"), "the seating is not in the record");
        {
            let seats = lk(&s.table.seats);
            let scribe = seats.iter().find(|x| x.spec.name == "Scribe").unwrap();
            assert!(scribe.last.iter().any(|l| l.contains("fly refused")), "a bad order was not refused: {:?}", scribe.last);
            assert!(scribe.talk.iter().any(|l| l.starts_with("→ hello:")), "the program was not greeted: {:?}", scribe.talk);
        }
        let st = lk(&s.world);
        if st.chars[c].alive { assert!(st.chars[c].journal.iter().any(|j| j.2 == "A line from the table.")); }
        drop(st);
        // the seats are kept beside the record, and the record grows the same world again
        let kept: Value = serde_json::from_str(&fs::read_to_string(dir.join(FILE)).unwrap()).unwrap();
        assert_eq!(kept["seats"].as_array().unwrap().len(), 2);
        s.save();
        let snap = { let st = lk(&s.world); st.to_snapshot("") };
        drop(s);
        let _ = fs::remove_file(dir.join(crate::session::SNAPSHOT));
        let again = Session::load(&dir).unwrap();
        assert_eq!(lk(&again.world).to_snapshot(""), snap, "the record with its orders did not grow the same world");
        assert_eq!(lk(&again.table.seats).len(), 2, "the seats did not come back with the world");
        drop(again);
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_never_answers_is_paused_and_the_years_go_on() {
        let (dir, s) = world("silent");
        let mut dice = crate::god::Dice::seeded(2);
        let mut spec = Spec::program("Silent", "cat > /dev/null", "");
        spec.timeout_s = 1;
        seat(&s, spec, Pick::Living, &mut dice).unwrap();
        let from = s.year_now.load(Ordering::SeqCst);
        // its person may die in the meantime; the run goes on to the end either way
        let mut left = 7;
        while left > 0 {
            s.advance(left, false);
            wait(&s);
            left = from + 7 - s.year_now.load(Ordering::SeqCst);
        }
        let seats = lk(&s.table.seats);
        let silent = &seats[0];
        assert!(silent.spec.paused || silent.spec.person.is_none(), "a silent program was not paused: {}", silent.status);
        if silent.spec.paused { assert!(silent.misses >= MISSES, "paused after {} misses", silent.misses); }
        drop(seats);
        drop(s);
        let _ = fs::remove_dir_all(&dir);
    }

    /// An immersive seat is told its life in words: its dispatch has no levels, scores, class tags or game words, and
    /// what it writes for itself alone is kept beside the record and given back to it, never put into the world.
    #[cfg(unix)]
    #[test]
    fn an_immersive_seat_hears_words_and_keeps_a_private_journal() {
        let (dir, s) = world("immersive");
        let mut dice = crate::god::Dice::seeded(3);
        let prog = r#"while IFS= read -r line; do printf '%s\n' "$line" >> heard.log; case "$line" in *'"type":"turn"'*) echo '{"type":"orders","orders":[{"do":"journal","text":"Seen and noted."}],"private":"No one must know I doubt the king.","sleep":0}';; esac; done"#;
        let mut spec = Spec::program("Quiet", prog, "Live well.");
        spec.immersive = true;
        let c = seat(&s, spec, Pick::Living, &mut dice).unwrap();
        s.advance(3, false);
        wait(&s);
        let heard = fs::read_to_string(dir.join("heard.log")).unwrap();
        let lines: Vec<Value> = heard.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
        let hello = lines.iter().find(|v| v["type"] == "hello").expect("no greeting");
        assert_eq!(hello["immersive"], json!(true));
        assert!(hello.get("seat").is_none() && hello.get("orders").is_none(), "the greeting speaks of seats and orders: {hello}");
        let turns: Vec<&Value> = lines.iter().filter(|v| v["type"] == "turn").collect();
        assert!(!turns.is_empty(), "no turn was sent");
        let tag = Regex::new(r"\((?:Human|Elf|Dwarf|Orc) [^()]*\d+\)|\blevel\b|\(legitimacy|\*\*God").unwrap();
        for t in &turns {
            let d = t["dispatch"].as_str().expect("an immersive turn has no dispatch");
            assert!(!tag.is_match(d), "the dispatch speaks of levels or the gods' acts: {d}");
            assert!(t.get("you").is_none(), "an immersive turn carries the full view");
            for k in ["level", "renown", "gold", "hp", "magic_tier", "id"] { assert!(t["view"].get(k).is_none(), "the view gives {k}"); }
        }
        // the private journal: on disk, given back, and nowhere in the world or its record
        let private = fs::read_to_string(dir.join("agents").join("quiet.private.jsonl")).unwrap();
        assert!(private.contains("No one must know I doubt the king."));
        if turns.len() > 1 { assert!(turns.last().unwrap()["dispatch"].as_str().unwrap().contains("No one must know"), "the private journal is not given back"); }
        let ops = lk(&s.meta)["ops"].to_string();
        assert!(!ops.contains("doubt the king"), "the private journal reached the record");
        assert!(!lk(&s.world).chars[c].journal.iter().any(|j| j.2.contains("doubt the king")), "the private journal reached the world");
        // what came of its decisions is told in its own terms
        let results = lines.iter().rfind(|v| v["type"] == "results").expect("no results");
        assert!(results["results"][0]["told"].is_string(), "results are not told: {results}");
        drop(s);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_realm_may_be_named() {
        let (dir, s) = world("named");
        let st = lk(&s.world);
        let k = (0..st.realms.len()).find(|&k| st.active(k)).unwrap();
        let name = st.realms[k].name.clone();
        let c = st.living.iter().copied().find(|&c| alive(&st, c)).unwrap();
        assert!(realm_named(&st, c, &name.to_uppercase()).is_some_and(|x| st.realms[x].name == name));
        assert_eq!(realm_named(&st, c, "the Kingdom of Nowhere At All"), None);
        drop(st);
        drop(s);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_seat_goes_on_with_the_heir() {
        let (dir, s) = world("heir");
        let st = lk(&s.world);
        // someone with a living child whom nobody plays
        let c = st.living.iter().copied().find(|&c| st.chars[c].alive && st.chars[c].children.iter().any(|&k| alive(&st, k)));
        let Some(c) = c else { return };
        let h = heir_of(&st, c).expect("a parent of a living child has no heir");
        assert!(alive(&st, h) && h != c);
        drop(st);
        drop(s);
        let _ = fs::remove_dir_all(&dir);
    }
}
