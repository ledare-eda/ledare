//! The table of a block or a variant, as table.py's `render` makes it: each
//! process read and its lines composed before the next is read, so that the
//! first refusal is the Python's (`compose`); and the table written where
//! `--output` says, or printed (`write`, ledare/tables/table_file.py's).

use std::path::{Path, PathBuf};

use signoff_table_rust_proto::ledare::signoff::table::{
    Basis, Line, Part, ProcessTable, SignoffTable,
};

use crate::arguments::Block;
use crate::heading::summary;
use crate::inputs::{Find, read_process};
use crate::lines::{Slot, slots};

#[cfg(test)]
#[path = "table_tests.rs"]
mod tests;

/// A block's table, and each process's places of its lines, by the PDK,
/// which the parity test reads (gate.rs).
#[derive(Clone, Debug, PartialEq)]
pub struct Composed {
    pub table: SignoffTable,
    pub slots: Vec<(String, Vec<Slot>)>,
}

/// A process's table of its slots' listed lines: its Rules, then its
/// Guidelines where it has a line of them, each with its heading's counts
/// of its lines (`heading::summary`) (`render`).
pub fn process_table(pdk: &str, slots: &[Slot]) -> ProcessTable {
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
        table.processes.push(process_table(&process.pdk, &found));
        all.push((process.pdk.clone(), found));
    }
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
        std::fs::create_dir_all(parent).map_err(|error| python_os::os_error(&error, parent).1)?;
    }
    std::fs::write(&path, text).map_err(|error| python_os::os_error(&error, &path).1)
}
