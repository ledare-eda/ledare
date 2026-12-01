// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Evaluates each of the host's fixtures (fixtures/*.schi.star) with
//! procedural_test.proto's parameters, fixtures/parameters.txtpb or the
//! fixture's own beside it, and the children `left` and `right` of
//! fixtures/children/, and compares what comes of it with
//! fixtures_golden.commented.txt: the declarations as `describe` writes them, or each
//! error rendered at its place.
//!
//! `bazel run //ledare/schematic/procedural:fixtures_test -- --update` writes
//! the golden file into the source tree.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use buffa::Message;
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::DynamicMessage;
use circuit_rust_proto::ledare::Package;
use procedural_schematic::{Inputs, declare, describe};

const PARAMETERS: &str = "ledare.procedural_test.ProceduralTestParameters";

/// The file that an rlocation path names in the runfiles.
fn runfile(runfiles: &runfiles::Runfiles, path: &str) -> PathBuf {
    runfiles
        .rlocation(path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"))
}

/// What evaluating `text`, the fixture `name`, gives, as the golden file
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
        Ok(declarations) => describe(&declarations),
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
                "usage: fixtures_test --descriptors=PATH --parameters=PATH --left=PATH \
                 --right=PATH --golden=PATH [--update] FIXTURE[:PARAMETERS]..."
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
    let children: BTreeMap<String, Package> = ["left", "right"]
        .iter()
        .map(|field| {
            let package = Package::decode_from_slice(&read(&flag(&format!("--{field}"))))
                .expect("a child's package");
            (field.to_string(), package)
        })
        .collect();
    fixtures.sort();
    let mut actual = String::from(concat!(
        include_str!(env!("SPDX_HEADER")),
        "# What each fixture of fixtures/ declares, or its errors, as fixtures_test writes it.\n"
    ));
    for fixture in &fixtures {
        let (script, parameters) = match fixture.split_once(':') {
            Some((script, parameters)) => (script, parameters.to_string()),
            None => (fixture.as_str(), flag("--parameters")),
        };
        let name = Path::new(script)
            .file_name()
            .and_then(|name| name.to_str())
            .expect("a fixture's name");
        let text = String::from_utf8(read(script)).expect("a fixture in UTF-8");
        let _ = write!(
            actual,
            "\n== {name}\n{}",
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
         bazel run //ledare/schematic/procedural:fixtures_test -- --update"
    );
    ExitCode::FAILURE
}
