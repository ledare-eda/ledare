//! Command-line parser for the layout-check tests' programs (`reading` and
//! `answers_reading`; proposals/layout_in_rust.md, step 19d-1), built on
//! `lexopt` (not derived from CPython's `argparse.py`).
//!
//! Each program takes a subcommand followed by exact `--option=value` flags
//! (stored or appended). Argument files (`@<rlocation>`, one argument per
//! line) are expanded by `program::command_line` before parsing. `-h` and
//! `--help` are refused with the parser's single-line usage and exit status 2.
//! CPython `argparse` quirks (prefix abbreviations, `--flag value`, `--`,
//! chained short flags, Unicode `-١` negative-number matching, and `COLUMNS` /
//! terminal-width wrapping) are not reproduced (decisions/layout_library.md,
//! "The Rust programs behave as Rust programs: ...").

use std::collections::BTreeMap;

use lexopt::Arg;

#[cfg(test)]
#[path = "command_tests.rs"]
mod tests;

/// How an option keeps its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// `-h`, `--help`, of no value.
    Help,
    /// A single value, last given wins.
    Store,
    /// Repeated values in the order given.
    Append,
}

/// An option of a subcommand parser: its exact names, kind, and whether it is
/// required.
#[derive(Clone, Debug)]
pub struct Option_ {
    names: Vec<&'static str>,
    kind: Kind,
    required: bool,
}

impl Option_ {
    /// A stored option (`--name=value`), required or optional.
    pub fn stored(name: &'static str, required: bool) -> Option_ {
        Option_ {
            names: vec![name],
            kind: Kind::Store,
            required,
        }
    }

    /// An appended option (`--name=value`, repeatable in order).
    pub fn appended(name: &'static str) -> Option_ {
        Option_ {
            names: vec![name],
            kind: Kind::Append,
            required: false,
        }
    }

    /// `-h`, `--help`, refused with usage and exit status 2.
    pub fn help() -> Option_ {
        Option_ {
            names: vec!["-h", "--help"],
            kind: Kind::Help,
            required: false,
        }
    }

    /// Uppercase value placeholder for usage lines.
    fn metavar(&self) -> String {
        self.names[0]
            .trim_start_matches('-')
            .replace('-', "_")
            .to_uppercase()
    }

    /// Token for a single-line usage summary.
    fn usage_token(&self) -> String {
        match (self.kind, self.required) {
            (Kind::Help, _) => format!("[{}]", self.names[0]),
            (_, true) => format!("{}={}", self.names[0], self.metavar()),
            (_, false) => format!("[{}={}]", self.names[0], self.metavar()),
        }
    }
}

/// `reading`'s commands, in declaration order.
pub const COMMANDS: [&str; 12] = [
    "lvs",
    "symmetry",
    "matching",
    "electromigration",
    "voltages",
    "resistor_currents",
    "preferred_resistor_currents",
    "high_voltage_wells",
    "poly_currents",
    "narrow_poly",
    "hot_carriers",
    "diode_bias",
];

/// A program's subcommands and each subcommand's option table.
#[derive(Clone, Copy)]
pub struct Program {
    pub commands: &'static [&'static str],
    pub options: fn(&str) -> Vec<Option_>,
}

/// `reading`'s parser table.
pub const READING: Program = Program {
    commands: &COMMANDS,
    options,
};

/// The options of `command` in `reading`.
fn options(command: &str) -> Vec<Option_> {
    let store = |name: &'static str| Option_::stored(name, true);
    let append = Option_::appended;
    let taking = || {
        vec![
            append("--declined-estimate"),
            append("--estimate-override"),
            append("--estimate-figure"),
        ]
    };
    let mut found = vec![Option_::help(), store("--report")];
    match command {
        "lvs" => found.push(store("--netgen_report")),
        "symmetry" => found.push(append("--listed")),
        "matching" => {
            found.push(append("--listed"));
            found.extend(taking());
        }
        "electromigration" => {
            found.extend(taking());
            found.extend([
                store("--block"),
                append("--listed"),
                append("--listed-child"),
            ]);
        }
        "voltages" => {
            found.extend(taking());
            found.extend([
                store("--block"),
                append("--listed"),
                append("--transient-figure"),
            ]);
        }
        "resistor_currents" | "preferred_resistor_currents" | "high_voltage_wells" => {
            found.extend([store("--block"), append("--listed")]);
        }
        _ => {
            found.extend(taking());
            found.extend([store("--block"), append("--listed")]);
        }
    }
    found
}

/// Parsed command line: the chosen subcommand and each option's values in
/// order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Arguments {
    pub command: String,
    values: BTreeMap<&'static str, Vec<String>>,
}

impl Arguments {
    /// The last value given for a stored option, or `""` if omitted.
    pub fn one(&self, name: &str) -> &str {
        self.values
            .get(name)
            .and_then(|values| values.last())
            .map_or("", String::as_str)
    }

    /// All values given for an appended option, in order.
    pub fn all(&self, name: &str) -> Vec<&str> {
        self.values
            .get(name)
            .map(|values| values.iter().map(String::as_str).collect())
            .unwrap_or_default()
    }
}

/// Why a command line was refused: a usage error or `-h`/`--help` (both exit
/// with status 2 after printing usage).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    Usage { usage: String, words: String },
    Help { usage: String, prog: String },
}

impl Refused {
    /// Diagnostic printed to stderr: usage line followed by `<prog>: error: ...`.
    pub fn printed(&self) -> String {
        match self {
            Refused::Usage { usage, words } => format!("{usage}{words}\n"),
            Refused::Help { usage, prog } => format!(
                "{usage}{prog}: error: -h prints no help in this program: its usage is above\n"
            ),
        }
    }
}

fn main_usage(prog: &str, commands: &[&str]) -> String {
    format!("usage: {prog} [-h] {{{}}} ...\n", commands.join(","))
}

fn sub_usage(prog: &str, command: &str, options: &[Option_]) -> String {
    let tokens: Vec<String> = options.iter().map(Option_::usage_token).collect();
    if tokens.is_empty() {
        format!("usage: {prog} {command}\n")
    } else {
        format!("usage: {prog} {command} {}\n", tokens.join(" "))
    }
}

fn next_is_double_dash(parser: &mut lexopt::Parser) -> bool {
    parser
        .try_raw_args()
        .and_then(|raw| raw.peek().map(|arg| arg == "--"))
        .unwrap_or(false)
}

/// Parses `arguments` (after `@<file>` expansion) for `prog` and `program`
/// using `lexopt`: first the subcommand, then exact `--option=value` flags.
pub fn parse(prog: &str, program: Program, arguments: &[String]) -> Result<Arguments, Refused> {
    let usage = main_usage(prog, program.commands);
    let main_error = |message: String| Refused::Usage {
        usage: usage.clone(),
        words: format!("{prog}: error: {message}"),
    };

    let mut parser = lexopt::Parser::from_args(arguments);
    if next_is_double_dash(&mut parser) {
        return Err(main_error("unexpected argument \"--\"".to_string()));
    }
    let command = match parser.next() {
        Ok(None) => {
            return Err(main_error(format!(
                "missing command: expected {}",
                program.commands.join(", ")
            )));
        }
        Ok(Some(Arg::Short('h'))) | Ok(Some(Arg::Long("help"))) => {
            if parser.optional_value().is_some() {
                return Err(main_error("-h/--help does not take a value".to_string()));
            }
            return Err(Refused::Help {
                usage,
                prog: prog.to_string(),
            });
        }
        Ok(Some(Arg::Long(flag))) => {
            return Err(main_error(format!(
                "unexpected option {:?}",
                format!("--{flag}")
            )));
        }
        Ok(Some(Arg::Short(ch))) => {
            return Err(main_error(format!(
                "unexpected option {:?}",
                format!("-{ch}")
            )));
        }
        Ok(Some(Arg::Value(raw))) => {
            let text = raw.to_string_lossy().into_owned();
            if !program.commands.contains(&text.as_str()) {
                return Err(main_error(format!(
                    "unknown command {text:?}: expected {}",
                    program.commands.join(", ")
                )));
            }
            text
        }
        Err(error) => {
            return Err(main_error(
                error.to_string().replace('\n', "\\n").replace('\r', "\\r"),
            ));
        }
    };

    let sub_prog = format!("{prog} {command}");
    let options = (program.options)(&command);
    let sub = sub_usage(prog, &command, &options);
    let sub_error = |message: String| Refused::Usage {
        usage: sub.clone(),
        words: format!("{sub_prog}: error: {message}"),
    };

    let has_help = options.iter().any(|o| o.kind == Kind::Help);
    let mut seen = vec![false; options.len()];
    let mut values: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
    loop {
        if next_is_double_dash(&mut parser) {
            return Err(sub_error("unexpected argument \"--\"".to_string()));
        }
        match parser.next() {
            Ok(None) => break,
            Ok(Some(Arg::Short('h'))) | Ok(Some(Arg::Long("help"))) if has_help => {
                if parser.optional_value().is_some() {
                    return Err(sub_error("-h/--help does not take a value".to_string()));
                }
                return Err(Refused::Help {
                    usage: sub,
                    prog: sub_prog,
                });
            }
            Ok(Some(Arg::Long(long_name))) => {
                let flag = format!("--{long_name}");
                let Some(index) = options
                    .iter()
                    .position(|o| o.kind != Kind::Help && o.names.contains(&flag.as_str()))
                else {
                    return Err(sub_error(format!("unexpected option {flag:?}")));
                };
                let Some(raw_value) = parser.optional_value() else {
                    return Err(sub_error(format!("{flag} requires {flag}=<value>")));
                };
                let value = raw_value.to_string_lossy().into_owned();
                seen[index] = true;
                match options[index].kind {
                    Kind::Store => {
                        values.insert(options[index].names[0], vec![value]);
                    }
                    Kind::Append => {
                        values
                            .entry(options[index].names[0])
                            .or_default()
                            .push(value);
                    }
                    Kind::Help => unreachable!("help options handled above"),
                }
            }
            Ok(Some(Arg::Short(ch))) => {
                return Err(sub_error(format!(
                    "unexpected option {:?}",
                    format!("-{ch}")
                )));
            }
            Ok(Some(Arg::Value(raw))) => {
                return Err(sub_error(format!(
                    "unexpected argument {:?}",
                    raw.to_string_lossy()
                )));
            }
            Err(error) => {
                return Err(sub_error(
                    error.to_string().replace('\n', "\\n").replace('\r', "\\r"),
                ));
            }
        }
    }

    let missing: Vec<&str> = options
        .iter()
        .zip(seen)
        .filter(|(option, was_seen)| option.required && !*was_seen)
        .map(|(option, _)| option.names[0])
        .collect();
    if !missing.is_empty() {
        return Err(sub_error(format!("missing {}", missing.join(", "))));
    }

    Ok(Arguments { command, values })
}

/// Formats a main-parser refusal for pre-parse errors (e.g. `@` argument-file
/// errors and non-UTF-8 arguments).
pub fn refused(prog: &str, program: Program, words: String) -> Refused {
    Refused::Usage {
        usage: main_usage(prog, program.commands),
        words: format!(
            "{prog}: error: {}",
            words.replace('\n', "\\n").replace('\r', "\\r")
        ),
    }
}
