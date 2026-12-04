// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The consistency test's guard against a table that holds nothing to
//! judge (`populated`).

use signoff_table_rust_proto::ledare::signoff::table::{Line, Part, ProcessTable};

use super::*;

fn line(key: &str) -> Line {
    Line {
        key: key.to_string(),
        ..Default::default()
    }
}

fn process(parts: Vec<Part>) -> ProcessTable {
    ProcessTable {
        pdk: "sky130A".to_string(),
        parts,
        ..Default::default()
    }
}

fn part(basis: Basis, keys: &[&str]) -> Part {
    Part {
        basis: basis.into(),
        lines: keys.iter().map(|key| line(key)).collect(),
        ..Default::default()
    }
}

fn table(processes: Vec<ProcessTable>) -> SignoffTable {
    SignoffTable {
        processes,
        ..Default::default()
    }
}

/// A process of a block with a layout and one without: each holds what
/// `slots` always lists.
#[test]
fn a_populated_table_passes() {
    let laid = process(vec![
        part(Basis::RULE, &["drc", "lvs", "spec"]),
        part(Basis::GUIDELINE, &["contact_coverage"]),
    ]);
    let unlaid = process(vec![part(Basis::RULE, &["layout", "spec"])]);
    assert_eq!(populated(&table(vec![laid, unlaid])), Vec::<String>::new());
}

/// A table of no process, as of a file of arguments with `--block` alone;
/// a process of no part, of an empty Rules part, of Guidelines first, or
/// without its Spec line or its LVS or Layout line: each refused.
#[test]
fn an_empty_table_is_refused() {
    assert_eq!(populated(&table(vec![])), ["the table has no process"]);
    for (parts, problem) in [
        (vec![], "sky130A: no Rules part first"),
        (
            vec![
                part(Basis::GUIDELINE, &["spec"]),
                part(Basis::RULE, &["lvs", "spec"]),
            ],
            "sky130A: no Rules part first",
        ),
        (vec![part(Basis::RULE, &["lvs"])], "sky130A: no Spec line"),
        (
            vec![part(Basis::RULE, &["drc", "spec"])],
            "sky130A: neither an LVS line nor a Layout line",
        ),
    ] {
        assert_eq!(populated(&table(vec![process(parts)])), [problem]);
    }
    assert_eq!(
        populated(&table(vec![process(vec![part(Basis::RULE, &[])])])),
        [
            "sky130A: no Spec line",
            "sky130A: neither an LVS line nor a Layout line"
        ]
    );
}

/// `unimplemented_match` holds `ProcessTable.unimplemented` to the applicable
/// unimplemented entries of each process's `PdkList` (in order, respecting
/// `reads_layout`), catching dropped, extra, reordered, or altered entries.
#[test]
fn unimplemented_match_checks_against_pdk_list() {
    use list_rust_proto::ledare::{
        CheckEntry, PdkList, UnimplementedCheck, check_entry::Kind as CheckKind,
    };
    use signoff_table_rust_proto::ledare::signoff::table::UnimplementedEntry;

    let pdk_list = PdkList {
        checks: vec![
            CheckEntry {
                key: "drc".into(),
                title: "DRC".into(),
                reads_layout: true,
                kind: Some(CheckKind::Tool(Box::default())),
                ..Default::default()
            },
            CheckEntry {
                key: "aging".into(),
                title: "Aging".into(),
                reads_layout: true,
                kind: Some(CheckKind::Unimplemented(Box::new(UnimplementedCheck {
                    reason: "No aging model".into(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            CheckEntry {
                key: "esd_clamps".into(),
                title: "ESD clamps".into(),
                reads_layout: false,
                kind: Some(CheckKind::Unimplemented(Box::new(UnimplementedCheck {
                    reason: "Checked at chip pad ring".into(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let aging = UnimplementedEntry {
        key: "aging".into(),
        check: "Aging".into(),
        reason: "No aging model".into(),
        ..Default::default()
    };
    let esd = UnimplementedEntry {
        key: "esd_clamps".into(),
        check: "ESD clamps".into(),
        reason: "Checked at chip pad ring".into(),
        ..Default::default()
    };

    let table_with = |unimplemented: Vec<UnimplementedEntry>| {
        let mut proc = process(vec![part(Basis::RULE, &["lvs", "spec"])]);
        proc.unimplemented = unimplemented;
        table(vec![proc])
    };

    // Exact match passes for both layout and no-layout blocks.
    assert_eq!(
        unimplemented_match(
            &table_with(vec![aging.clone(), esd.clone()]),
            &[("sky130A", &pdk_list)],
            true,
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        unimplemented_match(
            &table_with(vec![esd.clone()]),
            &[("sky130A", &pdk_list)],
            false,
        ),
        Vec::<String>::new()
    );

    // Missing entry on a layout block is caught.
    assert_eq!(
        unimplemented_match(
            &table_with(vec![esd.clone()]),
            &[("sky130A", &pdk_list)],
            true,
        ),
        ["sky130A: missing unimplemented entry \"aging\""]
    );

    // Extra `reads_layout: true` entry on a no-layout block is caught.
    assert_eq!(
        unimplemented_match(
            &table_with(vec![aging.clone(), esd.clone()]),
            &[("sky130A", &pdk_list)],
            false,
        ),
        ["sky130A: unexpected unimplemented entry \"aging\""]
    );

    // Reordered entries are caught.
    assert_eq!(
        unimplemented_match(
            &table_with(vec![esd.clone(), aging.clone()]),
            &[("sky130A", &pdk_list)],
            true,
        ),
        ["sky130A: unimplemented entries out of PDK list order"]
    );

    // Altered title or reason is caught.
    let mut wrong_reason = aging.clone();
    wrong_reason.reason = "Different reason".into();
    assert!(
        unimplemented_match(
            &table_with(vec![wrong_reason, esd.clone()]),
            &[("sky130A", &pdk_list)],
            true,
        )
        .iter()
        .any(|p| p.contains("unimplemented reason"))
    );
    let mut wrong_title = aging.clone();
    wrong_title.check = "Other".into();
    assert!(
        unimplemented_match(
            &table_with(vec![wrong_title, esd.clone()]),
            &[("sky130A", &pdk_list)],
            true,
        )
        .iter()
        .any(|p| p.contains("unimplemented title"))
    );

    // A process that composition dropped, taking its entries with it, is
    // caught from its PDK list.
    assert_eq!(
        unimplemented_match(
            &table_with(vec![aging, esd]),
            &[("sky130A", &pdk_list), ("gf180mcuD", &pdk_list)],
            true,
        ),
        ["gf180mcuD: no process in the table for its PDK list"]
    );
}
