// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The table of a block or a variant, as table.py's `render` makes it: each
//! process read and its lines composed before the next is read, so that the
//! first refusal is the Python's (`compose`); and the table written where
//! `--output` says, or printed (`write`, ledare/tables/table_file.py's).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use buffa::Message;
use signoff_table_rust_proto::ledare::signoff::table::{
    Basis, Line, Part, ProcessTable, SignoffTable, UnimplementedEntry,
};

use crate::arguments::{Block, read_command};
use crate::heading::summary;
use crate::inputs::{Find, read_process};
use crate::lines::{Slot, slots, unimplemented_entries};
use crate::render::{introduction, render};

#[cfg(test)]
#[path = "table_tests.rs"]
mod tests;

/// A block's table, and each process's places of its lines, Unlisted ones
/// too, by the PDK.
#[derive(Clone, Debug, PartialEq)]
pub struct Composed {
    pub table: SignoffTable,
    pub slots: Vec<(String, Vec<Slot>)>,
}

/// A process's table of its slots' listed lines: its Rules, then its
/// Guidelines where it has a line of them, each with its heading's counts
/// of its lines (`heading::summary`) (`render`).
pub fn process_table(pdk: &str, slots: &[Slot]) -> ProcessTable {
    process_table_with_unimplemented(pdk, slots, Vec::new())
}

/// Like [`process_table`], carrying the PDK's unimplemented entries apart from
/// `parts` for the closed bottom section of the table and view.
pub fn process_table_with_unimplemented(
    pdk: &str,
    slots: &[Slot],
    unimplemented: Vec<UnimplementedEntry>,
) -> ProcessTable {
    let mut parts = Vec::new();
    for basis in [Basis::RULE, Basis::GUIDELINE] {
        let lines: Vec<Line> = slots
            .iter()
            .filter_map(Slot::listed)
            .filter(|line| line.basis.as_known() == Some(basis))
            .cloned()
            .collect();
        if basis == Basis::GUIDELINE && lines.is_empty() {
            continue;
        }
        let (summary, counts) = summary(&lines);
        parts.push(Part {
            basis: basis.into(),
            summary,
            counts,
            lines,
            ..Default::default()
        });
    }
    ProcessTable {
        pdk: pdk.to_string(),
        parts,
        unimplemented,
        ..Default::default()
    }
}

/// `block`'s table as `target`, its binary, writes it: each process's
/// inputs read, then its lines composed, in the block's order.
pub fn compose(block: &Block, target: &str, find: &Find<'_>) -> Result<Composed, String> {
    let mut table = SignoffTable {
        target: target.to_string(),
        block: block.label.clone(),
        ..Default::default()
    };
    let mut all = Vec::new();
    for process in &block.processes {
        let inputs = read_process(block, process, find)?;
        let found = slots(block, &inputs)?;
        let unimplemented = unimplemented_entries(block, &inputs)?;
        table.processes.push(process_table_with_unimplemented(
            &process.pdk,
            &found,
            unimplemented,
        ));
        all.push((process.pdk.clone(), found));
    }
    table.introduction = introduction(&table.processes);
    Ok(Composed { table, slots: all })
}

/// Where a path of the command line is: taken from `working`, the
/// directory that `bazel run` started in (`BUILD_WORKING_DIRECTORY`), or the
/// working directory, as table_file.py takes `--output`.
pub fn from_working(path: &str, working: Option<&Path>) -> PathBuf {
    working.unwrap_or(Path::new(".")).join(path)
}

/// `text` printed, or with `output`, written there, its directory made
/// (table_file.py's `write`); the words of Python's OSError where it can't.
pub fn write(text: &[u8], output: &str, working: Option<&Path>) -> Result<(), String> {
    use std::io::Write as _;
    if output.is_empty() {
        let mut stdout = std::io::stdout().lock();
        return stdout
            .write_all(text)
            .and_then(|()| stdout.flush())
            .map_err(|error| error.to_string());
    }
    let path = from_working(output, working);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    std::fs::write(&path, text).map_err(|error| format!("{}: {error}", path.display()))
}

/// What a command-line binary of the crate writes (`run`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Output {
    /// Renders markdown to `--output` (or stdout) and, if `--data` is set,
    /// also writes the `SignoffTable` protobuf there (`signoff_table`).
    Table,
    /// Writes the `SignoffTable` protobuf to `--data` alone, never rendering
    /// or printing markdown (`signoff_data`).
    Data,
}

/// Runs the table or data command of `argv`: checks arguments for UTF-8,
/// expands `@` files and parses them (`read_command`), keeps only the
/// processes asked for by `--only-process`, composes the `SignoffTable`, and
/// writes what `mode` asks for. Returns `(exit_status, stderr_words)` on
/// refusal: 2 for argument errors, 1 for read, compose, render or write errors.
pub fn run(
    argv: Vec<OsString>,
    find: &Find<'_>,
    working: Option<&Path>,
    mode: Output,
) -> Result<(), (u8, String)> {
    let mut arguments = Vec::new();
    for arg in argv {
        let text = arg.into_string().map_err(|arg| {
            let words = arg.to_string_lossy();
            (2, format!("{words:?}: an argument that isn't UTF-8"))
        })?;
        arguments.push(text);
    }
    let (options, block) = read_command(&arguments, find).map_err(|words| (2, words))?;
    if mode == Output::Data {
        if !options.output.is_empty() {
            return Err((
                2,
                "--output isn't taken by signoff_data: give --data".into(),
            ));
        }
        if options.data.is_empty() {
            return Err((2, "give --data".into()));
        }
    }
    let block = block
        .only_processes(&options.only_processes)
        .map_err(|words| (2, words))?;
    let made = || -> Result<(), String> {
        let composed = compose(&block, &options.target, find)?;
        if mode == Output::Table {
            write(
                render(&composed.table)?.as_bytes(),
                &options.output,
                working,
            )?;
        }
        if !options.data.is_empty() {
            write(&composed.table.encode_to_vec(), &options.data, working)?;
        }
        Ok(())
    };
    made().map_err(|words| (1, words))
}
