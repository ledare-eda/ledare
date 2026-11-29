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
//! can't show and a view reads (decisions/verification.md, "The sign-off
//! table is data: ..."); and refuses a table that holds nothing to judge,
//! which would pass all of that vacuously (`populated`). It prints how many
//! processes, parts, lines and items it held, and fails on any problem,
//! writing the table to the test's undeclared outputs.

use std::path::PathBuf;
use std::process::{Command, ExitCode};

use buffa::Message;
use signoff_table::arguments::read_command;
use signoff_table::gate::consistent;
use signoff_table::inputs::runfiles;
use signoff_table::render::render;
use signoff_table::table::compose;
use signoff_table_rust_proto::ledare::signoff::table::{Basis, SignoffTable};

#[cfg(test)]
#[path = "consistency_tests.rs"]
mod tests;

/// What is missing of a table that `lines::slots` always composes: a
/// process at least, as every block has one; and in each process its Rules
/// part, first, with the Spec line, of a block without a spec too, and the
/// DRC line, or of a block without a layout the Layout line, none of which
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
        if !has("drc") && !has("layout") {
            found.push(format!(
                "{}: neither a DRC line nor a Layout line",
                process.pdk
            ));
        }
    }
    found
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
        Ok(bytes) => match SignoffTable::decode_from_slice(&bytes) {
            Ok(held) if held.encode_to_vec() == bytes => {}
            Ok(_) => problems.push("the data doesn't decode back to its bytes".into()),
            Err(why) => problems.push(format!("the data doesn't decode: {why}")),
        },
        Err(why) => problems.push(format!("the binary wrote no data: {why}")),
    }
    problems.extend(populated(&composed.table));
    problems.extend(consistent(&composed.table));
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
