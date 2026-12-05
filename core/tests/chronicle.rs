//! The markets reach the chronicle (`criers.rs`): a price is told only with its cause and six a year at most, a town's
//! prices once in twenty years, a seat's dearth with its cause, a new source once, and the busy roads a war or a
//! blockade cuts in the war's or the battle's own entry; a merchant house rising, one a year at most, and a league's
//! rise, embargo and end; a legendary item bought abroad, one a year at most. What the markets tell changes nothing
//! but the chronicle.

use _core::criers::{DEARTHS_A_YEAR, NEW_A_YEAR, PRICES_A_YEAR, TOLD_EVERY};
use _core::engine::seed_state;
use _core::state::State;

fn world(seed: u64, w: usize, h: usize, years: i64, quiet: bool) -> State {
    let (s, i) = seed_state(seed);
    let mut st = State::new_world(w, h, s, i);
    st.trade.quiet = quiet;
    st.run_years(years);
    st
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Line { Dear, Cheap, Dearth, Source, Road, Sea, House, League, Lot }

/// What a chronicle entry is of the markets' lines, if it is one.
fn line(kind: &str, text: &str) -> Option<Line> {
    match kind {
        "trade" if text.starts_with("**") && text.contains(" in price in ") => Some(Line::Dear),
        "trade" if text.contains(" cheap in ") || text.contains(" for little in ") => Some(Line::Cheap),
        "trade" if text.starts_with("No ") && text.contains(" the court of ") => Some(Line::Dearth),
        "trade" if text.contains(" to the markets of ") || text.contains(" as far away as ") => Some(Line::Source),
        // a legendary item bought abroad (`cry_item_abroad`), in any of its three forms
        "trade" if text.starts_with("Merchants carry ") || text.contains(", forged in ") => Some(Line::Lot),
        "trade" if text.starts_with("**") && ["grows great on", "grows rich on", "is master of the"].iter().any(|w| text.contains(w)) => Some(Line::House),
        "trade" if text.starts_with("**") && [" bind themselves into ", " swear ", " is sworn at ", " shuts the harbours of ", " breaks apart:"].iter().any(|w| text.contains(w)) => Some(Line::League),
        "trade" => panic!("a line of the markets of no kind the test knows: {text}"),
        "war" if text.contains(" is cut") => Some(Line::Road),
        "sea" if text.contains(" by sea to ") => Some(Line::Sea),
        _ => None,
    }
}

/// The causes a rising price may be told with (`criers.rs` `why_dear`), each by words only it uses.
const CAUSES: [&str; 8] = [" lies before its walls.", " are blockaded.", " by the war with ", " of what comes into the harbour of ",
                           " is lost.", " no caravan moves on ", " off the roads.", " to spare."];

fn caused(text: &str) -> bool { CAUSES.iter().any(|c| text.contains(c)) || text.ends_with(" has fallen.") }

/// On real worlds: no year has more than six price lines, every price line names its cause, a town's prices are told
/// once in twenty years, the other lines keep their limits, and every kind of line is found (so none of this is
/// vacuous). Whether a world of this size trades by sea within 200 years turns on small things (seeds 1 and 4 do or
/// do not under a part in a billion more people in one town), so the third world is seed 2, whose busy sea lanes
/// begin in year 135 however it is nudged, and the sea's lines are found whichever way the first two fall.
#[test]
fn the_markets_tell_their_news_with_its_causes_and_no_more() {
    let mut found: Vec<Line> = vec![];
    for seed in [3, 1, 2] {
        let st = world(seed, 240, 135, 200, false);
        let mut per_year: std::collections::BTreeMap<(i64, u8), usize> = Default::default();
        let mut told: Vec<(String, i64)> = vec![];
        for ((y, minor, text), kind) in st.log.iter().zip(&st.log_kind) {
            let Some(l) = line(kind, text) else { continue };
            if !found.contains(&l) { found.push(l); }
            match l {
                Line::Dear => {
                    assert!(!minor, "a price that doubles is told small: {text}");
                    let why = text.split_once(".** ").map(|x| x.1).unwrap_or_else(|| panic!("a price that doubles with nothing after it: {text}"));
                    assert!(caused(why), "a price that doubles without its cause: {text}");
                }
                Line::Cheap => assert!(text.contains(" now that "), "a cheap price without its cause: {text}"),
                Line::Dearth => assert!(caused(text.split_once("; ").unwrap().1), "a dearth without its cause: {text}"),
                _ => {}
            }
            if matches!(l, Line::Dear | Line::Cheap) {
                let town = text.split(" in ").nth(if l == Line::Dear { 2 } else { 1 }).unwrap().split(['.', ' ']).next().unwrap().to_string();
                if let Some(&(_, before)) = told.iter().rev().find(|t| t.0 == town) {
                    assert!(y - before >= TOLD_EVERY, "the prices of {town} told in {before} and again in {y}");
                }
                told.push((town, *y));
            }
            let class = match l { Line::Dear | Line::Cheap => 0, Line::Dearth => 1, Line::Source => 2, Line::House => 4, Line::Lot => 5, _ => 3 };
            *per_year.entry((*y, class)).or_default() += 1;
        }
        for (&(y, class), &n) in &per_year {
            let most = match class { 0 => PRICES_A_YEAR, 1 => DEARTHS_A_YEAR, 2 => NEW_A_YEAR, 4 | 5 => 1, _ => usize::MAX };
            assert!(n <= most, "seed {seed}, year {y}: {n} lines of class {class}, over {most}");
        }
        // the markets' memory is bounded by the living towns and the years
        assert!(st.trade.markets.iter().all(|m| m.way.len() <= _core::goods::G), "a market remembers more ways than there are goods");
        assert!(st.trade.dearths.iter().all(|d| st.year - d.2 < 200 && (d.3 == 0 || st.year - d.3 < 30)), "a dearth is remembered past its time");
        assert!(st.trade.lanes.iter().all(|l| l.way.len() <= 2 * _core::trade::HOPS + 1), "a lane's way is longer than a way can be");
    }
    for l in [Line::Dear, Line::Cheap, Line::Dearth, Line::Source, Line::Road, Line::Sea] {
        assert!(found.contains(&l), "no line of {l:?} in three worlds of 200 years: the test proves nothing of it");
    }
}

/// The criers are words only: a world whose criers are quiet grows exactly as one whose criers speak, and its
/// chronicle is the other's without the markets' lines.
#[test]
fn what_the_markets_tell_changes_nothing_else() {
    let (loud, quiet) = (world(3, 120, 68, 120, false), world(3, 120, 68, 120, true));
    let lines = loud.log_kind.iter().filter(|k| **k == "trade").count();
    assert!(lines > 0, "the markets told nothing in 120 years");
    assert_eq!(quiet.log_kind.iter().filter(|k| **k == "trade").count(), 0, "quiet criers spoke");
    let kept: Vec<_> = loud.log.iter().zip(&loud.log_kind).filter(|(_, k)| **k != "trade").map(|(e, _)| e.clone()).collect();
    assert_eq!(kept, quiet.log, "the rest of the chronicle differs when the markets speak");
    for (a, b) in loud.towns.iter().zip(&quiet.towns) { assert!(a.pop.to_bits() == b.pop.to_bits() && a.wealth.to_bits() == b.wealth.to_bits() && a.alive == b.alive, "{} grew otherwise", a.name); }
    for (a, b) in loud.realms.iter().zip(&quiet.realms) { assert!(a.gold.to_bits() == b.gold.to_bits() && a.extinct == b.extinct, "{} grew otherwise", a.name); }
    assert_eq!((loud.towns.len(), loud.realms.len(), loud.chars.len(), loud.items.len()), (quiet.towns.len(), quiet.realms.len(), quiet.chars.len(), quiet.items.len()));
    for (a, b) in loud.trade.markets.iter().zip(&quiet.trade.markets) { assert!(a.price == b.price && a.stock == b.stock, "the market of town {} differs", a.town); }
}
