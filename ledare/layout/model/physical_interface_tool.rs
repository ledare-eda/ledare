// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! CLI tool for physical block interface emission (`emit`) and separate
//! publication gating (`validate`), invoked by `block_layout`'s
//! `LedarePhysicalInterfaceEmit` and `LedarePhysicalInterfaceValidate` actions.
//!
//! `emit` always writes both `<name>_<pdk>_interface_candidate.binpb` and
//! `<name>_<pdk>_interface_report.binpb` (even when a check, region, or
//! declaration fails) so inspection targets never require validation success.
//!
//! `validate` is the separate gating action that publishes
//! `<name>_<pdk>_physical_interface.binpb` and its sibling producer-generated
//! `<name>_<pdk>_interface_identity.binpb` (`ExpectedInterfaceIdentity`) ONLY
//! on success: unconditionally requiring a passing checked report, matching
//! `report.candidate_digest`, matching `report.bindings_digest`, matching
//! `--pdk-descriptor` digest, drawn `Geometry` top cell (refusing
//! `ExternalGds`), matching cell fingerprint, valid producer-supplied child
//! expectations for consumed fields, 1-to-1 `SchematicBindings` coverage of
//! placed non-subcell instances, and matching embedded child cell names and
//! subtree fingerprints.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;

use buffa::Message;
use cell_rust_proto::ledare::cell;
use cell_tree::Tree;
use physical_interface::drawing_bindings::merge_drawing_bindings_from_dirs;
use physical_interface::validate_drawing_bindings;
use physical_interface_rust_proto::ledare::DrawingBindings;

use crate::emit::run_emit;
use crate::inputs::{read_bytes, write_bytes};
use crate::validate::run_validate;

#[path = "physical_interface_tool/children.rs"]
mod children;
#[path = "physical_interface_tool/circuit.rs"]
mod circuit;
#[path = "physical_interface_tool/declarations.rs"]
mod declarations;
#[path = "physical_interface_tool/emit.rs"]
mod emit;
#[path = "physical_interface_tool/entries.rs"]
mod entries;
#[path = "physical_interface_tool/guarantees.rs"]
mod guarantees;
#[path = "physical_interface_tool/inputs.rs"]
mod inputs;
#[path = "physical_interface_tool/sites.rs"]
mod sites;
#[path = "physical_interface_tool/validate.rs"]
mod validate;
#[path = "physical_interface_tool/whole_forwards.rs"]
mod whole_forwards;

#[cfg(test)]
#[path = "physical_interface_tool_tests.rs"]
mod tests;

fn run_merge_bindings(args: &[String]) -> Result<(), String> {
    let mut flags: BTreeMap<String, String> = BTreeMap::new();
    let mut subcell_dirs: Vec<PathBuf> = Vec::new();

    for arg in args {
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!("{arg}: expected --flag=value"));
        };
        if flag == "--subcell-bindings-dir" {
            subcell_dirs.push(PathBuf::from(value));
            continue;
        }
        match flag {
            "--cells" | "--local-bindings" | "--output" => {
                if flags.insert(flag.to_string(), value.to_string()).is_some() {
                    return Err(format!("{flag} given twice"));
                }
            }
            _ => return Err(format!("unknown flag {flag} for merge-bindings")),
        }
    }

    let req = |name: &str| -> Result<&str, String> {
        flags
            .get(name)
            .map(String::as_str)
            .ok_or_else(|| format!("{name} is required"))
    };

    let cells_path = req("--cells")?;
    let local_path = req("--local-bindings")?;
    let output_path = req("--output")?;

    let cells_bytes = read_bytes(cells_path)?;
    let tree = Tree::read(cells_bytes).map_err(|e| format!("{cells_path}: {e}"))?;
    if tree.cells().is_empty() {
        return Err(format!("{cells_path}: drawn cell library has no top cell"));
    }
    let Some(cell::Body::Geometry(geom)) = &tree.message(0).body else {
        return Err(format!(
            "{cells_path}: top cell {:?} does not have a Geometry body",
            tree.library().top
        ));
    };

    let local_bytes = read_bytes(local_path)?;
    let local = build_decode::decode::<DrawingBindings>(&local_bytes)
        .map_err(|e| format!("{local_path}: {e}"))?;

    if local.flattened_subcells.is_empty() {
        validate_drawing_bindings(&local, &tree)
            .map_err(|e| format!("{local_path}: drawing bindings failed validation: {e}"))?;
        write_bytes(output_path, &local_bytes)?;
        return Ok(());
    }

    let merged = merge_drawing_bindings_from_dirs(&local, geom, &subcell_dirs)?;
    validate_drawing_bindings(&merged, &tree)
        .map_err(|e| format!("merged drawing bindings failed validation: {e}"))?;
    write_bytes(output_path, &merged.encode_to_vec())?;
    Ok(())
}

fn run(argv: &[String]) -> Result<(), String> {
    let Some((subcmd, rest)) = argv.split_first() else {
        return Err("expected subcommand `emit`, `validate`, or `merge-bindings`".to_string());
    };
    match subcmd.as_str() {
        "emit" => run_emit(rest),
        "validate" => run_validate(rest),
        "merge-bindings" => run_merge_bindings(rest),
        other => Err(format!(
            "unknown subcommand `{other}` (expected `emit`, `validate`, or `merge-bindings`)"
        )),
    }
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    match run(&argv) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("physical_interface_tool: {error}");
            ExitCode::FAILURE
        }
    }
}
