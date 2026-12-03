//! Whole-world checks: one seed grows one world, the minds included, and no god act can bring a world down.

use _core::engine::seed_state;
use _core::godmode::Args;
use _core::rng::Pcg64;
use _core::state::State;
use serde_json::{json, Value};

const W: usize = 120;
const H: usize = 68;

fn world(seed: u64, years: i64) -> State {
    let (s, i) = seed_state(seed);
    let mut st = State::new_world(W, H, s, i);
    st.run_years(years);
    st
}

/// Everything a replay must reproduce, down to the bit: the record, the people, the towns and the minds.
fn fingerprint(st: &State) -> Vec<u64> {
    let mut f = vec![st.year as u64, st.chars.len() as u64, st.towns.len() as u64, st.realms.len() as u64, st.log.len() as u64];
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |b: &[u8]| for x in b { h ^= *x as u64; h = h.wrapping_mul(0x100_0000_01b3); };
    for (y, minor, t) in &st.log { eat(&y.to_le_bytes()); eat(&[*minor as u8]); eat(t.as_bytes()); }
    for t in &st.towns { eat(&t.pop.to_bits().to_le_bytes()); }
    for g in &st.hero_guilds { for w in &g.net.w { eat(&w.to_bits().to_le_bytes()); } }
    for house in &st.houses { if let Some(m) = &house.mind { for w in &m.policy.w { eat(&w.to_bits().to_le_bytes()); } } }
    for m in &st.ambition_minds { for w in m.lin.w.iter().chain(m.deep.w.iter()) { eat(&w.to_bits().to_le_bytes()); } }
    for k in &st.realms { eat(&k.gold.to_bits().to_le_bytes()); eat(&[k.extinct as u8]); }
    for c in &st.chars { eat(&[c.alive as u8]); eat(&c.level.to_le_bytes()); eat(&c.realm.to_le_bytes()); }
    f.push(h);
    f
}

#[test]
fn a_seed_grows_one_world() {
    let (a, b) = (world(3, 25), world(3, 25));
    assert_eq!(fingerprint(&a), fingerprint(&b));
    assert_ne!(fingerprint(&a), fingerprint(&world(4, 25)));
}

/// The fingerprint of seed 3 at year 40 under the rules `RULES_VERSION` names. The other determinism checks compare
/// two runs of one build, which a rule change passes; this one compares against a stored value, so a change that
/// alters how worlds grow without raising `RULES_VERSION` fails here instead of silently rewriting players' saved
/// worlds. When the rules change on purpose: raise `RULES_VERSION` and put the new fingerprint (printed on failure)
/// here with it.
const GOLDEN: (i64, [u64; 6]) = (3, [40, 382, 14, 15, 400, 15353692029840515938]);

#[test]
fn the_rules_version_names_the_world_it_grows() {
    let got = fingerprint(&world(3, 40));
    if _core::RULES_VERSION != GOLDEN.0 {
        panic!("RULES_VERSION is {} but the stored fingerprint is for rules {}: store this world's fingerprint with the new version: {got:?}",
               _core::RULES_VERSION, GOLDEN.0);
    }
    assert_eq!(got.as_slice(), GOLDEN.1.as_slice(),
               "seed 3 grows a different world under rules {}: if the rules changed on purpose, raise RULES_VERSION and store {got:?}",
               GOLDEN.0);
}

#[test]
fn running_in_steps_is_running_at_once() {
    let a = world(5, 24);
    let (s, i) = seed_state(5);
    let mut b = State::new_world(W, H, s, i);
    for _ in 0..3 { b.run_years(8); }
    assert_eq!(fingerprint(&a), fingerprint(&b));
}

#[test]
fn houses_grow_minds_and_the_policy_stays_in_range() {
    let st = world(7, 40);
    let minds = st.houses.iter().filter(|h| h.mind.is_some()).count();
    assert!(minds > 0, "no house grew a mind in 40 years");
    for p in &st.policy { for x in p { assert!(x.is_finite() && x.abs() <= 1.0, "policy {x}"); } }
    for m in &st.ambition_minds { assert!(m.chosen.iter().sum::<u32>() > 0, "no ambition was ever chosen"); }
}

const ACTS: [&str; 29] = ["create_character", "set_stat", "set_trait", "set_class", "make_hero", "crown_character", "marry", "make_love",
    "give_item", "make_immortal", "make_custom", "strike_down", "raise_dead", "wake_calamity", "loose_monster", "smite_town", "send_plague",
    "set_harvest", "grant_gold", "declare_war", "impose_peace", "change_government", "raise_era", "golden_age", "break_realm", "curse_house",
    "name_concord", "god_note", "track"];
const KEYS: [&str; 20] = ["c", "a", "b", "kid", "realm", "hid", "town", "home", "people", "culture", "key", "value", "trait", "cls", "level",
    "amount", "mult", "years", "gov", "kind"];

/// Acts with wrong, missing and out-of-range arguments are refused or done; none may panic, and the world must still run.
#[test]
fn no_god_act_brings_a_world_down() {
    let mut st = world(9, 10);
    let mut r = Pcg64::from_state(0x5eed, 0xDA3E_39CB_94B9_5BDB);
    let n = st.chars.len().max(st.realms.len()) as i64;
    let vals = |r: &mut Pcg64| -> Value {
        match r.integers(0, 7) {
            0 => json!(-1),
            1 => json!(r.integers(0, n.max(1))),
            2 => json!(n * 1000),
            3 => json!("nonsense"),
            4 => json!(f64::MAX),
            5 => json!(null),
            _ => json!(r.integers(0, 6)),
        }
    };
    for i in 0..600 {
        let act = ACTS[i % ACTS.len()];
        let mut a = Args::new();
        for _ in 0..r.integers(0, 6) { let k = KEYS[r.integers(0, KEYS.len() as i64) as usize]; a.insert(k.into(), vals(&mut r)); }
        let _ = st.god_act(act, &a);
        for x in st.towns.iter().map(|t| t.pop) { assert!(!x.is_nan(), "{act} left a town with NaN people"); }
    }
    st.run_years(5);
}

/// A millennium on a small map: no panic, no NaN in any town, realm purse or policy, and the world still peopled.
#[test]
fn a_millennium_runs_clean() {
    let st = world(13, 1000);
    for t in &st.towns { assert!(t.pop.is_finite() && t.wealth.is_finite(), "town {} has pop {} wealth {}", t.name, t.pop, t.wealth); }
    for k in &st.realms { assert!(k.gold.is_finite(), "{} has gold {}", k.name, k.gold); }
    for p in &st.policy { for x in p { assert!(x.is_finite()); } }
    assert!(st.towns.iter().any(|t| t.alive), "nobody left after a thousand years");
}
