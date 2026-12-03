//! Known answers for the generator every world grows from. The seeding, the raw stream and `random()` are checked
//! against NumPy's PCG64 (numpy.random.PCG64(seed), random_raw and Generator.random), so a slip in either is caught
//! here, by name, instead of as a world that silently grows differently.

use _core::engine::seed_state;
use _core::rng::Pcg64;

#[test]
fn seeding_matches_numpy() {
    assert_eq!(seed_state(1), (0x9c5b484bfedb756c2a6e7d6f320fbc7e, 0x922af2da2645f895a19857b95740937b));
    assert_eq!(seed_state(7), (0x9d0aecc4e7b188919ae2415a6b292038, 0xc4751896ce8acebf66887f5ac070d959));
    // a seed wider than 32 bits takes two words of entropy
    assert_eq!(seed_state((1 << 40) + 3), (0x46b9e1f7d584d9b4b5ec56f67c9fed54, 0xcf4ef350c4a7a5226b829e3da8ec123f));
}

#[test]
fn the_stream_matches_numpy() {
    let (s, i) = seed_state(7);
    let mut g = Pcg64::from_state(s, i);
    assert_eq!([g.next_u64(), g.next_u64(), g.next_u64()], [0xa00641a9f1e54a8b, 0xe5afcdbcaf266a95, 0xc693565f940af962]);
    let mut g = Pcg64::from_state(s, i);
    assert_eq!([g.random(), g.random(), g.random()], [0.625095466604667, 0.8972138009695755, 0.7756856902451935]);
}

/// `integers` is Lemire's method on 64-bit draws, where NumPy takes 32-bit draws for small ranges, so these values
/// are this engine's own, pinned rather than checked against NumPy. A change here changes every world.
#[test]
fn the_draws_built_on_it_stay_put() {
    let (s, i) = seed_state(7);
    let mut g = Pcg64::from_state(s, i);
    let ints: Vec<i64> = (0..5).map(|_| g.integers(0, 10)).collect();
    let wide: Vec<i64> = (0..3).map(|_| g.integers(-50, 1_000_003)).collect();
    assert_eq!(g.integers(5, 5), 5, "an empty range takes no draw");
    let n: Vec<u64> = (0..3).map(|_| g.normal(0.0, 1.0).to_bits()).collect();
    let w: Vec<usize> = (0..6).map(|_| g.weighted(&[0.45, 0.2, 0.15, 0.2])).collect();
    let u = g.uniform(2.0, 3.0).to_bits();
    assert_eq!(ints, vec![6, 8, 7, 2, 3], "integers");
    assert_eq!(wide, vec![873549, 5215, 821221], "wide integers");
    assert_eq!(n, vec![4609104440261925941, 13830200100272186171, 13833342919118771515], "normal");
    assert_eq!(w, vec![1, 1, 3, 2, 1, 3], "weighted");
    assert_eq!(u, 4612170850513959639, "uniform");
}
