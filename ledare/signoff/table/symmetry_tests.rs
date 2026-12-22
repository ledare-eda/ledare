// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The Symmetry and Drops lines, table_test.py's cases of them, on its toy
//! block's symmetry report, and their structure held to their words
//! (`problems_of_line`), each check refusing a line whose structure is
//! mutated with its words left alone.

use std::collections::BTreeSet;

use buffa::MessageField;
use listing::{Dict, Entry};
use signoff_table_rust_proto::ledare::signoff::table::Place;
use signoff_table_rust_proto::ledare::signoff::table::{
    Basis, Part, ProcessTable, SignoffTable, sentence::Of as Says,
};
use symmetry_report_rust_proto::ledare::{MirrorComparison, SymmetryMismatch};

use super::*;
use crate::heading::summary;
use crate::render::cell;

/// What a block lists: each `<check>|<item>|<at_most>|<why>`, as
/// table_test.py's `known` gives it, `at_most` "" for none, and each
/// `<check>|<why>` of `unchecked`.
fn listed(known: &[&str], unchecked: &[&str]) -> Listed {
    let mut entries: Dict<Dict<Entry>> = Dict::new();
    for line in known {
        let [check, item, at_most, why] = line.splitn(4, '|').collect::<Vec<_>>()[..] else {
            panic!("{line}")
        };
        let entry = Entry {
            why: why.to_string(),
            at_most: (!at_most.is_empty()).then(|| at_most.parse().unwrap()),
        };
        entries.entry(check, Dict::new).set(item, entry);
    }
    let mut opted_out: Dict<String> = Dict::new();
    for line in unchecked {
        let (check, why) = line.split_once('|').expect("<check>|<why>");
        opted_out.set(check, why.to_string());
    }
    Listed {
        unfinishing: BTreeSet::new(),
        listed_entries: entries,
        listed_unchecked: opted_out,
        ..Listed::default()
    }
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

fn rule(rule: &str) -> ParasiticRule {
    ParasiticRule {
        rule: rule.to_string(),
        ..ParasiticRule::default()
    }
}

/// table_test.py's `_reports()`' symmetry report: a precise pair that asks
/// for the drops, which it meets, and the coupling, which the mirrored
/// pairs cover, at the DC state midway.
fn toy() -> SymmetryReport {
    SymmetryReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        symmetric: true,
        typical_state: "the DC state midway".into(),
        groups: vec![GroupParasitics {
            group: "M1+M2".into(),
            members: vec!["M1".into(), "M2".into()],
            level: "precise".into(),
            rules: vec![
                ParasiticRule {
                    compared: 1,
                    ..rule("wiring_drop_match")
                },
                ParasiticRule {
                    covered: 1,
                    ..rule("equal_coupling_per_unit")
                },
            ],
            ..GroupParasitics::default()
        }],
        ..SymmetryReport::default()
    }
}

fn lines_of(report: &SymmetryReport, listed: &Listed) -> (Line, Line) {
    symmetry_lines(report, listed).expect("composed")
}

/// table_test.py's "a block that passes": both lines OK, the drops checked
/// by the group that asks for them at the spec's state.
#[test]
fn a_block_that_passes() {
    let (symmetry, drops) = lines_of(&toy(), &listed(&[], &[]));
    assert_eq!(
        drops.by,
        "The same drops of `M1+M2` across their wiring, at the DC state midway"
    );
    assert_eq!(drops.result, "Within their limits");
    assert_eq!(drops.rating, Rating::OK);
    assert_eq!(
        symmetry.by,
        "The parasitics of its mirrored pairs' nets, each against its mirror image's, and the \
         equal coupling per unit of `M1+M2`"
    );
    assert_eq!(symmetry.result, "Every rule met");
    assert_eq!(symmetry.rating, Rating::OK);
    for line in [&symmetry, &drops] {
        assert_eq!(
            problems_of_line(line),
            Vec::<String>::new(),
            "{}",
            line.check
        );
    }
    assert_eq!(drops.checked_by.states, ["midway"]);
    assert_eq!(drops.checked_by.groups[0].level, "precise");
}

/// table_test.py's "what the block opts out of": the block's reason, not
/// the PDK's, where its spec declares no DC state.
#[test]
fn what_the_block_opts_out_of() {
    let mut report = toy();
    report.typical_state = String::new();
    report.no_operating_point = "clocked".into();
    let (_, drops) = lines_of(&report, &listed(&[], &["drops|a clocked comparator"]));
    assert_eq!(
        (
            drops.check.as_str(),
            drops.by.as_str(),
            drops.result.as_str()
        ),
        (
            "Drops",
            "",
            "Unchecked, as its exceptions file lists: a clocked comparator"
        )
    );
    assert_eq!(drops.rating, Rating::UNCHECKED);
    assert_eq!(problems_of_line(&drops), Vec::<String>::new());
}

/// table_test.py's "what nothing could check in the block": a group of
/// instances, which the symmetry test doesn't compare, nor its drops,
/// Unsupported on both lines where the block lists the group alone, by its
/// members in either order, with why; the symmetry line fails where it
/// doesn't.
#[test]
fn what_nothing_could_check_in_the_block() {
    let report = SymmetryReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        typical_state: "the DC state midway".into(),
        groups: vec![GroupParasitics {
            group: "X1+X2".into(),
            members: vec!["X1".into(), "X2".into()],
            level: "moderate".into(),
            not_checked: "groups of instances aren't compared yet".into(),
            ..GroupParasitics::default()
        }],
        ..SymmetryReport::default()
    };
    let (symmetry, drops) = lines_of(
        &report,
        &listed(&["symmetry|X2+X1||matched in their own blocks"], &[]),
    );
    assert_eq!(
        symmetry.result,
        "No mirrored pairs, and no group compared by a parasitic rule but the drops. Accepts \
         `X2+X1`: matched in their own blocks. `X1+X2` not compared: groups of instances aren't \
         compared yet"
    );
    assert_eq!(
        (
            symmetry.items[0].accepted.as_str(),
            symmetry.items[0].accepted_by.as_str(),
            symmetry.items[0].accepted_as.as_str(),
        ),
        ("matched in their own blocks", KNOWN_VIOLATION, "X2+X1")
    );
    // Not the drops' group item, which nothing lists.
    assert!(drops.items[0].accepted_by.is_empty());
    // The group that isn't compared may ask for the drops too.
    assert_eq!(
        drops.result,
        "No compared group asks for the same drops. `X1+X2` not compared: groups of instances \
         aren't compared yet"
    );
    for line in [&symmetry, &drops] {
        assert_eq!(line.rating, Rating::UNSUPPORTED, "{}", line.check);
        assert_eq!(
            problems_of_line(line),
            Vec::<String>::new(),
            "{}",
            line.check
        );
        assert_eq!(
            line.items[0].unchecked,
            "groups of instances aren't compared yet"
        );
    }
    let (unlisted, _) = lines_of(&report, &listed(&[], &[]));
    assert_eq!(unlisted.rating, Rating::NOT_OK);
    assert_eq!(
        unlisted.result,
        "Fails: X1+X2 isn't compared, which known_violations doesn't list for symmetry on \
         sky130A: groups of instances aren't compared yet; if the block accepts it unchecked, \
         list the group alone, X1+X2, under symmetry, with why"
    );
    assert_eq!(problems_of_line(&unlisted), Vec::<String>::new());
}

/// table_test.py's "a group that the symmetry check doesn't compare": named
/// on both lines with why; the symmetry line, where the block lists the
/// group, Unsupported beside a clean comparison, as its coverage is short,
/// and the drops line rated on what it compared, Unsupported where that is
/// nothing.
#[test]
fn a_group_that_the_symmetry_check_doesn_t_compare() {
    let diodes = GroupParasitics {
        group: "D3+D4".into(),
        members: vec!["D3".into(), "D4".into()],
        level: "precise".into(),
        not_checked: "groups of parts aren't compared yet".into(),
        ..GroupParasitics::default()
    };
    let mut report = toy();
    report.groups.push(diodes.clone());
    let accepted = listed(&["symmetry|D4+D3||a bank of diodes"], &[]);
    let (symmetry, drops) = lines_of(&report, &accepted);
    assert_eq!(
        drops.result,
        "Within their limits. `D3+D4` not compared: groups of parts aren't compared yet"
    );
    assert!(
        symmetry
            .result
            .starts_with("Every rule met. Accepts `D4+D3`: a bank of diodes. `D3+D4` not "),
        "{}",
        symmetry.result
    );
    assert_eq!(symmetry.rating, Rating::UNSUPPORTED);
    assert_eq!(drops.rating, Rating::OK);
    for line in [&symmetry, &drops] {
        assert_eq!(
            problems_of_line(line),
            Vec::<String>::new(),
            "{}",
            line.check
        );
    }
    let alone = SymmetryReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        typical_state: "the DC state midway".into(),
        groups: vec![diodes],
        ..SymmetryReport::default()
    };
    let (symmetry, drops) = lines_of(&alone, &accepted);
    assert_eq!(
        symmetry.result,
        "No mirrored pairs, and no group compared by a parasitic rule but the drops. Accepts \
         `D4+D3`: a bank of diodes. `D3+D4` not compared: groups of parts aren't compared yet"
    );
    for line in [&symmetry, &drops] {
        assert_eq!(line.rating, Rating::UNSUPPORTED, "{}", line.check);
    }
}

/// What the block accepts rates the symmetry line alike, whether a group
/// or one of its rules is left out: Unsupported where it accepts what the
/// check didn't measure, a rule left unchecked, alone or beside a group not
/// compared; Not OK where it accepts a shortfall that it measured too.
#[test]
fn an_accepted_omission_is_unsupported_and_a_measured_shortfall_not_ok() {
    let mut report = toy();
    report.groups[0].rules[1] = ParasiticRule {
        not_checked: "two units of the members' cell don't spread".into(),
        ..rule("equal_coupling_per_unit")
    };
    let unchecked = "symmetry|M2+M1: equal_coupling_per_unit||no spread to hold it to";
    let (symmetry, _) = lines_of(&report, &listed(&[unchecked], &[]));
    assert_eq!(symmetry.rating, Rating::UNSUPPORTED, "{}", symmetry.result);
    assert_eq!(problems_of_line(&symmetry), Vec::<String>::new());
    report.groups.push(GroupParasitics {
        group: "X1+X2".into(),
        members: vec!["X1".into(), "X2".into()],
        level: "moderate".into(),
        not_checked: "groups of instances aren't compared yet".into(),
        ..GroupParasitics::default()
    });
    let both = [unchecked, "symmetry|X2+X1||matched in their own blocks"];
    let (symmetry, _) = lines_of(&report, &listed(&both, &[]));
    assert_eq!(symmetry.rating, Rating::UNSUPPORTED, "{}", symmetry.result);
    assert_eq!(problems_of_line(&symmetry), Vec::<String>::new());
    report.mismatches.push(SymmetryMismatch {
        quantity: "capacitance between M1.d and vss".into(),
        mirror: "capacitance between M2.d and vss".into(),
        value: 1.0,
        mirror_value: 1.2,
        unit: "fF".into(),
        nets: names(&["M1.d", "vss"]),
        mirror_nets: names(&["M2.d", "vss"]),
        ..SymmetryMismatch::default()
    });
    let measured = [
        unchecked,
        "symmetry|X2+X1||matched in their own blocks",
        "symmetry|capacitance between M1.d and vss||a stub",
    ];
    let (symmetry, _) = lines_of(&report, &listed(&measured, &[]));
    assert_eq!(symmetry.rating, Rating::NOT_OK, "{}", symmetry.result);
    assert_eq!(problems_of_line(&symmetry), Vec::<String>::new());
}

/// table_test.py's "what a passive group's units rest on": a group of
/// resistors' drops held to two units' spread that rests on Ledare's
/// estimate say so after the drops line's rating, and a group of
/// capacitors' coupling after the symmetry line's.
#[test]
fn what_a_passive_groups_units_rest_on() {
    let estimated = "with Ledare's estimated resistor mismatch";
    let read = "with the `mim` mismatch that Ledare reads from the PDK's documented matching";
    let mut report = toy();
    report.groups.extend([
        GroupParasitics {
            group: "R1+R2".into(),
            members: vec!["R1".into(), "R2".into()],
            level: "moderate".into(),
            rules: vec![ParasiticRule {
                compared: 1,
                worst: MessageField::some(MemberComparison {
                    member: "R1".into(),
                    value: -0.001,
                    other: "R2".into(),
                    other_value: -0.0011,
                    limit: 0.002,
                    ..MemberComparison::default()
                }),
                unit_spread: 0.02,
                resting: estimated.into(),
                passive: true,
                ..rule("wiring_drop_match")
            }],
            ..GroupParasitics::default()
        },
        GroupParasitics {
            group: "C1+C2".into(),
            members: vec!["C1".into(), "C2".into()],
            level: "precise".into(),
            rules: vec![ParasiticRule {
                compared: 1,
                worst: MessageField::some(MemberComparison {
                    net: "top".into(),
                    member: "C1".into(),
                    value: 0.1,
                    other: "C2".into(),
                    other_value: 0.1,
                    limit: 0.05,
                    unit: "fF".into(),
                    ..MemberComparison::default()
                }),
                unit_spread: 0.015,
                resting: read.into(),
                passive: true,
                ..rule("equal_coupling_per_unit")
            }],
            ..GroupParasitics::default()
        },
    ]);
    let (symmetry, drops) = lines_of(&report, &listed(&[], &[]));
    assert_eq!(
        drops.resting,
        "with the PDK package's estimated resistor mismatch"
    );
    assert_eq!(symmetry.resting, read);
    assert_eq!(drops.rests_on[0].kind, resting::Kind::UNITS);
    // The resistors' drops, each the share of its voltage that its wiring
    // takes, with the members as devices and no net.
    let worst = drops
        .items
        .iter()
        .find(|item| item.item == "R1+R2" && item.held)
        .expect("the resistors' worst");
    assert_eq!(worst.places[0].devices, ["R1", "R2"]);
    assert!(worst.places[0].nets.is_empty());
    assert!(!worst.over);
    for line in [&symmetry, &drops] {
        assert_eq!(
            problems_of_line(line),
            Vec::<String>::new(),
            "{}",
            line.check
        );
    }
}

/// table_test.py's MainTest "a pipe in a reason is escaped": the drops'
/// opt-out, which its spec's DC state refuses, fails the line in the
/// test's words, which name the reason, its pipe escaped in its cell.
#[test]
fn a_pipe_in_a_reason_is_escaped() {
    let (_, drops) = lines_of(&toy(), &listed(&[], &["drops|a | in it"]));
    assert_eq!(drops.rating, Rating::NOT_OK);
    assert!(
        cell(&drops.result).contains("a \\| in it"),
        "{}",
        drops.result
    );
    assert!(!cell(&drops.result).contains("a | in it"));
}

/// A report with something of everything that the lines hold: the mirror
/// comparisons, one over its limit, which the block lists, and one within
/// it; a mismatch of paths that numbered differently, which it lists too;
/// a net without a mirror image; a group whose coupling falls short, which
/// it lists by its members in the other order; and a group of instances,
/// which it lists alone, by its members in the other order too.
fn everything() -> SymmetryReport {
    let over = MirrorComparison {
        quantity: "capacitance between M1.d and vss".into(),
        mirror: "capacitance between M2.d and vss".into(),
        value: 1.0,
        mirror_value: 1.2,
        unit: "fF".into(),
        limit: 0.02,
        nets: names(&["M1.d", "vss"]),
        mirror_nets: names(&["M2.d", "vss"]),
        ..MirrorComparison::default()
    };
    let paths = SymmetryMismatch {
        quantity: "resistance on vdd between M3.s and the pin (2 paths)".into(),
        mirror: "resistance on vdd between M4.s and the pin (3 paths)".into(),
        value: 5.0,
        mirror_value: 6.0,
        unit: "ohm".into(),
        nets: names(&["vdd"]),
        devices: names(&["M3"]),
        mirror_nets: names(&["vdd"]),
        mirror_devices: names(&["M4"]),
        ..SymmetryMismatch::default()
    };
    let short = MemberComparison {
        net: "s".into(),
        member: "M1".into(),
        value: 0.5,
        other: "M2".into(),
        other_value: 0.2,
        limit: 0.05,
        unit: "fF".into(),
        ..MemberComparison::default()
    };
    SymmetryReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        symmetric: true,
        typical_state: "the DC state midway".into(),
        compared: 3,
        mismatches: vec![
            SymmetryMismatch {
                quantity: over.quantity.clone(),
                mirror: over.mirror.clone(),
                value: over.value,
                mirror_value: over.mirror_value,
                unit: over.unit.clone(),
                nets: over.nets.clone(),
                mirror_nets: over.mirror_nets.clone(),
                ..SymmetryMismatch::default()
            },
            paths,
        ],
        comparisons: vec![
            over,
            MirrorComparison {
                quantity: "resistance on vss between M1.s and the pin".into(),
                mirror: "resistance on vss between M2.s and the pin".into(),
                value: 10.0,
                mirror_value: 10.1,
                unit: "ohm".into(),
                limit: 1.2,
                nets: names(&["vss"]),
                devices: names(&["M1"]),
                mirror_nets: names(&["vss"]),
                mirror_devices: names(&["M2"]),
                ..MirrorComparison::default()
            },
        ],
        unmirrored: vec!["out".into()],
        groups: vec![
            GroupParasitics {
                group: "M1+M2".into(),
                members: vec!["M1".into(), "M2".into()],
                level: "precise".into(),
                rules: vec![
                    ParasiticRule {
                        compared: 2,
                        worst: MessageField::some(MemberComparison {
                            net: "s".into(),
                            member: "M1".into(),
                            value: 1e-6,
                            other: "M2".into(),
                            other_value: 2e-6,
                            limit: 3e-5,
                            unit: "V".into(),
                            ..MemberComparison::default()
                        }),
                        ..rule("wiring_drop_match")
                    },
                    ParasiticRule {
                        compared: 1,
                        worst: MessageField::some(short.clone()),
                        shortfalls: vec![short],
                        ..rule("equal_coupling_per_unit")
                    },
                ],
                ..GroupParasitics::default()
            },
            GroupParasitics {
                group: "X1+X2".into(),
                members: vec!["X1".into(), "X2".into()],
                level: "moderate".into(),
                not_checked: "groups of instances aren't compared yet".into(),
                ..GroupParasitics::default()
            },
        ],
        ..SymmetryReport::default()
    }
}

fn everything_listed() -> Listed {
    listed(
        &[
            "symmetry|capacitance between M1.d and vss|0.3|a stub",
            "symmetry|resistance on vdd between M3.s and the pin (2 paths)||paths differ",
            "symmetry|M2+M1: equal_coupling_per_unit||side by side",
            "symmetry|X2+X1||matched in their own blocks",
        ],
        &[],
    )
}

/// What the block accepts, each item that it names accepted with its
/// reason and bound, in the report's order, and the rest of what the
/// lines say: Not OK, as the block lists what falls short, though it lists
/// a group that the check doesn't compare too.
#[test]
fn what_the_block_accepts_and_every_item() {
    let (symmetry, drops) = lines_of(&everything(), &everything_listed());
    assert_eq!(symmetry.rating, Rating::NOT_OK);
    assert_eq!(
        symmetry.result,
        "Every other rule met. Accepts `M2+M1: equal_coupling_per_unit`: side by side. Accepts \
         `X2+X1`: matched in their own blocks. Accepts `capacitance between M1.d and vss` (at \
         most 0.3): a stub. Accepts `resistance on vdd between M3.s and the pin (2 paths)`: \
         paths differ. Not compared as mirror images, as the pairs give them none: `out`. \
         `X1+X2` not compared: groups of instances aren't compared yet"
    );
    let named: Vec<(&str, &str, bool, bool, &str)> = symmetry
        .items
        .iter()
        .map(|i| {
            (
                i.item.as_str(),
                i.quantity.as_str(),
                i.held,
                i.over,
                i.accepted.as_str(),
            )
        })
        .collect();
    assert_eq!(
        named,
        [
            (
                "capacitance between M1.d and vss",
                MIRROR_IMAGE,
                true,
                true,
                "a stub"
            ),
            (
                "resistance on vss between M1.s and the pin",
                MIRROR_IMAGE,
                true,
                false,
                ""
            ),
            (
                "resistance on vdd between M3.s and the pin (2 paths)",
                MIRROR_IMAGE,
                false,
                true,
                "paths differ"
            ),
            ("M1+M2", "", false, false, ""),
            (
                "M1+M2: equal_coupling_per_unit",
                "equal_coupling_per_unit",
                false,
                false,
                "side by side"
            ),
            (
                "M1+M2: equal_coupling_per_unit",
                "equal_coupling_per_unit",
                true,
                true,
                "side by side"
            ),
            ("X1+X2", "", false, false, "matched in their own blocks"),
        ]
    );
    assert_eq!(symmetry.items[6].accepted_as, "X2+X1");
    assert_eq!(symmetry.items[0].at_most, Some(0.3));
    assert!((symmetry.items[0].value - 0.2).abs() < 1e-12);
    assert!((symmetry.items[5].ratio - 6.0).abs() < 1e-12);
    assert_eq!(symmetry.items[5].places[0].nets, ["s"]);
    assert_eq!(problems_of_line(&symmetry), Vec::<String>::new());

    assert_eq!(drops.rating, Rating::OK);
    assert_eq!(
        drops.result,
        "Within their limits. `X1+X2` not compared: groups of instances aren't compared yet"
    );
    assert_eq!(drops.items.len(), 4);
    assert_eq!(drops.items[1].state, "midway");
    assert_eq!(problems_of_line(&drops), Vec::<String>::new());
}

/// What fails the symmetry test fails its line in the test's words: an
/// unlisted shortfall, and a group's drops listed under `symmetry`.
#[test]
fn a_shortfall_unlisted_fails() {
    let (symmetry, drops) = lines_of(
        &everything(),
        &listed(&["drops|M1+M2||within, so stale"], &[]),
    );
    assert_eq!(symmetry.rating, Rating::NOT_OK);
    assert!(
        symmetry.result.starts_with(
            "Fails: capacitance between M1.d and vss differs from its mirror image's, \
             capacitance between M2.d and vss, which known_violations doesn't list for symmetry \
             on sky130A: 1 and 1.2 fF"
        ),
        "{}",
        symmetry.result
    );
    assert_eq!(
        drops.result,
        "Fails: known_violations lists M1+M2 for drops, whose drops are within their limit: \
         remove it from the list"
    );
    for line in [&symmetry, &drops] {
        assert_eq!(
            problems_of_line(line),
            Vec::<String>::new(),
            "{}",
            line.check
        );
    }
}

/// A group's rule listed twice, by its members in two orders, refused in
/// the words of the symmetry test's listing.
#[test]
fn a_group_listed_twice_is_refused() {
    let refused = symmetry_lines(
        &everything(),
        &listed(
            &[
                "symmetry|M1+M2: equal_coupling_per_unit||a",
                "symmetry|M2+M1: equal_coupling_per_unit||b",
            ],
            &[],
        ),
    );
    assert_eq!(
        refused,
        Err("symmetry lists M1+M2: equal_coupling_per_unit twice".to_string())
    );
}

/// `problems_of_line` of the everything report's symmetry line, mutated by
/// `mutate`, with its words left alone.
fn mutated(drops: bool, mutate: impl FnOnce(&mut Line)) -> Vec<String> {
    let (symmetry, drops_line) = lines_of(&everything(), &everything_listed());
    let mut line = if drops { drops_line } else { symmetry };
    assert_eq!(problems_of_line(&line), Vec::<String>::new());
    mutate(&mut line);
    problems_of_line(&line)
}

fn refuses(found: Vec<String>, words: &str) {
    assert!(
        found.iter().any(|p| p.contains(words)),
        "{words:?} not among {found:?}"
    );
}

#[test]
fn a_misstated_ratio_is_refused() {
    refuses(
        mutated(false, |l| l.items[0].ratio *= 2.0),
        "ratio isn't its excess",
    );
}

#[test]
fn a_misstated_over_is_refused() {
    refuses(mutated(false, |l| l.items[1].over = true), "is over where");
    refuses(
        mutated(false, |l| l.items[6].over = true),
        "without a figure is over",
    );
}

#[test]
fn a_least_is_refused() {
    refuses(mutated(false, |l| l.items[0].least = true), "is a least");
}

#[test]
fn a_value_that_isnt_a_difference_is_refused() {
    refuses(
        mutated(false, |l| l.items[1].value = -l.items[1].value),
        "isn't a difference",
    );
}

#[test]
fn an_acceptances_reason_not_copied_is_refused() {
    refuses(
        mutated(false, |l| l.items[0].accepted = String::new()),
        "hasn't the reason and bound",
    );
    refuses(
        mutated(false, |l| l.items[4].accepted = "another".into()),
        "hasn't the reason and bound",
    );
}

#[test]
fn an_acceptances_bound_not_copied_is_refused() {
    refuses(
        mutated(false, |l| l.items[0].at_most = Some(0.5)),
        "hasn't the reason and bound",
    );
    refuses(
        mutated(false, |l| l.items[0].at_most = None),
        "hasn't the reason and bound",
    );
}

#[test]
fn an_item_accepted_that_no_acceptance_names_is_refused() {
    refuses(
        mutated(false, |l| l.items[1].accepted = "a stub".into()),
        "no acceptance names it so",
    );
}

#[test]
fn an_acceptance_of_another_statement_is_refused() {
    refuses(
        mutated(false, |l| {
            for s in &mut l.sentences {
                if let Some(Says::Acceptance(a)) = &mut s.of {
                    a.statement = "waiver".into();
                }
            }
        }),
        "not of its exceptions file",
    );
}

/// A group's own item is accepted only where the check doesn't compare it,
/// of the symmetry line, by an acceptance that names it alone: neither
/// unaccepted, nor accepted with another reason, as another group, with a
/// bound, of a compared group, or of the drops line.
#[test]
fn a_group_s_acceptance_is_held_both_ways() {
    refuses(
        mutated(false, |l| {
            l.items[6].accepted = String::new();
            l.items[6].accepted_by = String::new();
            l.items[6].accepted_as = String::new();
        }),
        "hasn't the reason and bound of the acceptance that names it",
    );
    refuses(
        mutated(false, |l| {
            l.sentences.retain(|s| {
                !matches!(&s.of, Some(Says::Acceptance(a))
                    if a.items.iter().any(|i| i.item == "X2+X1"))
            });
        }),
        "isn't measured, or differs, but no acceptance names it",
    );
    refuses(
        mutated(false, |l| l.items[6].accepted = "another".into()),
        "hasn't the reason and bound of the acceptance that names it",
    );
    refuses(
        mutated(false, |l| l.items[6].accepted_as = "X1+X3".into()),
        "hasn't the reason and bound of the acceptance that names it",
    );
    refuses(
        mutated(false, |l| l.items[6].at_most = Some(1.0)),
        "has a rule or an acceptance of its own",
    );
    refuses(
        mutated(false, |l| {
            l.items[3].accepted = "matched in their own blocks".into();
            l.items[3].accepted_by = KNOWN_VIOLATION.into();
        }),
        "has a rule or an acceptance of its own",
    );
    refuses(
        mutated(true, |l| {
            l.items[3].accepted = "matched in their own blocks".into();
            l.items[3].accepted_by = KNOWN_VIOLATION.into();
        }),
        "has a rule or an acceptance of its own",
    );
    // An acceptance of the group, once the check compares it.
    refuses(
        mutated(false, |l| l.items[6].unchecked = String::new()),
        "has a rule or an acceptance of its own",
    );
    // An acceptance of a group that the line hasn't.
    refuses(
        mutated(false, |l| {
            for s in &mut l.sentences {
                if let Some(Says::Acceptance(a)) = &mut s.of {
                    for accepted in &mut a.items {
                        if accepted.item == "X2+X1" {
                            accepted.item = "X3+X1".into();
                        }
                    }
                }
            }
        }),
        "names no item",
    );
}

#[test]
fn items_out_of_the_reports_order_are_refused() {
    refuses(
        mutated(false, |l| l.items.swap(1, 2)),
        "comes after a mismatch",
    );
    refuses(
        mutated(false, |l| l.items.swap(2, 3)),
        "comes after a group's",
    );
    refuses(
        mutated(false, |l| l.items.swap(3, 4)),
        "doesn't follow its rule, or isn't of it",
    );
    refuses(
        mutated(false, |l| {
            let last = l.items.pop().expect("an item");
            l.items.insert(3, last);
        }),
        "out of the report's order",
    );
    refuses(
        mutated(false, |l| {
            l.checked_by.get_or_insert_default().groups.reverse()
        }),
        "out of the report's order",
    );
}

#[test]
fn a_clause_of_the_wrong_kind_is_refused() {
    let whose = |to: Whose| {
        move |l: &mut Line| {
            for s in &mut l.sentences {
                if let Some(Says::LeftOut(left_out)) = &mut s.of {
                    left_out.whose = to.into();
                }
            }
        }
    };
    refuses(mutated(false, whose(Whose::PDK)), "of a kind that its line");
    refuses(
        mutated(true, whose(Whose::REPORT)),
        "of a kind that its line",
    );
    refuses(
        mutated(false, |l| {
            for s in &mut l.sentences {
                if let Some(Says::LeftOut(left_out)) = &mut s.of {
                    left_out.why = "another reason".into();
                }
            }
        }),
        "isn't its structure's words",
    );
    refuses(
        mutated(false, |l| l.items[6].unchecked = String::new()),
        "aren't those whose items say why",
    );
}

#[test]
fn a_resting_of_another_kind_is_refused() {
    refuses(
        mutated(true, |l| {
            l.rests_on.push(Resting {
                words: "with it".into(),
                kind: resting::Kind::AGAINST_ESTIMATE.into(),
                ..Resting::default()
            });
        }),
        "isn't its units' spread",
    );
}

#[test]
fn what_checked_it_misstated_is_refused() {
    refuses(
        mutated(true, |l| {
            l.checked_by.get_or_insert_default().states = vec!["another state".into()];
        }),
        "isn't its groups' and its state's words",
    );
    refuses(
        mutated(true, |l| {
            l.items[1].quantity = "equal_coupling_per_unit".into()
        }),
        "of the other line's rules",
    );
    refuses(
        mutated(false, |l| {
            l.items[4].item = "M3+M4: equal_coupling_per_unit".into()
        }),
        "isn't its groups' rules' words",
    );
}

/// The gate's consistency check holds the lines' structure by
/// `problems_of_line`, through the table's data.
#[test]
fn the_gate_holds_their_structure() {
    let (symmetry, drops) = lines_of(&everything(), &everything_listed());
    // As the dispatcher takes them, each item naming its acceptance.
    let (symmetry, drops) = (crate::accepts::link(symmetry), crate::accepts::link(drops));
    let table = |lines: Vec<Line>| {
        let (words, counts) = summary(&lines);
        let processes = vec![ProcessTable {
            pdk: "sky130A".into(),
            parts: vec![Part {
                basis: Basis::RULE.into(),
                summary: words,
                counts,
                lines,
                ..Part::default()
            }],
            ..ProcessTable::default()
        }];
        let introduction = crate::render::introduction(&processes);
        SignoffTable {
            processes,
            introduction,
            ..SignoffTable::default()
        }
    };
    let lines = vec![symmetry.clone(), drops];
    assert_eq!(
        crate::gate::consistent(&table(lines.clone())),
        Vec::<String>::new()
    );
    let mut wrong = lines;
    wrong[0].items[0].ratio = 0.0;
    let found = crate::gate::consistent(&table(wrong));
    assert!(
        found
            .iter()
            .any(|p| p.starts_with("sky130A Symmetry: its item")),
        "{found:?}"
    );
}

/// The gate recomputes a passing Symmetry line's rating from what the
/// block accepts of its items, and refuses any other, though the heading
/// counts the line as it is rated.
#[test]
fn the_gate_holds_the_rating_to_the_acceptances() {
    let report = SymmetryReport {
        cell: "toy".into(),
        pdk: "sky130A".into(),
        typical_state: "the DC state midway".into(),
        groups: vec![GroupParasitics {
            group: "X1+X2".into(),
            members: vec!["X1".into(), "X2".into()],
            level: "moderate".into(),
            not_checked: "groups of instances aren't compared yet".into(),
            ..GroupParasitics::default()
        }],
        ..SymmetryReport::default()
    };
    let accepted = listed(&["symmetry|X2+X1||matched in their own blocks"], &[]);
    let (symmetry, _) = lines_of(&report, &accepted);
    assert_eq!(symmetry.rating, Rating::UNSUPPORTED);
    let table = |line: Line| {
        let lines = vec![crate::accepts::link(line)];
        let (words, counts) = summary(&lines);
        let processes = vec![ProcessTable {
            pdk: "sky130A".into(),
            parts: vec![Part {
                basis: Basis::RULE.into(),
                summary: words,
                counts,
                lines,
                ..Part::default()
            }],
            ..ProcessTable::default()
        }];
        let introduction = crate::render::introduction(&processes);
        SignoffTable {
            processes,
            introduction,
            ..SignoffTable::default()
        }
    };
    assert_eq!(
        crate::gate::consistent(&table(symmetry.clone())),
        Vec::<String>::new()
    );
    for rating in [Rating::OK, Rating::NOT_OK] {
        let mut rated = symmetry.clone();
        rated.rating = rating.into();
        let found = crate::gate::consistent(&table(rated));
        assert!(
            found.iter().any(|p| p
                .contains("its rating isn't what the block's acceptances of its items make it")),
            "{rating:?}: {found:?}"
        );
    }
}

/// An item's role, name, quantity, whether held, value, limit, unit,
/// whether over, reason and bound, as a test compares them.
type Owned = (
    String,
    String,
    String,
    bool,
    f64,
    f64,
    String,
    bool,
    String,
    Option<f64>,
);

/// Every field of every item, and the groups named, copied from a known
/// report, in its order: what the line's words don't decide, as the
/// mirror comparisons' order and units, the members, the nets and the
/// groups' levels, and the fields that no symmetry figure has left unset.
#[test]
fn every_item_is_the_reports() {
    let (symmetry, drops) = lines_of(&everything(), &everything_listed());
    type Row<'a> = (
        &'a str,
        &'a str,
        &'a str,
        bool,
        f64,
        f64,
        &'a str,
        bool,
        &'a str,
        Option<f64>,
    );
    let rows = |line: &Line| -> Vec<Owned> {
        line.items
            .iter()
            .map(|i| {
                assert!(i.condition.is_empty() && i.time_s.is_none() && i.estimate.is_empty());
                assert!(!i.least);
                (
                    i.role.clone(),
                    i.item.clone(),
                    i.quantity.clone(),
                    i.held,
                    i.value,
                    i.limit,
                    i.unit.clone(),
                    i.over,
                    i.accepted.clone(),
                    i.at_most,
                )
            })
            .collect()
    };
    let owned = |expected: Vec<Row>| -> Vec<Owned> {
        expected
            .into_iter()
            .map(|(r, i, q, h, v, l, u, o, a, m)| {
                (
                    r.into(),
                    i.into(),
                    q.into(),
                    h,
                    v,
                    l,
                    u.into(),
                    o,
                    a.into(),
                    m,
                )
            })
            .collect()
    };
    let close = |a: &[Owned], b: &[Owned]| {
        assert_eq!(a.len(), b.len(), "{a:?}\n{b:?}");
        for (x, y) in a.iter().zip(b) {
            assert_eq!(
                (&x.0, &x.1, &x.2, x.3, &x.6, x.7, &x.8, x.9),
                (&y.0, &y.1, &y.2, y.3, &y.6, y.7, &y.8, y.9)
            );
            assert!(
                (x.4 - y.4).abs() < 1e-12 && (x.5 - y.5).abs() < 1e-12,
                "{x:?} {y:?}"
            );
        }
    };
    close(
        &rows(&symmetry),
        &owned(vec![
            (
                MIRROR_COMPARISON,
                "capacitance between M1.d and vss",
                MIRROR_IMAGE,
                true,
                0.2,
                0.02,
                "fF",
                true,
                "a stub",
                Some(0.3),
            ),
            (
                MIRROR_COMPARISON,
                "resistance on vss between M1.s and the pin",
                MIRROR_IMAGE,
                true,
                0.1,
                1.2,
                "ohm",
                false,
                "",
                None,
            ),
            (
                MISMATCH,
                "resistance on vdd between M3.s and the pin (2 paths)",
                MIRROR_IMAGE,
                false,
                0.0,
                0.0,
                "ohm",
                true,
                "paths differ",
                None,
            ),
            (GROUP, "M1+M2", "", false, 0.0, 0.0, "", false, "", None),
            (
                RULE,
                "M1+M2: equal_coupling_per_unit",
                "equal_coupling_per_unit",
                false,
                0.0,
                0.0,
                "",
                false,
                "side by side",
                None,
            ),
            (
                COMPARISON,
                "M1+M2: equal_coupling_per_unit",
                "equal_coupling_per_unit",
                true,
                0.3,
                0.05,
                "fF",
                true,
                "side by side",
                None,
            ),
            (
                GROUP,
                "X1+X2",
                "",
                false,
                0.0,
                0.0,
                "",
                false,
                "matched in their own blocks",
                None,
            ),
        ]),
    );
    close(
        &rows(&drops),
        &owned(vec![
            (GROUP, "M1+M2", "", false, 0.0, 0.0, "", false, "", None),
            (
                RULE,
                "M1+M2",
                "wiring_drop_match",
                false,
                0.0,
                0.0,
                "",
                false,
                "",
                None,
            ),
            (
                COMPARISON,
                "M1+M2",
                "wiring_drop_match",
                true,
                1e-6,
                3e-5,
                "V",
                false,
                "",
                None,
            ),
            (GROUP, "X1+X2", "", false, 0.0, 0.0, "", false, "", None),
        ]),
    );
    let place = |line: &Line, at: usize| line.items[at].places.clone();
    assert_eq!(
        place(&symmetry, 5),
        [Place {
            devices: vec!["M1".into(), "M2".into()],
            nets: vec!["s".into()],
            ..Place::default()
        }]
    );
    assert_eq!(place(&drops, 2)[0].devices, ["M1", "M2"]);
    assert_eq!(place(&drops, 2)[0].nets, ["s"]);
    // A mirror image's item by the parasitic's place and its image's, of
    // the report's nets and devices; a group's and its rules' by its members.
    let mirrored = |role: &str, nets: &[&str], devices: &[&str]| Place {
        role: role.into(),
        nets: names(nets),
        devices: names(devices),
        ..Place::default()
    };
    let members = |devices: &[&str]| {
        vec![Place {
            devices: names(devices),
            ..Place::default()
        }]
    };
    assert_eq!(
        place(&symmetry, 0),
        [
            mirrored(PARASITIC, &["M1.d", "vss"], &[]),
            mirrored(MIRROR_IMAGE, &["M2.d", "vss"], &[])
        ]
    );
    assert_eq!(
        place(&symmetry, 1),
        [
            mirrored(PARASITIC, &["vss"], &["M1"]),
            mirrored(MIRROR_IMAGE, &["vss"], &["M2"])
        ]
    );
    assert_eq!(
        place(&symmetry, 2),
        [
            mirrored(PARASITIC, &["vdd"], &["M3"]),
            mirrored(MIRROR_IMAGE, &["vdd"], &["M4"])
        ]
    );
    for at in [3, 4] {
        assert_eq!(place(&symmetry, at), members(&["M1", "M2"]), "{at}");
    }
    assert_eq!(place(&symmetry, 6), members(&["X1", "X2"]));
    for at in [0, 1] {
        assert_eq!(place(&drops, at), members(&["M1", "M2"]), "{at}");
    }
    assert_eq!(place(&drops, 3), members(&["X1", "X2"]));
    for line in [&symmetry, &drops] {
        let groups: Vec<(&str, &str)> = line
            .checked_by
            .groups
            .iter()
            .map(|g| (g.name.as_str(), g.level.as_str()))
            .collect();
        assert_eq!(groups, [("M1+M2", "precise"), ("X1+X2", "moderate")]);
    }
    assert_eq!(
        symmetry.items[6].unchecked,
        "groups of instances aren't compared yet"
    );
    assert!(symmetry.items.iter().all(|i| i.state.is_empty()));
    assert!(drops.items[1..3].iter().all(|i| i.state == "midway"));
    assert_eq!(
        drops.items[1].detail,
        "2 compared, 0 left to the mirrored pairs"
    );
    let short = everything().groups[0].rules[1].shortfalls[0].clone();
    assert_eq!(symmetry.items[5].detail, describe(&short, false));
    assert_eq!(
        symmetry.items[0].detail,
        "1 fF against its mirror image's, capacitance between M2.d and vss, 1.2 fF"
    );
}

/// A rule that isn't measured keeps why on its own item, and a group's
/// level its own, as the report gives them.
/// A DAC's split bit: C6 on b6 and C7_0 and C7_2 in parallel on b7, a
/// group whose coupling compares C6 with the element `{C7_0+C7_2}`, a
/// label that is no device's; and C7_0 and C7_2 alone, one element, which
/// has nothing to compare.
fn split_bit() -> SymmetryReport {
    let short = MemberComparison {
        net: "top".into(),
        member: "{C7_0+C7_2}".into(),
        value: 0.15,
        other: "C6".into(),
        other_value: 0.1,
        limit: 0.0306,
        unit: "fF".into(),
        member_devices: names(&["C7_0", "C7_2"]),
        other_devices: names(&["C6"]),
        ..MemberComparison::default()
    };
    SymmetryReport {
        cell: "dac".into(),
        pdk: "gf180mcuD".into(),
        groups: vec![
            GroupParasitics {
                group: "C6+C7_0+C7_2".into(),
                members: names(&["C6", "C7_0", "C7_2"]),
                level: "precise".into(),
                rules: vec![ParasiticRule {
                    compared: 1,
                    worst: MessageField::some(short.clone()),
                    shortfalls: vec![short],
                    unit_spread: 0.01,
                    passive: true,
                    ..rule("equal_coupling_per_unit")
                }],
                ..GroupParasitics::default()
            },
            GroupParasitics {
                group: "C7_0+C7_2".into(),
                members: names(&["C7_0", "C7_2"]),
                level: "precise".into(),
                rules: vec![ParasiticRule {
                    passive: true,
                    ..rule("equal_coupling_per_unit")
                }],
                ..GroupParasitics::default()
            },
        ],
        ..SymmetryReport::default()
    }
}

/// A comparison of two elements is placed on each one's members, by its
/// role, with the net that they share; it is the group's rule's item, which
/// the block accepts by its members in any order, as no listing names an
/// element; and a passive group's coupling that has nothing to compare
/// says so, in the reading's words, rather than "0 compared".
#[test]
fn a_split_bit_s_comparison_is_placed_on_both_elements() {
    let accepted = listed(
        &["symmetry|C7_2+C6+C7_0: equal_coupling_per_unit||the split bit's tiles differ"],
        &[],
    );
    let (symmetry, _) = lines_of(&split_bit(), &accepted);
    assert_eq!(problems_of_line(&symmetry), Vec::<String>::new());
    assert_eq!(symmetry.rating, Rating::NOT_OK);
    let comparison = &symmetry.items[2];
    assert_eq!(
        (
            comparison.role.as_str(),
            comparison.item.as_str(),
            comparison.accepted.as_str(),
            comparison.accepted_as.as_str()
        ),
        (
            COMPARISON,
            "C6+C7_0+C7_2: equal_coupling_per_unit",
            "the split bit's tiles differ",
            "C7_2+C6+C7_0: equal_coupling_per_unit"
        )
    );
    assert_eq!(
        comparison.places,
        [
            Place {
                role: ELEMENT.into(),
                devices: names(&["C7_0", "C7_2"]),
                nets: names(&["top"]),
                ..Place::default()
            },
            Place {
                role: OTHER_ELEMENT.into(),
                devices: names(&["C6"]),
                nets: names(&["top"]),
                ..Place::default()
            },
        ]
    );
    assert_eq!(
        comparison.detail,
        "{C7_0+C7_2}'s other end 0.15 fF and C6's 0.1 fF per unit to top, 0.05 fF apart \
         (limit 0.0306 fF)"
    );
    let nothing = &symmetry.items[4];
    assert_eq!(
        (
            nothing.role.as_str(),
            nothing.item.as_str(),
            nothing.detail.as_str()
        ),
        (
            RULE,
            "C7_0+C7_2: equal_coupling_per_unit",
            "nothing to compare, no net that the members share has two elements, the members on \
             the same two nets being one"
        )
    );
    // The coupling left unchecked for a capacitor beside an element, which
    // the block accepts by the same rule: nothing measured falls short, so
    // the line is Unsupported.
    let mut outside = split_bit();
    outside.groups.truncate(1);
    outside.groups[0].rules[0] = ParasiticRule {
        not_checked: "C9 is on top and b7 too, outside the group: the capacitance between those \
                      nets is of its units as well as C7_0 and C7_2's, so it gives no coupling \
                      per unit of the group's"
            .into(),
        ..rule("equal_coupling_per_unit")
    };
    let (unchecked, _) = lines_of(&outside, &accepted);
    assert_eq!(problems_of_line(&unchecked), Vec::<String>::new());
    assert_eq!(unchecked.rating, Rating::UNSUPPORTED);
    assert_eq!(unchecked.items[1].accepted, "the split bit's tiles differ");
}

/// A bank's comparison of the element of M1 and M2, in parallel, with M3 is
/// placed on both as a split bit's is, in a MOSFET group's words, and its
/// report needs no listing.
#[test]
fn a_parallel_mosfet_s_comparison_is_placed_on_both_elements() {
    let mut bank = split_bit();
    bank.groups.truncate(1);
    let group = &mut bank.groups[0];
    (group.group, group.members) = ("M1+M2+M3".into(), names(&["M1", "M2", "M3"]));
    let worst = MemberComparison {
        net: "g".into(),
        member: "{M1+M2}".into(),
        value: 0.105,
        other: "M3".into(),
        other_value: 0.1,
        limit: 0.011,
        unit: "fF".into(),
        member_devices: names(&["M1", "M2"]),
        other_devices: names(&["M3"]),
        ..MemberComparison::default()
    };
    group.rules[0] = ParasiticRule {
        compared: 1,
        worst: MessageField::some(worst),
        ..rule("equal_coupling_per_unit")
    };
    let (symmetry, _) = lines_of(&bank, &listed(&[], &[]));
    assert_eq!(problems_of_line(&symmetry), Vec::<String>::new());
    assert_eq!(symmetry.rating, Rating::OK);
    let comparison = &symmetry.items[2];
    let placed: Vec<(&str, &[String])> = (comparison.places.iter())
        .map(|place| (place.role.as_str(), place.devices.as_slice()))
        .collect();
    assert_eq!(
        placed,
        [
            (ELEMENT, &names(&["M1", "M2"])[..]),
            (OTHER_ELEMENT, &names(&["M3"])[..])
        ]
    );
    assert_eq!(
        comparison.detail,
        "{M1+M2}'s drain 0.105 fF and M3's 0.1 fF per finger to g, 0.005 fF apart (limit 0.011 \
         fF)"
    );
}

/// The gate holds a comparison's places to the sides that its detail
/// names, of its group's members: it refuses an element placed on another
/// bit's member, even one of the group, or on a member outside it, a side
/// left empty, a member twice, the places' roles swapped or their nets
/// apart, the elements' shape on another rule's comparison, and two
/// members placed as elements.
#[test]
fn a_comparison_s_places_are_the_sides_that_it_names() {
    let mut report = split_bit();
    report.groups[0].group = "C6+C7_0+C7_2+C8".into();
    report.groups[0].members.push("C8".into());
    let (symmetry, _) = lines_of(&report, &listed(&[], &[]));
    assert_eq!(problems_of_line(&symmetry), Vec::<String>::new());
    let refused = |mutate: &dyn Fn(&mut Vec<Place>)| {
        let mut line = symmetry.clone();
        mutate(&mut line.items[2].places);
        refuses(
            problems_of_line(&line),
            "isn't placed by the members that it compares",
        );
    };
    refused(&|places| places[0].devices = names(&["C7_0", "C8"]));
    refused(&|places| places[0].devices = names(&["C7_0", "C9"]));
    refused(&|places| places[1].devices.clear());
    refused(&|places| places[1].devices = names(&["C7_0"]));
    refused(&|places| places.swap(0, 1));
    refused(&|places| places[1].nets = names(&["b6"]));
    // Both places on a net that the detail doesn't name, or on two nets.
    refused(&|places| {
        for place in places.iter_mut() {
            place.nets = names(&["b6"]);
        }
    });
    refused(&|places| {
        for place in places.iter_mut() {
            place.nets = names(&["top", "b6"]);
        }
    });
    // An element's members out of the group's order.
    refused(&|places| places[0].devices = names(&["C7_2", "C7_0"]));
    refused(&|places| {
        *places = vec![Place {
            devices: names(&["C7_0", "C7_2", "C6"]),
            nets: names(&["top"]),
            ..Place::default()
        }]
    });
    let mut drops = symmetry.clone();
    drops.items[2].quantity = "wiring_drop_match".into();
    refuses(
        problems_of_line(&drops),
        "isn't placed by the members that it compares",
    );
    // Words that name C60 where the place links C6, which a label that
    // only begins another's doesn't name; and an element's members and
    // words both out of the group's order.
    let mut named = symmetry.clone();
    named.items[2].detail = named.items[2].detail.replace("and C6's", "and C60's");
    refuses(
        problems_of_line(&named),
        "isn't placed by the members that it compares",
    );
    let mut reversed = symmetry.clone();
    reversed.items[2].detail = reversed.items[2]
        .detail
        .replace("{C7_0+C7_2}", "{C7_2+C7_0}");
    reversed.items[2].places[0].devices = names(&["C7_2", "C7_0"]);
    refuses(
        problems_of_line(&reversed),
        "isn't placed by the members that it compares",
    );
    // Two elements' places are a coupling's in fF on one named net alone:
    // not of another unit, and not on no net.
    let mut unitless = symmetry.clone();
    unitless.items[2].unit = String::new();
    refuses(
        problems_of_line(&unitless),
        "isn't placed by the members that it compares",
    );
    let mut netless = symmetry.clone();
    for place in &mut netless.items[2].places {
        place.nets.clear();
    }
    refuses(
        problems_of_line(&netless),
        "isn't placed by the members that it compares",
    );
    // Two members, M1 and M2, placed as two elements.
    let (toyed, _) = lines_of(&everything(), &everything_listed());
    let at = (toyed.items.iter())
        .position(|i| i.role == COMPARISON && i.quantity == "equal_coupling_per_unit")
        .expect("a coupling's comparison");
    // Of two members too, words that name another than the place's.
    let mut other = toyed.clone();
    other.items[at].detail = other.items[at].detail.replacen("M1", "M10", 1);
    refuses(
        problems_of_line(&other),
        "isn't placed by the members that it compares",
    );
    let mut line = toyed.clone();
    line.items[at].places = ["M1", "M2"]
        .iter()
        .zip([ELEMENT, OTHER_ELEMENT])
        .map(|(device, role)| Place {
            role: role.into(),
            devices: names(&[device]),
            nets: names(&["s"]),
            ..Place::default()
        })
        .collect();
    refuses(
        problems_of_line(&line),
        "isn't placed by the members that it compares",
    );
}

/// The table refuses a report whose comparison's sides aren't two of its
/// group's members or electrical elements: a side of a member outside the
/// group or of none, a member on both sides, a label that isn't its
/// members', two elements of one member each, and elements of another
/// rule.
#[test]
fn a_report_s_comparison_of_other_sides_is_refused() {
    let refused = |mutate: &dyn Fn(&mut MemberComparison, &mut ParasiticRule)| {
        let mut report = split_bit();
        let rule = &mut report.groups[0].rules[0];
        let mut worst = rule.worst.as_option().cloned().expect("a worst");
        mutate(&mut worst, rule);
        let refusal = format!(
            "the symmetry report's `C6+C7_0+C7_2: {}` compares {} with {}, which are no two of \
             its members or of its electrical elements",
            rule.rule, worst.member, worst.other
        );
        rule.worst = MessageField::some(worst.clone());
        rule.shortfalls = vec![worst];
        assert_eq!(
            symmetry_lines(&report, &listed(&[], &[])).map(|_| ()),
            Err(refusal)
        );
    };
    refused(&|c, _| {
        c.member = "{C7_0+C9}".into();
        c.member_devices = names(&["C7_0", "C9"]);
    });
    refused(&|c, _| {
        c.other = String::new();
        c.other_devices.clear();
    });
    refused(&|c, _| {
        c.other = "C7_0".into();
        c.other_devices = names(&["C7_0"]);
    });
    refused(&|c, _| c.member = "{C7_2+C7_0}".into());
    // An element's members, and its label, out of the group's order.
    refused(&|c, _| {
        c.member = "{C7_2+C7_0}".into();
        c.member_devices = names(&["C7_2", "C7_0"]);
    });
    refused(&|c, _| {
        c.member = "C7_0".into();
        c.member_devices = names(&["C7_0"]);
    });
    refused(&|_, rule| rule.rule = "wiring_drop_match".into());
    refused(&|c, _| {
        c.member = "C9".into();
        c.member_devices.clear();
        c.other_devices.clear();
    });
}

/// A group of MOSFETs whose coupling compares nothing and leaves nothing to
/// the pairs keeps its words, "0 compared, 0 left to the mirrored pairs",
/// as the low-offset and the Miller OTAs' loads have them.
#[test]
fn a_mosfet_group_s_coupling_that_compares_nothing_keeps_its_count() {
    let mut report = toy();
    report.groups[0].rules[1].covered = 0;
    let (symmetry, _) = lines_of(&report, &listed(&[], &[]));
    let coupling = (symmetry.items.iter())
        .find(|i| i.role == RULE && i.quantity == "equal_coupling_per_unit")
        .expect("the coupling's rule");
    assert_eq!(coupling.detail, "0 compared, 0 left to the mirrored pairs");
    assert_eq!(problems_of_line(&symmetry), Vec::<String>::new());
}

#[test]
fn a_rule_not_measured_keeps_why() {
    let mut report = toy();
    report.groups[0].level = "minimal without same well".into();
    report.groups[0].rules[0].not_checked = "its members are off at the DC state midway".into();
    let (_, drops) = lines_of(&report, &listed(&["drops|M2+M1||off by design"], &[]));
    assert_eq!(drops.items[1].role, RULE);
    assert_eq!(
        drops.items[1].unchecked,
        "its members are off at the DC state midway"
    );
    assert_eq!(drops.items[1].accepted, "off by design");
    assert_eq!(
        drops.checked_by.groups[0].level,
        "minimal without same well"
    );
    assert_eq!(problems_of_line(&drops), Vec::<String>::new());
}

/// A Drops line that passes is rated by what the block accepts of it
/// (`passed_rating`): drops left unchecked, as no point tells the cards of
/// C7_0 and C7_2 apart, and listed, Unsupported; drops that fall short and
/// are listed, Not OK; and the gate refuses any other rating of either.
#[test]
fn accepted_drops_are_rated_by_whether_they_were_measured() {
    let mut report = toy();
    report.groups[0].rules[0].not_checked = "the cards of C7_0 and C7_2, in parallel on the \
        same nets, can't be told apart, as the extraction gives the card XC7 no point"
        .into();
    let (_, drops) = lines_of(&report, &listed(&["drops|M1+M2||no points"], &[]));
    assert_eq!(drops.rating, Rating::UNSUPPORTED);
    assert_eq!(drops.items[1].accepted, "no points");
    assert_eq!(problems_of_line(&drops), Vec::<String>::new());
    let mut tampered = drops.clone();
    tampered.rating = Rating::NOT_OK.into();
    assert_eq!(
        problems_of_line(&tampered),
        ["its rating isn't what the block's acceptances of its items make it"]
    );

    let mut short = toy();
    short.groups[0].rules[0].worst = MessageField::some(MemberComparison {
        net: "tail".into(),
        member: "M1".into(),
        value: 0.2,
        other: "M2".into(),
        other_value: 0.1,
        limit: 0.05,
        unit: "V".into(),
        ..MemberComparison::default()
    });
    short.groups[0].rules[0].shortfalls = vec![short.groups[0].rules[0].worst.clone().unwrap()];
    let (_, drops) = lines_of(&short, &listed(&["drops|M1+M2||the layout's choice"], &[]));
    assert_eq!(drops.rating, Rating::NOT_OK);
    assert_eq!(problems_of_line(&drops), Vec::<String>::new());
    let mut tampered = drops.clone();
    tampered.rating = Rating::UNSUPPORTED.into();
    assert_eq!(
        problems_of_line(&tampered),
        ["its rating isn't what the block's acceptances of its items make it"]
    );
}

/// A rule's name is any words that the report gives: one named "" or
/// "mirror image", as no rule of Ledare's is, is told from a group's own
/// item and from a mirror image's by its role, and its line, whose words
/// are table.py's, passes.
#[test]
fn a_rule_named_as_another_role_is_told_by_its_role() {
    for name in ["", MIRROR_IMAGE, "group", "comparison"] {
        let report = SymmetryReport {
            groups: vec![GroupParasitics {
                group: "M1+M2".into(),
                members: vec!["M1".into(), "M2".into()],
                rules: vec![rule(name)],
                ..GroupParasitics::default()
            }],
            ..SymmetryReport::default()
        };
        let (symmetry, drops) = lines_of(&report, &listed(&[], &[]));
        assert_eq!(symmetry.result, "Every rule met", "{name:?}");
        assert_eq!(symmetry.by, format!("The {name} of `M1+M2`"));
        for line in [&symmetry, &drops] {
            assert_eq!(problems_of_line(line), Vec::<String>::new(), "{name:?}");
        }
        let mut with_comparison = report.clone();
        with_comparison.groups[0].rules[0].worst = MessageField::some(MemberComparison {
            member: "M1".into(),
            other: "M2".into(),
            limit: 1.0,
            ..MemberComparison::default()
        });
        let (symmetry, _) = lines_of(&with_comparison, &listed(&[], &[]));
        assert_eq!(
            problems_of_line(&symmetry),
            Vec::<String>::new(),
            "{name:?}"
        );
    }
}

/// A listed group's drops, compared at 3 and 1 V within 1 V, as the
/// review's reproduction has them.
fn reviewed() -> (Line, Line) {
    let comparison = MemberComparison {
        net: "s".into(),
        member: "M1".into(),
        other: "M2".into(),
        value: 3.0,
        other_value: 1.0,
        limit: 1.0,
        unit: "V".into(),
        ..MemberComparison::default()
    };
    let asked = |name: &str| ParasiticRule {
        compared: 1,
        worst: MessageField::some(comparison.clone()),
        shortfalls: vec![comparison.clone()],
        ..rule(name)
    };
    let mut report = toy();
    report.groups[0].rules = vec![asked("wiring_drop_match"), asked("equal_coupling_per_unit")];
    lines_of(
        &report,
        &listed(
            &[
                "symmetry|M2+M1: equal_coupling_per_unit|2.5|intentional",
                "drops|M2+M1|2.5|intentional",
            ],
            &[],
        ),
    )
}

fn reviewed_mutated(drops: bool, mutate: impl FnOnce(&mut Line)) -> Vec<String> {
    let (symmetry, drops_line) = reviewed();
    let mut line = if drops { drops_line } else { symmetry };
    assert_eq!(problems_of_line(&line), Vec::<String>::new());
    mutate(&mut line);
    problems_of_line(&line)
}

fn compared_at(line: &Line) -> usize {
    line.items
        .iter()
        .position(|i| i.role == COMPARISON)
        .expect("a comparison")
}

#[test]
fn a_comparison_of_another_rule_is_refused() {
    for drops in [false, true] {
        refuses(
            reviewed_mutated(drops, |l| {
                let at = compared_at(l);
                l.items[at].quantity = "wrong".into();
            }),
            "doesn't follow its rule, or isn't of it",
        );
    }
}

#[test]
fn a_comparison_of_another_state_is_refused() {
    refuses(
        reviewed_mutated(true, |l| {
            let at = compared_at(l);
            l.items[at].state = "wrong".into();
        }),
        "of a state that isn't its line's",
    );
    refuses(
        reviewed_mutated(true, |l| l.items[1].state = "wrong".into()),
        "of a state that isn't its line's",
    );
    for at in [1, 2] {
        refuses(
            reviewed_mutated(false, |l| l.items[at].state = "the DC state midway".into()),
            "of a state that isn't its line's",
        );
    }
}

#[test]
fn a_field_that_no_symmetry_figure_has_is_refused() {
    for drops in [false, true] {
        refuses(
            reviewed_mutated(drops, |l| l.items[1].condition = "tt".into()),
            "a condition, a time or an estimate",
        );
        refuses(
            reviewed_mutated(drops, |l| l.items[2].time_s = Some(1e-9)),
            "a condition, a time or an estimate",
        );
        refuses(
            reviewed_mutated(drops, |l| l.items[0].estimate = "estimated".into()),
            "a condition, a time or an estimate",
        );
    }
}

#[test]
fn a_role_misstated_is_refused() {
    refuses(
        reviewed_mutated(false, |l| l.items[0].role = String::new()),
        "of a role that its line hasn't",
    );
    refuses(
        reviewed_mutated(true, |l| l.items[1].role = MIRROR_COMPARISON.into()),
        "of a role that its line hasn't",
    );
    refuses(
        reviewed_mutated(false, |l| l.items[1].role = GROUP.into()),
        "has a rule or an acceptance of its own",
    );
    refuses(
        mutated(false, |l| l.items[0].role = MISMATCH.into()),
        "held, or not, against its role",
    );
}

#[test]
fn a_comparison_without_its_members_is_refused() {
    refuses(
        reviewed_mutated(true, |l| l.items[2].places.clear()),
        "isn't placed by the members that it compares",
    );
    refuses(
        reviewed_mutated(true, |l| l.items[1].places = l.items[2].places.clone()),
        "isn't placed by its group's members alone",
    );
}

/// A mirror image's item is placed by two places, its parasitic's and its
/// image's, of what the report says that each is of.
#[test]
fn a_mirror_image_s_places_are_its_parasitic_s_and_its_image_s() {
    let (symmetry, _) = lines_of(&everything(), &everything_listed());
    let [parasitic, image] = &symmetry.items[1].places[..] else {
        panic!("{:?}", symmetry.items[1].places)
    };
    assert_eq!(
        (parasitic.role.as_str(), &parasitic.nets, &parasitic.devices),
        (PARASITIC, &names(&["vss"]), &names(&["M1"]))
    );
    assert_eq!(
        (image.role.as_str(), &image.nets, &image.devices),
        (MIRROR_IMAGE, &names(&["vss"]), &names(&["M2"]))
    );
}

/// A report that doesn't say what a comparison or a group is of is refused,
/// as the check says it of each.
#[test]
fn a_report_that_doesn_t_say_what_an_item_is_of_is_refused() {
    let mut bare = everything();
    bare.comparisons[1].mirror_nets.clear();
    assert_eq!(
        symmetry_lines(&bare, &everything_listed()),
        Err(
            "the symmetry report's `resistance on vss between M1.s and the pin` names no nets of \
             it or of its mirror image"
                .to_string()
        )
    );
    let mut bare = everything();
    bare.mismatches[1].nets = vec![String::new()];
    assert!(symmetry_lines(&bare, &everything_listed()).is_err());
    let mut bare = everything();
    bare.groups[1].members.clear();
    assert_eq!(
        symmetry_lines(&bare, &everything_listed()),
        Err("the symmetry report's group `X1+X2` names no members".to_string())
    );
}

/// The gate holds a mirror image's places to what its words name, and a
/// group's to its members, which its name joins.
#[test]
fn a_misplaced_item_is_refused() {
    let wrong = "is placed by what its words don't name";
    let roles = "has places of other roles, or with more than nets and devices";
    refuses(
        mutated(false, |l| l.items[0].places.clear()),
        "hasn't a place for its parasitic and one for its mirror image",
    );
    refuses(
        mutated(false, |l| {
            l.items[0].places.pop();
        }),
        "hasn't a place for its parasitic and one for its mirror image",
    );
    refuses(mutated(false, |l| l.items[0].places.swap(0, 1)), roles);
    refuses(
        mutated(false, |l| l.items[1].places[0].layer = "m1".into()),
        roles,
    );
    // Another net, the nets in another order, a net more.
    refuses(
        mutated(false, |l| l.items[0].places[0].nets[1] = "vdd".into()),
        wrong,
    );
    refuses(
        mutated(false, |l| l.items[0].places[1].nets.reverse()),
        wrong,
    );
    refuses(
        mutated(false, |l| l.items[1].places[0].nets.push("vdd".into())),
        wrong,
    );
    // A capacitance's device, a resistance's device dropped or another.
    refuses(
        mutated(false, |l| l.items[0].places[0].devices = names(&["M1"])),
        wrong,
    );
    refuses(
        mutated(false, |l| l.items[1].places[0].devices.clear()),
        wrong,
    );
    refuses(
        mutated(false, |l| l.items[1].places[1].devices = names(&["M3"])),
        wrong,
    );
    // A mismatch's paths are its words', its image's devices its detail's.
    refuses(
        mutated(false, |l| l.items[2].places[1].devices = names(&["M3"])),
        wrong,
    );
    // A group's place, and a rule's.
    refuses(
        mutated(false, |l| {
            l.items[3].places[0].devices.pop();
        }),
        "isn't placed by its group's members alone",
    );
    refuses(
        mutated(true, |l| l.items[1].places[0].nets = names(&["s"])),
        "isn't placed by its group's members alone",
    );
    refuses(
        mutated(true, |l| l.items[3].places.clear()),
        "isn't placed by its group's members alone",
    );
}

/// A placed block's nets and devices, which the report and its words name
/// by their path, "X1/mid", hold; and a terminal of devices in parallel
/// names each, by its own pin, in the place's order.
#[test]
fn a_placed_block_s_names_hold() {
    let mut report = everything();
    report.mismatches.clear();
    report.comparisons = vec![
        MirrorComparison {
            quantity: "capacitance between X1/mid and vss".into(),
            mirror: "capacitance between X2/mid and vss".into(),
            value: 1.0,
            mirror_value: 1.0,
            unit: "fF".into(),
            limit: 0.02,
            nets: names(&["X1/mid", "vss"]),
            mirror_nets: names(&["X2/mid", "vss"]),
            ..MirrorComparison::default()
        },
        MirrorComparison {
            quantity: "resistance on X1/X3/n between X1/X3/M1a.d or X1/X3/M1b.s and the pin".into(),
            mirror: "resistance on X2/X3/n between X2/X3/M1.d and X2/M5.s".into(),
            value: 1.0,
            mirror_value: 1.0,
            unit: "ohm".into(),
            limit: 1.02,
            nets: names(&["X1/X3/n"]),
            devices: names(&["X1/X3/M1a", "X1/X3/M1b"]),
            mirror_nets: names(&["X2/X3/n"]),
            mirror_devices: names(&["X2/X3/M1", "X2/M5"]),
            ..MirrorComparison::default()
        },
    ];
    let (symmetry, _) = lines_of(
        &report,
        &listed(&["symmetry|M2+M1: equal_coupling_per_unit||w"], &[]),
    );
    assert_eq!(problems_of_line(&symmetry), Vec::<String>::new());
    let mut moved = symmetry.clone();
    moved.items[1].places[1].devices.reverse();
    refuses(
        problems_of_line(&moved),
        "is placed by what its words don't name",
    );
    // The flat netlist's words, which the check no longer writes, name
    // none of the places.
    let mut flat = report.clone();
    flat.comparisons[0].quantity = "capacitance between XX1.mid and vss".into();
    let (symmetry, _) = lines_of(
        &flat,
        &listed(&["symmetry|M2+M1: equal_coupling_per_unit||w"], &[]),
    );
    refuses(
        problems_of_line(&symmetry),
        "is placed by what its words don't name",
    );
}

#[test]
fn a_bound_that_no_acceptance_names_is_refused() {
    refuses(
        mutated(false, |l| l.items[1].at_most = Some(0.5)),
        "no acceptance names it so",
    );
}

#[test]
fn a_group_left_out_without_its_item_is_refused() {
    refuses(
        mutated(false, |l| l.items[3].unchecked = "another reason".into()),
        "aren't those whose items say why",
    );
}

/// A line that lists names each mismatch that no comparison holds, and
/// each rule not measured, as its test fails a line that doesn't.
#[test]
fn a_listing_line_names_what_its_test_requires() {
    refuses(
        mutated(false, |l| {
            l.items[2].accepted.clear();
            for s in &mut l.sentences {
                if let Some(Says::Acceptance(a)) = &mut s.of {
                    a.items.retain(|i| !i.item.contains("paths"));
                }
            }
        }),
        "isn't measured, or differs, but no acceptance names it",
    );
    refuses(
        mutated(true, |l| l.items[1].unchecked = "no operating point".into()),
        "isn't measured, or differs, but no acceptance names it",
    );
}

#[test]
fn a_measured_item_that_says_why_it_wasnt_is_refused() {
    for drops in [false, true] {
        refuses(
            reviewed_mutated(drops, |l| {
                let at = compared_at(l);
                l.items[at].unchecked = "wrong".into();
            }),
            "was measured, but says why it wasn't",
        );
    }
    refuses(
        mutated(false, |l| l.items[2].unchecked = "wrong".into()),
        "was measured, but says why it wasn't",
    );
}

/// The items' contract of the Symmetry and the Drops lines, from a known
/// report: a rule that an entry accepts, and each of its comparisons,
/// accepted by it (`accepted_by`), named by the entry as the block lists
/// it, its group's members in its order (`accepted_as`), with its reason
/// and bound; a mismatch that an entry names accepted by it, by its own
/// name; and the drops' DC state by its name, as the other reports give
/// theirs, in the items and in what checked the line. Each mutation of the
/// structure, the words left alone, is refused.
#[test]
fn the_items_contract() {
    let (symmetry, drops) = reviewed();
    for line in [&symmetry, &drops] {
        let accepted: Vec<(&str, &str, &str, &str, Option<f64>)> = line
            .items
            .iter()
            .filter(|i| !i.accepted_by.is_empty())
            .map(|i| {
                (
                    i.role.as_str(),
                    i.accepted_by.as_str(),
                    i.accepted_as.as_str(),
                    i.accepted.as_str(),
                    i.at_most,
                )
            })
            .collect();
        let listed = if line.family.as_known() == Some(Family::DROPS) {
            "M2+M1"
        } else {
            "M2+M1: equal_coupling_per_unit"
        };
        assert_eq!(
            accepted,
            [
                (RULE, KNOWN_VIOLATION, listed, "intentional", Some(2.5)),
                (
                    COMPARISON,
                    KNOWN_VIOLATION,
                    listed,
                    "intentional",
                    Some(2.5)
                ),
            ],
            "{}",
            line.check
        );
        assert_eq!(
            crate::gate::contract_of(line),
            Vec::<String>::new(),
            "{}",
            line.check
        );
    }
    assert_eq!(drops.checked_by.states, ["midway"]);
    assert!(
        drops
            .items
            .iter()
            .filter(|i| i.role != GROUP)
            .all(|i| i.state == "midway")
    );
    let (symmetry, _) = lines_of(&everything(), &everything_listed());
    let mismatch = symmetry
        .items
        .iter()
        .find(|i| i.role == MISMATCH)
        .expect("a mismatch");
    assert_eq!(
        (
            mismatch.accepted_by.as_str(),
            mismatch.accepted_as.as_str(),
            mismatch.accepted.as_str()
        ),
        (KNOWN_VIOLATION, "", "paths differ")
    );
    for drops in [false, true] {
        refuses(
            reviewed_mutated(drops, |l| {
                let at = compared_at(l);
                l.items[at].accepted_as.clear();
            }),
            "doesn't follow its rule, or isn't of it",
        );
        refuses(
            reviewed_mutated(drops, |l| {
                for item in &mut l.items {
                    item.accepted_as.clear();
                }
            }),
            "hasn't the reason and bound of the acceptance that names it",
        );
        refuses(
            reviewed_mutated(drops, |l| {
                for item in &mut l.items {
                    item.accepted_by.clear();
                }
            }),
            "hasn't the reason and bound of the acceptance that names it",
        );
    }
    refuses(
        reviewed_mutated(true, |l| {
            l.checked_by.get_or_insert_default().states = vec!["the DC state midway".into()];
        }),
        "what checked it isn't its groups' and its state's words",
    );
}

/// A DC state whose name begins with the words of a state (review of C1,
/// finding 2): the report's "the DC state the DC state idle" is named "the
/// DC state idle", which the whole gate holds to the line's words; and a
/// name given as the report's words, which the words don't say, refused.
#[test]
fn a_state_named_as_its_words_begin() {
    let mut report = toy();
    report.typical_state = "the DC state the DC state idle".into();
    report.groups[0].rules = vec![ParasiticRule {
        compared: 1,
        ..rule("wiring_drop_match")
    }];
    let (_, drops) = lines_of(&report, &listed(&[], &[]));
    assert_eq!(
        drops.by,
        "The same drops of `M1+M2` across their wiring, at the DC state the DC state idle"
    );
    assert_eq!(drops.checked_by.states, ["the DC state idle"]);
    assert_eq!(crate::gate::consistent_line(&drops), Vec::<String>::new());
    let mut words = drops.clone();
    words.checked_by.get_or_insert_default().states = vec!["the DC state the DC state idle".into()];
    assert!(
        crate::gate::consistent_line(&words)
            .iter()
            .any(|p| p.contains("what checked it isn't its groups' and its state's words")),
        "{:?}",
        crate::gate::consistent_line(&words)
    );
}

/// Every rule of the items' contract that the Symmetry and the Drops lines
/// meet, on edge inputs (the re-check of C1's fixes): a group named twice,
/// a group whose name begins another's, comparisons of NaN, -0 and infinite
/// values and limits, entries at bounds of NaN, -0, 0 and infinity, listed
/// out of their members' order, of an empty reason. Each composed line
/// passes the whole gate.
#[test]
fn the_contract_on_edge_inputs() {
    let bounded = std::cell::Cell::new(0);
    let mut passing = 0;
    for special in [f64::NAN, -0.0, 0.0, f64::INFINITY] {
        // Each group's two members compared.
        let asked = |name: &str, members: &[String]| {
            let comparison = MemberComparison {
                net: "s".into(),
                member: members[0].clone(),
                other: members[1].clone(),
                value: special,
                other_value: 1.0,
                limit: special,
                unit: "V".into(),
                ..MemberComparison::default()
            };
            ParasiticRule {
                compared: 1,
                worst: MessageField::some(comparison.clone()),
                shortfalls: vec![comparison],
                ..rule(name)
            }
        };
        let mut report = toy();
        let group = |name: &str| {
            let members: Vec<String> = name.split('+').map(String::from).collect();
            GroupParasitics {
                group: name.into(),
                rules: vec![
                    asked("wiring_drop_match", &members),
                    asked("equal_coupling_per_unit", &members),
                ],
                members,
                ..report.groups[0].clone()
            }
        };
        report.groups = vec![group("M1+M2"), group("M1+M2"), group("M1+M22")];
        for bound in ["nan", "-0", "0", "inf", "-inf", "1", ""] {
            let known = [
                format!("symmetry|M2+M1: equal_coupling_per_unit|{bound}|"),
                format!("symmetry|M1+M22: equal_coupling_per_unit|{bound}|why"),
                format!("drops|M2+M1|{bound}|"),
                format!("drops|M1+M22|{bound}|why"),
            ];
            let known: Vec<&str> = known.iter().map(String::as_str).collect();
            let Ok((symmetry, drops)) = symmetry_lines(&report, &listed(&known, &[])) else {
                continue;
            };
            for line in [&symmetry, &drops] {
                passing += usize::from(!line.result.starts_with("Fails: "));
                assert_eq!(
                    crate::gate::consistent_line(line),
                    Vec::<String>::new(),
                    "{special} {bound}: {}",
                    line.result
                );
                bounded.set(bounded.get() + crate::gate::bounds_are_held(line));
            }
        }
    }
    assert!(passing > 0, "no line that doesn't fail");
    assert!(bounded.get() > 0, "no bound held");
}

/// The items' contract on names and reasons that a sentence's words could
/// be read wrongly of (`gate::HOSTILE`, the third re-check of C1): groups
/// of M2 and a member named so, of a name that begins with one, at a DC
/// state named so, each comparing its two members; entries of them of such
/// reasons. Each composed line passes the whole gate.
#[test]
fn the_contract_on_hostile_names() {
    let holds = |line: &Line, what: &str| {
        assert_eq!(
            crate::gate::consistent_line(line),
            Vec::<String>::new(),
            "{what}: {}",
            line.result
        );
    };
    let mut passing = 0;
    for name in crate::gate::HOSTILE {
        for why in crate::gate::HOSTILE {
            let mut report = toy();
            report.typical_state = format!("the DC state {name}");
            // A group of M2 and `member`, which it compares.
            let group = |member: &str| {
                let comparison = MemberComparison {
                    net: name.into(),
                    member: "M2".into(),
                    other: member.into(),
                    value: 2.0,
                    other_value: 1.0,
                    limit: 0.5,
                    unit: "V".into(),
                    ..MemberComparison::default()
                };
                let asked = |rule_name: &str| ParasiticRule {
                    compared: 1,
                    worst: MessageField::some(comparison.clone()),
                    shortfalls: vec![comparison.clone()],
                    ..rule(rule_name)
                };
                GroupParasitics {
                    group: format!("M2+{member}"),
                    members: vec!["M2".into(), member.into()],
                    rules: vec![asked("wiring_drop_match"), asked("equal_coupling_per_unit")],
                    ..report.groups[0].clone()
                }
            };
            report.groups = vec![group(name), group(&format!("{name}1")), group("X11")];
            let known = [
                format!("symmetry|M2+{name}: equal_coupling_per_unit||{why}"),
                format!("symmetry|M2+{name}1: equal_coupling_per_unit||{why}"),
                format!("symmetry|M2+X11: equal_coupling_per_unit||{name}"),
                format!("drops|M2+{name}||{why}"),
                format!("drops|M2+{name}1||{why}"),
                format!("drops|M2+X11||{name}"),
            ];
            let known: Vec<&str> = known.iter().map(String::as_str).collect();
            let Ok((symmetry, drops)) = symmetry_lines(&report, &listed(&known, &[])) else {
                continue;
            };
            for line in [&symmetry, &drops] {
                passing += usize::from(!line.result.starts_with("Fails: "));
                holds(line, &format!("{name:?} {why:?}"));
            }
        }
    }
    assert!(passing > 200, "{passing} lines that don't fail");
}

/// Every double of the symmetry report's comparisons that the gate reads, each set alone to NaN, -0, 0
/// and both infinities (`gate::SPECIAL`): each line that the composer makes
/// passes the whole gate.
#[test]
fn the_lines_of_every_double() {
    use crate::gate::{Double, holds_of_every_double};
    type R = SymmetryReport;
    fn each(r: &mut R, set: impl Fn(&mut MemberComparison)) {
        for g in &mut r.groups {
            for rule in &mut g.rules {
                if rule.worst.is_set() {
                    set(rule.worst.get_or_insert_default());
                }
                for c in &mut rule.shortfalls {
                    set(c);
                }
            }
        }
    }
    let fields: Vec<Double<R>> = vec![
        (
            "a value",
            Box::new(|r: &mut R, v: f64| each(r, |c| c.value = v)),
        ),
        (
            "its other value",
            Box::new(|r: &mut R, v: f64| each(r, |c| c.other_value = v)),
        ),
        (
            "a limit",
            Box::new(|r: &mut R, v: f64| each(r, |c| c.limit = v)),
        ),
    ];
    let comparison = MemberComparison {
        net: "s".into(),
        member: "M1".into(),
        other: "M2".into(),
        value: 2.0,
        other_value: 1.0,
        limit: 0.5,
        unit: "V".into(),
        ..MemberComparison::default()
    };
    let mut base = toy();
    base.groups[0].rules = vec![
        ParasiticRule {
            compared: 1,
            worst: MessageField::some(comparison.clone()),
            shortfalls: vec![comparison.clone()],
            ..rule("wiring_drop_match")
        },
        ParasiticRule {
            compared: 1,
            worst: MessageField::some(comparison.clone()),
            shortfalls: vec![comparison],
            ..rule("equal_coupling_per_unit")
        },
    ];
    for known in [
        vec![],
        vec![
            "symmetry|M1+M2: equal_coupling_per_unit||w",
            "drops|M1+M2||w",
        ],
    ] {
        let composed = holds_of_every_double(&base, &fields, |report| {
            let (symmetry, drops) = symmetry_lines(report, &listed(&known, &[]))?;
            Ok(vec![symmetry, drops])
        });
        assert!(composed.iter().all(|(_, n)| *n > 0), "{composed:?}");
    }
}

#[test]
fn coupling_placement_line_is_unlisted_when_empty_and_note_when_present() {
    use symmetry_report_rust_proto::ledare::CouplingPlacement;

    let empty = toy();
    let unlisted = coupling_placement_line(&empty).expect("unlisted");
    assert_eq!(unlisted.family.as_known(), Some(Family::COUPLING_PLACEMENT));
    assert_eq!(unlisted.key, "coupling_placement");
    assert_eq!(unlisted.rating.as_known(), Some(UNLISTED));

    let mut with = toy();
    with.coupling_placements = vec![
        CouplingPlacement {
            quantity: "coupling placement of tail to clk at M1.s".into(),
            mirror: "coupling placement of tail to clk at M2.s".into(),
            value: 10.0,
            mirror_value: 10.0,
            capacitance: 12.0,
            mirror_capacitance: 12.0,
            unit: "ohm".into(),
            ported: false,
            nets: vec!["tail".into(), "clk".into()],
            devices: vec!["M1".into()],
            mirror_nets: vec!["tail".into(), "clk".into()],
            mirror_devices: vec!["M2".into()],
            ..Default::default()
        },
        CouplingPlacement {
            quantity: "coupling placement of vdd to clk at M3.s".into(),
            mirror: "coupling placement of vdd to clk at M4.s".into(),
            value: 0.0,
            mirror_value: 4.5,
            capacitance: 6.0,
            mirror_capacitance: 6.0,
            unit: "ohm".into(),
            ported: true,
            nets: vec!["vdd".into(), "clk".into()],
            devices: vec!["M3".into()],
            mirror_nets: vec!["vdd".into(), "clk".into()],
            mirror_devices: vec!["M4".into()],
            ..Default::default()
        },
    ];
    let note_line = coupling_placement_line(&with).expect("note line");
    assert_eq!(
        note_line.family.as_known(),
        Some(Family::COUPLING_PLACEMENT)
    );
    assert_eq!(note_line.rating.as_known(), Some(Rating::NOTE));
    assert_eq!(note_line.items.len(), 2);
    // Worst difference first (port 4.5 ohm), followed by worst internal (0 ohm).
    assert_eq!(note_line.items[0].value, 4.5);
    assert!(note_line.items[0].detail.contains("port"));
    assert_eq!(note_line.items[1].value, 0.0);
    assert!(note_line.items[1].detail.contains("internal"));
    assert!(note_line.items.iter().all(|i| !i.held && !i.over));
    assert_eq!(problems_of_line(&note_line), Vec::<String>::new());
    assert_eq!(crate::gate::contract_of(&note_line), Vec::<String>::new());
}
