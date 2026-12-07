//! The markets (`trade`, `goods`): goods are neither made from nothing nor lost, a market holds only numbers a market
//! can, the markets are bounded by the living towns, prices hold still in a still world and answer a shut road and a
//! town cut off, and trade pays what it moved: a town gains from its own sales and purchases and from nothing else. A
//! strategic good is a supply, not a deposit: a realm that buys it has it. Food a hungry town bought is eaten. A town
//! supplied with its comforts above the world's mean is happier for it, and the world as a whole is not.

use _core::engine::seed_state;
use _core::goods::*;
use _core::populace::{COMFORT_MOOD, WARES_MOOD};
use _core::snapshot::{Reader, Snap};
use _core::state::State;
use _core::tables::RESOURCES;
use _core::trade::{Reads, Way, BOUGHT_MOST, GAIN, HOPS, LANES, LEAGUES_KEPT, RING};

const W: usize = 120;
const H: usize = 68;

fn world(seed: u64, years: i64) -> State {
    let (s, i) = seed_state(seed);
    let mut st = State::new_world(W, H, s, i);
    st.run_years(years);
    st
}

fn held(st: &State) -> [f64; G] { std::array::from_fn(|g| st.trade.markets.iter().map(|m| m.stock.0[g]).sum()) }

/// The table is data and nothing reads it wrongly: every good has its own name, a deposit that `tables.rs` still
/// holds (so an edit to that table cannot orphan a good), and numbers in range.
#[test]
fn the_goods_table_is_sound() {
    for (g, d) in GOODS.iter().enumerate() {
        assert_eq!(GOODS.iter().filter(|o| o.name == d.name).count(), 1, "two goods are called {}", d.name);
        assert!(d.base > 0.0 && d.bulk > 0.0 && d.cover > 0.0 && (0.0..=1.0).contains(&d.keep), "{} has a number out of range", d.name);
        assert!(d.want.iter().all(|&w| w >= 0.0) && d.seat >= 0.0 && d.per_cell >= 0.0, "{} wants or yields less than nothing", d.name);
        if d.deposit.is_empty() { assert_eq!(d.per_cell, 0.0, "{} has a yield and no deposit", d.name); continue; }
        assert!(RESOURCES.iter().any(|r| r.name == d.deposit), "{} comes from {:?}, which is no resource", d.name, d.deposit);
        assert_eq!(good_of(d.deposit), Some(g), "two goods come from {}", d.deposit);
        assert!(d.per_cell > 0.0, "{} has a deposit that yields nothing", d.name);
    }
    // the goods the rules name are the goods they mean
    for (g, name) in [(GRAIN, "grain"), (FISH, "fish"), (MEAT, "meat"), (SALT, "salt"), (WINE, "wine"), (SPICES, "spices"), (TIMBER, "timber"),
                      (STONE, "stone"), (COPPER, "copper"), (IRON, "iron"), (HORSES, "horses"), (WAR_BEASTS, "war beasts"), (FURS, "furs"),
                      (SILK, "silk"), (MANA_CRYSTALS, "mana crystals"), (DRAGONBONE, "dragonbone"), (HERBS, "herbs"), (WARES, "wares"),
                      (ARMS, "arms"), (POTIONS, "potions"), (SCROLLS, "scrolls")] {
        assert_eq!(GOODS[g].name, name, "good {g} is not {name}");
    }
    let mut order = loading_order();
    assert!(GOODS[order[0]].base / GOODS[order[0]].bulk >= GOODS[order[G - 1]].base / GOODS[order[G - 1]].bulk);
    order.sort_unstable();
    assert_eq!(order.to_vec(), (0..G).collect::<Vec<_>>());
}

/// A row of goods is written with its length, so a snapshot from a build with fewer goods still opens.
#[test]
fn a_row_of_goods_is_read_back_and_a_short_one_is_padded() {
    let row = Goods(std::array::from_fn(|g| g as f64 + 0.5));
    let mut bytes = vec![];
    row.put(&mut bytes);
    assert!(Goods::get(&mut Reader::over(&bytes, 3)).is_ok_and(|x| x == row));
    let mut short = vec![];
    3u32.put(&mut short);
    for x in [1.0f64, 2.0, 3.0] { x.put(&mut short); }
    let got = Goods::get(&mut Reader::over(&short, 3)).ok().expect("a short row reads");
    assert_eq!((got.0[0], got.0[2], got.0[3], got.0[G - 1]), (1.0, 3.0, 0.0, 0.0));
    let mut long = vec![];
    (G as u32 + 2).put(&mut long);
    for g in 0..G + 2 { (g as f64).put(&mut long); }
    assert!(Goods::get(&mut Reader::over(&long, 3)).is_ok_and(|x| x.0[G - 1] == (G - 1) as f64));
}

/// The routes are a pure reading of the world: every link joins two places that exist, roads join living towns of
/// one landmass, the list is sorted and is the same built twice.
#[test]
fn the_routes_join_living_towns_and_are_the_same_built_twice() {
    for (seed, years) in [(7u64, 150i64), (2, 60)] {
        let st = world(seed, years);
        let rt = st.trade_routes();
        assert_eq!(rt, st.trade_routes(), "seed {seed}: the routes built twice differ");
        let nt = rt.towns.len();
        assert_eq!(rt.towns, (0..st.towns.len()).filter(|&t| st.towns[t].alive).collect::<Vec<_>>());
        assert!(nt > 10 && rt.links.iter().any(|l| l.way == Way::Road), "seed {seed}: a world of {nt} towns has no road");
        let mut degree = vec![0usize; nt];
        let mut last = None;
        for l in &rt.links {
            let (a, b) = (l.a as usize, l.b as usize);
            assert!(a < b && b < nt + rt.seas.len());
            assert!(l.carriage >= 0.0 && l.room >= 0.0 && (0.0..=0.5).contains(&l.risk) && l.toll.iter().all(|t| (0.0..=0.2).contains(t)));
            match l.way {
                Way::Road => {
                    assert!(b < nt && st.towns[rt.towns[a]].landmass == st.towns[rt.towns[b]].landmass, "seed {seed}: a road crosses the sea");
                    assert!(last < Some((a, b)), "seed {seed}: the roads are out of order");
                    last = Some((a, b));
                    degree[a] += 1; degree[b] += 1;
                }
                Way::Quay => assert!(a < nt && b >= nt && st.towns[rt.towns[a]].port, "seed {seed}: a quay with no port"),
                Way::Sea => assert!(a >= nt && b >= nt),
            }
        }
        // each town picks four at most, though a town many others pick has more roads than that
        assert!(degree.iter().sum::<usize>() <= 2 * 4 * nt && degree.iter().all(|&d| d < nt), "seed {seed}: {} road ends for {nt} towns", degree.iter().sum::<usize>());
    }
}

/// War shuts the roads between two realms, a blockade a realm's quays, and a town the gods have closed stands alone.
#[test]
fn a_war_a_blockade_and_a_closed_town_shut_their_links() {
    let mut st = world(7, 150);
    let rt = st.trade_routes();
    let realm = |i: u32| st.towns[rt.towns[i as usize]].realm;
    // a road between two realms at peace
    let (at, road) = rt.links.iter().enumerate().find(|(_, l)| l.way == Way::Road && l.open && realm(l.a) != realm(l.b)).expect("seed 7 has a road across a border");
    let (ra, rb) = (realm(road.a), realm(road.b));
    st.war[ra][rb] = true;
    st.war[rb][ra] = true;
    let now = st.trade_routes();
    assert!(!now.links[at].open, "a road between two realms at war is open");
    assert!(now.links.iter().zip(&rt.links).all(|(n, o)| n.open == o.open || (n.way == Way::Road && [realm(n.a), realm(n.b)].contains(&ra) && [realm(n.a), realm(n.b)].contains(&rb))));
    st.war[ra][rb] = false;
    st.war[rb][ra] = false;
    // a town the gods have closed
    let town = rt.towns[road.a as usize];
    st.trade.closed.push((town, st.year + 5));
    let now = st.trade_routes();
    assert!(now.links.iter().filter(|l| l.a == road.a || l.b == road.a).all(|l| !l.open), "a closed town has an open link");
    assert!(now.links.iter().any(|l| l.open), "closing one town closed every road");
    st.trade.closed.clear();
    // a blockade
    if let Some(quay) = rt.links.iter().find(|l| l.way == Way::Quay && l.open) {
        let k = realm(quay.a);
        st.realms[k].blockaded = st.year + 3;
        let now = st.trade_routes();
        assert!(now.links.iter().filter(|l| l.way == Way::Quay && realm(l.a) == k).all(|l| !l.open), "a blockaded realm has an open quay");
    }
}

/// A map with no room, no sea or no town builds a small network or none, and the market's year runs on it.
#[test]
fn small_worlds_have_small_markets() {
    for (seed, w, h, years) in [(1u64, 16usize, 16usize, 25i64), (6, 60, 30, 30), (2, 120, 68, 0), (4, 24, 16, 12)] {
        let (s, i) = seed_state(seed);
        let mut st = State::new_world(w, h, s, i);
        let _ = st.trade_routes();
        st.run_years(years);
        if years == 0 { assert!(st.trade.markets.is_empty(), "seed {seed} at {w} x {h}: a market before the first year"); }
        // (a town founded after the markets' year, later in the same year, has its market the next: so the count is
        // taken after a markets' year run now)
        let rt = st.trade_routes();
        let res = st.deposit_counts();
        st.goods_year(&res);
        assert_eq!(st.trade.markets.len(), rt.towns.len(), "seed {seed} at {w} x {h}");
        st.check_invariants().unwrap_or_else(|e| panic!("seed {seed} at {w} x {h}: {e}"));
    }
}

/// The first pillar: every load was made somewhere (or given by the gods) and was used, spoiled, lost on the way,
/// dropped with a fallen town, or is still held. Checked for every good in every year of three centuries of two worlds,
/// with a glut of the gods laid on a market every thirty years (`godmode.rs` `glut`, booked as the gods' gift).
///
/// The grain stores of rules 24 are held apart and counted once: the merchants' (`Town::merchant_grain`) and the
/// crowns' (`Realm::public_grain`) each hold what they held, and what was bought into them, less what was sold, lost and
/// dropped (`State::store_books`), every year, summed over every town and realm, living or not. The merchants' grain
/// on offer is part of what the markets made, so their own books balance with it.
#[test]
fn goods_are_neither_made_from_nothing_nor_lost() {
    let stores = |st: &State| -> [f64; 2] { [st.towns.iter().map(|t| t.merchant_grain).sum(), st.realms.iter().map(|k| k.public_grain).sum()] };
    for seed in [1u64, 4] {
        let (s, i) = seed_state(seed);
        let mut st = State::new_world(W, H, s, i);
        let mut before = held(&st);
        let (mut kept, mut books) = (stores(&st), st.store_books);
        let mut sold = 0.0;
        let mut gifts = 0.0;
        for year in 0..300 {
            if year % 30 == 29 {
                if let Some(t) = st.trade.markets.get(year as usize % st.trade.markets.len().max(1)).map(|m| m.town) {
                    let a = serde_json::json!({"town": t, "good": GOODS[year as usize % G].name, "loads": 1500.0});
                    // (`before` is what was held before the gift: the year's books count it on the way in)
                    st.god_act("glut", a.as_object().unwrap()).unwrap();
                }
            }
            st.run_years(1);
            let (t, now) = (&st.trade, held(&st));
            gifts += t.gift.0.iter().sum::<f64>();
            for g in 0..G {
                let (inn, out) = (before[g] + t.made.0[g] + t.gift.0[g], t.used.0[g] + t.spoiled.0[g] + t.lost.0[g] + t.dropped.0[g] + now[g]);
                assert!((inn - out).abs() <= 1e-9 * (1.0 + inn.abs()), "seed {seed} year {}: {} does not balance: {inn} in, {out} out", st.year, GOODS[g].name);
                assert!(t.moved.0[g] <= t.made.0[g] + t.gift.0[g] + before[g] + 1e-9, "seed {seed} year {}: more {} was sold than there was", st.year, GOODS[g].name);
            }
            sold += t.value;
            before = now;
            let (now, b) = (stores(&st), st.store_books);
            for (j, name) in ["merchants'", "crowns'"].into_iter().enumerate() {
                let [bought, out, spoiled, dropped] = std::array::from_fn(|x| b[j][x] - books[j][x]);
                assert!(bought >= 0.0 && out >= 0.0 && spoiled >= 0.0 && dropped >= 0.0, "seed {seed} year {}: the {name} books run backwards", st.year);
                let (inn, held_now) = (kept[j] + bought, now[j] + out + spoiled + dropped);
                assert!((inn - held_now).abs() <= 1e-9 * (1.0 + inn.abs()), "seed {seed} year {}: the {name} grain does not balance: {inn} in, {held_now} out", st.year);
            }
            (kept, books) = (now, b);
        }
        assert!(sold > 0.0, "seed {seed}: nothing was sold from one town to another in three centuries");
        assert!(books[0][0] > 0.0 && books[0][1] > 0.0 && books[1][0] > 0.0, "seed {seed}: in three centuries merchants bought {} and sold {}, and the crowns bought {}", books[0][0], books[0][1], books[1][0]);
        assert_eq!(gifts, 10.0 * 1500.0, "seed {seed}: the gods' gifts booked are not the gifts given");
    }
}

/// No market holds less than nothing or a number that is not one, no price leaves its bounds, and every lane and
/// book names things that exist: the world's own check (`check_invariants`) says so every decade of four centuries.
#[test]
fn no_market_holds_a_number_it_cannot() {
    for seed in [3u64, 9] {
        let (s, i) = seed_state(seed);
        let mut st = State::new_world(W, H, s, i);
        for _ in 0..40 {
            st.run_years(10);
            st.check_invariants().unwrap_or_else(|e| panic!("seed {seed}: {e}"));
            for l in &st.trade.lanes {
                assert!(l.loads > 0.0 && l.value > 0.0 && l.links >= 1 && l.links as usize <= HOPS && (0.0..1.0).contains(&l.lost) && l.from != l.to, "seed {seed} year {}: a lane that cannot be: {l:?}", st.year);
            }
        }
        // and the check does catch a market that has gone wrong
        if let Some(m) = st.trade.markets.first_mut() { m.stock.0[SALT] = -1.0; assert!(st.check_invariants().is_err()); }
    }
}

/// Nothing the markets keep grows with the years: one market for each living town and none for a fallen one, four
/// rings of history, the busiest lanes of one year, books for the realms that hold a town, the living leagues and the
/// last that ended, a merchant family for each busy market at most.
#[test]
fn the_markets_are_the_living_towns() {
    let mut st = world(5, 0);
    for _ in 0..10 {
        st.run_years(100);
        let living: Vec<usize> = (0..st.towns.len()).filter(|&t| st.towns[t].alive).collect();
        // (a town may have fallen since the markets' year, in the same year: its market goes at the next)
        let markets: Vec<usize> = st.trade.markets.iter().map(|m| m.town).filter(|&t| st.towns[t].alive).collect();
        assert_eq!(markets, living.iter().copied().filter(|&t| st.market_of(t).is_some()).collect::<Vec<_>>());
        assert!(st.trade.markets.len() <= st.towns.len() && st.trade.markets.len() + 8 >= living.len(), "year {}: {} markets for {} living towns", st.year, st.trade.markets.len(), living.len());
        assert!(st.trade.lanes.len() <= LANES && st.trade.hist.len() == 4 && st.trade.hist.iter().all(|h| h.len() <= RING));
        assert!(st.trade.realms.len() <= st.realms.iter().filter(|k| !k.extinct).count() + 4 && st.trade.realms.windows(2).all(|w| w[0].realm < w[1].realm));
        assert!(st.trade.seas.len() <= st.map.sea_names.len().max(64) && st.trade.closed.is_empty());
        assert!(st.trade.leagues.len() <= st.trade.leagues.iter().filter(|l| l.ended == 0).count() + LEAGUES_KEPT);
        assert!(st.trade.houses.len() <= st.trade.markets.len());
    }
    assert_eq!(st.trade.hist.iter().map(|h| h.len()).collect::<Vec<_>>(), vec![RING, RING, 10, 1]);
    // the whole of it is small: the bytes the markets add to a snapshot
    let with = st.to_snapshot("").len();
    st.trade = Default::default();
    let without = st.to_snapshot("").len();
    assert!(with - without < 2_000_000, "the markets add {} bytes to a snapshot", with - without);
}

/// The guard on the rule itself. In a world where nothing else changes, prices settle: a rule whose prices chase
/// their own tail fails here (without the smoothing of prices this measure was 52% a year).
#[test]
fn a_still_world_has_still_prices() {
    for seed in [1u64, 8] {
        let mut st = world(seed, 200);
        let res = st.deposit_counts();
        let mut moved = vec![];
        for round in 0..100 {
            let before: Vec<Goods> = st.trade.markets.iter().map(|m| m.price).collect();
            st.goods_year(&res);
            if round < 80 { continue; }
            let (mut sum, mut count) = (0.0, 0.0);
            for (m, b) in st.trade.markets.iter().zip(&before) { for g in 0..G { if b.0[g] > 0.0 && m.price.0[g] > 0.0 { sum += (m.price.0[g] / b.0[g] - 1.0).abs(); count += 1.0; } } }
            moved.push(sum / f64::max(count, 1.0));
        }
        let mean = moved.iter().sum::<f64>() / moved.len() as f64;
        assert!(mean < 0.10, "seed {seed}: in a still world a price moves {:.1}% a year", 100.0 * mean);
        st.check_invariants().unwrap();
    }
}

/// The loop of the design, as a test: shut the roads of the town a country buys its salt from, and salt grows dearer
/// in the towns that bought there.
///
/// Seed 7: it shows the loop under rules 10, 11 and 12 alike. Seed 1, used until rules 12, stopped showing it: at year 200
/// its town most asked for salt is a dear one, and with it shut its own customers found salt cheaper, as seed 4's did
/// under rules 10. Under rules 18 seed 7's town most asked for salt sold none to any other town, so shutting it moved
/// no price at all: the town shut is now the one that sold the most salt to other towns, which is what the loop is
/// about. Under rules 19 seed 7's buyers use every load of salt they get and end each year holding none, shut or open,
/// and a price reads what a market holds, so no price beyond the shut town moves; seed 5's buyers keep salt by them,
/// and the loop shows there (seeds 4 and 1 show it too). Under rules 20 a price reads the want that went without, as
/// well as what a market holds, so the loop shows on seed 7 again: with Stanstead shut, salt in the rest of the world
/// is 2.05 times the base against 0.97, and a fifth dearer in 33 towns.
#[test]
fn a_shut_road_raises_the_price_beyond_it() {
    // Every world of the first eight whose greatest salt seller carries a quarter or more of the salt sold between
    // towns. Shutting that seller's roads must leave salt no cheaper in the rest of the world and a fifth dearer in at
    // least three towns, and across those worlds the price elsewhere must rise a fifth at the median. (Until rules 28
    // this looked at one seed and asked a rise of 2% in the price weighted by people; rules 19 and 27 each moved it to
    // another seed when its seller's share fell. Measured on twelve seeds under rules 28: ten have such a seller; the
    // weighted price rose from 1.006 to 7.4 times, by under 1% only where the great towns dig salt of their own, and
    // 14 to 52 towns paid a fifth more in every one.)
    let salt = RESOURCES.iter().position(|r| r.name == GOODS[SALT].deposit).unwrap();
    let mut ratios = vec![];
    for seed in 1u64..=8 {
        let open = world(seed, 200);
        let res = open.deposit_counts();
        let total: f64 = open.trade.markets.iter().map(|m| m.sold.0[SALT]).sum();
        let Some(m) = open.trade.markets.iter().filter(|m| res[m.town].iter().any(|x| x.0 == salt) && m.sold.0[SALT] > 0.0)
            .max_by(|a, b| a.sold.0[SALT].total_cmp(&b.sold.0[SALT])) else { continue };
        if m.sold.0[SALT] < 0.25 * total { continue; }
        let seller = m.town;
        let (mut open, mut shut) = (open, world(seed, 200));
        shut.trade.closed.push((seller, shut.year + 1000));
        for _ in 0..12 { open.goods_year(&res); shut.goods_year(&res); }
        let price = |st: &State| -> f64 {
            let (mut sum, mut people) = (0.0, 0.0);
            for m in st.trade.markets.iter().filter(|m| m.town != seller && m.price.0[SALT] > 0.0) { let p = st.towns[m.town].pop; sum += p * m.price.0[SALT]; people += p; }
            sum / f64::max(people, 1.0)
        };
        let (was, now) = (price(&open), price(&shut));
        assert!(now >= was, "seed {seed}: with the roads of {} shut, salt is {now} a load in the rest of the world against {was}", open.towns[seller].name);
        let dearer = open.trade.markets.iter().zip(&shut.trade.markets).filter(|(a, b)| a.town != seller && a.price.0[SALT] > 0.0 && b.price.0[SALT] > 1.2 * a.price.0[SALT]).count();
        assert!(dearer >= 3, "seed {seed}: salt is a fifth dearer in only {dearer} towns");
        ratios.push(now / was);
        // and the closing ends: the gods' word runs out, and it is forgotten
        shut.trade.closed[0].1 = shut.year - 1;
        shut.goods_year(&res);
        assert!(shut.trade.closed.is_empty());
    }
    assert!(ratios.len() >= 3, "only {} of eight worlds have a salt seller with a quarter of the trade", ratios.len());
    ratios.sort_by(|a, b| a.total_cmp(b));
    let median = ratios[ratios.len() / 2];
    assert!(median > 1.2, "across {} worlds the price beyond a shut road rose only {median} times at the median: {ratios:?}", ratios.len());
}

/// Prices read the want that went without (rules 20): shut every road and quay of the largest town that buys its salt
/// and is fed with it, and its salt grows dearer year on year towards twice the base, while the towns that bought
/// their salt and were fed with it every year (and sold none on) grow no dearer. Under rules 19 the town cut off ended
/// each year holding no salt, as a fed town that used all it bought did, so its price crept to the base and stopped
/// there (seed 7 at 480 x 270, year 200: 0.20 of the base to 0.99 in twelve years, and no further). Its price may
/// ease only in a year its own want falls: a town starved of salt can shrink, and a price that reads unmet want follows
/// a smaller want down, a little behind it (rules 26: seed 5's town asks 11.5 loads and then 8.2, and its price, 6.4
/// times the base at year 6, eases 1% to 2% a year after it).
#[test]
fn a_town_cut_off_grows_dear_and_a_fed_town_does_not() {
    // every world tried is held to the claims for the town cut off; the search moves on only from a world with no
    // town fed with salt it bought, or fewer than three fed every year beside it, to compare (seed 5 first, the world
    // it was written for), so the test proves something whatever the rules have made of any one world's history
    let mut seen = Vec::new();
    for seed in [5u64, 1, 2, 3, 4, 6, 7, 8, 9, 10, 11, 12] {
        let mut st = world(seed, 200);
        let res = st.deposit_counts();
        let salt = RESOURCES.iter().position(|r| r.name == GOODS[SALT].deposit).unwrap();
        let base = GOODS[SALT].base;
        let town = st.trade.markets.iter().filter(|m| !res[m.town].iter().any(|x| x.0 == salt) && m.bought.0[SALT] > 0.0 && m.supply.0[SALT] >= 0.9)
            .max_by(|a, b| st.towns[a.town].pop.total_cmp(&st.towns[b.town].pop).then(b.town.cmp(&a.town))).map(|m| m.town);
        let Some(town) = town else { seen.push(format!("seed {seed}: no town fed with salt it bought")); continue };
        let name = st.towns[town].name.clone();
        st.trade.closed.push((town, st.year + 1000));
        // each market by its town, not its place in the list: a market can close, or open, in twelve years
        let start: Vec<(usize, f64)> = st.trade.markets.iter().map(|m| (m.town, m.price.0[SALT])).collect();
        let before = start.iter().find(|x| x.0 == town).unwrap().1;
        let mut fed = vec![true; start.len()];
        let mut was = before;
        let mut asked = st.trade.markets.iter().find(|m| m.town == town).unwrap().demand.0[SALT];
        for year in 1..=12 {
            st.goods_year(&res);
            let m = st.trade.markets.iter().find(|m| m.town == town).expect("the town cut off keeps its market");
            // it eats what it held in the first year, and then has none
            if year > 1 { assert_eq!(m.supply.0[SALT], 0.0, "year {year}: {name} is cut off and used salt"); }
            // it climbs, and holds where it settles (its asking moves a little as what is asked of it settles)
            if m.demand.0[SALT] >= asked {
                assert!(m.price.0[SALT] > 0.99 * was, "year {year}: {name} is cut off, asks no less ({asked} to {}), and its salt fell from {was} to {}",
                        m.demand.0[SALT], m.price.0[SALT]);
            }
            was = m.price.0[SALT];
            asked = m.demand.0[SALT];
            for (j, &(t, _)) in start.iter().enumerate() {
                let still = st.trade.markets.iter().find(|m| m.town == t).is_some_and(|m| m.bought.0[SALT] > 0.0 && m.supply.0[SALT] >= 0.9 && m.sold.0[SALT] == 0.0);
                if !still { fed[j] = false; }
            }
        }
        assert!(was > 1.8 * base && was > 1.5 * before, "{name} has gone twelve years without salt and pays {} times the base, against {} before", was / base, before / base);
        let fed: Vec<(usize, f64)> = start.iter().zip(&fed).filter(|(x, &f)| f && x.0 != town).map(|(x, _)| *x).collect();
        if fed.len() < 3 { seen.push(format!("seed {seed}: only {} towns fed with salt every year", fed.len())); continue; }
        let price_now = |t: usize| st.trade.markets.iter().find(|m| m.town == t).unwrap().price.0[SALT];
        let then = fed.iter().map(|x| x.1).sum::<f64>() / fed.len() as f64;
        let now = fed.iter().map(|x| price_now(x.0)).sum::<f64>() / fed.len() as f64;
        assert!(now <= 1.1 * then && now < base, "the {} towns fed every year pay {} times the base for salt, against {} before", fed.len(), now / base, then / base);
        st.check_invariants().unwrap();
        return;
    }
    panic!("no world had a town cut off with three fed beside it: {}", seen.join("; "));
}

/// Trade pays what it moved: every town's trade gain is its own market's sales and purchases of the year, so a town
/// that sold and bought nothing gains nothing from trade, and a realm's books are what crossed its borders.
#[test]
fn a_town_gains_from_trade_only_what_it_sold_and_bought() {
    let mut idle_seen = 0;
    for (seed, years) in [(5u64, 80i64), (2, 150), (3, 100), (6, 120), (8, 90)] {
        let st = world(seed, years);
        let (mut idle, mut busy) = (0, 0);
        for (t, town) in st.towns.iter().enumerate().filter(|(_, t)| t.alive) {
            let Some(m) = st.market_of(t) else {
                assert_eq!(town.trade_gain, 0.0, "seed {seed}: {} has no market and gains {} from trade", town.name, town.trade_gain);
                continue;
            };
            let dealt = m.sales + m.purchases;
            assert_eq!(town.trade_gain, GAIN * dealt, "seed {seed}: {} dealt {dealt} gold and gains {}", town.name, town.trade_gain);
            assert!((0.0..=10.0).contains(&town.trade), "seed {seed}: {} is busy {}", town.name, town.trade);
            if dealt == 0.0 {
                assert!(m.sold.sum() == 0.0 && m.bought.sum() == 0.0, "seed {seed}: {} moved goods worth nothing", town.name);
                assert_eq!(town.trade_gain, 0.0);
                idle += 1;
            } else {
                busy += 1;
            }
        }
        assert!(busy > 0, "seed {seed}: no town traded");
        // the sales of the year add up: every gold one town sold, another bought
        let (sold, bought): (f64, f64) = (st.trade.markets.iter().map(|m| m.sales).sum(), st.trade.markets.iter().map(|m| m.purchases).sum());
        assert!((sold - bought).abs() <= 1e-9 * sold.max(1.0) && (sold - st.trade.value).abs() <= 1e-9 * sold.max(1.0), "seed {seed}: sold {sold}, bought {bought}, value {}", st.trade.value);
        // a realm's books are what crossed its borders (or nothing, for one that had no ruler to keep them that year)
        let mut kept = 0;
        for r in &st.trade.realms {
            let k = &st.realms[r.realm];
            if k.trade_val == 0.0 && k.partners == 0 { continue; }
            assert_eq!((k.trade_val, k.trade_net, k.partners), (r.exports + r.imports, r.exports - r.imports, r.partners), "seed {seed}: the books of {}", k.name);
            kept += 1;
        }
        assert!(kept > 0, "seed {seed}: no realm traded across a border");
        idle_seen += idle;
    }
    // the case the test is named for: a market that sold and bought nothing (under rules 20 one on seed 5 and two on
    // seed 2; rules 24's thinner granaries send more towns to market, so three more worlds are looked in)
    assert!(idle_seen > 0, "no town with a market sold and bought nothing, so a town that dealt nothing was never seen");
}

/// With its markets asleep a world trades nothing, so no town gains from trade, none is busy, no port earns
/// carriage and no crown takes customs.
#[test]
fn a_world_whose_markets_sleep_gains_nothing_from_trade() {
    let (s, i) = seed_state(5);
    let mut st = State::new_world(W, H, s, i);
    st.trade.asleep = true;
    st.run_years(60);
    assert!(st.trade.markets.is_empty());
    assert!(st.towns.iter().all(|t| t.trade_gain == 0.0 && t.trade == 0.0), "a town gained from a trade that never happened");
    assert!(st.realms.iter().all(|k| k.trade_val == 0.0 && k.trade_net == 0.0 && k.partners == 0));
}

/// A world saved by the build before the markets (snapshot format 2) opens with none, and has them the next year.
#[test]
fn a_world_saved_before_trade_opens() {
    let bytes = include_bytes!("data/before-trade.snap");
    let (mut st, head) = State::from_snapshot(bytes).unwrap_or_else(|e| panic!("the old snapshot does not open: {e}"));
    assert_eq!((head.format, head.year), (2, 15));
    assert!(st.trade.markets.is_empty() && st.trade.hist.is_empty());
    st.run_years(10);
    st.check_invariants().unwrap();
    let living = st.towns.iter().filter(|t| t.alive).count();
    assert!(living > 0 && st.trade.markets.len() >= living.saturating_sub(2) && st.trade.hist[0].len() == 10, "{} markets for {living} towns", st.trade.markets.len());
    // written again it is a snapshot of this build's format, and is the same world read back
    let again = st.to_snapshot("");
    let (back, head) = State::from_snapshot(&again).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(head.format, _core::snapshot::SNAPSHOT_FORMAT);
    assert!(back.to_snapshot("") == again);
}

/// A strategic good is a supply, not a deposit (rules 12). A realm with no iron on its land, whose seat bought iron
/// and met half its want of it, has iron to make Steel and arm with; one whose seat bought none and had none does not.
/// Both are looked for in real worlds, and the test fails if either is never found, so it cannot pass on an empty
/// world.
#[test]
fn a_realm_that_buys_iron_has_it_and_one_that_buys_none_does_not() {
    let iron = RESOURCES.iter().position(|r| r.name == "iron").unwrap();
    assert_eq!(good_of("iron"), Some(IRON));
    let (mut bought, mut none) = (0, 0);
    for seed in 1..=6 {
        let mut st = world(seed, 80);
        // what the next year begins with: each realm's supply as the year just run left it
        st.realm_resources();
        for (k, r) in st.realms.iter().enumerate() {
            if r.extinct || r.held.contains(&iron) { continue; }
            let seat = st.capital_of(k);
            let Some(m) = st.market_of(seat) else { continue };
            if st.towns[seat].pop <= 0.0 { continue; }
            let (got, met, kept) = (m.bought.0[IRON], m.supply.0[IRON], m.stock.0[IRON]);
            if got > 0.0 && met >= 0.5 {
                assert!(r.supplied & (1 << IRON) != 0 && r.has_resource("iron"),
                        "seed {seed}: {} holds no iron and its seat bought {got:.1} loads, half its want and more, yet it has none", r.name);
                bought += 1;
            } else if got == 0.0 && met == 0.0 && kept == 0.0 {
                assert!(r.supplied & (1 << IRON) == 0 && !r.has_resource("iron"),
                        "seed {seed}: {} holds no iron and its seat bought none and kept none, yet it has iron", r.name);
                none += 1;
            }
        }
        if bought > 0 && none > 0 { break; }
    }
    assert!(bought > 0, "no realm without iron bought enough of it: the test proved nothing");
    assert!(none > 0, "every realm without iron bought some: the test proved nothing of the realm that buys none");
}

/// Food a town bought is eaten (rules 13). A year of a real world is grown twice from one snapshot, once with its
/// markets awake and once asleep. Before the towns eat, the markets change nothing but the food they bought and sold,
/// so a town whose harvest failed (it goes hungry with the markets asleep) and whose market bought food has more on
/// its table awake, by exactly what it bought, or `BOUGHT_MOST` of its need where it bought more, and is less hungry
/// for it; a hungry town whose market bought none has no more. The greatest town of each landmass is left out: as a
/// great market its grain from the towns about it is in its market's books too, and on its table either way. So is a
/// town that began the year with grain in its granary: salt keeps a granary (rules 15), and its salt is read from the
/// market awake and as the mean town's asleep, so what it kept differs by more than a little bought food under the
/// thin granaries of rules 24. Both
/// kinds of town are looked for, and the test fails if either is never found, so it cannot pass on an empty world.
#[test]
fn a_hungry_town_eats_the_food_its_market_bought_and_no_more() {
    let (mut fed, mut capped, mut none) = (0, 0, 0);
    'seeds: for seed in 1..=6u64 {
        let mut st = world(seed, 60);
        for _ in 0..60 {
            let at = st.to_snapshot("");
            let (mut awake, _) = State::from_snapshot(&at).unwrap_or_else(|e| panic!("{e}"));
            let (mut asleep, _) = State::from_snapshot(&at).unwrap_or_else(|e| panic!("{e}"));
            asleep.trade.asleep = true;
            let need: Vec<f64> = awake.towns.iter().map(|t| if t.alive && t.granary.unwrap_or(0.0) <= 0.0 { t.pop } else { 0.0 }).collect();
            let mut greatest: Vec<(i32, usize)> = vec![];
            for (t, s) in awake.towns.iter().enumerate().filter(|(_, s)| s.alive) {
                match greatest.iter_mut().find(|g| g.0 == s.landmass) { Some(g) => if s.pop > awake.towns[g.1].pop { g.1 = t }, None => greatest.push((s.landmass, t)) }
            }
            awake.run_years(1);
            asleep.run_years(1);
            for m in &awake.trade.markets {
                let t = m.town;
                if t >= need.len() || need[t] <= 0.0 || greatest.iter().any(|g| g.1 == t) { continue; }
                let (a, b) = (&awake.towns[t], &asleep.towns[t]);
                if b.famine <= 0.0 { continue; }
                let bought = m.bought.0[GRAIN] + m.bought.0[FISH] + m.bought.0[MEAT];
                if bought > 0.0 {
                    let most = BOUGHT_MOST * need[t];
                    let ate = bought.min(most);
                    assert!((a.fed - ate).abs() <= 1e-9 * ate.max(1.0), "seed {seed} year {}: {} bought {bought} loads of food, the most it may eat is {most}, and it ate {}", awake.year, a.name, a.fed);
                    assert!((a.food - b.food - ate).abs() <= 1e-9 * a.food.max(1.0),
                            "seed {seed} year {}: {} bought {ate} loads to eat, yet it had {} on its table, and {} without its market", awake.year, a.name, a.food, b.food);
                    assert!(a.famine < b.famine, "seed {seed} year {}: {} ate {ate} loads it bought and was no less hungry ({} against {})", awake.year, a.name, a.famine, b.famine);
                    fed += 1;
                    if bought > most { capped += 1; }
                } else {
                    assert!(a.fed == 0.0 && a.food == b.food, "seed {seed} year {}: {} bought no food, yet it had {} on its table against {} without its market", awake.year, a.name, a.food, b.food);
                    none += 1;
                }
            }
            st = awake;
            if fed >= 3 && capped > 0 && none > 0 { break 'seeds; }
        }
    }
    assert!(fed > 0, "no town that went hungry bought food: the test proved nothing");
    assert!(capped > 0, "no hungry town bought more food than it may eat: the test proved nothing of the bound");
    assert!(none > 0, "every town that went hungry bought food: the test proved nothing of the town that buys none");
}

/// A town's burghers are happier for the comforts its market met above the world's mean town, by the term, and less
/// happy below it; the terms sum to nought over the towns whose moods are set, so the world as a whole is no happier
/// and only who is happy changes. The year's moods are set twice from one state, once reading the markets and once
/// with them asleep (when every town reads as the mean town); the difference is the term, as far as a mood moves in a
/// year (three tenths of the way). Towns above and below the mean are both looked for, so it cannot pass on a world
/// where every town is the mean. Every other share a rule of comfort reads sums to nought the same way.
#[test]
fn a_town_supplied_with_comforts_above_the_world_is_happier_and_the_world_is_not() {
    let at = world(1, 80).to_snapshot("");
    let (mut read, _) = State::from_snapshot(&at).unwrap_or_else(|e| panic!("{e}"));
    let (mut asleep, _) = State::from_snapshot(&at).unwrap_or_else(|e| panic!("{e}"));
    asleep.trade.asleep = true;
    let towns: Vec<usize> = (0..read.realms.len()).filter(|&k| read.active(k)).flat_map(|k| read.alive_towns_of(k)).collect();
    let (comforts, wares) = (read.above_mean(&towns, Reads::Comforts, false), read.above_mean(&towns, Reads::Wares, false));
    read.moods_year();
    asleep.moods_year();
    let (mut above, mut below, mut sum, mut scale) = (0, 0, 0.0, 0.0);
    for (i, &t) in towns.iter().enumerate() {
        let term = COMFORT_MOOD * comforts[i] + WARES_MOOD * wares[i];
        let moved = read.towns[t].mood_b - asleep.towns[t].mood_b;
        let name = &read.towns[t].name;
        assert!((moved - 0.3 * term).abs() <= 1e-9 * (1.0 + term.abs()),
                "{name}'s comforts stand {:+.3} and its wares {:+.3} against the mean town's, a term of {term:+.3}, yet its burghers' mood moved {moved:+.4}", comforts[i], wares[i]);
        if comforts[i] > 0.05 && term > 0.0 { assert!(moved > 0.0, "{name} is supplied above the mean and no happier"); above += 1; }
        if comforts[i] < -0.05 && term < 0.0 { assert!(moved < 0.0, "{name} is supplied below the mean and no less happy"); below += 1; }
        sum += term;
        scale += term.abs();
    }
    assert!(above > 0, "no town was supplied with comforts above the mean: the test proved nothing");
    assert!(below > 0, "no town was supplied with comforts below the mean: the test proved nothing");
    assert!(sum.abs() <= 1e-9 * scale.max(1.0), "the comforts' terms sum to {sum} over the world, not nought");
    let live: Vec<usize> = (0..read.towns.len()).filter(|&t| read.towns[t].alive).collect();
    for r in [Reads::Comforts, Reads::Wares, Reads::Luxuries, Reads::Salt, Reads::Herbs, Reads::Building] {
        for people in [false, true] {
            let x = read.above_mean(&live, r, people);
            let w: Vec<f64> = live.iter().map(|&t| if read.market_of(t).is_some() { if people { read.towns[t].pop } else { 1.0 } } else { 0.0 }).collect();
            let (s, a): (f64, f64) = x.iter().zip(&w).fold((0.0, 0.0), |(s, a), (x, w)| (s + x * w, a + (x * w).abs()));
            assert!(s.abs() <= 1e-9 * a.max(1.0), "{r:?} above the mean sums to {s} over the world, not nought");
        }
    }
}

/// Rules 19: coin moves with every sale a town with coin makes, and none is made or lost by it. Over a market year
/// (`goods_year`, then `trade_year`, which pays the tolls to the crowns) each town's coin moves by `Market.coin`, the
/// towns' coin and the crowns' gold change, between them, by nothing, and a town of a realm that strikes coin pays out
/// no more than its coin and its credit. A town that barters pays in kind: it pays no toll and no coin, however much
/// more it bought than it sold, and only takes in coin from towns with coin that buy of it. The great market's grain
/// is paid in coin by a city with coin, out of what its purse has left, and its sellers take what it pays; a city that
/// barters pays none.
///
/// Small worlds strike no coin in their first three centuries, so the humans are given Coinage at year 150 and the
/// world runs sixty years on: their mints seed their towns, and the other peoples still barter. (Thirty years were
/// enough under rules 16; under rules 19 no coined town of seed 2 is held to its purse that early.)
#[test]
fn coin_moves_with_trade_and_none_is_made_or_lost() {
    use _core::trade::coin_purse;
    let coin = |st: &State| -> Vec<f64> { st.towns.iter().map(|t| t.coin.unwrap_or(0.0)).collect() };
    let gold = |st: &State| -> f64 { st.realms.iter().map(|k| k.gold).sum() };
    // the books are checked in every world tried; the search stops at the first world that holds a coined town to its
    // purse, takes a toll, and has a bartering town buy and one buy more than it sold, so the test proves something
    // whatever the rules have made of any one world's history (seed 2 first, the world it was written for)
    let mut seen = Vec::new();
    let (mut st, coined) = 'seeds: {
        for seed in [2u64, 1, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12] {
            let mut st = world(seed, 150);
            st.cultures[0].innovations.insert("Coinage");
            st.run_years(60);
            let coined = st.coined();
            let res = st.deposit_counts();
            let n = st.towns.len();
                // what each town held, and could pay out before it took anything in, as the market opened
                let before = coin(&st);
                let purse: Vec<f64> = (0..n).map(|t| coin_purse(st.towns[t].coin, st.towns[t].income)).collect();
                let gold_before = gold(&st);
                st.goods_year(&res);
                let after = coin(&st);
                let (mut limited, mut tolled, mut bartered, mut in_debt) = (0, 0, 0, 0);
                let mut moved = 0.0f64;
                for m in &st.trade.markets {
                    let (t, s) = (m.town, &st.towns[m.town]);
                    let scale = 1e-9 * (m.sales + m.purchases + before[t].abs() + 1.0);
                    assert!((after[t] - before[t] - m.coin).abs() <= scale, "{}'s coin moved {} where its market took in {} net", s.name, after[t] - before[t], m.coin);
                    if coined[s.realm] {
                        assert!(-m.coin <= purse[t].max(0.0) + scale, "{} paid out {} net with {} to spend", s.name, -m.coin, purse[t]);
                        if m.short > 0.0 { limited += 1; }
                        if m.tolls > 0.0 { tolled += 1; }
                    } else {
                        // it pays in kind: no toll and no coin, and what coin it takes in is for what it sold
                        assert!(m.tolls == 0.0 && m.short == 0.0, "{} barters, yet paid {} in tolls and fell {} short", s.name, m.tolls, m.short);
                        assert!(m.coin >= 0.0 && m.coin <= m.sales + scale, "{} barters, bought {} and sold {}, yet its coin moved {}", s.name, m.purchases, m.sales, m.coin);
                        if m.purchases > 0.0 { bartered += 1; }
                        if m.purchases > m.sales { in_debt += 1; }
                    }
                    moved += m.sales;
                }
                // every coin that left a town went to another or to a crown as a toll: once the crowns have taken them, nothing
                let customs: f64 = st.trade.realms.iter().map(|r| r.customs).sum();
                let tolls: f64 = st.trade.markets.iter().map(|m| m.tolls).sum();
                let towns_moved: f64 = (0..n).map(|t| after[t] - before[t]).sum();
                assert!((customs - tolls).abs() <= 1e-9 * (moved + 1.0), "the towns paid {tolls} in tolls and the crowns are owed {customs}");
                assert!((towns_moved + tolls).abs() <= 1e-9 * (moved + 1.0), "the towns' coin moved {towns_moved} on {moved} of sales, with {tolls} in tolls");
                st.trade_year();
                let world_moved = coin(&st).iter().sum::<f64>() - before.iter().sum::<f64>() + gold(&st) - gold_before;
                assert!(world_moved.abs() <= 1e-9 * (moved + 1.0), "the world's coin and gold moved {world_moved} on {moved} of sales");
            if limited > 0 && tolled > 0 && bartered > 0 && in_debt > 0 { break 'seeds (st, coined); }
            seen.push(format!("seed {seed}: {limited} held to their purse, {tolled} tolled, {bartered} bartered, {in_debt} in debt"));
        }
        panic!("no world proved anything: {}", seen.join("; "));
    };
    // the great market: a city with coin pays its sellers what its purse has left, and its sellers take it. Here it
    // owes for a million loads from each, more than any purse holds, so it pays all it has left and the rest comes
    // unpaid. A city that barters pays nothing
    let left_of = |st: &State, t: usize| coin_purse(st.towns[t].coin, st.towns[t].income).max(0.0);
    let mut cities = 0;
    for with_coin in [true, false] {
        let Some(city) = st.trade.markets.iter().map(|m| m.town).filter(|&t| coined[st.towns[t].realm] == with_coin)
            .max_by(|&a, &b| left_of(&st, a).total_cmp(&left_of(&st, b)).then(b.cmp(&a))) else { continue };
        let sellers: Vec<usize> = st.trade.markets.iter().map(|m| m.town).filter(|&t| t != city && st.towns[t].landmass == st.towns[city].landmass).take(3).collect();
        if sellers.is_empty() { continue; }
        cities += 1;
        let moves: Vec<(usize, usize, f64)> = sellers.iter().map(|&t| (t, city, 1e6)).collect();
        let (before, left) = (coin(&st), left_of(&st, city));
        st.grain_market_books(&moves);
        let after = coin(&st);
        let paid = before[city] - after[city];
        let took: f64 = sellers.iter().map(|&t| after[t] - before[t]).sum();
        if with_coin {
            assert!(left > 0.0 && (paid - left).abs() <= 1e-9 * left, "{} paid {paid} for grain with {left} left to spend", st.towns[city].name);
            assert!((paid - took).abs() <= 1e-9 * paid, "{} paid {paid} for grain and its sellers took {took}", st.towns[city].name);
        } else {
            assert!(paid == 0.0 && took == 0.0, "{} barters, yet paid {paid} for grain and its sellers took {took}", st.towns[city].name);
        }
    }
    assert_eq!(cities, 2, "no city with coin and no city that barters had neighbours to buy grain of");
    st.check_invariants().unwrap();
}

/// The coin round (rules 19): a crown that strikes coin pays `PAID_IN` of what it spent at home into its towns' coin,
/// shared by their people, and takes `TAKEN` of its taxes in coin from the towns that hold it, by what each holds; every
/// town's debt for goods that is left eases by `EASE`, written off. What it paid to its lenders reaches no town. The towns' coin
/// moves by exactly what the coin books say, and no crown's gold moves: its books already hold the spending and the taxes.
#[test]
fn the_crowns_pay_coin_into_their_towns_and_the_coin_books_hold_every_coin() {
    use _core::people::NONE;
    use _core::stewardship::{EASE, PAID_IN, TAKEN, TAKEN_MOST};
    let mut st = world(2, 150);
    st.cultures[0].innovations.insert("Coinage");
    st.run_years(30);
    let k = (0..st.realms.len()).filter(|&k| st.active(k) && st.realms[k].credit.is_some())
        .max_by_key(|&k| (st.alive_towns_of(k).len(), std::cmp::Reverse(k))).expect("no realm strikes coin");
    let towns = st.alive_towns_of(k);
    assert!(towns.len() > 1 && towns.iter().all(|&t| st.towns[t].coin.is_some()), "{} has too few towns with coin", st.realms[k].name);
    // its smallest town at the floor of its credit, so a debt is left after the round to ease
    let poor = *towns.iter().min_by(|&&a, &&b| st.towns[a].pop.total_cmp(&st.towns[b].pop).then(a.cmp(&b))).unwrap();
    st.towns[poor].coin = Some(-_core::trade::CREDIT * st.towns[poor].income.max(1.0));
    let (spent, taxes) = (1000.0, 800.0);
    st.books.push((k, "army upkeep", -0.6 * spent, String::new(), NONE));
    st.books.push((k, "buildings", -0.4 * spent, String::new(), NONE));
    st.books.push((k, "interest", -500.0, String::new(), NONE));
    st.books.push((k, "taxes", taxes, String::new(), NONE));
    let coin = |st: &State| -> Vec<f64> { st.towns.iter().map(|t| t.coin.unwrap_or(0.0)).collect() };
    let gold = |st: &State| -> Vec<f64> { st.realms.iter().map(|r| r.gold).collect() };
    let (before, books, gold_before) = (coin(&st), st.coin_books, gold(&st));
    st.coin_round();
    let after = coin(&st);
    let [paid, taken, eased] = std::array::from_fn(|j| st.coin_books[j] - books[j]);
    let have: f64 = towns.iter().map(|&t| before[t].max(0.0)).sum();
    let people: f64 = towns.iter().map(|&t| st.towns[t].pop).sum();
    let scale = 1e-9 * (spent + taxes + before.iter().map(|c| c.abs()).sum::<f64>());
    assert!((paid - PAID_IN * spent).abs() <= scale, "{} spent {spent} at home and paid {paid} into its towns", st.realms[k].name);
    assert!((taken - (TAKEN * taxes).min(TAKEN_MOST * have)).abs() <= scale, "{} took {taken} of {taxes} in taxes in coin", st.realms[k].name);
    let mut debtors = 0;
    for (t, s) in st.towns.iter().enumerate() {
        // the crown's round first, then the debt that is left eases
        let round = if towns.contains(&t) { paid * s.pop / people - if have > 0.0 { taken * before[t].max(0.0) / have } else { 0.0 } } else { 0.0 };
        let owed = before[t] + round;
        let want = round + if s.alive && owed < 0.0 { debtors += 1; -EASE * owed } else { 0.0 };
        assert!((after[t] - before[t] - want).abs() <= scale, "{}'s coin moved {} where its books say {want}", s.name, after[t] - before[t]);
    }
    let moved: f64 = after.iter().sum::<f64>() - before.iter().sum::<f64>();
    assert!((moved - (paid - taken + eased)).abs() <= scale, "the towns' coin moved {moved}: {paid} paid in, {taken} taken in, {eased} written off");
    assert_eq!(gold(&st), gold_before, "the coin round moved a crown's gold");
    assert!(paid > 0.0 && taken > 0.0 && debtors > 0 && eased > 0.0,
            "{paid} was paid in, {taken} taken in, and {debtors} towns owed {eased} for goods after it: the test proved nothing");
    st.check_invariants().unwrap();
}
