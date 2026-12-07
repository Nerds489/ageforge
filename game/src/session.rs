//! A world in play: its folder, its record, its chronicle, and the thread its years run on.
//!
//! A world is saved as a record and an image. The record is `meta.json`: the seed, every run of years and every act
//! of the gods, in order. The world is deterministic, so replaying the record arrives at exactly the same world. The
//! image is `world.snap` (`world::snapshot`): the world as it stood at some point of the record. Opening a world
//! reads the image and replays only the record since, so it takes no longer for an old world than a young one. The
//! record stays the authority: with no image, or one that is damaged or not of this record, the whole record is
//! replayed as before, and `verify` checks one against the other.
//!
//! The image is also what carries a world across a change of rules. A record can only be replayed under the rules
//! that grew it; an image is the same world under any. A world grown under older rules opens from its image, which
//! is then kept for good as `rules-N.snap` (the world as rules N left it), and its record starts again from there
//! under the new rules: the past as it was written, the future under the rules of the day (`meta.json`'s `epochs`).
//! While years run on the worker thread it holds the world one year at a time; the screens take it only between
//! years (`try_lock`), and show what they last drew in the meantime, so they never see a world mid-step.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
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

/// How often a run in progress writes its snapshot, so reopening after a crash or a kill replays at most this much.
const SNAPSHOT_EVERY: Duration = Duration::from_secs(60);

/// A run of at least this many years writes the snapshot when it ends. A shorter one leaves it to the next long
/// run, the next minute of running, or the closing of the world: a snapshot of an old world is tens of megabytes,
/// too much to write after every single year a player steps, and the years since are quick to replay.
const SNAPSHOT_YEARS: i64 = 10;

/// The world's image, beside its record.
pub const SNAPSHOT: &str = "world.snap";

/// True for the image an older set of rules left: `rules-N.snap`.
pub fn is_written_anchor(name: &str) -> bool {
    name.strip_prefix("rules-").and_then(|r| r.strip_suffix(".snap")).is_some_and(|d| !d.is_empty() && d.len() <= 9 && d.bytes().all(|b| b.is_ascii_digit()))
}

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
    for e in fs::read_dir(dir)?.flatten() {
        if e.path().is_file() && is_written_anchor(&e.file_name().to_string_lossy()) { fs::remove_file(e.path())?; }
    }
    let meta = dir.join("meta.json");
    if meta.is_file() { fs::remove_file(meta)?; }
    Ok(())
}

pub const PRESETS: [i64; 9] = [1, 10, 100, 500, 1000, 5000, 10_000, 50_000, 100_000];
/// A preset as its button says it: +100y, +5ky, +100ky.
pub fn preset_label(n: i64) -> String { if n >= 1000 { format!("+{}ky", n / 1000) } else { format!("+{n}y") } }
/// The paces time can run at: the least a year may take, in milliseconds. The first is full speed, as fast as the
/// machine grows the world. A pace changes only how long the player waits, never what happens: the years are the same.
pub const PACES: [u64; 8] = [0, 50, 100, 250, 500, 1000, 2000, 5000];

/// The pace at index `i` of `PACES`, in words.
pub fn pace_words(i: usize) -> String {
    match PACES[i.min(PACES.len() - 1)] {
        0 => "full speed".into(),
        ms if ms < 1000 => format!("{} years a second", 1000 / ms),
        1000 => "a year a second".into(),
        ms => format!("a year every {} seconds", ms / 1000),
    }
}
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
    /// How many chronicle entries the world has made that the books and the event list have taken up, and the
    /// entry the book files begin at: both count from the world's first entry, forgotten ones included.
    ev_index: Mutex<usize>,
    book_from: Mutex<usize>,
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
    /// The world has moved on since its snapshot was last written (an act of the gods, or a record replayed on
    /// opening); it is written when the world closes.
    pub snap_stale: AtomicBool,
    /// How the world was opened, and how long it took: from its snapshot, or by replaying its record.
    pub opened: Mutex<String>,
    /// The news desk: the vital signs, the headline, the letters, what stops time, the digest of the last run.
    pub desk: Mutex<crate::news::Desk>,
    /// The run in progress has no end set: it stops when something ticked on the desk happens.
    pub watching: AtomicBool,
    /// How fast time runs: an index into `PACES`. It may change while years run, and the next year keeps to it.
    pub pace: AtomicUsize,
    /// The seats playing people of this world: agent programs and the player at the keyboard (`agents`).
    pub table: crate::agents::Table,
}

/// A world being opened: how far the replay of its record has come, and the way to call it off. The replay itself is
/// the same whoever watches it: the years are run one at a time either way.
#[derive(Default)]
pub struct Opening {
    /// The year the replay has reached.
    pub year: AtomicI64,
    /// The year it will end at: every year the record holds.
    pub of: AtomicI64,
    /// Set to call the opening off. It is looked at between years, and nothing has been written by then.
    pub cancel: AtomicBool,
}

/// What `Session::load_with` answers when the opening was called off.
pub const CANCELLED: &str = "the opening was cancelled";

/// Where worlds are kept: $AGEFORGE_WORLDS, else the repository's worlds/ (next to target/), else ./worlds.
#[cfg(not(test))]
pub fn worlds_root() -> PathBuf {
    if let Ok(p) = std::env::var("AGEFORGE_WORLDS").or_else(|_| std::env::var("REALM_WORLDS")) { return PathBuf::from(p); }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(repo) = exe.ancestors().find(|a| a.join("Cargo.toml").exists() && a.join("core").exists()) { return repo.join("worlds"); }
    }
    PathBuf::from("worlds")
}

/// Under test the worlds folder is an empty one of the tests' own. The home screen lists every world it finds, so
/// with the player's folder a test would draw whatever the player has saved, and would make a `worlds` folder in the
/// source tree where there was none.
#[cfg(test)]
pub fn worlds_root() -> PathBuf { std::env::temp_dir().join("ageforge-test-worlds") }

/// Under test, the longest a test waits for a run of years to end. The runs the tests start take a few seconds at
/// most; the limit is for a years thread that never finishes, which would otherwise hold its test, and a CI runner,
/// until the job's own limit. It is wide because a test machine can be loaded several times over.
#[cfg(test)]
pub const TEST_RUN_LIMIT: Duration = Duration::from_secs(120);

/// Under test: wait for the years thread to finish. Past `TEST_RUN_LIMIT` the run is asked to stop and the test
/// fails, naming the year the world had reached.
#[cfg(test)]
pub fn wait_for_years(s: &Session) { wait_for_years_within(s, TEST_RUN_LIMIT) }

#[cfg(test)]
fn wait_for_years_within(s: &Session, limit: Duration) {
    let t0 = Instant::now();
    while s.running.load(Ordering::SeqCst) {
        if t0.elapsed() > limit {
            s.stop.store(true, Ordering::SeqCst);
            panic!("the years were still running after {} s, at year {}", limit.as_secs_f64(), s.year_now.load(Ordering::SeqCst));
        }
        thread::sleep(Duration::from_millis(20));
    }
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

/// The nudge a record was founded under (`apply_nudge`): 0, the plain world, when the record names none.
pub fn nudge_of(meta: &Value) -> Result<u64, String> {
    match &meta["nudge"] {
        Value::Null => Ok(0),
        v => v.as_u64().ok_or_else(|| format!("its meta.json has no readable nudge ({v}); nothing was changed")),
    }
}

/// A harmless nudge to a world just founded, for measuring how far a world's numbers wander by chance alone: town
/// `n - 1` is given one part in a billion more people when `n` is odd, one part in a billion fewer when it is even
/// (nudge 1 is the first town up, nudge 2 the second town down). It draws nothing; the world grows from there by its
/// own rules, and drifts as any world does from so small a difference. Nudge 0 is the plain world, untouched.
pub fn apply_nudge(st: &mut State, n: u64) -> Result<(), String> {
    if n == 0 { return Ok(()); }
    let towns = st.towns.len();
    let Some(t) = usize::try_from(n - 1).ok().and_then(|i| st.towns.get_mut(i)) else {
        return Err(format!("nudge {n} names town {}, and this world is founded with {towns} town{}", n - 1, if towns == 1 { "" } else { "s" }));
    };
    t.pop *= if n % 2 == 1 { 1.0 + 1e-9 } else { 1.0 - 1e-9 };
    Ok(())
}

fn found(meta: &Value) -> Result<State, String> {
    // The seed and the size are the world: with any of them unreadable there is no telling which world this was, and
    // guessing (seed 1, 480 x 270) would open a different one and write its chronicle and books over the real ones.
    let whole = |k: &str| meta[k].as_u64().ok_or_else(|| format!("its meta.json has no readable {k} ({}); nothing was changed", meta[k]));
    let (seed, w, h) = (whole("seed")?, whole("width")?, whole("height")?);
    let nudge = nudge_of(meta)?;
    if !(16..=4096).contains(&w) || !(16..=4096).contains(&h) { return Err(format!("its size, {w} x {h}, is outside 16 to 4096 a side")); }
    let (s, i) = world::engine::seed_state(seed);
    let mut st = State::new_world(w as usize, h as usize, s, i);
    // On the smallest maps a seed can leave no land where any people could settle; such a world cannot run a year.
    if st.realms.is_empty() { return Err(format!("seed {seed} at {w} x {h} leaves no land for any people to settle; choose a larger world or another seed")); }
    // the nudge, if the record has one, at the point it was first applied: before the first year
    apply_nudge(&mut st, nudge)?;
    Ok(st)
}

/// True when a snapshot's tag names the same nudge as the record (a tag with none is of a plain world).
fn same_nudge(tag: &Value, meta: &Value) -> bool { tag["nudge"].as_u64().unwrap_or(0) == nudge_of(meta).unwrap_or(u64::MAX) }

/// The world a record starts from: the founding, or, for a world that has changed rules, the image its last rules left.
fn base(dir: &Path, meta: &Value) -> Result<State, String> {
    let Some(last) = meta["epochs"].as_array().and_then(|e| e.last()) else { return found(meta) };
    let name = last["left"].as_str().filter(|n| is_written_anchor(n)).ok_or("its meta.json does not name the snapshot its older rules left; nothing was changed")?;
    let lost = |why: String| format!("{name} holds this world as its older rules left it, and {why}; the world cannot be grown again without it. Its books and maps are still in its folder");
    let bytes = fs::read(dir.join(name)).map_err(|e| lost(format!("it cannot be read ({e})")))?;
    let (st, head) = State::from_snapshot(&bytes).map_err(lost)?;
    let tag: Value = serde_json::from_str(&head.tag).unwrap_or(Value::Null);
    if ["seed", "width", "height"].iter().any(|k| tag[k].is_null() || tag[k] != meta[k]) || !same_nudge(&tag, meta) { return Err(lost("it is of another world".into())); }
    Ok(st)
}

/// A hash of the part of a record a snapshot stands at the end of: `whole` entries, and `step` years of the next.
fn record_hash(whole: &[Value], step: i64) -> String {
    let text = serde_json::to_string(whole).unwrap_or_default();
    format!("{:016x}", world::snapshot::checksum(format!("{text}+{step}").as_bytes()))
}

fn epochs_of(meta: &Value) -> usize { meta["epochs"].as_array().map(|e| e.len()).unwrap_or(0) }

/// What a snapshot of the world as the record now stands says of itself: which world it is, and where in the record
/// it stands. The last entry of a record may be a run of years that is still growing, so the place is the number of
/// entries that are whole and the years so far of the one after.
fn snap_tag(meta: &Value) -> String {
    let none = vec![];
    let ops = meta["ops"].as_array().unwrap_or(&none);
    let (n, k) = match ops.last() { Some(op) if op[0] == "step" => (ops.len() - 1, op[1].as_i64().unwrap_or(0)), _ => (ops.len(), 0) };
    let mut tag = json!({"seed": meta["seed"], "width": meta["width"], "height": meta["height"], "epochs": epochs_of(meta), "ops": n, "step": k,
                         "record": record_hash(&ops[..n], k)});
    // a nudged world says so; a plain world's tag stays as it always was
    if let Some(nudge) = nudge_of(meta).ok().filter(|&n| n > 0) { tag["nudge"] = json!(nudge); }
    tag.to_string()
}

/// The world in a snapshot file, and the entries of the record that come after it. Refused, with the reason, unless
/// it is this world's and stands somewhere in this record: then the whole record is replayed instead.
fn read_snapshot(path: &Path, meta: &Value, ops: &[Value]) -> Result<(State, Vec<Value>), String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let (st, head) = State::from_snapshot(&bytes)?;
    let tag: Value = serde_json::from_str(&head.tag).map_err(|_| "it does not say which world it is".to_string())?;
    if ["seed", "width", "height"].iter().any(|k| tag[k].is_null() || tag[k] != meta[k]) || !same_nudge(&tag, meta) { return Err("it is of another world".into()); }
    if tag["epochs"].as_u64() != Some(epochs_of(meta) as u64) { return Err("it is from before this world last changed rules".into()); }
    let (Some(n), Some(k)) = (tag["ops"].as_u64().map(|n| n as usize), tag["step"].as_i64()) else { return Err("it does not say where in the record it stands".into()) };
    if n > ops.len() || k < 0 { return Err("the record is shorter than it".into()); }
    let mut tail: Vec<Value> = vec![];
    if k > 0 {
        let more = match ops.get(n) { Some(op) if op[0] == "step" => op[1].as_i64().unwrap_or(-1).saturating_sub(k), _ => -1 };
        if more < 0 { return Err("the record is shorter than it".into()); }
        tail.push(json!(["step", more]));
        tail.extend(ops[n + 1..].iter().cloned());
    } else {
        tail.extend(ops[n..].iter().cloned());
    }
    if tag["record"].as_str() != Some(record_hash(&ops[..n], k).as_str()) { return Err("the record before it is not the one it was taken of".into()); }
    tail.retain(|op| !(op[0] == "step" && op[1] == 0));
    Ok((st, tail))
}

/// Replay entries of a record onto a world. Acts are recorded as they were attempted, so one that failed in play
/// fails the same way here and the world comes out the same: the count of those is returned. Only an entry that does
/// not parse, or a year that breaks, is an error.
fn replay(st: &mut State, ops: &[Value], opening: &Opening) -> Result<usize, String> {
    // what the opening card shows: from the year this replay starts at, to the year the record ends at
    let claimed = ops.iter().filter(|op| op[0] == "step").fold(0i64, |n, op| n.saturating_add(op[1].as_i64().unwrap_or(0).max(0)));
    opening.year.store(st.year, Ordering::SeqCst);
    opening.of.store(st.year + claimed, Ordering::SeqCst);
    let mut failed = 0;
    for op in ops {
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<(), String> {
            match op[0].as_str() {
                Some("step") => match op[1].as_i64() {
                    // a year at a time, as the years were first run: the world comes out the same as from one call
                    // for all of them, and between two years there is a place to report and to stop
                    Some(n) if n >= 0 => for _ in 0..n {
                        if opening.cancel.load(Ordering::SeqCst) { return Err(CANCELLED.to_string()); }
                        st.run_years(1);
                        opening.year.store(st.year, Ordering::SeqCst);
                    },
                    _ => return Err(format!("its record holds a step it cannot read: {op}")),
                },
                Some("god") => match (op[1].as_str(), op[2].as_object()) {
                    (Some(act), Some(args)) => { if st.god_act(act, args).is_err() { failed += 1; } }
                    _ => return Err(format!("its record holds an act it cannot read: {op}")),
                },
                // an order from whoever plays a person (`world::agency`, `agents`)
                Some("order") => match (op[1].as_str(), op[2].as_object()) {
                    (Some(act), Some(args)) => { if st.order_act(act, args).is_err() { failed += 1; } }
                    _ => return Err(format!("its record holds an order it cannot read: {op}")),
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
    Ok(failed)
}

/// The record a world's `meta.json` holds, read whole before a year of it is replayed: a record that is not a list,
/// or that claims more years than any world has run, is refused, with the folder untouched.
fn record_of(meta: &Value) -> Result<Vec<Value>, String> {
    let Some(ops) = meta["ops"].as_array().cloned() else { return Err(format!("its meta.json has no readable record (ops is {}); nothing was changed", meta["ops"])) };
    let claimed = ops.iter().filter(|op| op[0] == "step").fold(0i64, |n, op| n.saturating_add(op[1].as_i64().unwrap_or(0).max(0)));
    if claimed > MAX_RECORD_YEARS { return Err(format!("its record claims {claimed} years, more than the {MAX_RECORD_YEARS} a world can hold; nothing was changed")); }
    Ok(ops)
}

/// Check a world's snapshot against its record: both are opened, the one by reading and the other by replaying the
/// whole record from its start, and they must be the same world in every field. Changes nothing in the folder.
pub fn verify(dir: &Path) -> Result<String, String> {
    let text = fs::read_to_string(dir.join("meta.json")).map_err(|e| e.to_string())?;
    let meta: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let rules = meta["rules"].as_i64().unwrap_or(1);
    if rules != RULES_VERSION { return Err(format!("it was grown under rules {rules}, and this build replays only rules {RULES_VERSION}: its record cannot be checked here")); }
    let ops = record_of(&meta)?;
    let t = Instant::now();
    let (mut read, tail) = read_snapshot(&dir.join(SNAPSHOT), &meta, &ops).map_err(|e| format!("its snapshot cannot be used: {e}"))?;
    replay(&mut read, &tail, &Opening::default())?;
    let read_s = t.elapsed().as_secs_f64();
    let t = Instant::now();
    let mut grown = base(dir, &meta)?;
    replay(&mut grown, &ops, &Opening::default())?;
    let grown_s = t.elapsed().as_secs_f64();
    let (a, b) = (read.to_snapshot(""), grown.to_snapshot(""));
    if a != b {
        let at = a.iter().zip(b.iter()).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
        return Err(format!("its snapshot and its record are not the same world: year {} against {}, {} people against {}, {} chronicle entries against {}                             (the two part at byte {at} of {}). The record is the authority: remove {SNAPSHOT} and the world opens from its record",
                           read.year, grown.year, read.chars.len(), grown.chars.len(), read.log.len(), grown.log.len(), a.len()));
    }
    Ok(format!("year {}: the snapshot and the record are the same world, in all {} bytes of it (read in {read_s:.2} s, replayed in {grown_s:.2} s)", grown.year, a.len()))
}

impl Session {
    fn wrap(dir: PathBuf, meta: Value, st: State) -> Arc<Session> {
        let year = st.year;
        let table = crate::agents::Table::load(&dir);
        let keys: Option<Vec<String>> = meta["watch"].as_array().map(|a| a.iter().filter_map(|k| k.as_str().map(String::from)).collect());
        let desk = crate::news::Desk { watch: keys.map(|k| crate::news::Watch::from_keys(&k)).unwrap_or_default(), ..Default::default() };
        Arc::new(Session { desk: Mutex::new(desk), watching: AtomicBool::new(false), pace: AtomicUsize::new(0),
                           dir, meta: Mutex::new(meta), world: Mutex::new(st), events: Mutex::new(vec![]), ev_index: Mutex::new(0), book_from: Mutex::new(0),
                           running: AtomicBool::new(false), stop: AtomicBool::new(false), done: AtomicI64::new(0), total: AtomicI64::new(0),
                           year_now: AtomicI64::new(year), message: Mutex::new(None), broken: AtomicBool::new(false), want_view: AtomicBool::new(false), books_stale: AtomicBool::new(false),
                           snap_stale: AtomicBool::new(false), opened: Mutex::new(String::new()), table })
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
        Self::create_nudged(dir, name, seed, width, height, 0)
    }

    /// The same, founded under a nudge (`apply_nudge`; 0 is the plain world). The nudge is kept in the record, so
    /// every replay of it applies the nudge at the same point and grows the same world.
    pub fn create_nudged(dir: &Path, name: &str, seed: u64, width: usize, height: usize, nudge: u64) -> std::io::Result<Arc<Session>> {
        // founded before anything is written, so a world that cannot be founded leaves no half-made folder behind
        let (meta, st) = Self::founding(name, seed, width, height, nudge).map_err(std::io::Error::other)?;
        Self::create_from(dir, meta, st)
    }

    /// A new world's record and its founding, with nothing written: refused when the seed leaves no land at that size,
    /// or the nudge names a town the world is not founded with. `--fresh` founds first and clears the old world after,
    /// so a world that cannot be founded leaves the old one where it was.
    pub fn founding(name: &str, seed: u64, width: usize, height: usize, nudge: u64) -> Result<(Value, State), String> {
        let mut meta = json!({"name": name, "seed": seed, "width": width, "height": height, "created": now_text(), "year": 0, "ended": false,
                              "advances": [], "ops": [], "engine": "rust", "rules": RULES_VERSION, "tracked": []});
        // a plain world's record carries no nudge at all, as before there were nudges
        if nudge > 0 { meta["nudge"] = json!(nudge); }
        let st = found(&meta)?;
        Ok((meta, st))
    }

    /// Write a world just founded (`founding`) into `dir` and open it.
    pub fn create_from(dir: &Path, meta: Value, st: State) -> std::io::Result<Arc<Session>> {
        let (name, seed) = (meta["name"].as_str().unwrap_or("world").to_string(), meta["seed"].as_u64().unwrap_or(0));
        fs::create_dir_all(dir.join("maps"))?;
        fs::write(dir.join("chronicle.md"), format!("# The Chronicle of {name} (seed {seed})\n\n"))?;
        fs::write(dir.join("details.md"), "")?;
        let s = Self::wrap(dir.to_path_buf(), meta, st);
        { let st = lk(&s.world); s.flush(&st); }
        s.save();
        Ok(s)
    }

    /// Open a saved world: read its snapshot and replay the record since, or, with no snapshot that can be used,
    /// found it from its seed and replay its whole record. A world grown under older rules opens from its snapshot
    /// alone, and its record starts again from there under this build's rules.
    pub fn load(dir: &Path) -> Result<Arc<Session>, String> { Self::load_with(dir, &Opening::default()) }

    /// The same, saying how far the replay has come and stopping between two years when asked to. A replay that is
    /// called off answers `CANCELLED` and has written nothing.
    pub fn load_with(dir: &Path, opening: &Opening) -> Result<Arc<Session>, String> {
        let t0 = Instant::now();
        let text = fs::read_to_string(dir.join("meta.json")).map_err(|e| e.to_string())?;
        let mut meta: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        if meta["engine"].as_str() != Some("rust") {
            return Err("it was grown by the old engine, which the game no longer runs; its books and maps are still in its folder".into());
        }
        let rules = meta["rules"].as_i64().unwrap_or(1);
        if rules > RULES_VERSION {
            return Err(format!("it was grown under rules {rules}, newer than the rules {RULES_VERSION} this build runs; open it with the build that grew it. \
                                Its books and maps are still in its folder"));
        }
        let ops = record_of(&meta)?;
        let path = dir.join(SNAPSHOT);
        // None: there is no snapshot. Some(why): there is one and it cannot be used.
        let snap = if path.is_file() { read_snapshot(&path, &meta, &ops).map_err(Some) } else { Err(None) };
        let (st, how, failed, stale, crossed);
        if rules != RULES_VERSION {
            // The record cannot be replayed under these rules: the snapshot is the world, and it must be all of it.
            let other = format!("it was grown under rules {rules}, and this build runs rules {RULES_VERSION}: replayed, it would grow into a different \
                                 world from the one its chronicle tells");
            let once = format!("Open and close it once with a build of rules {rules} that writes snapshots, and it will open here. Its books and maps are still in its folder");
            match snap {
                Ok((s, tail)) if tail.is_empty() => {
                    // The snapshot becomes the world as the old rules left it, kept for good; then the record starts again.
                    let left = format!("rules-{rules}.snap");
                    let tmp = dir.join(format!("{SNAPSHOT}.tmp"));
                    fs::copy(&path, &tmp).and_then(|_| fs::rename(&tmp, dir.join(&left))).map_err(|e| format!("{left} could not be written ({e}); nothing was changed"))?;
                    let past = json!({"rules": rules, "to": s.year, "ops": ops, "left": left});
                    match meta["epochs"].as_array_mut() { Some(e) => e.push(past), None => meta["epochs"] = json!([past]) }
                    meta["ops"] = json!([]);
                    meta["rules"] = json!(RULES_VERSION);
                    how = format!("Opened from its snapshot at year {}: it grew under rules {rules} and grows on under rules {RULES_VERSION}. Its past stays as it was written ({left} keeps it). Keep {left} with the world: it is now the only copy of its past, and the world cannot be grown again without it", s.year);
                    (st, failed, stale, crossed) = (s, 0, true, true);
                }
                Ok((_, tail)) => return Err(format!("{other}, and its record runs {} entr{} past its snapshot. {once}", tail.len(), if tail.len() == 1 { "y" } else { "ies" })),
                Err(Some(why)) => return Err(format!("{other}, and its snapshot cannot be used ({why}). {once}")),
                Err(None) => return Err(format!("{other}, and it has no snapshot to open instead. {once}")),
            }
        } else {
            match snap {
                Ok((mut s, tail)) => {
                    failed = replay(&mut s, &tail, opening)?;
                    how = if tail.is_empty() { "Opened from its snapshot".to_string() } else { format!("Opened from its snapshot, and replayed the {} entr{} of its record since", tail.len(), if tail.len() == 1 { "y" } else { "ies" }) };
                    (st, stale, crossed) = (s, !tail.is_empty(), false);
                }
                Err(why) => {
                    let mut s = base(dir, &meta)?;
                    failed = replay(&mut s, &ops, opening)?;
                    how = match why { Some(why) => format!("Replayed its record (its snapshot was set aside: {why})"), None => "Replayed its record".to_string() };
                    (st, stale, crossed) = (s, true, false);
                }
            }
        }
        let s = Self::wrap(dir.to_path_buf(), meta, st);
        s.snap_stale.store(stale, Ordering::SeqCst);
        if crossed {
            // the record first, then the snapshot that stands at its new start: a failure between the two leaves a
            // world that opens from the kept snapshot
            s.save();
            let st = lk(&s.world);
            s.write_snapshot(&st);
            *lk(&s.message) = Some(format!("{how}."));
        }
        if failed > 0 { *lk(&s.message) = Some(format!("Replayed. {failed} act(s) of the gods in its record did nothing, as they did when first tried.")); }
        *lk(&s.opened) = format!("{how} ({:.2} s)", t0.elapsed().as_secs_f64());
        {
            // The chronicle on disk is rewritten from the replayed record: after a crash or a kill it may run past the
            // last save, and appending to it would tell those years twice.
            let st = lk(&s.world);
            s.rewrite_chronicle(&st).map_err(|e| e.to_string())?;
            let mut ev = lk(&s.events);
            for ((y, minor, t), kind) in st.log.iter().zip(st.log_kind.iter()) { ev.push(Event { year: *y, cat: cat_of(kind, t), major: !minor, text: t.clone() }); }
            *lk(&s.ev_index) = st.forgotten.entries as usize + st.log.len();
            // the desk opens on what happened last time, not on an empty table
            let last_run = lk(&s.meta)["advances"].as_array().and_then(|a| a.last().map(|r| (r["from"].as_i64().unwrap_or(0), r["to"].as_i64().unwrap_or(0))));
            lk(&s.desk).refill(&st, &ev, last_run);
        }
        Ok(s)
    }

    pub fn name(&self) -> String { lk(&self.meta)["name"].as_str().unwrap_or("").to_string() }
    pub fn seed(&self) -> u64 { lk(&self.meta)["seed"].as_u64().unwrap_or(0) }
    /// The nudge the world was founded under: 0 for a plain world.
    pub fn nudge(&self) -> u64 { nudge_of(&lk(&self.meta)).unwrap_or(0) }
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

    /// Write the world's snapshot beside its record: the world as it stands, and where in the record that is. The
    /// caller holds the world, so the record cannot move on while it is written.
    fn write_snapshot(&self, st: &State) {
        let tag = snap_tag(&lk(&self.meta));
        let tmp = self.dir.join(format!("{SNAPSHOT}.tmp"));
        if fs::write(&tmp, st.to_snapshot(&tag)).is_ok() && fs::rename(&tmp, self.dir.join(SNAPSHOT)).is_ok() { self.snap_stale.store(false, Ordering::SeqCst); }
    }

    /// Bring the snapshot up to the world, if it has fallen behind and no years are running. Closing a world does
    /// this by itself; a program about to exit calls it first, so the write is not cut off by the exit.
    pub fn settle(&self) {
        if self.broken.load(Ordering::SeqCst) || self.running.load(Ordering::SeqCst) || !self.snap_stale.load(Ordering::SeqCst) { return; }
        let st = lk(&self.world);
        self.write_snapshot(&st);
    }

    fn record(&self, op: Value) { push_op(&mut lk(&self.meta), op); }

    /// The houses followed, as `meta.json` holds them.
    pub fn follows(&self) -> Vec<crate::news::Follow> { crate::news::follows_of(&lk(&self.meta)) }

    /// Acts the session itself did to the world, and the houses followed as they now stand: written into the record
    /// together, under one lock, so no save can catch the one without the other.
    fn record_follows(&self, ops: Vec<Value>, follows: &[crate::news::Follow]) {
        let mut m = lk(&self.meta);
        for op in ops { push_op(&mut m, op); }
        crate::news::set_follows(&mut m, follows);
    }

    /// Track or untrack someone on the session's own account (a house's head): done to the world and returned as the
    /// entry of the record that says so.
    fn track(st: &mut State, c: usize, on: bool, house: usize) -> Value {
        let args = serde_json::Map::from_iter([("c".to_string(), json!(c)), ("on".to_string(), json!(on)), ("house".to_string(), json!(house))]);
        let _ = st.god_act("track", &args);
        json!(["god", "track", Value::Object(args)])
    }

    /// Follow a house, or stop following it. Following tracks its head (unless they are tracked already) and, from
    /// then on, each head after them; stopping ends the tracking of a head the house brought in, and leaves alone
    /// someone followed by hand. Both are written into the record as `track` acts, so the world replays the same.
    pub fn follow_house(&self, h: usize, on: bool) -> Result<String, String> {
        if self.running.load(Ordering::SeqCst) { return Err("wait for the years to finish".into()); }
        if self.broken.load(Ordering::SeqCst) { return Err("this world broke during a year; reopen it first".into()); }
        let mut st = lk(&self.world);
        let mut follows = self.follows();
        let name = crate::news::house_name(&st, h);
        let at = follows.iter().position(|f| f.house == h);
        let mut ops = vec![];
        let said = match (on, at) {
            (true, Some(_)) => return Err(format!("You already follow {name}.")),
            (false, None) => return Err(format!("You do not follow {name}.")),
            (true, None) => {
                if st.houses.get(h).is_none() { return Err("That house has passed out of the world's memory.".into()); }
                let head = crate::news::head_of(&st, h, world::people::NONE);
                if head == world::people::NONE { return Err(format!("No one of {name} is left living to follow.")); }
                let brought = !st.chars[head].tracked;
                if brought { ops.push(Self::track(&mut st, head, true, h)); }
                let letter = crate::news::followed_letter(&st, h, head);
                follows.push(crate::news::Follow { house: h, since: st.year, head, brought, heads: vec![(head, st.year, letter.clone())] });
                letter
            }
            (false, Some(i)) => {
                let f = follows.remove(i);
                let ends = f.brought && st.chars.get(f.head).is_some_and(|c| c.alive && c.tracked);
                if ends { ops.push(Self::track(&mut st, f.head, false, h)); }
                if ends { format!("You no longer follow {name}, nor {}.", crate::sheet::full_name(&st, f.head)) } else { format!("You no longer follow {name}.") }
            }
        };
        self.record_follows(ops, &follows);
        drop(st);
        self.save();
        self.snap_stale.store(true, Ordering::SeqCst);
        self.books_stale.store(true, Ordering::SeqCst);
        Ok(said)
    }

    /// Each followed house whose head has died, left it, or been passed over for a kinsman on a throne: the tracking
    /// goes on to the next head, the act is written into the record in its place, and the letters are returned with
    /// the new heads (NONE where a line has ended). Called after every year run and every act of the gods, never in a
    /// replay, which reads the acts instead. Changes nothing when no head has changed.
    fn hand_over(&self, st: &mut State) -> Vec<(String, usize)> {
        let mut follows = self.follows();
        let mut ops = vec![];
        let mut out = vec![];
        for f in follows.iter_mut() {
            let now = crate::news::head_of(st, f.house, f.head);
            if now == f.head { continue; }
            let text = crate::news::succession(st, f.house, f.head, now);
            f.brought = now != world::people::NONE && !st.chars[now].tracked;
            if f.brought { ops.push(Self::track(st, now, true, f.house)); }
            f.head = now;
            f.heads.push((now, st.year, text.clone()));
            out.push((text, now));
        }
        if !out.is_empty() { self.record_follows(ops, &follows); }
        out
    }

    /// The chronicle and the details written whole from the world's record. A world keeps the last
    /// `memory_years` of its record (`core/src/memory.rs`); the books say how much came before.
    fn rewrite_chronicle(&self, st: &State) -> std::io::Result<()> {
        let (name, seed) = (self.name(), self.seed());
        let mut c = format!("# The Chronicle of {name} (seed {seed})\n\n");
        let mut d = String::new();
        let gone = &st.forgotten;
        if gone.entries > 0 {
            let from = st.log.first().map_or(st.year, |e| e.0);
            c += &format!("*{} earlier entries have passed out of the world's memory; this chronicle begins in year {from}.*\n\n", gone.entries - gone.minor);
            d += &format!("*{} earlier entries have passed out of the world's memory; these details begin in year {from}.*\n\n", gone.minor);
        }
        for (y, minor, t) in &st.log {
            let line = format!("- **Year {y}.** {t}\n");
            if *minor { d += &line } else { c += &line }
        }
        *lk(&self.book_from) = gone.entries as usize;
        fs::write(self.dir.join("chronicle.md"), c)?;
        fs::write(self.dir.join("details.md"), d)
    }

    /// New chronicle entries into the files and the event log. The books do not grow with the world's age: once
    /// as much of them has passed out of the world's memory as is still in it, they are written afresh from what
    /// it remembers, and the event list with them.
    fn flush(&self, st: &State) {
        let mut idx = lk(&self.ev_index);
        let base = st.forgotten.entries as usize;
        let stale = base.saturating_sub(*lk(&self.book_from));
        if stale > 0 && stale >= st.log.len() {
            let _ = self.rewrite_chronicle(st);
            let mut ev = lk(&self.events);
            ev.clear();
            for ((y, minor, t), kind) in st.log.iter().zip(st.log_kind.iter()) { ev.push(Event { year: *y, cat: cat_of(kind, t), major: !minor, text: t.clone() }); }
            *idx = base + st.log.len();
            return;
        }
        let from = idx.saturating_sub(base);
        if from >= st.log.len() { return; }
        let open = |n: &str| OpenOptions::new().create(true).append(true).open(self.dir.join(n));
        let (mut cf, mut df) = (open("chronicle.md").ok(), open("details.md").ok());
        let mut ev = lk(&self.events);
        for ((y, minor, t), kind) in st.log[from..].iter().zip(st.log_kind[from..].iter()) {
            let line = format!("- **Year {y}.** {t}\n");
            if *minor { if let Some(f) = df.as_mut() { let _ = f.write_all(line.as_bytes()); } }
            else if let Some(f) = cf.as_mut() { let _ = f.write_all(line.as_bytes()); }
            ev.push(Event { year: *y, cat: cat_of(kind, t), major: !minor, text: t.clone() });
        }
        *idx = base + st.log.len();
    }

    /// What stops a watched run, kept with the world (beside its record, not in it: it does not change the world).
    pub fn set_watch(&self, watch: crate::news::Watch) {
        lk(&self.meta)["watch"] = json!(watch.on);
        lk(&self.desk).watch = watch;
        self.save();
    }

    /// Run the world forward on a worker thread; `stop` ends it at the end of the current year. A watched run has
    /// no end of its own: it goes on until the desk says something worth stopping for has happened. Either way the
    /// record gains one year at a time, so a watched run replays as the same years a counted one would.
    pub fn advance(self: &Arc<Self>, years: i64, watch: bool) {
        if self.broken.load(Ordering::SeqCst) {
            *lk(&self.message) = Some("This world broke during a year and takes no more; reopen it to replay its record.".into());
            return;
        }
        if self.running.swap(true, Ordering::SeqCst) { return; }
        if self.ended() { self.running.store(false, Ordering::SeqCst); return; }
        install_hook();
        self.stop.store(false, Ordering::SeqCst);
        self.done.store(0, Ordering::SeqCst);
        self.total.store(if watch { 0 } else { years }, Ordering::SeqCst);
        self.watching.store(watch, Ordering::SeqCst);
        let s = Arc::clone(self);
        let spawned = thread::Builder::new().name(WORKER.into()).spawn(move || {
            let t0 = Instant::now();
            let start = s.year_now.load(Ordering::SeqCst);
            let mut saved = Instant::now();
            let mut snapped = Instant::now();
            let mut broke = None;
            let (before, mut followed) = {
                let st = lk(&s.world);
                (crate::news::vitals(&st), st.chars.iter().filter(|c| c.tracked && c.alive).map(|c| c.id).collect::<Vec<usize>>())
            };
            let first = lk(&s.events).len();
            lk(&s.desk).stopped_for = None;
            for n in 0..years {
                if s.stop.load(Ordering::SeqCst) { break; }
                let began = Instant::now();
                // the seats that are due give their orders before the year runs; a seat at the keyboard stops the run
                if let Err(why) = s.table.consult(&s) {
                    lk(&s.desk).stopped_for = Some(why);
                    s.stop.store(true, Ordering::SeqCst);
                    break;
                }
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
                // a seat whose person died this year goes on with their heir, or is emptied
                s.table.after_year(&s, &mut st);
                let seen = lk(&s.events).len();
                s.flush(&st);
                // the desk reads the year's entries; it is told the world, and changes nothing in it
                let mut why = { let ev = lk(&s.events); lk(&s.desk).post(&st, &ev[seen.min(ev.len())..], &mut followed, watch) };
                // a followed house whose head died this year goes on to the next, with a letter
                let handed = s.hand_over(&mut st);
                if !handed.is_empty() {
                    followed.extend(handed.iter().map(|h| h.1).filter(|&c| c != world::people::NONE));
                    let texts: Vec<String> = handed.into_iter().map(|h| h.0).collect();
                    let also = lk(&s.desk).handed(st.year, &texts);
                    why = why.or(also);
                }
                if let Some(why) = why { lk(&s.desk).stopped_for = Some(why); s.stop.store(true, Ordering::SeqCst); }
                let y = st.year;
                s.year_now.store(y, Ordering::SeqCst);
                if y % 100 == 0 {
                    let maps = s.dir.join("maps");
                    let _ = crate::map::write_png(&st, &maps.join(format!("year-{y:05}.png")), s.seed());
                    // a map a century for the last thousand years, one a thousand years before that
                    let old = y - 1000;
                    if old > 0 && old % 1000 != 0 { let _ = fs::remove_file(maps.join(format!("year-{old:05}.png"))); }
                }
                drop(st);
                s.done.store(n + 1, Ordering::SeqCst);
                let asked = Instant::now();
                while s.want_view.load(Ordering::SeqCst) && asked.elapsed() < std::time::Duration::from_millis(250) { thread::sleep(std::time::Duration::from_millis(2)); }
                // a slower pace: the year is held until its time is up, and a stop or a change of pace is seen at once
                while !s.stop.load(Ordering::SeqCst) && began.elapsed() < Duration::from_millis(PACES[s.pace.load(Ordering::SeqCst).min(PACES.len() - 1)]) {
                    thread::sleep(Duration::from_millis(10));
                }
                if saved.elapsed() >= SAVE_EVERY { s.save(); saved = Instant::now(); }
                if snapped.elapsed() >= SNAPSHOT_EVERY {
                    // the record first: a snapshot ahead of the record on disk would be set aside on opening
                    let st = lk(&s.world);
                    s.save();
                    s.write_snapshot(&st);
                    drop(st);
                    (saved, snapped) = (Instant::now(), Instant::now());
                }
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
                if end - start >= SNAPSHOT_YEARS { let st = lk(&s.world); s.write_snapshot(&st); } else if end > start { s.snap_stale.store(true, Ordering::SeqCst); }
                {
                    let st = lk(&s.world);
                    let ev = lk(&s.events);
                    let mut desk = lk(&s.desk);
                    let why = desk.stopped_for.clone();
                    desk.digest = Some(crate::news::Digest::of(&ev[first.min(ev.len())..], start, end, Some(before), &st, t0.elapsed().as_secs_f64(), why, false));
                    desk.fresh = true;
                }
                if !s.books_stale.load(Ordering::SeqCst) {
                    *lk(&s.message) = Some(format!("Year {end}. The books and the map are written ({:.1} s).", t0.elapsed().as_secs_f64()));
                }
            }
            s.watching.store(false, Ordering::SeqCst);
            s.running.store(false, Ordering::SeqCst);
        });
        if spawned.is_err() {
            self.watching.store(false, Ordering::SeqCst);
            *lk(&self.message) = Some("Could not start the years: no thread was available.".into());
            self.running.store(false, Ordering::SeqCst);
        }
    }

    /// The books, the latest map and the tracked lives. A panic while writing them is caught: the years that ran stay
    /// run and recorded, `running` is still cleared, and the message says the books were not written.
    pub fn write_books(&self) {
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.write_books_now())).is_err() {
            let why = lk(&LAST_PANIC).take().unwrap_or_else(|| "unknown failure".into());
            let text = format!("The books could not be written ({why}). The world and its record are safe; the books are written again after the next years.");
            eprintln!("{text}");
            *lk(&self.message) = Some(text);
            self.books_stale.store(true, Ordering::SeqCst);
        }
    }

    fn write_books_now(&self) {
        let st = lk(&self.world);
        let _ = crate::map::write_png(&st, &self.dir.join("maps").join("latest.png"), self.seed());
        let _ = crate::books::write_all(&st, &self.dir, self.seed());
        let _ = crate::stats::write_metrics(&st, &self.dir, self.seed(), self.nudge());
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
        // the houses followed: the letters of each succession, in order (a world that follows none writes nothing here)
        for f in self.follows() {
            out += &format!("## {} (followed since year {})\n\n", crate::news::house_name(st, f.house), f.since);
            for (_, y, t) in &f.heads { out += &format!("- **{y}** {t}\n"); }
            out += "\n";
        }
        fs::write(self.dir.join("tracked.md"), out)
    }

    /// An act of the gods, done to the world and written into its record.
    pub fn god(&self, act: &str, args: serde_json::Map<String, Value>) -> Result<String, String> {
        if self.running.load(Ordering::SeqCst) { return Err("wait for the years to finish".into()); }
        if self.broken.load(Ordering::SeqCst) { return Err("this world broke during a year; reopen it first".into()); }
        let mut st = lk(&self.world);
        // A panic inside an act would end the interface: the world is left as the act broke it, so it is marked broken
        // and the act is not recorded, and reopening replays the world to just before it.
        let Ok(out) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| st.god_act(act, &args))) else {
            drop(st);
            self.broken.store(true, Ordering::SeqCst);
            let why = lk(&LAST_PANIC).take().unwrap_or_else(|| "unknown failure".into());
            let text = format!("The act ({act}) broke the world ({why}). It is not in the record; reopening the world replays it to just before the act.");
            eprintln!("{text}");
            *lk(&self.message) = Some(text.clone());
            return Err(text);
        };
        // Recorded whether or not it worked: an act can change the world before it fails, and the replay must match.
        self.record(json!(["god", act, Value::Object(args)]));
        // a head struck down by the gods hands the house on now, not when the next year turns
        let handed = self.hand_over(&mut st);
        if !handed.is_empty() { let texts: Vec<String> = handed.into_iter().map(|h| h.0).collect(); lk(&self.desk).handed(st.year, &texts); }
        self.flush(&st);
        drop(st);
        self.save();
        self.snap_stale.store(true, Ordering::SeqCst);
        if out.is_ok() { self.books_stale.store(true, Ordering::SeqCst); }
        out
    }

    /// An order from whoever plays a person (`world::agency`), done to the world and written into its record. For
    /// the screen, between runs.
    pub fn order(&self, act: &str, args: serde_json::Map<String, Value>) -> Result<String, String> {
        if self.running.load(Ordering::SeqCst) { return Err("wait for the years to finish".into()); }
        if self.broken.load(Ordering::SeqCst) { return Err("this world broke during a year; reopen it first".into()); }
        let mut st = lk(&self.world);
        let out = self.order_on(&mut st, act, args);
        self.flush(&st);
        drop(st);
        self.save();
        self.snap_stale.store(true, Ordering::SeqCst);
        if out.is_ok() { self.books_stale.store(true, Ordering::SeqCst); }
        out
    }

    /// The same, with the world already held: the table gives its seats' orders this way between the years of a run.
    /// An order that panics marks the world broken and is not recorded, as an act of the gods that panics is not.
    pub(crate) fn order_on(&self, st: &mut State, act: &str, args: serde_json::Map<String, Value>) -> Result<String, String> {
        if self.broken.load(Ordering::SeqCst) { return Err("this world broke during a year; reopen it first".into()); }
        let Ok(out) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| st.order_act(act, &args))) else {
            self.broken.store(true, Ordering::SeqCst);
            let why = lk(&LAST_PANIC).take().unwrap_or_else(|| "unknown failure".into());
            let text = format!("The order ({act}) broke the world ({why}). It is not in the record; reopening the world replays it to just before the order.");
            eprintln!("{text}");
            *lk(&self.message) = Some(text.clone());
            return Err(text);
        };
        // recorded whether or not it was taken, as acts are: a refusal changes nothing, and replays as one
        self.record(json!(["order", act, Value::Object(args)]));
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
        if self.broken.load(Ordering::SeqCst) { return; }
        if self.books_stale.load(Ordering::SeqCst) { self.write_books(); }
        self.settle();
    }
}

/// Add an entry to a record: a run of years joins a run just before it, anything else is an entry of its own.
fn push_op(m: &mut Value, op: Value) {
    if !m["ops"].is_array() { m["ops"] = json!([]); }
    let Some(ops) = m["ops"].as_array_mut() else { return };
    if op[0] == "step" {
        if let Some(last) = ops.last_mut() {
            if last[0] == "step" { let n = last[1].as_i64().unwrap_or(0) + op[1].as_i64().unwrap_or(0); last[1] = json!(n); return; }
        }
    }
    ops.push(op);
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

    /// A slower pace holds each year to its time, and the world grown is the same at any pace.
    #[test]
    fn a_slower_pace_holds_each_year_and_changes_nothing() {
        let dir = std::env::temp_dir().join(format!("ageforge-pace-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (a, b) = (dir.join("a"), dir.join("b"));
        let fast = Session::create(&a, "fast", 8, 96, 54).unwrap();
        fast.advance(4, false);
        wait(&fast);
        let slow = Session::create(&b, "slow", 8, 96, 54).unwrap();
        slow.pace.store(2, Ordering::SeqCst); // 100 ms a year
        let t = Instant::now();
        slow.advance(4, false);
        wait(&slow);
        assert!(t.elapsed() >= Duration::from_millis(400), "four years at 100 ms each took {:?}", t.elapsed());
        let pop = |s: &Arc<Session>| { let st = lk(&s.world); (st.year, st.towns.iter().map(|t| t.pop).sum::<f64>().to_bits()) };
        assert_eq!(pop(&fast), pop(&slow), "the pace changed the world");
        assert_eq!(pace_words(0), "full speed");
        assert_eq!(pace_words(3), "4 years a second");
        assert_eq!(pace_words(5), "a year a second");
        assert_eq!(pace_words(7), "a year every 5 seconds");
        drop(fast);
        drop(slow);
        let _ = fs::remove_dir_all(&dir);
    }

    fn wait(s: &Arc<Session>) { wait_for_years(s) }

    fn print(st: &State) -> (Vec<(i64, bool, String)>, Vec<u64>, usize) {
        (st.log.clone(), st.towns.iter().map(|t| t.pop.to_bits()).collect(), st.chars.len())
    }

    /// A run that never ends fails the test waiting on it at the limit, and is asked to stop, instead of holding the
    /// test (and CI) until the job's own limit.
    #[test]
    fn a_run_that_never_ends_fails_its_wait() {
        let dir = scratch("never-ends");
        let s = Session::create(&dir, "never", 3, 64, 36).unwrap();
        s.running.store(true, Ordering::SeqCst); // as a years thread that never finishes leaves it
        let waited = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| wait_for_years_within(&s, Duration::from_millis(50))));
        let stop_asked = s.stop.load(Ordering::SeqCst);
        s.running.store(false, Ordering::SeqCst);
        s.stop.store(false, Ordering::SeqCst);
        drop(s);
        let _ = fs::remove_dir_all(&dir);
        assert!(waited.is_err(), "a run that never ends was waited on without limit");
        assert!(stop_asked, "the wait gave up without asking the run to stop");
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
        s.advance(3, false);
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
        s.advance(12, false);
        wait(&s);
        let a = |pairs: &[(&str, Value)]| pairs.iter().map(|(k, v)| (k.to_string(), v.clone())).collect::<serde_json::Map<_, _>>();
        let _ = s.god("grant_gold", a(&[("kid", json!(0)), ("amount", json!(400))]));
        let _ = s.god("strike_down", a(&[("c", json!(3))]));
        let _ = s.god("set_stat", a(&[("c", json!(-1)), ("key", json!("nonsense"))]));
        let _ = s.god("send_plague", a(&[("kid", json!(1))]));
        let _ = s.god("make_hero", a(&[("c", json!(5))]));
        s.advance(9, false);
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
        s.advance(3, false);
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
        s.advance(6, false);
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
        s.advance(40, false);
        wait(&s);
        assert!(!s.broken.load(Ordering::SeqCst), "the world broke: {:?}", lk(&s.message));
        let straight = print(&lk(&s.world));
        drop(s);
        let s = Session::create(&b, "small", 6, 60, 30).unwrap();
        s.advance(17, false);
        wait(&s);
        drop(s);
        let s = Session::load(&b).unwrap();
        s.advance(23, false);
        wait(&s);
        let resumed = print(&lk(&s.world));
        assert_eq!(lk(&s.world).year, 40);
        drop(s);
        for d in [&a, &b] { let _ = fs::remove_dir_all(d); }
        assert_eq!(straight, resumed, "the resumed world differs from the single run");
    }

    // -----------------------------------------------------------------------------------------------------------
    // The snapshot: a world opens from its image, the record stays the authority, and a change of rules is crossed.

    fn meta_of(dir: &Path) -> Value { serde_json::from_str(&fs::read_to_string(dir.join("meta.json")).unwrap()).unwrap() }
    fn opened(s: &Arc<Session>) -> String { lk(&s.opened).clone() }
    /// The whole world, every field of it, as bytes.
    fn whole(s: &Arc<Session>) -> Vec<u8> { lk(&s.world).to_snapshot("") }

    /// A world saved with its snapshot opens from it without replaying, and is the world its record replays to: run
    /// on, the two stay one world in every field, and the same world as a single run that was never closed.
    #[test]
    fn a_world_opens_from_its_snapshot_as_the_world_its_record_replays_to() {
        let (a, b, c) = (scratch("snap-read"), scratch("snap-replayed"), scratch("snap-straight"));
        for d in [&a, &b] {
            let s = Session::create(d, "snap", 11, 96, 54).unwrap();
            s.advance(14, false);
            wait(&s);
            let k = { let st = lk(&s.world); (0..st.realms.len()).find(|&k| !st.realms[k].extinct).unwrap() };
            let mut args = serde_json::Map::new();
            args.insert("kid".into(), json!(k));
            args.insert("amount".into(), json!(750.0));
            s.god("grant_gold", args).unwrap();
            s.advance(6, false);
            wait(&s);
            drop(s);
            assert!(d.join(SNAPSHOT).is_file(), "a closed world left no snapshot");
        }
        fs::remove_file(b.join(SNAPSHOT)).unwrap();
        let (read, replayed) = (Session::load(&a).unwrap(), Session::load(&b).unwrap());
        assert!(opened(&read).starts_with("Opened from its snapshot ("), "{}", opened(&read));
        assert!(opened(&replayed).starts_with("Replayed its record ("), "{}", opened(&replayed));
        assert_eq!(lk(&read.world).year, 20);
        assert!(whole(&read) == whole(&replayed), "the snapshot is not the world the record replays to");
        assert!(lk(&read.message).is_none(), "opening from a snapshot has nothing to tell the player");
        assert!(verify(&a).unwrap().contains("the same world"));
        for s in [&read, &replayed] { s.advance(9, false); wait(s); }
        assert!(whole(&read) == whole(&replayed), "run on, the world read from its snapshot parted from the replayed one");
        // the chronicle on disk is the same either way
        assert_eq!(fs::read(a.join("chronicle.md")).unwrap(), fs::read(b.join("chronicle.md")).unwrap());
        assert_eq!(fs::read(a.join("details.md")).unwrap(), fs::read(b.join("details.md")).unwrap());
        // and a single run, never closed, is that world too
        let s = Session::create(&c, "snap", 11, 96, 54).unwrap();
        s.advance(14, false);
        wait(&s);
        let k = { let st = lk(&s.world); (0..st.realms.len()).find(|&k| !st.realms[k].extinct).unwrap() };
        let mut args = serde_json::Map::new();
        args.insert("kid".into(), json!(k));
        args.insert("amount".into(), json!(750.0));
        s.god("grant_gold", args).unwrap();
        s.advance(15, false);
        wait(&s);
        assert!(whole(&s) == whole(&read), "closed, reopened from its snapshot and run on, it is not the world of a single run");
        drop((s, read, replayed));
        // a world opened by replaying has its snapshot again once it is closed
        assert!(b.join(SNAPSHOT).is_file(), "a world opened from its record was closed without a snapshot");
        for d in [&a, &b, &c] { let _ = fs::remove_dir_all(d); }
    }

    /// A record that runs on past its snapshot (a kill mid-run, or acts of the gods since): the snapshot is read and
    /// only the rest of the record is replayed.
    #[test]
    fn a_record_ahead_of_its_snapshot_replays_only_the_rest() {
        let dir = scratch("snap-tail");
        let s = Session::create(&dir, "tail", 5, 96, 54).unwrap();
        s.advance(10, false);
        wait(&s);
        let early = fs::read(dir.join(SNAPSHOT)).unwrap();
        s.advance(4, false);
        wait(&s);
        let mut args = serde_json::Map::new();
        args.insert("text".into(), json!("A note from the gods."));
        s.god("god_note", args).unwrap();
        s.advance(3, false);
        wait(&s);
        let end = whole(&s);
        drop(s);
        // the snapshot of year 10 under a record of 17 years and an act
        fs::write(dir.join(SNAPSHOT), &early).unwrap();
        let r = Session::load(&dir).unwrap();
        assert!(opened(&r).starts_with("Opened from its snapshot, and replayed the 3 entries"), "{}", opened(&r));
        assert_eq!(lk(&r.world).year, 17);
        assert!(whole(&r) == end, "the snapshot and the rest of the record did not make the world that was saved");
        drop(r);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A snapshot that is damaged, or of another world, or of another record, is set aside and the record replayed:
    /// the record is the authority, and the world still opens.
    #[test]
    fn a_snapshot_that_cannot_be_trusted_is_set_aside_for_the_record() {
        let (dir, other) = (scratch("snap-distrust"), scratch("snap-other"));
        let s = Session::create(&dir, "distrust", 5, 96, 54).unwrap();
        s.advance(8, false);
        wait(&s);
        let end = whole(&s);
        drop(s);
        let good = fs::read(dir.join(SNAPSHOT)).unwrap();
        let s = Session::create(&other, "other", 6, 96, 54).unwrap();
        s.advance(8, false);
        wait(&s);
        drop(s);
        let mut flipped = good.clone();
        let mid = flipped.len() / 2;
        flipped[mid] ^= 1;
        for (what, bytes) in [("damaged", flipped), ("cut short", good[..good.len() / 3].to_vec()), ("another world's", fs::read(other.join(SNAPSHOT)).unwrap()), ("no snapshot", b"words".to_vec())] {
            fs::write(dir.join(SNAPSHOT), bytes).unwrap();
            let r = Session::load(&dir).unwrap_or_else(|e| panic!("a world with a snapshot that is {what} did not open: {e}"));
            assert!(opened(&r).starts_with("Replayed its record (its snapshot was set aside"), "{what}: {}", opened(&r));
            assert!(whole(&r) == end, "{what}: the replayed world is not the world that was saved");
            assert!(verify(&dir).is_err(), "{what}: verify passed a snapshot that cannot be used");
            drop(r);
            assert!(fs::read(dir.join(SNAPSHOT)).unwrap() == good, "{what}: closing did not write the snapshot afresh");
        }
        // a record changed under a good snapshot: the snapshot is of another history
        let mut m = meta_of(&dir);
        m["ops"] = json!([["step", 3], ["god", "god_note", {"text": "An afterthought."}], ["step", 5]]);
        fs::write(dir.join("meta.json"), m.to_string()).unwrap();
        let r = Session::load(&dir).unwrap();
        assert!(opened(&r).contains("not the one it was taken of") || opened(&r).contains("shorter"), "{}", opened(&r));
        assert!(whole(&r) != end);
        drop(r);
        for d in [&dir, &other] { let _ = fs::remove_dir_all(d); }
    }

    /// A world grown under older rules opens from its snapshot, as it was written, and grows on under this build's
    /// rules. The snapshot is kept for good as the world the old rules left, and the record starts again from it, so
    /// the world still opens with its rolling snapshot gone. Without a whole snapshot it is refused, as it always was.
    #[test]
    fn a_world_grown_under_older_rules_opens_from_its_snapshot_and_grows_on() {
        let (dir, straight) = (scratch("snap-rules"), scratch("snap-rules-straight"));
        let old = RULES_VERSION - 1;
        let s = Session::create(&dir, "elder", 12, 96, 54).unwrap();
        s.advance(12, false);
        wait(&s);
        let at_twelve = whole(&s);
        drop(s);
        // as a build of the older rules would have left it
        let mut m = meta_of(&dir);
        m["rules"] = json!(old);
        fs::write(dir.join("meta.json"), m.to_string()).unwrap();
        let chronicle = fs::read(dir.join("chronicle.md")).unwrap();

        // no snapshot: refused, and nothing touched
        let image = fs::read(dir.join(SNAPSHOT)).unwrap();
        fs::remove_file(dir.join(SNAPSHOT)).unwrap();
        let e = Session::load(&dir).err().expect("a world of older rules opened with no snapshot");
        assert!(e.contains(&format!("rules {old}")) && e.contains("no snapshot"), "{e}");
        // a record that runs past the snapshot: refused, for those years cannot be replayed under these rules
        fs::write(dir.join(SNAPSHOT), &image).unwrap();
        let mut longer = m.clone();
        longer["ops"] = json!([["step", 15]]);
        fs::write(dir.join("meta.json"), longer.to_string()).unwrap();
        let e = Session::load(&dir).err().expect("a world of older rules opened with years its snapshot does not hold");
        assert!(e.contains("past its snapshot"), "{e}");
        assert_eq!(fs::read(dir.join("chronicle.md")).unwrap(), chronicle, "a refused world's chronicle was rewritten");
        assert!(!dir.join(format!("rules-{old}.snap")).exists(), "a refused world was given an epoch");
        // rules newer than the build's: refused whatever the snapshot
        let mut newer = m.clone();
        newer["rules"] = json!(RULES_VERSION + 1);
        fs::write(dir.join("meta.json"), newer.to_string()).unwrap();
        assert!(Session::load(&dir).err().is_some_and(|e| e.contains("newer")));

        // the world as the older build left it: opens from its snapshot, as written
        fs::write(dir.join("meta.json"), m.to_string()).unwrap();
        let s = Session::load(&dir).unwrap();
        assert!(opened(&s).contains(&format!("it grew under rules {old} and grows on under rules {RULES_VERSION}")), "{}", opened(&s));
        assert!(lk(&s.message).as_ref().is_some_and(|t| t.contains("Its past stays as it was written")), "the player was not told");
        assert!(whole(&s) == at_twelve, "the world was not read as it was written");
        let m2 = meta_of(&dir);
        assert_eq!(m2["rules"], json!(RULES_VERSION));
        assert_eq!(m2["ops"], json!([]));
        assert_eq!(m2["epochs"], json!([{"rules": old, "to": 12, "ops": [["step", 12]], "left": format!("rules-{old}.snap")}]));
        assert!(fs::read(dir.join(format!("rules-{old}.snap"))).unwrap() == image, "the kept snapshot is not the one the old rules left");
        s.advance(7, false);
        wait(&s);
        let at_nineteen = whole(&s);
        drop(s);
        assert_eq!(meta_of(&dir)["ops"], json!([["step", 7]]));
        // reopened from its rolling snapshot
        let s = Session::load(&dir).unwrap();
        assert!(opened(&s).starts_with("Opened from its snapshot ("), "{}", opened(&s));
        assert!(whole(&s) == at_nineteen);
        drop(s);
        // and with the rolling snapshot gone, from the kept one and the record since
        fs::remove_file(dir.join(SNAPSHOT)).unwrap();
        let s = Session::load(&dir).unwrap();
        assert!(opened(&s).starts_with("Replayed its record ("), "{}", opened(&s));
        assert_eq!(lk(&s.world).year, 19);
        assert!(whole(&s) == at_nineteen, "the kept snapshot and the record since did not make the world that was saved");
        assert!(verify(&dir).is_err(), "verify passed with no snapshot to check");
        drop(s);
        assert!(verify(&dir).unwrap().contains("the same world"));
        // the rules did not in fact change in this test, so the world must also be the single run of nineteen years
        let s = Session::create(&straight, "elder", 12, 96, 54).unwrap();
        s.advance(19, false);
        wait(&s);
        assert!(whole(&s) == at_nineteen, "crossing the change of rules changed the world");
        drop(s);
        // with the kept snapshot gone the world cannot be grown again, and says so
        fs::remove_file(dir.join(SNAPSHOT)).unwrap();
        fs::remove_file(dir.join(format!("rules-{old}.snap"))).unwrap();
        let e = Session::load(&dir).err().expect("a world opened without the snapshot its older rules left");
        assert!(e.contains(&format!("rules-{old}.snap")), "{e}");
        // a fresh start clears every snapshot a world wrote
        fs::write(dir.join(format!("rules-{old}.snap")), &image).unwrap();
        fs::write(dir.join("keep.txt"), "mine").unwrap();
        clear_world_dir(&dir).unwrap();
        assert!(!dir.join(format!("rules-{old}.snap")).exists() && !dir.join(SNAPSHOT).exists() && dir.join("keep.txt").exists());
        for d in [&dir, &straight] { let _ = fs::remove_dir_all(d); }
    }
    /// A watched run is the same years as a counted one: however often it stops for the news, the world is the one
    /// a single counted run grows, and its record replays to that world too.
    #[test]
    fn a_watched_run_grows_the_same_world_as_a_counted_one() {
        let (a, b) = (scratch("watch-counted"), scratch("watch-watched"));
        for d in [&a, &b] { fs::create_dir_all(d).unwrap(); }
        let s = Session::create(&b, "watched", 6, 60, 30).unwrap();
        // everything ticked, so it stops as often as it can
        s.set_watch(crate::news::Watch { on: crate::news::STOPS.iter().map(|x| x.0).collect() });
        while s.year_now.load(Ordering::SeqCst) < 45 {
            s.advance(i64::MAX / 4, true);
            let t0 = Instant::now();
            while s.running.load(Ordering::SeqCst) {
                if s.year_now.load(Ordering::SeqCst) >= 45 { s.stop.store(true, Ordering::SeqCst); }
                if t0.elapsed() > TEST_RUN_LIMIT {
                    s.stop.store(true, Ordering::SeqCst);
                    panic!("a watched run was still going after {} s, at year {}", TEST_RUN_LIMIT.as_secs(), s.year_now.load(Ordering::SeqCst));
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            assert!(!s.broken.load(Ordering::SeqCst), "the world broke: {:?}", lk(&s.message));
            let d = lk(&s.desk).digest.clone().expect("a run ended with no digest");
            assert_eq!(d.to, s.year_now.load(Ordering::SeqCst));
            if let Some(why) = &d.why { assert!(why.starts_with(&format!("Stopped in year {}: ", d.to)), "{why}"); }
        }
        let end = s.year_now.load(Ordering::SeqCst);
        let watched = print(&lk(&s.world));
        drop(s);
        let r = Session::load(&b).unwrap();
        let replayed = print(&lk(&r.world));
        assert_eq!(lk(&r.desk).watch.on.len(), crate::news::STOPS.len(), "what stops time was not kept with the world");
        drop(r);
        let s = Session::create(&a, "counted", 6, 60, 30).unwrap();
        s.advance(end, false);
        wait(&s);
        let counted = print(&lk(&s.world));
        drop(s);
        for d in [&a, &b] { let _ = fs::remove_dir_all(d); }
        assert_eq!(counted, watched, "the watched world differs from the counted one");
        assert_eq!(counted, replayed, "the watched world's record replays to another world");
    }

    /// Opening a world tells how far its replay has come, can be called off with nothing written, and left alone
    /// arrives at the same world as before.
    #[test]
    fn opening_a_world_tells_its_years_and_can_be_called_off() {
        let dir = scratch("opening");
        fs::create_dir_all(&dir).unwrap();
        let s = Session::create(&dir, "opening", 6, 60, 30).unwrap();
        s.advance(25, false);
        wait(&s);
        let straight = print(&lk(&s.world));
        drop(s);
        // a world with a snapshot opens from it at once; the replay this test watches is the one a world without
        // a usable snapshot gets (one saved before snapshots, or one whose snapshot was set aside)
        fs::remove_file(dir.join(SNAPSHOT)).unwrap();
        let files = || (fs::read(dir.join("meta.json")).unwrap(), fs::read(dir.join("chronicle.md")).unwrap(), fs::read(dir.join("details.md")).unwrap());
        let before = files();
        // called off before its first year: refused with the word for it, and the folder is as it was
        let o = Opening::default();
        o.cancel.store(true, Ordering::SeqCst);
        assert_eq!(Session::load_with(&dir, &o).err().as_deref(), Some(CANCELLED));
        assert_eq!((o.year.load(Ordering::SeqCst), o.of.load(Ordering::SeqCst)), (0, 25));
        assert!(before == files(), "a cancelled opening wrote to the world's folder");
        // called off part-way, from another thread, as the screen does it
        let o = Arc::new(Opening::default());
        let (o2, d2) = (Arc::clone(&o), dir.clone());
        let job = thread::spawn(move || Session::load_with(&d2, &o2).map(|s| s.year_now.load(Ordering::SeqCst)));
        while o.year.load(Ordering::SeqCst) < 3 && !job.is_finished() { thread::sleep(Duration::from_micros(200)); }
        o.cancel.store(true, Ordering::SeqCst);
        match job.join().unwrap() {
            Err(e) => { assert_eq!(e, CANCELLED); assert!(o.year.load(Ordering::SeqCst) < 25); assert!(before == files(), "a cancelled opening wrote to the world's folder"); }
            Ok(year) => assert_eq!(year, 25), // the replay won the race: it opened whole
        }
        // left alone it counts every year and arrives at the same world, with the last run on its desk
        let o = Opening::default();
        let r = Session::load_with(&dir, &o).unwrap();
        assert_eq!((o.year.load(Ordering::SeqCst), o.of.load(Ordering::SeqCst)), (25, 25));
        assert_eq!(print(&lk(&r.world)), straight, "the world opened year by year differs");
        assert!(lk(&r.desk).digest.as_ref().is_some_and(|d| d.again && (d.from, d.to) == (0, 25)), "no digest of the last run");
        drop(r);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A followed house hands its tracking on: following it is a `track` act in the record, a head struck down by
    /// the gods hands on at once and one who dies in the years hands on at the end of that year, each with a letter
    /// and an act in the record. The world opened again by replaying the whole record is the same world, byte for
    /// byte, tracking the same head; and unfollowing ends the tracking the house began, also in the record.
    #[test]
    fn a_followed_house_hands_on_to_its_heir_and_replays_the_same() {
        use crate::news::Follow;
        use world::people::NONE;
        let dir = scratch("house");
        let s = Session::create(&dir, "house", 8, 96, 54).unwrap();
        s.advance(30, false);
        wait(&s);
        // the house with the most living members, so a death leaves someone to hand on to
        let h = { let st = lk(&s.world);
                  st.houses.ids().max_by_key(|&h| (st.living.iter().filter(|&&c| st.chars[c].alive && st.chars[c].house == h).count(), std::cmp::Reverse(h))).unwrap() };
        let last_op = |s: &Session| lk(&s.meta)["ops"].as_array().and_then(|o| o.last().cloned()).unwrap();
        let said = s.follow_house(h, true).unwrap();
        assert!(said.starts_with("You follow ") && said.contains("heads it"), "{said}");
        let head = s.follows()[0].head;
        assert!(head != NONE && lk(&s.world).chars[head].tracked, "following a house did not track its head");
        assert_eq!(last_op(&s), json!(["god", "track", {"c": head, "on": true, "house": h}]), "following the house is not in the record");
        assert_eq!(meta_of(&dir)["houses"][0]["house"], json!(h), "the house followed is not kept with the world");
        assert!(s.follow_house(h, true).is_err(), "a house was followed twice");
        // struck down: the heir is tracked at once, with a letter on the desk
        let a = serde_json::Map::from_iter([("c".to_string(), json!(head))]);
        s.god("strike_down", a).unwrap();
        let f: Follow = s.follows()[0].clone();
        assert_eq!(f.heads.len(), 2, "no hand-over after the head was struck down: {f:?}");
        let heir = f.head;
        assert!(heir != NONE && heir != head && lk(&s.world).chars[heir].tracked, "the heir is not tracked");
        assert!(f.heads[1].2.contains("was struck down by the gods") && f.heads[1].2.contains("heads the house now"), "{}", f.heads[1].2);
        assert!(lk(&s.desk).letters.iter().any(|l| l.text == f.heads[1].2), "the succession letter is not on the desk");
        assert_eq!(last_op(&s), json!(["god", "track", {"c": heir, "on": true, "house": h}]), "the hand-over is not in the record");
        // years run until the house has changed heads by itself, or a century (a run stops at each followed death)
        while s.follows()[0].heads.len() < 3 && s.year_now.load(Ordering::SeqCst) < 130 { s.advance(100, false); wait(&s); }
        let f = s.follows()[0].clone();
        let ops = lk(&s.meta)["ops"].as_array().cloned().unwrap();
        let acts = ops.iter().filter(|o| o[1] == "track" && o[2]["house"] == json!(h)).count();
        assert_eq!(acts, f.heads.iter().filter(|x| x.0 != NONE && x.0 != head).count() + 1, "a hand-over without its act, or an act without its hand-over: {ops:?}");
        if f.head != NONE { assert!(lk(&s.world).chars[f.head].tracked, "the house's head now is not tracked"); }
        eprintln!("{}", f.heads.iter().map(|x| format!("{}  {}", x.1, x.2)).collect::<Vec<_>>().join("\n"));
        let played = whole(&s);
        drop(s);
        // the snapshot is the record's world, and so is the whole record replayed from the seed
        assert!(verify(&dir).is_ok(), "{:?}", verify(&dir));
        fs::remove_file(dir.join(SNAPSHOT)).unwrap();
        let r = Session::load(&dir).unwrap();
        assert!(opened(&r).starts_with("Replayed its record"), "{}", opened(&r));
        assert!(whole(&r) == played, "the replayed world differs from the one played");
        assert_eq!(r.follows(), vec![f.clone()], "the house followed did not come back with the world");
        if f.head != NONE { assert!(lk(&r.world).chars[f.head].tracked, "the replayed world does not track the head"); }
        // unfollowed: the tracking the house began ends, in the record; a second unfollow is refused
        let n = lk(&r.meta)["ops"].as_array().map(|o| o.len()).unwrap();
        let said = r.follow_house(h, false).unwrap();
        assert!(said.starts_with("You no longer follow "), "{said}");
        assert!(r.follows().is_empty() && r.follow_house(h, false).is_err());
        if f.head != NONE && f.brought {
            assert_eq!(last_op(&r), json!(["god", "track", {"c": f.head, "on": false, "house": h}]), "unfollowing is not in the record");
            assert!(!lk(&r.world).chars[f.head].tracked);
        } else { assert_eq!(lk(&r.meta)["ops"].as_array().map(|o| o.len()).unwrap(), n); }
        drop(r);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Who heads a house: a crowned member first, the head while they live, then their heir, then the eldest; no one
    /// when none is left living. Following a house with no one living is refused, not recorded.
    #[test]
    fn the_head_of_a_house_is_its_crowned_or_its_heir_or_its_eldest() {
        use crate::news::head_of;
        use world::people::NONE;
        let (seed, init) = world::engine::seed_state(3);
        let mut st = State::new_world(96, 54, seed, init);
        st.run_years(40);
        let k = (0..st.realms.len()).find(|&k| !st.realms[k].extinct && st.realms[k].ruler != NONE && st.chars[st.realms[k].ruler].house != NONE).unwrap();
        let (ruler, h) = (st.realms[k].ruler, st.chars[st.realms[k].ruler].house);
        // of its blood on thrones, the one who has reigned longest heads it, and a crowned head keeps it
        let crowned: Vec<usize> = st.realms.iter().filter(|r| !r.extinct && st.chars.get(r.ruler).is_some_and(|c| c.alive && c.house == h)).map(|r| r.ruler).collect();
        let first = *crowned.iter().min_by_key(|&&c| (st.chars[c].ruled.map(|r| r.1).unwrap_or(i64::MAX), c)).unwrap();
        assert_eq!(head_of(&st, h, NONE), first, "a house on a throne is not headed by the one who has sat on one longest");
        assert_eq!(head_of(&st, h, ruler), ruler, "a crowned head was passed over for another crowned kinsman");
        let uncrowned = st.living.iter().copied().filter(|&c| st.chars[c].alive && st.chars[c].house == h && !crowned.contains(&c)).min_by_key(|&c| (st.chars[c].born, c));
        if let Some(e) = uncrowned { assert_eq!(head_of(&st, h, e), first, "a crowned kinsman did not take the house from its head"); }
        // a house none of whose blood rules: the head stays while alive, and the eldest heads it first
        if let Some(q) = st.houses.ids().find(|&q| !st.realms.iter().any(|r| !r.extinct && st.chars.get(r.ruler).is_some_and(|c| c.house == q))
                                                && st.living.iter().filter(|&&c| st.chars[c].alive && st.chars[c].house == q).count() >= 2) {
            let members: Vec<usize> = st.living.iter().copied().filter(|&c| st.chars[c].alive && st.chars[c].house == q).collect();
            let eldest = *members.iter().min_by_key(|&&c| (st.chars[c].born, c)).unwrap();
            assert_eq!(head_of(&st, q, NONE), eldest);
            let other = *members.iter().find(|&&c| c != eldest).unwrap();
            assert_eq!(head_of(&st, q, other), other, "a living head was passed over with no throne in it");
        }
        // with every member dead, no one heads it
        for c in st.living.clone() { if st.chars[c].house == h { st.kill(c, "died in a test".into()); } }
        assert_eq!(head_of(&st, h, ruler), NONE);
        let dir = scratch("nohead");
        let s = Session::create(&dir, "nohead", 3, 96, 54).unwrap();
        *lk(&s.world) = st;
        let n = lk(&s.meta)["ops"].as_array().map(|o| o.len()).unwrap();
        assert!(s.follow_house(h, true).unwrap_err().contains("left living"));
        assert!(s.follows().is_empty() && lk(&s.meta)["ops"].as_array().map(|o| o.len()).unwrap() == n, "a refused follow was recorded");
        drop(s);
        let _ = fs::remove_dir_all(&dir);
    }
}
