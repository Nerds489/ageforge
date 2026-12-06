//! A world written whole and read back: the snapshot is the world, bit for bit, and a world opened from one grows on
//! exactly as the world that was never closed.

use _core::engine::seed_state;
use _core::snapshot::{layout_hash, peek, SNAPSHOT_FORMAT};
use _core::state::State;
use serde_json::json;

fn found(seed: u64, w: usize, h: usize) -> State {
    let (s, i) = seed_state(seed);
    State::new_world(w, h, s, i)
}

/// The layout of the snapshot for `SNAPSHOT_FORMAT`: the hash of the lists at the foot of `snapshot.rs`. A list
/// changed without a new format number fails here, because snapshots already on players' disks would be read with
/// the wrong lists. When the layout changes on purpose: raise `SNAPSHOT_FORMAT`, mark each new field
/// `(since N = default)`, and store the new hash (printed on failure) here with it.
const LAYOUT: (u32, u64) = (13, 13540241885792727979);

#[test]
fn the_format_number_names_the_layout() {
    assert_eq!((SNAPSHOT_FORMAT, layout_hash()), LAYOUT, "the snapshot's lists changed: raise SNAPSHOT_FORMAT, mark new fields `since`, and store this pair");
}

/// The proof the snapshot rests on. A world is run to a year, written, read back, and both the world that was never
/// closed and the one read back are run on, with acts of the gods on the way. They must be the same world in every
/// field: their snapshots are compared byte for byte, which covers all of `State`, and the two generators are
/// compared by name. The straight run, never written at all, must be that world too.
#[test]
fn a_world_reopened_from_a_snapshot_runs_on_bit_for_bit() {
    for (seed, w, h, first, then) in [(3u64, 120usize, 68usize, 40i64, 40i64), (7, 120, 68, 90, 60), (11, 96, 54, 150, 50), (6, 60, 30, 30, 30),
                                      (1, 16, 16, 25, 25), (5, 240, 135, 30, 20), (2, 120, 68, 0, 30)] {
        let mut kept = found(seed, w, h);
        kept.run_years(first);
        let bytes = kept.to_snapshot("the tag");
        let (mut back, head) = State::from_snapshot(&bytes).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        assert_eq!((head.year, head.rules, head.format, head.tag.as_str()), (first, _core::RULES_VERSION, SNAPSHOT_FORMAT, "the tag"));
        assert_eq!(peek(&bytes).unwrap(), head);
        // read back, it is the world that was written: the same bytes again, and the same generators
        assert!(back.to_snapshot("the tag") == bytes, "seed {seed}: the world read back is not the world written");
        assert_eq!((back.rng.state, back.rng.inc, back.mind_rng.state, back.mind_rng.inc), (kept.rng.state, kept.rng.inc, kept.mind_rng.state, kept.mind_rng.inc));
        // both run on, the gods acting on both alike
        let mut straight = found(seed, w, h);
        straight.run_years(first);
        for st in [&mut kept, &mut back, &mut straight] {
            st.run_years(then / 2);
            if let Some(k) = (0..st.realms.len()).find(|&k| !st.realms[k].extinct) {
                let a = json!({"kid": k, "amount": 500.0});
                let _ = st.god_act("grant_gold", a.as_object().unwrap());
                let a = json!({"kid": k, "mult": 1.4, "years": 5});
                let _ = st.god_act("set_harvest", a.as_object().unwrap());
            }
            st.run_years(then - then / 2);
        }
        assert_eq!((back.rng.state, back.mind_rng.state), (kept.rng.state, kept.mind_rng.state), "seed {seed}: the generators parted");
        assert_eq!(back.log, kept.log, "seed {seed}: the chronicles parted");
        assert!(back.to_snapshot("") == kept.to_snapshot(""), "seed {seed} at {w} x {h}: reopened at year {first} and run {then} more, it is not the world that was never closed");
        assert!(straight.to_snapshot("") == kept.to_snapshot(""), "seed {seed}: writing a snapshot changed the world it was taken of");
        assert!(back.check_invariants().is_ok());
    }
}

/// A snapshot taken of a reopened world, reopened again: a world may pass through any number of saves.
#[test]
fn a_world_may_be_saved_and_reopened_many_times() {
    let mut straight = found(9, 120, 68);
    straight.run_years(60);
    let mut st = found(9, 120, 68);
    for _ in 0..6 {
        st.run_years(10);
        st = State::from_snapshot(&st.to_snapshot("")).unwrap().0;
    }
    assert!(st.to_snapshot("") == straight.to_snapshot(""));
}

/// Damage is found before a world is built from it: a cut file, a flipped bit anywhere, bytes that are no snapshot.
#[test]
fn a_damaged_snapshot_is_refused() {
    let mut st = found(3, 96, 54);
    st.run_years(12);
    let bytes = st.to_snapshot("t");
    assert!(State::from_snapshot(&bytes).is_ok());
    assert!(State::from_snapshot(b"not a snapshot at all, only words").is_err());
    assert!(State::from_snapshot(&[]).is_err());
    for cut in [0, 7, 15, 16, 40, bytes.len() / 2, bytes.len() - 1] { assert!(State::from_snapshot(&bytes[..cut]).is_err(), "a snapshot cut at {cut} was read"); }
    for at in [0, 9, 16, 17, 30, 200, bytes.len() / 3, bytes.len() / 2, bytes.len() - 1] {
        let mut b = bytes.clone();
        b[at] ^= 0x10;
        assert!(State::from_snapshot(&b).is_err(), "a snapshot with byte {at} changed was read");
    }
    let mut longer = bytes.clone();
    longer.push(0);
    assert!(State::from_snapshot(&longer).is_err());
}

/// A world that forgets is still one world. With a memory of 40 years, a world of 150 has let go of people, things
/// and chronicle entries, and counts them; written and read back it is the same world, and it runs on bit for bit
/// beside the one that was never closed. (A world's memory is 1,000 years; a short one here so the test is quick.)
#[test]
fn a_world_that_forgets_reopens_and_runs_on_bit_for_bit() {
    let mut kept = found(4, 120, 68);
    kept.memory_years = 40;
    kept.run_years(150);
    let gone = kept.forgotten.clone();
    assert!(gone.people > 0 && gone.things > 0 && gone.entries > 0, "nothing was forgotten: {gone:?}");
    assert_eq!(kept.chars.count() as u64 + gone.people, kept.chars.len() as u64, "the roll of the people does not add up");
    assert_eq!(kept.items.count() as u64 + gone.things, kept.items.len() as u64, "the roll of things does not add up");
    assert!(kept.log.first().is_some_and(|e| e.0 >= 150 - 40 - 25), "the chronicle reaches back past its window");
    assert!(kept.living.iter().all(|&c| kept.chars.has(c)), "someone living was forgotten");
    assert!(kept.chars.iter().all(|c| c.alive || c.died.is_some()), "someone kept is neither living nor dead");
    let entries = kept.metrics().numbers.iter().find(|n| n.0 == "chronicle_entries").unwrap().1;
    assert_eq!(entries as u64, kept.log.len() as u64 + gone.entries, "the count of entries lost the forgotten");
    let bytes = kept.to_snapshot("");
    let (mut back, _) = State::from_snapshot(&bytes).unwrap();
    assert!(back.to_snapshot("") == bytes, "the world read back is not the world written");
    for st in [&mut kept, &mut back] { st.run_years(60); }
    assert!(back.forgotten.people > gone.people);
    assert_eq!(back.log, kept.log, "the chronicles parted");
    assert!(back.to_snapshot("") == kept.to_snapshot(""), "reopened, a world that forgets is not the world that was never closed");
    if let Err(e) = kept.check_invariants() { panic!("{e}"); }
    // the houses, beasts and ruins long gone leave their rolls too, and the rolls still count them
    for (what, held, ever) in [("houses", kept.houses.count(), kept.houses.len()), ("beasts", kept.monsters.count(), kept.monsters.len()), ("ruins", kept.ruins.count(), kept.ruins.len())] {
        assert!(held < ever, "no {what} were forgotten: {held} of {ever} are kept");
    }
    assert!(kept.beasts.iter().all(|&m| kept.monsters.has(m)), "a beast on the list of the living was forgotten");
    assert!(kept.chars.iter().all(|c| c.house == _core::people::NONE || kept.houses.has(c.house)), "someone remembered is of a house that was forgotten");
    assert!(kept.realms.iter().filter(|k| !k.extinct).all(|k| kept.houses.has(k.house)), "a standing realm's house was forgotten");
}
