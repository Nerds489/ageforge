//! Acts of the gods as properties. The other checks feed the acts nonsense and ask only that nothing breaks; here
//! every act is given arguments a player could choose from the god screen, so most of them are done, and three things
//! must hold for any sequence of them:
//!
//! 1. the same acts done to two worlds of one seed leave the same world, act by act and after the years that follow
//!    (a saved world is its record replayed, so an act that depends on anything but the world and its arguments
//!    would reopen as a different world);
//! 2. after every act each person, town and realm still points at things that exist, and every number is finite;
//! 3. the world runs on.
//!
//! The sequences are drawn from the engine's own generator with fixed seeds, so a failure names a seed and a step and
//! happens again on the next run.

use _core::engine::seed_state;
use _core::godmode::Args;
use _core::people::NONE;
use _core::rng::Pcg64;
use _core::state::State;
use _core::tables::{ATTRS, CLASSES, GENETIC, GOVS, PERSONALITY, SKILLS};
use serde_json::{json, Value};

const ACTS: [&str; 33] = ["create_character", "set_stat", "set_trait", "set_class", "make_hero", "crown_character", "marry", "make_love",
    "give_item", "make_immortal", "make_custom", "strike_down", "raise_dead", "wake_calamity", "loose_monster", "smite_town", "send_plague",
    "set_harvest", "grant_gold", "declare_war", "impose_peace", "change_government", "raise_era", "golden_age", "break_realm", "curse_house",
    "name_concord", "god_note", "track", "embargo", "close_road", "glut", "blight"];

fn world(seed: u64) -> State {
    let (s, i) = seed_state(seed);
    let mut st = State::new_world(120, 68, s, i);
    st.run_years(12);
    st
}

/// The whole of what a replay must reproduce, to the bit.
fn digest(st: &State) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |b: &[u8]| for x in b { h ^= *x as u64; h = h.wrapping_mul(0x100_0000_01b3); };
    eat(&st.year.to_le_bytes());
    for (y, minor, t) in &st.log { eat(&y.to_le_bytes()); eat(&[*minor as u8]); eat(t.as_bytes()); }
    for t in &st.towns { eat(&[t.alive as u8]); eat(&t.pop.to_bits().to_le_bytes()); eat(&t.wealth.to_bits().to_le_bytes()); eat(&(t.realm as u64).to_le_bytes()); }
    for k in &st.realms { eat(&k.gold.to_bits().to_le_bytes()); eat(&[k.extinct as u8]); eat(&(k.ruler as u64).to_le_bytes()); }
    for c in st.chars.iter() {
        eat(c.name.as_bytes());
        eat(&[c.alive as u8, c.hero as u8, c.tracked as u8]);
        eat(&c.level.to_le_bytes());
        eat(&(c.realm as u64).to_le_bytes());
        eat(&(c.spouse as u64).to_le_bytes());
        for x in [c.gold, c.renown, c.prowess, c.life] { eat(&x.to_bits().to_le_bytes()); }
    }
    for m in &st.monsters { eat(&[m.alive as u8]); eat(&m.power.to_bits().to_le_bytes()); }
    eat(&(st.items.len() as u64).to_le_bytes());
    eat(&(st.wars.len() as u64).to_le_bytes());
    h
}

fn holds_together(st: &State, after: &str) {
    for &c in &st.living {
        assert!(c < st.chars.len(), "{after}: the living list names person {c} of {}", st.chars.len());
        let p = &st.chars[c];
        assert!(p.realm < st.realms.len(), "{after}: {} belongs to realm {} of {}", p.name, p.realm, st.realms.len());
        assert!(p.spouse == NONE || p.spouse < st.chars.len(), "{after}: {} is wed to person {} of {}", p.name, p.spouse, st.chars.len());
        assert!(p.gold.is_finite() && p.renown.is_finite() && p.prowess.is_finite() && p.life.is_finite(), "{after}: {} has gold {}, renown {}, prowess {}, life {}", p.name, p.gold, p.renown, p.prowess, p.life);
    }
    for t in st.towns.iter().filter(|t| t.alive) {
        assert!(t.realm < st.realms.len(), "{after}: {} lies in realm {} of {}", t.name, t.realm, st.realms.len());
        assert!(t.pop.is_finite() && t.pop >= 0.0 && t.wealth.is_finite() && t.food.is_finite(), "{after}: {} has {} people, wealth {} and food {}", t.name, t.pop, t.wealth, t.food);
    }
    for k in st.realms.iter().filter(|k| !k.extinct) {
        assert!(k.ruler == NONE || k.ruler < st.chars.len(), "{after}: {} is ruled by person {} of {}", k.name, k.ruler, st.chars.len());
        assert!(k.gold.is_finite() && k.income.is_finite(), "{after}: {} has gold {} and income {}", k.name, k.gold, k.income);
    }
    for m in st.monsters.iter().filter(|m| m.alive) { assert!(m.power.is_finite() && m.hoard.is_finite(), "{after}: {} has power {} and hoard {}", m.name, m.power, m.hoard); }
}

fn pick<T: Copy>(r: &mut Pcg64, xs: &[T]) -> Option<T> { if xs.is_empty() { None } else { Some(xs[r.integers(0, xs.len() as i64) as usize]) } }

/// An act with the arguments a player could pick for it from the world as it stands. `None` when the world has
/// nobody or nothing left to pick.
fn chosen(st: &State, r: &mut Pcg64, act: &str, n: usize) -> Option<Value> {
    let living: Vec<usize> = st.living.iter().copied().filter(|&c| st.chars[c].alive).collect();
    let dead: Vec<usize> = (0..st.chars.len()).filter(|&c| !st.chars[c].alive).collect();
    let realms: Vec<usize> = (0..st.realms.len()).filter(|&k| !st.realms[k].extinct).collect();
    let towns: Vec<usize> = st.towns.iter().filter(|t| t.alive).map(|t| t.id).collect();
    let on = r.integers(0, 2) == 1;
    let c = pick(r, &living)?;
    let k = pick(r, &realms)?;
    Some(match act {
        "create_character" => json!({"name": format!("Made {n}"), "people": r.integers(0, 4), "female": on, "age": r.integers(16, 60), "realm": k,
                                     "level": r.integers(1, 30), "hero": r.integers(0, 3) == 0, "prowess": r.uniform(5.0, 60.0), "track": r.integers(0, 4) == 0,
                                     "personality": [pick(r, &PERSONALITY)?], "genetic": [pick(r, &GENETIC)?], "attrs": {ATTRS[0]: 12.0, ATTRS[3]: 7.0}, "skills": {SKILLS[0]: 40.0}}),
        "set_stat" => {
            let key = pick(r, &["prowess", "talent", "renown", "gold", "stress", "happy", "health", "level", ATTRS[1], SKILLS[2]])?;
            json!({"c": c, "key": key, "value": if key == "level" { r.integers(1, 40) as f64 } else { r.uniform(0.0, 50.0) }})
        }
        "set_trait" => json!({"c": c, "trait": if on { pick(r, &PERSONALITY)? } else { pick(r, &GENETIC)? }, "on": r.integers(0, 4) != 0}),
        "set_class" => json!({"c": c, "cls": CLASSES[r.integers(0, CLASSES.len() as i64) as usize].name}),
        "make_hero" | "crown_character" | "strike_down" | "name_concord" => json!({"c": c}),
        "marry" | "make_love" => json!({"a": c, "b": pick(r, &living)?}),
        "give_item" => json!({"c": c, "name": format!("Gift {n}"), "rarity": r.integers(0, 7)}),
        "make_immortal" | "make_custom" | "track" => json!({"c": c, "on": on}),
        "raise_dead" => json!({"c": pick(r, &dead).unwrap_or(c)}),
        "wake_calamity" => json!({"lid": r.integers(0, st.map.lands.len() as i64), "world": on}),
        "loose_monster" => json!({"kind": pick(r, &["troll", "wraith", "demon", "dragon"])?, "kid": k}),
        "smite_town" => json!({"town": pick(r, &towns)?}),
        "send_plague" => json!({"kid": k, "great": on}),
        "set_harvest" => json!({"kid": k, "mult": r.uniform(0.2, 2.5), "years": r.integers(1, 12)}),
        "grant_gold" => json!({"kid": k, "amount": r.uniform(-500.0, 5000.0)}),
        "declare_war" | "impose_peace" => json!({"a": k, "b": pick(r, &realms)?}),
        "change_government" => json!({"kid": k, "gov": pick(r, &GOVS)?}),
        "raise_era" | "golden_age" => json!({"culture": r.integers(0, st.cultures.len() as i64)}),
        "break_realm" => json!({"kid": k, "lid": r.integers(0, st.map.lands.len() as i64)}),
        "curse_house" => json!({"hid": r.integers(0, st.houses.len() as i64)}),
        "god_note" => json!({"text": format!("A sign in the sky, the {n}th.")}),
        "embargo" => json!({"realm": k, "on": pick(r, &realms.iter().copied().filter(|&x| x != k).collect::<Vec<_>>())?, "years": r.integers(1, 12)}),
        "close_road" => json!({"town": pick(r, &towns)?, "years": r.integers(1, 12)}),
        "glut" => json!({"town": pick(r, &st.trade.markets.iter().map(|m| m.town).filter(|&t| st.towns[t].alive).collect::<Vec<_>>())?,
                         "good": _core::goods::GOODS[r.integers(0, _core::goods::G as i64) as usize].name, "loads": r.uniform(0.0, 5000.0)}),
        "blight" => if on { json!({"good": _core::goods::GOODS[r.integers(0, _core::goods::G as i64) as usize].name, "lid": r.integers(0, st.map.lands.len() as i64), "years": r.integers(1, 12)}) }
                    else { json!({"good": "salt", "sea": pick(r, &st.map.sea_names.iter().map(|s| s.0).collect::<Vec<_>>())?, "years": r.integers(1, 12)}) },
        _ => unreachable!("{act} has no arguments written for it here"),
    })
}

#[test]
fn any_sequence_of_acts_replays_to_the_same_world_and_leaves_it_whole() {
    let (mut tried, mut done) = (0, 0);
    let mut seen = std::collections::BTreeSet::new();
    for case in 0..6u64 {
        let (mut a, mut b) = (world(20 + case), world(20 + case));
        assert_eq!(digest(&a), digest(&b), "case {case}: two worlds of one seed differ before any act");
        let mut r = Pcg64::from_state(0xac75 + case as u128, 0xDA3E_39CB_94B9_5BDB);
        for step in 0..60 {
            // the first 33 steps of the first two cases are every act once, in order; after that the dice choose
            let act = if case < 2 && step < ACTS.len() { ACTS[step] } else { ACTS[r.integers(0, ACTS.len() as i64) as usize] };
            let Some(args) = chosen(&a, &mut r, act, step) else { continue };
            let args: &Args = args.as_object().unwrap();
            let after = format!("case {case}, step {step}: {act} {}", Value::Object(args.clone()));
            let (ra, rb) = (a.god_act(act, args), b.god_act(act, args));
            assert_eq!(ra, rb, "{after}: the two worlds answered differently");
            assert_eq!(digest(&a), digest(&b), "{after}: the two worlds differ");
            holds_together(&a, &after);
            tried += 1;
            if ra.is_ok() { done += 1; seen.insert(act); }
            // a year between some of the acts, so they meet the world's own turns and not only each other
            if step % 10 == 9 {
                a.run_years(1);
                b.run_years(1);
                assert_eq!(digest(&a), digest(&b), "{after}: the two worlds differ a year later");
            }
        }
        a.run_years(4);
        b.run_years(4);
        assert_eq!(digest(&a), digest(&b), "case {case}: the two worlds differ four years after the acts");
        holds_together(&a, &format!("case {case}, four years after the acts"));
    }
    println!("{done} of {tried} acts were done; {} of {} kinds", seen.len(), ACTS.len());
    // if most acts are refused, the arguments above have fallen behind the acts and this no longer tests what it says
    assert!(done * 4 >= tried * 3, "only {done} of {tried} acts were done: the arguments written here no longer fit the acts");
    let never: Vec<&str> = ACTS.iter().copied().filter(|x| !seen.contains(x)).collect();
    assert!(never.is_empty(), "never done in any sequence: {never:?}");
}

/// Someone raised long after they died is back on the living list. The list drops the dead as years pass, and a
/// rebuild re-adds only those entered after the last of the living, so a raised elder was once left off it: alive,
/// but never aged, fed or counted.
#[test]
fn the_raised_dead_are_counted_among_the_living() {
    let mut st = world(9);
    st.run_years(20);
    let c = (0..st.chars.len()).find(|&c| !st.chars[c].alive && st.living.binary_search(&c).is_err() && st.living.last().is_some_and(|&l| l > c))
        .expect("seed 9 has someone long dead below the last of the living");
    let mut a = Args::new();
    a.insert("c".into(), json!(c));
    st.god_act("raise_dead", &a).unwrap();
    assert!(st.chars[c].alive && st.living.binary_search(&c).is_ok(), "person {c} walks again but is not on the living list");
    st.check_invariants().unwrap();
    st.run_years(1);
    st.check_invariants().unwrap();
}
