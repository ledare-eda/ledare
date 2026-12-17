// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The consistency test of one sign-off table, the program of
//! `name_signoff_table_consistency_test` (table.bzl):
//!
//!     consistency --target=<label> --table=<rlocation> --arguments=<rlocation>
//!
//! It runs the table's binary (`name_signoff_table`), as `bazel run` runs
//! it, writing its data too; makes the table again in its own process, of
//! the table's file of arguments, which the binary must have printed, and
//! whose bytes its data must be, decoding back to the same bytes, compared
//! as bytes, as a NaN in an item is no NaN's equal; and holds the data's
//! words to its structure (gate.rs's `consistent`), which the markdown
//! can't show and a view reads (decisions/signoff.md, "The sign-off
//! table is data: ..."); and refuses a table that holds nothing to judge,
//! which would pass all of that vacuously (`populated`). It prints how many
//! processes, parts, lines and items it held, and fails on any problem,
//! writing the table to the test's undeclared outputs.

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

use buffa::Message;
use list_rust_proto::ledare::{PdkList, check_entry::Kind as CheckKind};
use signoff_table::arguments::{Block, read_command};
use signoff_table::gate::consistent_with_lists;
use signoff_table::inputs::{Find, runfiles};
use signoff_table::render::render;
use signoff_table::table::compose;
use signoff_table::words::title;
use signoff_table_rust_proto::ledare::signoff::table::{Basis, SignoffTable};

#[cfg(test)]
#[path = "consistency_tests.rs"]
mod tests;

/// What is missing of a table that `lines::slots` always composes: a
/// process at least, as every block has one; and in each process its Rules
/// part, first, with the Spec line, of a block without a spec too, and the
/// LVS line, or of a block without a layout the Layout line, none of which
/// is ever Unlisted. So a file of arguments that names no process, or a
/// process whose lines went missing, fails rather than passing with
/// nothing held.
fn populated(table: &SignoffTable) -> Vec<String> {
    if table.processes.is_empty() {
        return vec!["the table has no process".to_string()];
    }
    let mut found = Vec::new();
    for process in &table.processes {
        let Some(rules) = process
            .parts
            .first()
            .filter(|part| part.basis.as_known() == Some(Basis::RULE))
        else {
            found.push(format!("{}: no Rules part first", process.pdk));
            continue;
        };
        let has = |key: &str| rules.lines.iter().any(|line| line.key == key);
        if !has("spec") {
            found.push(format!("{}: no Spec line", process.pdk));
        }
        if !has("lvs") && !has("layout") {
            found.push(format!(
                "{}: neither an LVS line nor a Layout line",
                process.pdk
            ));
        }
    }
    found
}

/// Checks each process's emitted `ProcessTable.unimplemented` entries against
/// the applicable unimplemented entries declared on that process's `PdkList`
/// (independently of `compose()`, so a composer bug that drops or alters an
/// unimplemented entry cannot slip past both the binary and the consistency
/// test).
fn unimplemented_match(
    table: &SignoffTable,
    lists: &[(&str, &PdkList)],
    has_layout: bool,
) -> Vec<String> {
    let lists_by_pdk: HashMap<&str, &PdkList> = lists.iter().copied().collect();
    let mut found = Vec::new();
    // A process that composition dropped would take its unimplemented entries
    // with it, so each list's PDK must have its process.
    for (pdk, _) in lists {
        if !table.processes.iter().any(|process| process.pdk == *pdk) {
            found.push(format!("{pdk}: no process in the table for its PDK list"));
        }
    }
    for process in &table.processes {
        let Some(list) = lists_by_pdk.get(process.pdk.as_str()) else {
            found.push(format!("{}: no PDK list provided", process.pdk));
            continue;
        };
        let mut expected: Vec<(String, String, String)> = Vec::new();
        for entry in &list.checks {
            let Some(CheckKind::Unimplemented(unimpl)) = &entry.kind else {
                continue;
            };
            if !has_layout && entry.reads_layout {
                continue;
            }
            let check = if entry.title.is_empty() {
                match title(&entry.key) {
                    Ok(t) => t,
                    Err(why) => {
                        found.push(format!("{} {}: {why}", process.pdk, entry.key));
                        continue;
                    }
                }
            } else {
                entry.title.clone()
            };
            expected.push((entry.key.clone(), check, unimpl.reason.clone()));
        }
        let actual_by_key: HashMap<&str, (&str, &str)> = process
            .unimplemented
            .iter()
            .map(|e| (e.key.as_str(), (e.check.as_str(), e.reason.as_str())))
            .collect();
        let expected_by_key: HashMap<&str, (&str, &str)> = expected
            .iter()
            .map(|(k, c, r)| (k.as_str(), (c.as_str(), r.as_str())))
            .collect();

        let mut set_mismatch = false;
        for (key, check, reason) in &expected {
            match actual_by_key.get(key.as_str()) {
                None => {
                    set_mismatch = true;
                    found.push(format!(
                        "{}: missing unimplemented entry {key:?}",
                        process.pdk
                    ));
                }
                Some((actual_check, actual_reason)) => {
                    if *actual_check != check.as_str() {
                        found.push(format!(
                            "{} {key}: unimplemented title {actual_check:?} does not match PDK list {check:?}",
                            process.pdk
                        ));
                    }
                    if *actual_reason != reason.as_str() {
                        found.push(format!(
                            "{} {key}: unimplemented reason {actual_reason:?} does not match PDK list {reason:?}",
                            process.pdk
                        ));
                    }
                }
            }
        }
        for entry in &process.unimplemented {
            if !expected_by_key.contains_key(entry.key.as_str()) {
                set_mismatch = true;
                found.push(format!(
                    "{}: unexpected unimplemented entry {:?}",
                    process.pdk, entry.key
                ));
            }
        }
        if !set_mismatch {
            let actual_order: Vec<&str> = process
                .unimplemented
                .iter()
                .map(|e| e.key.as_str())
                .collect();
            let expected_order: Vec<&str> = expected.iter().map(|(k, _, _)| k.as_str()).collect();
            if actual_order != expected_order {
                found.push(format!(
                    "{}: unimplemented entries out of PDK list order",
                    process.pdk
                ));
            }
        }
    }
    found
}

/// Decodes each process's `PdkList` directly from `block`'s `--list` arguments
/// without going through `compose()`.
fn read_pdk_lists(block: &Block, find: &Find<'_>) -> Result<Vec<(String, PdkList)>, String> {
    let mut lists = Vec::with_capacity(block.processes.len());
    for process in &block.processes {
        let path_str = block
            .list(&process.pdk)
            .ok_or_else(|| format!("{}: no --list argument", process.pdk))?;
        let path = find(path_str)
            .ok_or_else(|| format!("{}: {path_str} isn't in the runfiles", process.pdk))?;
        let bytes = std::fs::read(&path)
            .map_err(|why| format!("{}: cannot read {}: {why}", process.pdk, path.display()))?;
        let list = build_decode::decode::<PdkList>(&bytes)
            .map_err(|why| format!("{}: PDK list doesn't decode: {why}", process.pdk))?;
        lists.push((process.pdk.clone(), list));
    }
    Ok(lists)
}

/// What the binary printed, or why it didn't.
fn printed(command: &mut Command) -> Result<String, String> {
    let output = command
        .output()
        .map_err(|error| format!("the table's binary didn't run: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "the table's binary failed, {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    String::from_utf8(output.stdout)
        .map_err(|error| format!("the table's binary printed no UTF-8: {error}"))
}

fn test() -> Result<(), Vec<String>> {
    let mut flags = std::collections::HashMap::new();
    for arg in std::env::args().skip(1) {
        let (name, value) = arg.split_once('=').ok_or_else(|| vec![format!("{arg}?")])?;
        flags.insert(name.to_string(), value.to_string());
    }
    let flag = |name: &str| -> Result<String, Vec<String>> {
        flags
            .get(name)
            .cloned()
            .ok_or_else(|| vec![format!("give {name}")])
    };
    let (target, table, arguments) = (flag("--target")?, flag("--table")?, flag("--arguments")?);
    let find = runfiles();
    let root = std::env::var("RUNFILES_DIR")
        .or_else(|_| std::env::var("TEST_SRCDIR"))
        .map_err(|_| vec!["no runfiles".to_string()])?;
    let binary = find(&table).ok_or_else(|| vec![format!("{table} isn't in the runfiles")])?;
    let scratch = PathBuf::from(std::env::var("TEST_TMPDIR").unwrap_or_else(|_| ".".into()));
    let data = scratch.join("signoff_table.binpb");

    // As `bazel run` runs it, with its runfiles; the data's path absolute.
    let markdown = printed(
        Command::new(binary)
            .arg(format!("--data={}", data.display()))
            .env("RUNFILES_DIR", &root),
    )
    .map_err(|why| vec![why])?;
    if let Ok(outputs) = std::env::var("TEST_UNDECLARED_OUTPUTS_DIR") {
        let _ = std::fs::write(PathBuf::from(outputs).join("signoff.md"), &markdown);
    }

    let argv = vec![format!("--target={target}"), format!("@{arguments}")];
    let (_, block) = read_command(&argv, &find).map_err(|why| vec![why])?;
    let composed = compose(&block, &target, &find).map_err(|why| vec![why])?;
    let mut problems = Vec::new();
    match render(&composed.table) {
        Ok(mine) if mine == markdown => {}
        Ok(_) => problems.push("the binary printed another table than the crate makes".into()),
        Err(why) => problems.push(why),
    }
    let mine = composed.table.encode_to_vec();
    match std::fs::read(&data) {
        Ok(bytes) if bytes != mine => {
            problems.push("the binary's data isn't the table that the crate makes".into())
        }
        Ok(bytes) => match build_decode::decode::<SignoffTable>(&bytes) {
            Ok(held) if held.encode_to_vec() == bytes => {}
            Ok(_) => problems.push("the data doesn't decode back to its bytes".into()),
            Err(why) => problems.push(format!("the data doesn't decode: {why}")),
        },
        Err(why) => problems.push(format!("the binary wrote no data: {why}")),
    }
    let pdk_lists = read_pdk_lists(&block, &find).map_err(|why| vec![why])?;
    let pdk_list_refs: Vec<(&str, &PdkList)> = pdk_lists
        .iter()
        .map(|(pdk, list)| (pdk.as_str(), list))
        .collect();
    problems.extend(populated(&composed.table));
    problems.extend(unimplemented_match(
        &composed.table,
        &pdk_list_refs,
        block.layout,
    ));
    let pdk_list_map: HashMap<String, PdkList> = pdk_lists.iter().cloned().collect();
    problems.extend(consistent_with_lists(&composed.table, &pdk_list_map));
    let parts = composed.table.processes.iter().flat_map(|p| &p.parts);
    let lines: Vec<_> = parts.clone().flat_map(|part| &part.lines).collect();
    println!(
        "consistency of {target}: {} processes, {} parts, {} lines, {} items",
        composed.table.processes.len(),
        parts.count(),
        lines.len(),
        lines.iter().map(|line| line.items.len()).sum::<usize>()
    );
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

fn main() -> ExitCode {
    match test() {
        Ok(()) => ExitCode::SUCCESS,
        Err(problems) => {
            for problem in &problems {
                eprintln!("{problem}");
            }
            ExitCode::FAILURE
        }
    }
}
