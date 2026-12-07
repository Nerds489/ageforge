//! The Realm of Ages world. `engine` founds and runs it; the game (`game/`) plays it.
//!
//! The world was ported from the Python engine in `realm_of_ages/`, which is frozen at the tag `python-twin-final`
//! and no longer changes with it (`PORT.md`, "The Python twin is frozen"); its data tables (`tables`) are now edited
//! here by hand. Random numbers come from `rng::Pcg64`, the same generator NumPy's PCG64 uses, seeded the same way
//! (`tests/rng.rs` holds known answers), so a seed grows the world it always has.

/// The version of the rules a world grows under. A save records it, and a build refuses to replay a world grown
/// under other rules, because the replay would grow a different history. Anything that changes how a seed grows
/// (a rule, a number, the order or count of random draws) changes the world, so it must raise this number;
/// `tests/world.rs` holds the fingerprint of a world for this version and fails when the two disagree.
pub const RULES_VERSION: i64 = 27;

pub mod agency;
pub mod beasts;
pub mod tongues;
pub mod civics;
pub mod climate;
pub mod court;
pub mod criers;
pub mod crafts;
pub mod economy;
pub mod legends;
pub mod wardens;
pub mod heroes;
pub mod monsters;
pub mod ecology;
pub mod dynasty;
pub mod geography;
pub mod godmode;
pub mod goods;
pub mod governance;
pub mod heart;
pub mod invariants;
pub mod grid;
pub mod opinion;
pub mod people;
pub mod populace;
pub mod power;
pub mod prose;
pub mod sea;
pub mod shinobi;
pub mod snapshot;
pub mod society;
pub mod state;
pub mod stewardship;
pub mod titles;
pub mod trade;
pub mod war;
pub mod rng;
pub mod roll;
pub mod memory;
pub mod tables;
pub mod works;
pub mod lives;
pub mod metrics;
pub mod mind;
pub mod minds;
pub mod explain;
pub mod engine;
pub mod fates;

/// Which town's territory each map cell falls in: every town casts influence over a disc whose radius grows with
/// its population, stronger near the town and for a seat; the strongest influence takes the cell (the earlier town
/// on a tie). Sea cells are taken only within two leagues of a town. Returns the owner grid (-1 for no one).
pub fn territory_of(h: usize, w: usize, is_ocean: impl Fn(usize, usize) -> bool,
                    towns: &[(usize, usize, f64, bool)]) -> Vec<i64> {
    let (h, w) = (h as i64, w as i64);
    let mut owner = vec![-1i64; (h * w) as usize];
    let mut best = vec![0.0f64; (h * w) as usize];
    // A town reaches eight cells at most, so the distance to a cell and its fall-off depend on a small offset: both
    // are taken once here, by the same hypot and the same division each cell used to do for itself.
    const REACH: usize = 9;
    let mut dist = [[0.0f64; REACH]; REACH];
    let mut fall = [[0.0f64; REACH]; REACH];
    for dr in 0..REACH {
        for dc in 0..REACH {
            dist[dr][dc] = (dr as f64).hypot(dc as f64);
            fall[dr][dc] = 1.0 / (1.0 + dist[dr][dc]);
        }
    }
    for (k, &(r0, c0, pop, cap)) in towns.iter().enumerate() {
        let pop = pop.max(1.0);
        let rad = (2.0 + (pop.sqrt() / 8.0).min(6.0)) as i64;
        let strength = pop.powf(0.35) * if cap { 1.6 } else { 1.0 };
        let (r0, c0) = (r0 as i64, c0 as i64);
        for r in (r0 - rad).max(0)..(r0 + rad + 1).min(h) {
            for c in (c0 - rad).max(0)..(c0 + rad + 1).min(w) {
                let (dr, dc) = ((r - r0).unsigned_abs() as usize, (c - c0).unsigned_abs() as usize);
                let near = dr < REACH && dc < REACH;
                let d = if near { dist[dr][dc] } else { ((r - r0) as f64).hypot((c - c0) as f64) };
                if d > rad as f64 || (is_ocean(r as usize, c as usize) && d > 2.0) {
                    continue;
                }
                let p = strength * if near { fall[dr][dc] } else { 1.0 / (1.0 + d) };
                let i = (r * w + c) as usize;
                if p > best[i] {
                    best[i] = p;
                    owner[i] = k as i64;
                }
            }
        }
    }
    owner
}

/// "the open sea" -> "Open Sea": a title for a place.
pub fn place_title(s: &str) -> String {
    s.split(' ').map(|w| { let mut c = w.chars(); match c.next() { Some(f) => f.to_uppercase().collect::<String>() + c.as_str(), None => String::new() } }).collect::<Vec<_>>().join(" ")
}
