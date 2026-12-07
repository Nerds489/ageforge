//! The game without its interface, as a script, a player's shell or CI meets it: `ageforge run`, in a process of its
//! own, judged by what it writes and how it exits.
//!
//! Every world here is small (40 years or fewer, 120 x 68 or less) and each run takes a fraction of a second.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_ageforge");

/// Every text a run writes beside its record, in the order `ls` gives them.
const TEXTS: [&str; 19] = ["bestiary.md", "calibration.md", "chronicle.md", "details.md", "dungeons.md", "dynasties.md", "legends.md", "magic.md",
    "minds.md", "myths.md", "pirates.md", "realms.md", "seas.md", "society.md", "summary.md", "tracked.md", "trade.md", "works.md", "world.md"];

/// An empty place for one test's folders, removed when the test is done with it.
struct Scratch(PathBuf);
impl Scratch {
    fn new(tag: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("ageforge-cli-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }
    /// A world's folder is always named `world`, because the chronicle's first line carries the folder's name.
    fn world(&self, sub: &str) -> PathBuf { self.0.join(sub).join("world") }
}
impl Drop for Scratch {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn ageforge(args: &[&str]) -> Output {
    Command::new(BIN).args(args).stdin(Stdio::null()).output().expect("the game could not be started")
}

fn run(dir: &Path, seed: u64, years: i64, size: (usize, usize), more: &[&str]) -> Output {
    let (y, s, w, h) = (years.to_string(), seed.to_string(), size.0.to_string(), size.1.to_string());
    let mut args = vec!["run", "--years", &y, "--seed", &s, "--width", &w, "--height", &h, "--dir", dir.to_str().unwrap()];
    args.extend_from_slice(more);
    ageforge(&args)
}

fn out(o: &Output) -> String { String::from_utf8_lossy(&o.stdout).to_string() }
fn err(o: &Output) -> String { String::from_utf8_lossy(&o.stderr).to_string() }

#[track_caller]
fn done(o: &Output) {
    assert_eq!(o.status.code(), Some(0), "the run did not exit 0\nstdout: {}\nstderr: {}", out(o), err(o));
}

/// A refusal: exit 1, one line on stderr that starts with the game's name and says why, and nothing on stdout.
#[track_caller]
fn refused(o: &Output, why: &str) {
    let (e, so) = (err(o), out(o));
    assert_eq!(o.status.code(), Some(1), "expected a refusal (exit 1) about {why:?}\nstdout: {so}\nstderr: {e}");
    assert!(e.starts_with("ageforge: ") && e.contains(why), "the refusal does not say {why:?}: {e}");
    assert!(so.is_empty(), "a refused run printed to stdout: {so}");
}

fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes { h ^= *b as u64; h = h.wrapping_mul(0x100_0000_01b3); }
    h
}

fn texts(dir: &Path) -> Vec<(&'static str, Vec<u8>)> {
    TEXTS.iter().map(|&n| (n, fs::read(dir.join(n)).unwrap_or_else(|e| panic!("{n} was not written in {}: {e}", dir.display())))).collect()
}

fn meta(dir: &Path) -> serde_json::Value { serde_json::from_str(&fs::read_to_string(dir.join("meta.json")).unwrap()).unwrap() }

/// Everything in a folder, by name and content, so "nothing was changed" can be checked to the byte.
fn snapshot(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<(String, Vec<u8>)> = fs::read_dir(dir).unwrap().flatten()
        .map(|e| (e.file_name().to_string_lossy().to_string(), if e.path().is_file() { fs::read(e.path()).unwrap() } else { vec![] })).collect();
    v.sort();
    v
}

/// The books of seed 3 after 40 years at 120 x 68, under the rules whose version stands first: one hash a text.
///
/// The fingerprint in `core/tests/world.rs` pins how the world grows; this pins how it is told. A change to a book's
/// wording, order or arithmetic that was not meant shows here by the name of the book. When a book changes on
/// purpose, or the rules do, read the new text, then store the table this test prints when it fails.
const ON_RECORD: (i64, [(&str, u64); 19]) = (23, [("bestiary.md", 12897342618476376033), ("calibration.md", 11992779001180003823), ("chronicle.md", 146374440502622278), ("details.md", 18054248990196825901), ("dungeons.md", 15203762157420128109), ("dynasties.md", 12636468191174896079), ("legends.md", 13490938831900397284), ("magic.md", 6351794734121460789), ("minds.md", 6009606393578742551), ("myths.md", 7492859703686479119), ("pirates.md", 13967343643035677564), ("realms.md", 15414058814887350133), ("seas.md", 11236021363153353300), ("society.md", 10699987474095302221), ("summary.md", 14123110471169465061), ("tracked.md", 10628326208753783396), ("trade.md", 2755278932365822229), ("works.md", 2320645347713168948), ("world.md", 12307357086783412389)]);

#[test]
fn the_books_of_a_short_world_are_the_books_on_record() {
    let s = Scratch::new("books");
    let dir = s.world("a");
    done(&run(&dir, 3, 40, (120, 68), &[]));
    let rules = meta(&dir)["rules"].as_i64().unwrap();
    let got: Vec<(&str, u64)> = texts(&dir).iter().map(|(n, b)| (*n, fnv(b))).collect();
    let table = format!("({rules}, [{}])", got.iter().map(|(n, h)| format!("({n:?}, {h})")).collect::<Vec<_>>().join(", "));
    assert_eq!(rules, ON_RECORD.0, "the books on record are those of rules {}, and this build runs rules {rules}: read the new books, then store\n{table}", ON_RECORD.0);
    let changed: Vec<&str> = got.iter().zip(ON_RECORD.1.iter()).filter(|(g, r)| g != r).map(|(g, _)| g.0).collect();
    assert!(changed.is_empty(), "seed 3 is told differently in {changed:?} under the same rules. If that was meant, read them, then store\n{table}");
}

/// A world run for 15 years, closed, and run for 25 more by a second process tells the same 40 years as one run:
/// every book, the chronicle and the details, to the byte. The two processes share nothing but the folder, so this
/// also fails if anything in a book depends on the order a hash map happens to give within one process.
#[test]
fn a_resumed_run_writes_the_books_of_a_single_run() {
    let s = Scratch::new("resume");
    let (single, resumed) = (s.world("single"), s.world("resumed"));
    done(&run(&single, 3, 40, (120, 68), &[]));
    done(&run(&resumed, 3, 15, (120, 68), &[]));
    let second = run(&resumed, 3, 25, (120, 68), &[]);
    done(&second);
    assert!(out(&second).contains("resumed at year 15"), "the second run did not say it resumed: {}", out(&second));
    assert_eq!(meta(&resumed)["year"], 40);
    let differ: Vec<&str> = texts(&single).into_iter().zip(texts(&resumed)).filter(|(a, b)| a.1 != b.1).map(|(a, _)| a.0).collect();
    assert!(differ.is_empty(), "resumed at year 15 and run to 40, the world is told differently from a single run in {differ:?}");
    assert_eq!(fs::read(single.join("maps/latest.png")).unwrap(), fs::read(resumed.join("maps/latest.png")).unwrap(), "the map differs");
}

/// What a run will not do, it refuses with exit 1 and a reason, and it leaves the folder exactly as it found it.
#[test]
fn every_refusal_exits_1_says_why_and_changes_nothing() {
    let s = Scratch::new("refuse");
    // a world too small to be one, and a seed that leaves no land: refused before a folder is made
    let small = s.world("small");
    refused(&run(&small, 3, 1, (8, 8), &[]), "between 16 and 4096");
    assert!(!small.exists(), "a refused size left a folder behind");
    let barren = s.world("barren");
    refused(&run(&barren, 24, 1, (16, 16), &[]), "no land");
    assert!(!barren.exists(), "a world that could not be founded left a folder behind");
    // numbers that are not numbers, or below their floor, and a flag with nothing after it: refused, not guessed
    let numbers = s.world("numbers");
    let d = numbers.to_str().unwrap();
    refused(&ageforge(&["run", "--years", "abc", "--dir", d]), "--years abc: that is not a whole number");
    refused(&ageforge(&["run", "--years", "-5", "--dir", d]), "--years -5: it must be 0 or more");
    refused(&ageforge(&["run", "--seed", "x", "--dir", d]), "--seed x");
    refused(&ageforge(&["run", "--dir", d, "--years"]), "--years needs a number");
    assert!(!numbers.exists(), "a refused number left a folder behind");
    // a command there is no such thing as, and the game with no terminal to draw in
    refused(&ageforge(&["fly"]), "fly: there is no such command");
    refused(&ageforge(&[]), "needs a terminal");
    // a file where the folder should be
    let file = s.0.join("a-file");
    fs::write(&file, "mine").unwrap();
    refused(&run(&file, 3, 1, (64, 36), &[]), "is a file");
    assert_eq!(fs::read(&file).unwrap(), b"mine");
    // a folder with something in it that is not a world, with and without --fresh
    let notes = s.0.join("notes");
    fs::create_dir_all(&notes).unwrap();
    fs::write(notes.join("notes.md"), "mine").unwrap();
    let before = snapshot(&notes);
    refused(&run(&notes, 3, 1, (64, 36), &[]), "holds no world");
    refused(&run(&notes, 3, 1, (64, 36), &["--fresh"]), "holds no world");
    assert_eq!(snapshot(&notes), before, "a folder that holds no world was written to");
    // a meta.json that is not a world's
    let damaged = s.0.join("damaged");
    fs::create_dir_all(&damaged).unwrap();
    fs::write(damaged.join("meta.json"), "{not json").unwrap();
    let before = snapshot(&damaged);
    refused(&run(&damaged, 3, 1, (64, 36), &[]), "cannot read as a world");
    refused(&run(&damaged, 3, 1, (64, 36), &["--fresh"]), "cannot read as a world");
    assert_eq!(snapshot(&damaged), before, "a folder with a damaged meta.json was written to");
    // a world grown under other rules, or by the old engine, with no snapshot to open from: not replayed, and its
    // books stay as they were (with its snapshot, a world of older rules opens from it and grows on: session tests)
    for (key, value, why) in [("rules", serde_json::json!(0), "rules 0"), ("engine", serde_json::json!("python"), "old engine")] {
        let old = s.world(key);
        done(&run(&old, 3, 3, (64, 36), &[]));
        let _ = fs::remove_file(old.join("world.snap"));
        let mut m = meta(&old);
        m[key] = value;
        fs::write(old.join("meta.json"), serde_json::to_string_pretty(&m).unwrap()).unwrap();
        let before = snapshot(&old);
        refused(&run(&old, 3, 1, (64, 36), &[]), why);
        assert_eq!(snapshot(&old), before, "a world of another {key} was written to");
    }
}

/// What a run does, it does with exit 0: help, a new world, more years on it, and a fresh start that clears the
/// world's own files and nothing a player put beside them.
#[test]
fn a_run_that_is_done_exits_0() {
    let help = ageforge(&["--help"]);
    done(&help);
    assert!(out(&help).contains("ageforge run --years"), "the help does not show how to run: {}", out(&help));
    let s = Scratch::new("done");
    let dir = s.world("a");
    let first = run(&dir, 5, 3, (64, 36), &[]);
    done(&first);
    assert!(out(&first).contains("stopped at year 3"), "{}", out(&first));
    assert!(err(&first).is_empty(), "a good run wrote to stderr: {}", err(&first));
    let m = meta(&dir);
    assert_eq!((m["seed"].as_u64(), m["year"].as_i64(), m["width"].as_u64(), m["height"].as_u64()), (Some(5), Some(3), Some(64), Some(36)));
    assert_eq!(m["ops"], serde_json::json!([["step", 3]]), "the record is not three years in one step");
    // more years on the same world; the seed and size given this time are not the world's and are not taken
    let more = run(&dir, 9, 2, (96, 54), &[]);
    done(&more);
    assert!(out(&more).contains("resumed at year 3") && out(&more).contains("stopped at year 5"), "{}", out(&more));
    assert_eq!((meta(&dir)["seed"].as_u64(), meta(&dir)["width"].as_u64()), (Some(5), Some(64)), "a resumed world took a new seed or size");
    // a fresh start: the world begins again from the seed given, and the player's own file is still there
    fs::write(dir.join("notes.md"), "mine").unwrap();
    let fresh = run(&dir, 9, 2, (64, 36), &["--fresh"]);
    done(&fresh);
    assert!(!out(&fresh).contains("resumed") && out(&fresh).contains("stopped at year 2"), "{}", out(&fresh));
    assert_eq!((meta(&dir)["seed"].as_u64(), meta(&dir)["year"].as_i64()), (Some(9), Some(2)));
    assert_eq!(fs::read(dir.join("notes.md")).unwrap(), b"mine", "a fresh start removed a file the player put there");
}

/// A world founded under a nudge (`--nudge N`) keeps the nudge in its record and applies it again on every replay:
/// `ageforge verify` replays the record from the seed and must arrive at the very world the run grew and saved. The
/// nudge changed that world (it is not the plain one), a run resumed without `--nudge` keeps it, a world resumed in
/// two runs tells the same years as one run, and the snapshot is bound to the nudge its record names.
#[test]
fn a_nudged_world_is_kept_in_its_record_and_verifies() {
    let s = Scratch::new("nudge");
    let (plain, nudged, twice) = (s.world("plain"), s.world("nudged"), s.world("twice"));
    done(&run(&plain, 3, 30, (96, 54), &[]));
    done(&run(&nudged, 3, 30, (96, 54), &["--nudge", "1"]));
    assert_eq!(meta(&nudged)["nudge"], 1);
    assert!(meta(&plain).get("nudge").is_none(), "a plain world's record names a nudge");
    let metrics = |d: &Path| -> serde_json::Value { serde_json::from_str(&fs::read_to_string(d.join("metrics.json")).unwrap()).unwrap() };
    assert_eq!((metrics(&plain)["nudge"].as_u64(), metrics(&nudged)["nudge"].as_u64()), (Some(0), Some(1)));
    assert_ne!(fs::read(plain.join("world.snap")).unwrap(), fs::read(nudged.join("world.snap")).unwrap(), "nudge 1 left the world as it was");
    let v = ageforge(&["verify", "--dir", nudged.to_str().unwrap()]);
    done(&v);
    assert!(out(&v).contains("year 30: the snapshot and the record are the same world"), "{}", out(&v));
    // resumed: the second run names no nudge and keeps the world's own; the books are those of the single run
    done(&run(&twice, 3, 12, (96, 54), &["--nudge", "1"]));
    done(&run(&twice, 3, 18, (96, 54), &[]));
    assert_eq!(meta(&twice)["nudge"], 1);
    let differ: Vec<&str> = texts(&nudged).into_iter().zip(texts(&twice)).filter(|(a, b)| a.1 != b.1).map(|(a, _)| a.0).collect();
    assert!(differ.is_empty(), "a nudged world resumed at year 12 is told differently from a single run in {differ:?}");
    done(&ageforge(&["verify", "--dir", twice.to_str().unwrap()]));
    // nudge 2 is another world again
    let other = s.world("other");
    done(&run(&other, 3, 30, (96, 54), &["--nudge", "2"]));
    assert_ne!(fs::read(other.join("world.snap")).unwrap(), fs::read(nudged.join("world.snap")).unwrap(), "nudges 1 and 2 grew the same world");
    // a record stripped of its nudge no longer owns the snapshot: verify says so rather than passing
    let mut m = meta(&nudged);
    m.as_object_mut().unwrap().remove("nudge");
    fs::write(nudged.join("meta.json"), serde_json::to_string_pretty(&m).unwrap()).unwrap();
    let bad = ageforge(&["verify", "--dir", nudged.to_str().unwrap()]);
    assert_eq!(bad.status.code(), Some(1), "verify passed a snapshot whose record lost its nudge: {}", out(&bad));
    assert!(err(&bad).contains("it is of another world"), "{}", err(&bad));
}

/// A nudge is given when a world is founded and at no other time; one that names a town the world does not have is
/// refused before a folder is made.
#[test]
fn a_nudge_is_refused_where_it_cannot_apply() {
    let s = Scratch::new("nudge-refuse");
    let none = s.world("none");
    refused(&run(&none, 3, 1, (64, 36), &["--nudge", "100000"]), "nudge 100000 names town 99999");
    assert!(!none.exists(), "a refused nudge left a folder behind");
    refused(&run(&none, 3, 1, (64, 36), &["--nudge", "x"]), "--nudge x: that is not a whole number");
    let dir = s.world("a");
    done(&run(&dir, 3, 2, (64, 36), &[]));
    let before = snapshot(&dir);
    refused(&run(&dir, 3, 2, (64, 36), &["--nudge", "1"]), "founded under nudge 0");
    assert_eq!(snapshot(&dir), before, "a refused nudge changed the folder");
    // the same nudge as the world's own is no change, and --fresh starts it again under a new one
    done(&run(&dir, 3, 1, (64, 36), &["--nudge", "0"]));
    done(&run(&dir, 3, 2, (64, 36), &["--fresh", "--nudge", "2"]));
    assert_eq!((meta(&dir)["nudge"].as_u64(), meta(&dir)["year"].as_i64()), (Some(2), Some(2)));
    // --fresh founds the new world before it clears the old: one that cannot be founded leaves the old where it was
    let before = snapshot(&dir);
    refused(&run(&dir, 3, 2, (64, 36), &["--fresh", "--nudge", "100000"]), "left as it was");
    assert_eq!(snapshot(&dir), before, "--fresh with a nudge that cannot apply cleared the world");
}
