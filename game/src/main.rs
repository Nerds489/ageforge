//! Ageforge: the Realm of Ages, played in the terminal.
//!
//!     ageforge                                   the game
//!     ageforge run --years 1000 --seed 7 --dir D  run without the interface (resumes the world in D if there is one;
//!                                                --fresh starts it again, and only a folder holding a world is cleared;
//!                                                --nudge N founds it under a harmless nudge, kept in its record)
//!     ageforge stats A B                         compare two folders of worlds seed by seed, from their metrics.json
//!     ageforge stats --spread BASE CAND          judge a change against the spread of the baseline's nudged worlds
//!     ageforge verify --dir D                    check a world's snapshot against its record (replays the record)
//!     ageforge run ... --agents SEATS.json       seat agent programs before the years run (`agents`, tools/agents/)

mod agents;
mod books;
mod events;
mod kit;
mod god;
mod immersion;
mod map;
mod news;
mod pages;
mod session;
mod sheet;
mod stats;
mod ui;

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

fn arg(args: &[String], name: &str) -> Option<String> { args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned()) }

/// A number given on the command line: its default when the flag is absent, and a refusal, never a guess, when the
/// flag is there with no value, a value that is not a number, or one below `min`.
fn num<T: std::str::FromStr + PartialOrd + std::fmt::Display + Copy>(args: &[String], name: &str, default: T, min: T) -> std::io::Result<T> {
    let Some(i) = args.iter().position(|a| a == name) else { return Ok(default) };
    let Some(v) = args.get(i + 1) else { return Err(std::io::Error::other(format!("{name} needs a number after it"))) };
    match v.parse::<T>() {
        Ok(n) if n >= min => Ok(n),
        Ok(_) => Err(std::io::Error::other(format!("{name} {v}: it must be {min} or more"))),
        Err(_) => Err(std::io::Error::other(format!("{name} {v}: that is not a whole number"))),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let r = match args.get(1).map(|s| s.as_str()) {
        Some("run") => batch(&args),
        Some("stats") => stats(&args),
        Some("verify") => verify(&args),
        Some("--help") | Some("-h") => { println!("ageforge                  play\nageforge run --years N --seed S --dir D [--fresh] [--width W --height H] [--nudge N] [--agents SEATS.json]\nageforge stats A B        compare two folders of worlds, seed by seed (B over A)\nageforge stats --spread BASE CAND\n                          judge CAND against the spread of BASE's plain and nudged worlds\nageforge verify --dir D   check a world's snapshot against its record, by replaying the record"); Ok(()) }
        None => {
            use std::io::IsTerminal;
            if std::io::stdout().is_terminal() && std::io::stdin().is_terminal() { ui::run() } else {
                Err(std::io::Error::other("the game needs a terminal to draw in; without one, use `ageforge run` (see `ageforge --help`)"))
            }
        }
        Some(other) => Err(std::io::Error::other(format!("{other}: there is no such command (see `ageforge --help`)"))),
    };
    if let Err(e) = r {
        eprintln!("ageforge: {e}");
        std::process::exit(1);
    }
}

/// Print a progress line; a closed pipe (the output piped into `head`) is not a reason to stop the world.
macro_rules! say { ($($t:tt)*) => { let _ = writeln!(std::io::stdout(), $($t)*); } }

/// A world's snapshot checked against its record (`session::verify`).
fn verify(args: &[String]) -> std::io::Result<()> {
    let Some(dir) = arg(args, "--dir") else { return Err(std::io::Error::other("ageforge verify --dir D: the folder of a world")) };
    let text = session::verify(&PathBuf::from(dir)).map_err(std::io::Error::other)?;
    say!("{text}");
    Ok(())
}

/// Two sets of worlds compared seed by seed (`stats::compare`): A is the set before a change, B the set after. With
/// `--spread`, the candidate's medians against the spread of the baseline's plain and nudged worlds (`stats::spread`).
fn stats(args: &[String]) -> std::io::Result<()> {
    let spread = args.get(2).is_some_and(|a| a == "--spread");
    let at = if spread { 3 } else { 2 };
    let (Some(a), Some(b), None) = (args.get(at), args.get(at + 1), args.get(at + 2)) else {
        return Err(std::io::Error::other(if spread { "ageforge stats --spread BASE CAND: two folders of worlds, each holding its plain worlds and its nudged ones (ageforge run --nudge 1, --nudge 2)" }
                                          else { "ageforge stats A B: two folders of worlds, each world grown by `ageforge run`" }));
    };
    let (a, b) = (PathBuf::from(a), PathBuf::from(b));
    let text = if spread { stats::spread(&a, &b) } else { stats::compare(&a, &b) }.map_err(std::io::Error::other)?;
    say!("{}", text.trim_end());
    Ok(())
}

/// Seat the seats a file names (`agents::Spec`, with `character` saying who each plays), unless a seat of that name is
/// at the table already: running the same world again with the same file seats nobody twice. Random picks fall the
/// same way for the same world and file.
fn seat_from_file(s: &std::sync::Arc<session::Session>, file: &std::path::Path) -> std::io::Result<()> {
    let text = std::fs::read_to_string(file).map_err(|e| std::io::Error::other(format!("{}: {e}", file.display())))?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| std::io::Error::other(format!("{}: {e}", file.display())))?;
    let list = v.get("seats").and_then(|x| x.as_array()).or(v.as_array()).cloned()
        .ok_or_else(|| std::io::Error::other(format!("{}: a seat file is a list of seats, or an object with one under \"seats\"", file.display())))?;
    let mut dice = god::Dice::seeded(s.seed() ^ (s.year_now.load(Ordering::SeqCst) as u64).rotate_left(17));
    for (i, e) in list.iter().enumerate() {
        let spec = agents::Spec::from_json(e).map_err(|x| std::io::Error::other(format!("{} seat {}: {x}", file.display(), i + 1)))?;
        if session::lk(&s.table.seats).iter().any(|seat| seat.spec.name == spec.name) { say!("{} is seated already", spec.name); continue; }
        let pick = agents::Pick::from_json(e.get("character").unwrap_or(&serde_json::Value::Null)).map_err(|x| std::io::Error::other(format!("{} seat {}: {x}", file.display(), i + 1)))?;
        let name = spec.name.clone();
        let c = agents::seat(s, spec, pick, &mut dice).map_err(|x| std::io::Error::other(format!("{name}: {x}")))?;
        let who = { let st = session::lk(&s.world); sheet::full_name(&st, c) };
        say!("seated {name}: plays {who} (#{c})");
    }
    Ok(())
}

/// Years without the interface: the chronicle, the books, a map each century and a decade log.
fn batch(args: &[String]) -> std::io::Result<()> {
    let years: i64 = num(args, "--years", 1000, 0)?;
    let seed: u64 = num(args, "--seed", 1, 0)?;
    let width: usize = num(args, "--width", 480, 0)?;
    let height: usize = num(args, "--height", 270, 0)?;
    let dir = PathBuf::from(arg(args, "--dir").unwrap_or_else(|| "realm_run".into()));
    let fresh = args.iter().any(|a| a == "--fresh");
    let nudge: Option<u64> = if args.iter().any(|a| a == "--nudge") { Some(num(args, "--nudge", 0, 0)?) } else { None };
    if !(16..=4096).contains(&width) || !(16..=4096).contains(&height) {
        return Err(std::io::Error::other(format!("a world is between 16 and 4096 cells a side, not {width} x {height}")));
    }
    if dir.exists() && !dir.is_dir() {
        return Err(std::io::Error::other(format!("{} is a file, not a folder; choose a folder for the world", dir.display())));
    }
    let is_world = session::is_world_dir(&dir);
    if !is_world && dir.join("meta.json").exists() {
        return Err(std::io::Error::other(format!(
            "{} has a meta.json this game cannot read as a world (damaged, or another program's); nothing was changed. \
             Move it aside, or choose a new folder", dir.display())));
    }
    if is_world && !fresh {
        // the nudge is part of the world's founding: a world is not re-founded under another one by resuming it
        let had = std::fs::read_to_string(dir.join("meta.json")).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .map(|m| session::nudge_of(&m)).transpose().map_err(std::io::Error::other)?.unwrap_or(0);
        if let Some(n) = nudge.filter(|&n| n != had) {
            return Err(std::io::Error::other(format!(
                "{} holds a world founded under nudge {had}, and a nudge is given only when a world is founded: --nudge {n} with --fresh \
                 starts it again under that nudge; nothing was changed", dir.display())));
        }
    }
    let s = if is_world && !fresh {
        let s = session::Session::load(&dir).map_err(std::io::Error::other)?;
        say!("resumed at year {}: {}", s.year_now.load(Ordering::SeqCst), session::lk(&s.opened));
        s
    } else {
        // Only a folder that holds a world is ever cleared, and only when --fresh asks for it. Anything else that
        // is already there and not empty is left alone.
        if !is_world && std::fs::read_dir(&dir).map(|mut d| d.next().is_some()).unwrap_or(false) {
            return Err(std::io::Error::other(format!(
                "{} is not empty and holds no world (no meta.json); choose a new folder", dir.display())));
        }
        let name = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "world".into());
        // founded before the old world is cleared: a seed or a nudge that cannot be founded leaves it as it was
        let (meta, st) = session::Session::founding(&name, seed, width, height, nudge.unwrap_or(0))
            .map_err(|e| std::io::Error::other(if is_world { format!("{e}; the world in {} was left as it was", dir.display()) } else { e }))?;
        if is_world { session::clear_world_dir(&dir)?; }
        session::Session::create_from(&dir, meta, st)?
    };
    if let Some(file) = arg(args, "--agents") { seat_from_file(&s, &PathBuf::from(file))?; }
    let t0 = std::time::Instant::now();
    let target = s.year_now.load(Ordering::SeqCst).saturating_add(years);
    let mut last = -1;
    let mut waited_on = String::new();
    // The game stops a run when someone followed dies or takes a throne, so the player can look; here nobody is
    // looking, so the run goes on to the years asked for (a played person is always followed).
    let mut idle = 0;
    loop {
    let from = s.year_now.load(Ordering::SeqCst);
    if from >= target || s.ended() || s.broken.load(Ordering::SeqCst) || idle >= 2 { break; }
    s.advance(target - from, false);
    while s.running.load(Ordering::SeqCst) {
        std::thread::sleep(std::time::Duration::from_millis(200));
        // a turn the seats are thinking over is said once, when it has taken more than two seconds
        let waiting = session::lk(&s.table.waiting).as_ref().filter(|w| w.1.elapsed().as_secs() >= 2).map(|w| w.0.clone()).unwrap_or_default();
        if !waiting.is_empty() && waiting != waited_on { say!("year {:5}  waiting for {waiting}", s.year_now.load(Ordering::SeqCst)); }
        waited_on = waiting;
        let y = s.year_now.load(Ordering::SeqCst);
        if y / 100 != last / 100 && y % 100 < 5 && y != last {
            if let Ok(st) = s.world.try_lock() {
                let towns = st.towns.iter().filter(|t| t.alive).count();
                let pop: f64 = st.towns.iter().filter(|t| t.alive).map(|t| t.pop).sum();
                let realms = st.realms.iter().filter(|k| !k.extinct).count();
                say!("year {:5}  pop={pop:.0} in {towns} towns  realms={realms}  wars={}  ({:.0} yr/s)", st.year, st.wars.len(), st.year as f64 / t0.elapsed().as_secs_f64().max(1e-9));
                last = y;
            }
        }
    }
    if let Some(why) = session::lk(&s.desk).stopped_for.take() { say!("{why}"); }
    if s.year_now.load(Ordering::SeqCst) == from { idle += 1; } else { idle = 0; }
    }
    say!("stopped at year {}; outputs in {}", s.year_now.load(Ordering::SeqCst), dir.display());
    s.settle();
    // A world that broke mid-run is a failure, not a finished run: scripts and CI must see it.
    if s.broken.load(Ordering::SeqCst) {
        let why = s.message.lock().map(|m| m.clone()).unwrap_or(None).unwrap_or_else(|| "the world broke".into());
        return Err(std::io::Error::other(why));
    }
    Ok(())
}
