//! No book of a grown world styles a ruler by a title their realm does not carry (rules 22). Until rules 22 the
//! title came from the ruler's people alone, and four worlds of 300 years printed 4,541 mismatched pairings, from
//! "King of the Duchy of Halhaven" and "Warchief of the Duchy of Halwick" to "Warchief ... the Chiefdom of Ogggrub".
//!
//! Four worlds of 300 years at 120 x 68, each a separate `ageforge run`: about a second each in release.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use regex::Regex;

const BIN: &str = env!("CARGO_BIN_EXE_ageforge");

/// Every ruler's title, longest first so "Elf-Emperor" is not read as "Elf-".
const TITLES: [&str; 31] = ["Dark Lord", "Dark Lady", "Elf-Emperor", "Elf-Empress", "Under-Emperor", "Under-Empress", "Elf-King", "Elf-Queen",
    "Under-King", "Under-Queen", "Clan-Father", "Clan-Mother", "Chieftainess", "Chieftain", "Marchlord", "Marchlady", "Warchief", "Warlord",
    "Overlord", "Emperor", "Empress", "Hegemon", "Consul", "Pontiff", "Duchess", "Duke", "Queen", "King", "Elder", "Thane", "Chief"];

/// The styles that open a realm's name, and the titles each allows; the order matters ("the Great Horde of" before
/// "the Horde of").
const BEFORE: [(&str, &[&str]); 20] = [
    ("the Dominion of ", &["Dark Lord", "Dark Lady"]),
    ("the Great Empire of ", &["Emperor", "Empress", "Elf-Emperor", "Elf-Empress", "Under-Emperor", "Under-Empress", "Overlord"]),
    ("the Hegemony of ", &["Hegemon"]),
    ("the Republic of ", &["Consul"]),
    ("the Free Commune of ", &["Consul"]),
    ("the Holy See of ", &["Pontiff"]),
    ("the Chiefdom of ", &["Chief"]),
    ("the Kin of ", &["Elder"]),
    ("the Warband of ", &["Warlord"]),
    ("the Duchy of ", &["Duke", "Duchess"]),
    ("the Elven March of ", &["Marchlord", "Marchlady"]),
    ("the Hold of ", &["Thane"]),
    ("the Kingdom of ", &["King", "Queen"]),
    ("the Sylvan Court of ", &["Elf-King", "Elf-Queen"]),
    ("the Under-Throne of ", &["Under-King", "Under-Queen"]),
    ("the Great Horde of ", &["Overlord"]),
    ("the Horde of ", &["Warchief"]),
    ("the Empire of ", &["Emperor", "Empress"]),
    ("the High Court of ", &["Elf-Emperor", "Elf-Empress"]),
    ("the Deep Empire of ", &["Under-Emperor", "Under-Empress"]),
];
const AFTER: [(&str, &[&str]); 3] = [(" Tribe", &["Chieftain", "Chieftainess"]), (" Clans", &["Clan-Father", "Clan-Mother"]), (" Warband", &["Chieftain"])];

fn allowed(realm: &str) -> Option<&'static [&'static str]> {
    let n = realm.trim().strip_prefix("The ").map(|r| format!("the {r}")).unwrap_or_else(|| realm.trim().to_string());
    BEFORE.iter().find(|(p, _)| n.starts_with(p)).or_else(|| AFTER.iter().find(|(s, _)| n.ends_with(s))).map(|x| x.1)
}

fn lead_title(s: &str) -> Option<&'static str> { TITLES.iter().find(|t| s.trim().starts_with(&format!("{t} "))).copied() }

/// Every title and realm a book ties together: (book, title, realm).
fn pairings(dir: &std::path::Path) -> Vec<(String, String, String)> {
    let t = TITLES.join("|");
    let lines = [
        (Regex::new(&format!(r"is crowned ({t}) of ((?:the|The) [^,(]+?)(?:,| \()")).unwrap(), 1, 2),
        (Regex::new(&format!(r"takes the crown of ((?:the|The) [^,(]+?) as ({t}) \(legitimacy")).unwrap(), 2, 1),
        (Regex::new(&format!(r"((?:the|The) [A-Z][^.:;*\n]*?) ha(?:s|ve) a new ({t}): ")).unwrap(), 2, 1),
        (Regex::new(&format!(r"({t}) [A-Z][^:\n]*? (?:unites the clans|takes the title|raises the realm|is crowned and anointed|proclaims an empire)[^:\n]*: ((?:the|The) .+?) becomes? ")).unwrap(), 1, 2),
        (Regex::new(&format!(r"Two crowns, one head\.\*\* ({t}) [^,]+, already ruling (the [^,]+?), comes")).unwrap(), 1, 2),
    ];
    let mut out = vec![];
    for book in ["chronicle.md", "details.md", "summary.md", "dynasties.md", "realms.md", "legends.md", "tracked.md"] {
        let Ok(text) = fs::read_to_string(dir.join(book)) else { continue };
        for (rx, gt, gr) in &lines {
            for m in rx.captures_iter(&text) { out.push((book.to_string(), m[*gt].to_string(), m[*gr].to_string())); }
        }
        let mut heading = None;
        for line in text.lines() {
            if let Some(h) = line.strip_prefix("## ") { heading = Some(h.trim_end_matches(" (no more)").to_string()); continue; }
            let c: Vec<&str> = line.split('|').map(str::trim).collect();
            // the summary's realms table: | People | Realm | Ruler | ...
            if book == "summary.md" && c.len() > 4 && c[2].to_lowercase().starts_with("the ") {
                if let Some(t) = lead_title(c[3]) { out.push((book.into(), t.into(), c[2].into())); }
            }
            // a dynasty's reigns, under its realm's heading: | # | Ruler | ...
            if book == "dynasties.md" && c.len() > 3 && c[1].parse::<u32>().is_ok() {
                if let (Some(h), Some(t)) = (&heading, lead_title(c[2])) { out.push((book.into(), t.into(), h.clone())); }
            }
        }
    }
    out
}

#[test]
fn no_book_styles_a_ruler_by_a_rank_their_realm_does_not_hold() {
    let root = std::env::temp_dir().join(format!("ageforge-titles-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let mut seen = 0;
    let mut wrong: Vec<String> = vec![];
    for seed in 1..=4u64 {
        let dir: PathBuf = root.join(format!("s{seed}")).join("world");
        let o = Command::new(BIN).args(["run", "--years", "300", "--seed", &seed.to_string(), "--width", "120", "--height", "68", "--dir", dir.to_str().unwrap()])
            .stdin(Stdio::null()).output().expect("the game could not be started");
        assert_eq!(o.status.code(), Some(0), "seed {seed} did not run: {}", String::from_utf8_lossy(&o.stderr));
        for (book, t, realm) in pairings(&dir) {
            seen += 1;
            match allowed(&realm) {
                Some(ok) if ok.contains(&t.as_str()) => {}
                _ => wrong.push(format!("seed {seed}, {book}: {t} ... {realm}")),
            }
        }
        // and the plain pairs, wherever they stand: no "King of the Duchy of", no "Warchief of the Chiefdom of"
        for book in fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "md")) {
            let text = fs::read_to_string(&book).unwrap();
            for (style, ok) in BEFORE {
                for t in TITLES.iter().filter(|t| !ok.contains(t)) {
                    let pair = format!("{t} of {style}");
                    // a whole title only: "Elf-King of the Sylvan Court" holds "King of the Sylvan Court"
                    let whole = text.match_indices(&pair).any(|(i, _)| !text[..i].ends_with(|c: char| c == '-' || c.is_alphabetic()));
                    if whole { wrong.push(format!("seed {seed}, {}: \"{pair}\"", book.display())); }
                }
            }
        }
    }
    let _ = fs::remove_dir_all(&root);
    assert!(seen > 500, "only {seen} pairings of a title and a realm were found: the scan has lost its lines");
    assert!(wrong.is_empty(), "{} of {seen} pairings disagree, first: {:?}", wrong.len(), &wrong[..wrong.len().min(12)]);
}
