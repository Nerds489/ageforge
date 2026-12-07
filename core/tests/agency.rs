//! Hands: people played from outside the world. A played hero goes where they are sent, a played ruler's leanings
//! stand in for their house's, wars and peace are made under the rules' own checks, and a played world is still the
//! same world every time its orders are given again (which is what a replay of its record does).

use _core::engine::seed_state;
use _core::heroes::DEEDS;
use _core::minds::{POLICY, P_WAR};
use _core::state::State;
use serde_json::{json, Map, Value};

fn world(seed: u64, years: i64) -> State {
    let (s, i) = seed_state(seed);
    let mut st = State::new_world(120, 68, s, i);
    st.run_years(years);
    st
}

fn args(v: Value) -> Map<String, Value> { v.as_object().unwrap().clone() }

fn order(st: &mut State, act: &str, v: Value) -> Result<String, String> { st.order_act(act, &args(v)) }

/// A living hero, if the world has one.
fn a_hero(st: &State) -> Option<usize> { st.living.iter().copied().find(|&c| st.chars[c].alive && st.chars[c].hero) }

/// A living, grown ruler of a realm that stands, if any.
fn a_ruler(st: &State) -> Option<(usize, usize)> {
    (0..st.realms.len()).filter(|&k| st.active(k)).map(|k| (st.realms[k].ruler, k))
        .find(|&(r, _)| r != _core::people::NONE && st.chars[r].alive && st.chars[r].adult(st.year) && st.realm_ruled_by(r).is_some())
}

/// Every hero of the world is played and sent to delve: each who takes a turn in a year goes as ordered. A hero can
/// die before their turn comes (at sea, in a battle) and take none, so the order is read from the year's deeds, not
/// from the last line of the log, which is the order itself until a deed follows it (rules 26: seed 5's first hero, an
/// admiral, goes down with her flagship in the first year).
#[test]
fn a_played_hero_goes_where_they_are_sent() {
    let mut st = world(5, 60);
    let heroes: Vec<usize> = st.living.iter().copied().filter(|&c| st.chars[c].alive && st.chars[c].hero).collect();
    assert!(!heroes.is_empty(), "no hero after sixty years");
    for &h in &heroes {
        order(&mut st, "take", json!({"c": h, "seat": "Tester"})).unwrap();
        assert!(st.chars[h].tracked, "a played person is not followed");
        order(&mut st, "deed", json!({"c": h, "deed": "delve"})).unwrap();
    }
    let deeds = |st: &State, h: usize| -> Vec<String> {
        st.hands[&h].log.iter().filter(|e| e.0 == st.year && (e.1.starts_with("Went as ordered") || e.1.starts_with("Their guild sent them"))).map(|e| e.1.clone()).collect()
    };
    let mut went = 0;
    for _ in 0..3 {
        st.run_years(1);
        for &h in &heroes {
            let done = deeds(&st, h);
            if st.chars[h].alive && st.chars[h].hero { assert_eq!(done.len(), 1, "{} took no turn: {:?}", st.chars[h].name, st.hands[&h].log.last()); }
            for t in &done { assert!(t.contains("Went as ordered to delve"), "the hero was not sent to delve: {t}"); went += 1; }
        }
    }
    assert!(went > 0, "no played hero took a turn in three years");
    // back to the guild
    if let Some(&h) = heroes.iter().find(|&&h| st.chars[h].alive && st.chars[h].hero) {
        order(&mut st, "deed", json!({"c": h, "deed": null})).unwrap();
        st.run_years(1);
        if st.chars[h].alive && st.chars[h].hero { assert!(deeds(&st, h).iter().any(|t| t.starts_with("Their guild sent them")), "the guild did not take the hero back"); }
    }
}

#[test]
fn a_played_rulers_leaning_stands_in_for_the_doctrine() {
    let mut st = world(7, 80);
    let (r, k) = a_ruler(&st).expect("no grown ruler after eighty years");
    order(&mut st, "take", json!({"c": r, "seat": "Tester"})).unwrap();
    order(&mut st, "policy", json!({"c": r, "question": "war", "lean": 5.0})).unwrap();
    assert_eq!(st.hands[&r].policy[P_WAR], Some(1.0), "a leaning past the end is not brought back to 1");
    st.run_years(1);
    if st.realm_ruled_by(r) == Some(k) { assert_eq!(st.lean(k, P_WAR), 1.0, "the ruler's own leaning did not stand"); }
    let v = st.hand_view(r);
    if st.realm_ruled_by(r).is_some() {
        assert_eq!(v["ruler_view"]["policy"]["war"]["yours"], json!(1.0));
        assert!(v["ruler_view"]["policy"].as_object().unwrap().len() == POLICY.len());
    }
}

#[test]
fn orders_are_checked_and_refusals_change_nothing() {
    let mut st = world(3, 40);
    let c = st.living.iter().copied().find(|&c| st.chars[c].alive && st.chars[c].adult(st.year) && !st.chars[c].hero && st.realm_ruled_by(c).is_none()).unwrap();
    // nobody plays them yet
    assert!(order(&mut st, "deed", json!({"c": c, "deed": "hunt"})).is_err());
    order(&mut st, "take", json!({"c": c, "seat": "Tester"})).unwrap();
    let before = st.hands[&c].clone();
    assert!(order(&mut st, "deed", json!({"c": c, "deed": "hunt"})).unwrap_err().contains("not a hero"));
    assert!(order(&mut st, "deed", json!({"c": c, "deed": "dance"})).is_err());
    assert!(order(&mut st, "policy", json!({"c": c, "question": "taxes", "lean": 1})).is_err());
    assert!(order(&mut st, "war", json!({"c": c, "on": 0})).unwrap_err().contains("rules no realm"));
    assert!(order(&mut st, "fly", json!({"c": c})).is_err());
    let nobody = st.chars.len() + 5;
    assert!(order(&mut st, "take", json!({"c": nobody, "seat": "X"})).is_err());
    assert_eq!(st.hands[&c], before, "a refused order changed the hand");
    // an ambition, then not another for ten years
    let amb = if st.chars[c].ambition == "wealth" { "knowledge" } else { "wealth" };
    order(&mut st, "ambition", json!({"c": c, "ambition": amb})).unwrap();
    assert_eq!(st.chars[c].ambition, amb);
    assert!(order(&mut st, "ambition", json!({"c": c, "ambition": "love"})).unwrap_err().contains("not again before"));
    // the road
    order(&mut st, "road", json!({"c": c})).unwrap();
    assert!(st.chars[c].hero);
    order(&mut st, "deed", json!({"c": c, "deed": "train"})).unwrap();
    assert_eq!(st.hands[&c].deed, Some(DEEDS.iter().position(|d| *d == "train").unwrap() as u8));
    // a line in their journal
    order(&mut st, "journal", json!({"c": c, "text": "  The   road is long.\n"})).unwrap();
    assert_eq!(st.chars[c].journal.last().unwrap().2, "The road is long.");
    order(&mut st, "release", json!({"c": c})).unwrap();
    assert!(!st.hands.contains_key(&c));
}

#[test]
fn a_played_ruler_makes_war_and_offers_peace_under_the_rules_checks() {
    // find, over a few seeds, a played ruler with a cause for war on a neighbour
    for seed in 1..12u64 {
        let mut st = world(seed, 120);
        let rulers: Vec<(usize, usize)> = (0..st.realms.len()).filter(|&k| st.active(k)).map(|k| (st.realms[k].ruler, k)).filter(|&(r, _)| st.realm_ruled_by(r).is_some()).collect();
        for (r, k) in rulers {
            order(&mut st, "take", json!({"c": r, "seat": "Tester"})).unwrap();
            let v = st.hand_view(r);
            let target = v["ruler_view"]["neighbours"].as_array().unwrap().iter().find(|n| !n["cause_for_war"].is_null()).and_then(|n| n["id"].as_u64());
            let refused = v["ruler_view"]["neighbours"].as_array().unwrap().iter().find(|n| n["cause_for_war"].is_null()).and_then(|n| n["id"].as_u64());
            if let Some(o) = refused {
                let wars = st.wars.len();
                assert!(order(&mut st, "war", json!({"c": r, "on": o})).is_err(), "a war with no cause was declared");
                assert_eq!(st.wars.len(), wars);
            }
            let Some(o) = target else { order(&mut st, "release", json!({"c": r})).unwrap(); continue };
            let o = o as usize;
            order(&mut st, "war", json!({"c": r, "on": o})).unwrap();
            assert!(st.war[k][o] && st.wars.iter().any(|w| w.attacker == k && w.defender == o), "the war was not declared");
            // a fresh war: the foe has lost nothing and is not weary, so peace turns on the score and its doctrine
            match order(&mut st, "peace", json!({"c": r, "with": o})) {
                Ok(_) => assert!(!st.war[k][o], "peace was taken but the war goes on"),
                Err(e) => { assert!(e.contains("refuses"), "{e}"); assert!(st.war[k][o]); }
            }
            st.run_years(2);
            return;
        }
    }
    panic!("no ruler in eleven worlds had a cause for war on anyone");
}

/// The whole world, as the snapshot writes it.
fn bytes(st: &State) -> Vec<u8> { st.to_snapshot("") }

#[test]
fn the_same_orders_grow_the_same_world_and_a_snapshot_keeps_the_hands() {
    let run = |st: &mut State| -> Vec<String> {
        let mut said = vec![];
        let h = a_hero(st).unwrap();
        let (r, _) = a_ruler(st).unwrap();
        said.push(format!("{:?}", order(st, "take", json!({"c": h, "seat": "A"}))));
        said.push(format!("{:?}", order(st, "deed", json!({"c": h, "deed": "hunt"}))));
        said.push(format!("{:?}", order(st, "take", json!({"c": r, "seat": "B"}))));
        said.push(format!("{:?}", order(st, "policy", json!({"c": r, "question": "relief", "lean": 1.0}))));
        said.push(format!("{:?}", order(st, "policy", json!({"c": r, "question": "peace", "lean": -0.5}))));
        st.run_years(10);
        said.push(format!("{:?}", order(st, "deed", json!({"c": h, "deed": "guard"}))));
        st.run_years(10);
        said
    };
    let mut a = world(11, 50);
    let mut b = world(11, 50);
    let (sa, sb) = (run(&mut a), run(&mut b));
    assert_eq!(sa, sb, "the same orders said different things");
    assert_eq!(bytes(&a), bytes(&b), "the same orders grew different worlds");
    assert!(!a.hands.is_empty());
    // the hands go into the snapshot and come out of it, and the world read back runs on as the one never closed
    let (mut c, _) = State::from_snapshot(&a.to_snapshot("t")).unwrap();
    assert_eq!(c.hands, a.hands);
    a.run_years(5);
    c.run_years(5);
    assert_eq!(bytes(&a), bytes(&c), "a played world read back from its snapshot ran on differently");
}

#[test]
fn a_view_tells_a_played_person_their_choices() {
    let mut st = world(5, 60);
    let h = a_hero(&st).unwrap();
    order(&mut st, "take", json!({"c": h, "seat": "Viewer"})).unwrap();
    let v = st.hand_view(h);
    assert_eq!(v["id"], json!(h));
    assert_eq!(v["hero"], json!(true));
    assert_eq!(v["options"]["deed"].as_array().unwrap().len(), DEEDS.len());
    assert_eq!(v["hero_view"]["guild_advice"].as_array().unwrap().len(), DEEDS.len());
    assert_eq!(v["orders"]["seat"], json!("Viewer"));
    // the view changes nothing
    let before = bytes(&st);
    let _ = st.hand_view(h);
    if let Some((r, _)) = a_ruler(&st) { let _ = st.hand_view(r); }
    assert_eq!(before, bytes(&st), "reading a view moved the world");
}

/// A person designed with their classes keeps them: a mage of a hundred levels is a mage, and reaches the tenth tier.
#[test]
fn a_designed_mage_keeps_their_classes_and_reaches_the_tenth_tier() {
    let mut st = world(5, 60);
    let k = (0..st.realms.len()).find(|&k| st.active(k)).unwrap();
    let a = args(json!({"name": "Ithriel", "people": 1, "female": true, "age": 150, "realm": k, "cls": "Wizard", "level": 100, "talent": 10,
                        "genetic": ["abyssblood", "starblood"], "classes": [["Wizard", 64], ["Archmage", 36]]}));
    let c: usize = st.god_act("create_character", &a).unwrap().parse().unwrap();
    let names: Vec<(&str, u32)> = st.chars[c].classes.iter().map(|&(k, l)| (_core::tables::CLASSES[k].name, l)).collect();
    assert_eq!(names, vec![("Wizard", 64), ("Archmage", 36)]);
    assert_eq!(st.tier(&st.chars[c]), 10);
    // levels that do not add up, or a class that does not exist, are refused before anyone is made
    let people = st.chars.len();
    for bad in [json!([["Wizard", 50]]), json!([["Sorcerer", 100]]), json!([["Wizard", 100], ["Archmage", 0]])] {
        let mut b = a.clone();
        b.insert("classes".into(), bad.clone());
        assert!(st.god_act("create_character", &b).is_err(), "{bad} was taken");
    }
    assert_eq!(st.chars.len(), people, "a refused design made someone");
    st.run_years(2);
}
