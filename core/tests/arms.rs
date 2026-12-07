//! Plain Iron needs iron (rules 25). A realm's smiths forge Iron, as they forge Steel, only from iron held on its land or
//! supplied at its seat (`Realm::has_resource`); a realm with neither forges Bronze, the floor of `MATERIALS`, which
//! needs nothing. A realm that gains a supply forges Iron again, and one cut off from its sellers falls back to Bronze,
//! its arms wearing down by the smoothing they always had. Its smiths send to its seat for the iron they need.

use _core::crafts::{material_needs, IRON_NEEDS};
use _core::engine::seed_state;
use _core::goods::IRON;
use _core::state::State;
use _core::tables::MATERIALS;
use _core::trade::IRON_A_PIECE;
use serde_json::{json, Value};

const W: usize = 120;
const H: usize = 68;

fn world(seed: u64, years: i64) -> State {
    let (s, i) = seed_state(seed);
    let mut st = State::new_world(W, H, s, i);
    st.run_years(years);
    st
}

fn act(st: &mut State, name: &str, a: Value) -> Result<String, String> { st.god_act(name, a.as_object().unwrap()) }

/// The realms that stand and hold a town.
fn standing(st: &State) -> Vec<usize> { (0..st.realms.len()).filter(|&k| !st.realms[k].extinct && !st.alive_towns_of(k).is_empty()).collect() }

fn metals(st: &State, k: usize) -> Vec<&'static str> { st.realms[k].made.iter().map(|&m| MATERIALS[m].0).collect() }

/// Every metal above Bronze needs a material held or supplied, and Bronze needs none.
#[test]
fn every_metal_but_bronze_needs_a_material() {
    assert_eq!(MATERIALS[0].0, "Bronze");
    assert_eq!(material_needs(0), None, "Bronze needs something");
    assert_eq!((MATERIALS[IRON_NEEDS.0].0, IRON_NEEDS.1), ("Iron", "iron"));
    for (i, m) in MATERIALS.iter().enumerate().skip(1) { assert!(material_needs(i).is_some(), "{} needs nothing", m.0); }
    assert_eq!((material_needs(1), material_needs(2)), (Some("iron"), Some("iron")));
}

/// In every year of real worlds, a realm with no iron on its land and none supplied at its seat forges only Bronze, and
/// realms with iron do forge Iron and better. Both are looked for, so the test cannot pass on a world of no smiths.
#[test]
fn a_realm_with_no_iron_forges_only_bronze() {
    let (mut without, mut with) = (0, 0);
    for seed in 1..=3 {
        let mut st = world(seed, 0);
        for _ in 0..150 {
            st.run_years(1);
            // the supply and the deposits the smiths read: `realm_resources` alone writes them, at the year's start
            for k in standing(&st) {
                let r = &st.realms[k];
                if r.made.is_empty() { continue; }
                if r.has_resource("iron") {
                    if r.made.iter().any(|&m| m >= 1) { with += 1; }
                    continue;
                }
                assert!(r.made.iter().all(|&m| m == 0), "seed {seed} year {}: {} has no iron, yet its smiths forged {:?}", st.year, r.name, metals(&st, k));
                without += 1;
            }
        }
    }
    assert!(without > 0, "no realm without iron forged anything: the test proved nothing");
    assert!(with > 0, "no realm with iron forged Iron: the test proved nothing");
}

/// The seat of a realm wants a load of iron for each piece its smiths forged last year, on top of its people's want.
/// A realm without iron whose seat the gods fill with iron is supplied with it from the next year, and its smiths
/// forge Iron again.
#[test]
fn a_realm_that_gains_iron_forges_iron() {
    let mut found = None;
    'search: for seed in 1..=6u64 {
        let st = world(seed, 100);
        for k in standing(&st) {
            let r = &st.realms[k];
            let smiths = st.living.iter().filter(|&&c| st.chars[c].alive && st.chars[c].realm == k && st.chars[c].profession == Some("smith")).count();
            // a realm whose smiths forged last year, all in Bronze for want of iron, at peace (a war doubles the want)
            if r.has_resource("iron") || r.made.is_empty() || smiths == 0 || st.war[k].iter().any(|&w| w) { continue; }
            found = Some((st, k, seed));
            break 'search;
        }
    }
    let (mut st, k, seed) = found.expect("no realm without iron forged anything in six worlds");
    assert!(st.realms[k].made.iter().all(|&m| m == 0), "seed {seed}: {} had no iron and forged {:?}", st.realms[k].name, metals(&st, k));
    // the smiths' want is at the seat: the gods' gift is several years of it, so the seat holds a year in store
    let seat = st.capital_of(k);
    let pieces = st.realms[k].made.len() as f64;
    let want = st.towns[seat].pop / 1000.0 * 4.0 * 1.5 + IRON_A_PIECE * pieces;
    act(&mut st, "glut", json!({"town": seat, "good": "iron", "loads": (20.0 * want).ceil()})).unwrap();
    // the year the markets see it, then the year the realm is supplied with it
    st.run_years(1);
    let supplied = st.realm_trade(k).map_or(0, |r| r.supplied);
    assert!(supplied & (1 << IRON) != 0, "seed {seed}: {}'s seat holds the gods' iron and is not supplied with it", st.realms[k].name);
    let mut iron = 0;
    for _ in 0..5 {
        st.run_years(1);
        if st.realms[k].extinct || st.capital_of(k) != seat { break; }
        assert!(st.realms[k].has_resource("iron"), "seed {seed} year {}: {} holds the gods' iron at its seat and has none", st.year, st.realms[k].name);
        iron += st.realms[k].made.iter().filter(|&&m| m >= 1).count();
        if iron > 0 { break; }
    }
    assert!(iron > 0, "seed {seed}: {} was supplied with iron and its smiths never forged Iron: {:?}", st.realms[k].name, metals(&st, k));
}

/// A realm supplied with iron and holding none of its own, under the gods' embargo with every other realm, loses its
/// supply once its store runs out. From then its smiths forge Bronze, and its arms (`Realm.arms`) fall by the rule they
/// always had: nine tenths of last year's in a year the realm forged, plus a tenth of what it forged (Bronze is 0).
/// What it forged before keeps its metal. Realms are tried in turn on a copy of their world until one stands long
/// enough to show it (a small realm cut off from all trade may fall, or take a deposit); the rule is checked in every
/// year of every realm tried.
#[test]
fn an_embargo_on_its_iron_sends_a_realm_back_to_bronze() {
    let iron = _core::tables::RESOURCES.iter().position(|x| x.name == "iron").unwrap();
    let (mut tried, mut shown) = (0, None);
    'search: for seed in 1..=8u64 {
        let base = world(seed, 120);
        for k in standing(&base) {
            let r = &base.realms[k];
            if r.held.contains(&iron) || !r.has_resource("iron") || r.arms < 0.5 || r.made.is_empty() { continue; }
            tried += 1;
            let mut st = State::from_snapshot(&base.to_snapshot("")).unwrap().0;
            let name = st.realms[k].name.clone();
            let before = st.realms[k].arms;
            // the pieces of Iron and better its market and treasury hold, which keep their metal
            let forged: Vec<(usize, usize)> = st.realms[k].market.iter().chain(&st.realms[k].treasury).copied()
                .filter_map(|i| st.items.get(i).map(|it| (i, it.mat_index))).filter(|&(_, m)| m >= 1).collect();
            for z in standing(&st) { if z != k { act(&mut st, "embargo", json!({"realm": k, "on": z, "years": 30})).unwrap(); } }
            let (mut cut, mut fell) = (0, 0);
            for _ in 0..25 {
                let last = st.realms[k].arms;
                st.run_years(1);
                let r = &st.realms[k];
                if r.extinct || r.held.contains(&iron) { break; }
                if r.has_resource("iron") { assert_eq!(cut, 0, "seed {seed} year {}: {name} regained iron under the embargo", st.year); continue; }
                cut += 1;
                assert!(r.made.iter().all(|&m| m == 0), "seed {seed} year {}: {name} is cut off from iron and forged {:?}", st.year, metals(&st, k));
                let expect = if r.made.is_empty() { last } else { 0.9 * last };
                assert!((r.arms - expect).abs() < 1e-12, "seed {seed} year {}: {name}'s arms went from {last} to {}, not {expect}", st.year, r.arms);
                if !r.made.is_empty() { fell += 1; }
            }
            for &(i, m) in &forged {
                if let Some(it) = st.items.get(i) { assert_eq!(it.mat_index, m, "seed {seed}: {} of {name} changed its metal", it.name); }
            }
            if cut >= 4 && fell >= 2 {
                assert!(st.realms[k].arms < before, "seed {seed}: {name}'s arms {before} -> {}", st.realms[k].arms);
                shown = Some((seed, name, before, st.realms[k].arms, cut));
                break 'search;
            }
        }
    }
    let (seed, name, before, after, cut) = shown.unwrap_or_else(|| panic!("none of {tried} realms armed from bought iron stood four years cut off from it"));
    eprintln!("seed {seed}: {name} cut off from iron for {cut} years, arms {before:.3} -> {after:.3}");
}
