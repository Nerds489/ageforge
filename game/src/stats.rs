//! The paired harness: `metrics.json` beside a world's books, and `ageforge stats`, which compares sets of worlds.
//!
//! A rule change is judged by growing the same seeds before and after it and comparing each seed with itself. The
//! comparison is of ratios (after over before), and their mean is geometric, so a world that doubles and one that
//! halves cancel; where some world has none of a measure it is of one more than each, and where a measure can fall
//! below nought it is of the difference (`On`). Each mean carries a 95% interval, from a bootstrap that resamples seeds
//! (a seed's plain and nudged worlds together), and a count of the pairs in which the number went up. Counts of events
//! are also given as totals.
//!
//! A world drifts by chance alone: the same seed founded with one town a part in a billion larger (`ageforge run
//! --nudge 1`) grows into another world after a few decades. So a change has moved a measure only when it moves it by
//! more than that drift. `ageforge stats --spread BASE CAND` reads the drift off the baseline's plain and nudged
//! worlds (the median of each measure over the seeds every nudge of both sets holds, for each nudge: the spread is from
//! the lowest median to the highest) and flags each measure whose candidate medians all lie above it, or all below.
//!
//! Every report is a function of the folders alone: the same folders give the same bytes. The bootstrap draws from a
//! generator of its own, seeded from a constant and the measure's name, never from a world's.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};
use world::state::State;

/// Fewer pairs than this and the means are printed with a warning: three seeds a side say almost nothing.
pub const MIN_PAIRS: usize = 8;

/// How many times the bootstrap resamples the pairs.
pub const RESAMPLES: usize = 4000;

/// The sections of a `metrics.json` that hold measures, and what a table of each is headed.
const SECTIONS: [(&str, &str); 3] = [("numbers", "number"), ("bands", "calibration band"), ("events", "events told")];

/// The world's key numbers as JSON (`State::metrics`), its calibration bands (`books::calibration_bands` and
/// `world_bands`, by key; a band with no value yet is left out), and what identifies the world: the seed, the size,
/// the year and the nudge it was founded under.
pub fn metrics_json(st: &State, seed: u64, nudge: u64) -> Value {
    let m = st.metrics();
    let numbers: Map<String, Value> = m.numbers.iter().map(|&(k, v)| (k.to_string(), json!(v))).collect();
    let events: Map<String, Value> = m.events.iter().map(|&(k, v)| (k.to_string(), json!(v))).collect();
    let all: Vec<crate::books::Band> = crate::books::calibration_bands(st).into_iter().chain(crate::books::world_bands(st)).collect();
    let bands: Map<String, Value> = all.iter().filter(|b| b.value.is_finite()).map(|b| (b.key.to_string(), json!(b.value))).collect();
    let samples: Map<String, Value> = all.iter().map(|b| (b.key.to_string(), json!(b.sample))).collect();
    json!({"seed": seed, "width": st.map.w, "height": st.map.h, "rules": world::RULES_VERSION, "year": st.year, "nudge": nudge,
           "numbers": numbers, "bands": bands, "band_samples": samples, "events": events})
}

pub fn write_metrics(st: &State, dir: &Path, seed: u64, nudge: u64) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(&metrics_json(st, seed, nudge)).map_err(std::io::Error::other)?;
    fs::write(dir.join("metrics.json"), text + "\n")
}

/// What pairs two worlds: the same seed on the same map at the same year, under the same nudge.
type Key = (u64, u64, u64, i64, u64);

/// Every `metrics.json` in `root` itself, or one or two folders down (`SET/s3` or `SET/n1/s3`), by key. A file
/// written before there were nudges names none, and is read as a plain world.
fn read_set(root: &Path) -> Result<BTreeMap<Key, Value>, String> {
    let subdirs = |d: &Path| -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = fs::read_dir(d).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default();
        v.sort();
        v
    };
    fs::read_dir(root).map_err(|e| format!("{}: {e}", root.display()))?;
    let mut dirs = vec![root.to_path_buf()];
    for d in subdirs(root) {
        let below = subdirs(&d);
        dirs.push(d);
        dirs.extend(below);
    }
    let mut out = BTreeMap::new();
    for d in dirs {
        let Ok(text) = fs::read_to_string(d.join("metrics.json")) else { continue };
        let m: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", d.join("metrics.json").display()))?;
        let key = (m["seed"].as_u64(), m["width"].as_u64(), m["height"].as_u64(), m["year"].as_i64());
        let (Some(s), Some(w), Some(h), Some(y)) = key else { return Err(format!("{} names no seed, size and year", d.join("metrics.json").display())) };
        let n = match &m["nudge"] { Value::Null => 0, v => v.as_u64().ok_or_else(|| format!("{} has no readable nudge ({v})", d.join("metrics.json").display()))? };
        if out.insert((s, w, h, y, n), m).is_some() {
            return Err(format!("{} holds seed {s} at {w} x {h}, year {y}{}, twice", root.display(), if n > 0 { format!(", nudge {n}") } else { String::new() }));
        }
    }
    if out.is_empty() { return Err(format!("{} holds no world with a metrics.json", root.display())); }
    Ok(out)
}

/// A measure of a world: `None` when the world has no such measure (a band with no value yet, or a measure newer
/// than the rules that grew it).
fn value(m: &Value, section: &str, name: &str) -> Option<f64> { m[section][name].as_f64() }

/// A measure as the comparisons read it: a kind of event a world never told is nought of it; any other measure a
/// world lacks is `None`, and the world is left out of that measure rather than read as nought.
fn get(m: &Value, section: &str, name: &str) -> Option<f64> {
    value(m, section, name).or(if section == "events" && m[section].is_object() { Some(0.0) } else { None })
}

/// The measures of a section, in the order the first world gives them, then any only a later world has.
fn names_of<'a>(worlds: impl Iterator<Item = &'a Value>, section: &str) -> Vec<String> {
    let mut names: Vec<String> = vec![];
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for m in worlds {
        if let Some(o) = m[section].as_object() {
            for n in o.keys() { if seen.insert(n.clone()) { names.push(n.clone()); } }
        }
    }
    names
}

/// What a row compares. The ratio of after to before where every world has a number above nought; the ratio of one
/// more than each where some world has none (a count that fell to nought has fallen, and leaving the pair out would
/// hide it); and the difference where a measure can fall below nought (growth), so that a ratio says nothing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum On { Ratio, PlusOne, Difference }

impl On {
    /// How a table names it: `x`, `x+1` or `b-a`.
    pub fn label(self) -> &'static str { match self { On::Ratio => "x", On::PlusOne => "x+1", On::Difference => "b-a" } }
    /// What no change is: a ratio of 1, a difference of nought.
    pub fn none(self) -> f64 { if self == On::Difference { 0.0 } else { 1.0 } }
}

/// One line of the comparison: a metric over the paired worlds.
#[derive(Debug, PartialEq)]
pub struct Row {
    pub name: String,
    pub on: On,
    /// The pairs compared: all of them, since a nought or a number below it changes what is compared, not which.
    pub pairs: usize,
    /// The seeds those pairs are of (a seed at one size and year): the bootstrap resamples these.
    pub seeds: usize,
    /// The mean change (geometric for a ratio, plain for a difference), and the least and greatest change: no
    /// change, each, when there is no pair.
    pub mean: f64,
    pub low: f64,
    pub high: f64,
    /// The 95% interval of the mean (`bootstrap_seeds`): none with fewer than two seeds.
    pub ci: Option<(f64, f64)>,
    pub total_a: f64,
    pub total_b: f64,
    /// Pairs in which the number rose, fell and stayed: "higher in `up` of `up + down + same`".
    pub up: usize,
    pub down: usize,
    pub same: usize,
}

impl Row {
    /// "up" or "down" when the whole interval lies above or below no change; blank when it holds it, or there is none.
    pub fn flag(&self) -> &'static str {
        let none = self.on.none();
        match self.ci { Some((lo, _)) if lo > none => "up", Some((_, hi)) if hi < none => "down", _ => "" }
    }
}

/// A generator of the harness's own (SplitMix64): the bootstrap never touches a world's generators.
struct Mix(u64);
impl Mix {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    /// A whole number below `n`, without the bias of a remainder.
    fn below(&mut self, n: usize) -> usize { ((self.next() as u128 * n as u128) >> 64) as usize }
}

/// The bootstrap's seed for a measure: a constant and the measure's name (FNV-1a), so a measure's interval is the
/// same whatever other measures stand beside it.
fn seed_of(name: &str) -> u64 {
    name.bytes().fold(0xcbf2_9ce4_8422_2325u64 ^ 0x5eed_a6ef_0123_4567, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// The 95% interval of a mean, by a bootstrap that resamples seeds: a seed's changes (one for each of its worlds, plain
/// and nudged) are drawn together, `RESAMPLES` times, and the 2.5% and 97.5% points of the resampled means are taken.
/// A seed's nudged worlds are not more seeds: a nudge that has not parted is the same world again, and counting it as
/// another would narrow the interval. With one world to a seed this is the plain paired bootstrap. `None` with fewer
/// than two seeds; below `MIN_PAIRS` seeds the interval is too narrow, as every bootstrap's is on few cases.
pub fn bootstrap_seeds(name: &str, seeds: &[Vec<f64>]) -> Option<(f64, f64)> {
    let n = seeds.len();
    if n < 2 { return None; }
    let mut rng = Mix(seed_of(name));
    let mut means: Vec<f64> = (0..RESAMPLES).map(|_| {
        let (mut sum, mut count) = (0.0f64, 0usize);
        for _ in 0..n {
            let s = &seeds[rng.below(n)];
            for &x in s { sum += x; }
            count += s.len();
        }
        sum / count.max(1) as f64
    }).collect();
    means.sort_by(f64::total_cmp);
    // the 101st smallest of 4,000 and the 101st largest: 2.5% of the resamples lie beyond each
    let tail = RESAMPLES / 40;
    Some((means[tail], means[RESAMPLES - 1 - tail]))
}

/// The interval of a geometric mean from the log ratios of pairs that are each a seed of their own.
#[cfg(test)]
pub fn bootstrap(name: &str, logs: &[f64]) -> Option<(f64, f64)> {
    let seeds: Vec<Vec<f64>> = logs.iter().map(|&x| vec![x]).collect();
    bootstrap_seeds(name, &seeds).map(|(lo, hi)| (lo.exp(), hi.exp()))
}

/// Compare `name` across the pairs, each pair (before, after) a seed of its own.
#[cfg(test)]
pub fn row(name: &str, pairs: &[(f64, f64)]) -> Row {
    let seeds: Vec<usize> = (0..pairs.len()).collect();
    row_of(name, pairs, &seeds)
}

/// Compare `name` across the pairs, `seed[i]` naming the seed pair `i` is of: a seed's worlds are resampled together.
pub fn row_of(name: &str, pairs: &[(f64, f64)], seed: &[usize]) -> Row {
    let on = if pairs.iter().any(|p| p.0 < 0.0 || p.1 < 0.0) { On::Difference }
             else if pairs.iter().any(|p| p.0 == 0.0 || p.1 == 0.0) { On::PlusOne } else { On::Ratio };
    // each pair's change as it is shown, and as the mean is taken (a log of a ratio, or the difference itself)
    let shown = |p: &(f64, f64)| match on { On::Ratio => p.1 / p.0, On::PlusOne => (p.1 + 1.0) / (p.0 + 1.0), On::Difference => p.1 - p.0 };
    let meant = |x: f64| if on == On::Difference { x } else { x.ln() };
    let back = |x: f64| if on == On::Difference { x } else { x.exp() };
    let mut by_seed: BTreeMap<usize, Vec<f64>> = BTreeMap::new();
    for (p, &s) in pairs.iter().zip(seed) { by_seed.entry(s).or_default().push(meant(shown(p))); }
    let all: Vec<f64> = by_seed.values().flatten().copied().collect();
    let (mean, low, high) = if pairs.is_empty() { (on.none(), on.none(), on.none()) } else {
        (back(all.iter().sum::<f64>() / all.len() as f64),
         pairs.iter().map(shown).fold(f64::INFINITY, f64::min), pairs.iter().map(shown).fold(f64::NEG_INFINITY, f64::max))
    };
    let groups: Vec<Vec<f64>> = by_seed.into_values().collect();
    Row { name: name.to_string(), on, pairs: pairs.len(), seeds: groups.len(), mean, low, high,
          ci: bootstrap_seeds(name, &groups).map(|(lo, hi)| (back(lo), back(hi))),
          total_a: pairs.iter().map(|p| p.0).sum(), total_b: pairs.iter().map(|p| p.1).sum(),
          up: pairs.iter().filter(|p| p.1 > p.0).count(), down: pairs.iter().filter(|p| p.1 < p.0).count(),
          same: pairs.iter().filter(|p| p.1 == p.0).count() }
}

/// An interval as two columns: dashes when there is none.
fn ci_cols(r: &Row) -> (String, String) {
    match r.ci { Some((lo, hi)) => (format!("{lo:.4}"), format!("{hi:.4}")), None => ("-".into(), "-".into()) }
}

/// What a bootstrap interval and the counts of seeds mean, said once above the tables.
fn legend(of: &str) -> String {
    format!("on x: mean is B over A, geometric; on x+1: the same of one more than each, where some world has none; on b-a: the mean of B less A, \
             where a measure can fall below nought. 95%: a bootstrap of the mean that resamples seeds, a seed's plain and nudged worlds together \
             ({RESAMPLES} resamples, a fixed seed of its own); flag: up or down when the whole interval lies above or below no change; higher, \
             lower, same: in how many of the {of} B's number is above, below or equal to A's\n")
}

/// The comparison of two sets, as text: one table for the numbers, one for the calibration bands and one for the
/// counts of events. Worlds are paired by seed, size, year and nudge.
pub fn compare(a: &Path, b: &Path) -> Result<String, String> {
    let (sa, sb) = (read_set(a)?, read_set(b)?);
    let keys: Vec<Key> = sa.keys().filter(|k| sb.contains_key(k)).copied().collect();
    if keys.is_empty() { return Err(format!("{} and {} share no world (same seed, size, year and nudge)", a.display(), b.display())); }
    // a seed is a seed at one size and year: its plain and nudged worlds are resampled together
    let seed_ids: BTreeMap<(u64, u64, u64, i64), usize> = keys.iter().map(|k| (k.0, k.1, k.2, k.3)).collect::<BTreeSet<_>>()
        .into_iter().enumerate().map(|(i, s)| (s, i)).collect();
    let mut out = format!("A = {} ({} worlds), B = {} ({} worlds), {} paired by seed, size, year and nudge\n", a.display(), sa.len(), b.display(), sb.len(), keys.len());
    let seeds: Vec<String> = keys.iter().map(|k| if k.4 > 0 { format!("{}/n{}", k.0, k.4) } else { k.0.to_string() }).collect();
    out += &format!("seeds: {}\n", seeds.join(" "));
    let rules = |s: &BTreeMap<Key, Value>| { let mut r: Vec<i64> = keys.iter().filter_map(|k| s[k]["rules"].as_i64()).collect(); r.sort(); r.dedup(); r };
    out += &format!("rules: A {:?}, B {:?}\n", rules(&sa), rules(&sb));
    if seed_ids.len() < MIN_PAIRS {
        out += &format!("only {} pairs from {} seeds: below {MIN_PAIRS} seeds, read the ranges and the counts of seeds, not the means or their intervals\n", keys.len(), seed_ids.len());
    }
    let identical = keys.iter().all(|k| SECTIONS.iter().all(|(sec, _)| sa[k][sec] == sb[k][sec]));
    if identical { out += "every paired world has the same numbers in A and in B\n"; }
    out += &legend(&format!("{} paired worlds", keys.len()));
    for (section, title) in SECTIONS {
        let names = names_of(keys.iter().flat_map(|k| [&sa[k], &sb[k]]), section);
        if names.is_empty() { continue; }
        out += &format!("\n{:<24} {:>4} {:>5} {:>5} {:>9} {:>9} {:>9} {:>4} {:>9} {:>9} {:>14} {:>14} {:>6} {:>5} {:>4}\n", title, "on", "pairs", "seeds", "mean", "95% from", "95% to", "flag", "low", "high", "total A", "total B", "higher", "lower", "same");
        for name in names {
            // a kind of event a world never told is none of it; any other measure a world lacks leaves the pair out
            let (pairs, of): (Vec<(f64, f64)>, Vec<usize>) = keys.iter()
                .filter_map(|k| Some(((get(&sa[k], section, &name)?, get(&sb[k], section, &name)?), seed_ids[&(k.0, k.1, k.2, k.3)]))).unzip();
            let r = row_of(&format!("{section}/{name}"), &pairs, &of);
            let (lo, hi) = ci_cols(&r);
            out += &format!("{:<24} {:>4} {:>5} {:>5} {:>9.4} {:>9} {:>9} {:>4} {:>9.4} {:>9.4} {:>14.1} {:>14.1} {:>6} {:>5} {:>4}\n", name, r.on.label(), r.pairs, r.seeds, r.mean, lo, hi, r.flag(), r.low, r.high, r.total_a, r.total_b, r.up, r.down, r.same);
        }
    }
    Ok(out)
}

/// The median of some numbers: `None` for none.
fn median(v: &mut [f64]) -> Option<f64> {
    if v.is_empty() { return None; }
    v.sort_by(f64::total_cmp);
    let n = v.len();
    Some(if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 })
}

/// A number to four significant figures, the same way every time.
fn sig(x: f64) -> String {
    if !x.is_finite() { return "-".into(); }
    if x == 0.0 { return "0".into(); }
    let places = (3 - x.abs().log10().floor() as i32).clamp(0, 8) as usize;
    let s = format!("{x:.places$}");
    if s.starts_with('-') && s[1..].bytes().all(|b| b == b'0' || b == b'.') { s[1..].to_string() } else { s }
}

/// Where a candidate's medians stand against the baseline's spread: "above" when every one lies above its highest
/// median, "below" when every one lies below its lowest, blank otherwise (or when a median is missing).
pub fn verdict(base: &[Option<f64>], cand: &[Option<f64>]) -> &'static str {
    let (Some(b), Some(c)) = (base.iter().copied().collect::<Option<Vec<f64>>>(), cand.iter().copied().collect::<Option<Vec<f64>>>()) else { return "" };
    if b.is_empty() || c.is_empty() { return ""; }
    let (lo, hi) = (b.iter().copied().fold(f64::INFINITY, f64::min), b.iter().copied().fold(f64::NEG_INFINITY, f64::max));
    if c.iter().all(|&x| x > hi) { "above" } else if c.iter().all(|&x| x < lo) { "below" } else { "" }
}

/// How rarely chance alone flags a measure: with `b` baseline medians and `c` candidate medians of the same rules
/// (other nudges), each order of the `b + c` is as likely as any other, and the candidate's all lie above the
/// baseline's in `b! c! / (b + c)!` of them, all below in as many. The answer is N in "1 in N": half the number of ways
/// to choose `b` of `b + c`. Three and three give 1 in 10; four and four, 1 in 35; five and five, 1 in 126.
pub fn chance(b: usize, c: usize) -> f64 {
    (1..=c).fold(1.0, |ways, i| ways * (b + i) as f64 / i as f64) / 2.0
}

/// How many of a set's nudged worlds have parted from their plain twin (same seed, size and year, nudge 0): told a
/// different count of some kind of event. A nudge acts on a continuous number, and a world whose difference has not
/// yet reached a draw is the plain world again, to the event; it adds nothing to the spread. By nudge: (parted, of).
fn parted(s: &BTreeMap<Key, Value>, groups: &BTreeMap<u64, Vec<Key>>) -> Vec<(u64, usize, usize)> {
    groups.iter().filter(|(&n, _)| n > 0).map(|(&n, keys)| {
        let twins: Vec<(&Value, &Value)> = keys.iter().filter_map(|k| s.get(&(k.0, k.1, k.2, k.3, 0)).map(|p| (&s[k], p))).collect();
        (n, twins.iter().filter(|(m, p)| m["events"] != p["events"]).count(), twins.len())
    }).collect()
}

/// A change judged against chance: the candidate's medians against the spread of the baseline's plain and nudged
/// worlds, size by size and year by year, then each candidate world against its baseline twin (same seed, size, year
/// and nudge). A measure "moved" when every candidate median lies outside the baseline's spread on the same side.
pub fn spread(base: &Path, cand: &Path) -> Result<String, String> {
    let (sa, sb) = (read_set(base)?, read_set(cand)?);
    // a cohort: the worlds of one size at one year
    type Cohort = (u64, u64, i64);
    let cohorts: BTreeSet<Cohort> = sa.keys().map(|k| (k.1, k.2, k.3)).filter(|c| sb.keys().any(|k| (k.1, k.2, k.3) == *c)).collect();
    if cohorts.is_empty() { return Err(format!("{} and {} hold no worlds of the same size at the same year", base.display(), cand.display())); }
    let mut out = format!("BASE = {} ({} worlds), CAND = {} ({} worlds)\n", base.display(), sa.len(), cand.display(), sb.len());
    let rules = |s: &BTreeMap<Key, Value>| { let mut r: Vec<i64> = s.values().filter_map(|m| m["rules"].as_i64()).collect(); r.sort(); r.dedup(); r };
    out += &format!("rules: BASE {:?}, CAND {:?}\n", rules(&sa), rules(&sb));
    out += "n0 is the plain world and n1, n2 ... the nudged ones (ageforge run --nudge N); each column is the median over the seeds \
            every column has the measure for (seeds: how many). The spread is from the lowest baseline median to the highest. moved: above \
            or below when every candidate median lies above or below the spread. Then each candidate world against its baseline twin \
            (same seed, size, year and nudge).\n";
    out += &legend("pairs");
    let mut moved: Vec<String> = vec![];
    let mut judged = 0;
    for (w, h, year) in cohorts {
        let in_cohort = |s: &BTreeMap<Key, Value>| -> BTreeMap<u64, Vec<Key>> {
            let mut g: BTreeMap<u64, Vec<Key>> = BTreeMap::new();
            for k in s.keys().filter(|k| (k.1, k.2, k.3) == (w, h, year)) { g.entry(k.4).or_default().push(*k); }
            g
        };
        let (ga, gb) = (in_cohort(&sa), in_cohort(&sb));
        let counts = |g: &BTreeMap<u64, Vec<Key>>| g.iter().map(|(n, v)| format!("n{n} {}", v.len())).collect::<Vec<_>>().join(", ");
        let twins: Vec<Key> = gb.values().flatten().filter(|k| sa.contains_key(k)).copied().collect();
        out += &format!("\n== {w} x {h}, year {year}: baseline {}; candidate {}; {} paired\n", counts(&ga), counts(&gb), twins.len());
        if ga.len() < 2 {
            out += &format!("the baseline holds only nudge {} here: no spread to read. Grow it under --nudge 1 and --nudge 2 as well\n", ga.keys().next().copied().unwrap_or(0));
            continue;
        }
        judged += 1;
        // the seeds every nudge of both sets holds here, and the medians are taken over these alone: seeds differ far
        // more than nudges do, so a median over a seed one column lacks is a median of other worlds, and reads as a move
        let seeds_of = |g: &Vec<Key>| g.iter().map(|k| k.0).collect::<BTreeSet<u64>>();
        let every: BTreeSet<u64> = ga.values().chain(gb.values()).map(seeds_of).reduce(|a, b| &a & &b).unwrap_or_default();
        let left: BTreeSet<u64> = ga.values().chain(gb.values()).flatten().map(|k| k.0).filter(|s| !every.contains(s)).collect();
        if !left.is_empty() {
            let list = left.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(", ");
            out += &if left.len() == 1 { format!("seed {list} is not under every nudge of both sets here, and is left out of the medians\n") }
                    else { format!("seeds {list} are not under every nudge of both sets here, and are left out of the medians\n") };
        }
        out += &format!("by chance alone, with {} baseline and {} candidate medians, a measure is flagged moved 1 time in {}: read a flag with its paired interval, \
                         or grow more nudges a side\n", ga.len(), gb.len(), chance(ga.len(), gb.len()));
        if every.len() < MIN_PAIRS { out += &format!("as few as {} seeds to a median: below {MIN_PAIRS}, a spread this wide or narrow says little\n", every.len()); }
        let mut still = false;
        for (who, set, groups) in [("baseline", &sa, &ga), ("candidate", &sb, &gb)] {
            let p = parted(set, groups);
            if p.iter().all(|x| x.2 == 0) { continue; }
            still |= p.iter().any(|x| x.1 < x.2);
            out += &format!("parted from the plain world (told other events), {who}: {}\n", p.iter().filter(|x| x.2 > 0).map(|x| format!("n{} in {} of {}", x.0, x.1, x.2)).collect::<Vec<_>>().join(", "));
        }
        if still { out += "a nudged world that has not parted is its plain world again, so the spread is narrower than chance: grow the worlds longer or larger, or use more nudges\n"; }
        let twin_seeds = twins.iter().map(|k| k.0).collect::<BTreeSet<u64>>().len();
        if twin_seeds < MIN_PAIRS && !twins.is_empty() { out += &format!("only {} pairs from {twin_seeds} seeds: below {MIN_PAIRS} seeds, read the counts, not the means or their intervals\n", twins.len()); }
        let base_cols: Vec<String> = ga.keys().map(|n| format!("base n{n}")).collect();
        let cand_cols: Vec<String> = gb.keys().map(|n| format!("cand n{n}")).collect();
        for (section, title) in SECTIONS {
            let names = names_of(ga.values().flatten().map(|k| &sa[k]).chain(gb.values().flatten().map(|k| &sb[k])), section);
            if names.is_empty() { continue; }
            out += &format!("\n{title:<24}");
            for c in base_cols.iter().chain(["from".to_string(), "to".to_string()].iter()).chain(cand_cols.iter()) { out += &format!(" {c:>11}"); }
            out += &format!(" {:>5} {:>5} {:>4} {:>9} {:>9} {:>9} {:>4} {:>10}\n", "seeds", "moved", "on", "mean", "95% from", "95% to", "flag", "higher");
            for name in &names {
                // the seeds with this measure under every nudge of both sets (a band some world has no value for yet
                // leaves its seed out of this measure's medians alone)
                let has = |s: &BTreeMap<Key, Value>, seed: u64, n: u64| s.get(&(seed, w, h, year, n)).and_then(|m| get(m, section, name)).is_some();
                let common: Vec<u64> = every.iter().copied().filter(|&sd| ga.keys().all(|&n| has(&sa, sd, n)) && gb.keys().all(|&n| has(&sb, sd, n))).collect();
                let med = |s: &BTreeMap<Key, Value>, n: u64| median(&mut common.iter().filter_map(|&sd| get(&s[&(sd, w, h, year, n)], section, name)).collect::<Vec<f64>>());
                let bm: Vec<Option<f64>> = ga.keys().map(|&n| med(&sa, n)).collect();
                let cm: Vec<Option<f64>> = gb.keys().map(|&n| med(&sb, n)).collect();
                let known: Vec<f64> = bm.iter().flatten().copied().collect();
                let (lo, hi) = if known.is_empty() { (f64::NAN, f64::NAN) } else { (known.iter().copied().fold(f64::INFINITY, f64::min), known.iter().copied().fold(f64::NEG_INFINITY, f64::max)) };
                let v = verdict(&bm, &cm);
                if !v.is_empty() { moved.push(format!("{name} ({v}, {w} x {h} year {year})")); }
                out += &format!("{name:<24}");
                for x in bm.iter().map(|m| m.unwrap_or(f64::NAN)).chain([lo, hi]).chain(cm.iter().map(|m| m.unwrap_or(f64::NAN))) { out += &format!(" {:>11}", sig(x)); }
                let (pairs, of): (Vec<(f64, f64)>, Vec<usize>) = twins.iter()
                    .filter_map(|k| Some(((get(&sa[k], section, name)?, get(&sb[k], section, name)?), k.0 as usize))).unzip();
                let r = row_of(&format!("{section}/{name}"), &pairs, &of);
                let (clo, chi) = ci_cols(&r);
                let higher = format!("{} of {}", r.up, r.up + r.down + r.same);
                out += &format!(" {:>5} {v:>5} {:>4} {:>9.4} {clo:>9} {chi:>9} {:>4} {higher:>10}\n", common.len(), r.on.label(), r.mean, r.flag());
            }
        }
    }
    if judged == 0 { return Err(format!("{out}\nno size and year has a baseline under two nudges or more: nothing to judge")); }
    out += &if moved.is_empty() { "\nno measure moved\n".to_string() } else { format!("\n{} measure{} moved: {}\n", moved.len(), if moved.len() == 1 { "" } else { "s" }, moved.join(", ")) };
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An empty place for one test's folders, removed when the test is done with it.
    struct Scratch(PathBuf);
    impl Scratch {
        fn new(tag: &str) -> Scratch {
            let dir = std::env::temp_dir().join(format!("ageforge-stats-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Scratch(dir)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }

    /// A made-up world's metrics.json: a seed, a nudge and some numbers, at 96 x 54 in year 100.
    fn fake(dir: &Path, seed: u64, nudge: Option<u64>, numbers: &[(&str, f64)]) {
        let numbers: Map<String, Value> = numbers.iter().map(|&(k, v)| (k.to_string(), json!(v))).collect();
        let mut m = json!({"seed": seed, "width": 96, "height": 54, "rules": 17, "year": 100, "numbers": numbers, "events": {"war": seed}});
        if let Some(n) = nudge { m["nudge"] = json!(n); }
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join("metrics.json"), serde_json::to_string_pretty(&m).unwrap()).unwrap();
    }

    #[test]
    fn a_doubling_and_a_halving_cancel() {
        let r = row("x", &[(10.0, 20.0), (10.0, 5.0), (4.0, 4.0)]);
        assert_eq!((r.on, r.pairs, r.seeds, r.up, r.down, r.same), (On::Ratio, 3, 3, 1, 1, 1));
        assert!((r.mean - 1.0).abs() < 1e-12 && r.low == 0.5 && r.high == 2.0, "{r:?}");
        assert_eq!((r.total_a, r.total_b), (24.0, 29.0));
        let (lo, hi) = r.ci.expect("three ratios have an interval");
        assert!((0.5..1.0).contains(&lo) && hi > 1.0 && hi <= 2.0 && r.flag().is_empty(), "{r:?}");
        // a pair with a nought is compared, not left out: the row is then of one more than each
        let r = row("x", &[(10.0, 20.0), (10.0, 5.0), (4.0, 4.0), (0.0, 3.0)]);
        assert_eq!((r.on, r.pairs, r.up, r.down, r.same), (On::PlusOne, 4, 2, 1, 1));
        assert_eq!(row("none", &[(0.0, 0.0)]), Row { name: "none".into(), on: On::PlusOne, pairs: 1, seeds: 1, mean: 1.0, low: 1.0, high: 1.0, ci: None, total_a: 0.0, total_b: 0.0, up: 0, down: 0, same: 1 });
        assert_eq!(row("empty", &[]), Row { name: "empty".into(), on: On::Ratio, pairs: 0, seeds: 0, mean: 1.0, low: 1.0, high: 1.0, ci: None, total_a: 0.0, total_b: 0.0, up: 0, down: 0, same: 0 });
    }

    /// A count that fell to nought in half the seeds has fallen: compared as one more than each, and flagged. Left
    /// out, as the pairs with a nought once were, the six that held would read as no change at all. A measure that can
    /// fall below nought (growth) is compared by its difference.
    #[test]
    fn noughts_and_numbers_below_nought_are_compared_not_dropped() {
        let famines: Vec<(f64, f64)> = [(5.0, 0.0); 6].into_iter().chain([(5.0, 5.0); 6]).collect();
        let r = row("events/famine", &famines);
        assert_eq!((r.on, r.pairs, r.flag()), (On::PlusOne, 12, "down"), "{r:?}");
        let growth: Vec<(f64, f64)> = [-0.10, 0.20, 0.05, -0.02, 0.15, 0.30, -0.05, 0.10].iter().enumerate().map(|(i, &a)| (a, a + 0.05 + 0.001 * i as f64)).collect();
        let r = row("bands/growth_pct", &growth);
        assert_eq!((r.on, r.flag()), (On::Difference, "up"), "{r:?}");
        assert!((r.mean - 0.0535).abs() < 1e-12 && (r.low - 0.05).abs() < 1e-12 && (r.high - 0.057).abs() < 1e-12, "{r:?}");
        let flat: Vec<(f64, f64)> = growth.iter().map(|&(a, _)| (a, a)).collect();
        assert_eq!(row("bands/growth_pct", &flat).flag(), "");
    }

    /// Four seeds grown three times each (plain and two nudges that never parted) are four seeds, not twelve: the
    /// interval resamples seeds, so a change four seeds do not show is not flagged because each was grown thrice. And
    /// the warning counts seeds.
    #[test]
    fn a_seeds_nudged_worlds_are_resampled_together() {
        let sc = Scratch::new("cluster");
        let (a, b) = (sc.0.join("a"), sc.0.join("b"));
        let moves = [(1u64, 1.10), (2, 0.93), (3, 1.06), (4, 1.12)];
        for (seed, q) in moves {
            for n in 0..3u64 {
                fake(&a.join(format!("n{n}")).join(format!("s{seed}")), seed, (n > 0).then_some(n), &[("x", 100.0)]);
                fake(&b.join(format!("n{n}")).join(format!("s{seed}")), seed, (n > 0).then_some(n), &[("x", 100.0 * q)]);
            }
        }
        let text = compare(&a, &b).unwrap();
        assert!(text.contains("only 12 pairs from 4 seeds"), "{text}");
        let line = text.lines().find(|l| l.starts_with("x ")).unwrap_or_else(|| panic!("no line for x in\n{text}"));
        assert!(!line.contains(" up ") && line.contains(" 12     4 "), "{line}");
        // the same twelve pairs, each its own seed, would read the interval three times too narrow
        let pairs: Vec<(f64, f64)> = moves.iter().flat_map(|&(_, q)| [(100.0, 100.0 * q); 3]).collect();
        let (seeds, worlds) = (row_of("numbers/x", &pairs, &[0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3]), row("numbers/x", &pairs));
        let width = |r: &Row| { let (lo, hi) = r.ci.unwrap(); hi - lo };
        assert!(seeds.mean == worlds.mean && width(&seeds) > 1.5 * width(&worlds), "{seeds:?} {worlds:?}");
    }

    /// A seed one candidate column lacks is left out of every median, and said to be: seeds differ far more than
    /// nudges do, so the same worlds less seed 12 would otherwise read as a fall in every measure that grows with the
    /// seed. A band one world has no value for leaves that seed out of that band's medians alone.
    #[test]
    fn a_seed_missing_from_one_set_is_left_out_of_the_medians() {
        let sc = Scratch::new("missing");
        let (base, cand) = (sc.0.join("base"), sc.0.join("cand"));
        let x = |seed: u64, n: u64| 100.0 + 10.0 * seed as f64 + ((seed * 7 + n * 5) % 11) as f64 / 10.0 - 0.5;
        for n in 0..3u64 {
            for seed in 1..=12u64 {
                fake(&base.join(format!("n{n}")).join(format!("s{seed}")), seed, (n > 0).then_some(n), &[("size", x(seed, n))]);
                if seed < 12 { fake(&cand.join(format!("n{n}")).join(format!("s{seed}")), seed, (n > 0).then_some(n), &[("size", x(seed, n))]); }
            }
        }
        let text = spread(&base, &cand).unwrap();
        assert!(text.contains("seed 12 is not under every nudge of both sets here, and is left out of the medians"), "{text}");
        assert!(text.trim_end().ends_with("no measure moved"), "{text}");
        let line = text.lines().find(|l| l.starts_with("size ")).unwrap();
        assert!(line.contains("    11 "), "{line}");
    }

    /// The interval: a ratio the same in every pair has no width; one ratio has none at all; a ratio above 1 in
    /// every pair is flagged up and one below it down; the interval lies inside the range of the ratios and holds the
    /// geometric mean; and it is the same every time, whatever else was measured first.
    #[test]
    fn the_bootstrap_interval_is_fixed_bounded_and_flags_a_clear_move() {
        let doubled: Vec<(f64, f64)> = (1..=12).map(|i| (i as f64, 2.0 * i as f64)).collect();
        let r = row("doubled", &doubled);
        let (lo, hi) = r.ci.unwrap();
        assert!((lo - 2.0).abs() < 1e-12 && (hi - 2.0).abs() < 1e-12 && r.flag() == "up", "{r:?}");
        assert_eq!(row("one", &[(1.0, 3.0)]).ci, None);
        // twelve seeds that moved by 0.8 to 1.25 at random about 1: no flag
        let noisy: Vec<(f64, f64)> = [0.8, 1.25, 0.9, 1.1, 1.0, 0.95, 1.05, 1.2, 0.85, 1.15, 0.97, 1.03].iter().enumerate().map(|(i, &q)| (10.0 + i as f64, (10.0 + i as f64) * q)).collect();
        let r = row("noisy", &noisy);
        let (lo, hi) = r.ci.unwrap();
        assert!(lo >= r.low && hi <= r.high && lo <= r.mean && r.mean <= hi && r.flag().is_empty(), "{r:?}");
        let halved: Vec<(f64, f64)> = noisy.iter().map(|&(a, b)| (a, b * 0.5)).collect();
        assert_eq!(row("halved", &halved).flag(), "down");
        // fixed: the same pairs give the same interval, before and after another measure is resampled
        let again = row("noisy", &noisy).ci;
        let _ = row("something else", &doubled);
        assert_eq!(row("noisy", &noisy).ci, again);
        // a known answer, so a change to the resampling shows (resamples, generator, seed or the points taken)
        let logs: Vec<f64> = noisy.iter().map(|p| (p.1 / p.0).ln()).collect();
        let (lo, hi) = bootstrap("numbers/known", &logs).unwrap();
        assert_eq!((format!("{lo:.6}"), format!("{hi:.6}")), bootstrap_known(), "the bootstrap's answer changed");
    }

    /// Checked against a separate implementation of the same resampling (SplitMix64, the same seed, 4,000 draws).
    fn bootstrap_known() -> (String, String) { ("0.940051".into(), "1.087676".into()) }

    #[test]
    fn a_median_and_four_figures() {
        assert_eq!(median(&mut [3.0, 1.0, 2.0]), Some(2.0));
        assert_eq!(median(&mut [4.0, 1.0, 3.0, 2.0]), Some(2.5));
        assert_eq!(median(&mut []), None);
        let shown: Vec<String> = [0.0, 0.4567891, 1.0, 12.345, 1234567.8, -0.00001, f64::NAN].iter().map(|&x| sig(x)).collect();
        assert_eq!(shown, ["0", "0.4568", "1.000", "12.35", "1234568", "-0.00001000", "-"]);
    }

    /// The rate at which chance alone flags a measure, against a count of every order of six (or eight) medians.
    #[test]
    fn chance_flags_a_measure_one_time_in_ten_with_three_nudges_a_side() {
        assert_eq!((chance(3, 3), chance(4, 4), chance(5, 5), chance(3, 1), chance(2, 2)), (10.0, 35.0, 126.0, 2.0, 3.0));
        // by brute force: every way to deal 3 + 3 distinct ranks, counted where one side holds all the top (or bottom) 3
        let mut flagged = 0;
        let mut all = 0;
        for mask in 0u32..64 {
            if mask.count_ones() != 3 { continue; }
            all += 1;
            if mask == 0b111000 || mask == 0b000111 { flagged += 1; }
        }
        assert_eq!(all as f64 / flagged as f64, chance(3, 3));
    }

    #[test]
    fn a_candidate_moved_only_when_every_median_leaves_the_spread() {
        let s = |v: &[f64]| v.iter().map(|&x| Some(x)).collect::<Vec<_>>();
        let base = s(&[10.0, 11.0, 12.0]);
        assert_eq!(verdict(&base, &s(&[12.5, 13.0, 14.0])), "above");
        assert_eq!(verdict(&base, &s(&[9.0, 9.5, 8.0])), "below");
        assert_eq!(verdict(&base, &s(&[12.5, 11.5, 14.0])), "", "one candidate median inside the spread");
        assert_eq!(verdict(&base, &s(&[12.0, 13.0, 14.0])), "", "on the edge is inside");
        assert_eq!(verdict(&base, &s(&[9.0, 13.0, 14.0])), "", "on both sides is not a move");
        assert_eq!(verdict(&base, &[Some(13.0), None]), "", "a missing median judges nothing");
    }

    /// Synthetic folders laid out as a builder would: BASE/n0/s1 ... BASE/n2/s12, and a candidate in which one
    /// measure rose, one fell and one only drifted (each candidate set holds what another baseline nudge grew, so its
    /// medians are the baseline's own). The report flags the first two and not the third, reads the paired view the
    /// same way, is the same bytes twice, and says "no measure moved" for the baseline against itself.
    #[test]
    fn the_spread_report_flags_what_moved_and_nothing_else() {
        let sc = Scratch::new("spread");
        let (base, cand) = (sc.0.join("base"), sc.0.join("cand"));
        // the drift of a nudge: each seed's numbers shift a little, differently under each nudge
        let x = |seed: u64, n: u64| 100.0 + 10.0 * seed as f64 + ((seed * 7 + n * 5) % 11) as f64 / 10.0 - 0.5;
        for n in 0..3u64 {
            for seed in 1..=12u64 {
                let v = x(seed, n);
                fake(&base.join(format!("n{n}")).join(format!("s{seed}")), seed, (n > 0).then_some(n), &[("rose", v), ("fell", v), ("still", v)]);
                fake(&cand.join(format!("n{n}")).join(format!("s{seed}")), seed, (n > 0).then_some(n), &[("rose", v * 1.2), ("fell", v * 0.8), ("still", x(seed, (n + 1) % 3))]);
            }
        }
        let text = spread(&base, &cand).unwrap();
        assert_eq!(spread(&base, &cand).unwrap(), text, "the same folders gave two reports");
        let line = |name: &str| text.lines().find(|l| l.starts_with(&format!("{name} "))).unwrap_or_else(|| panic!("no line for {name} in\n{text}")).to_string();
        assert!(text.contains("baseline n0 12, n1 12, n2 12; candidate n0 12, n1 12, n2 12; 36 paired"), "{text}");
        assert!(text.contains("with 3 baseline and 3 candidate medians, a measure is flagged moved 1 time in 10"), "{text}");
        // the made-up worlds tell the same events under every nudge: none of them has parted from its plain twin
        assert!(text.contains("parted from the plain world (told other events), baseline: n1 in 0 of 12, n2 in 0 of 12") && text.contains("narrower than chance"), "{text}");
        assert!(line("rose").contains("above") && line("rose").contains(" up ") && line("rose").contains("36 of 36"), "{}", line("rose"));
        assert!(line("fell").contains("below") && line("fell").contains("down") && line("fell").contains("0 of 36"), "{}", line("fell"));
        assert!(!line("still").contains("above") && !line("still").contains("below"), "{}", line("still"));
        assert!(text.trim_end().ends_with("2 measures moved: fell (below, 96 x 54 year 100), rose (above, 96 x 54 year 100)"), "{text}");
        let same = spread(&base, &base).unwrap();
        assert!(same.trim_end().ends_with("no measure moved"), "{same}");
        // one nudged world that told another war has parted; the count says so
        let f = base.join("n1/s1/metrics.json");
        let mut m: Value = serde_json::from_str(&fs::read_to_string(&f).unwrap()).unwrap();
        m["events"]["war"] = json!(99);
        fs::write(&f, m.to_string()).unwrap();
        assert!(spread(&base, &cand).unwrap().contains("baseline: n1 in 1 of 12, n2 in 0 of 12"));
        // the paired form reads the same folders, nudges and all, and pairs every world with its twin
        let paired = compare(&base, &cand).unwrap();
        assert!(paired.contains("36 paired") && paired.contains("seeds: 1 1/n1 1/n2 2"), "{paired}");
        assert_eq!(compare(&base, &cand).unwrap(), paired);
    }

    /// A baseline with no nudged worlds has no spread to read; a world written before there were nudges is plain.
    #[test]
    fn a_baseline_without_nudges_is_refused_and_old_files_read_as_plain() {
        let sc = Scratch::new("plain");
        for seed in 1..=3u64 {
            fake(&sc.0.join("old").join(format!("s{seed}")), seed, None, &[("x", 1.0)]);
            fake(&sc.0.join("new").join(format!("s{seed}")), seed, Some(0), &[("x", 2.0)]);
        }
        let err = spread(&sc.0.join("old"), &sc.0.join("new")).unwrap_err();
        assert!(err.contains("holds only nudge 0") && err.contains("nothing to judge"), "{err}");
        let paired = compare(&sc.0.join("old"), &sc.0.join("new")).unwrap();
        assert!(paired.contains("3 paired") && paired.contains("only 3 pairs"), "{paired}");
        // two worlds of one seed and nudge in a set is a mistake, said as one
        fake(&sc.0.join("old").join("again"), 2, Some(0), &[("x", 1.0)]);
        assert!(read_set(&sc.0.join("old")).unwrap_err().contains("seed 2 at 96 x 54, year 100, twice"));
    }

    /// Two sets of the same three small worlds compare as identical; a set with one world changed does not. The
    /// calibration bands are written by key, beside their samples, and every key is a different one.
    #[test]
    fn sets_are_paired_by_seed() {
        let sc = Scratch::new("paired");
        let root = &sc.0;
        for set in ["a", "b"] {
            for seed in [3u64, 5, 8] {
                let (s, i) = world::engine::seed_state(seed);
                let mut st = State::new_world(96, 54, s, i);
                st.run_years(if set == "b" && seed == 8 { 12 } else { 10 });
                let dir = root.join(set).join(format!("s{seed}"));
                fs::create_dir_all(&dir).unwrap();
                let mut m = metrics_json(&st, seed, 0);
                if set == "b" && seed == 8 { m["year"] = json!(10); }
                fs::write(dir.join("metrics.json"), serde_json::to_string(&m).unwrap()).unwrap();
            }
        }
        let m: Value = serde_json::from_str(&fs::read_to_string(root.join("a/s3/metrics.json")).unwrap()).unwrap();
        assert_eq!(m["nudge"], 0);
        assert!(m["bands"]["food_per_head"].as_f64().is_some() && m["band_samples"]["growth_pct"].as_u64().is_some(), "{}", m["bands"]);
        let (s, i) = world::engine::seed_state(3);
        let st = State::new_world(96, 54, s, i);
        let keys: BTreeSet<&str> = crate::books::calibration_bands(&st).iter().chain(crate::books::world_bands(&st).iter()).map(|b| b.key).collect();
        assert_eq!(keys.len(), crate::books::calibration_bands(&st).len() + crate::books::world_bands(&st).len(), "two bands share a key");
        let same = compare(&root.join("a"), &root.join("a")).unwrap();
        assert!(same.contains("3 paired") && same.contains("every paired world has the same numbers"), "{same}");
        let moved = compare(&root.join("a"), &root.join("b")).unwrap();
        assert!(moved.contains("3 paired") && !moved.contains("every paired world has the same numbers"), "{moved}");
        assert!(moved.contains("only 3 pairs"), "{moved}");
        assert!(moved.contains("calibration band"), "{moved}");
        assert!(compare(&root.join("a"), &root.join("nowhere")).is_err());
    }
}
