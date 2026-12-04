//! A clash where both sides bring fewer than thirty men is a skirmish (rules 11): fought and counted as a battle, but
//! told as a skirmish and never remembered as "the Battle of". A host that took the field is never told as no men.

use _core::engine::seed_state;
use _core::state::State;
use _core::war::{clash_name, is_skirmish, SKIRMISH};

/// The two head counts of a battle or skirmish line, "(1 man)" or "(1,234 men)" and then "(n)".
fn counts(text: &str) -> (i64, i64) {
    let mut out = vec![];
    for part in text.split('(').skip(1) {
        let inner = part.split(')').next().unwrap_or("");
        let digits = inner.trim_end_matches(" men").trim_end_matches(" man").replace(',', "");
        if let Ok(n) = digits.parse::<i64>() { out.push(n); }
        if out.len() == 2 { break; }
    }
    assert_eq!(out.len(), 2, "no two head counts in: {text}");
    (out[0], out[1])
}

#[test]
fn small_clashes_are_told_as_skirmishes_and_large_ones_as_battles() {
    let (s, i) = seed_state(2);
    let mut st = State::new_world(240, 135, s, i);
    st.run_years(120);
    let (mut skirmishes, mut battles) = (0, 0);
    for (y, _, text) in &st.log {
        let plain = text.trim_start_matches("**");
        let skirmish = plain.starts_with("A skirmish ");
        if !skirmish && !(plain.starts_with("The Battle of ") && plain.contains(") breaks ")) { continue; }
        let (w, l) = counts(plain);
        assert!(w >= 1 && l >= 1, "year {y}: a host told as no men: {text}");
        assert_eq!(skirmish, is_skirmish(w, l), "year {y}: {} told as the wrong kind of clash: {text}", if skirmish { "a battle" } else { "a skirmish" });
        if skirmish {
            assert!(plain.contains(") drives off ") && !text.starts_with("**"), "year {y}: a skirmish told large: {text}");
            skirmishes += 1;
        } else {
            battles += 1;
        }
    }
    assert!(skirmishes > 0 && battles > 0, "the world fought {battles} battles and {skirmishes} skirmishes; it needs both to test");
    // what the world keeps of its clashes names them the same way
    for b in &st.battles_fought {
        assert!(b.4 >= 1 && b.5 >= 1, "year {}: a clash kept with no men on a side", b.0);
        let name = clash_name(&b.1, b.4, b.5);
        assert_eq!(name.starts_with("the skirmish at "), b.4 < SKIRMISH && b.5 < SKIRMISH, "year {}: {name}", b.0);
    }
}
