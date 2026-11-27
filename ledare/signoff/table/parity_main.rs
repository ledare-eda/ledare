//! The parity test of one sign-off table while table.py and the crate both
//! render it (proposals/signoff_table_in_rust.md, "The gate"), the program of
//! `name_signoff_table_parity_test` (parity.bzl):
//!
//!     parity --target=<label> --python=<rlocation> --python-arguments=<rlocation>
//!         --rust=<rlocation> --rust-arguments=<rlocation>
//!
//! It runs table.py's binary and the crate's on the target's files of
//! arguments, as `bazel run` runs each, the crate's writing its data too;
//! makes the crate's table in its own process, of the same arguments, which
//! the crate's binary must print and its data hold; checks the data's words
//! against its structure (gate.rs's `consistent`); and compares table.py's
//! rows with the crate's, and its headings of parts whose every line is
//! ported (gate.rs's `compare`). It prints how many of table.py's rows it
//! compared, how many it skipped as of families not ported yet, and how
//! many of its headings it compared, and fails on any difference, writing
//! both tables to the test's undeclared outputs. The port's scaffold,
//! deleted with table.py.

use std::path::PathBuf;
use std::process::{Command, ExitCode};

use buffa::Message;
use signoff_table::arguments::read_command;
use signoff_table::gate::{compare, consistent};
use signoff_table::inputs::runfiles;
use signoff_table::render::render;
use signoff_table::table::compose;
use signoff_table_rust_proto::ledare::signoff::table::SignoffTable;

/// What a binary printed, or why it didn't.
fn printed(command: &mut Command, what: &str) -> Result<String, String> {
    let output = command
        .output()
        .map_err(|error| format!("{what} didn't run: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "{what} failed, {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    String::from_utf8(output.stdout).map_err(|error| format!("{what} printed no UTF-8: {error}"))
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
    let (target, python, python_arguments, rust, rust_arguments) = (
        flag("--target")?,
        flag("--python")?,
        flag("--python-arguments")?,
        flag("--rust")?,
        flag("--rust-arguments")?,
    );
    let find = runfiles();
    let root = std::env::var("RUNFILES_DIR")
        .or_else(|_| std::env::var("TEST_SRCDIR"))
        .map_err(|_| vec!["no runfiles".to_string()])?;
    let located = |rlocation: &str| {
        find(rlocation).ok_or_else(|| vec![format!("{rlocation} isn't in the runfiles")])
    };
    let scratch = PathBuf::from(std::env::var("TEST_TMPDIR").unwrap_or_else(|_| ".".into()));
    let data = scratch.join("signoff_table.binpb");

    let theirs = printed(
        Command::new(located(&python)?)
            .arg(format!("--target={target}"))
            .arg(format!("@{python_arguments}"))
            .env("RUNFILES_DIR", &root),
        "table.py",
    )
    .map_err(|why| vec![why])?;
    let ours = printed(
        Command::new(located(&rust)?)
            .arg(format!("--target={target}"))
            .arg(format!("--data={}", data.display()))
            .arg(format!("@{rust_arguments}"))
            .env("RUNFILES_DIR", &root),
        "the crate's binary",
    )
    .map_err(|why| vec![why])?;
    if let Ok(outputs) = std::env::var("TEST_UNDECLARED_OUTPUTS_DIR") {
        let outputs = PathBuf::from(outputs);
        let _ = std::fs::write(outputs.join("table_py.md"), &theirs);
        let _ = std::fs::write(outputs.join("crate.md"), &ours);
    }

    let argv = vec![format!("--target={target}"), format!("@{rust_arguments}")];
    let (_, block) = read_command(&argv, &find).map_err(|why| vec![why])?;
    let composed = compose(&block, &target, &find).map_err(|why| vec![why])?;
    let mut problems = Vec::new();
    match render(&composed.table) {
        Ok(mine) if mine == ours => {}
        Ok(_) => {
            problems.push("the crate's binary printed another table than its crate made".into())
        }
        Err(why) => problems.push(why),
    }
    match std::fs::read(&data).map(|bytes| SignoffTable::decode_from_slice(&bytes)) {
        Ok(Ok(held)) if held == composed.table => {}
        Ok(Ok(_)) => problems.push("the crate's data isn't the table that it made".into()),
        Ok(Err(why)) => problems.push(format!("the crate's data doesn't decode: {why}")),
        Err(why) => problems.push(format!("the crate wrote no data: {why}")),
    }
    problems.extend(consistent(&composed.table));
    let found = compare(&theirs, &ours, &composed.slots);
    println!(
        "parity of {target}: compared {} of {} rows, skipped {} of families not ported yet; \
         compared {} of {} headings",
        found.compared, found.rows, found.skipped, found.headings_compared, found.headings
    );
    problems.extend(found.problems);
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
