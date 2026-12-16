// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Expands each of Ledare's expansion fixtures (fixtures/*.stk) in its
//! variant on gf180mcuD, or on the PDK that `--pdk-name` names, whose
//! descriptor `--pdk` gives, on its rows as the rows' crate places step 1's
//! declarations of it, and compares what comes of it with
//! fixtures_golden.commented.txt: the graph, its pins' native areas and its accesses'
//! envelopes written out, and each name's provenance; or the diagnostics,
//! at their places, of the stage that refuses it; and before it, the
//! statements that the rows draw by, which `stick_declarations` writes
//! beside the declarations. A fixture's variant is
//! its parameters, `<name>.txtpb` beside it, an `ExpansionTestParameters`,
//! and the block that its diagram is of, the same for every fixture:
//! fixtures/circuit.txtpb, a `ledare.Package`, the images of its nets
//! under its pairs, fixtures/net_images.txtpb, and the cell of its child
//! block, which its rows of cells place, fixtures/library.txtpb, a
//! `ledare.Library`, which the build encodes in binary.
//!
//! `bazel run //ledare/layout/stick/expansion:fixtures_test -- --update`
//! writes the golden file into the source tree.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use buffa::Message;
use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::Package;
use pdk_rust_proto::ledare::Pdk as PdkDescriptor;
use stick_frontend::{
    DescriptorPool, Diagnostic, DynamicMessage, Facts, Pdk, PdkLayers, Schema, evaluate, read,
    resolve, switches,
};

const PARAMETERS: &str = "ledare.stick_expansion_test.ExpansionTestParameters";
/// The PDK of the fixtures' variants where `--pdk-name` names none.
const PDK: &str = "gf180mcuD";

/// The file that an rlocation path names in the runfiles.
fn runfile(runfiles: &runfiles::Runfiles, path: &str) -> PathBuf {
    runfiles
        .rlocation(path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"))
}

/// What the fixture's block is, its child's cell, the PDK's rules and its
/// name.
struct Block {
    facts: Facts,
    circuit: Package,
    cells: Library,
    pdk: PdkDescriptor,
    pdk_name: String,
}

/// What expanding `text` in `parameters` gives, as the golden file holds
/// it.
fn outcome(
    name: &str,
    text: &str,
    schema: &Schema,
    parameters: &DynamicMessage,
    block: &Block,
) -> String {
    let render = |stage: &str, diagnostics: Vec<Diagnostic>| -> String {
        diagnostics
            .iter()
            .map(|d| format!("{stage}: {}", d.render(name, text)))
            .collect()
    };
    let resolved = read(text, schema).and_then(|document| {
        let pdk = Pdk::new(&block.pdk_name);
        let evaluated = evaluate(&document, parameters, pdk.clone())?;
        let switches = switches(&document, parameters, pdk);
        resolve(&document, &switches, &evaluated, &block.facts)
    });
    let variant = match resolved {
        Ok(variant) => variant,
        Err(diagnostics) => return render("doesn't resolve", diagnostics),
    };
    let declarations = match stick_expansion::declarations(&variant, name, text) {
        Ok(declarations) => declarations,
        Err(diagnostics) => return render("declarations refused", diagnostics),
    };
    let rows = match stick_expansion_testing::placed(
        declarations,
        &block.circuit,
        &block.pdk,
        &block.cells,
    ) {
        Ok(rows) => rows,
        Err(problems) => return format!("rows don't place: {problems}\n"),
    };
    let mut out = String::new();
    let drawn_by = stick_expansion::statements::rows_statements(&variant);
    if !drawn_by.is_empty() {
        out.push_str("rows' statements:\n");
        for statement in &drawn_by {
            let _ = writeln!(out, "  {}", expanded_text::statement_text(statement));
        }
    }
    out += &match stick_expansion::expand(&variant, &rows, &block.facts) {
        Ok(expanded) => expanded_text::describe(&expanded, name, text),
        Err(diagnostics) => render("refused", diagnostics),
    };
    out
}

fn main() -> ExitCode {
    let mut flags = BTreeMap::new();
    let mut update = false;
    let mut fixtures = Vec::new();
    for arg in std::env::args().skip(1) {
        if arg == "--update" {
            update = true;
        } else if let Some((flag, value)) = arg.split_once('=') {
            flags.insert(flag.to_string(), value.to_string());
        } else if let Some((diagram, parameters)) = arg.split_once(':') {
            fixtures.push((diagram.to_string(), parameters.to_string()));
        }
    }
    let needed = [
        "--descriptors",
        "--pdk-descriptors",
        "--pdk",
        "--circuit",
        "--cells",
        "--images",
        "--golden",
    ];
    if needed.iter().any(|flag| !flags.contains_key(*flag)) {
        eprintln!(
            "usage: fixtures_test {} [--update] DIAGRAM:PARAMETERS...",
            needed.map(|f| format!("{f}=PATH")).join(" ")
        );
        return ExitCode::from(2);
    }
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let bytes = |flag: &str| std::fs::read(runfile(&runfiles, &flags[flag])).expect(flag);
    let pool = Arc::new(DescriptorPool::decode(&bytes("--descriptors")).expect("a descriptor set"));
    let pdk_pool =
        Arc::new(DescriptorPool::decode(&bytes("--pdk-descriptors")).expect("a descriptor set"));
    let layers = PdkLayers::decode(&pdk_pool, &bytes("--pdk")).expect("the PDK's layers");
    let pdk_name = flags
        .get("--pdk-name")
        .cloned()
        .unwrap_or_else(|| PDK.to_string());
    let block = Block {
        facts: Facts::decode(&bytes("--circuit"), &bytes("--images"), layers)
            .expect("the fixtures' block")
            .without_port_pin_check(),
        circuit: Package::decode_from_slice(&bytes("--circuit")).expect("the fixtures' circuit"),
        cells: Library::decode_from_slice(&bytes("--cells")).expect("the child's cell"),
        pdk: PdkDescriptor::decode_from_slice(&bytes("--pdk")).expect("the PDK's descriptor"),
        pdk_name: pdk_name.clone(),
    };
    let schema =
        Schema::new(&pool, PARAMETERS, &[Pdk::new(&pdk_name)]).expect("the fixtures' parameters");
    fixtures.sort();
    let mut actual = format!(
        "{}# What each fixture of fixtures/ that it names expands to on {pdk_name}, as \
         fixtures_test writes it.\n",
        include_str!(env!("SPDX_HEADER")),
    );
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
            outcome(name, &text, &schema, &parameters, &block)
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
    println!("\nWhat the fixtures expand to now:\n{actual}");
    println!(
        "If the change is intended, update the golden file with\n  \
         bazel run //ledare/layout/stick/expansion:fixtures_test -- --update"
    );
    ExitCode::FAILURE
}
