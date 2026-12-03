//! The paired harness: `metrics.json` beside a world's books, and `ageforge stats A B`, which compares two sets of
//! worlds seed by seed.
//!
//! A rule change is judged by growing the same seeds before and after it and comparing each seed with itself. The
//! comparison is of ratios (after over before), and their mean is geometric, so a world that doubles and one that
//! halves cancel. Counts of events are also given as totals, because a ratio means little where a seed has none.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde_json::{json, Map, Value};
use world::state::State;

/// Fewer pairs than this and the means are printed with a warning: three seeds a side say almost nothing.
pub const MIN_PAIRS: usize = 8;

/// The world's key numbers as JSON (`State::metrics`), with what identifies the world.
pub fn metrics_json(st: &State, seed: u64) -> Value {
    let m = st.metrics();
    let numbers: Map<String, Value> = m.numbers.iter().map(|&(k, v)| (k.to_string(), json!(v))).collect();
    let events: Map<String, Value> = m.events.iter().map(|&(k, v)| (k.to_string(), json!(v))).collect();
    json!({"seed": seed, "width": st.map.w, "height": st.map.h, "rules": world::RULES_VERSION, "year": st.year,
           "numbers": numbers, "events": events})
}

pub fn write_metrics(st: &State, dir: &Path, seed: u64) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(&metrics_json(st, seed)).map_err(std::io::Error::other)?;
    fs::write(dir.join("metrics.json"), text + "\n")
}

/// What pairs two worlds: the same seed on the same map at the same year.
type Key = (u64, u64, u64, i64);

/// Every `metrics.json` in `root` itself or one folder down, by key.
fn read_set(root: &Path) -> Result<BTreeMap<Key, Value>, String> {
    let mut out = BTreeMap::new();
    let mut dirs = vec![root.to_path_buf()];
    let rd = fs::read_dir(root).map_err(|e| format!("{}: {e}", root.display()))?;
    dirs.extend(rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()));
    dirs.sort();
    for d in dirs {
        let Ok(text) = fs::read_to_string(d.join("metrics.json")) else { continue };
        let m: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", d.join("metrics.json").display()))?;
        let key = (m["seed"].as_u64(), m["width"].as_u64(), m["height"].as_u64(), m["year"].as_i64());
        let (Some(s), Some(w), Some(h), Some(y)) = key else { return Err(format!("{} names no seed, size and year", d.join("metrics.json").display())) };
        if out.insert((s, w, h, y), m).is_some() { return Err(format!("{} holds seed {s} at {w} x {h}, year {y}, twice", root.display())); }
    }
    if out.is_empty() { return Err(format!("{} holds no world with a metrics.json", root.display())); }
    Ok(out)
}

/// One line of the comparison: a metric over the paired worlds.
#[derive(Debug, PartialEq)]
pub struct Row {
    pub name: String,
    /// Pairs in which both worlds have a number above zero: the ratios are taken over these.
    pub pairs: usize,
    /// The geometric mean of after over before, and the smallest and largest ratio (1.0 each when there is no pair).
    pub mean: f64,
    pub low: f64,
    pub high: f64,
    pub total_a: f64,
    pub total_b: f64,
    /// Seeds in which the number rose, fell and stayed.
    pub up: usize,
    pub down: usize,
    pub same: usize,
}

/// Compare `name` across the pairs: each pair is (before, after).
pub fn row(name: &str, pairs: &[(f64, f64)]) -> Row {
    let ratios: Vec<f64> = pairs.iter().filter(|p| p.0 > 0.0 && p.1 > 0.0).map(|p| p.1 / p.0).collect();
    let mean = if ratios.is_empty() { 1.0 } else { (ratios.iter().map(|r| r.ln()).sum::<f64>() / ratios.len() as f64).exp() };
    Row { name: name.to_string(), pairs: ratios.len(), mean,
          low: ratios.iter().copied().fold(f64::INFINITY, f64::min).min(if ratios.is_empty() { 1.0 } else { f64::INFINITY }),
          high: ratios.iter().copied().fold(0.0, f64::max).max(if ratios.is_empty() { 1.0 } else { 0.0 }),
          total_a: pairs.iter().map(|p| p.0).sum(), total_b: pairs.iter().map(|p| p.1).sum(),
          up: pairs.iter().filter(|p| p.1 > p.0).count(), down: pairs.iter().filter(|p| p.1 < p.0).count(),
          same: pairs.iter().filter(|p| p.1 == p.0).count() }
}

/// The comparison of two sets, as text: one table for the numbers and one for the counts of events.
pub fn compare(a: &Path, b: &Path) -> Result<String, String> {
    let (sa, sb) = (read_set(a)?, read_set(b)?);
    let keys: Vec<Key> = sa.keys().filter(|k| sb.contains_key(k)).copied().collect();
    if keys.is_empty() { return Err(format!("{} and {} share no world (same seed, size and year)", a.display(), b.display())); }
    let mut out = format!("A = {} ({} worlds), B = {} ({} worlds), {} paired by seed, size and year\n", a.display(), sa.len(), b.display(), sb.len(), keys.len());
    let seeds: Vec<String> = keys.iter().map(|k| k.0.to_string()).collect();
    out += &format!("seeds: {}\n", seeds.join(" "));
    let rules = |s: &BTreeMap<Key, Value>| { let mut r: Vec<i64> = keys.iter().filter_map(|k| s[k]["rules"].as_i64()).collect(); r.sort(); r.dedup(); r };
    out += &format!("rules: A {:?}, B {:?}\n", rules(&sa), rules(&sb));
    if keys.len() < MIN_PAIRS {
        out += &format!("only {} pairs: below {MIN_PAIRS}, read the ranges and the counts of seeds, not the means\n", keys.len());
    }
    let identical = keys.iter().all(|k| sa[k]["numbers"] == sb[k]["numbers"] && sa[k]["events"] == sb[k]["events"]);
    if identical { out += "every paired world has the same numbers in A and in B\n"; }
    for (section, title) in [("numbers", "number"), ("events", "events told")] {
        // the names in the order the first world gives them, then any only a later world has
        let mut names: Vec<String> = vec![];
        for k in &keys { for s in [&sa, &sb] { if let Some(m) = s[k][section].as_object() { for n in m.keys() { if !names.contains(n) { names.push(n.clone()); } } } } }
        out += &format!("\n{:<20} {:>5} {:>9} {:>9} {:>9} {:>14} {:>14} {:>4} {:>4} {:>4}\n", title, "pairs", "geo mean", "low", "high", "total A", "total B", "up", "down", "same");
        for name in names {
            let pairs: Vec<(f64, f64)> = keys.iter().map(|k| (sa[k][section][&name].as_f64().unwrap_or(0.0), sb[k][section][&name].as_f64().unwrap_or(0.0))).collect();
            let r = row(&name, &pairs);
            out += &format!("{:<20} {:>5} {:>9.4} {:>9.4} {:>9.4} {:>14.1} {:>14.1} {:>4} {:>4} {:>4}\n", r.name, r.pairs, r.mean, r.low, r.high, r.total_a, r.total_b, r.up, r.down, r.same);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_doubling_and_a_halving_cancel() {
        let r = row("x", &[(10.0, 20.0), (10.0, 5.0), (4.0, 4.0), (0.0, 3.0)]);
        assert_eq!((r.pairs, r.up, r.down, r.same), (3, 2, 1, 1));
        assert!((r.mean - 1.0).abs() < 1e-12 && r.low == 0.5 && r.high == 2.0, "{r:?}");
        assert_eq!((r.total_a, r.total_b), (24.0, 32.0));
        assert_eq!(row("none", &[(0.0, 0.0)]), Row { name: "none".into(), pairs: 0, mean: 1.0, low: 1.0, high: 1.0, total_a: 0.0, total_b: 0.0, up: 0, down: 0, same: 1 });
    }

    /// Two sets of the same three small worlds compare as identical; a set with one world changed does not.
    #[test]
    fn sets_are_paired_by_seed() {
        let root = std::env::temp_dir().join(format!("ageforge-stats-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for set in ["a", "b"] {
            for seed in [3u64, 5, 8] {
                let (s, i) = world::engine::seed_state(seed);
                let mut st = State::new_world(96, 54, s, i);
                st.run_years(if set == "b" && seed == 8 { 12 } else { 10 });
                let dir = root.join(set).join(format!("s{seed}"));
                fs::create_dir_all(&dir).unwrap();
                let mut m = metrics_json(&st, seed);
                if set == "b" && seed == 8 { m["year"] = json!(10); }
                fs::write(dir.join("metrics.json"), serde_json::to_string(&m).unwrap()).unwrap();
            }
        }
        let same = compare(&root.join("a"), &root.join("a")).unwrap();
        assert!(same.contains("3 paired") && same.contains("every paired world has the same numbers"), "{same}");
        let moved = compare(&root.join("a"), &root.join("b")).unwrap();
        assert!(moved.contains("3 paired") && !moved.contains("every paired world has the same numbers"), "{moved}");
        assert!(moved.contains("only 3 pairs"), "{moved}");
        assert!(compare(&root.join("a"), &root.join("nowhere")).is_err());
        let _ = fs::remove_dir_all(&root);
    }
}
