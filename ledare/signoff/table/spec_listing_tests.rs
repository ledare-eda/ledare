// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the spec's lines read of the block's listings, as spec/reading.py's
//! `unsimulated` and `expectations_of` read them.

use super::*;

fn lines(of: &[&str]) -> Vec<String> {
    of.iter().map(|line| line.to_string()).collect()
}

#[test]
fn what_the_spec_checks_leave_out() {
    assert_eq!(
        unsimulated(&lines(&[
            "monte_carlo|slow",
            "gradients|also",
            "monte_carlo|slower"
        ])),
        Ok(vec![
            ("monte_carlo".to_string(), "slower".to_string()),
            ("gradients".to_string(), "also".to_string()),
        ])
    );
    assert_eq!(unsimulated(&[]), Ok(vec![]));
    let refusal = "isn't <kind>|<why>, of a kind of gradients, monte_carlo";
    for line in [
        "monte_carlo",
        "monte_carlo|",
        "monte_carlo| \u{a0}\u{2003}",
        "dc|why",
    ] {
        assert_eq!(
            unsimulated(&lines(&[line])),
            Err(format!("--unsimulated={line} {refusal}"))
        );
    }
}

#[test]
fn the_expectations_that_the_block_accepts_after_layout() {
    let mut entries: Dict<Entry> = Dict::new();
    let entry = |why: &str| Entry {
        why: why.to_string(),
        at_most: None,
    };
    entries.set("delay: energy", entry("slow"));
    entries.set("swing: out: low", entry("tight"));
    assert_eq!(
        expectations_of(&entries),
        Ok(vec![
            (
                ("test_delay".to_string(), "energy".to_string()),
                "slow".to_string()
            ),
            (
                ("test_swing".to_string(), "out: low".to_string()),
                "tight".to_string()
            ),
        ])
    );
    entries.set("delay", entry("no label"));
    assert_eq!(
        expectations_of(&entries),
        Err(
            "postlayout item 'delay' isn't a test and an expectation, \"delay: energy\""
                .to_string()
        )
    );
}
