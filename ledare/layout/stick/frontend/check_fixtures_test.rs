// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Checks each of Ledare's check fixtures (check_fixtures/*.stk) in its
//! variant on gf180mcuD and on sky130A, and compares what comes of it with
//! check_fixtures_golden.commented.txt. A fixture's variant is its parameters,
//! `<name>.txtpb` beside it, a `StickTestParameters`, and the block that its
//! diagram is of: check_fixtures/circuit.txtpb, a `ledare.Package`, and the
//! images of its nets under its pairs, check_fixtures/net_images.txtpb, or,
//! for a fixture that names them after its parameters
//! (`DIAGRAM:PARAMETERS:CIRCUIT:IMAGES`), another block's, as the rows of
//! cells' fixtures name cells_circuit.txtpb's; and the PDK's layers,
//! check_fixtures/pdk.txtpb, a `ledare.Pdk`, all of which the build encodes
//! in binary. Where every variant passes, the golden file holds what the
//! symmetry statements list: the points that none gives an image and the
//! free ends that none places; else each
//! diagnostic at its place, with the variants that it holds in.
//!
//! `bazel run //ledare/layout/stick/frontend:check_fixtures_test -- --update`
//! writes the golden file into the source tree.

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use stick_frontend::{
    DescriptorPool, DynamicMessage, Facts, Pdk, PdkLayers, Schema, VariantFacts, check_variants,
    read,
};

const PARAMETERS: &str = "ledare.stick_test.StickTestParameters";
const PDKS: &[&str] = &["gf180mcuD", "sky130A"];

/// The file that an rlocation path names in the runfiles.
fn runfile(runfiles: &runfiles::Runfiles, path: &str) -> PathBuf {
    runfiles
        .rlocation(path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"))
}

/// What checking `text` in `parameters` on each PDK gives, as the golden
/// file holds it.
fn outcome(
    name: &str,
    text: &str,
    schema: &Schema,
    parameters: &DynamicMessage,
    facts: &Facts,
) -> String {
    let document = match read(text, schema) {
        Ok(document) => document,
        Err(diagnostics) => {
            return diagnostics
                .iter()
                .map(|diagnostic| format!("doesn't read: {}", diagnostic.render(name, text)))
                .collect();
        }
    };
    let variants: Vec<VariantFacts> = PDKS
        .iter()
        .map(|pdk| VariantFacts {
            name: pdk.to_string(),
            parameters,
            pdk: Pdk::new(*pdk),
            facts,
        })
        .collect();
    let report = check_variants(text, &document, &variants);
    let mut out = String::new();
    let _ = writeln!(out, "passes on: {}", report.passed.join(", "));
    for diagnostic in &report.diagnostics {
        out.push_str(&diagnostic.render(name, text));
    }
    for point in &report.unpaired {
        let _ = write!(out, "listed: {}", point.render(name, text));
    }
    out
}

fn main() -> ExitCode {
    let mut flags = std::collections::BTreeMap::new();
    let mut update = false;
    let mut fixtures = Vec::new();
    for arg in std::env::args().skip(1) {
        if arg == "--update" {
            update = true;
        } else if let Some((flag, value)) = arg.split_once('=') {
            flags.insert(flag.to_string(), value.to_string());
        } else if arg.contains(':') {
            let mut parts = arg.splitn(4, ':').map(str::to_string);
            let diagram = parts.next().unwrap_or_default();
            let parameters = parts.next().unwrap_or_default();
            let block = parts.next().zip(parts.next());
            fixtures.push((diagram, parameters, block));
        }
    }
    let needed = [
        "--descriptors",
        "--pdk-descriptors",
        "--circuit",
        "--images",
        "--pdk",
        "--golden",
    ];
    if needed.iter().any(|flag| !flags.contains_key(*flag)) {
        eprintln!(
            "usage: check_fixtures_test {} [--update] DIAGRAM:PARAMETERS[:CIRCUIT:IMAGES]...",
            needed.map(|f| format!("{f}=PATH")).join(" ")
        );
        return ExitCode::from(2);
    }
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let bytes = |flag: &str| std::fs::read(runfile(&runfiles, &flags[flag])).expect(flag);
    let pool = Arc::new(DescriptorPool::decode(&bytes("--descriptors")).expect("a descriptor set"));
    let pdk_pool =
        Arc::new(DescriptorPool::decode(&bytes("--pdk-descriptors")).expect("a descriptor set"));
    let layers = PdkLayers::decode(&pdk_pool, &bytes("--pdk")).expect("the fixtures' PDK");
    let facts = Facts::decode(&bytes("--circuit"), &bytes("--images"), layers.clone())
        .expect("the fixtures' block")
        .without_port_pin_check();
    let pdks: Vec<Pdk> = PDKS.iter().map(|pdk| Pdk::new(*pdk)).collect();
    let schema = Schema::new(&pool, PARAMETERS, &pdks).expect("the fixtures' schema");
    fixtures.sort();
    let mut actual = String::from(concat!(
        include_str!(env!("SPDX_HEADER")),
        "# What each fixture of check_fixtures/ checks to, as check_fixtures_test writes it.\n"
    ));
    for (fixture, parameters, block) in &fixtures {
        let name = Path::new(fixture)
            .file_name()
            .and_then(|name| name.to_str())
            .expect("a fixture's name");
        let text = std::fs::read_to_string(runfile(&runfiles, fixture)).expect("the fixture");
        let bytes = std::fs::read(runfile(&runfiles, parameters)).expect("the parameters");
        let mut parameters =
            DynamicMessage::new_by_name(pool.clone(), PARAMETERS).expect("the parameters message");
        parameters.merge(&bytes).expect("the fixture's parameters");
        let other = block.as_ref().map(|(circuit, images)| {
            let read = |path: &str| std::fs::read(runfile(&runfiles, path)).expect(path);
            Facts::decode(&read(circuit), &read(images), layers.clone())
                .expect("a fixture's block")
                .without_port_pin_check()
        });
        let _ = write!(
            actual,
            "\n== {name}\n{}",
            outcome(
                name,
                &text,
                &schema,
                &parameters,
                other.as_ref().unwrap_or(&facts)
            )
        );
    }
    let golden = &flags["--golden"];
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
    let expected = std::fs::read_to_string(runfile(&runfiles, golden)).unwrap_or_default();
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
    println!("\nWhat the fixtures check to now:\n{actual}");
    println!(
        "If the change is intended, update the golden file with\n  \
         bazel run //ledare/layout/stick/frontend:check_fixtures_test -- --update"
    );
    ExitCode::FAILURE
}
