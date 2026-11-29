// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a record of a metric's work holds of its calls (`spend`), and
//! which limit is the budget (`Limited::out_of_budget`).

use super::*;

#[test]
fn each_kind_of_call_is_added_up_once_in_the_kinds_order() {
    // Calls in the order minimum (0.5), narrow (0.125), solve (2),
    // minimum (0.25), each a sum of powers of two, so that every sum is
    // exact: the minima's two calls add to 0.75, in one entry of their
    // kind, and the entries stand in `Call`'s order, solve, minimum,
    // narrow, not the order of the calls' first of each, minimum first.
    // A record that kept the last call's units would hold the minima's
    // 0.25, one that counted entries rather than calls 1, and one that
    // listed the kinds as they came first a minimum before the solve.
    let mut spent = Vec::new();
    for (call, units) in [
        (Call::Minimum, 0.5),
        (Call::Narrow, 0.125),
        (Call::Solve, 2.0),
        (Call::Minimum, 0.25),
    ] {
        spend(&mut spent, call, units);
    }
    assert_eq!(
        spent,
        [
            Spent {
                call: Call::Solve,
                calls: 1,
                units: 2.0,
            },
            Spent {
                call: Call::Minimum,
                calls: 2,
                units: 0.75,
            },
            Spent {
                call: Call::Narrow,
                calls: 1,
                units: 0.125,
            },
        ]
    );
}

#[test]
fn only_the_budget_is_out_of_budget() {
    // The three limits, each at a build's value: the budget's alone is out
    // of budget, so that a solve's limit of either kind, work or
    // conflicts, written as the budget's shows.
    let limited = |limit| Limited {
        what: String::new(),
        limit,
        spent: Vec::new(),
    };
    assert!(limited(Limit::Budget(110.0)).out_of_budget());
    assert!(!limited(Limit::Work(10.0)).out_of_budget());
    assert!(!limited(Limit::Conflicts(100_000)).out_of_budget());
}
