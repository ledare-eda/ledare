//! Evaluates each of the host's fixtures (fixtures/*.stk.star) with
//! procedural_layout_test.proto's parameters, fixtures/parameters.txtpb or
//! the fixture's own beside it, on gf180mcuD, with its circuit,
//! circuits/gf180mcuD.txtpb, a fixture whose name starts with `each_pdk_`
//! on each PDK, with that PDK's circuit, and a fixture whose name starts
//! with the prefix of `--cells` on that flag's PDK, with its circuit, the
//! cells of the blocks that the circuit places, which its rows of cells
//! place, and its parameters; and compares what comes of each with fixtures_golden.txt:
//! its outputs as `describe` writes them, or each error rendered at its
//! place.
//!
//! `bazel run //ledare/layout/procedural:fixtures_test -- --update` writes
//! the golden file into the source tree.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use buffa::Message;
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::DynamicMessage;
use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::Package;
use pdk_rust_proto::ledare::Pdk;
use procedural_layout::{Inputs, describe, run};

const PARAMETERS: &str = "ledare.procedural_layout_test.LayoutTestParameters";

/// The prefix of the names of the fixtures that run on each PDK.
const EACH_PDK: &str = "each_pdk_";

/// The file that an rlocation path names in the runfiles.
fn runfile(runfiles: &runfiles::Runfiles, path: &str) -> PathBuf {
    runfiles
        .rlocation(path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"))
}

/// What evaluating `text`, the fixture `name`, gives with the cells `cells`,
/// as the golden file holds it.
fn outcome(
    name: &str,
    text: &str,
    parameters: DynamicMessage,
    package: Package,
    pdk: Pdk,
    cells: Vec<Library>,
) -> String {
    let inputs = Inputs::new(name, text.to_string(), parameters, package, pdk)
        .unwrap_or_else(|error| panic!("{name}'s inputs: {error}"))
        .with_cells(cells);
    match run(&inputs) {
        Ok(outputs) => describe(&outputs, name, text),
        Err(diagnostics) => diagnostics
            .iter()
            .map(|diagnostic| diagnostic.render(name, text))
            .collect(),
    }
}

fn main() -> ExitCode {
    let mut flags: BTreeMap<String, String> = BTreeMap::new();
    let mut pdks: Vec<(String, String, String)> = Vec::new();
    // The fixtures of rows of cells: their names' prefix, their PDK, its
    // descriptor, their circuit and the cells that it places.
    let mut cells_flag: Option<(String, String, String, String, Vec<String>, String)> = None;
    let mut update = false;
    let mut fixtures = Vec::new();
    for arg in std::env::args().skip(1) {
        if arg == "--update" {
            update = true;
        } else if let Some(pdk) = arg.strip_prefix("--pdk=") {
            let parts: Vec<&str> = pdk.split(':').collect();
            let [name, descriptor, circuit] = parts[..] else {
                eprintln!("--pdk={pdk}: not --pdk=<name>:<descriptor>:<circuit>");
                return ExitCode::from(2);
            };
            pdks.push((
                name.to_string(),
                descriptor.to_string(),
                circuit.to_string(),
            ));
        } else if let Some(given) = arg.strip_prefix("--cells=") {
            let parts: Vec<&str> = given.split(':').collect();
            let [prefix, name, descriptor, circuit, libraries, parameters] = parts[..] else {
                eprintln!(
                    "--cells={given}: not --cells=<prefix>:<pdk>:<descriptor>:<circuit>:\
                     <library>,...:<parameters>"
                );
                return ExitCode::from(2);
            };
            cells_flag = Some((
                prefix.to_string(),
                name.to_string(),
                descriptor.to_string(),
                circuit.to_string(),
                libraries.split(',').map(String::from).collect(),
                parameters.to_string(),
            ));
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
                "usage: fixtures_test --descriptors=PATH --parameters=PATH --golden=PATH \
                 --pdk=NAME:DESCRIPTOR:CIRCUIT... \
                 [--cells=PREFIX:NAME:DESCRIPTOR:CIRCUIT:LIBRARY,...:PARAMETERS] [--update] \
                 FIXTURE[:PARAMETERS]..."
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
    let processes: Vec<(String, Pdk, Package)> = pdks
        .iter()
        .map(|(name, descriptor, circuit)| {
            let pdk = Pdk::decode_from_slice(&read(descriptor)).expect("a PDK's descriptor");
            let package = Package::decode_from_slice(&read(circuit)).expect("a circuit");
            (name.clone(), pdk, package)
        })
        .collect();
    let Some(first) = processes.first() else {
        eprintln!("fixtures_test: no --pdk");
        return ExitCode::from(2);
    };
    let cells_process = cells_flag.map(
        |(prefix, name, descriptor, circuit, libraries, parameters)| {
            let pdk = Pdk::decode_from_slice(&read(&descriptor)).expect("a PDK's descriptor");
            let package = Package::decode_from_slice(&read(&circuit)).expect("a circuit");
            let cells: Vec<Library> = libraries
                .iter()
                .map(|path| Library::decode_from_slice(&read(path)).expect("a child's cells"))
                .collect();
            (prefix, name, pdk, package, cells, parameters)
        },
    );
    fixtures.sort();
    let mut actual = String::from(
        "# What each fixture of fixtures/ gives, or its errors, as fixtures_test writes it.\n",
    );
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
        if let Some((prefix, process, pdk, package, cells, parameters)) = &cells_process
            && name.starts_with(prefix.as_str())
        {
            let shown = outcome(
                name,
                &text,
                parameters_of(parameters),
                package.clone(),
                pdk.clone(),
                cells.clone(),
            );
            let _ = write!(actual, "\n== {name} on {process}\n{shown}");
            continue;
        }
        let on: Vec<&(String, Pdk, Package)> = if name.starts_with(EACH_PDK) {
            processes.iter().collect()
        } else {
            vec![first]
        };
        for (process, pdk, package) in on {
            let heading = if name.starts_with(EACH_PDK) {
                format!("{name} on {process}")
            } else {
                name.to_string()
            };
            let shown = outcome(
                name,
                &text,
                parameters_of(&parameters),
                package.clone(),
                pdk.clone(),
                Vec::new(),
            );
            let _ = write!(actual, "\n== {heading}\n{shown}");
        }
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
    println!("\nWhat the fixtures give now:\n{actual}");
    println!(
        "If the change is intended, update the golden file with\n  \
         bazel run //ledare/layout/procedural:fixtures_test -- --update"
    );
    ExitCode::FAILURE
}
