// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn take_step(steps_left: &mut usize) -> Result<(), Raised> {
    if *steps_left == 0 {
        return Err(Raised::Memory("step budget exhausted".to_string()));
    }
    *steps_left -= 1;
    Ok(())
}

/// Round-9 Finding 4A regression: `sort_budgeted_by` must charge every element
/// comparison to the step budget and stop immediately on budget exhaustion,
/// never exceeding the remaining step budget on any input sequence.
#[test]
fn sort_budgeted_charges_every_comparison() {
    let initial_budget = 1usize << 26;
    let mut s = 4u64;
    let mut keys = Vec::with_capacity(16);
    for _ in 0..16 {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
        keys.push((s >> 32) as u32);
    }
    let mut expected = keys.clone();
    expected.sort();

    let mut actual = keys.clone();
    let mut steps_left = initial_budget;
    let mut comparisons = 0usize;
    sort_budgeted_by(
        &mut actual,
        |a, b| {
            comparisons += 1;
            a.cmp(b)
        },
        || take_step(&mut steps_left),
    )
    .expect("sort succeeds with full budget");
    assert_eq!(actual, expected);
    assert_eq!(initial_budget - steps_left, comparisons);

    // One fewer step than needed must fail cleanly and never perform more
    // comparisons than the granted step budget.
    let mut tight = keys;
    let mut tight_steps_left = comparisons - 1;
    let mut tight_comparisons = 0usize;
    let res = sort_budgeted_by(
        &mut tight,
        |a, b| {
            tight_comparisons += 1;
            a.cmp(b)
        },
        || take_step(&mut tight_steps_left),
    );
    assert!(matches!(res, Err(Raised::Memory(_))), "{res:?}");
    assert_eq!(tight_comparisons, comparisons - 1);
    assert_eq!(tight_steps_left, 0);

    // Verify exact comparison accounting, stability, and sorting correctness on
    // sorted, reverse-sorted, duplicate-heavy, and randomized inputs.
    let mut seed = 0xfeed_face_cafe_beefu64;
    let mut next_u32 = || -> u32 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        (seed >> 32) as u32
    };
    let cases: Vec<Vec<(u32, usize)>> = vec![
        (0..256).map(|i| (i as u32, i)).collect(),
        (0..256)
            .rev()
            .enumerate()
            .map(|(i, k)| (k as u32, i))
            .collect(),
        (0..256).map(|i| ((i % 7) as u32, i)).collect(),
        (0..512).map(|i| (next_u32() % 64, i)).collect(),
        (0..512).map(|i| (next_u32(), i)).collect(),
    ];
    for (ci, input) in cases.iter().enumerate() {
        let mut expected = input.clone();
        expected.sort_by_key(|&(k, _)| k);
        let mut got = input.clone();
        let mut rem = initial_budget;
        let mut cmps = 0usize;
        sort_budgeted_by(
            &mut got,
            |a, b| {
                cmps += 1;
                a.0.cmp(&b.0)
            },
            || take_step(&mut rem),
        )
        .unwrap_or_else(|e| panic!("case {ci} failed: {e:?}"));
        assert_eq!(got, expected, "case {ci} stability/order mismatch");
        assert_eq!(initial_budget - rem, cmps, "case {ci}");
        if ci == 0 {
            assert_eq!(cmps, input.len() - 1, "sorted input must take n - 1 cmps");
        }
    }
}
