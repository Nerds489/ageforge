//! The work budget of a small world: what two centuries may cost in processor time and in things kept.
//!
//! Nothing here reads a wall clock, so a busy machine cannot fail it. Time is the processor time this thread was
//! given (Linux's `/proc/thread-self/schedstat`), and it is weighed against a fixed piece of arithmetic done on the
//! same thread a moment before, so a slow machine is slow at both and the ratio stays put. The limits are about three
//! times what the world costs today: this is a guard against a year becoming several times dearer, not a benchmark.
//! Smaller drifts belong to the measured runs, not to a pass or a fail.

use _core::engine::seed_state;
use _core::rng::Pcg64;
use _core::state::State;

/// Processor time this thread has used, in nanoseconds; `None` where the kernel does not say (not Linux).
/// The tests here time themselves, so they take turns: run side by side (as `cargo test` runs a file's tests), each
/// slows the other through the cache and the core they share, and its own thread's time reads dearer for it.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn cpu_ns() -> Option<u64> {
    std::fs::read_to_string("/proc/thread-self/schedstat").ok()?.split_whitespace().next()?.parse().ok()
}

/// Twenty million draws from the world's own generator: the yardstick a century is weighed against. The least of
/// three, since the first is the one most likely to be measured cold.
fn yardstick() -> Option<u64> {
    let mut least = u64::MAX;
    for _ in 0..3 {
        let t = cpu_ns()?;
        let mut g = Pcg64::from_state(7, 11);
        let mut x = 0.0;
        for _ in 0..20_000_000 { x += g.random(); }
        std::hint::black_box(x);
        least = least.min(cpu_ns()?.saturating_sub(t));
    }
    (least > 0).then_some(least)
}

/// Seed 3 at 120 x 68. Measured on the rules of version 5: the first century costs 6.7 yardsticks and the second 7.0,
/// and at year 200 the world keeps 2,433 people living and dead, 3,526 chronicle entries, 4,794 items and 107 monsters.
const FIRST_CENTURY: f64 = 16.0;
/// How much dearer the second century may be than the first (1.05 today). A world whose years slow down as its dead
/// and its records pile up fails here long before a player waits minutes for a late century.
const SECOND_OVER_FIRST: f64 = 2.5;
/// The most a world of this seed and size may keep at year 200: about twice what it keeps today.
const KEPT: [(&str, usize); 4] = [("people, living and dead", 4400), ("chronicle entries", 4800), ("items", 9600), ("monsters", 400)];

#[test]
fn two_centuries_stay_inside_their_budget() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let (s, i) = seed_state(3);
    let mut st = State::new_world(120, 68, s, i);
    let unit = yardstick();
    let mut spent = vec![];
    for _ in 0..2 {
        let t = cpu_ns();
        st.run_years(100);
        spent.push(cpu_ns().zip(t).map(|(b, a)| b.saturating_sub(a)));
    }
    // what is kept is a function of the seed alone, so this half is checked on every machine
    let kept = [st.chars.len(), st.log.len(), st.items.len(), st.monsters.len()];
    let over: Vec<String> = KEPT.iter().zip(kept).filter(|((_, most), n)| n > most).map(|((what, most), n)| format!("{n} {what} (budget {most})")).collect();
    assert!(over.is_empty(), "seed 3 at year {} keeps {}", st.year, over.join(", "));
    let (Some(unit), Some(first), Some(second)) = (unit, spent[0], spent[1]) else {
        println!("no processor time to read on this system: only the counts were checked");
        return;
    };
    let (a, b) = (first as f64 / unit as f64, second as f64 / unit as f64);
    println!("first century {a:.1} yardsticks, second {b:.1} (a yardstick is {:.1} ms here); kept {kept:?}", unit as f64 / 1e6);
    assert!(a <= FIRST_CENTURY, "the first century cost {a:.1} yardsticks of processor time; the budget is {FIRST_CENTURY}");
    assert!(b <= a * SECOND_OVER_FIRST, "the second century cost {b:.1} yardsticks against {a:.1} for the first: more than {SECOND_OVER_FIRST} times dearer");
}

/// The most the markets may add to a year: their own processor time against the rest of the year's, on the same
/// thread. Measured on the rules of version 5 at the size worlds are played at (480 x 270, seeds 1 to 3, 300 years):
/// 12.2% to 12.3% of a whole run's processor time, against the same tree without them. The worlds here are smaller, so
/// this guards against the markets becoming dearer and leaves the fine measure to the measured runs. Rules 10 took
/// the walk of every cell out of `trade_year`, which made the rest of the year cheaper and not the markets dearer:
/// here they added about 7 ms to thirty years under rules 9 and under rules 10 alike, which read 9.5% to 12.1% of the
/// year without them under rules 9 and 12.8% to 15.5% under rules 10 (five runs each), so the limit rose with it.
/// At 18% it had no room for the measure's own spread: under rules 12 and 13, measured by turns on one machine, the
/// markets read 13.6% to 20.0% and 15.3% to 18.3% (means 16.9% and 16.7%), and CI read 18.3% and 18.6%. The share did
/// not move between them; 22% leaves that spread room and still fails a market a third dearer.
///
/// Until rules 19 it was read on one world, seed 3, and one world's markets can be dear or cheap: every rules change
/// reshapes it. Under rules 18 the markets added 13% to 17% to seed 3's year and 24% to 31% to seed 7's, and rules 19's
/// coin, which costs no more on rules 18's seed 3 (11 ms over thirty years under both), read 22% to 31% on its own
/// seed 3. It is now the sum over seeds 1 to 7, which steadies it: four runs of each by turns read 15.5% to 16.5% under
/// rules 18 and 16.2% to 17.9% under rules 19.
///
/// The cost pass of version 0.18.2 made the year without the markets about 18% cheaper and left the markets' own cost
/// as it was, so the share read rose with it (on seed 3 alone, 14.9% to 20.1% on average, and the limit there rose to
/// 28%). Over the seven seeds, on a machine running two other worlds, four runs of each by turns read 19.9% to 21.5%
/// on rules 18 with the pass and 20.4% to 21.0% on rules 19 (one reading of 28.2% under the same load). The limit is
/// 28%: about 1.3 times the mean as 22% was before the pass, and a market a third dearer still fails it.
const MARKET_SHARE: f64 = 0.28;
/// The worlds the markets' share is summed over, each grown 200 years at 120 x 68.
const MARKET_SEEDS: [u64; 7] = [1, 2, 3, 4, 5, 6, 7];

#[test]
fn the_market_stays_inside_its_share() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let (mut with_all, mut without_all) = (0u64, 0u64);
    for seed in MARKET_SEEDS {
        let (s, i) = seed_state(seed);
        let mut st = State::new_world(120, 68, s, i);
        st.run_years(200);
        assert!(st.trade.markets.len() > 20, "seed {seed} at year 200 has {} markets", st.trade.markets.len());
        // the same thirty years, the markets asleep and awake, each from the same world (a snapshot of it)
        let world = st.to_snapshot("");
        let years = |asleep: bool| -> Option<u64> {
            let (mut st, _) = State::from_snapshot(&world).ok()?;
            st.trade.asleep = asleep;
            let t = cpu_ns()?;
            st.run_years(30);
            Some(cpu_ns()?.saturating_sub(t))
        };
        // asleep and awake by turns, the least of five of each: three of one and then three of the other let a change
        // in the machine's load between the two halves read as the markets' cost (18.6% once on CI, against 12.8% to
        // 15.5%)
        let (mut without, mut with) = (Some(u64::MAX), Some(u64::MAX));
        for _ in 0..5 {
            without = without.zip(years(true)).map(|(a, b)| a.min(b));
            with = with.zip(years(false)).map(|(a, b)| a.min(b));
        }
        let (Some(without), Some(with)) = (without, with) else {
            println!("no processor time to read on this system: the markets' share was not measured");
            return;
        };
        println!("seed {seed}: thirty years cost {:.1} ms with the markets and {:.1} ms without", with as f64 / 1e6, without as f64 / 1e6);
        (with_all, without_all) = (with_all + with, without_all + without);
    }
    let share = with_all as f64 / without_all.max(1) as f64 - 1.0;
    println!("over seeds 1 to 7 the markets cost {:.1} ms of processor time and the rest {:.1} ms: they add {:.1}%", with_all as f64 / 1e6, without_all as f64 / 1e6, 100.0 * share);
    assert!(share <= MARKET_SHARE, "the markets add {:.1}% to a year (budget {:.0}%)", 100.0 * share, 100.0 * MARKET_SHARE);
}
