// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Reads each of the front end's fixtures (fixtures/*.schi) against
//! format_test.proto's parameters, and compares what comes of it with
//! fixtures_golden.commented.txt: a fixture that reads prints back to itself, or the
//! golden file holds the text that it prints, which the formatter prints
//! too and which reads; one that doesn't read has each diagnostic at its
//! place.
//!
//! `bazel run //ledare/schematic/format:fixtures_test -- --update` writes the
//! golden file into the source tree.

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use schematic_format::{DescriptorPool, Schema, format, print, read};

const PARAMETERS: &str = "ledare.schematic_format_test.FormatTestParameters";

/// The file that an rlocation path names in the runfiles.
fn runfile(runfiles: &runfiles::Runfiles, path: &str) -> PathBuf {
    runfiles
        .rlocation(path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"))
}

/// What reading `text` gives, as the golden file holds it.
fn outcome(name: &str, text: &str, schema: &Schema) -> String {
    let mut out = String::new();
    match read(text, schema) {
        Ok(document) => {
            let printed = print(&document);
            if printed == text {
                out.push_str("reads, and prints back to itself\n");
            } else {
                out.push_str("reads, and prints:\n");
                out.push_str(&printed);
            }
            // The formatter, which reads with no schema, prints the same.
            match format(text) {
                Ok(formatted) if formatted == printed => {}
                Ok(_) => out.push_str("but the formatter prints otherwise\n"),
                Err(_) => out.push_str("but the formatter refuses it\n"),
            }
            match read(&printed, schema) {
                Ok(again) if print(&again) == printed => {}
                Ok(_) => out.push_str("but what it prints prints otherwise\n"),
                Err(diagnostics) => {
                    let _ = writeln!(out, "but what it prints doesn't read: {diagnostics:?}");
                }
            }
        }
        Err(diagnostics) => {
            for diagnostic in diagnostics {
                out.push_str(&diagnostic.render(name, text));
            }
        }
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
        } else {
            fixtures.push(arg);
        }
    }
    let (Some(descriptors), Some(golden)) = (descriptors, golden) else {
        eprintln!("usage: fixtures_test --descriptors=PATH --golden=PATH [--update] FIXTURE...");
        return ExitCode::from(2);
    };
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let bytes = std::fs::read(runfile(&runfiles, &descriptors)).expect("the descriptor set");
    let pool = Arc::new(DescriptorPool::decode(&bytes).expect("a descriptor set"));
    let schema = Schema::new(pool, PARAMETERS).expect("the fixtures' schema");
    fixtures.sort();
    let mut actual = String::from(concat!(
        include_str!(env!("SPDX_HEADER")),
        "# What each fixture of fixtures/ reads to, as fixtures_test writes it.\n"
    ));
    for fixture in &fixtures {
        let name = Path::new(fixture)
            .file_name()
            .and_then(|name| name.to_str())
            .expect("a fixture's name");
        let text = std::fs::read_to_string(runfile(&runfiles, fixture)).expect("the fixture");
        let _ = write!(actual, "\n== {name}\n{}", outcome(name, &text, &schema));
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
    println!("\nWhat the fixtures read to now:\n{actual}");
    println!(
        "If the change is intended, update the golden file with\n  \
         bazel run //ledare/schematic/format:fixtures_test -- --update"
    );
    ExitCode::FAILURE
}
