//! What a world forgets: anything held is kept however old, and nothing else keeps a thing alive.
use _core::engine::seed_state;
use _core::state::State;
use std::collections::HashSet;

/// What is held anywhere in the world: by a person, a realm's market or treasury, a ruin's loot, a monster, a cycle's
/// relic or blade, or a curse.
fn held(st: &State) -> HashSet<usize> {
    let mut h: HashSet<usize> = HashSet::new();
    for c in st.chars.iter() { h.extend(c.items.iter().copied()); }
    for k in st.realms.iter() { h.extend(k.market.iter().chain(&k.treasury).copied()); }
    for r in st.ruins.iter() { h.extend(r.loot.iter().copied()); }
    for m in st.monsters.iter() { h.extend(m.items.iter().copied()); }
    for cy in st.cycles.iter() { h.insert(cy.relic); h.insert(cy.blade); }
    for cu in st.curses.iter() { h.insert(cu.item); }
    h
}

/// `Realm.made` is the metals a realm's smiths forged, by index into the metals table (0 to 6), not items. Before 0.27.1
/// the forgetting read it as item ids, so the world's first seven things were kept forever whenever a realm
/// had forged those metals. Here every realm has just forged every metal, and the world forgets with a 40-year window:
/// every thing older than the window that nothing holds is gone, the first seven among them.
#[test]
fn a_realms_forged_metals_keep_no_thing_alive() {
    let (s, i) = seed_state(1);
    let mut st = State::new_world(120, 68, s, i);
    st.memory_years = 0;
    st.run_years(200);
    assert_eq!(st.year % 25, 0, "the forgetting runs on the quarter-century");
    let first: Vec<usize> = (0..7).filter(|&i| st.items.has(i)).collect();
    assert!(!first.is_empty(), "the world kept none of its first things to test with");
    st.memory_years = 40;
    for k in st.realms.iter_mut() { k.made = (0..7).collect(); }
    st.forget_year();
    let (before, h) = (st.year - st.memory_years, held(&st));
    let stale: Vec<usize> = st.items.ids().filter(|&i| st.items[i].year < before && !h.contains(&i)).collect();
    assert!(stale.is_empty(), "things older than the window that nothing holds were kept: {stale:?}");
    assert!(first.iter().all(|&i| !st.items.has(i) || h.contains(&i)), "one of the first seven things was kept with nothing holding it");
    st.check_invariants().unwrap();
}
