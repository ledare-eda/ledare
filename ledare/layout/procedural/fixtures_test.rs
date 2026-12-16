// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Evaluates each of the host's fixtures (fixtures/*.stk.star) with
//! procedural_layout_test.proto's parameters, fixtures/parameters.txtpb or
//! the fixture's own beside it, on gf180mcuD, with its circuit,
//! circuits/gf180mcuD.txtpb, a fixture whose name starts with `each_pdk_`
//! on each PDK, with that PDK's circuit, a fixture whose name starts with
//! the prefix of a `--circuit` on each PDK that one names for it, with its
//! circuit and its parameters, as the diodes' fixtures, `diodes_*`, run on
//! a block of diodes of each PDK's classes, which every script with
//! subcells of the PDK's circuit would have to draw, and a fixture whose
//! name starts with the prefix of `--cells` on that flag's PDK, with its
//! circuit, the
//! cells of the blocks that the circuit places, which its rows of cells
//! place, and its parameters; and compares what comes of each with fixtures_golden.commented.txt:
//! its outputs as `describe` writes them, or each error rendered at its
//! place. Of the provenance of the placed rows' objects, which the host
//! writes of every one, the file holds each row's bound and the objects
//! that the graph or a statement names alone (`snapshot`), so that a
//! change of a row's contacts moves no line of a fixture that names none
//! of them; the host's own tests hold the rest.
//! A fixture whose name starts with `subcells_` is a script with
//! subcells: what comes of it is its plan, the files that it writes and
//! each subcell's level and part, at a `subcell_depth` of 1, of 2 where
//! the name starts with `subcells_nested_`, and what each subcell that
//! places none gives, its function's outputs or its errors, as its own
//! run writes them; or the plan's errors.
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
use expansion_rust_proto::ledare::stick::Expanded;
use pdk_rust_proto::ledare::Pdk;
use placed_rust_proto::ledare::rows::object::Role;
use procedural_layout::{Diagnostic, Inputs, Outputs, describe, plan, run};
use statements_rust_proto::ledare::statement;

const PARAMETERS: &str = "ledare.procedural_layout_test.LayoutTestParameters";

/// The prefix of the names of the fixtures that run on each PDK.
const EACH_PDK: &str = "each_pdk_";

/// The prefix of the names of the fixtures of scripts with subcells, which
/// are planned, at a depth of 1.
const SUBCELLS: &str = "subcells_";

/// The prefix of the names of the fixtures of scripts with subcells that
/// are planned at a depth of 2.
const NESTED: &str = "subcells_nested_";

/// `diagnostics` rendered at their places in `text`, the fixture `name`.
fn rendered(diagnostics: &[Diagnostic], name: &str, text: &str) -> String {
    diagnostics
        .iter()
        .map(|diagnostic| diagnostic.render(name, text))
        .collect()
}

/// What planning `text`, the fixture `name`, gives, as the golden file
/// holds it: the plan's files, a path each, and each subcell's level and
/// part, then what each subcell that places none gives, its function run
/// as its own run runs it; or the plan's errors.
fn planned(
    name: &str,
    text: &str,
    parameters: DynamicMessage,
    package: Package,
    pdk: Pdk,
) -> String {
    let depth = if name.starts_with(NESTED) { 2 } else { 1 };
    let inputs = |part: Option<&part_rust_proto::ledare::stick::Part>| {
        let inputs = Inputs::new(
            name,
            text.to_string(),
            parameters.clone(),
            package.clone(),
            pdk.clone(),
        )
        .unwrap_or_else(|error| panic!("{name}'s inputs: {error}"))
        .with_depth(depth);
        match part {
            Some(part) => inputs.of_subcell(part.clone()),
            None => inputs,
        }
    };
    let found = match plan(&inputs(None)) {
        Ok(found) => found,
        Err(diagnostics) => return rendered(&diagnostics, name, text),
    };
    let mut shown = String::new();
    for (path, _) in found.files() {
        let _ = writeln!(shown, "{}", path.display());
    }
    for (level, part) in &found.subcells {
        // The call that a part records, its function and its arguments,
        // where it has some: none for a function of no parameters.
        let called = if part.function.is_empty() {
            String::new()
        } else {
            let arguments: Vec<String> = (part.arguments.iter())
                .map(|argument| {
                    let value = match argument.value.as_option().and_then(|v| v.kind.as_ref()) {
                        Some(kind) => format!("{kind:?}"),
                        None => "unset".to_string(),
                    };
                    match argument.name.as_str() {
                        "" => value,
                        name => format!("{name}={value}"),
                    }
                })
                .collect();
            format!(", calls {} with [{}]", part.function, arguments.join(", "))
        };
        let _ = writeln!(
            shown,
            "level {level}: {}: devices {:?}, instances {:?}, subcells {:?}, ports {:?}, axis \
             {}{called}",
            part.name, part.devices, part.instances, part.subcells, part.ports, part.axis
        );
    }
    for (_, part) in found
        .subcells
        .iter()
        .filter(|(_, part)| part.subcells.is_empty())
    {
        let _ = writeln!(shown, "-- the subcell {}", part.name);
        shown += &match run(&inputs(Some(part))) {
            Ok(outputs) => describe(&snapshot(outputs), name, text),
            Err(diagnostics) => rendered(&diagnostics, name, text),
        };
    }
    shown
}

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
        .with_cells(cells)
        .without_port_pin_check();
    match run(&inputs) {
        Ok(outputs) => describe(&snapshot(outputs), name, text),
        Err(diagnostics) => diagnostics
            .iter()
            .map(|diagnostic| diagnostic.render(name, text))
            .collect(),
    }
}

/// The names of the rows' objects that `expanded` names: its orders'
/// items, its withins' objects and its statements' of a choice.
fn named(expanded: &Expanded) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    if let Some(graph) = expanded.graph.as_option() {
        for order in &graph.orders {
            found.extend(order.items.iter().cloned());
        }
        found.extend(graph.withins.iter().map(|w| w.object.clone()));
    }
    for st in &expanded.statements {
        match &st.kind {
            Some(statement::Kind::Ordered(o)) => {
                found.extend([o.first.clone(), o.second.clone()]);
            }
            Some(statement::Kind::Sided(s)) => found.push(s.other.clone()),
            _ => {}
        }
    }
    found
}

/// `outputs` as the golden file holds them: the provenance of the placed
/// rows' objects, each with its row (`Origin.row`), trimmed to each row's
/// bound, which places its offset, and the objects that the graph or a
/// statement names ([`named`]), in their order.
fn snapshot(mut outputs: Outputs) -> Outputs {
    let bounds: Vec<String> = (outputs.rows.objects.iter())
        .filter(|o| o.role.as_known() == Some(Role::BOUND))
        .map(|o| o.name.clone())
        .collect();
    let named = named(&outputs.expanded);
    let kept = |name: &str| bounds.iter().chain(&named).any(|n| n == name);
    let provenance = std::mem::take(&mut outputs.expanded.provenance);
    outputs.expanded.provenance = provenance
        .into_iter()
        .filter(|o| o.row.is_empty() || kept(&o.name))
        .collect();
    outputs
}

fn main() -> ExitCode {
    let mut flags: BTreeMap<String, String> = BTreeMap::new();
    let mut pdks: Vec<(String, String, String)> = Vec::new();
    // The fixtures of rows of cells: their names' prefix, their PDK, its
    // descriptor, their circuit and the cells that it places.
    let mut cells_flag: Option<(String, String, String, String, Vec<String>, String)> = None;
    // The fixtures of a circuit of their own: their names' prefix, a PDK
    // that `--pdk` names, the circuit on it and their parameters.
    let mut circuits: Vec<(String, String, String, String)> = Vec::new();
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
        } else if let Some(given) = arg.strip_prefix("--circuit=") {
            let parts: Vec<&str> = given.split(':').collect();
            let [prefix, name, circuit, parameters] = parts[..] else {
                eprintln!("--circuit={given}: not --circuit=<prefix>:<pdk>:<circuit>:<parameters>");
                return ExitCode::from(2);
            };
            circuits.push((
                prefix.to_string(),
                name.to_string(),
                circuit.to_string(),
                parameters.to_string(),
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
                 [--circuit=PREFIX:NAME:CIRCUIT:PARAMETERS]... \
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
    let mut actual = String::from(concat!(
        include_str!(env!("SPDX_HEADER")),
        "# What each fixture of fixtures/ gives, or its errors, as fixtures_test writes it.\n"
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
        let own: Vec<&(String, String, String, String)> = circuits
            .iter()
            .filter(|(prefix, ..)| name.starts_with(prefix.as_str()))
            .collect();
        if !own.is_empty() {
            for (_, process, circuit, parameters) in own {
                let (_, pdk, _) = processes
                    .iter()
                    .find(|(n, ..)| n == process)
                    .unwrap_or_else(|| panic!("--circuit names {process}, which no --pdk does"));
                let package = Package::decode_from_slice(&read(circuit)).expect("a circuit");
                let shown = outcome(
                    name,
                    &text,
                    parameters_of(parameters),
                    package,
                    pdk.clone(),
                    Vec::new(),
                );
                let _ = write!(actual, "\n== {name} on {process}\n{shown}");
            }
            continue;
        }
        if name.starts_with(SUBCELLS) {
            let (_, pdk, package) = first;
            let shown = planned(
                name,
                &text,
                parameters_of(&parameters),
                package.clone(),
                pdk.clone(),
            );
            let _ = write!(actual, "\n== {name}\n{shown}");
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
