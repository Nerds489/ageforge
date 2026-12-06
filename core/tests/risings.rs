//! A rising is of its town and its day (rules 8): its host goes home when the town's rising is over or the town has
//! fallen, and no one is hanged for it. Before rules 8 a rising with no seat to march on stood in the field for ever.

use _core::engine::seed_state;
use _core::state::State;
use _core::people::NONE;

fn world() -> State {
    let (s, i) = seed_state(3);
    let mut st = State::new_world(120, 68, s, i);
    st.run_years(40);
    st
}

/// A town of a standing realm with a ruler, and a living grown man or woman of that realm who is not its ruler, to
/// lead the rising.
fn town_and_leader(st: &State) -> (usize, usize, usize) {
    for t in 0..st.towns.len() {
        let s = &st.towns[t];
        if !s.alive || s.realm == NONE { continue; }
        let k = s.realm;
        if st.realms[k].extinct || st.realms[k].ruler == NONE { continue; }
        let r = st.realms[k].ruler;
        if let Some(c) = st.chars.iter().find(|c| c.alive && c.realm == k && c.id != r) { return (k, t, c.id); }
    }
    panic!("no town of a standing realm with someone to lead a rising in it");
}

/// Raises a rising in town `t` of realm `k` led by `leader`, as `populace::rise` does, and gives back its host's id.
fn raise(st: &mut State, k: usize, t: usize, leader: usize) -> usize {
    st.towns[t].rising = Some(st.year);
    st.raise_rebels(k, t, leader, "bread");
    st.armies.iter().rev().find(|a| a.rebel && a.home == t).expect("the rising takes the field").id
}

/// Whether the crown put this person to death: a crushed rising's leader is hanged by its ruler (`war.rs`
/// `armies_year`), and a plotter or a captive is executed. A leader may still fall in a fight his host was in before
/// it went home, which is no hanging, so the tests ask how a leader died and not whether he lives.
fn put_to_death(st: &State, c: usize) -> bool {
    st.chars[c].cause.as_deref().is_some_and(|why| why.starts_with("was hanged") || why.starts_with("was executed"))
}

fn disbanded(st: &State, from: usize) -> bool { st.log[from..].iter().any(|(_, _, text)| text.contains("disbands")) }

#[test]
fn a_rising_goes_home_when_its_day_is_over_and_no_one_is_hanged() {
    let mut st = world();
    let (k, t, leader) = town_and_leader(&st);
    let id = raise(&mut st, k, t, leader);
    st.towns[t].rising = None; // thirty years on, `moods_year` ends it
    let from = st.log.len();
    st.armies_year();
    assert!(!st.armies.iter().any(|a| a.id == id), "the host of a rising that is over stays in the field");
    assert!(!put_to_death(&st, leader), "the leader of a rising that went home {}", st.chars[leader].cause.as_deref().unwrap_or(""));
    assert!(disbanded(&st, from), "the chronicle does not say the rising disbanded");
}

#[test]
fn a_rising_whose_town_has_fallen_scatters() {
    let mut st = world();
    let (k, t, leader) = town_and_leader(&st);
    let id = raise(&mut st, k, t, leader);
    st.towns[t].alive = false;
    let from = st.log.len();
    st.armies_year();
    assert!(!st.armies.iter().any(|a| a.id == id), "the host of a fallen town stays in the field");
    assert!(!put_to_death(&st, leader), "the leader of a scattered rising {}", st.chars[leader].cause.as_deref().unwrap_or(""));
    assert!(st.log[from..].iter().any(|(_, _, text)| text.contains("its town is gone")), "the chronicle does not say why it scattered");
}

#[test]
fn a_rising_whose_day_is_not_over_does_not_disband() {
    let mut st = world();
    let (k, t, leader) = town_and_leader(&st);
    raise(&mut st, k, t, leader);
    let from = st.log.len();
    st.armies_year();
    // it may win, lose or still be marching; it does not simply go home while its town still rises
    assert!(!disbanded(&st, from), "a rising went home while its town still rose");
}
