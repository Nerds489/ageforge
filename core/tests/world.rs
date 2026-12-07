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
    for c in st.chars.iter() { eat(&[c.alive as u8]); eat(&c.level.to_le_bytes()); eat(&c.realm.to_le_bytes()); }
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
const GOLDEN: (i64, [u64; 6]) = (28, [40, 548, 65, 14, 777, 10779185866607803228]);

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
    // eighty years: an elf comes of age at fifty, so the elves' mind may wait that long for the first ambition it
    // chooses (in forty it chose one only if a founder of the right age lived to see it; under rules 27 seed 7's
    // elves chose none in sixty)
    let st = world(7, 80);
    let minds = st.houses.iter().filter(|h| h.mind.is_some()).count();
    assert!(minds > 0, "no house grew a mind in 80 years");
    for p in &st.policy { for x in p { assert!(x.is_finite() && x.abs() <= 1.0, "policy {x}"); } }
    for m in &st.ambition_minds { assert!(m.chosen.iter().sum::<u32>() > 0, "no ambition was ever chosen"); }
}

const ACTS: [&str; 33] = ["create_character", "set_stat", "set_trait", "set_class", "make_hero", "crown_character", "marry", "make_love",
    "give_item", "make_immortal", "make_custom", "strike_down", "raise_dead", "wake_calamity", "loose_monster", "smite_town", "send_plague",
    "set_harvest", "grant_gold", "declare_war", "impose_peace", "change_government", "raise_era", "golden_age", "break_realm", "curse_house",
    "name_concord", "god_note", "track", "embargo", "close_road", "glut", "blight"];
const KEYS: [&str; 25] = ["c", "a", "b", "kid", "realm", "hid", "town", "home", "people", "culture", "key", "value", "trait", "cls", "level",
    "amount", "mult", "years", "gov", "kind", "on", "good", "loads", "lid", "sea"];

/// Acts with wrong, missing and out-of-range arguments are refused or done; none may panic, and the world must still run.
/// (A good is named by its text, so "salt" is among the values for the market acts to find one.)
#[test]
fn no_god_act_brings_a_world_down() {
    let mut st = world(9, 10);
    let mut r = Pcg64::from_state(0x5eed, 0xDA3E_39CB_94B9_5BDB);
    let n = st.chars.len().max(st.realms.len()) as i64;
    let vals = |r: &mut Pcg64| -> Value {
        match r.integers(0, 8) {
            0 => json!(-1),
            1 => json!(r.integers(0, n.max(1))),
            2 => json!(n * 1000),
            3 => json!("nonsense"),
            4 => json!(f64::MAX),
            5 => json!(null),
            6 => json!("salt"),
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

// ---------------------------------------------------------------------------------------------------------------
// Regressions from the crash, number and determinism hunt (QA-002, against main f2a018b).

fn world_of(seed: u64, w: usize, h: usize, years: i64) -> State {
    let (s, i) = seed_state(seed);
    let mut st = State::new_world(w, h, s, i);
    st.run_years(years);
    st
}

fn act(st: &mut State, name: &str, args: Value) -> Result<String, String> {
    st.god_act(name, args.as_object().expect("an act's arguments are an object"))
}

fn assert_numbers_hold(st: &State, after: &str) {
    for t in st.towns.iter().filter(|t| t.alive) {
        assert!(t.pop.is_finite() && t.pop >= 0.0 && t.pop < 5e7, "{after}: {} has {} people", t.name, t.pop);
        assert!(t.wealth.is_finite() && t.food.is_finite(), "{after}: {} has wealth {} and food {}", t.name, t.wealth, t.food);
    }
    for k in st.realms.iter().filter(|k| !k.extinct) { assert!(k.gold.is_finite() && k.income.is_finite(), "{after}: {} has gold {} and income {}", k.name, k.gold, k.income); }
    for &c in &st.living { let c = &st.chars[c]; assert!(c.gold.is_finite() && c.renown.is_finite() && c.prowess.is_finite(), "{after}: {} has gold {}, renown {}, prowess {}", c.name, c.gold, c.renown, c.prowess); }
    for m in st.monsters.iter().filter(|m| m.alive) { assert!(m.power.is_finite() && m.hoard.is_finite() && m.hoard >= 0.0, "{after}: {} has power {} and hoard {}", m.name, m.power, m.hoard); }
}

/// A map with room for fewer than four realms: the clans and tribes still draw their people from all four, and every
/// one of them must belong to a realm that exists. These five worlds broke between years 17 and 25 (monsters.rs:847,
/// `realms[people]` out of bounds) when a speaker of no realm slew a monster.
#[test]
fn a_world_of_fewer_than_four_realms_runs() {
    for (seed, w, h) in [(6, 60, 30), (20, 60, 30), (31, 60, 30), (1, 16, 16), (2, 16, 16)] {
        let st = world_of(seed, w, h, 40);
        assert!(!st.realms.is_empty(), "seed {seed} at {w} x {h} founded no realm");
        for &c in &st.living { assert!(st.chars[c].realm < st.realms.len(), "seed {seed}: {} belongs to realm {} of {}", st.chars[c].name, st.chars[c].realm, st.realms.len()); }
        assert_numbers_hold(&st, &format!("seed {seed} at {w} x {h}"));
    }
}

/// 16 x 16 with seed 24 has no room for a seat. Founding used to stop on a remainder by zero (state.rs:675); now it
/// founds a world with no realm, which the game refuses by name (session.rs `found`).
#[test]
fn a_map_with_no_room_for_a_seat_founds_no_realm() {
    let st = world_of(24, 16, 16, 0);
    assert!(st.realms.is_empty() && st.houses.is_empty(), "seed 24 at 16 x 16 was expected to have no room for a seat");
}

/// War and peace by the gods' hand need two different realms that still stand, and a war needs a ruler to declare it.
/// Seed 3801 at 96 x 54, year 34: `declare_war` from realm 4 used to index the people by a ruler of nobody
/// (stewardship.rs:610 through start_war). Refused now, and the world runs on.
#[test]
fn war_by_the_gods_needs_two_standing_realms_and_a_ruler() {
    let mut st = world_of(3801, 96, 54, 34);
    // a standing realm with no ruler: realm 4 was one in this world until rules 24's history; make one if none is
    let none = _core::people::NONE;
    let standing = |st: &State, k: usize| !st.realms[k].extinct;
    let other_of = |st: &State, k: usize| (0..st.realms.len()).find(|&j| j != k && standing(st, j)).unwrap();
    let (k, was) = match (0..st.realms.len()).find(|&k| standing(&st, k) && st.realms[k].ruler == none) {
        Some(k) => (k, none),
        None => { let k = (0..st.realms.len()).find(|&k| standing(&st, k)).unwrap(); (k, std::mem::replace(&mut st.realms[k].ruler, none)) }
    };
    let b = other_of(&st, k);
    assert!(act(&mut st, "declare_war", json!({"a": k, "b": b})).is_err(), "a realm with no ruler declared a war");
    st.realms[k].ruler = was;
    assert!(act(&mut st, "declare_war", json!({"a": 3, "b": 3})).is_err(), "a realm went to war with itself");
    assert!(act(&mut st, "impose_peace", json!({"a": 3, "b": 3})).is_err(), "a realm made peace with itself");
    // a realm struck from the map: every town smitten, then a year for the world to notice
    let live: Vec<usize> = (0..st.realms.len()).filter(|&k| !st.realms[k].extinct && st.realms[k].ruler != _core::people::NONE).collect();
    let (gone, other) = (live[0], live[1]);
    for t in st.towns.iter().filter(|t| t.alive && t.realm == gone).map(|t| t.id).collect::<Vec<_>>() { act(&mut st, "smite_town", json!({"town": t})).unwrap(); }
    st.run_years(1);
    assert!(st.realms[gone].extinct, "the realm outlived its last town");
    for (a, b) in [(gone, other), (other, gone)] {
        assert!(act(&mut st, "declare_war", json!({"a": a, "b": b})).is_err(), "war was declared with a realm that is no more");
        assert!(act(&mut st, "impose_peace", json!({"a": a, "b": b})).is_err(), "peace was imposed on a realm that is no more");
    }
    st.run_years(5);
    assert_numbers_hold(&st, "after the refused wars");
}

/// Numbers no world can hold are refused before the act touches anything: each of these used to be taken, and within a
/// few years turned a town's food to infinity, a purse to NaN or a population past fifty million.
#[test]
fn numbers_no_world_can_hold_are_refused() {
    let mut st = world(9, 10);
    let before = fingerprint(&st);
    let k = (0..st.realms.len()).find(|&k| !st.realms[k].extinct).unwrap();
    let c = st.realms[k].ruler;
    let k2 = (0..st.realms.len()).find(|&x| x != k && !st.realms[x].extinct).unwrap();
    let town = st.trade.markets[0].town;
    let person = |extra: Value| { let mut p = json!({"name": "Mira", "people": 0, "female": true, "age": 20, "realm": k}); p.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone()); p };
    let bad: Vec<(&str, Value)> = vec![
        ("set_harvest", json!({"kid": k, "mult": 1.7976931348623157e308})), ("set_harvest", json!({"kid": k, "mult": -1.0})),
        ("set_harvest", json!({"kid": k, "mult": 1.5, "years": i64::MAX})), ("set_harvest", json!({"kid": k, "mult": 1.5, "years": i64::MIN})),
        ("grant_gold", json!({"kid": k, "amount": 1e308})), ("grant_gold", json!({"kid": k, "amount": -1e308})),
        ("set_stat", json!({"c": c, "key": "prowess", "value": 1e18})), ("set_stat", json!({"c": c, "key": "gold", "value": 1e308})),
        ("set_stat", json!({"c": c, "key": "dip", "value": -1e9})), ("set_stat", json!({"c": c, "key": "life", "value": 1e300})),
        ("create_character", person(json!({"prowess": 1e18, "hero": true}))), ("create_character", person(json!({"age": i64::MIN}))),
        ("create_character", person(json!({"age": i64::MAX}))), ("create_character", person(json!({"gold": 1e308}))),
        ("create_character", person(json!({"attrs": {"ste": -1e9}}))), ("create_character", person(json!({"skills": {"Blade": 1e9}}))),
        ("create_character", person(json!({"talent": 99.0}))), ("wake_calamity", json!({"lid": -1})), ("break_realm", json!({"kid": k, "lid": i64::MAX})), ("give_item", json!({"c": c, "name": "x", "rarity": 7})),
        ("glut", json!({"town": town, "good": "salt", "loads": 1e308})), ("glut", json!({"town": town, "good": "salt", "loads": -5.0})),
        ("embargo", json!({"realm": k, "on": k2, "years": i64::MAX})), ("close_road", json!({"town": town, "years": 0})), ("blight", json!({"good": "salt", "lid": 0, "years": -3})),
    ];
    for (name, args) in bad {
        let people = st.chars.len();
        assert!(act(&mut st, name, args.clone()).is_err(), "{name} took {args}");
        assert_eq!(st.chars.len(), people, "{name} made someone before refusing {args}");
    }
    assert_eq!(fingerprint(&st), before, "a refused act changed the world");
    // and the same acts with numbers a world can hold are still done
    assert!(act(&mut st, "set_harvest", json!({"kid": k, "mult": 1.6, "years": 10})).is_ok());
    assert!(act(&mut st, "grant_gold", json!({"kid": k, "amount": 1000.0})).is_ok());
    assert!(act(&mut st, "glut", json!({"town": town, "good": "salt", "loads": 500.0})).is_ok());
    assert!(act(&mut st, "embargo", json!({"realm": k, "on": k2, "years": 5})).is_ok());
    assert!(act(&mut st, "close_road", json!({"town": town, "years": 2})).is_ok());
    assert!(act(&mut st, "blight", json!({"good": "salt", "lid": 0, "years": 2})).is_ok());
    assert!(act(&mut st, "set_stat", json!({"c": c, "key": "prowess", "value": 40.0})).is_ok());
    assert!(act(&mut st, "create_character", person(json!({"prowess": 30.0, "talent": 9.5, "hero": true, "level": 12}))).is_ok());
    assert_eq!(st.chars.last().unwrap().talent, 9.5);
    st.run_years(8);
    assert_numbers_hold(&st, "after the acts that were done");
}

/// Marriage and love by the gods' hand take two people.
#[test]
fn nobody_is_wed_to_themself() {
    let mut st = world(9, 10);
    let c = st.living.iter().copied().find(|&c| st.chars[c].alive && st.chars[c].spouse == _core::people::NONE).unwrap();
    assert!(act(&mut st, "marry", json!({"a": c, "b": c})).is_err());
    assert!(act(&mut st, "make_love", json!({"a": c, "b": c})).is_err());
    assert_eq!(st.chars[c].spouse, _core::people::NONE);
    st.run_years(3);
}

/// Between years the world holds together (`State::check_invariants`): ids in range, the living list and the
/// towns-by-realm index whole, every living person in a realm that exists, no NaN in a population or a purse. Checked
/// after every year, over several seeds and sizes, the smallest maps included.
#[test]
fn the_world_holds_together_every_year() {
    for (seed, w, h, years) in [(1, 120, 68, 150), (4, 120, 68, 150), (7, 120, 68, 150), (13, 96, 54, 300), (3801, 96, 54, 60),
                                (6, 60, 30, 80), (31, 60, 30, 80), (1, 16, 16, 60), (2, 240, 135, 40)] {
        let (s, i) = seed_state(seed);
        let mut st = State::new_world(w, h, s, i);
        if let Err(e) = st.check_invariants() { panic!("seed {seed} at {w} x {h}, at the founding: {e}"); }
        for _ in 0..years {
            st.run_years(1);
            if let Err(e) = st.check_invariants() { panic!("seed {seed} at {w} x {h}: {e}"); }
        }
    }
}

/// The acts of the gods leave a world that holds together once the next year has run.
#[test]
fn the_world_holds_together_after_the_acts_of_the_gods() {
    let mut st = world(9, 10);
    let mut r = Pcg64::from_state(0xface, 0xDA3E_39CB_94B9_5BDB);
    for round in 0..40 {
        for i in 0..15 {
            let act = ACTS[(round * 15 + i) % ACTS.len()];
            let mut a = Args::new();
            let n = st.chars.len().max(st.realms.len()) as i64;
            for _ in 0..r.integers(0, 6) {
                let k = KEYS[r.integers(0, KEYS.len() as i64) as usize];
                let v = match r.integers(0, 4) { 0 => json!(r.integers(0, n.max(1))), 1 => json!(r.integers(0, 6)), 2 => json!(-1), _ => json!("nonsense") };
                a.insert(k.into(), v);
            }
            let _ = st.god_act(act, &a);
        }
        st.run_years(1);
        if let Err(e) = st.check_invariants() { panic!("after round {round} of acts: {e}"); }
    }
}

/// The check has teeth: each of these breaks one thing it promises, and each must be named.
#[test]
fn a_world_that_does_not_hold_together_is_caught() {
    let fresh = || world(3, 12);
    let broken: Vec<(&str, fn(&mut State))> = vec![
        ("belongs to realm", |st| { let c = st.living[0]; st.chars[c].realm = st.realms.len() + 5; }),
        ("living list", |st| { st.living.swap(0, 1); }),
        ("living list", |st| { let i = st.living.iter().position(|&c| st.chars[c].alive).unwrap(); st.living.remove(i); }),
        ("not among that realm's towns", |st| { let t = st.towns.iter().position(|t| t.alive).unwrap(); let k = st.towns[t].realm; st.realm_towns[k].retain(|&x| x != t); }),
        ("is of realm", |st| { let n = st.realms.len(); st.towns[0].realm = n; }),
        ("people", |st| { let t = st.towns.iter().position(|t| t.alive).unwrap(); st.towns[t].pop = f64::NAN; }),
        ("stands with", |st| { let t = st.towns.iter().position(|t| t.alive).unwrap(); st.towns[t].pop = -3.0; }),
        ("gold", |st| { st.realms[0].gold = f64::INFINITY; }),
        ("gold", |st| { let c = st.living[0]; st.chars[c].gold = f64::NAN; }),
        ("carries id", |st| { st.towns[1].id = 0; }),
        ("ruled by", |st| { st.realms[0].ruler = st.chars.len(); }),
        ("table", |st| { st.relation.pop(); }),
    ];
    assert!(fresh().check_invariants().is_ok());
    for (says, breaks) in broken {
        let mut st = fresh();
        breaks(&mut st);
        let e = st.check_invariants().expect_err(says);
        assert!(e.contains(says), "expected a word about `{says}`, got: {e}");
    }
}

/// Every mind of a grown world can be explained in words, each explanation leads with what the mind leans to most,
/// the same seed tells the same, and asking changes nothing: the world's snapshot is the same bytes before and after.
#[test]
fn every_mind_explains_itself_and_asking_changes_nothing() {
    use _core::explain::{MindKind, MindOf};
    let st = world(7, 120);
    let before = st.to_snapshot("");
    let mut asked = vec![];
    for p in 0..st.hero_guilds.len() { asked.push(MindOf::Guild(p)); }
    for p in 0..st.ambition_minds.len() { asked.push(MindOf::People(p)); }
    for h in st.houses.all() { asked.push(MindOf::House(h)); }
    for k in 0..st.realms.len() { asked.push(MindOf::Realm(k)); }
    for c in 0..st.chars.len() { asked.push(MindOf::Person(c)); asked.push(MindOf::Hero(c)); }
    let told: Vec<_> = asked.iter().filter_map(|&of| st.explain(of).map(|e| (of, e))).collect();
    let count = |f: fn(&MindOf) -> bool| told.iter().filter(|t| f(&t.0)).count();
    // every mind there is answers, and nothing else does
    assert_eq!(count(|of| matches!(of, MindOf::Guild(_))), 4);
    assert_eq!(count(|of| matches!(of, MindOf::People(_))), 4);
    assert_eq!(count(|of| matches!(of, MindOf::House(_))), st.houses.iter().filter(|h| h.mind.is_some()).count());
    assert_eq!(count(|of| matches!(of, MindOf::Realm(_))), (0..st.realms.len()).filter(|&k| st.active(k) && st.houses.get(st.chars[st.realms[k].ruler].house).is_some_and(|h| h.mind.is_some())).count());
    assert_eq!(count(|of| matches!(of, MindOf::Person(_))), st.chars.iter().filter(|c| !c.ambition.is_empty() && c.ambition_seen != 0).count());
    assert!(count(|of| matches!(of, MindOf::Realm(_))) > 0 && count(|of| matches!(of, MindOf::Person(_))) > 100 && count(|of| matches!(of, MindOf::Hero(_))) > 0);
    assert_eq!((st.explain(MindOf::House(usize::MAX)), st.explain(MindOf::Realm(usize::MAX)), st.explain(MindOf::Hero(usize::MAX)), st.explain(MindOf::Guild(9))), (None, None, None, None));
    for (of, e) in &told {
        let top = e.top().unwrap_or_else(|| panic!("{of:?} leans to nothing"));
        for (part, text) in [("owner", &e.owner), ("summary", &e.summary), ("what", &e.what), ("sees", &e.sees), ("leans", &e.leans), ("top", &top.words)] {
            assert!(!text.is_empty() && !text.contains("NaN") && !text.contains("  "), "{of:?}: its {part} reads {text:?}");
        }
        assert!(e.lines().len() >= 2 && e.lines().iter().all(|l| l.starts_with("- **") && l.ends_with('.')), "{of:?}: {:?}", e.lines());
        // strongest first: a house by the size of its lean either way, a guild by worth, a people by chance
        for pair in e.leanings.windows(2) {
            let (a, b) = if e.kind == MindKind::House { (pair[0].strength.abs(), pair[1].strength.abs()) } else { (pair[0].strength, pair[1].strength) };
            assert!(a.is_finite() && b.is_finite() && a >= b, "{of:?}: {} before {}", pair[0].name, pair[1].name);
        }
        if e.kind == MindKind::House { assert!(e.leanings.len() == 6 && top.strength.abs() <= 1.0, "{of:?}"); }
        if let MindOf::Person(c) = of {
            // the ambition they hold is among the leanings, and the chances are shares of one whole
            assert!(e.leanings.iter().any(|l| l.name == st.chars[*c].ambition), "{of:?} holds {} and is told {:?}", st.chars[*c].ambition, e.leans);
            assert!((e.leanings.iter().map(|l| l.strength).sum::<f64>() - 1.0).abs() < 1e-9, "{of:?}");
        }
        if let MindOf::Realm(k) = of {
            // what is told is what the house's mind answers to what it sees of the realm
            let m = st.houses[st.chars[st.realms[*k].ruler].house].mind.as_ref().unwrap();
            let now = m.read(&st.policy_inputs(*k, st.mean_army()));
            let p = _core::minds::POLICY.iter().position(|n| *n == top.name).unwrap();
            assert_eq!(top.strength, now[p], "{of:?}");
        }
    }
    assert!(st.to_snapshot("") == before, "explaining the minds changed the world");
    let again = world(7, 120);
    for (of, e) in &told { assert_eq!(again.explain(*of).as_ref(), Some(e), "{of:?} is told differently by a second world of the same seed"); }
}
