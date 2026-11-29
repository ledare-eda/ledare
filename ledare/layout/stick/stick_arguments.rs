// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `stick_layout`'s command line, parsed on `lexopt` for the programs that
//! run its steps (proposals/done/layout_in_rust.md, steps 6, 8c, and 19c-4): the
//! drawing program (`ledare/layout/draw/draw_arguments.rs`, `draw`) and
//! `stick_steps` (`stick_steps.rs`, `declarations` and `expand`).
//!
//! As a native Rust command-line parser (decisions/layout_library.md,
//! "The Rust programs behave as Rust programs: ..."):
//!
//! - **Strict `--flag=value` only:** every flag takes its value attached after
//!   `=` (`lexopt::Parser::optional_value`); space-separated `--flag value`,
//!   bare `--flag`, `--`, short options (including `-h`), `--help`, and
//!   abbreviations are all refused with exit status 2.
//! - **Every occurrence validated:** repeated non-limit flags keep the last
//!   value, `--child-cells` and `--callee` keep every value in order, every
//!   `--subcell-depth` occurrence is parsed as a standard signed ASCII `i64` as
//!   it is read (no Unicode `Nd` digits, PEP 515 `_`, whitespace, or
//!   4300-digit cap; out-of-range values refused), and every occurrence of the
//!   data flags (`--block`, `--variant`, `--pdk`, `--pdks`) is checked for
//!   valid UTF-8 as it is read so a later valid value cannot mask an earlier
//!   invalid one and lossy decoding never reaches serialized outputs. Every
//!   flag's values are retained (`Arguments::all`) so callers such as
//!   `draw_arguments` can validate every occurrence of their own flags and
//!   reject duplicates.
//! - **Exact `OsString` values, lossy U+FFFD diagnostics:** path option values
//!   stay raw `OsString`s for direct file opens; refusal messages use native
//!   Rust wording (not CPython `argparse`'s) and format non-UTF-8 bytes with
//!   lossy U+FFFD (`to_string_lossy`) rather than CPython surrogate escapes.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::num::IntErrorKind;

#[cfg(test)]
#[path = "stick_arguments_tests.rs"]
mod tests;

/// The flags that `stick_layout` requires of every step, in order.
pub const REQUIRED: [&str; 9] = [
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

/// Every flag shared across `stick_layout`'s steps, the required ones first.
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

/// The step's valid choices.
const STEPS: [&str; 3] = ["declarations", "expand", "draw"];

/// Data flags (labels and names serialized into outputs, never file paths)
/// whose every occurrence must be valid UTF-8.
const UTF8_DATA: [&str; 4] = ["--block", "--variant", "--pdk", "--pdks"];

/// Usage printed before each command-line refusal.
pub const USAGE: &str = "\
usage: stick_layout --block=BLOCK --variant=VARIANT --pdk=PDK
                    --descriptors=DESCRIPTORS --pdks=PDKS
                    --parameters-text=PARAMETERS_TEXT --parameters=PARAMETERS
                    --circuit-in=CIRCUIT_IN --pdk-descriptor=PDK_DESCRIPTOR
                    [--diagram=DIAGRAM] [--pdk-descriptors=PDK_DESCRIPTORS]
                    [--images=IMAGES] [--script=SCRIPT]
                    [--stick-declarations=STICK_DECLARATIONS]
                    [--stick-expand=STICK_EXPAND]
                    [--declarations=DECLARATIONS] [--statements=STATEMENTS]
                    [--rows=ROWS] [--expanded=EXPANDED] [--output=OUTPUT]
                    [--text=TEXT] [--gds=GDS] [--cells=CELLS]
                    [--drawing=DRAWING] [--drawn-circuit=DRAWN_CIRCUIT]
                    [--circuit=CIRCUIT] [--choices=CHOICES] [--drawn=DRAWN]
                    [--lowered-rows=LOWERED_ROWS] [--child-cells=CHILD_CELLS]
                    [--subcells=SUBCELLS] [--subcell-cells=SUBCELL_CELLS]
                    [--parts=PARTS] [--source=SOURCE] [--part=PART]
                    [--callee=CALLEE] [--subcell-depth=SUBCELL_DEPTH]
                    {declarations,expand,draw}
";

/// Why a program doesn't run a step: a command-line usage refusal (exit status
/// 2, printed after `USAGE`), a step this program doesn't run (exit status 2),
/// or a step-level refusal before/during execution (exit status 1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    Usage(String),
    Step(String),
    Exit(String),
}

impl Refused {
    /// What the program prints to stderr.
    pub fn words(&self) -> String {
        match self {
            Refused::Usage(message) => {
                let clean = message.replace('\n', "\\n").replace('\r', "\\r");
                format!("{USAGE}stick_layout: error: {clean}\n")
            }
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

/// The parsed command line: its step, every flag's values in order (keeping
/// raw `OsString` bytes), and the parsed `--subcell-depth`.
#[derive(Clone, Debug, Default)]
pub struct Arguments {
    step: &'static str,
    flags: BTreeMap<&'static str, Vec<OsString>>,
    subcell_depth: Option<i64>,
}

impl Arguments {
    /// The step, one of `STEPS`.
    pub fn step(&self) -> &str {
        self.step
    }

    /// The last value given for `flag`, where given.
    pub fn get(&self, flag: &str) -> Option<&OsStr> {
        self.flags
            .get(flag)
            .and_then(|values| values.last())
            .map(OsString::as_os_str)
    }

    /// Every value given for `flag`, in command-line order.
    pub fn all(&self, flag: &str) -> &[OsString] {
        self.flags.get(flag).map(Vec::as_slice).unwrap_or(&[])
    }

    /// The last value given for `flag`, decoded lossily with U+FFFD for
    /// diagnostic messages only, empty where omitted.
    pub fn printed(&self, flag: &str) -> String {
        self.get(flag)
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// The last value given for `flag`, where given and valid UTF-8.
    pub fn utf8(&self, flag: &str) -> Option<&str> {
        self.get(flag).and_then(OsStr::to_str)
    }

    /// The parsed `--subcell-depth` value (1 when omitted).
    pub fn subcell_depth(&self) -> i64 {
        self.subcell_depth.unwrap_or(1)
    }

    /// The values of `flags`, which the step requires, in order: refused
    /// naming the step and every missing flag.
    pub fn required<'a>(&'a self, flags: &[&str]) -> Result<Vec<&'a OsStr>, Refused> {
        let missing: Vec<&str> = flags
            .iter()
            .copied()
            .filter(|flag| !self.flags.contains_key(*flag))
            .collect();
        if !missing.is_empty() {
            return Err(Refused::Exit(format!(
                "stick_layout {}: give {}",
                self.step,
                missing.join(", ")
            )));
        }
        Ok(flags.iter().filter_map(|flag| self.get(flag)).collect())
    }

    /// The `--child-cells` values, in command-line order.
    pub fn child_cells(&self) -> &[OsString] {
        self.all("--child-cells")
    }

    /// The `--callee` values, in command-line order.
    pub fn callees(&self) -> &[OsString] {
        self.all("--callee")
    }

    /// Whether a procedural layout's script is given (`--script`), not a
    /// diagram.
    pub fn script(&self) -> bool {
        self.flags.contains_key("--script")
    }
}

/// Looks up `name` (without leading `--`) among `FLAGS` and the caller's own
/// flags `own`, requiring an exact full-name match.
fn lookup(name: &str, own: &[&'static str]) -> Option<&'static str> {
    FLAGS
        .iter()
        .chain(own.iter())
        .copied()
        .find(|flag| flag.strip_prefix("--") == Some(name))
}

/// Validates the positional `step` argument against `STEPS`.
fn step_of(given: &OsStr) -> Result<&'static str, Refused> {
    if let Some(text) = given.to_str()
        && let Some(&choice) = STEPS.iter().find(|&&choice| choice == text)
    {
        return Ok(choice);
    }
    Err(Refused::Usage(format!(
        "unknown step {:?}: expected {}",
        given.to_string_lossy(),
        STEPS.join(", ")
    )))
}

/// Parses `--subcell-depth` as a standard signed ASCII `i64`: no Unicode `Nd`
/// digits, PEP 515 `_`, whitespace, or 4300-digit cap; refuses non-UTF-8 and
/// out-of-range values.
fn parse_subcell_depth(given: &OsStr) -> Result<i64, String> {
    let Some(text) = given.to_str() else {
        return Err(format!(
            "invalid --subcell-depth {:?}: not UTF-8",
            given.to_string_lossy()
        ));
    };
    text.parse::<i64>().map_err(|error| match error.kind() {
        IntErrorKind::PosOverflow | IntErrorKind::NegOverflow => {
            format!("--subcell-depth {text:?} is out of range")
        }
        _ => format!("invalid --subcell-depth {text:?}: {error}"),
    })
}

fn next_is_double_dash(parser: &mut lexopt::Parser) -> bool {
    parser
        .try_raw_args()
        .and_then(|raw| raw.peek().map(|arg| arg == "--"))
        .unwrap_or(false)
}

/// Parses `argv` (program name excluded) using `lexopt`, accepting `FLAGS` and
/// the program's own flags `own` strictly as `--flag=value`.
pub fn parse(argv: &[OsString], own: &[&'static str]) -> Result<Arguments, Refused> {
    let mut parser = lexopt::Parser::from_args(argv);
    let mut found = Arguments::default();
    let mut step: Option<&'static str> = None;

    loop {
        if next_is_double_dash(&mut parser) {
            return Err(Refused::Usage("unexpected argument \"--\"".to_string()));
        }
        let Some(arg) = parser
            .next()
            .map_err(|error| Refused::Usage(error.to_string()))?
        else {
            break;
        };
        match arg {
            lexopt::Arg::Long(name) => {
                let Some(flag) = lookup(name, own) else {
                    return Err(Refused::Usage(format!(
                        "unexpected option {:?}",
                        format!("--{name}")
                    )));
                };
                let Some(value) = parser.optional_value() else {
                    return Err(Refused::Usage(format!("{flag} requires {flag}=<value>")));
                };
                if UTF8_DATA.contains(&flag) && value.to_str().is_none() {
                    return Err(Refused::Usage(format!("{flag} value is not UTF-8")));
                }
                if flag == "--subcell-depth" {
                    let depth = parse_subcell_depth(&value).map_err(Refused::Usage)?;
                    found.subcell_depth = Some(depth);
                }
                found.flags.entry(flag).or_default().push(value);
            }
            lexopt::Arg::Short(ch) => {
                return Err(Refused::Usage(format!(
                    "unexpected option {:?}",
                    format!("-{ch}")
                )));
            }
            lexopt::Arg::Value(value) => {
                if step.is_none() {
                    step = Some(step_of(&value)?);
                } else {
                    return Err(Refused::Usage(format!(
                        "unexpected argument {:?}",
                        value.to_string_lossy()
                    )));
                }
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
        return Err(Refused::Usage(format!("missing {}", missing.join(", "))));
    }
    found.step = step.unwrap_or_default();
    Ok(found)
}
