//! Print a world's record with the kind each line was told under, one tab-separated row per entry:
//! year, "major" or "minor", kind, text. For measuring a classifier against the kinds the engine gives.
//!
//!     cargo run --release -p ageforge_core --example chronicle_kinds -- --seed 1 --years 300 > kinds-s1.tsv

use _core::engine::seed_state;
use _core::state::State;

fn arg(args: &[String], key: &str) -> Option<String> { args.iter().position(|a| a == key).and_then(|i| args.get(i + 1).cloned()) }

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let seed: u64 = arg(&args, "--seed").and_then(|v| v.parse().ok()).unwrap_or(1);
    let years: i64 = arg(&args, "--years").and_then(|v| v.parse().ok()).unwrap_or(300);
    let w: usize = arg(&args, "--width").and_then(|v| v.parse().ok()).unwrap_or(480);
    let h: usize = arg(&args, "--height").and_then(|v| v.parse().ok()).unwrap_or(270);
    let (s, i) = seed_state(seed);
    let mut st = State::new_world(w, h, s, i);
    st.run_years(years);
    let mut out = String::new();
    for ((y, minor, text), kind) in st.log.iter().zip(st.log_kind.iter()) {
        out.push_str(&format!("{y}\t{}\t{kind}\t{text}\n", if *minor { "minor" } else { "major" }));
    }
    print!("{out}");
}
