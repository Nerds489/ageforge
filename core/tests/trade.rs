//! The markets (`trade`, `goods`): goods are neither made from nothing nor lost, a market holds only numbers a market
//! can, the markets are bounded by the living towns, prices hold still in a still world and answer a shut road, and
//! the market is dark: a world grown with it is the world grown without it.

use _core::engine::seed_state;
use _core::goods::{good_of, loading_order, Goods, G, GOODS, SALT};
use _core::snapshot::{Reader, Snap};
use _core::state::State;
use _core::tables::RESOURCES;
use _core::trade::{Way, HOPS, LANES, RING};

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
/// holds (so a regenerated table cannot orphan a good), and numbers in range.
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
        let rt = st.trade_routes();
        assert_eq!(st.trade.markets.len(), if years > 0 { rt.towns.len() } else { 0 }, "seed {seed} at {w} x {h}");
        let res = st.deposit_counts();
        st.goods_year(&res);
        st.check_invariants().unwrap_or_else(|e| panic!("seed {seed} at {w} x {h}: {e}"));
    }
}

/// The first pillar: every load was made somewhere and was used, spoiled, lost on the way, dropped with a fallen town,
/// or is still held. Checked for every good in every year of three centuries of two worlds.
#[test]
fn goods_are_neither_made_from_nothing_nor_lost() {
    for seed in [1u64, 4] {
        let (s, i) = seed_state(seed);
        let mut st = State::new_world(W, H, s, i);
        let mut before = held(&st);
        let mut sold = 0.0;
        for _ in 0..300 {
            st.run_years(1);
            let (t, now) = (&st.trade, held(&st));
            for g in 0..G {
                let (inn, out) = (before[g] + t.made.0[g], t.used.0[g] + t.spoiled.0[g] + t.lost.0[g] + t.dropped.0[g] + now[g]);
                assert!((inn - out).abs() <= 1e-9 * (1.0 + inn.abs()), "seed {seed} year {}: {} does not balance: {inn} in, {out} out", st.year, GOODS[g].name);
                assert!(t.moved.0[g] <= t.made.0[g] + before[g] + 1e-9, "seed {seed} year {}: more {} was sold than there was", st.year, GOODS[g].name);
            }
            sold += t.value;
            before = now;
        }
        assert!(sold > 0.0, "seed {seed}: nothing was sold from one town to another in three centuries");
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
/// rings of history, the busiest lanes of one year, books for the realms that hold a town.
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
#[test]
fn a_shut_road_raises_the_price_beyond_it() {
    let open = world(1, 200);
    let res = open.deposit_counts();
    let salt = RESOURCES.iter().position(|r| r.name == GOODS[SALT].deposit).unwrap();
    // the salt town most is asked of
    let seller = open.trade.markets.iter().filter(|m| res[m.town].iter().any(|x| x.0 == salt))
        .max_by(|a, b| a.demand.0[SALT].total_cmp(&b.demand.0[SALT])).map(|m| m.town).expect("seed 1 has a town with salt");
    let (mut open, mut shut) = (open, world(1, 200));
    shut.trade.closed.push((seller, shut.year + 1000));
    for _ in 0..12 { open.goods_year(&res); shut.goods_year(&res); }
    let price = |st: &State| -> (f64, f64) {
        let (mut sum, mut people, mut most) = (0.0, 0.0, 0.0f64);
        for m in st.trade.markets.iter().filter(|m| m.town != seller && m.price.0[SALT] > 0.0) { let p = st.towns[m.town].pop; sum += p * m.price.0[SALT]; people += p; most = most.max(m.price.0[SALT]); }
        (sum / f64::max(people, 1.0), most)
    };
    let (was, now) = (price(&open).0, price(&shut).0);
    assert!(now > 1.02 * was, "with the roads of {} shut, salt is {now} a load in the rest of the world against {was}", open.towns[seller].name);
    let dearer = open.trade.markets.iter().zip(&shut.trade.markets).filter(|(a, b)| a.town != seller && a.price.0[SALT] > 0.0 && b.price.0[SALT] > 1.2 * a.price.0[SALT]).count();
    assert!(dearer >= 3, "salt is a fifth dearer in only {dearer} towns");
    // and the closing ends: the gods' word runs out, and it is forgotten
    shut.trade.closed[0].1 = shut.year - 1;
    shut.goods_year(&res);
    assert!(shut.trade.closed.is_empty());
}

/// The market is dark: it reads the world and writes only its own state. A world grown with the markets asleep is,
/// but for the markets, the world grown with them awake, to the last bit and the last random draw.
#[test]
fn the_dark_market_changes_nothing() {
    for (seed, years) in [(5u64, 80i64), (2, 150)] {
        let (s, i) = seed_state(seed);
        let mut asleep = State::new_world(W, H, s, i);
        asleep.trade.asleep = true;
        asleep.run_years(years);
        let mut awake = world(seed, years);
        assert!(asleep.trade.markets.is_empty() && !awake.trade.markets.is_empty());
        assert_eq!((awake.rng.state, awake.mind_rng.state), (asleep.rng.state, asleep.mind_rng.state), "seed {seed}: the market drew a number");
        assert_eq!(awake.log, asleep.log, "seed {seed}: the chronicles differ");
        awake.trade = Default::default();
        asleep.trade = Default::default();
        assert!(awake.to_snapshot("") == asleep.to_snapshot(""), "seed {seed}: the market changed the world outside itself");
    }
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
