//! Deaths and the strong (`fates`): when the powerful mean someone dead, the victim's strength against the force sent
//! decides it, and the victim's answer (submit, flee, fight) shapes how. A played person plots only by choice.

use _core::engine::seed_state;
use _core::fates::{odds, Fate};
use _core::state::State;
use serde_json::{json, Map, Value};

fn world(seed: u64, years: i64) -> State {
    let (s, i) = seed_state(seed);
    let mut st = State::new_world(120, 68, s, i);
    st.run_years(years);
    st
}

fn args(v: Value) -> Map<String, Value> { v.as_object().unwrap().clone() }

/// A realm that stands, with a ruler.
fn a_realm(st: &State) -> usize { (0..st.realms.len()).find(|&k| st.active(k) && st.capital_of(k) != _core::people::NONE).unwrap() }

/// The archmage of the tenth circle, set down in realm `k` and played.
fn archmage(st: &mut State, k: usize) -> usize {
    let a = args(json!({"name": "Ithriel", "people": 1, "female": true, "age": 150, "realm": k, "cls": "Wizard", "level": 100, "talent": 10,
                        "genetic": ["abyssblood", "starblood"], "personality": ["ambitious", "patient", "arrogant"], "classes": [["Wizard", 64], ["Archmage", 36]]}));
    let c: usize = st.god_act("create_character", &a).unwrap().parse().unwrap();
    st.order_act("take", &args(json!({"c": c, "seat": "Tester"}))).unwrap();
    c
}

#[test]
fn the_strong_come_through_and_the_weak_do_not() {
    let mut st = world(9, 60);
    let k = a_realm(&st);
    let c = archmage(&mut st, k);
    let force = st.crown_force(k);
    assert!(st.cr(&st.chars[c], true) > 50.0 * force, "the archmage is not far above a crown's force");
    // she fights: at fifty times the force or more the odds are 2,500 to 1 or better, and in two hundred comings she is
    // taken at most once or twice
    assert!(odds(st.cr(&st.chars[c], true), force) > 0.9995);
    st.order_act("stance", &args(json!({"c": c, "stance": "fight"}))).unwrap();
    let taken = (0..200).filter(|_| st.come_for(c, k, false) == Fate::Dies).count();
    assert!(taken <= 2, "the archmage was taken {taken} times in 200");
    // a blow in the dark from a strong assassin (600, twelve times that with surprise) lands about one time in 300
    let landed = (0..200).filter(|_| !st.attempt_on(c, 600.0, "")).count();
    assert!(landed <= 4, "an assassin's blow landed on the archmage {landed} times in 200");
    assert!(st.peril(c, 0.5) < 1e-4, "the archmage falls in battle too easily");
    // an ordinary grown person of the realm, who submits by nature or not, is nearly always taken
    let y = st.year;
    let weak = st.living.iter().copied().find(|&p| st.chars[p].alive && st.chars[p].adult(y) && st.chars[p].realm == k && p != c
        && st.cr(&st.chars[p], true) < force / 4.0).expect("no ordinary person in the realm");
    let mut lived = 0;
    for _ in 0..400 { if st.come_for(weak, k, false) != Fate::Dies { lived += 1; if !st.chars[weak].alive || st.chars[weak].realm != k { break; } } }
    assert!(lived < 40, "an ordinary person came through {lived} times in 400");
}

#[test]
fn one_who_flees_goes_into_exile_and_gives_up_their_place() {
    let mut st = world(9, 60);
    let k = a_realm(&st);
    let c = archmage(&mut st, k);
    st.order_act("stance", &args(json!({"c": c, "stance": "flee"}))).unwrap();
    st.realms[k].council[3] = c;
    match st.come_for(c, k, false) {
        Fate::Fled(to) => {
            assert_ne!(to, k);
            assert_eq!(st.chars[c].realm, to);
            assert!(!st.realms[k].council.contains(&c), "the exile kept a seat at court");
            assert!(st.chars[c].duchies.is_empty() && st.chars[c].lordships.is_empty());
        }
        f => panic!("the archmage did not get away: {f:?}"),
    }
    // and one who submits goes to the block, however strong
    st.order_act("stance", &args(json!({"c": c, "stance": "submit"}))).unwrap();
    assert_eq!(st.come_for(c, st.chars[c].realm, false), Fate::Dies);
    st.run_years(2);
}

#[test]
fn a_played_person_plots_only_by_choice() {
    // famous, ambitious and at court: by nature a plotter every year; played, never unless they choose
    let mut st = world(4, 40);
    let k = a_realm(&st);
    let c = archmage(&mut st, k);
    st.chars[c].renown = 2_000.0;
    st.run_years(120);
    let name = st.chars[c].name.clone();
    let plotted = st.log.iter().any(|(_, _, t)| t.contains(&format!("uncovers a plot by {name}")));
    assert!(!plotted, "a played person who never chose to plot was found plotting");
    assert!(st.chars[c].cause.as_deref().is_none_or(|w| !w.contains("plotting")), "a played person was executed for a plot they never made");
    // the choice is theirs
    if st.chars[c].alive {
        st.order_act("plot", &args(json!({"c": c, "on": true}))).unwrap();
        assert!(st.hands[&c].plot);
    }
}

#[test]
fn the_odds_are_the_strength_ratio() {
    assert!((odds(500.0, 500.0) - 0.5).abs() < 1e-12);
    assert!(odds(50.0, 500.0) < 0.011);
    assert!(odds(50_000.0, 500.0) > 0.9999);
}

/// A spymaster does not uncover their own plot: until rules 28 a famous, ambitious spymaster could (Ithriel did, twice:
/// spared in 223, executed in 247). They may still plot, and murder, like anyone.
#[test]
fn no_spymaster_uncovers_their_own_plot() {
    for seed in 1..=3u64 {
        let st = world(seed, 200);
        for (y, _, t) in &st.log {
            if let Some((spy, rest)) = t.split_once(", spymaster of ") {
                if let Some((_, by)) = rest.split_once("uncovers a plot by ") {
                    assert_ne!(by.trim_end_matches('.'), spy, "year {y} of seed {seed}: {t}");
                }
            }
        }
    }
}

/// A played person is told the seats they hold at a court.
#[test]
fn a_played_person_is_told_their_council_seat() {
    let mut st = world(9, 60);
    let k = a_realm(&st);
    let c = archmage(&mut st, k);
    st.realms[k].council[2] = c;
    let v = st.hand_view(c);
    let now: Vec<&str> = v["offices"]["now"].as_array().unwrap().iter().filter_map(|x| x.as_str()).collect();
    assert_eq!(now, vec![format!("spymaster of {}", st.realms[k].name).as_str()]);
}
