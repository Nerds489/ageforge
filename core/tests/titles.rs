//! A ruler is styled by the realm they rule (rules 22): its rank, its government and its people, in the ruler's own
//! sex. Until rules 22 the title came from the ruler's people alone, so the books printed "King of the Duchy of
//! Halhaven" and "Warchief of the Duchy of Halwick".

use _core::engine::seed_state;
use _core::state::State;
use _core::tables::{RULER_TITLE_F, RULER_TITLE_M};
use _core::titles::{ruler_title, style_for};

const RANKS: [&str; 6] = ["tribe", "chiefdom", "duchy", "kingdom", "empire", "hegemony"];
const GOVS: [&str; 6] = ["tribal", "clan", "feudal", "administrative", "republic", "theocracy"];

/// What a realm's name calls its ruler (male, female), read off the name the way a reader reads it. The order
/// matters: "the Great Horde of" before "the Horde of", "the Warband of" (a duchy) before "the X Warband" (a tribe).
fn expected(name: &str) -> Option<&'static [&'static str]> {
    const BEFORE: [(&str, &[&str]); 20] = [
        ("the Dominion of ", &["Dark Lord", "Dark Lady"]),
        ("the Great Empire of ", &["Emperor", "Empress", "Elf-Emperor", "Elf-Empress", "Under-Emperor", "Under-Empress", "Overlord"]),
        ("the Hegemony of ", &["Hegemon"]),
        ("the Republic of ", &["Consul"]),
        ("the Free Commune of ", &["Consul"]),
        ("the Holy See of ", &["Pontiff"]),
        ("the Chiefdom of ", &["Chief"]),
        ("the Kin of ", &["Elder"]),
        ("the Warband of ", &["Warlord"]),
        ("the Duchy of ", &["Duke", "Duchess"]),
        ("the Elven March of ", &["Marchlord", "Marchlady"]),
        ("the Hold of ", &["Thane"]),
        ("the Kingdom of ", &["King", "Queen"]),
        ("the Sylvan Court of ", &["Elf-King", "Elf-Queen"]),
        ("the Under-Throne of ", &["Under-King", "Under-Queen"]),
        ("the Great Horde of ", &["Overlord"]),
        ("the Horde of ", &["Warchief"]),
        ("the Empire of ", &["Emperor", "Empress"]),
        ("the High Court of ", &["Elf-Emperor", "Elf-Empress"]),
        ("the Deep Empire of ", &["Under-Emperor", "Under-Empress"]),
    ];
    const AFTER: [(&str, &[&str]); 3] = [(" Tribe", &["Chieftain", "Chieftainess"]), (" Clans", &["Clan-Father", "Clan-Mother"]), (" Warband", &["Chieftain"])];
    let n = name.strip_prefix("The ").map(|r| format!("the {r}")).unwrap_or_else(|| name.to_string());
    BEFORE.iter().find(|(p, _)| n.starts_with(p)).or_else(|| AFTER.iter().find(|(s, _)| n.ends_with(s))).map(|x| x.1)
}

#[test]
fn every_rank_and_people_has_a_title_that_fits_its_realm() {
    for people in 0..4 {
        for gov in GOVS {
            let mut seen = vec![];
            for rank in RANKS {
                let name = style_for(people, gov, rank, "Halhaven");
                let ok = expected(&name).unwrap_or_else(|| panic!("no title is known for {name}"));
                let (m, f) = (ruler_title(people, gov, rank, false), ruler_title(people, gov, rank, true));
                assert!(ok.contains(&m) && ok.contains(&f), "people {people}, {gov} {rank}: {m}/{f} of {name}");
                if !matches!(gov, "republic" | "theocracy") { seen.push(m); }
            }
            // a rise in rank always changes a monarch's title
            let mut d = seen.clone();
            d.sort();
            d.dedup();
            assert_eq!(d.len(), seen.len(), "people {people}, {gov}: two ranks share a title: {seen:?}");
        }
        // the kingdom row is the old table: each people's own voice is kept
        assert_eq!(ruler_title(people, "feudal", "kingdom", false), RULER_TITLE_M[people]);
        assert_eq!(ruler_title(people, "feudal", "kingdom", true), RULER_TITLE_F[people]);
    }
    // the feminine forms where a people has them
    assert_eq!((ruler_title(0, "feudal", "duchy", true), ruler_title(0, "feudal", "empire", true), ruler_title(0, "tribal", "tribe", true)),
               ("Duchess", "Empress", "Chieftainess"));
    assert_eq!((ruler_title(1, "feudal", "duchy", true), ruler_title(2, "clan", "tribe", true), ruler_title(3, "clan", "empire", true)),
               ("Marchlady", "Clan-Mother", "Overlord"));
}

/// A rise line names the ruler by the title held before it and tells the title after it: "Chief Garald I takes the
/// title of Duke: the Chiefdom of Halhaven becomes the Duchy of Halhaven.", and the ruler is styled by the new
/// title from then on.
#[test]
fn a_realm_that_rises_gives_its_ruler_the_new_title() {
    let mut rises = 0;
    for seed in 1..=4 {
        let (s, i) = seed_state(seed);
        let mut st = State::new_world(120, 68, s, i);
        for _ in 0..300 {
            let n = st.log.len();
            st.run_years(1);
            for (_, _, t) in &st.log[n.min(st.log.len())..] {
                let t = t.trim_matches('*');
                let Some((head, realms)) = t.split_once(": ") else { continue };
                let Some((old, new)) = realms.strip_suffix('.').and_then(|r| r.split_once(" becomes ").or_else(|| r.split_once(" become "))) else { continue };
                let Some(deed) = ["unites the clans", "takes the title of", "raises the realm", "is crowned and anointed", "proclaims an empire"]
                    .iter().find(|d| head.contains(*d)) else { continue };
                let (old_ok, new_ok) = (expected(old).unwrap_or_else(|| panic!("{old}")), expected(new).unwrap_or_else(|| panic!("{new}")));
                assert!(old_ok.iter().any(|x| head.starts_with(&format!("{x} "))), "seed {seed}: the ruler is not named by the old title: {t}");
                // a republic or a see keeps its title as it rises, and the line keeps its old words
                let after = &head[head.find(deed).unwrap() + deed.len()..];
                assert!(old_ok == new_ok || new_ok.iter().any(|x| after.ends_with(&format!(" {x}"))), "seed {seed}: the line does not name the new title: {t}");
                rises += 1;
            }
            // every reigning ruler is styled by the realm they rule
            for k in st.realms.iter().filter(|k| !k.extinct && k.ruler < st.chars.len()) {
                let c = &st.chars[k.ruler];
                if !c.ruled.is_some_and(|r| r.0 == k.id && r.2.is_none()) { continue; }
                let ok = expected(&k.name).unwrap_or_else(|| panic!("no title is known for {}", k.name));
                let t = st.title_of(k.ruler);
                assert!(ok.contains(&t), "seed {seed}, year {}: {t} {} rules {}", st.year, c.name, k.name);
                assert!(st.who(k.ruler).starts_with(&format!("{t} ")));
            }
        }
    }
    assert!(rises >= 4, "only {rises} rises in four worlds of 300 years");
}
