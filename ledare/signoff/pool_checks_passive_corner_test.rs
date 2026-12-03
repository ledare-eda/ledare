// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks that read the electromigration check's pool read no passive
//! corner of a condition but to say it: no limit, supply or choice of
//! conditions of theirs depends on one. A pool relies on it where it stores
//! one entry for the conditions that differ only in their passive corner,
//! and gives each of them that entry's readings
//! (signoff/measure/layout_pool.rs's `pooled`, decisions/signoff.md): its
//! checks then judge each such condition by the same figures, so that a
//! group's logical entries can share a simulation. Their current limits are
//! chosen by the temperature, the voltage check's by the supply, the
//! high-voltage well check's conditions by the supply's scale.
//!
//! Each check's behavior is held so first: its program, on a fixture at one
//! condition relabelled to each passive corner, writes one report
//! (passive_corner_testing.rs; pool_checks_passive_corners_test.rs and the
//! electromigration, diode bias and hot carrier checks' packages'
//! `passive_corners_test`). This is a second line, of their text: of the
//! Rust sources of every check's package and of what they share in
//! ledare/signoff (`CHECK_SOURCES`, each source's path in the runfiles,
//! which BUILD.bazel gives), but their tests' and what the tests share
//! (`_testing.rs`), a source that names a passive corner, `passive_corner`
//! or `PASSIVE_CORNER`, is the readings' (readings.rs), which records a
//! condition's and describes it for people, as many times as `NAMED` says.
//! A check that came to read one fails here, so that whoever makes it says
//! there how a pool's groups still hold, or stops them.

use std::collections::BTreeMap;

/// Each source that may name a passive corner, by its path in the
/// repository, and how many of its lines do: readings.rs's `Condition`, its
/// words (`describe`, `described`) and the conditions held to a check's
/// limits as the use states them (`held_conditions`).
const NAMED: [(&str, usize); 1] = [("ledare/signoff/readings.rs", 10)];

/// Fewer sources than this would mean that `CHECK_SOURCES` lost a package.
const AT_LEAST: usize = 60;

#[test]
fn no_pool_check_reads_a_passive_corner() {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let given = std::env::var("CHECK_SOURCES").expect("CHECK_SOURCES is BUILD.bazel's to give");
    let mut read = 0;
    let mut found = BTreeMap::new();
    for location in given.split_whitespace() {
        if ["_tests.rs", "_test.rs", "_testing.rs"]
            .iter()
            .any(|test| location.ends_with(test))
        {
            continue;
        }
        let path = runfiles
            .rlocation(location)
            .expect("a source in the runfiles");
        let text = std::fs::read_to_string(&path).expect("the source");
        read += 1;
        let named = text
            .lines()
            .filter(|line| line.to_lowercase().contains("passive_corner"))
            .count();
        if named > 0 {
            let repository = location
                .split_once("ledare/signoff/")
                .map_or(location.to_string(), |(_, rest)| {
                    format!("ledare/signoff/{rest}")
                });
            found.insert(repository, named);
        }
    }
    assert!(read >= AT_LEAST, "{read} sources read, of {given}");
    let expected: BTreeMap<String, usize> = NAMED
        .iter()
        .map(|(source, count)| (source.to_string(), *count))
        .collect();
    assert_eq!(
        found, expected,
        "a pool check's source names a passive corner: a check whose figures \
         depend on one breaks a pool's groups of the conditions that differ \
         only in their passive corner (signoff/measure/layout_pool.rs's \
         `pooled`)"
    );
}
