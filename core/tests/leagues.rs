//! Merchant houses and trade leagues (rules 16). A league is bounded (one a sea, the living and the last 64 that
//! ended), its members trade with each other untaxed, and it shuts the harbours of a member's crown that robs its
//! merchants. A merchant house rises once, and a great one is robbed first by a forced loan.

use _core::engine::seed_state;
use _core::people::NONE;
use _core::state::State;
use _core::trade::{Way, LEAGUES_KEPT, LEAGUE_LEAST, LEAGUE_MOST, GRUDGE_YEARS};

const W: usize = 120;
const H: usize = 68;

fn world(seed: u64, years: i64) -> State {
    let (s, i) = seed_state(seed);
    let mut st = State::new_world(W, H, s, i);
    st.run_years(years);
    st
}

/// The leagues as they must stand after any year: one living a sea, the list the living and 64 ended at most, a
/// living league of three to twelve living ports of its own sea, in id order, its seat among them.
fn sound(st: &State) {
    let y = st.year;
    let lg = &st.trade.leagues;
    let living: Vec<&_core::trade::League> = lg.iter().filter(|l| l.ended == 0).collect();
    assert!(lg.len() <= living.len() + LEAGUES_KEPT, "year {y}: {} leagues kept, {} living", lg.len(), living.len());
    for l in &living {
        assert_eq!(living.iter().filter(|o| o.sea == l.sea).count(), 1, "year {y}: two leagues live on sea {}", l.sea);
        assert!((LEAGUE_LEAST..=LEAGUE_MOST).contains(&l.members.len()), "year {y}: {} has {} ports", l.name, l.members.len());
        assert!(l.members.windows(2).all(|w| w[0] < w[1]) && l.members.contains(&l.seat), "year {y}: {} is out of order or its seat is no member", l.name);
        // (a town may fall after the markets' year, in the same year: it leaves its league at the next)
        assert!(l.members.iter().all(|&t| (st.towns[t].alive || st.towns[t].fell == y) && st.towns[t].port), "year {y}: {} holds a fallen town or no port", l.name);
        assert!(l.grudge == NONE || l.grudge < st.realms.len());
    }
    assert!(lg.iter().all(|l| l.ended == 0 || (l.ended >= l.founded && l.ended <= y)));
}

/// Over four centuries of a world with seas the leagues stay bounded, and they rise and end: so the bound is held by
/// a world that uses it, not by an empty list.
/// Whether a league rises on a seed's small world, and when, turns on the world's whole history, which every change of
/// the rules moves (seed 2 raised and ended leagues under rules 14 and none by year 360 once comforts came), so the
/// tests take the first of these seeds whose world does, and hold the bounds in every year of every world they grow.
// (rules 28: none of the first eight raised two leagues and ended one in 400 years, though leagues were no rarer
// across twelve full-size worlds; the search goes on to sixteen)
const SEEDS: [u64; 16] = [2, 1, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];

#[test]
fn leagues_are_one_a_sea_and_the_list_stays_bounded() {
    let mut found = None;
    for seed in SEEDS {
        let mut st = world(seed, 0);
        let (mut rose, mut ended) = (0, 0);
        for _ in 0..400 {
            st.run_years(1);
            sound(&st);
            rose = rose.max(st.trade.leagues.len());
            ended = ended.max(st.trade.leagues.iter().filter(|l| l.ended != 0).count());
        }
        if rose >= 2 && ended >= 1 { found = Some(st); break; }
    }
    let mut st = found.unwrap_or_else(|| panic!("none of seeds {SEEDS:?} raised two leagues and ended one in 400 years"));
    // a long world ends more than the list keeps: the oldest ended go first (seventy are laid on the record by hand)
    let living = st.trade.leagues.iter().filter(|l| l.ended == 0).count();
    for i in 0..70 { st.trade.leagues.push(_core::trade::League { name: format!("the League of Old {i}"), founded: 1, ended: 2 + i, sea: -5, ..Default::default() }); }
    st.run_years(1);
    sound(&st);
    let ended: Vec<i64> = st.trade.leagues.iter().filter(|l| l.ended != 0).map(|l| l.ended).collect();
    assert!(st.trade.leagues.len() <= living + 1 + LEAGUES_KEPT && ended.len() == LEAGUES_KEPT, "{} kept, {} ended", st.trade.leagues.len(), ended.len());
    assert!(!st.trade.leagues.iter().any(|l| l.ended != 0 && l.ended < 7), "an older ended league was kept before a later one");
    // what the leagues and the houses add to a snapshot is read back as it went
    let bytes = st.to_snapshot("");
    let (back, _) = State::from_snapshot(&bytes).unwrap_or_else(|e| panic!("{e}"));
    assert!(back.trade.leagues == st.trade.leagues && back.trade.houses == st.trade.houses);
}

/// The first living league with two open quays into its waters, on the first of `SEEDS` to raise one by year 360.
fn with_league() -> (State, usize) {
    for seed in SEEDS {
        let mut st = world(seed, 240);
        for _ in 0..120 {
            st.run_years(1);
            let rt = st.trade_routes();
            if let Some(&li) = rt.leagues.first() { return (st, li); }
        }
    }
    panic!("none of seeds {SEEDS:?} raised a league with open waters by year 360");
}

/// Members take no toll of each other: a road between two of them tolls nothing, the league's waters charge no toll
/// or dues, and a load sent from one member to another across the sea pays none (a lane is looked for, and the test
/// fails if none is found). A port of the league loses half what pirates would take at a harbour outside it.
#[test]
fn members_of_a_league_trade_with_each_other_untaxed() {
    let (mut st, li) = with_league();
    let rt = st.trade_routes();
    let nt = rt.towns.len();
    let l = st.trade.leagues[li].clone();
    let member = |p: u32| (p as usize) < nt && l.members.contains(&rt.towns[p as usize]);
    let waters = nt + rt.seas.len() - rt.leagues.len();
    let into: Vec<&_core::trade::Link> = rt.links.iter().filter(|x| x.way == Way::Quay && (x.b as usize) >= waters).collect();
    assert!(into.len() >= 2 && into.iter().all(|x| member(x.a) && x.toll == [0.0, 0.0] && x.open), "the waters of {} are not its members' alone, or toll", l.name);
    for x in rt.links.iter().filter(|x| x.way == Way::Road && member(x.a) && member(x.b)) { assert_eq!(x.toll, [0.0, 0.0], "a road between two ports of {} tolls", l.name); }
    // a member's own quay charges what it did, and loses half to pirates
    st.piracy.resize(st.realms.len(), 0.0);
    st.sea_terror.resize(st.realms.len(), 0.0);
    let k = st.towns[l.members[0]].realm;
    (st.piracy[k], st.sea_terror[k]) = (0.3, 0.0);
    let now = st.trade_routes();
    let own = now.links.iter().find(|x| x.way == Way::Quay && (x.a as usize) < nt && now.towns[x.a as usize] == l.members[0] && (x.b as usize) < waters).expect("a member has its own quay");
    assert!((own.risk - 0.15).abs() < 1e-12, "a member's harbour loses {} to pirates taking 0.3", own.risk);
    st.piracy[k] = 0.0;
    // a lane between two members across the sea pays no toll: looked for in the leagues of every seed in turn, since
    // whether two members trade by sea within a few decades is as much the world's as the rule's (under rules 23 none
    // of `SEEDS` has one by year 360, so eight more seeds are looked at after them)
    let mut found = 0;
    for seed in SEEDS.into_iter().chain(9..=16) {
        let mut st = world(seed, 240);
        for _ in 0..120 {
            st.run_years(1);
            for l in st.trade.leagues.iter().filter(|l| l.ended == 0) {
                for x in st.trade.lanes.iter().filter(|x| l.members.contains(&x.from) && l.members.contains(&x.to) && x.way.len() == 3 && x.way[1] == NONE) {
                    assert_eq!(x.toll, 0.0, "seed {seed}: {} sold {} by sea to {}, a fellow of {}, and paid toll", st.towns[x.from].name, x.good, st.towns[x.to].name, l.name);
                    found += 1;
                }
            }
            if found > 0 { break; }
        }
        if found > 0 { break; }
    }
    assert!(found > 0, "no lane ran between two members of a league by sea on seeds {SEEDS:?} or 9 to 16 by year 360");
}

/// A member's crown that takes a forced loan has its harbours on the league's sea shut for five years, its towns put
/// out of the league, and the chronicle tells it once. The loan is laid on the record by hand: the league reads the
/// forced loans of the year before (`State.stats_forced`), which `crisis` writes only when coin was taken.
#[test]
fn a_league_shuts_the_harbours_of_a_crown_that_robs_its_merchants() {
    let (mut st, li) = with_league();
    let l = st.trade.leagues[li].clone();
    // the realm with the fewest members, so the league may outlive it
    let realms: Vec<usize> = l.members.iter().map(|&t| st.towns[t].realm).collect();
    let k = *realms.iter().min_by_key(|&&r| (realms.iter().filter(|&&x| x == r).count(), r)).unwrap();
    let y = st.year;
    st.stats_forced.push((y, k));
    let told = |st: &State| st.log.iter().filter(|e| e.2.contains("shuts the harbours of") && e.2.contains(&st.realms[k].name)).count();
    let before = told(&st);
    st.run_years(1);
    let after = &st.trade.leagues[li];
    assert_eq!((after.grudge, after.grudge_until), (k, y + 1 + GRUDGE_YEARS), "{} did not shut the harbours of the realm that robbed its merchants", l.name);
    assert!(after.members.iter().all(|&t| st.towns[t].realm != k), "{} kept the robbed realm's ports", l.name);
    assert_eq!(told(&st), before + 1, "the embargo was not told, or told twice");
    if after.ended == 0 {
        let rt = st.trade_routes();
        let nt = rt.towns.len();
        let sea = rt.seas.iter().position(|&s| s == after.sea).unwrap();
        assert!(rt.links.iter().filter(|x| x.way == Way::Quay && (x.a as usize) < nt && st.towns[rt.towns[x.a as usize]].realm == k && x.b as usize == nt + sea).all(|x| !x.open),
                "the realm shut out still has an open quay on the league's sea");
    }
    // told once: the years after it add no line about it while the grudge holds
    st.run_years(2);
    assert_eq!(told(&st), before + 1, "the embargo was told again");
}

/// A merchant house rises once and is told once. A great one lends to its crown (the lenders carry a quarter more) and
/// a forced loan robs it first: half its merchants' gold, its name in the line, and its years begun again. The houses
/// are looked for in a real world, and the test fails if none has risen; the house is made great by setting its
/// years back, since a forced loan in a realm with a great house is rare.
#[test]
fn a_merchant_house_rises_once_lends_and_is_robbed_first() {
    let mut st = world(1, 0);
    let h = loop {
        st.run_years(1);
        if let Some(h) = st.houses.iter().find(|h| h.merchant.0 == st.year).map(|h| h.id) { break h; }
        assert!(st.year < 400, "no merchant house rose on seed 1 in 400 years");
    };
    let name = _core::prose::cap(&st.houses[h].name);
    let rises = |st: &State| st.log.iter().filter(|e| e.2.starts_with(&format!("**{name} ")) && ["grows great on", "grows rich on", "is master of the"].iter().any(|w| e.2.contains(w))).count();
    assert_eq!(rises(&st), 1, "{name} rose untold, or was told twice");
    // the year it rose, the merchant who holds its market lives; made great by setting its years back
    let (mut great, _) = State::from_snapshot(&st.to_snapshot("")).unwrap_or_else(|e| panic!("{e}"));
    let e = *great.trade.houses.iter().find(|e| e.0 == h).expect("a house that rose holds no market");
    let (c, k, y) = (e.1, great.chars[e.1].realm, great.year);
    great.trade.houses.retain(|x| x.0 != h);
    let (plain, none) = (great.credit_line(k), great.great_houses(k).len());
    great.trade.houses.push((h, c, e.2, y - _core::crafts::RISES_AFTER));
    assert!(great.great_houses(k).contains(&h));
    if let (Some(plain), 0) = (plain, none) { assert!((great.credit_line(k).unwrap() / plain - 1.25).abs() < 1e-9, "a great house does not lend a quarter more"); }
    great.chars[c].gold = 1000.0;
    let line = great.rob_great_houses(k);
    assert!(line.contains(&great.houses[h].name) && line.ends_with(" first, "), "the forced loan's line does not name the house: {line:?}");
    assert_eq!(great.chars[c].gold, 500.0, "the house's merchant kept their gold");
    assert!(!great.great_houses(k).contains(&h), "a robbed house still lends");
    // a century on it has still been told rising once
    st.run_years(100);
    assert_eq!(rises(&st), 1, "{name} was told rising again");
}
