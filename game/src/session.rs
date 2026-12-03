//! A world in play: its folder, its record, its chronicle, and the thread its years run on.
//!
//! A world is saved as a record, not an image: `meta.json` keeps the seed, every run of years and every act of the
//! gods, in order. The world is deterministic, so loading replays the record and arrives at exactly the same world.
//! While years run on the worker thread it holds the world one year at a time; the screens take it only between
//! years (`try_lock`), and show what they last drew in the meantime, so they never see a world mid-step.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Once};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use world::state::State;

use crate::events::classify;

/// The version of the world's rules. A world saved under other rules would replay into a different world from the
/// one its chronicle describes, so it is not opened: its books and maps stay readable in its folder.
pub const RULES_VERSION: i64 = world::RULES_VERSION;

/// How often a run in progress writes its record, so a crash or a kill loses at most this much.
const SAVE_EVERY: Duration = Duration::from_secs(2);

/// The name of the thread the years run on; a panic there is caught and reported instead of ending the program.
const WORKER: &str = "ageforge-years";

static LAST_PANIC: Mutex<Option<String>> = Mutex::new(None);
static HOOK: Once = Once::new();

/// A lock that outlives a panic elsewhere: the data behind it is still read, never left to wedge the screens.
pub fn lk<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }

/// Panics on the years thread are kept for the message line; every other panic goes to the hook already in place
/// (the terminal's, which restores the screen).
fn install_hook() {
    HOOK.call_once(|| {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if thread::current().name() == Some(WORKER) {
                let what = info.payload().downcast_ref::<&str>().map(|s| s.to_string())
                    .or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_else(|| "unknown failure".into());
                let at = info.location().map(|l| format!(" at {}:{}", l.file(), l.line())).unwrap_or_default();
                *lk(&LAST_PANIC) = Some(format!("{what}{at}"));
            } else {
                prev(info);
            }
        }));
    });
}

/// True when the folder holds a world: a meta.json this game wrote.
pub fn is_world_dir(dir: &Path) -> bool {
    fs::read_to_string(dir.join("meta.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .is_some_and(|m| m.get("seed").is_some() && m.get("ops").is_some() && m.get("engine").is_some())
}

/// The files a world writes. Clearing a world for a fresh start removes these and nothing else, so anything a player
/// keeps beside them survives.
pub fn clear_world_dir(dir: &Path) -> std::io::Result<()> {
    if !is_world_dir(dir) { return Err(std::io::Error::other(format!("{} holds no world", dir.display()))); }
    // the maps first and meta.json last, so a failure part-way leaves a folder that is still known as a world
    let maps = dir.join("maps");
    if maps.is_dir() {
        for e in fs::read_dir(&maps)?.flatten() {
            let p = e.path();
            if p.is_file() && crate::books::is_written_map(&e.file_name().to_string_lossy()) { fs::remove_file(p)?; }
        }
        let _ = fs::remove_dir(&maps);
    }
    for name in crate::books::WRITTEN.iter().filter(|&&n| n != "meta.json") {
        let p = dir.join(name);
        if p.is_file() { fs::remove_file(p)?; }
    }
    let meta = dir.join("meta.json");
    if meta.is_file() { fs::remove_file(meta)?; }
    Ok(())
}

pub const PRESETS: [i64; 9] = [1, 5, 10, 50, 100, 200, 300, 500, 1000];
pub const SIZES: [(&str, usize, usize); 3] = [("Small (240 x 135)", 240, 135), ("Standard (480 x 270)", 480, 270), ("Huge (640 x 360)", 640, 360)];

#[derive(Clone)]
pub struct Event {
    pub year: i64,
    pub cat: &'static str,
    pub major: bool,
    pub text: String,
}

pub struct Session {
    pub dir: PathBuf,
    pub meta: Mutex<Value>,
    pub world: Mutex<State>,
    pub events: Mutex<Vec<Event>>,
    ev_index: Mutex<usize>,
    pub running: AtomicBool,
    pub stop: AtomicBool,
    pub done: AtomicI64,
    pub total: AtomicI64,
    pub year_now: AtomicI64,
    pub message: Mutex<Option<String>>,
    /// Set when a year failed part-way: the world in memory is no longer trusted, so it takes no more years or acts.
    pub broken: AtomicBool,
    /// Raised by a screen that wants to read the world while years run. The years thread then waits a moment
    /// between years, because a plain mutex is not fair and it would otherwise take the world back at once.
    pub want_view: AtomicBool,
    /// An act of the gods has changed the world since its books were last written; they are written when it closes.
    pub books_stale: AtomicBool,
}

/// Where worlds are kept: $AGEFORGE_WORLDS, else the repository's worlds/ (next to target/), else ./worlds.
pub fn worlds_root() -> PathBuf {
    if let Ok(p) = std::env::var("AGEFORGE_WORLDS").or_else(|_| std::env::var("REALM_WORLDS")) { return PathBuf::from(p); }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(repo) = exe.ancestors().find(|a| a.join("Cargo.toml").exists() && a.join("core").exists()) { return repo.join("worlds"); }
    }
    PathBuf::from("worlds")
}

pub fn slug(name: &str) -> String {
    let s: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let s = s.split('-').filter(|x| !x.is_empty()).collect::<Vec<_>>().join("-");
    if s.is_empty() { "world".into() } else { s }
}

/// Every world on disk: (folder, its meta.json).
pub fn list_worlds() -> Vec<(PathBuf, Value)> {
    let root = worlds_root();
    let _ = fs::create_dir_all(&root);
    let mut out = vec![];
    if let Ok(rd) = fs::read_dir(&root) {
        for e in rd.flatten() {
            let m = e.path().join("meta.json");
            if let Ok(t) = fs::read_to_string(&m) { if let Ok(v) = serde_json::from_str::<Value>(&t) { out.push((e.path(), v)); } }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// The most years a record may claim. A step is replayed in full before the world opens, so a damaged count (a
/// stray digit, 9223372036854775807) would otherwise replay for ever with no word to the player.
pub const MAX_RECORD_YEARS: i64 = 1_000_000;

fn found(meta: &Value) -> Result<State, String> {
    // The seed and the size are the world: with any of them unreadable there is no telling which world this was, and
    // guessing (seed 1, 480 x 270) would open a different one and write its chronicle and books over the real ones.
    let whole = |k: &str| meta[k].as_u64().ok_or_else(|| format!("its meta.json has no readable {k} ({}); nothing was changed", meta[k]));
    let (seed, w, h) = (whole("seed")?, whole("width")?, whole("height")?);
    if !(16..=4096).contains(&w) || !(16..=4096).contains(&h) { return Err(format!("its size, {w} x {h}, is outside 16 to 4096 a side")); }
    let (s, i) = world::engine::seed_state(seed);
    let st = State::new_world(w as usize, h as usize, s, i);
    // On the smallest maps a seed can leave no land where any people could settle; such a world cannot run a year.
    if st.realms.is_empty() { return Err(format!("seed {seed} at {w} x {h} leaves no land for any people to settle; choose a larger world or another seed")); }
    Ok(st)
}

impl Session {
    fn wrap(dir: PathBuf, meta: Value, st: State) -> Arc<Session> {
        let year = st.year;
        Arc::new(Session { dir, meta: Mutex::new(meta), world: Mutex::new(st), events: Mutex::new(vec![]), ev_index: Mutex::new(0),
                           running: AtomicBool::new(false), stop: AtomicBool::new(false), done: AtomicI64::new(0), total: AtomicI64::new(0),
                           year_now: AtomicI64::new(year), message: Mutex::new(None), broken: AtomicBool::new(false), want_view: AtomicBool::new(false), books_stale: AtomicBool::new(false) })
    }

    /// A new world in the worlds folder, named after `name`.
    pub fn new(name: &str, seed: u64, width: usize, height: usize) -> std::io::Result<Arc<Session>> {
        let root = worlds_root();
        let mut dir = root.join(slug(name));
        let mut n = 2;
        while dir.exists() { dir = root.join(format!("{}-{n}", slug(name))); n += 1; }
        Self::create(&dir, name, seed, width, height)
    }

    /// A new world in a folder of your choosing.
    pub fn create(dir: &Path, name: &str, seed: u64, width: usize, height: usize) -> std::io::Result<Arc<Session>> {
        let meta = json!({"name": name, "seed": seed, "width": width, "height": height, "created": now_text(), "year": 0, "ended": false,
                          "advances": [], "ops": [], "engine": "rust", "rules": RULES_VERSION, "tracked": []});
        // founded before anything is written, so a world that cannot be founded leaves no half-made folder behind
        let st = found(&meta).map_err(std::io::Error::other)?;
        fs::create_dir_all(dir.join("maps"))?;
        fs::write(dir.join("chronicle.md"), format!("# The Chronicle of {name} (seed {seed})\n\n"))?;
        fs::write(dir.join("details.md"), "")?;
        let s = Self::wrap(dir.to_path_buf(), meta, st);
        { let st = lk(&s.world); s.flush(&st); }
        s.save();
        Ok(s)
    }

    /// Open a saved world: found it from its seed and replay its record.
    pub fn load(dir: &Path) -> Result<Arc<Session>, String> {
        let text = fs::read_to_string(dir.join("meta.json")).map_err(|e| e.to_string())?;
        let meta: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        if meta["engine"].as_str() != Some("rust") {
            return Err("it was grown by the old engine, which the game no longer runs; its books and maps are still in its folder".into());
        }
        let rules = meta["rules"].as_i64().unwrap_or(1);
        if rules != RULES_VERSION {
            return Err(format!("it was grown under rules {rules}, and this build runs rules {RULES_VERSION}: replayed, it would grow into a different \
                                world from the one its chronicle tells. Its books and maps are still in its folder; a new world with the same seed \
                                shows that seed under the new rules"));
        }
        // The record is read whole before a year of it is replayed: a record that is not a list, or that claims more
        // years than any world has run, is refused here, with the folder untouched.
        let Some(ops) = meta["ops"].as_array().cloned() else { return Err(format!("its meta.json has no readable record (ops is {}); nothing was changed", meta["ops"])) };
        let claimed = ops.iter().filter(|op| op[0] == "step").fold(0i64, |n, op| n.saturating_add(op[1].as_i64().unwrap_or(0).max(0)));
        if claimed > MAX_RECORD_YEARS { return Err(format!("its record claims {claimed} years, more than the {MAX_RECORD_YEARS} a world can hold; nothing was changed")); }
        let mut st = found(&meta)?;
        // Acts are recorded as they were attempted, so one that failed in play fails the same way here and the world
        // comes out the same. Only a record that does not parse is an error.
        let mut failed = 0;
        for op in ops {
            let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<(), String> {
                match op[0].as_str() {
                    Some("step") => match op[1].as_i64() {
                        Some(n) if n >= 0 => st.run_years(n),
                        _ => return Err(format!("its record holds a step it cannot read: {op}")),
                    },
                    Some("god") => match (op[1].as_str(), op[2].as_object()) {
                        (Some(act), Some(args)) => { if st.god_act(act, args).is_err() { failed += 1; } }
                        _ => return Err(format!("its record holds an act it cannot read: {op}")),
                    },
                    _ => return Err(format!("its record holds an entry it cannot read: {op}")),
                }
                Ok(())
            }));
            match done {
                Ok(r) => r?,
                Err(_) => return Err(format!("the world broke while replaying its record at {op}; its books and maps are still in its folder")),
            }
        }
        let s = Self::wrap(dir.to_path_buf(), meta, st);
        if failed > 0 { *lk(&s.message) = Some(format!("Replayed. {failed} act(s) of the gods in its record did nothing, as they did when first tried.")); }
        {
            // The chronicle on disk is rewritten from the replayed record: after a crash or a kill it may run past the
            // last save, and appending to it would tell those years twice.
            let st = lk(&s.world);
            s.rewrite_chronicle(&st).map_err(|e| e.to_string())?;
            let mut ev = lk(&s.events);
            for ((y, minor, t), kind) in st.log.iter().zip(st.log_kind.iter()) { ev.push(Event { year: *y, cat: cat_of(kind, t), major: !minor, text: t.clone() }); }
            *lk(&s.ev_index) = st.log.len();
        }
        Ok(s)
    }

    pub fn name(&self) -> String { lk(&self.meta)["name"].as_str().unwrap_or("").to_string() }
    pub fn seed(&self) -> u64 { lk(&self.meta)["seed"].as_u64().unwrap_or(0) }
    pub fn ended(&self) -> bool { lk(&self.meta)["ended"].as_bool().unwrap_or(false) }

    pub fn save(&self) {
        let year = self.year_now.load(Ordering::SeqCst);
        let text = {
            let mut m = lk(&self.meta);
            m["year"] = json!(year);
            serde_json::to_string_pretty(&*m).unwrap_or_default()
        };
        let tmp = self.dir.join("meta.json.tmp");
        if fs::write(&tmp, text).is_ok() { let _ = fs::rename(&tmp, self.dir.join("meta.json")); }
    }

    fn record(&self, op: Value) {
        let mut m = lk(&self.meta);
        if !m["ops"].is_array() { m["ops"] = json!([]); }
        let Some(ops) = m["ops"].as_array_mut() else { return };
        if op[0] == "step" {
            if let Some(last) = ops.last_mut() {
                if last[0] == "step" { let n = last[1].as_i64().unwrap_or(0) + op[1].as_i64().unwrap_or(0); last[1] = json!(n); return; }
            }
        }
        ops.push(op);
    }

    /// The chronicle and the details written whole from the world's record.
    fn rewrite_chronicle(&self, st: &State) -> std::io::Result<()> {
        let (name, seed) = (self.name(), self.seed());
        let mut c = format!("# The Chronicle of {name} (seed {seed})\n\n");
        let mut d = String::new();
        for (y, minor, t) in &st.log {
            let line = format!("- **Year {y}.** {t}\n");
            if *minor { d += &line } else { c += &line }
        }
        fs::write(self.dir.join("chronicle.md"), c)?;
        fs::write(self.dir.join("details.md"), d)
    }

    /// New chronicle entries into the files and the event log.
    fn flush(&self, st: &State) {
        let mut idx = lk(&self.ev_index);
        if *idx >= st.log.len() { return; }
        let open = |n: &str| OpenOptions::new().create(true).append(true).open(self.dir.join(n));
        let (mut cf, mut df) = (open("chronicle.md").ok(), open("details.md").ok());
        let mut ev = lk(&self.events);
        for ((y, minor, t), kind) in st.log[*idx..].iter().zip(st.log_kind[*idx..].iter()) {
            let line = format!("- **Year {y}.** {t}\n");
            if *minor { if let Some(f) = df.as_mut() { let _ = f.write_all(line.as_bytes()); } }
            else if let Some(f) = cf.as_mut() { let _ = f.write_all(line.as_bytes()); }
            ev.push(Event { year: *y, cat: cat_of(kind, t), major: !minor, text: t.clone() });
        }
        *idx = st.log.len();
    }

    /// Run the world forward on a worker thread; `stop` ends it at the end of the current year.
    pub fn advance(self: &Arc<Self>, years: i64) {
        if self.broken.load(Ordering::SeqCst) {
            *lk(&self.message) = Some("This world broke during a year and takes no more; reopen it to replay its record.".into());
            return;
        }
        if self.running.swap(true, Ordering::SeqCst) { return; }
        if self.ended() { self.running.store(false, Ordering::SeqCst); return; }
        install_hook();
        self.stop.store(false, Ordering::SeqCst);
        self.done.store(0, Ordering::SeqCst);
        self.total.store(years, Ordering::SeqCst);
        let s = Arc::clone(self);
        let spawned = thread::Builder::new().name(WORKER.into()).spawn(move || {
            let t0 = Instant::now();
            let start = s.year_now.load(Ordering::SeqCst);
            let mut saved = Instant::now();
            let mut broke = None;
            for n in 0..years {
                if s.stop.load(Ordering::SeqCst) { break; }
                let mut st = lk(&s.world);
                // The guard lives outside the closure, so a panic inside it neither poisons the lock nor kills the thread.
                let year = st.year + 1;
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| st.run_years(1))).is_err() {
                    broke = Some(year);
                    s.flush(&st);
                    break;
                }
                s.record(json!(["step", 1]));
                s.flush(&st);
                let y = st.year;
                s.year_now.store(y, Ordering::SeqCst);
                if y % 100 == 0 { let _ = crate::map::write_png(&st, &s.dir.join("maps").join(format!("year-{y:05}.png")), s.seed()); }
                drop(st);
                s.done.store(n + 1, Ordering::SeqCst);
                let asked = Instant::now();
                while s.want_view.load(Ordering::SeqCst) && asked.elapsed() < std::time::Duration::from_millis(250) { thread::sleep(std::time::Duration::from_millis(2)); }
                if saved.elapsed() >= SAVE_EVERY { s.save(); saved = Instant::now(); }
            }
            let end = s.year_now.load(Ordering::SeqCst);
            {
                let mut m = lk(&s.meta);
                if let Some(a) = m["advances"].as_array_mut() { a.push(json!({"from": start, "to": end, "seconds": (t0.elapsed().as_secs_f64() * 10.0).round() / 10.0})); }
            }
            s.save();
            if let Some(year) = broke {
                s.broken.store(true, Ordering::SeqCst);
                let why = lk(&LAST_PANIC).take().unwrap_or_else(|| "unknown failure".into());
                let text = format!("The world broke in year {year} ({why}). Its record is saved to year {end}; reopening it replays to there.");
                eprintln!("{text}");
                *lk(&s.message) = Some(text);
            } else {
                s.write_books();
                *lk(&s.message) = Some(format!("Year {end}. The books and the map are written ({:.1} s).", t0.elapsed().as_secs_f64()));
            }
            s.running.store(false, Ordering::SeqCst);
        });
        if spawned.is_err() {
            *lk(&self.message) = Some("Could not start the years: no thread was available.".into());
            self.running.store(false, Ordering::SeqCst);
        }
    }

    /// The books, the latest map and the tracked lives.
    pub fn write_books(&self) {
        let st = lk(&self.world);
        let _ = crate::map::write_png(&st, &self.dir.join("maps").join("latest.png"), self.seed());
        let _ = crate::books::write_all(&st, &self.dir, self.seed());
        let _ = self.write_tracked(&st);
        self.books_stale.store(false, Ordering::SeqCst);
    }

    fn write_tracked(&self, st: &State) -> std::io::Result<()> {
        let mut out = String::from("# Tracked characters\n\n");
        for c in st.chars.iter().filter(|c| c.tracked) {
            out += &format!("## {}{}\n\n", crate::sheet::full_name(st, c.id), c.died.map(|d| format!(" (died {d})")).unwrap_or_default());
            for (y, cat, t) in &c.journal { out += &format!("- **{y}** [{cat}] {t}\n"); }
            out += "\n";
        }
        fs::write(self.dir.join("tracked.md"), out)
    }

    /// An act of the gods, done to the world and written into its record.
    pub fn god(&self, act: &str, args: serde_json::Map<String, Value>) -> Result<String, String> {
        if self.running.load(Ordering::SeqCst) { return Err("wait for the years to finish".into()); }
        if self.broken.load(Ordering::SeqCst) { return Err("this world broke during a year; reopen it first".into()); }
        let mut st = lk(&self.world);
        let out = st.god_act(act, &args);
        // Recorded whether or not it worked: an act can change the world before it fails, and the replay must match.
        self.record(json!(["god", act, Value::Object(args)]));
        self.flush(&st);
        drop(st);
        self.save();
        if out.is_ok() { self.books_stale.store(true, Ordering::SeqCst); }
        out
    }

    pub fn end(&self) {
        let year = self.year_now.load(Ordering::SeqCst);
        let mut a = serde_json::Map::new();
        a.insert("text".into(), json!(format!("**The end of the world.** The chronicle closes in year {year}.")));
        let _ = self.god("god_note", a);
        { let mut m = lk(&self.meta); m["ended"] = json!(true); m["ended_at"] = json!(year); }
        self.save();
        self.write_books();
    }
}

/// A world closed after an act of the gods leaves books that tell what it now is: the summary named a deposed queen
/// and tracked.md stayed empty for a life tracked since the last run, until the next run of years rewrote them.
impl Drop for Session {
    fn drop(&mut self) {
        if self.books_stale.load(Ordering::SeqCst) && !self.broken.load(Ordering::SeqCst) { self.write_books(); }
    }
}

/// An entry's kind is the one its teller gave it (`State::say`). Only an entry told as "misc" is read for its words.
fn cat_of(kind: &'static str, text: &str) -> &'static str { if kind == "misc" { classify(text) } else { kind } }

fn now_text() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let days = secs / 86400;
    // civil date from days since 1970-01-01 (Howard Hinnant's algorithm)
    let z = days as i64 + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", (secs / 3600) % 24, (secs / 60) % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait(s: &Arc<Session>) { while s.running.load(Ordering::SeqCst) { std::thread::sleep(std::time::Duration::from_millis(20)); } }

    fn print(st: &State) -> (Vec<(i64, bool, String)>, Vec<u64>, usize) {
        (st.log.clone(), st.towns.iter().map(|t| t.pop.to_bits()).collect(), st.chars.len())
    }

    /// Seed 24 on a 16 x 16 map leaves no land for any people: founding it divided by zero and left a half-made
    /// folder that the next run refused. It is now refused with a reason, before anything is written.
    #[test]
    fn a_world_with_no_land_to_settle_is_refused() {
        let dir = std::env::temp_dir().join(format!("ageforge-nosettle-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let err = Session::create(&dir, "tiny", 24, 16, 16).err().expect("a world with no realm was founded");
        assert!(err.to_string().contains("no land"), "{err}");
        assert!(!dir.exists(), "a refused world left a folder behind");
    }

    /// A world closed after an act of the gods writes its books again, so they tell the world as it now is.
    #[test]
    fn closing_a_world_after_an_act_of_the_gods_writes_its_books() {
        let dir = std::env::temp_dir().join(format!("ageforge-stale-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let s = Session::create(&dir, "stale", 8, 96, 54).unwrap();
        s.advance(3);
        wait(&s);
        fs::remove_file(dir.join("summary.md")).unwrap();
        let mut a = serde_json::Map::new();
        a.insert("text".into(), json!("A sign in the sky."));
        s.god("god_note", a).unwrap();
        assert!(s.books_stale.load(Ordering::SeqCst));
        drop(s);
        assert!(dir.join("summary.md").exists(), "the books were not written when the world closed");
        let _ = fs::remove_dir_all(&dir);
    }

    /// A world with acts of the gods in its record, some of which fail, reopens as the same world.
    #[test]
    fn a_world_with_acts_of_the_gods_reopens_the_same() {
        let dir = std::env::temp_dir().join(format!("ageforge-replay-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let s = Session::create(&dir, "replay", 8, 96, 54).unwrap();
        s.advance(12);
        wait(&s);
        let a = |pairs: &[(&str, Value)]| pairs.iter().map(|(k, v)| (k.to_string(), v.clone())).collect::<serde_json::Map<_, _>>();
        let _ = s.god("grant_gold", a(&[("kid", json!(0)), ("amount", json!(400))]));
        let _ = s.god("strike_down", a(&[("c", json!(3))]));
        let _ = s.god("set_stat", a(&[("c", json!(-1)), ("key", json!("nonsense"))]));
        let _ = s.god("send_plague", a(&[("kid", json!(1))]));
        let _ = s.god("make_hero", a(&[("c", json!(5))]));
        s.advance(9);
        wait(&s);
        let before = print(&lk(&s.world));
        drop(s);
        let r = Session::load(&dir).unwrap();
        let after = print(&lk(&r.world));
        assert_eq!(lk(&r.world).year, 21, "the replay stopped short");
        assert!(after.0.iter().filter(|e| e.2.starts_with("**God.**")).count() >= 3, "the acts left no mark to compare");
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(before.2, after.2, "a different number of people");
        assert_eq!(before.1, after.1, "towns differ");
        assert_eq!(before.0, after.0, "the record differs");
    }

    /// --fresh removes only what the game wrote: a player's notes, their own pictures in maps/ and a folder that
    /// happens to be named like a map all survive.
    #[test]
    fn a_fresh_start_keeps_what_the_player_put_there() {
        let dir = std::env::temp_dir().join(format!("ageforge-fresh-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let s = Session::create(&dir, "fresh", 3, 64, 36).unwrap();
        s.advance(3);
        wait(&s);
        s.write_books();
        drop(s);
        fs::write(dir.join("notes.md"), "mine").unwrap();
        fs::write(dir.join("maps").join("my-annotated-map.png"), "mine").unwrap();
        fs::create_dir_all(dir.join("maps").join("year-00001.png")).unwrap();
        clear_world_dir(&dir).unwrap();
        let left: Vec<String> = fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        let mut maps: Vec<String> = fs::read_dir(dir.join("maps")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        maps.sort();
        let _ = fs::remove_dir_all(&dir);
        let mut left = left;
        left.sort();
        assert_eq!(left, vec!["maps".to_string(), "notes.md".to_string()], "only the player's files stay");
        assert_eq!(maps, vec!["my-annotated-map.png".to_string(), "year-00001.png".to_string()]);
    }

    /// A record that cannot be replayed is refused with an error, never a panic: an id out of range, a step that is
    /// not a count of years.
    #[test]
    fn a_bad_record_is_refused_not_a_crash() {
        for (n, op) in [json!(["god", "create_character", {"name": "X", "people": 0, "female": false, "age": 20, "realm": 18446744073709551615u64}]),
                        json!(["step", "six"]), json!(["step", -4]), json!(["step", 2.5])].into_iter().enumerate() {
            let dir = std::env::temp_dir().join(format!("ageforge-bad-{}-{n}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            drop(Session::create(&dir, "bad", 3, 64, 36).unwrap());
            let mut m: Value = serde_json::from_str(&fs::read_to_string(dir.join("meta.json")).unwrap()).unwrap();
            m["ops"] = json!([["step", 2], op]);
            fs::write(dir.join("meta.json"), m.to_string()).unwrap();
            let r = std::panic::catch_unwind(|| Session::load(&dir).map(|_| ()));
            let _ = fs::remove_dir_all(&dir);
            match r {
                Ok(Ok(())) if n == 0 => {} // the act is refused like any failed act, and the world opens
                Ok(Err(_)) => {}
                Ok(Ok(())) => panic!("record {n} loaded although its step cannot be read"),
                Err(_) => panic!("record {n} panicked"),
            }
        }
    }

    // -----------------------------------------------------------------------------------------------------------
    // Regressions from the crash, number and determinism hunt (QA-002, against main f2a018b).

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ageforge-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    /// A save whose seed, size or record cannot be read is refused and nothing in its folder is rewritten. Each of
    /// these used to open as another world (seed 1, 480 x 270, or year 0) and write that world's chronicle over the real one.
    #[test]
    fn a_save_with_no_readable_seed_size_or_record_is_refused_and_untouched() {
        let dir = scratch("unreadable");
        fs::create_dir_all(&dir).unwrap();
        let s = Session::create(&dir, "unreadable", 8, 64, 36).unwrap();
        s.advance(6);
        wait(&s);
        drop(s);
        let good = fs::read_to_string(dir.join("meta.json")).unwrap();
        let chronicle = fs::read(dir.join("chronicle.md")).unwrap();
        let details = fs::read(dir.join("details.md")).unwrap();
        assert!(chronicle.len() > 100, "six years left no chronicle to protect");
        let damage: Vec<(&str, Value)> = vec![("seed", json!("eight")), ("seed", Value::Null), ("seed", json!(-8)), ("seed", json!(8.5)), ("seed", json!(1e19)),
            ("width", Value::Null), ("width", json!("64")), ("height", json!(-36)), ("height", json!([36])),
            ("ops", Value::Null), ("ops", json!("step")), ("ops", json!({"step": 6})), ("ops", json!(6))];
        let mut cases: Vec<(String, Value)> = damage.into_iter().map(|(k, v)| { let mut m: Value = serde_json::from_str(&good).unwrap(); m[k] = v.clone(); (format!("{k} = {v}"), m) }).collect();
        for k in ["width", "height"] { let mut m: Value = serde_json::from_str(&good).unwrap(); m.as_object_mut().unwrap().remove(k); cases.push((format!("{k} missing"), m)); }
        for (what, m) in cases {
            fs::write(dir.join("meta.json"), m.to_string()).unwrap();
            let r = std::panic::catch_unwind(|| Session::load(&dir).map(|_| ()));
            assert!(matches!(r, Ok(Err(_))), "a save with {what} was not refused: {:?}", r.map(|x| x.is_ok()));
            assert_eq!(fs::read(dir.join("chronicle.md")).unwrap(), chronicle, "the chronicle was rewritten for a save with {what}");
            assert_eq!(fs::read(dir.join("details.md")).unwrap(), details, "the details were rewritten for a save with {what}");
        }
        // and the save as it was still opens, at the year it stopped
        fs::write(dir.join("meta.json"), &good).unwrap();
        let r = Session::load(&dir).unwrap();
        assert_eq!(lk(&r.world).year, 6);
        drop(r);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A record that claims more years than a world can hold is refused at once. `["step", 9223372036854775807]` used
    /// to be replayed: the game sat silent for ever. The load runs on a thread so a regression fails here, not hangs CI.
    #[test]
    fn a_record_claiming_endless_years_is_refused_not_replayed() {
        for (n, ops) in [json!([["step", i64::MAX]]), json!([["step", 1_000_000_000]]), json!([["step", 3], ["step", MAX_RECORD_YEARS]]), json!([["step", i64::MAX], ["step", i64::MAX]])].into_iter().enumerate() {
            let dir = scratch(&format!("endless-{n}"));
            fs::create_dir_all(&dir).unwrap();
            drop(Session::create(&dir, "endless", 3, 64, 36).unwrap());
            let mut m: Value = serde_json::from_str(&fs::read_to_string(dir.join("meta.json")).unwrap()).unwrap();
            m["ops"] = ops;
            fs::write(dir.join("meta.json"), m.to_string()).unwrap();
            let (tx, rx) = std::sync::mpsc::channel();
            let d = dir.clone();
            std::thread::spawn(move || { let _ = tx.send(Session::load(&d).map(|_| ())); });
            let r = rx.recv_timeout(Duration::from_secs(30));
            let _ = fs::remove_dir_all(&dir);
            match r {
                Ok(Err(e)) => assert!(e.contains("years"), "record {n} was refused for another reason: {e}"),
                Ok(Ok(())) => panic!("record {n} loaded"),
                Err(_) => panic!("record {n} was still replaying after 30 seconds"),
            }
        }
    }

    /// A small world (three realms at 60 x 30) saved, reopened and run on is the world a single run grows: seed 6 broke
    /// in year 19 before the clans and tribes were given a realm that exists.
    #[test]
    fn a_small_world_resumes_as_a_single_run() {
        let (a, b) = (scratch("small-straight"), scratch("small-resumed"));
        for d in [&a, &b] { fs::create_dir_all(d).unwrap(); }
        let s = Session::create(&a, "small", 6, 60, 30).unwrap();
        s.advance(40);
        wait(&s);
        assert!(!s.broken.load(Ordering::SeqCst), "the world broke: {:?}", lk(&s.message));
        let straight = print(&lk(&s.world));
        drop(s);
        let s = Session::create(&b, "small", 6, 60, 30).unwrap();
        s.advance(17);
        wait(&s);
        drop(s);
        let s = Session::load(&b).unwrap();
        s.advance(23);
        wait(&s);
        let resumed = print(&lk(&s.world));
        assert_eq!(lk(&s.world).year, 40);
        drop(s);
        for d in [&a, &b] { let _ = fs::remove_dir_all(d); }
        assert_eq!(straight, resumed, "the resumed world differs from the single run");
    }
}
