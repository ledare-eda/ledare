//! The numbers that CPython 3.12 draws from four seeds, by these calls in
//! turn, as `random.Random(seed)` drew them.

use super::*;

/// What one seed's generator gives: three runs of `randrange`, two of
/// `randint`, three numbers of `random`, 32 bits twice, one bit four times,
/// no bits, and `randrange` over 4e9 numbers and over 2^32 by sevens.
type Drawn = (
    [[i64; 4]; 3],
    ([i64; 4], [i64; 2]),
    [f64; 3],
    ([u128; 2], [u128; 4], u128),
    ([i64; 2], [i64; 2]),
);

fn drawn(seed: u32) -> Drawn {
    let mut rng = Random::new(seed);
    let ranges = [(0, 2000, 5), (1, 4, 1), (-520, 520, 5)]
        .map(|(start, stop, step)| [(); 4].map(|_| rng.randrange(start, stop, step)));
    let ints = (
        [(); 4].map(|_| rng.randint(-3, 3)),
        [(); 2].map(|_| rng.randint(0, 0)),
    );
    let floats = [(); 3].map(|_| rng.random());
    let bits = (
        [(); 2].map(|_| rng.getrandbits(32)),
        [(); 4].map(|_| rng.getrandbits(1)),
        rng.getrandbits(0),
    );
    let wide = (
        [(); 2].map(|_| rng.randrange(0, 4_000_000_000, 1)),
        [(); 2].map(|_| rng.randrange(-(1 << 31), 1 << 31, 7)),
    );
    (ranges, ints, floats, bits, wide)
}

#[test]
fn seeded_mt19937_bits_ranges_integers_and_floats_keep_draw_order() {
    let expected: [(u32, Drawn); 4] = [
        (
            0,
            (
                [[985, 1940, 1075, 100], [2, 3, 2, 2], [480, -135, 90, -65]],
                ([1, -2, 1, -2], [0, 0]),
                [0.7558042041572239, 0.6183689966753316, 0.25050634136244054],
                ([3907330410, 2287343378], [1, 1, 1, 1], 0),
                ([3874773259, 631194409], [183645306, -1405159331]),
            ),
        ),
        (
            1,
            (
                [[340, 1455, 1955, 160], [2, 1, 2, 2], [80, 310, -35, 485]],
                ([-2, -3, 0, -3], [0, 0]),
                [0.6074379962852603, 0.767157629147962, 0.6958328667684435],
                ([1143881027, 3098990846], [1, 0, 1, 1], 0),
                ([439062303, 3871601465], [238378684, -1917563391]),
            ),
        ),
        (
            12345,
            (
                [[1065, 1875, 25, 760], [2, 1, 2, 3], [35, -315, -45, -365]],
                ([3, 0, -1, 1], [0, 0]),
                [0.35490138633659873, 0.9580647850995486, 0.09129409887673512],
                ([4203226770, 3158478146], [0, 1, 1, 0], 0),
                ([636282949, 883535681], [-1562407954, -719622157]),
            ),
        ),
        (
            u32::MAX,
            (
                [[1625, 1585, 520, 550], [3, 3, 2, 3], [-85, -35, 340, 360]],
                ([3, -1, -1, 0], [0, 0]),
                [0.2169774768592596, 0.9581096590341033, 0.1378539417590825],
                ([3453575882, 2050032469], [1, 1, 0, 0], 0),
                ([3209222030, 3631507136], [-1678171378, 340754517]),
            ),
        ),
    ];
    for (seed, numbers) in expected {
        assert_eq!(drawn(seed), numbers, "{seed}");
    }
}

#[test]
fn full_width_ranges_keep_rejection_draw_order() {
    // A step as long as i64's greatest, from its least, and ranges at its
    // ends, whose width or bound passes 64 bits, each followed by a draw of
    // 32 bits that shows as many words drawn: as CPython 3.12 drew them.
    const MIN: i64 = i64::MIN;
    const MAX: i64 = i64::MAX;
    for (seed, first, after, more, last) in [
        (
            5,
            MAX - 1,
            1097127993,
            [MAX - 1, -1, MAX - 1, MAX - 1, MAX - 1, MAX - 1],
            124576495,
        ),
        (
            0,
            -1,
            3255389356,
            [-1, MIN, -1, MAX - 1, -1, -1],
            3943786419,
        ),
    ] {
        let mut rng = Random::new(seed);
        assert_eq!(rng.randrange(MIN, MAX, MAX), first);
        assert_eq!(rng.getrandbits(32), after);
        assert_eq!([(); 6].map(|_| rng.randrange(MIN, MAX, MAX)), more);
        assert_eq!(rng.getrandbits(32), last);
    }
    for (seed, drawn, words) in [
        (5, MAX - 2, [3185950873, 3415330359, 3609267711]),
        (0, MAX - 1, [3255389356, 173879092, 4146640122]),
    ] {
        let mut rng = Random::new(seed);
        assert_eq!(rng.randint(MAX, MAX), MAX);
        assert_eq!(rng.getrandbits(32), words[0]);
        assert_eq!(rng.randint(MIN, MIN), MIN);
        assert_eq!(rng.getrandbits(32), words[1]);
        assert_eq!(rng.randrange(MAX - 2, MAX, 1), drawn);
        assert_eq!(rng.getrandbits(32), words[2]);
    }
}

#[test]
fn multiword_draws_use_low_words_first_and_drop_unused_low_bits() {
    // Bits of more than one word, the least significant first, the last
    // word's low bits dropped, and ranges that ask for them: 2^32 numbers,
    // which ask for 33 bits, 2^33, every i64, and `randint` of every i64,
    // 2^64 numbers, each followed by a draw of 32 bits that shows as many
    // words drawn, as CPython 3.12 drew them.
    let mut rng = Random::new(0);
    assert_eq!(rng.randrange(0, 1 << 32, 1), 3626764237);
    assert_eq!(rng.getrandbits(32), 3255389356);
    let mut rng = Random::new(0);
    for (bits, drawn, after) in [
        (33, 3626764237, 3255389356),
        (40, 463385069186, 173879092),
        (64, 17809683713383489082, 2195908194),
        (65, 25916460452930765285, 3366389305),
        (128, 162177539112100312349055553100577848672, 1537810351),
    ] {
        assert_eq!(rng.getrandbits(bits), drawn, "{bits}");
        assert_eq!(rng.getrandbits(32), after, "{bits}");
    }
    let mut rng = Random::new(7);
    assert_eq!(rng.randrange(0, 1 << 33, 1), 4942859575);
    assert_eq!(rng.getrandbits(32), 2795742288);
    assert_eq!(rng.randrange(i64::MIN, i64::MAX, 1), -7887158426112065584);
    assert_eq!(rng.getrandbits(32), 3527346212);
    assert_eq!(rng.randint(i64::MIN, i64::MAX), -7486979218489765845);
    assert_eq!(rng.getrandbits(32), 2503055453);
    assert_eq!(rng.randrange(0, (1 << 32) + 1, 1), 2179419893);
    assert_eq!(rng.getrandbits(32), 161042648);
}

#[test]
#[should_panic(expected = "empty range")]
fn an_empty_range_panics() {
    Random::new(0).randrange(5, 5, 1);
}
