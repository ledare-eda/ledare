// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes a spec view whose rows' names hold each character that a
//! selector reads otherwise, as a key that only the run knows may put in a
//! label's `{}`, and what the command line's selectors name in it, for
//! `select_parity_test.mjs`, which resolves the same selectors on the page:
//! - `--output`: the view's fragment (`html::render`);
//! - `--selectors`: a line of each selector, a tab, and the key that
//!   `select::resolve` gives it, else nothing.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use bench_view::{html, proto, select};
use buffa::MessageField;

/// The keys that the run found of the test `offsets`'s `offset_{}`: each
/// holds a delimiter of the selectors, their escape, text that reads as
/// one escaped, or whitespace, which a selector's ends are trimmed of; the
/// empty key's row is `offset_`, which the others begin with.
const KEYS: [&str; 13] = [
    "",
    "@hot",
    "@1",
    "a/b",
    "x:y",
    "p%q",
    "p%25q",
    "δ/2",
    " held ",
    "tab\there",
    "nbsp\u{a0}",
    "bom\u{feff}",
    "#1.x",
];

/// The test's conditions: tt at 27 °C, ss at 125 °C, each at a supply's
/// scale and a value of the block's axis `iin` of its own.
fn condition(index: u32) -> proto::Condition {
    let (corner, temperature, scale, iin) = match index {
        0 => ("tt", 27.0, 1.0, "5 uA"),
        _ => ("ss", 125.0, 1.1, "20 uA"),
    };
    proto::Condition {
        corner: corner.into(),
        temperature_c: temperature,
        supply_scale: scale,
        vdd: 1.8 * scale,
        swept: vec![proto::Swept {
            name: "iin".into(),
            value: MessageField::some(proto::Figure {
                text: iin.into(),
                ..Default::default()
            }),
            ..Default::default()
        }],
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

fn line(label: &str, key: &str, worst: i32) -> proto::Line {
    proto::Line {
        test: "offsets".into(),
        label: label.into(),
        limit: "≤ 1 V".into(),
        passed: true,
        evaluations: 2,
        worst,
        unit: "V".into(),
        difference_unit: "V".into(),
        checked: true,
        expectation: "offset_{}".into(),
        key: Some(key.into()),
        cells: vec![cell(0, 0.25), cell(1, 0.5)],
        ..Default::default()
    }
}

fn build_view() -> proto::BenchView {
    let lines: Vec<proto::Line> = KEYS
        .iter()
        .enumerate()
        .map(|(i, key)| line(&format!("offset_{key}"), key, i32::from(i % 2 == 0)))
        .collect();
    proto::BenchView {
        block: "amp".into(),
        tests: vec![proto::Test {
            name: "offsets".into(),
            conditions: MessageField::some(proto::Conditions {
                written: "corners(\"tt\", \"ss\")".into(),
                summary: "2 conditions: tt, ss".into(),
                conditions: vec![condition(0), condition(1)],
                ..Default::default()
            }),
            expectations: vec![proto::Expectation {
                label: "offset_{}".into(),
                kind: "at_most".into(),
                value: "each(offset.offsets)".into(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        schematic: MessageField::some(proto::Results {
            netlist: "schematic".into(),
            module: "amp_0".into(),
            lines,
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The selectors to resolve: each row in every form, by its escaped name,
/// in small letters, and as written; each of the conditions' words, as
/// written and as a URL's hash encodes them; and the forms that name a
/// test, or nothing.
fn selectors() -> Vec<String> {
    let mut found = Vec::new();
    for key in KEYS {
        let label = format!("offset_{key}");
        let name = select::escape(&label);
        for written in [name.clone(), name.to_lowercase(), label.clone()] {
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
    for condition in [
        "0",
        "1",
        "2",
        "01",
        "+1",
        " 1",
        "tt",
        "SS",
        "125",
        "125c",
        "125C",
        "125 °C",
        "125%20%C2%B0C",
        "125°",
        "125°c",
        "125 c",
        "125cc",
        "1.25e2",
        "+125.",
        "0x7d",
        "Infinity",
        "inf",
        "",
        "c",
        "1.1x",
        "1.1 x",
        "1.10X",
        "x",
        ".5x",
        "tt,27",
        "tt, 125",
        "ss,,1.1x",
        "iin=5 uA",
        "iin=5uA",
        "iin=5%20uA",
        "IIN=20 UA",
        "iin=5",
    ] {
        found.push(format!("offsets/offset_@{condition}"));
    }
    found.extend(
        [
            "results",
            "#results",
            "##results",
            " results ",
            "\u{feff}results\u{2028}",
            "\u{85}results",
            "\u{a0}offsets",
            "rest",
            "offsets",
            "test:offsets",
            "test:nothing",
            "test:toString",
            "toString",
            "constructor",
            "result%3Aoffsets%2Foffset_a%2Fb",
            "offsets/offset_%CE%B4%2F2",
            "offsets/offset_%CE%B4/2@0",
            "offsets/offset_%E0%A4%A",
            "offsets/offset_a%2",
            "offsets/offset_p%",
            "offsets/",
            "/a",
            "@0",
            "offsets@0",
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
    // Each selector and its key, a line each: a selector of a tab or a
    // newline, which no line holds, written escaped as a URL writes it.
    let mut table = String::new();
    for selector in selectors() {
        let key = select::resolve(&view, &selector).unwrap_or_default();
        let _ = writeln!(table, "{}\t{}", line_safe(&selector), line_safe(&key));
    }
    for (path, text) in [(&output, rendered), (&listed, table)] {
        if let Err(error) = std::fs::write(path, text) {
            eprintln!("select_fixture: {}: {error}", path.display());
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

/// `text` with its tabs and newlines as JSON writes them, `\t` and `\n`,
/// and its backslashes doubled, so that the table holds it on one line.
fn line_safe(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
}
