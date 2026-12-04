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
