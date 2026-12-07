//! The lots and the gods' hand on the markets (rules 17). Singular things change hands between trading partners, one
//! of a kind between two realms in a year at most, and only from a realm's largest partners. Each market act of the
//! gods does what its line says and ends at its end year: an embargo lets no load pass between two realms, a closed
//! town neither sells nor buys, a glut is booked as the gods' gift, and a blight halves what a land makes.

use _core::engine::seed_state;
use _core::goods::*;
use _core::people::NONE;
use _core::state::State;
use _core::trade::{LOT_BOOK, LOT_ITEM, LOT_LINES_A_YEAR, LOT_PARTNERS, Way};
use serde_json::{json, Value};

const W: usize = 120;
const H: usize = 68;

fn world(seed: u64, years: i64) -> State { world_of(W, H, seed, years) }

fn world_of(w: usize, h: usize, seed: u64, years: i64) -> State {
    let (s, i) = seed_state(seed);
    let mut st = State::new_world(w, h, s, i);
    st.run_years(years);
    st
}

fn copy(st: &State) -> State { State::from_snapshot(&st.to_snapshot("")).unwrap().0 }

fn act(st: &mut State, name: &str, a: Value) -> Result<String, String> { st.god_act(name, a.as_object().unwrap()) }

fn held(st: &State) -> [f64; G] { std::array::from_fn(|g| st.trade.markets.iter().map(|m| m.stock.0[g]).sum()) }

/// Purchases made this year from a town of one realm by a town of the other, by the realms the towns stood in when the
/// markets ran (`realm`, taken before the year: nothing moves a town to another realm before the land's year).
fn crossing(st: &State, realm: &[usize], a: usize, b: usize) -> usize {
    let mut n = 0;
    for m in &st.trade.markets {
        for g in 0..G {
            let f = m.from[g];
            if f == NONE || f >= realm.len() || m.town >= realm.len() { continue; }
            let (p, q) = (realm[m.town], realm[f]);
            if (p == a && q == b) || (p == b && q == a) { n += 1; }
        }
    }
    n
}

/// Every year of a real run: no two lots of one kind between the same two realms, each from one of the buying realm's
/// largest partners that year, paid for (a book is copied), and one Legendary line a year at most. Some lots did move:
/// items and books are searched for over a few seeds, since whether a small world's realms trade enough to have
/// partners with something to sell is the seed's own history. Books need a treatise, chronicle or epic, which few
/// small worlds write in three centuries (none of seeds 1 to 3 at 120 x 68; at 240 x 135 seed 2 carried one abroad 39
/// times under rules 17 and none under rules 18, where seeds 3 and 4 carry one 38 and 77 times; under rules 25 seeds
/// 2 to 7 carry none and seed 8 carries one 26 times), so the search goes on to those worlds and ends at the first
/// that carries one.
#[test]
fn at_most_one_lot_of_a_kind_moves_between_two_realms_a_year() {
    let (mut kinds, mut runs) = ([0usize; 4], 0);
    for (w, h, seed) in [(W, H, 1u64), (W, H, 2), (240, 135, 2), (240, 135, 3), (240, 135, 4), (240, 135, 5), (240, 135, 6), (240, 135, 7), (240, 135, 8)] {
        let mut st = world_of(w, h, seed, 0);
        runs += 1;
        for _ in 0..300 {
            st.run_years(1);
            let lots = &st.trade.lots;
            for (i, l) in lots.iter().enumerate() {
                kinds[l.kind as usize] += 1;
                let pair = (l.from.min(l.to), l.from.max(l.to));
                assert!(!lots[..i].iter().any(|o| o.kind == l.kind && (o.from.min(o.to), o.from.max(o.to)) == pair),
                        "seed {seed} year {}: two lots of kind {} between realms {} and {}", st.year, l.kind, l.from, l.to);
                assert_ne!(l.from, l.to, "seed {seed} year {}: a lot from a realm to itself", st.year);
                let top = st.realm_trade(l.to).map_or([NONE; LOT_PARTNERS], |r| r.top);
                assert!(top.contains(&l.from), "seed {seed} year {}: a lot of kind {} to realm {} from {}, not among its partners {top:?}", st.year, l.kind, l.to, l.from);
                assert!(if l.kind == LOT_BOOK { l.gold == 0.0 } else { l.gold > 0.0 && l.gold.is_finite() }, "seed {seed} year {}: a lot paid {}", st.year, l.gold);
            }
            assert!(lots.iter().filter(|l| l.told).count() <= LOT_LINES_A_YEAR, "seed {seed} year {}: more Legendary lines than a year allows", st.year);
            for r in &st.trade.realms { assert!(!r.top.contains(&r.realm), "seed {seed}: realm {} is its own partner", r.realm); }
        }
        if kinds[LOT_ITEM as usize] > 0 && kinds[LOT_BOOK as usize] > 0 { break; }
    }
    assert!(kinds[LOT_ITEM as usize] > 0 && kinds[LOT_BOOK as usize] > 0, "in {runs} worlds of 300 years, lots moved by kind: {kinds:?}");
}

/// A town the gods close has every road and quay shut, sells and buys nothing while it lasts, and opens again after its
/// last year.
#[test]
fn a_closed_town_neither_sells_nor_buys_until_its_year() {
    let mut st = world(7, 150);
    let t = st.trade.markets.iter().max_by(|a, b| a.sales.total_cmp(&b.sales)).unwrap().town;
    assert!(st.market_of(t).unwrap().sales > 0.0, "the busiest seller of seed 7 sells nothing");
    let y = st.year;
    act(&mut st, "close_road", json!({"town": t, "years": 3})).unwrap();
    for _ in 0..3 {
        st.run_years(1);
        if !st.towns[t].alive { return; }
        let rt = st.trade_routes();
        let me = rt.towns.binary_search(&t).unwrap() as u32;
        assert!(rt.links.iter().filter(|l| l.a == me || l.b == me).all(|l| !l.open), "year {}: a link of the closed town is open", st.year);
        let m = st.market_of(t).unwrap();
        assert!(m.sales == 0.0 && m.purchases == 0.0 && m.sold.0.iter().chain(m.bought.0.iter()).all(|&x| x == 0.0), "year {}: the closed town sold {} and bought {}", st.year, m.sales, m.purchases);
    }
    assert_eq!(st.year, y + 3);
    assert_eq!(st.trade.closed, vec![(t, y + 3)], "the closing ended early");
    st.run_years(1);
    assert!(st.trade.closed.is_empty(), "the closing outlived its last year");
}

/// Two realms under the gods' embargo: the roads between them are shut, and no load passes from a town of one to a
/// town of the other by any way, in every year of it; it ends at its last year.
#[test]
fn an_embargo_lets_no_load_pass_between_two_realms() {
    // a realm and its largest partner that bought from each other this year (searched over seeds: whether two realms of
    // a small world trade directly is the seed's own history)
    let mut found = None;
    'search: for seed in [7u64, 1, 2, 3, 4, 5] {
        let st = world(seed, 150);
        let realm: Vec<usize> = st.towns.iter().map(|t| t.realm).collect();
        let pair = st.trade.realms.iter().map(|r| (r.realm, r.top[0])).find(|&(a, b)| b != NONE && crossing(&st, &realm, a, b) > 0);
        if let Some((a, b)) = pair { found = Some((st, a, b)); break 'search; }
    }
    let (mut st, a, b) = found.expect("no two realms bought from each other in six worlds");
    let y = st.year;
    let line = act(&mut st, "embargo", json!({"realm": a, "on": b, "years": 4})).unwrap();
    assert!(line.contains(&st.realms[a].name) && line.contains(&st.realms[b].name));
    assert_eq!(st.embargoes(), vec![(a.min(b), a.max(b))]);
    for _ in 0..4 {
        let realm: Vec<usize> = st.towns.iter().map(|t| t.realm).collect();
        st.run_years(1);
        assert_eq!(crossing(&st, &realm, a, b), 0, "year {}: a load passed between the two realms", st.year);
        let rt = st.trade_routes();
        let between = |l: &_core::trade::Link| { let (p, q) = (st.towns[rt.towns[l.a as usize]].realm, st.towns[rt.towns[l.b as usize]].realm); (p == a && q == b) || (p == b && q == a) };
        assert!(rt.links.iter().filter(|l| l.way == Way::Road && between(l)).all(|l| !l.open), "year {}: a road between them is open", st.year);
        for (x, z) in [(a, b), (b, a)] { assert!(!st.lot_sellers(x, LOT_ITEM).contains(&z), "year {}: a lot may pass between them", st.year); }
    }
    assert_eq!(st.year, y + 4);
    st.run_years(1);
    assert!(st.embargoes().is_empty(), "the embargo outlived its last year");
    // and a second embargo between the same two replaces the first
    act(&mut st, "embargo", json!({"realm": a, "on": b, "years": 3})).unwrap();
    act(&mut st, "embargo", json!({"realm": b, "on": a, "years": 6})).unwrap();
    let laid: usize = st.realms.iter().map(|k| k.mods.iter().filter(|m| m.0 == "embargo").count()).sum();
    assert_eq!(laid, 1, "two embargoes are kept between one pair of realms");
}

/// A glut puts its loads in the market at once, is booked as the gods' gift the next market year, lowers the price
/// there against the same world without it, and leaves the books balanced.
#[test]
fn a_glut_is_the_gods_gift_and_the_books_balance() {
    let base = world(4, 120);
    // the market where salt is dearest against what it is asked for: one well stocked already has its price at the floor
    let t = base.trade.markets.iter().filter(|m| m.demand.0[SALT] > 0.0).max_by(|a, b| a.price.0[SALT].total_cmp(&b.price.0[SALT])).unwrap().town;
    let (mut open, mut st) = (copy(&base), copy(&base));
    let (stock, before) = (st.market_of(t).unwrap().stock.0[SALT], held(&st));
    act(&mut st, "glut", json!({"town": t, "good": "salt", "loads": 2000.0})).unwrap();
    assert_eq!(st.market_of(t).unwrap().stock.0[SALT], stock + 2000.0);
    assert_eq!(st.trade.given.0[SALT], 2000.0);
    open.run_years(1);
    st.run_years(1);
    let tr = &st.trade;
    assert_eq!((tr.gift.0[SALT], tr.given.0[SALT]), (2000.0, 0.0), "the gift is not this year's book");
    for g in 0..G {
        let (inn, out) = (before[g] + tr.made.0[g] + tr.gift.0[g], tr.used.0[g] + tr.spoiled.0[g] + tr.lost.0[g] + tr.dropped.0[g] + held(&st)[g]);
        assert!((inn - out).abs() <= 1e-9 * (1.0 + inn.abs()), "{} does not balance: {inn} in, {out} out", GOODS[g].name);
    }
    let (p, q) = (st.market_of(t).unwrap().price.0[SALT], open.market_of(t).unwrap().price.0[SALT]);
    assert!(p < q, "salt is {p} a load in {} after the glut and {q} without it", st.towns[t].name);
    st.run_years(1);
    assert_eq!(st.trade.gift.0[SALT], 0.0, "a gift was booked twice");
}

/// A blight halves what is made of a good on its land, and no more: on the same world without it, the world makes
/// between half and nine tenths as much in the first year when every land is blighted. Not half exactly: each
/// season's making is cut, but it is also capped by the room left below the stock a town keeps, and the price lift
/// rises as the good grows dear, so a town makes in more seasons than it would have (four fifths was the limit until
/// rules 18, whose seed 2 makes 0.80 as much). It ends at its last year.
#[test]
fn a_blight_halves_what_a_land_makes_until_its_year() {
    let base = world(2, 150);
    // the good the world made most of last year
    let g = (0..G).max_by(|&a, &b| base.trade.made.0[a].total_cmp(&base.trade.made.0[b])).unwrap();
    let (mut open, mut st) = (copy(&base), copy(&base));
    let lands: std::collections::BTreeSet<i32> = st.trade.markets.iter().map(|m| st.towns[m.town].landmass).collect();
    for &l in &lands { act(&mut st, "blight", json!({"good": GOODS[g].name, "lid": l, "years": 2})).unwrap(); }
    open.run_years(1);
    st.run_years(1);
    let (b, o) = (st.trade.made.0[g], open.trade.made.0[g]);
    assert!(o > 0.0 && b >= 0.5 * o - 1e-9 && b < 0.9 * o, "blighted everywhere the world made {b} {} against {o}", GOODS[g].name);
    // and in the world's own years it lasts two, then ends
    let mut st = copy(&base);
    let land = *lands.iter().next().unwrap();
    act(&mut st, "blight", json!({"good": GOODS[g].name, "lid": land, "years": 2})).unwrap();
    st.run_years(2);
    assert_eq!(st.trade.blights.len(), 1, "the blight ended early");
    st.run_years(1);
    assert!(st.trade.blights.is_empty(), "the blight outlived its last year");
}

/// The market acts refuse what they cannot do, before touching the world.
#[test]
fn the_market_acts_refuse_what_they_cannot_do() {
    let mut st = world(9, 30);
    let k = (0..st.realms.len()).find(|&k| !st.realms[k].extinct).unwrap();
    let t = st.trade.markets[0].town;
    let before = st.to_snapshot("");
    for (name, a) in [
        ("embargo", json!({"realm": k, "on": k})), ("embargo", json!({"realm": k, "on": 1_000_000})), ("embargo", json!({"realm": k})),
        ("embargo", json!({"realm": k, "on": (k + 1) % st.realms.len(), "years": 0})),
        ("close_road", json!({"town": 1_000_000})), ("close_road", json!({"town": t, "years": 1e9})),
        ("glut", json!({"town": t, "good": "moonbeams", "loads": 10.0})), ("glut", json!({"town": t, "good": "salt", "loads": -1.0})),
        ("glut", json!({"town": t, "good": "salt", "loads": 1e12})), ("glut", json!({"town": t, "good": "salt"})),
        ("blight", json!({"good": "salt"})), ("blight", json!({"good": "salt", "lid": 0, "sea": st.map.sea_names.first().map_or(0, |s| s.0)})),
        ("blight", json!({"good": "salt", "sea": 1_000_000})), ("blight", json!({"good": "salt", "lid": -1})), ("blight", json!({"good": 3, "lid": 0})),
    ] {
        assert!(act(&mut st, name, a.clone()).is_err(), "{name} took {a}");
    }
    assert!(st.to_snapshot("") == before, "a refused act changed the world");
    // `on` names a realm only for an embargo: elsewhere it is still a yes or no
    let c = st.realms[k].ruler;
    assert!(act(&mut st, "embargo", json!({"realm": k, "on": true})).is_err());
    assert!(act(&mut st, "track", json!({"c": c, "on": true})).is_ok());
    assert!(act(&mut st, "make_immortal", json!({"c": c, "on": false})).is_ok());
}
