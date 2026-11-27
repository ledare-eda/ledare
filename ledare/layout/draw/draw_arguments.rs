//! The drawing program's command line, as ledare/layout/stick/stick_layout.py
//! reads its `draw` step's (proposals/layout_in_rust.md, step 6): the same
//! flags, so that step 7's comparison runs both on one command line, and
//! the same refusals, in its order and its words.
//!
//! `parse` reads the words as Python 3.12's `argparse` read them for
//! `stick_layout`'s parser, as OS strings, each as Python's str of its
//! bytes (`python_text`), so that a word of no UTF-8 reads as it did:
//!
//! - **Each word is what `argparse` took it for** (`word`): a flag, given
//!   as `--flag` or `--flag=value`, whole or abbreviated, a word that
//!   abbreviates more than one refused; an argument, a value or the step,
//!   which is a word that starts with no `-`, `-` alone, a negative number,
//!   a word with a space that names no flag, or any word after `--`; or a
//!   word like a flag that names none, which it keeps until it refuses
//!   them.
//! - **The words are taken in their order**, as its loop took them: the
//!   first argument is the step, refused as it is taken where it's none of
//!   the parser's choices; a flag takes the next word as its value only
//!   where it's an argument; `--subcell-depth`'s value must be an int as
//!   `int()` reads it; the last of a flag given twice stands, but
//!   `--child-cells` and `--callee`, which repeat.
//! - **Then what's missing, then what's unrecognized:** the step and the
//!   flags that every step requires, in the parser's order; then each word
//!   that it took for none of its flags, and each argument after the step.
//! - **Then `run`'s refusals before any file is read.**
//!
//! Its refusals are a usage's, its exit status 2, printed after the
//! parser's usage as `argparse` printed it (`USAGE`, its text at 80
//! columns, as the build runs it); `stick_layout`'s `SystemExit`'s its
//! words, status 1.
//!
//! What it refuses later, a flag that a step requires once it knows which
//! files it writes, the program asks in its order (`required`). A flag of
//! `stick_layout`'s other steps is taken and not read, as `draw` didn't
//! read it.
//!
//! What it refuses where `argparse` took it, which the build never gives:
//! the help, `-h` or `--help` of no value, which `argparse` printed, as
//! `argparse` refused a word that it didn't recognize; and a step other
//! than `draw`, which the Python ran.

use python_text::{int_literal, negative_number, printed, repr};
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;

#[cfg(test)]
#[path = "draw_arguments_tests.rs"]
mod tests;

/// The flags that `stick_layout` requires of every step, in its order.
const REQUIRED: [&str; 9] = [
    "--block",
    "--variant",
    "--pdk",
    "--descriptors",
    "--pdks",
    "--parameters-text",
    "--parameters",
    "--circuit-in",
    "--pdk-descriptor",
];

/// Every flag of `stick_layout`'s parser after its `-h` and `--help`, in
/// the order that it added them, the required first: the order in which
/// `argparse` matched an abbreviation and listed an ambiguous one's flags.
const FLAGS: [&str; 37] = [
    "--block",
    "--variant",
    "--pdk",
    "--descriptors",
    "--pdks",
    "--parameters-text",
    "--parameters",
    "--circuit-in",
    "--pdk-descriptor",
    "--diagram",
    "--pdk-descriptors",
    "--images",
    "--script",
    "--stick-declarations",
    "--stick-expand",
    "--declarations",
    "--statements",
    "--rows",
    "--expanded",
    "--output",
    "--text",
    "--gds",
    "--cells",
    "--drawing",
    "--drawn-circuit",
    "--circuit",
    "--choices",
    "--drawn",
    "--lowered-rows",
    "--child-cells",
    "--subcells",
    "--subcell-cells",
    "--parts",
    "--source",
    "--part",
    "--callee",
    "--subcell-depth",
];

/// The program's own flags, which no `stick_layout` step takes: where it
/// writes what it read, the drawing's state once its rows are placed, once
/// what its lowering drew is applied, and once `finish`'s checks ran, for
/// the tests that hold them to the Python's; and where it writes its
/// failure, each part apart, for a caller in a tool's process
/// (draw_failure.proto). Each given whole alone: no abbreviation matches
/// it, as none matched it in the Python's parser.
const OWN: [&str; 5] = ["--read", "--placed", "--lowered", "--checked", "--failure"];

/// The step's choices, in the parser's order.
const STEPS: [&str; 3] = ["declarations", "expand", "draw"];

/// `stick_layout`'s parser's usage, as `argparse` printed it before each of
/// its refusals: its text at 80 columns, as a program run by the build,
/// whose output is no terminal and whose environment sets no `COLUMNS`,
/// printed it.
pub const USAGE: &str = "\
usage: stick_layout [-h] --block BLOCK --variant VARIANT --pdk PDK
                    --descriptors DESCRIPTORS --pdks PDKS --parameters-text
                    PARAMETERS_TEXT --parameters PARAMETERS --circuit-in
                    CIRCUIT_IN --pdk-descriptor PDK_DESCRIPTOR
                    [--diagram DIAGRAM] [--pdk-descriptors PDK_DESCRIPTORS]
                    [--images IMAGES] [--script SCRIPT]
                    [--stick-declarations STICK_DECLARATIONS]
                    [--stick-expand STICK_EXPAND]
                    [--declarations DECLARATIONS] [--statements STATEMENTS]
                    [--rows ROWS] [--expanded EXPANDED] [--output OUTPUT]
                    [--text TEXT] [--gds GDS] [--cells CELLS]
                    [--drawing DRAWING] [--drawn-circuit DRAWN_CIRCUIT]
                    [--circuit CIRCUIT] [--choices CHOICES] [--drawn DRAWN]
                    [--lowered-rows LOWERED_ROWS] [--child-cells CHILD_CELLS]
                    [--subcells SUBCELLS] [--subcell-cells SUBCELL_CELLS]
                    [--parts PARTS] [--source SOURCE] [--part PART]
                    [--callee CALLEE] [--subcell-depth SUBCELL_DEPTH]
                    {declarations,expand,draw}
";

/// Why the program doesn't draw: `argparse`'s refusal of its command line,
/// its message, which it printed after its usage, exit status 2; the
/// program's own, of a step that it doesn't draw, status 2; or
/// `stick_layout`'s `SystemExit`, its words, status 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    Usage(String),
    Step(String),
    Exit(String),
}

impl Refused {
    /// What the program prints to stderr, as the Python printed it.
    pub fn words(&self) -> String {
        match self {
            Refused::Usage(message) => format!("{USAGE}stick_layout: error: {message}\n"),
            Refused::Step(words) | Refused::Exit(words) => format!("{words}\n"),
        }
    }

    /// The program's exit status.
    pub fn status(&self) -> u8 {
        match self {
            Refused::Usage(_) | Refused::Step(_) => 2,
            Refused::Exit(_) => 1,
        }
    }
}

/// The program's command line, read: its flags, each once, and the
/// repeated ones, in their order, each value as it was given.
#[derive(Clone, Debug, Default)]
pub struct Arguments {
    flags: BTreeMap<&'static str, OsString>,
    child_cells: Vec<OsString>,
    callees: Vec<OsString>,
}

impl Arguments {
    /// The value of `flag`, where it is given.
    pub fn get(&self, flag: &str) -> Option<&OsStr> {
        self.flags.get(flag).map(OsString::as_os_str)
    }

    /// The value of `flag`, written as the Python printed it, empty where
    /// it isn't given.
    pub fn printed(&self, flag: &str) -> String {
        self.get(flag)
            .map(|value| printed(value.as_bytes()))
            .unwrap_or_default()
    }

    /// The values of `flags`, which the step requires, in their order:
    /// refused, as `stick_layout`'s `_required` refused them, naming each
    /// missing.
    pub fn required<'a>(&'a self, flags: &[&str]) -> Result<Vec<&'a OsStr>, Refused> {
        let missing: Vec<&str> = flags
            .iter()
            .copied()
            .filter(|flag| !self.flags.contains_key(*flag))
            .collect();
        if !missing.is_empty() {
            return Err(Refused::Exit(format!(
                "stick_layout draw: give {}",
                missing.join(", ")
            )));
        }
        Ok(flags.iter().filter_map(|flag| self.get(flag)).collect())
    }

    /// The `--child-cells`, in their order.
    pub fn child_cells(&self) -> &[OsString] {
        &self.child_cells
    }

    /// The `--callee`s, in their order.
    pub fn callees(&self) -> &[OsString] {
        &self.callees
    }

    /// Whether a procedural layout's script is drawn, `--script`, not a
    /// diagram.
    pub fn script(&self) -> bool {
        self.flags.contains_key("--script")
    }
}

/// What `argparse` took a word of the command line for.
#[derive(Debug, PartialEq, Eq)]
enum Word<'a> {
    /// An argument: the step, a flag's value, or one that it didn't
    /// recognize.
    Argument,
    /// `--`, after which every word is an argument.
    Dashes,
    /// A flag of the program's, given whole or abbreviated, and its value,
    /// where an equals sign gives it.
    Flag(&'static str, Option<&'a [u8]>),
    /// `-h` or `--help`, given whole or abbreviated: of no value, the help,
    /// which it printed; or of one, which it refused.
    Help(Option<&'a [u8]>),
    /// A word that names more than one flag, as an abbreviation of each,
    /// which it refused as it took it.
    Ambiguous(Vec<&'static str>),
    /// A word like a flag that names none, which it refused as
    /// unrecognized.
    Unknown,
}

/// The flag that `given` names whole, of `stick_layout`'s, the program's
/// own or `-h` and `--help`, `value` its value.
fn whole<'a>(given: &[u8], value: Option<&'a [u8]>) -> Option<Word<'a>> {
    if given == b"-h" || given == b"--help" {
        return Some(Word::Help(value));
    }
    FLAGS
        .iter()
        .chain(OWN.iter())
        .copied()
        .find(|flag| flag.as_bytes() == given)
        .map(|flag| Word::Flag(flag, value))
}

/// What `argparse` took `given` for (`_parse_optional`, and `--`, which its
/// loop took before it).
fn word(given: &[u8]) -> Word<'_> {
    if given.first() != Some(&b'-') {
        return Word::Argument;
    }
    if given == b"--" {
        return Word::Dashes;
    }
    if let Some(found) = whole(given, None) {
        return found;
    }
    if given.len() == 1 {
        return Word::Argument;
    }
    let equals = given.iter().position(|&byte| byte == b'=');
    let prefix = &given[..equals.unwrap_or(given.len())];
    let value = equals.map(|at| &given[at + 1..]);
    if value.is_some()
        && let Some(found) = whole(prefix, value)
    {
        return found;
    }
    // An abbreviation (`_get_option_tuples`): of `--x`, each flag that
    // starts with what comes before an equals sign; of `-x`, `-h` with its
    // value joined to it, then each flag that starts with what comes before
    // an equals sign, which `-` alone, of `-=...`, is every one.
    let flags = ["-h", "--help"].into_iter().chain(FLAGS);
    let matched: Vec<&'static str> = if given[1] == b'-' {
        flags
            .filter(|flag| flag.as_bytes().starts_with(prefix))
            .collect()
    } else {
        flags
            .filter(|flag| flag.as_bytes() == &given[..2] || flag.as_bytes().starts_with(prefix))
            .collect()
    };
    match matched.as_slice() {
        [] if negative_number(given) || given.contains(&b' ') => Word::Argument,
        [] => Word::Unknown,
        // `-h` and what follows it, which it took as more flags of one dash
        // where it starts with none, and else as the help's value.
        ["-h"] => {
            let rest = &given[2..];
            Word::Help(rest.starts_with(b"-").then_some(rest))
        }
        ["--help"] => Word::Help(value),
        [flag] => Word::Flag(flag, value),
        _ => Word::Ambiguous(matched.clone()),
    }
}

/// The step `given`, refused where it is none of the choices.
fn step_of(given: &[u8]) -> Result<&[u8], Refused> {
    if STEPS.iter().any(|choice| choice.as_bytes() == given) {
        return Ok(given);
    }
    Err(Refused::Usage(format!(
        "argument step: invalid choice: {} (choose from {})",
        repr(given),
        STEPS.join(", ")
    )))
}

/// The command line `argv`, the program's name left out, read as
/// `stick_layout`'s parser and its `run` read a `draw` step's, before any
/// file is read.
pub fn parse(argv: &[OsString]) -> Result<Arguments, Refused> {
    let words: Vec<&[u8]> = argv.iter().map(|word| word.as_bytes()).collect();
    let mut found = Arguments::default();
    let mut step: Option<&[u8]> = None;
    let mut unrecognized: Vec<&[u8]> = Vec::new();
    let mut at = 0;
    while let Some(&given) = words.get(at) {
        at += 1;
        let (flag, value) = match word(given) {
            Word::Argument if step.is_none() => {
                // The step, refused as it is taken where it is none of the
                // choices.
                step = Some(step_of(given)?);
                continue;
            }
            Word::Argument | Word::Unknown => {
                unrecognized.push(given);
                continue;
            }
            Word::Dashes => {
                // Every word after it an argument: the next the step, where
                // none is yet, the `--` dropped; else each unrecognized, the
                // `--` too.
                let rest = &words[at..];
                match (step, rest.split_first()) {
                    (None, Some((&first, more))) => {
                        step = Some(step_of(first)?);
                        unrecognized.extend(more);
                    }
                    _ => {
                        unrecognized.push(given);
                        unrecognized.extend(rest);
                    }
                }
                break;
            }
            Word::Help(Some(value)) => {
                return Err(Refused::Usage(format!(
                    "argument -h/--help: ignored explicit argument {}",
                    repr(value)
                )));
            }
            Word::Help(None) => {
                // The help, which the program doesn't print.
                return Err(Refused::Usage(format!(
                    "unrecognized arguments: {}",
                    printed(given)
                )));
            }
            Word::Ambiguous(flags) => {
                return Err(Refused::Usage(format!(
                    "ambiguous option: {} could match {}",
                    printed(given),
                    flags.join(", ")
                )));
            }
            Word::Flag(flag, Some(value)) => (flag, value),
            Word::Flag(flag, None) => match words.get(at) {
                Some(&next) if word(next) == Word::Argument => {
                    at += 1;
                    (flag, next)
                }
                _ => {
                    return Err(Refused::Usage(format!(
                        "argument {flag}: expected one argument"
                    )));
                }
            },
        };
        if flag == "--subcell-depth" && !int_literal(value) {
            return Err(Refused::Usage(format!(
                "argument --subcell-depth: invalid int value: {}",
                repr(value)
            )));
        }
        let value = OsStr::from_bytes(value).to_os_string();
        match flag {
            "--child-cells" => found.child_cells.push(value),
            "--callee" => found.callees.push(value),
            _ => {
                found.flags.insert(flag, value);
            }
        }
    }
    let mut missing: Vec<&str> = Vec::new();
    if step.is_none() {
        missing.push("step");
    }
    missing.extend(
        REQUIRED
            .iter()
            .copied()
            .filter(|flag| !found.flags.contains_key(flag)),
    );
    if !missing.is_empty() {
        return Err(Refused::Usage(format!(
            "the following arguments are required: {}",
            missing.join(", ")
        )));
    }
    if !unrecognized.is_empty() {
        let words: Vec<String> = unrecognized.iter().map(|word| printed(word)).collect();
        return Err(Refused::Usage(format!(
            "unrecognized arguments: {}",
            words.join(" ")
        )));
    }
    if let Some(other) = step.filter(|step| *step != b"draw") {
        return Err(Refused::Step(format!(
            "draw: the program draws a layout, stick_layout's `draw` step, not `{}`",
            printed(other)
        )));
    }
    // `run`'s refusals, before any file is read.
    if found.flags.contains_key("--part") && found.flags.contains_key("--subcells") {
        return Err(Refused::Exit(
            "stick_layout draw: --part and --subcells: a drawing is a subcell's or the block's \
             own layout's, a subcell's callees given a --callee each"
                .to_string(),
        ));
    }
    if !found.callees.is_empty() && !found.flags.contains_key("--part") {
        return Err(Refused::Exit(
            "stick_layout draw: --callee without --part: a callee is given to the subcell that \
             calls it"
                .to_string(),
        ));
    }
    if found.script() && found.flags.contains_key("--choices") {
        return Err(Refused::Exit(
            "stick_layout draw: the choices are a stick diagram's, in its names: give no \
             --choices with --script"
                .to_string(),
        ));
    }
    Ok(found)
}

/// Refuses the block's own files of a subcell's drawing (`--part`), which
/// writes its cells and its Drawing alone, in `_written_alone`'s words.
pub fn written_alone(arguments: &Arguments) -> Result<(), Refused> {
    let written: Vec<String> = ["gds", "drawn-circuit", "circuit"]
        .iter()
        .filter(|file| arguments.flags.contains_key(format!("--{file}").as_str()))
        .map(|file| format!("--{file}"))
        .collect();
    if written.is_empty() {
        return Ok(());
    }
    Err(Refused::Exit(format!(
        "stick_layout draw: a subcell's drawing writes its cells and its Drawing alone, as its \
         placer's file holds it: give no {} with --part",
        written.join(", ")
    )))
}
