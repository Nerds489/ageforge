//! An occupation lasts while there is someone to hold it (rules 9): a town is free of a realm that has ended and of
//! one that has become its own; a peace still ends the rest.

use _core::engine::seed_state;
use _core::people::NONE;
use _core::state::State;

fn world() -> State {
    let (s, i) = seed_state(3);
    let mut st = State::new_world(120, 68, s, i);
    st.run_years(40);
    st
}

/// Two towns of standing realms, of two different realms.
fn two_towns(st: &State) -> (usize, usize) {
    let standing = |t: usize| { let s = &st.towns[t]; s.alive && s.realm != NONE && !st.realms[s.realm].extinct };
    let a = (0..st.towns.len()).find(|&t| standing(t)).expect("a town of a standing realm");
    let b = (0..st.towns.len()).find(|&t| standing(t) && st.towns[t].realm != st.towns[a].realm).expect("a town of another standing realm");
    (a, b)
}

#[test]
fn a_town_is_free_of_a_realm_that_has_ended() {
    let mut st = world();
    let (t, other) = two_towns(&st);
    let k = st.towns[other].realm;
    st.towns[t].occupied_by = k;
    st.realms[k].extinct = true;
    st.lift_occupations();
    assert_eq!(st.towns[t].occupied_by, NONE, "a town stayed occupied by a realm that has ended");
}

#[test]
fn a_town_is_free_of_a_realm_that_has_become_its_own() {
    let mut st = world();
    let (t, _) = two_towns(&st);
    st.towns[t].occupied_by = st.towns[t].realm;
    st.lift_occupations();
    assert_eq!(st.towns[t].occupied_by, NONE, "a town stayed occupied by its own realm");
}

#[test]
fn an_occupation_by_a_standing_realm_stands() {
    let mut st = world();
    let (t, other) = two_towns(&st);
    let k = st.towns[other].realm;
    st.towns[t].occupied_by = k;
    st.lift_occupations();
    assert_eq!(st.towns[t].occupied_by, k, "an occupation by a standing realm was lifted without a peace");
}
