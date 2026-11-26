//! The drawing program (proposals/layout_in_rust.md, step 6): what
//! ledare/layout/stick/stick_layout.py's `draw` step does, for a diagram and
//! for a script, a block and a subcell, on the same command line, written
//! beside the Python and called by nothing but its tests until step 7's
//! comparison swaps them.
//!
//! So far it reads: its command line, refused as `stick_layout`'s parser
//! and its `run` refused it (`draw_arguments`), then each input, in the
//! Python's order and words (`draw_inputs`), the children's cells as trees
//! (`cell_tree`) kept as `ChildCells` kept them (`child_cells`). It draws
//! nothing yet. `--read=<path>` writes what it read (read.proto), which
//! draw_test.py holds to the Python's reading of the same command line.
//!
//! A failure is printed as `stick_layout` printed it, exit status 1: a
//! `SystemExit`'s words alone; a ValueError or a LayoutError after the
//! banner that names the block, its PDK and what it can't be drawn from;
//! and an error that the Python didn't catch, which ended it in a
//! traceback, as the input that failed, the error's class and its words.
//! A command line that `argparse` refused exits 2, after its usage.
//!
//! The command line is read as OS strings, each as Python's str of its
//! bytes, and each word printed as Python printed it to stderr, a byte of
//! no UTF-8 as its lone surrogate (`python_text`).

use buffa::Message;
use draw_arguments::Arguments;
use draw_inputs::{Failure, Inputs, Source, diagram_of};
use python_text::printed_os;
use read_rust_proto::ledare::draw::{Read, read};
use std::ffi::OsString;
use std::io::Write;
use std::process::ExitCode;

/// `words` written to stderr, as they are.
fn eprint(words: &str) {
    let _ = std::io::stderr().write_all(words.as_bytes());
}

fn main() -> ExitCode {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    let arguments = match draw_arguments::parse(&argv) {
        Ok(arguments) => arguments,
        Err(refused) => {
            eprint(&refused.words());
            return ExitCode::from(refused.status());
        }
    };
    match draw_inputs::read(&arguments) {
        Ok(inputs) => {
            if let Some(path) = arguments.get("--read")
                && let Err(error) =
                    std::fs::write(path, read_of(&arguments, &inputs).encode_to_vec())
            {
                eprintln!("draw: {}: {error}", printed_os(path));
                return ExitCode::from(1);
            }
            ExitCode::SUCCESS
        }
        Err(Failure::Exit(words)) => {
            eprintln!("{words}");
            ExitCode::from(1)
        }
        Err(Failure::Refused(words)) => {
            eprintln!("{}", banner(&arguments, &words));
            ExitCode::from(1)
        }
        Err(Failure::Unread(words)) => {
            eprintln!("draw: {words}");
            ExitCode::from(1)
        }
    }
}

/// `stick_layout`'s `main`'s words for a refusal, `words`: the block, its
/// PDK, and what it can't be drawn from, its subcell, its own layout apart
/// from its subcells, or its diagram's or script's file, which it named
/// again as `run` had read them.
fn banner(arguments: &Arguments, words: &str) -> String {
    let script = arguments.script();
    let kind = if script {
        "procedural layout"
    } else {
        "stick diagram"
    };
    let part = arguments.get("--part").and_then(|path| {
        let bytes = std::fs::read(python_text::path(path)).ok()?;
        part_rust_proto::ledare::stick::Part::decode_from_slice(&bytes).ok()
    });
    let source = if script {
        Source::Script(python_text::path(arguments.get("--script").unwrap_or_default()).into())
    } else {
        let given = arguments.get("--diagram").unwrap_or_default();
        Source::Diagram(diagram_of(given).unwrap_or_else(|_| python_text::path(given).into()))
    };
    let file = source.name();
    let what = match part {
        Some(part) => format!("its {kind}'s subcell {}", part.name),
        None if file == "layout" => format!("its {kind}'s own layout, apart from its subcells"),
        None => format!("its {kind}, {file}"),
    };
    format!(
        "The layout of {} on {} can't be drawn from {what} (step draw): nothing that reads the \
         layout can be built until it can.\n{words}",
        arguments.printed("--block"),
        arguments.printed("--pdk"),
    )
}

/// What the step read, as read.proto holds it.
fn read_of(arguments: &Arguments, inputs: &Inputs) -> Read {
    Read {
        block: arguments.printed("--block"),
        pdk: arguments.printed("--pdk"),
        variant: arguments.printed("--variant"),
        script: matches!(inputs.source, Source::Script(_)),
        source: inputs.source.name(),
        part: inputs
            .part
            .as_ref()
            .map(|part| part.name.clone())
            .unwrap_or_default(),
        parameters: inputs.message.clone(),
        top: inputs.package.top.clone(),
        children: inputs
            .children
            .iter()
            .map(|child| read::Child {
                source: child.source(),
                top: child.top().to_string(),
                pdk: child.pdk().to_string(),
                ..Default::default()
            })
            .collect(),
        subcells: inputs
            .subcells
            .iter()
            .map(|subcell| read::Subcell {
                part: subcell
                    .part
                    .as_option()
                    .map(|part| part.name.clone())
                    .unwrap_or_default(),
                top: subcell
                    .cells
                    .as_option()
                    .map(|cells| cells.top.clone())
                    .unwrap_or_default(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}
