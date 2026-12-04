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
const ON_RECORD: (i64, [(&str, u64); 19]) = (15, [("bestiary.md", 13614414421877850534), ("calibration.md", 8704835979060759712), ("chronicle.md", 16690568029444848796), ("details.md", 11744346998577729611), ("dungeons.md", 3125673051715490764), ("dynasties.md", 8259273139966758922), ("legends.md", 15181991489720401573), ("magic.md", 7639662839726700759), ("minds.md", 12535935815581432165), ("myths.md", 12257520623492935289), ("pirates.md", 11248520514375269253), ("realms.md", 11846959332742934469), ("seas.md", 11664326995856344602), ("society.md", 18155353399181551532), ("summary.md", 3471055984661209280), ("tracked.md", 10628326208753783396), ("trade.md", 13227456499534977436), ("works.md", 15547169457756856810), ("world.md", 13895436832393949778)]);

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
