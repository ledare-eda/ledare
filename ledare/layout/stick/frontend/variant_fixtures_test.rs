// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Evaluates each of Ledare's variant fixtures (variant_fixtures/*.stk) in
//! its variant on gf180mcuD and on sky130A, and compares what comes of it
//! with variant_fixtures_golden.commented.txt. A fixture's variant is its parameters,
//! `<name>.txtpb` beside it, a `StickTestParameters` that the build encodes
//! in binary. Where a variant evaluates, the golden file holds each named
//! formula's value and each position's, with their sources; where it
//! doesn't, each formula that fails, at its place, with the variants that it
//! fails in.
//!
//! `bazel run //ledare/layout/stick/frontend:variant_fixtures_test -- --update`
//! writes the golden file into the source tree.

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use stick_frontend::{
    DescriptorPool, Diagnostic, DynamicMessage, Evaluated, Pdk, Schema, Source, Span, evaluate,
    read, switches,
};

const PARAMETERS: &str = "ledare.stick_test.StickTestParameters";
const PDKS: &[&str] = &["gf180mcuD", "sky130A"];

/// The file that an rlocation path names in the runfiles.
fn runfile(runfiles: &runfiles::Runfiles, path: &str) -> PathBuf {
    runfiles
        .rlocation(path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"))
}

/// `line:column`, from 1, of `range`'s start, and its text on one line.
fn place(text: &str, range: Span) -> String {
    let start = range.start as usize;
    let line = text[..start].matches('\n').count() + 1;
    let line_start = text[..start].rfind('\n').map_or(0, |i| i + 1);
    let column = text[line_start..start].chars().count() + 1;
    let written = text[start..range.end as usize]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    format!("{line}:{column} {written}")
}

fn value(evaluated: &Evaluated) -> String {
    let source = match &evaluated.source {
        Source::Literal => "a literal".to_string(),
        Source::Parameter(path) => format!("p().{}", path.join(".")),
        Source::Pdk => "pdk()".to_string(),
        Source::Computation => "computed".to_string(),
    };
    format!("{}, {source}", evaluated.value)
}

/// What evaluating `text` in `parameters` on each PDK gives, as the golden
/// file holds it.
fn outcome(name: &str, text: &str, schema: &Schema, parameters: &DynamicMessage) -> String {
    let document = match read(text, schema) {
        Ok(document) => document,
        Err(diagnostics) => {
            return diagnostics
                .iter()
                .map(|diagnostic| format!("doesn't read: {}", diagnostic.render(name, text)))
                .collect();
        }
    };
    let mut out = String::new();
    let mut failures = Vec::new();
    for pdk in PDKS {
        let switches = switches(&document, parameters, Pdk::new(*pdk));
        match evaluate(&document, parameters, Pdk::new(*pdk)) {
            Ok(values) => {
                let _ = writeln!(out, "evaluates on {pdk}:");
                for binding in &document.formulas {
                    let name = &binding.name.value;
                    if let Some(evaluated) = values.formula(name) {
                        let _ = writeln!(out, "  {name} = {}", value(evaluated));
                    }
                }
                for (range, evaluated) in values.positions() {
                    let _ = writeln!(out, "  {} = {}", place(text, range), value(evaluated));
                }
            }
            Err(diagnostics) => {
                failures.extend(diagnostics.into_iter().map(|d| d.in_variant(pdk)));
                // Each switch's value, as `switches` gives it: unknown where
                // it fails.
                let _ = write!(out, "fails on {pdk}");
                let shown: Vec<String> = switches
                    .iter()
                    .map(|(name, value)| match value {
                        Some(true) => format!("{name} True"),
                        Some(false) => format!("{name} False"),
                        None => format!("{name} unknown"),
                    })
                    .collect();
                if !shown.is_empty() {
                    let _ = write!(out, ", where its switches are {}", shown.join(", "));
                }
                out.push('\n');
            }
        }
    }
    for diagnostic in Diagnostic::merge(failures) {
        out.push_str(&diagnostic.render(name, text));
    }
    out
}

fn main() -> ExitCode {
    let mut descriptors = None;
    let mut golden = None;
    let mut update = false;
    let mut fixtures = Vec::new();
    for arg in std::env::args().skip(1) {
        if let Some(path) = arg.strip_prefix("--descriptors=") {
            descriptors = Some(path.to_string());
        } else if let Some(path) = arg.strip_prefix("--golden=") {
            golden = Some(path.to_string());
        } else if arg == "--update" {
            update = true;
        } else if let Some((diagram, parameters)) = arg.split_once(':') {
            fixtures.push((diagram.to_string(), parameters.to_string()));
        }
    }
    let (Some(descriptors), Some(golden)) = (descriptors, golden) else {
        eprintln!(
            "usage: variant_fixtures_test --descriptors=PATH --golden=PATH [--update] \
             DIAGRAM:PARAMETERS..."
        );
        return ExitCode::from(2);
    };
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let bytes = std::fs::read(runfile(&runfiles, &descriptors)).expect("the descriptor set");
    let pool = Arc::new(DescriptorPool::decode(&bytes).expect("a descriptor set"));
    let pdks: Vec<Pdk> = PDKS.iter().map(|pdk| Pdk::new(*pdk)).collect();
    let schema = Schema::new(&pool, PARAMETERS, &pdks).expect("the fixtures' schema");
    fixtures.sort();
    let mut actual = String::from(concat!(
        include_str!(env!("SPDX_HEADER")),
        "# What each fixture of variant_fixtures/ evaluates to, as variant_fixtures_test \
         writes it.\n"
    ));
    for (fixture, parameters) in &fixtures {
        let name = Path::new(fixture)
            .file_name()
            .and_then(|name| name.to_str())
            .expect("a fixture's name");
        let text = std::fs::read_to_string(runfile(&runfiles, fixture)).expect("the fixture");
        let bytes = std::fs::read(runfile(&runfiles, parameters)).expect("the parameters");
        let mut parameters =
            DynamicMessage::new_by_name(pool.clone(), PARAMETERS).expect("the parameters message");
        parameters.merge(&bytes).expect("the fixture's parameters");
        let _ = write!(
            actual,
            "\n== {name}\n{}",
            outcome(name, &text, &schema, &parameters)
        );
    }
    if update {
        let Ok(workspace) = std::env::var("BUILD_WORKSPACE_DIRECTORY") else {
            eprintln!("--update writes into the source tree: run it with bazel run");
            return ExitCode::from(2);
        };
        // The golden file's rlocation path is its repository's, then its
        // path in the source tree.
        let relative = golden
            .split_once('/')
            .map_or(golden.as_str(), |(_, path)| path);
        std::fs::write(Path::new(&workspace).join(relative), &actual).expect("the golden file");
        println!("wrote {relative}");
        return ExitCode::SUCCESS;
    }
    let expected = std::fs::read_to_string(runfile(&runfiles, &golden)).unwrap_or_default();
    if expected == actual {
        return ExitCode::SUCCESS;
    }
    for (index, (want, got)) in expected.lines().zip(actual.lines()).enumerate() {
        if want != got {
            println!("the golden file differs first at its line {}:", index + 1);
            println!("  golden: {want}");
            println!("  now:    {got}");
            break;
        }
    }
    println!("\nWhat the fixtures evaluate to now:\n{actual}");
    println!(
        "If the change is intended, update the golden file with\n  \
         bazel run //ledare/layout/stick/frontend:variant_fixtures_test -- --update"
    );
    ExitCode::FAILURE
}
