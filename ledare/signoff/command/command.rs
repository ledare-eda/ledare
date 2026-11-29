// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sign-off programs' command lines, the crate `signoff_command`, on
//! `lexopt` (proposals/done/layout_in_rust.md, steps 19d-1 and 19e): a program's
//! subcommand, where it has any, then its options, each exactly
//! `--option=value`, stored or appended, or a flag that takes no value.
//!
//! A value is a text, which must be UTF-8, or a path, any bytes, as the
//! system gives it (`Option_::path`). What a program refuses it writes in
//! two lines, its usage and `<prog>: error: <why>`, and exits 2; a refused
//! token is quoted with `{:?}`, of its bytes lossily where they aren't
//! UTF-8, so that the refusal stays two lines. `-h` and `--help` are
//! refused, offered (the usage on stdout, exit 0), or no option at all, as
//! the program's `Style` says, and so is a stored option given twice: its
//! last value, or refused. CPython `argparse`'s readings (prefix
//! abbreviations, `--option value`, `--`, chained short options, its
//! negative numbers and `COLUMNS` wrapping) are refused or not reproduced
//! (decisions/layout_library.md, "The Rust programs behave as Rust
//! programs: ...").

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};

use lexopt::Arg;

#[cfg(test)]
#[path = "command_tests.rs"]
mod tests;

/// How an option keeps its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// `-h`, `--help`, of no value.
    Help,
    /// A single value.
    Store,
    /// Repeated values in the order given.
    Append,
    /// Given or not, of no value.
    Flag,
}

/// What an option's value may hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Value {
    /// UTF-8, refused otherwise.
    Text,
    /// Any bytes, as the system gives them.
    Path,
}

/// How the options of a group go together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Relation {
    /// Exactly one of them given: `(--a=A | --b=B)`.
    OneOf,
    /// All of them given, or none: `[--a=A --b=B]`.
    Together,
    /// Of a `Together` group, an optional member given only with the
    /// others, which aren't given without it: `[--a=A --b=B [--c]]`.
    Within,
}

/// An option of a parser: its exact names, kind, whether it is required,
/// what its value holds, its value's name in the usage, and the group of
/// options that it goes with, where it is one's.
#[derive(Clone, Debug)]
pub struct Option_ {
    names: Vec<&'static str>,
    kind: Kind,
    required: bool,
    value: Value,
    metavar: Option<&'static str>,
    group: Option<(Relation, &'static str)>,
    nonempty: bool,
}

impl Option_ {
    /// A stored option (`--name=value`) of a text, required or optional.
    pub fn stored(name: &'static str, required: bool) -> Option_ {
        Option_ {
            names: vec![name],
            kind: Kind::Store,
            required,
            value: Value::Text,
            metavar: None,
            group: None,
            nonempty: false,
        }
    }

    /// An appended option (`--name=value`, repeatable in order) of a text.
    pub fn appended(name: &'static str) -> Option_ {
        Option_ {
            names: vec![name],
            kind: Kind::Append,
            required: false,
            value: Value::Text,
            metavar: None,
            group: None,
            nonempty: false,
        }
    }

    /// A flag (`--name`), which takes no value.
    pub fn flag(name: &'static str) -> Option_ {
        Option_ {
            names: vec![name],
            kind: Kind::Flag,
            required: false,
            value: Value::Text,
            metavar: None,
            group: None,
            nonempty: false,
        }
    }

    /// `-h`, `--help`, refused or offered as the program's `Style` says.
    pub fn help() -> Option_ {
        Option_ {
            names: vec!["-h", "--help"],
            kind: Kind::Help,
            required: false,
            value: Value::Text,
            metavar: None,
            group: None,
            nonempty: false,
        }
    }

    /// This option, its value a path: any bytes, as the system gives them.
    pub fn path(mut self) -> Option_ {
        self.value = Value::Path;
        self
    }

    /// This option, its value not empty, as of an option that names
    /// something (a PDK): an empty one is refused as the command line is
    /// read, rather than found to name nothing later.
    pub fn nonempty(mut self) -> Option_ {
        self.nonempty = true;
        self
    }

    /// This option, its value named `metavar` in the usage (`<path>`).
    pub fn metavar(mut self, metavar: &'static str) -> Option_ {
        self.metavar = Some(metavar);
        self
    }

    /// This option, one of the group `group`, of which exactly one is
    /// given (`(--pdk=PDK | --descriptor=DESCRIPTOR)`): an optional one.
    pub fn one_of(mut self, group: &'static str) -> Option_ {
        self.group = Some((Relation::OneOf, group));
        self.required = false;
        self
    }

    /// This option, one of the group `group`, all of which are given or
    /// none (`[--run-files=RUN_FILES --files=FILES]`): an optional one.
    pub fn together(mut self, group: &'static str) -> Option_ {
        self.group = Some((Relation::Together, group));
        self.required = false;
        self
    }

    /// This option, given only with the group `group`'s options, all of
    /// which go together (`[--calibration=CALIBRATION --asked=ASKED
    /// [--plan]]`): an optional one, which the group's options don't need.
    pub fn within(mut self, group: &'static str) -> Option_ {
        self.group = Some((Relation::Within, group));
        self.required = false;
        self
    }

    /// The option and its value, as the usage names them in a group: a
    /// flag bare, as it takes no value.
    fn named(&self) -> String {
        match self.kind {
            Kind::Flag | Kind::Help => self.names[0].to_string(),
            Kind::Store | Kind::Append => format!("{}={}", self.names[0], self.shown()),
        }
    }

    /// The value's name in the usage: the one given, else the option's
    /// name in capitals.
    fn shown(&self) -> String {
        match self.metavar {
            Some(metavar) => metavar.to_string(),
            None => self.names[0]
                .trim_start_matches('-')
                .replace('-', "_")
                .to_uppercase(),
        }
    }

    /// Token for a single-line usage summary.
    fn usage_token(&self) -> String {
        match (self.kind, self.required) {
            (Kind::Help | Kind::Flag, _) => format!("[{}]", self.names[0]),
            (_, true) => format!("{}={}", self.names[0], self.shown()),
            (_, false) => format!("[{}={}]", self.names[0], self.shown()),
        }
    }
}

/// A program's subcommands, none where it has none, and each one's option
/// table (`options("")` of a program without subcommands).
#[derive(Clone, Copy)]
pub struct Program {
    pub commands: &'static [&'static str],
    pub options: fn(&str) -> Vec<Option_>,
}

impl Program {
    /// This program's table, as `parse_table` reads it.
    pub fn table(&self) -> Table<'_> {
        Table {
            commands: self.commands,
            options: &self.options,
        }
    }
}

/// A program's subcommands and each one's option table, as `Program`'s,
/// the table made of what the program knows only as it runs (the options
/// that a pool program's `Takes` gives it).
#[derive(Clone, Copy)]
pub struct Table<'a> {
    pub commands: &'a [&'a str],
    pub options: &'a dyn Fn(&str) -> Vec<Option_>,
}

/// What `-h` and `--help` do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Help {
    /// No option: refused as any unknown one.
    None,
    /// Refused with the usage, exit 2.
    Refused,
    /// The usage written to stdout, exit 0 (`Refused::Helped`).
    Offered,
}

/// What a stored option given twice keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stored {
    /// Its last value.
    LastWins,
    /// Nothing: the command line is refused.
    Once,
}

/// How a program reads its command line beside its options.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    pub help: Help,
    pub stored: Stored,
}

/// The tests' programs' style: `-h` refused, a stored option's last value
/// kept.
pub const READING_STYLE: Style = Style {
    help: Help::Refused,
    stored: Stored::LastWins,
};

/// Parsed command line: the chosen subcommand, empty of a program without
/// any, and each option's values in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Arguments {
    pub command: String,
    values: BTreeMap<&'static str, Vec<OsString>>,
}

impl Arguments {
    /// The last value given for a stored text option, or `""` if omitted.
    pub fn one(&self, name: &str) -> &str {
        self.values
            .get(name)
            .and_then(|values| values.last())
            .and_then(|value| value.to_str())
            .unwrap_or("")
    }

    /// All values given for an appended text option, in order.
    pub fn all(&self, name: &str) -> Vec<&str> {
        self.values
            .get(name)
            .map(|values| values.iter().filter_map(|value| value.to_str()).collect())
            .unwrap_or_default()
    }

    /// The last value given for a stored option, as the system gave it;
    /// none where it is omitted.
    pub fn path(&self, name: &str) -> Option<&OsStr> {
        self.values
            .get(name)
            .and_then(|values| values.last())
            .map(OsString::as_os_str)
    }

    /// All values given for an appended option, as the system gave them.
    pub fn paths(&self, name: &str) -> Vec<&OsStr> {
        self.values
            .get(name)
            .map(|values| values.iter().map(OsString::as_os_str).collect())
            .unwrap_or_default()
    }

    /// Whether the option `name` was given: a flag, or an option of a value.
    pub fn given(&self, name: &str) -> bool {
        self.values.contains_key(name)
    }
}

/// Why a command line was refused: a usage error or `-h`/`--help` refused
/// (both exit with status 2 after printing usage); or the help that a
/// program offers, its text (for stdout, exit 0).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    Usage { usage: String, words: String },
    Help { usage: String, prog: String },
    Helped(String),
}

impl Refused {
    /// Diagnostic printed to stderr: usage line followed by `<prog>: error: ...`;
    /// of the help a program offers, its text.
    pub fn printed(&self) -> String {
        match self {
            Refused::Usage { usage, words } => format!("{usage}{words}\n"),
            Refused::Help { usage, prog } => format!(
                "{usage}{prog}: error: -h prints no help in this program: its usage is above\n"
            ),
            Refused::Helped(text) => text.clone(),
        }
    }
}

/// `words` on one line: its line breaks written as `\n` and `\r`.
fn one_line(words: &str) -> String {
    words.replace('\n', "\\n").replace('\r', "\\r")
}

fn main_usage(prog: &str, commands: &[&str], style: Style) -> String {
    let help = if style.help == Help::None {
        ""
    } else {
        "[-h] "
    };
    format!("usage: {prog} {help}{{{}}} ...\n", commands.join(","))
}

/// The members of the group `group` of `options` related as `relation`.
fn members<'a>(
    options: &'a [Option_],
    group: &str,
    relation: Relation,
) -> impl Iterator<Item = &'a Option_> {
    options
        .iter()
        .filter(move |o| o.group == Some((relation, group)))
}

/// The usage's tokens of `options`, a group's where its first option
/// stands: `(--a=A | --b=B)` of one of which exactly one is given,
/// `[--a=A --b=B]` of one of which all or none are, and in its brackets
/// `[--c]` of an option within it.
fn usage_tokens(options: &[Option_]) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut shown: Vec<&str> = Vec::new();
    for option in options {
        let Some((_, group)) = option.group else {
            tokens.push(option.usage_token());
            continue;
        };
        if shown.contains(&group) {
            continue;
        }
        shown.push(group);
        let named = |relation| members(options, group, relation).map(Option_::named);
        let one_of: Vec<String> = named(Relation::OneOf).collect();
        tokens.push(if one_of.is_empty() {
            let within = named(Relation::Within).map(|name| format!("[{name}]"));
            let all: Vec<String> = named(Relation::Together).chain(within).collect();
            format!("[{}]", all.join(" "))
        } else {
            format!("({})", one_of.join(" | "))
        });
    }
    tokens
}

fn sub_usage(prog: &str, command: &str, options: &[Option_]) -> String {
    let tokens = usage_tokens(options);
    let named = if command.is_empty() {
        prog.to_string()
    } else {
        format!("{prog} {command}")
    };
    if tokens.is_empty() {
        format!("usage: {named}\n")
    } else {
        format!("usage: {named} {}\n", tokens.join(" "))
    }
}

/// The help that a program offers of `command`, or of every one where
/// `command` is none: each one's usage, a line each, as argparse lined up
/// a parser's usages.
fn helped(prog: &str, program: Table<'_>, command: Option<&str>) -> String {
    let commands: Vec<&str> = match command {
        Some(command) => vec![command],
        None if program.commands.is_empty() => vec![""],
        None => program.commands.to_vec(),
    };
    let mut text = String::new();
    for (k, command) in commands.into_iter().enumerate() {
        let usage = sub_usage(prog, command, &(program.options)(command));
        if k == 0 {
            text.push_str(&usage);
        } else {
            text.push_str("       ");
            text.push_str(usage.trim_start_matches("usage: "));
        }
    }
    text
}

fn next_is_double_dash(parser: &mut lexopt::Parser) -> bool {
    parser
        .try_raw_args()
        .and_then(|raw| raw.peek().map(|arg| arg == "--"))
        .unwrap_or(false)
}

/// Parses `arguments` (after `@<file>` expansion) for `prog` and `program`
/// in the tests' programs' style (`READING_STYLE`).
pub fn parse<A: AsRef<OsStr>>(
    prog: &str,
    program: Program,
    arguments: &[A],
) -> Result<Arguments, Refused> {
    parse_with(prog, program, READING_STYLE, arguments)
}

/// Parses `arguments` for `prog` and `program` in `style` using `lexopt`:
/// first the subcommand, where the program has any, then exact
/// `--option=value` options and flags.
pub fn parse_with<A: AsRef<OsStr>>(
    prog: &str,
    program: Program,
    style: Style,
    arguments: &[A],
) -> Result<Arguments, Refused> {
    parse_table(prog, program.table(), style, arguments)
}

/// Parses `arguments` for `prog` of the table `program` in `style`, as
/// `parse_with` parses a `Program`'s.
pub fn parse_table<A: AsRef<OsStr>>(
    prog: &str,
    program: Table<'_>,
    style: Style,
    arguments: &[A],
) -> Result<Arguments, Refused> {
    let arguments: Vec<OsString> = arguments.iter().map(|a| a.as_ref().to_owned()).collect();
    let mut parser = lexopt::Parser::from_args(arguments);
    let command = if program.commands.is_empty() {
        String::new()
    } else {
        command(prog, program, style, &mut parser)?
    };

    let sub_prog = if command.is_empty() {
        prog.to_string()
    } else {
        format!("{prog} {command}")
    };
    let options = (program.options)(&command);
    declared(program, style, &options);
    let sub = sub_usage(prog, &command, &options);
    let sub_error = |message: String| Refused::Usage {
        usage: sub.clone(),
        words: format!("{sub_prog}: error: {message}"),
    };

    let has_help = style.help != Help::None && options.iter().any(|o| o.kind == Kind::Help);
    let mut seen = vec![false; options.len()];
    let mut values: BTreeMap<&'static str, Vec<OsString>> = BTreeMap::new();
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
                return Err(help(prog, program, style, Some(&command), sub, sub_prog));
            }
            Ok(Some(Arg::Long(long_name))) => {
                let flag = format!("--{long_name}");
                let Some(index) = options
                    .iter()
                    .position(|o| o.kind != Kind::Help && o.names.contains(&flag.as_str()))
                else {
                    return Err(sub_error(format!("unexpected option {flag:?}")));
                };
                let option = &options[index];
                let name = option.names[0];
                if option.kind == Kind::Flag {
                    if parser.optional_value().is_some() {
                        return Err(sub_error(format!("{flag} takes no value")));
                    }
                    seen[index] = true;
                    values.entry(name).or_default();
                    continue;
                }
                let Some(value) = parser.optional_value() else {
                    return Err(sub_error(format!("{flag} requires {flag}=<value>")));
                };
                if option.value == Value::Text && value.to_str().is_none() {
                    return Err(sub_error(format!(
                        "{flag}={:?} isn't UTF-8",
                        value.to_string_lossy()
                    )));
                }
                if option.nonempty && value.is_empty() {
                    return Err(sub_error(format!("{flag} is empty: give {flag}=<value>")));
                }
                let again = seen[index];
                seen[index] = true;
                match option.kind {
                    Kind::Store => {
                        if again && style.stored == Stored::Once {
                            return Err(sub_error(format!("{flag} given twice")));
                        }
                        values.insert(name, vec![value]);
                    }
                    Kind::Append => values.entry(name).or_default().push(value),
                    Kind::Help | Kind::Flag => unreachable!("handled above"),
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
            Err(error) => return Err(sub_error(one_line(&error.to_string()))),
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
    if let Some(why) = unrelated(&options, &values) {
        return Err(sub_error(why));
    }

    Ok(Arguments { command, values })
}

/// Why the options `values` given of `options` break a group, none where
/// they keep every one: one of which exactly one is given, given none or
/// more; one of which all are given or none, given some.
fn unrelated(
    options: &[Option_],
    values: &BTreeMap<&'static str, Vec<OsString>>,
) -> Option<String> {
    let mut groups: Vec<(Relation, &str)> = Vec::new();
    for group in options.iter().filter_map(|option| option.group) {
        if !groups.contains(&group) {
            groups.push(group);
        }
    }
    // A group's own relation first, and then what is within it.
    groups.sort_by_key(|(relation, _)| *relation == Relation::Within);
    for (relation, group) in groups {
        let names = |relation| -> Vec<&str> {
            members(options, group, relation)
                .map(|o| o.names[0])
                .collect()
        };
        let members = names(relation);
        let given = members.iter().filter(|m| values.contains_key(*m)).count();
        match relation {
            Relation::OneOf if given == 0 => {
                return Some(format!("missing {}", members.join(" or ")));
            }
            Relation::OneOf if given > 1 => {
                return Some(format!("give one of {}, not both", members.join(" and ")));
            }
            Relation::Together if given != 0 && given != members.len() => {
                return Some(format!("{} go together", members.join(" and ")));
            }
            Relation::Within => {
                let together = names(Relation::Together);
                let without = !together.iter().any(|m| values.contains_key(*m));
                let within = members.iter().find(|m| values.contains_key(**m));
                if let (true, Some(within)) = (without, within) {
                    return Some(format!("{within} goes with {}", together.join(" and ")));
                }
            }
            _ => {}
        }
    }
    None
}

/// That the tables of `program` declare what a parser can read: every
/// subcommand's and option's name ASCII, so that a name that the system
/// gives in bytes that aren't UTF-8, which `lexopt` reads lossily, matches
/// none; and `-h` declared only where the style has help. Panics where
/// they don't, as a program's tables are its code.
fn declared(program: Table<'_>, style: Style, options: &[Option_]) {
    for command in program.commands {
        assert!(
            command.is_ascii() && !command.is_empty(),
            "the subcommand {command:?} isn't an ASCII word"
        );
    }
    for option in options {
        for name in &option.names {
            assert!(
                name.is_ascii() && name.starts_with('-'),
                "the option {name:?} isn't an ASCII option name"
            );
        }
        assert!(
            option.kind != Kind::Help || style.help != Help::None,
            "the options declare -h/--help, which a program of no help doesn't take"
        );
        if let Some((Relation::Within, group)) = option.group {
            assert!(
                members(options, group, Relation::Together).next().is_some()
                    && members(options, group, Relation::OneOf).next().is_none(),
                "{} is within {group:?}, which isn't a group that goes together",
                option.names[0]
            );
        }
    }
}

/// The subcommand of a program that has some, the first argument; or why
/// the command line is refused, of the main parser's usage.
fn command(
    prog: &str,
    program: Table<'_>,
    style: Style,
    parser: &mut lexopt::Parser,
) -> Result<String, Refused> {
    let usage = main_usage(prog, program.commands, style);
    let main_error = |message: String| Refused::Usage {
        usage: usage.clone(),
        words: format!("{prog}: error: {message}"),
    };
    if next_is_double_dash(parser) {
        return Err(main_error("unexpected argument \"--\"".to_string()));
    }
    match parser.next() {
        Ok(None) => Err(main_error(format!(
            "missing command: expected {}",
            program.commands.join(", ")
        ))),
        Ok(Some(Arg::Short('h'))) | Ok(Some(Arg::Long("help"))) if style.help != Help::None => {
            if parser.optional_value().is_some() {
                return Err(main_error("-h/--help does not take a value".to_string()));
            }
            Err(help(
                prog,
                program,
                style,
                None,
                usage.clone(),
                prog.to_string(),
            ))
        }
        Ok(Some(Arg::Long(flag))) => Err(main_error(format!(
            "unexpected option {:?}",
            format!("--{flag}")
        ))),
        Ok(Some(Arg::Short(ch))) => Err(main_error(format!(
            "unexpected option {:?}",
            format!("-{ch}")
        ))),
        Ok(Some(Arg::Value(raw))) => match raw.to_str() {
            Some(text) if program.commands.contains(&text) => Ok(text.to_string()),
            // A subcommand matched against its bytes as the system gave
            // them: one that isn't UTF-8 is none of the program's.
            _ => Err(main_error(format!(
                "unknown command {:?}: expected {}",
                raw.to_string_lossy(),
                program.commands.join(", ")
            ))),
        },
        Err(error) => Err(main_error(one_line(&error.to_string()))),
    }
}

/// `-h` or `--help` given, of `command` or of none: refused with `usage`,
/// or the help that the program offers.
fn help(
    prog: &str,
    program: Table<'_>,
    style: Style,
    command: Option<&str>,
    usage: String,
    named: String,
) -> Refused {
    match style.help {
        Help::Offered => Refused::Helped(helped(prog, program, command)),
        Help::Refused | Help::None => Refused::Help { usage, prog: named },
    }
}

/// Formats a main-parser refusal for pre-parse errors (e.g. `@` argument-file
/// errors and non-UTF-8 arguments), in the tests' programs' style.
pub fn refused(prog: &str, program: Program, words: String) -> Refused {
    refusal(prog, program, READING_STYLE, "", words)
}

/// A refusal of `words` under the usage of `command`, the main parser's
/// where it is empty (a program without subcommands: its own), as a
/// program refuses what it reads of its arguments after it parsed them
/// (two options that go together, one of two that it needs).
pub fn refusal(
    prog: &str,
    program: Program,
    style: Style,
    command: &str,
    words: String,
) -> Refused {
    refusal_table(prog, program.table(), style, command, words)
}

/// A refusal of `words` under the usage of `command` of the table
/// `program`, as `refusal` gives a `Program`'s.
pub fn refusal_table(
    prog: &str,
    program: Table<'_>,
    style: Style,
    command: &str,
    words: String,
) -> Refused {
    let (usage, named) = if command.is_empty() && !program.commands.is_empty() {
        (main_usage(prog, program.commands, style), prog.to_string())
    } else if command.is_empty() {
        (
            sub_usage(prog, "", &(program.options)("")),
            prog.to_string(),
        )
    } else {
        (
            sub_usage(prog, command, &(program.options)(command)),
            format!("{prog} {command}"),
        )
    };
    Refused::Usage {
        usage,
        words: format!("{named}: error: {}", one_line(&words)),
    }
}
