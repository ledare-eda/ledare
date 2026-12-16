// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Makes each case of Ledare's edit fixtures (edit_fixtures/*.stk), a
//! sequence of track edits, as `stick_frontend::edit` makes it, checked in
//! the fixture's variant on gf180mcuD and sky130A, and compares what comes of
//! it with edit_fixtures_golden.commented.txt: the lines that the edits change, or
//! each diagnostic of why they are refused, at its place in the text that
//! the refusing check read. A fixture is a diagram of the check fixtures'
//! block (check_fixtures/circuit.txtpb, its nets' images and its PDK), in
//! the variant of edit_fixtures/parameters.txtpb, which passes there before
//! any edit.
//!
//! Each case is an argument `diagram:parameters:edit;edit;...`, each edit in
//! the words that `stick_edit` takes; `diagram:parameters:--subcell=DEF
//! edit;...` makes them in the subcell `DEF`'s scope, as `stick_edit`'s
//! `--subcell` does. A fixture of another block names it after its
//! parameters, `diagram:parameters:circuit:images:edit;...`, as a fixture
//! with subcells does, which draws a block of its own whole.
//!
//! `bazel run //ledare/layout/stick/frontend:edit_fixtures_test -- --update`
//! writes the golden file into the source tree.

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use stick_frontend::{
    DescriptorPool, DynamicMessage, Edit, Facts, Pdk, PdkLayers, Schema, VariantFacts,
    check_variants, edit_in, read,
};

const PARAMETERS: &str = "ledare.stick_test.StickTestParameters";
const PDKS: &[&str] = &["gf180mcuD", "sky130A"];

/// The file that an rlocation path names in the runfiles.
fn runfile(runfiles: &runfiles::Runfiles, path: &str) -> PathBuf {
    runfiles
        .rlocation(path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"))
}

/// The lines that differ between `before` and `after`, by a longest common
/// subsequence of lines: each removed line `-`, each added `+`, with its
/// line in its text.
fn diff(before: &str, after: &str) -> String {
    let a: Vec<&str> = before.lines().collect();
    let b: Vec<&str> = after.lines().collect();
    let mut common = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            common[i][j] = if a[i] == b[j] {
                common[i + 1][j + 1] + 1
            } else {
                common[i + 1][j].max(common[i][j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut out = String::new();
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            i += 1;
            j += 1;
        } else if i < a.len() && (j == b.len() || common[i + 1][j] >= common[i][j + 1]) {
            let _ = writeln!(out, "-{:>3} {}", i + 1, a[i]);
            i += 1;
        } else {
            let _ = writeln!(out, "+{:>3} {}", j + 1, b[j]);
            j += 1;
        }
    }
    out
}

/// What making `edits` on `text`, in the scope of `subcell` or the block's own, gives, as
/// the golden file holds it.
fn outcome(
    name: &str,
    text: &str,
    subcell: Option<&str>,
    edits: &[Edit],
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
    let before = check_variants(text, &document, &variants);
    if before.passed.len() != PDKS.len() {
        let mut out = String::from("fails before the edits, where a fixture passes:\n");
        for diagnostic in &before.diagnostics {
            out.push_str(&diagnostic.render(name, text));
        }
        return out;
    }
    match edit_in(text, &document, subcell, edits, &variants) {
        Ok((edited, _)) => format!("edits:\n{}", diff(text, &edited)),
        Err(refusal) => {
            let mut out = if refusal.text == text {
                String::from("refused:\n")
            } else {
                String::from("refused, in the edited text that the refusing check read:\n")
            };
            for diagnostic in &refusal.diagnostics {
                out.push_str(&diagnostic.render(name, &refusal.text));
            }
            out
        }
    }
}

fn main() -> ExitCode {
    let mut flags = std::collections::BTreeMap::new();
    let mut update = false;
    let mut cases = Vec::new();
    for arg in std::env::args().skip(1) {
        if arg == "--update" {
            update = true;
        } else if arg.starts_with("--")
            && let Some((flag, value)) = arg.split_once('=')
        {
            flags.insert(flag.to_string(), value.to_string());
        } else if let [diagram, parameters, circuit, images, edits] =
            arg.split(':').collect::<Vec<_>>()[..]
        {
            cases.push((
                diagram.to_string(),
                parameters.to_string(),
                Some((circuit.to_string(), images.to_string())),
                edits.to_string(),
            ));
        } else if let [diagram, parameters, edits] = arg.splitn(3, ':').collect::<Vec<_>>()[..] {
            cases.push((
                diagram.to_string(),
                parameters.to_string(),
                None,
                edits.to_string(),
            ));
        } else {
            eprintln!("{arg}: not --flag=PATH, nor diagram:parameters:edit;...");
            return ExitCode::from(2);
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
            "usage: edit_fixtures_test {} [--update] DIAGRAM:PARAMETERS:EDIT;...",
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
    let mut actual = String::from(concat!(
        include_str!(env!("SPDX_HEADER")),
        "# What each case of edit_fixtures/ edits to, as edit_fixtures_test writes it.\n"
    ));
    for (fixture, parameters, block, written) in &cases {
        let name = Path::new(fixture)
            .file_name()
            .and_then(|name| name.to_str())
            .expect("a fixture's name");
        let (subcell, written) = match written.strip_prefix("--subcell=") {
            Some(rest) => {
                let (subcell, edits) = rest.split_once(' ').unwrap_or((rest, ""));
                (Some(subcell), edits)
            }
            None => (None, written.as_str()),
        };
        let edits: Result<Vec<Edit>, String> = written
            .split(';')
            .map(|one| Edit::parse(&one.split_whitespace().collect::<Vec<_>>()))
            .collect();
        let edits = match edits {
            Ok(edits) => edits,
            Err(error) => {
                eprintln!("{name}: {written}: {error}");
                return ExitCode::from(2);
            }
        };
        let mut shown: Vec<String> = edits.iter().map(Edit::to_string).collect();
        if let (Some(subcell), Some(first)) = (subcell, shown.first_mut()) {
            *first = format!("--subcell={subcell} {first}");
        }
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
        let facts = other.as_ref().unwrap_or(&facts);
        let _ = write!(
            actual,
            "\n== {name}: {}\n{}",
            shown.join("; "),
            outcome(name, &text, subcell, &edits, &schema, &parameters, facts)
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
    println!("\nWhat the fixtures edit to now:\n{actual}");
    println!(
        "If the change is intended, update the golden file with\n  \
         bazel run //ledare/layout/stick/frontend:edit_fixtures_test -- --update"
    );
    ExitCode::FAILURE
}
