// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: Apache-2.0

//! Draws derived from CPython 3.12's MT19937 and its rejection rule.
//!
//! Write W_i(s) for word i (zero based) of init_by_array([s]), followed
//! by genrand_uint32, in Modules/_randommodule.c at CPython v3.12.0.
//! These are algorithm values, not outputs of the Rust functions tested:
//! start S[0]=19650218, S[i]=(1812433253*(S[i-1]^(S[i-1]>>30))+i) mod 2^32;
//! mix 624 times with (S[i]^((S[i-1]^(S[i-1]>>30))*1664525))+s, then 623
//! times with multiplier 1566083941 and subtraction i, all mod 2^32,
//! wrapping i from 624 to 1 with S[0]=S[623], then set S[0]=2^31.
//! Twist with M=397, matrix 0x9908b0df, and temper by shifts 11,7,15,18
//! and masks 0x9d2c5680,0xefc60000. The equations below index that stream.
//! For randbelow(n), read n.bit_length() high bits per attempt and reject
//! r>=n (Lib/random.py). Even n=1 draws; getrandbits(0) draws nothing.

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
        // range0: W[0..6] high 9 bits give [432, 197, 388, 455, 215, 20];
        // accept [197, 388, 215, 20] below 400, then 0+5*r.
        // range1: W[6..11] high 2 bits give [1, 3, 2, 1, 1];
        // accept [1, 2, 1, 1] below 3, then 1+1*r.
        // range2: W[11..18] high 8 bits give [235, 200, 212, 77, 247, 122, 91];
        // accept [200, 77, 122, 91] below 208, then -520+5*r.
        // ints: W[18..24] high 3 bits give [4, 7, 7, 1, 4, 1];
        // accept [4, 1, 4, 1] below 7, then -3+1*r.
        // singleton: W[24..26] high 1 bits give [0, 0];
        // accept [0, 0] below 1, then 0+1*r.
        // random: ((W26>>5)*2^26+(W27>>6))/2^53 = 6807679064415056/2^53.
        // random: ((W28>>5)*2^26+(W29>>6))/2^53 = 5569772766008982/2^53.
        // random: ((W30>>5)*2^26+(W31>>6))/2^53 = 2256360531227667/2^53.
        // 32 bits: W32,W33 = [3907330410, 2287343378].
        // 1 bit: W[34..38]>>31 = [1, 1, 1, 1]; 0 bits advances none.
        // wide0: W[38..40] high 32 bits -> [3874773259, 631194409];
        // accept [3874773259, 631194409] below 4000000000, then 0+1*r.
        // wide1: W[40..42] high 30 bits -> [333018422, 106046331];
        // accept [333018422, 106046331] below 613566757, then -2147483648+7*r.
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
        // range0: W[0..6] high 9 bits give [68, 291, 433, 410, 391, 32];
        // accept [68, 291, 391, 32] below 400, then 0+5*r.
        // range1: W[6..11] high 2 bits give [1, 0, 1, 3, 1];
        // accept [1, 0, 1, 1] below 3, then 1+1*r.
        // range2: W[11..15] high 8 bits give [120, 166, 97, 201];
        // accept [120, 166, 97, 201] below 208, then -520+5*r.
        // ints: W[15..19] high 3 bits give [1, 0, 3, 0];
        // accept [1, 0, 3, 0] below 7, then -3+1*r.
        // singleton: W[19..23] high 1 bits give [1, 1, 0, 0];
        // accept [0, 0] below 1, then 0+1*r.
        // random: ((W23>>5)*2^26+(W24>>6))/2^53 = 5471315067441958/2^53.
        // random: ((W25>>5)*2^26+(W26>>6))/2^53 = 6909941625530390/2^53.
        // random: ((W27>>5)*2^26+(W28>>6))/2^53 = 6267505278981012/2^53.
        // 32 bits: W29,W30 = [1143881027, 3098990846].
        // 1 bit: W[31..35]>>31 = [1, 0, 1, 1]; 0 bits advances none.
        // wide0: W[35..37] high 32 bits -> [439062303, 3871601465];
        // accept [439062303, 3871601465] below 4000000000, then 0+1*r.
        // wide1: W[37..39] high 30 bits -> [340837476, 32845751];
        // accept [340837476, 32845751] below 613566757, then -2147483648+7*r.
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
        // range0: W[0..7] high 9 bits give [213, 375, 5, 419, 422, 411, 152];
        // accept [213, 375, 5, 152] below 400, then 0+5*r.
        // range1: W[7..13] high 2 bits give [3, 1, 3, 0, 1, 2];
        // accept [1, 0, 1, 2] below 3, then 1+1*r.
        // range2: W[13..17] high 8 bits give [111, 41, 95, 31];
        // accept [111, 41, 95, 31] below 208, then -520+5*r.
        // ints: W[17..21] high 3 bits give [6, 3, 2, 4];
        // accept [6, 3, 2, 4] below 7, then -3+1*r.
        // singleton: W[21..26] high 1 bits give [1, 0, 1, 1, 0];
        // accept [0, 0] below 1, then 0+1*r.
        // random: ((W26>>5)*2^26+(W27>>6))/2^53 = 3196667502517557/2^53.
        // random: ((W28>>5)*2^26+(W29>>6))/2^53 = 8629480418342243/2^53.
        // random: ((W30>>5)*2^26+(W31>>6))/2^53 = 822304139364779/2^53.
        // 32 bits: W32,W33 = [4203226770, 3158478146].
        // 1 bit: W[34..38]>>31 = [0, 1, 1, 0]; 0 bits advances none.
        // wide0: W[38..40] high 32 bits -> [636282949, 883535681];
        // accept [636282949, 883535681] below 4000000000, then 0+1*r.
        // wide1: W[40..43] high 30 bits -> [771985091, 83582242, 203980213];
        // accept [83582242, 203980213] below 613566757, then -2147483648+7*r.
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
        // range0: W[0..4] high 9 bits give [325, 317, 104, 110];
        // accept [325, 317, 104, 110] below 400, then 0+5*r.
        // range1: W[4..8] high 2 bits give [2, 2, 1, 2];
        // accept [2, 2, 1, 2] below 3, then 1+1*r.
        // range2: W[8..13] high 8 bits give [87, 246, 97, 172, 176];
        // accept [87, 97, 172, 176] below 208, then -520+5*r.
        // ints: W[13..20] high 3 bits give [6, 7, 7, 2, 2, 7, 3];
        // accept [6, 2, 2, 3] below 7, then -3+1*r.
        // singleton: W[20..22] high 1 bits give [0, 0];
        // accept [0, 0] below 1, then 0+1*r.
        // random: ((W22>>5)*2^26+(W23>>6))/2^53 = 1954359367862304/2^53.
        // random: ((W24>>5)*2^26+(W25>>6))/2^53 = 8629884606812121/2^53.
        // random: ((W26>>5)*2^26+(W27>>6))/2^53 = 1241677921475516/2^53.
        // 32 bits: W28,W29 = [3453575882, 2050032469].
        // 1 bit: W[30..34]>>31 = [1, 1, 0, 0]; 0 bits advances none.
        // wide0: W[34..36] high 32 bits -> [3209222030, 3631507136];
        // accept [3209222030, 3631507136] below 4000000000, then 0+1*r.
        // wide1: W[36..39] high 30 bits -> [754394077, 67044610, 355462595];
        // accept [67044610, 355462595] below 613566757, then -2147483648+7*r.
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
    // 32 bits that shows as many words drawn. The feasible set is exactly
    // {MIN,-1,MAX-1}: ceil((2^64-1)/(2^63-1))=3; index r has two bits,
    // rejecting 3. Thus MIN+(MAX)*r is MIN,-1,MAX-1 for r=0,1,2.
    const MIN: i64 = i64::MIN;
    const MAX: i64 = i64::MAX;
    for (seed, first, after, more, last) in [
        // first W[0..1]>>30=[2]: r=2. W1=1097127993.
        // W[2..3]>>30=[2]: r=2.
        // W[3..4]>>30=[1]: r=1.
        // W[4..6]>>30=[3, 2]: r=2.
        // W[6..9]>>30=[3, 3, 2]: r=2.
        // W[9..10]>>30=[2]: r=2.
        // W[10..12]>>30=[3, 2]: r=2.
        // Then W12=124576495.
        (
            5,
            MAX - 1,
            1097127993,
            [MAX - 1, -1, MAX - 1, MAX - 1, MAX - 1, MAX - 1],
            124576495,
        ),
        // first W[0..2]>>30=[3, 1]: r=1. W2=3255389356.
        // W[3..5]>>30=[3, 1]: r=1.
        // W[5..6]>>30=[0]: r=0.
        // W[6..7]>>30=[1]: r=1.
        // W[7..9]>>30=[3, 2]: r=2.
        // W[9..10]>>30=[1]: r=1.
        // W[10..11]>>30=[1]: r=1.
        // Then W11=3943786419.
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
        // MAX singleton: W[0..2] high 1 bits=[1, 0], accept r=0;
        // next W2=3185950873.
        // MIN singleton: W[3..4] high 1 bits=[0], accept r=0;
        // next W4=3415330359.
        // near MAX: W[5..13] high 2 bits=[2, 3, 3, 2, 2, 3, 2, 0], accept r=0;
        // next W13=3609267711.
        (5, MAX - 2, [3185950873, 3415330359, 3609267711]),
        // MAX singleton: W[0..2] high 1 bits=[1, 0], accept r=0;
        // next W2=3255389356.
        // MIN singleton: W[3..5] high 1 bits=[1, 0], accept r=0;
        // next W5=173879092.
        // near MAX: W[6..7] high 2 bits=[1], accept r=1;
        // next W7=4146640122.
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
    // words drawn. A k-bit draw is W_i + (W_(i+1) << 32) + ...,
    // except that its last word contributes only its high k%32 bits.
    // Distinct words make swapping low/high word order observable.
    let mut rng = Random::new(0);
    // n=2^32 asks for 33 bits: W0 + ((W1>>31)<<32) =
    // 3626764237 + 0*2^32, accepted. The next draw must therefore be W2.
    assert_eq!(rng.randrange(0, 1 << 32, 1), 3626764237);
    assert_eq!(rng.getrandbits(32), 3255389356);
    let mut rng = Random::new(0);
    for (bits, drawn, after) in [
        // 33 bits = 3626764237 + (1654615998>>31)*2^32; then next word 3255389356.
        (33, 3626764237, 3255389356),
        // 40 bits = 3823568514 + (1806341205>>24)*2^32; then next word 173879092.
        (40, 463385069186, 173879092),
        // 64 bits = 1112038970 + 4146640122*2^32; then next word 2195908194.
        (64, 17809683713383489082, 2195908194),
        // 65 bits = 2087043557 + 1739178872*2^32 + (3943786419>>31)*2^64; then next word 3366389305.
        (65, 25916460452930765285, 3366389305),
        // 128 bits = 3564191072 + 1302718217*2^32 + 4156669319*2^64 + 2046968324*2^96; then next word 1537810351.
        (128, 162177539112100312349055553100577848672, 1537810351),
    ] {
        assert_eq!(rng.getrandbits(bits), drawn, "{bits}");
        assert_eq!(rng.getrandbits(32), after, "{bits}");
    }
    let mut rng = Random::new(7);
    // 33-bit range: n=8589934592, 34 bits, W[0..4] candidates [14275753016, 4942859575];
    // accept r=4942859575, return 0+r. Next W4=2795742288.
    assert_eq!(rng.randrange(0, 1 << 33, 1), 4942859575);
    assert_eq!(rng.getrandbits(32), 2795742288);
    // signed range: n=18446744073709551615, 64 bits, W[5..7] candidates [1336213610742710224];
    // accept r=1336213610742710224, return -9223372036854775808+r. Next W7=3527346212.
    assert_eq!(rng.randrange(i64::MIN, i64::MAX, 1), -7887158426112065584);
    assert_eq!(rng.getrandbits(32), 3527346212);
    // inclusive signed range: n=18446744073709551616, 65 bits, W[8..11] candidates [1736392818365009963];
    // accept r=1736392818365009963, return -9223372036854775808+r. Next W11=2503055453.
    assert_eq!(rng.randint(i64::MIN, i64::MAX), -7486979218489765845);
    assert_eq!(rng.getrandbits(32), 2503055453);
    // 2^32+1 range: n=4294967297, 33 bits, W[12..16] candidates [4544070773, 2179419893];
    // accept r=2179419893, return 0+r. Next W16=161042648.
    assert_eq!(rng.randrange(0, (1 << 32) + 1, 1), 2179419893);
    assert_eq!(rng.getrandbits(32), 161042648);
}

#[test]
#[should_panic(expected = "empty range")]
fn an_empty_range_panics() {
    Random::new(0).randrange(5, 5, 1);
}
