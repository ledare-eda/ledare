// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes a spec view whose labels hold each of the selectors' delimiters,
//! and what the command line's selectors name in it, for
//! `select_parity_test.mjs`, which resolves the same selectors on the page:
//! - `--output`: the view's fragment (`html::render`);
//! - `--selectors`: a line of each selector, a tab, and the key that
//!   `select::resolve` gives it, else nothing.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use bench_view::{html, proto, select};
use buffa::MessageField;

/// The labels of the test `offsets`: each holds a delimiter of the
/// selectors, or their escape, or text that reads as one escaped.
const LABELS: [&str; 8] = [
    "systematic_offset",
    "systematic_offset@hot",
    "systematic_offset@1",
    "a/b",
    "x:y",
    "p%q",
    "p%25q",
    "δ/2",
];

/// The test whose name holds a delimiter, and its one label.
const ODD: (&str, &str) = ("odd:name", "gain");

fn condition(corner: &str, index: u32) -> proto::Condition {
    proto::Condition {
        corner: corner.into(),
        temperature_c: 27.0,
        supply_scale: 1.0,
        vdd: 1.8,
        indices: vec![index],
        ..Default::default()
    }
}

fn cell(condition: u32, value: f64) -> proto::Cell {
    let margin = 1.0 - value;
    proto::Cell {
        condition,
        measured: true,
        value,
        text: format!("{value} V"),
        limit: "≤ 1 V".into(),
        margin,
        relative_margin: margin,
        margin_text: format!("{:+.1}%", margin * 100.0),
        passed: true,
        tightness: margin,
        ranked: true,
        high: Some(1.0),
        unit_margin: margin,
        ..Default::default()
    }
}

fn test(name: &str, labels: &[&str]) -> proto::Test {
    proto::Test {
        name: name.into(),
        conditions: MessageField::some(proto::Conditions {
            written: "corners(\"tt\", \"ss\")".into(),
            summary: "2 conditions: tt, ss".into(),
            conditions: vec![condition("tt", 0), condition("ss", 1)],
            ..Default::default()
        }),
        expectations: labels
            .iter()
            .map(|label| proto::Expectation {
                label: (*label).into(),
                kind: "at_most".into(),
                value: "offset".into(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn line(test: &str, label: &str, worst: i32) -> proto::Line {
    proto::Line {
        test: test.into(),
        label: label.into(),
        limit: "≤ 1 V".into(),
        passed: true,
        evaluations: 2,
        worst,
        unit: "V".into(),
        difference_unit: "V".into(),
        checked: true,
        expectation: label.into(),
        cells: vec![cell(0, 0.25), cell(1, 0.5)],
        ..Default::default()
    }
}

fn build_view() -> proto::BenchView {
    let mut lines: Vec<proto::Line> = LABELS
        .iter()
        .enumerate()
        .map(|(i, label)| line("offsets", label, i32::from(i % 2 == 0)))
        .collect();
    lines.push(line(ODD.0, ODD.1, 1));
    proto::BenchView {
        block: "amp".into(),
        tests: vec![test("offsets", &LABELS), test(ODD.0, &[ODD.1])],
        schematic: MessageField::some(proto::Results {
            netlist: "schematic".into(),
            module: "amp_0".into(),
            lines,
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The selectors to resolve: each label's line in every form, by its
/// escaped name, in small letters, and as written; and the forms that
/// name a test, or nothing.
fn selectors() -> Vec<String> {
    let mut found = Vec::new();
    for label in LABELS {
        let name = select::escape(label);
        for written in [name.clone(), name.to_lowercase(), label.to_string()] {
            for form in [
                format!("offsets/{written}"),
                format!("result:offsets/{written}"),
                format!("expect:offsets/{written}"),
                format!("how:offsets/{written}"),
                format!("#result:offsets/{written}"),
                format!("offsets/{written}@1"),
                format!("result:offsets/{written}@ss"),
                format!("offsets/{written}@worst"),
                format!("offsets/{written}@hot"),
            ] {
                found.push(form);
            }
        }
    }
    found.extend(
        [
            "results",
            "#results",
            "rest",
            "offsets",
            "test:offsets",
            "test:odd%3Aname",
            "test:odd:name",
            "odd%3Aname",
            "odd%3aname",
            "odd%3Aname/gain",
            "odd%3Aname/gain@0",
            "odd:name/gain",
            "result:odd%3Aname/gain@worst",
            "how:odd%3Aname/gain",
            "result%3Aoffsets%2Fa%2Fb",
            "offsets/%CE%B4%2F2",
            "offsets/%CE%B4/2@0",
            "offsets/%E0%A4%A",
            "offsets/a%2",
            "offsets/p%",
            "offsets/",
            "/a",
            "@0",
            "offsets@0",
            "test:nothing",
            "nothing",
        ]
        .map(String::from),
    );
    found
}

fn main() -> ExitCode {
    let mut output: Option<PathBuf> = None;
    let mut listed: Option<PathBuf> = None;
    for arg in std::env::args().skip(1) {
        if let Some(p) = arg.strip_prefix("--output=") {
            output = Some(PathBuf::from(p));
        } else if let Some(p) = arg.strip_prefix("--selectors=") {
            listed = Some(PathBuf::from(p));
        }
    }
    let (Some(output), Some(listed)) = (output, listed) else {
        eprintln!("select_fixture: --output and --selectors are required");
        return ExitCode::FAILURE;
    };
    let view = build_view();
    let rendered = html::render(
        &view,
        &html::Options {
            id: Some("sf".into()),
            ..Default::default()
        },
        true,
        "",
    );
    let mut table = String::new();
    for selector in selectors() {
        let key = select::resolve(&view, &selector).unwrap_or_default();
        let _ = writeln!(table, "{selector}\t{key}");
    }
    for (path, text) in [(&output, rendered), (&listed, table)] {
        if let Err(error) = std::fs::write(path, text) {
            eprintln!("select_fixture: {}: {error}", path.display());
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
