// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Declares each of the front end's declare fixtures
//! (declare_fixtures/*.schi) in its variant, format_test.proto's parameters
//! of declare_fixtures/parameters.txtpb or the fixture's own beside it, and
//! in each further variant beside it, `<fixture>.<variant>.txtpb`, with the
//! child `leg` of declare_fixtures/children/, and compares what comes of it
//! with declare_fixtures_golden.commented.txt: the declarations as the scripts'
//! host's `describe` writes them, so that a script's and a drawn
//! schematic's read alike, or each error rendered at its place.
//!
//! `bazel run //ledare/schematic/format:declare_fixtures_test -- --update`
//! writes the golden file into the source tree.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use buffa::Message;
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::DynamicMessage;
use circuit_rust_proto::ledare::Package;
use procedural_schematic::describe;
use schematic_format::{Inputs, declare, declare_with_scene};

const PARAMETERS: &str = "ledare.schematic_format_test.FormatTestParameters";

/// The file that an rlocation path names in the runfiles.
fn runfile(runfiles: &runfiles::Runfiles, path: &str) -> PathBuf {
    runfiles
        .rlocation(path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"))
}

/// What declaring `text`, the fixture `name`, gives, as the golden file
/// holds it.
fn outcome(
    name: &str,
    text: &str,
    parameters: DynamicMessage,
    children: &BTreeMap<String, Package>,
) -> String {
    let inputs = Inputs::new(name, text.to_string(), parameters, children)
        .unwrap_or_else(|error| panic!("{name}'s inputs: {error}"));
    match declare(&inputs) {
        Ok(declarations) => {
            if let Err(diagnostics) = declare_with_scene(&inputs) {
                let rendered: String = diagnostics
                    .iter()
                    .map(|diagnostic| diagnostic.render(name, text))
                    .collect();
                panic!("{name} passed declare() but failed declare_with_scene():\n{rendered}");
            }
            describe(&declarations)
        }
        Err(diagnostics) => diagnostics
            .iter()
            .map(|diagnostic| diagnostic.render(name, text))
            .collect(),
    }
}

fn main() -> ExitCode {
    let mut flags: BTreeMap<String, String> = BTreeMap::new();
    let mut update = false;
    let mut fixtures = Vec::new();
    for arg in std::env::args().skip(1) {
        if arg == "--update" {
            update = true;
        } else if let Some((flag, value)) = arg.split_once('=')
            && flag.starts_with("--")
        {
            flags.insert(flag.to_string(), value.to_string());
        } else {
            fixtures.push(arg);
        }
    }
    let flag = |name: &str| {
        flags.get(name).cloned().unwrap_or_else(|| {
            eprintln!(
                "usage: declare_fixtures_test --descriptors=PATH --parameters=PATH --leg=PATH \
                 --golden=PATH [--update] FIXTURE[:PARAMETERS]..."
            );
            std::process::exit(2)
        })
    };
    let (descriptors, golden) = (flag("--descriptors"), flag("--golden"));
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let read = |path: &str| std::fs::read(runfile(&runfiles, path)).expect("a fixture's file");
    let pool = Arc::new(DescriptorPool::decode(&read(&descriptors)).expect("a descriptor set"));
    let parameters_of = |path: &str| {
        let mut message =
            DynamicMessage::new_by_name(pool.clone(), PARAMETERS).expect("the fixtures' message");
        message
            .merge(&read(path))
            .expect("the fixture's parameters");
        message
    };
    let leg = Package::decode_from_slice(&read(&flag("--leg"))).expect("a child's package");
    let children = BTreeMap::from([("leg".to_string(), leg)]);
    fixtures.sort();
    let mut actual = String::from(concat!(
        include_str!(env!("SPDX_HEADER")),
        "# What each fixture of declare_fixtures/ declares, or its errors, as \
         declare_fixtures_test writes it.\n"
    ));
    for fixture in &fixtures {
        let (file, parameters) = match fixture.split_once(':') {
            Some((file, parameters)) => (file, parameters.to_string()),
            None => (fixture.as_str(), flag("--parameters")),
        };
        let name = Path::new(file)
            .file_name()
            .and_then(|name| name.to_str())
            .expect("a fixture's name");
        // A further variant's parameters, `<fixture>.<variant>.binpb`, are
        // named beside the fixture's.
        let stem = name.trim_end_matches(".schi");
        let variant = Path::new(&parameters)
            .file_name()
            .and_then(|given| given.to_str())
            .and_then(|given| given.strip_prefix(&format!("{stem}.")))
            .and_then(|rest| rest.strip_suffix(".binpb"));
        let header = match variant {
            Some(variant) => format!("{name} with {stem}.{variant}.txtpb"),
            None => name.to_string(),
        };
        let text = String::from_utf8(read(file)).expect("a fixture in UTF-8");
        let _ = write!(
            actual,
            "\n== {header}\n{}",
            outcome(name, &text, parameters_of(&parameters), &children)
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
    println!("\nWhat the fixtures declare now:\n{actual}");
    println!(
        "If the change is intended, update the golden file with\n  \
         bazel run //ledare/schematic/format:declare_fixtures_test -- --update"
    );
    ExitCode::FAILURE
}
