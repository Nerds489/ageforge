//! The grain stores (rules 24): the town's granary holds a few months and loses a seventh of it a year, its merchants
//! carry a few hundredths of a year's need from a full harvest to a lean one and no more, and the crown's granary at
//! its seat is opened in a dear year and booked. That every store balances against its books every year is checked
//! with the market's own books (`tests/trade.rs` `goods_are_neither_made_from_nothing_nor_lost`).

use _core::economy::{MERCHANT_CAP, PUBLIC_YEARS};
use _core::engine::seed_state;
use _core::people::NONE;
use _core::state::State;

const W: usize = 120;
const H: usize = 68;

fn world(seed: u64, years: i64) -> State {
    let (s, i) = seed_state(seed);
    let mut st = State::new_world(W, H, s, i);
    st.run_years(years);
    st
}

fn people(st: &State) -> f64 { st.towns.iter().filter(|t| t.alive).map(|t| t.pop).sum() }
fn merchants(st: &State) -> f64 { st.towns.iter().filter(|t| t.alive).map(|t| t.merchant_grain).sum() }

/// The carryover band: in the ordinary years of three worlds (those whose share of towns in famine is at or under the
/// run's median), the world's merchants hold between 1% and 6% of a year's grain want, the record's "about 2%, below
/// 5%". A town in famine has had its merchants' grain sold into it: it holds none at the year's end.
#[test]
fn merchants_carry_a_few_hundredths_of_a_year_and_a_dear_year_empties_them() {
    for seed in [1u64, 4, 7] {
        let mut st = world(seed, 50);
        let mut years: Vec<(f64, f64)> = vec![];
        let mut famines = 0;
        for _ in 0..250 {
            st.run_years(1);
            let live: Vec<usize> = (0..st.towns.len()).filter(|&t| st.towns[t].alive).collect();
            let hungry: Vec<usize> = live.iter().copied().filter(|&t| st.towns[t].famine > 0.0).collect();
            for &t in &hungry {
                let s = &st.towns[t];
                assert!(s.merchant_grain <= 0.01 * s.pop, "seed {seed} year {}: {} starves while its merchants hold {:.0} for {:.0} people", st.year, s.name, s.merchant_grain, s.pop);
            }
            famines += hungry.len();
            years.push((hungry.len() as f64 / live.len().max(1) as f64, merchants(&st) / people(&st).max(1.0)));
        }
        let mut f: Vec<f64> = years.iter().map(|y| y.0).collect();
        f.sort_by(|a, b| a.total_cmp(b));
        let median = f[f.len() / 2];
        let ordinary: Vec<f64> = years.iter().filter(|y| y.0 <= median).map(|y| y.1).collect();
        let carried = ordinary.iter().sum::<f64>() / ordinary.len() as f64;
        assert!((0.01..=0.06).contains(&carried), "seed {seed}: merchants carry {:.2}% of a year's grain want in ordinary years", 100.0 * carried);
        assert!(famines > 0, "seed {seed}: no town starved in 250 years, so the test proved nothing of a dear year");
    }
}

/// No runaway: over a thousand years the world's merchant stock never passes its cap and does not trend up (its share
/// of a year's want: its mean
/// over the last third of the run is within a hundredth of its mean over the middle third).
#[test]
fn merchant_stock_does_not_run_away() {
    let mut st = world(2, 0);
    let mut share = vec![];
    for _ in 0..1000 {
        let before = people(&st);
        st.run_years(1);
        let x = merchants(&st) / people(&st).max(1.0);
        // the cap is on the people at the year's eating, which war, plague and famine move on both sides of it: a
        // quarter more than the cap on the more of last year's people and this year's is what no hoard reaches
        let most = 1.25 * MERCHANT_CAP * before.max(people(&st));
        assert!(merchants(&st) <= most, "year {}: merchants hold {:.0}, past the cap of {:.0}", st.year, merchants(&st), most);
        share.push(x);
    }
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    let (middle, last) = (mean(&share[333..666]), mean(&share[666..]));
    assert!(last - middle < 0.01, "merchants held {:.2}% of a year's want in years 334 to 666 and {:.2}% in 667 to 1,000", 100.0 * middle, 100.0 * last);
    assert!(st.store_books[0][0] > 0.0 && st.store_books[0][1] > 0.0, "in a thousand years merchants bought {} and sold {}", st.store_books[0][0], st.store_books[0][1]);
}

/// A dear year at the seat: a realm loses its whole harvest, its seat's own granary is empty and its roads are shut,
/// so neither the realm's towns nor the landmass's grain market can feed it (a realm feeds its seat first, and a
/// small seat is fed by its towns even in a year that takes four fifths of the harvest). Its crown, holding a full
/// granary, sells the seat what it lacks from the store, at its usual price less the discount, booked as "granary
/// sold"; the seat eats more than its twin with an empty store. Seed 2's peoples are given Coinage at year 150 and the
/// world runs sixty years on, so their seats hold coin to pay with.
#[test]
fn a_dear_year_at_the_seat_opens_the_crowns_granary() {
    let mut st = world(2, 150);
    for c in st.cultures.iter_mut() { c.innovations.insert("Coinage"); }
    st.run_years(60);
    // the realms whose seat holds coin, the greatest seat first; the test reads the first whose seat goes short in the
    // dear year without its crown's store (a small seat can be fed by its own granary and its towns' dues alone)
    let mut realms: Vec<usize> = (0..st.realms.len()).filter(|&k| st.active(k) && st.capital_of(k) != NONE && st.towns[st.capital_of(k)].coin.is_some_and(|c| c > 0.0)).collect();
    assert!(!realms.is_empty(), "no realm's seat holds coin");
    realms.sort_by(|&a, &b| st.towns[st.capital_of(b)].pop.total_cmp(&st.towns[st.capital_of(a)].pop).then(a.cmp(&b)));
    let snap = st.to_snapshot("");
    let mut seen = Vec::new();
    for k in realms {
        let seat = st.capital_of(k);
        let twin = |full: bool| {
            let (mut st, _) = State::from_snapshot(&snap).unwrap();
            st.realms[k].public_grain = if full { PUBLIC_YEARS * st.towns[seat].pop } else { 0.0 };
            // its own granary empty and its roads shut (so the landmass's grain market cannot feed it either), so what it
            // lacks is the crown's to sell
            if st.towns[seat].granary.is_some() { st.towns[seat].granary = Some(0.0); }
            let y = st.year;
            st.trade.closed.push((seat, y + 1));
            st.god_harvest.retain(|g| g.0 != k);
            st.god_harvest.push((k, 0.0, st.year + 1));
            st
        };
        let (mut full, mut empty) = (twin(true), twin(false));
        let (held, sold_before) = (full.realms[k].public_grain, full.store_books[1][1]);
        full.run_years(1);
        empty.run_years(1);
        if empty.towns[seat].food >= empty.towns[seat].pop {
            seen.push(format!("{} ate {} of {}", empty.towns[seat].name, empty.towns[seat].food, empty.towns[seat].pop));
            continue;
        }
        let sold = full.store_books[1][1] - sold_before;
        assert!(sold > 0.0 && full.realms[k].public_grain < held, "{}'s seat {} lost its harvest and its crown sold {sold} of {held}", full.realms[k].name, full.towns[seat].name);
        let booked = full.ledger.get(&(full.year, k)).and_then(|row| row.iter().find(|x| x.0 == "granary sold")).map_or(0.0, |x| x.1);
        assert!(booked > 0.0, "{} sold {sold} from its granary and booked {booked}", full.realms[k].name);
        assert!(full.towns[seat].famine <= empty.towns[seat].famine && full.towns[seat].food > empty.towns[seat].food,
                "{} ate {} (famine {}) with its crown's granary and {} (famine {}) without", full.towns[seat].name, full.towns[seat].food, full.towns[seat].famine, empty.towns[seat].food, empty.towns[seat].famine);
        full.check_invariants().unwrap();
        return;
    }
    panic!("no seat went short in its dear year: {}", seen.join("; "));
}
