//! A tests' program's command line as its Python's argparse parser read
//! it (Python 3.12's Lib/argparse.py), of the parsers that a `Program`
//! names: reading.py's (`READING`) and answers_reading.py's: a command, and
//! its options, each a value, `--name=value` or `--name value`, of a name
//! or of any prefix of one that is no other's, a repeated one appended; the
//! first `--` making what follows no option's. Where it refuses them, the
//! words are argparse's, after the usage of the parser that refused them,
//! wrapped as argparse wraps it, and the program exits 2.
//!
//! `parse`, `usage` and the loop that they share are derived from CPython
//! 3.12.12's Lib/argparse.py (`_parse_known_args`, `_parse_optional`,
//! `_get_option_tuples`, `_SubParsersAction.__call__`,
//! `HelpFormatter._format_usage`), Copyright (c) 2001 Python Software
//! Foundation; All Rights Reserved; under the PSF License Agreement, as
//! third_party/licenses/README.md says. Changed: translated into Rust for
//! the parsers that reading.py and answers_reading.py make, of options of one value, appended or
//! stored, and one command, its subparser's; mutually exclusive groups,
//! types, choices but the command's, and the help that `-h` prints left
//! out: `-h` is refused (`Refused::Help`).

use std::collections::BTreeMap;

use signoff_items::{Digits, Unicode};

#[cfg(test)]
#[path = "command_tests.rs"]
mod tests;

/// Python's `int` of `text`, as `int(os.environ['COLUMNS'])` reads it: its
/// digits, Unicode's decimal ones, a sign before them and single
/// underscores between them, within the spaces that `int` strips (`int_space`),
/// of at most Python's `max_digits` digits, 0 for no limit
/// (`sys.get_int_max_str_digits()`); None where Python's `int` raises a
/// ValueError.
fn python_int(text: &str, max_digits: usize) -> Option<i64> {
    let trimmed = text.trim_matches(int_space);
    let (negative, digits) = match trimmed.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, trimmed.strip_prefix('+').unwrap_or(trimmed)),
    };
    if digits.is_empty()
        || digits.starts_with('_')
        || digits.ends_with('_')
        || digits.contains("__")
    {
        return None;
    }
    let mut value: i64 = 0;
    let mut count = 0;
    for c in digits.chars().filter(|&c| c != '_') {
        let digit = Unicode.decimal(c)?;
        count += 1;
        value = value.saturating_mul(10).saturating_add(i64::from(digit));
    }
    (max_digits == 0 || count <= max_digits).then_some(if negative { -value } else { value })
}

/// Whether `int` strips `c` around a number's digits, as CPython 3.12's
/// `PyLong_FromUnicodeObject` does: of ASCII, C's spaces alone (`Py_ISSPACE`,
/// " \t\n\v\f\r"), not the separators 0x1C to 0x1F that `str.isspace`
/// counts; past ASCII, Unicode's spaces, which it reads as " "
/// (`_PyUnicode_TransformDecimalAndSpaceToASCII`).
fn int_space(c: char) -> bool {
    if c.is_ascii() {
        matches!(c, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r')
    } else {
        python_format::is_space(c)
    }
}

/// The columns of the terminal of `fd`, as `os.get_terminal_size` reads
/// them, None where it isn't one.
fn terminal_columns(fd: i32) -> Option<i64> {
    let mut size = libc::winsize {
        ws_row: 0,
        ws_col: 0,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // SAFETY: TIOCGWINSZ writes a `winsize` of the terminal of `fd`, or
    // fails, writing nothing.
    let done = unsafe { libc::ioctl(fd, libc::TIOCGWINSZ, &mut size) };
    (done == 0).then_some(i64::from(size.ws_col))
}

/// The width of a usage's lines, as argparse's formatter takes it,
/// `shutil.get_terminal_size()`'s columns less two: `COLUMNS`, where it is
/// a positive int, of Python's limit of its digits
/// (`PYTHONINTMAXSTRDIGITS`, `int_max_str_digits_of`), else the columns of stdout's terminal, else, of none or
/// of none of them, 80.
fn terminal_width(variable: &dyn Fn(&str) -> Option<std::ffi::OsString>) -> i64 {
    width_of(variable, &|| terminal_columns(1))
}

/// `terminal_width` of the columns that `terminal` gives stdout's
/// terminal, None where it is none.
fn width_of(
    variable: &dyn Fn(&str) -> Option<std::ffi::OsString>,
    terminal: &dyn Fn() -> Option<i64>,
) -> i64 {
    use std::os::unix::ffi::OsStrExt;
    let limit = variable("PYTHONINTMAXSTRDIGITS");
    let max_digits = crate::int_max_str_digits_of(limit.as_deref().map(std::ffi::OsStr::as_bytes))
        .unwrap_or(signoff_items::DEFAULT_MAX_DIGITS);
    let given = variable("COLUMNS")
        .and_then(|value| value.into_string().ok())
        .and_then(|value| python_int(&value, max_digits))
        .filter(|&columns| columns > 0);
    let columns = given.unwrap_or_else(|| terminal().filter(|&columns| columns != 0).unwrap_or(80));
    columns.saturating_sub(2)
}

/// How an option keeps its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// `-h`, `--help`, of no value.
    Help,
    /// A value, the last given.
    Store,
    /// Each value given, in their order.
    Append,
}

/// An option of a parser: its names, its kind, and whether it is required.
#[derive(Clone, Debug)]
pub struct Option_ {
    names: Vec<&'static str>,
    kind: Kind,
    required: bool,
}

impl Option_ {
    /// An option of one value, the last given: `required`, or None where
    /// it isn't given.
    pub fn stored(name: &'static str, required: bool) -> Option_ {
        Option_ {
            names: vec![name],
            kind: Kind::Store,
            required,
        }
    }

    /// An option of each value given, in their order.
    pub fn appended(name: &'static str) -> Option_ {
        Option_ {
            names: vec![name],
            kind: Kind::Append,
            required: false,
        }
    }

    /// `-h`, `--help`, every parser's first.
    pub fn help() -> Option_ {
        Option_ {
            names: vec!["-h", "--help"],
            kind: Kind::Help,
            required: false,
        }
    }

    /// Its name as argparse's errors give it, its names joined by "/".
    fn name(&self) -> String {
        self.names.join("/")
    }

    /// Its value's name in a usage, its first name's without its dashes,
    /// in capitals, "-" written "_", as argparse's `dest.upper()`.
    fn metavar(&self) -> String {
        self.names[0]
            .trim_start_matches('-')
            .replace('-', "_")
            .to_uppercase()
    }

    /// Its parts of a usage: `[-h]`, `--name NAME` of a required one, else
    /// `[--name NAME]`, each as argparse's wrapping splits them.
    fn usage(&self) -> Vec<String> {
        match (self.kind, self.required) {
            (Kind::Help, _) => vec![format!("[{}]", self.names[0])],
            (_, true) => vec![self.names[0].to_string(), self.metavar()],
            (_, false) => vec![format!("[{} {}]", self.names[0], self.metavar())],
        }
    }
}

/// reading.py's commands, in the order that it adds them.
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

/// A program's parsers: its commands, in the order that it adds them, and
/// each one's options, in theirs, `-h` first.
#[derive(Clone, Copy)]
pub struct Program {
    pub commands: &'static [&'static str],
    pub options: fn(&str) -> Vec<Option_>,
}

/// reading.py's parsers.
pub const READING: Program = Program {
    commands: &COMMANDS,
    options,
};

/// The options of `command`'s parser, in the order that reading.py adds
/// them, `-h` first.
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

/// What the command line gives a command: its name, and each option's
/// values by the option's name, in the order given.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Arguments {
    pub command: String,
    values: BTreeMap<&'static str, Vec<String>>,
}

impl Arguments {
    /// The value of a required option, which the parser required.
    pub fn one(&self, name: &str) -> &str {
        self.values
            .get(name)
            .and_then(|values| values.last())
            .map_or("", String::as_str)
    }

    /// The values of an appended option, none where none is given.
    pub fn all(&self, name: &str) -> Vec<&str> {
        self.values
            .get(name)
            .map(|values| values.iter().map(String::as_str).collect())
            .unwrap_or_default()
    }
}

/// Why the command line is refused: by a parser, its usage and its words,
/// as argparse prints them; or `-h`, whose help argparse prints, which
/// this program refuses, by the parser that took it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    Usage { usage: String, words: String },
    Help { usage: String, prog: String },
}

impl Refused {
    /// What the program prints of it to stderr, as argparse's `error`
    /// prints it: the usage, then `<prog>: error: <words>`.
    pub fn printed(&self) -> String {
        match self {
            Refused::Usage { usage, words } => format!("{usage}{words}\n"),
            Refused::Help { usage, prog } => format!(
                "{usage}{prog}: error: -h prints no help in this program: its usage is above\n"
            ),
        }
    }
}

/// A parser: its program's name and its options.
struct Parser {
    prog: String,
    options: Vec<Option_>,
}

impl Parser {
    /// Its option strings in their order, each by its option's place, as
    /// argparse's `_option_string_actions` holds them.
    fn strings(&self) -> Vec<(&'static str, usize)> {
        self.options
            .iter()
            .enumerate()
            .flat_map(|(at, option)| option.names.iter().map(move |name| (*name, at)))
            .collect()
    }

    fn find(&self, name: &str) -> Option<usize> {
        self.strings()
            .into_iter()
            .find(|(string, _)| *string == name)
            .map(|(_, at)| at)
    }

    /// Its usage as argparse's `print_usage` prints it, of its options and
    /// `positionals`, the parts of its positional arguments.
    fn usage(&self, positionals: &[String]) -> String {
        let optionals: Vec<String> = self.options.iter().flat_map(Option_::usage).collect();
        usage(
            terminal_width(&|name| std::env::var_os(name)),
            &self.prog,
            &optionals,
            positionals,
        )
    }

    fn refused(&self, positionals: &[String], words: String) -> Refused {
        Refused::Usage {
            usage: self.usage(positionals),
            words: format!("{}: error: {words}", self.prog),
        }
    }
}

/// A usage as argparse's `_format_usage` writes it, "usage: " and the
/// program's name, then the parts of its optionals and its positionals,
/// on one line where it fits the width, else wrapped, each kind of part on
/// lines of its own after the first, indented after the name; and a
/// newline. Of `columns`, the formatter's width (`terminal_width`).
fn usage(columns: i64, prog: &str, optionals: &[String], positionals: &[String]) -> String {
    const PREFIX: &str = "usage: ";
    let parts: Vec<&str> = std::iter::once(prog)
        .chain(optionals.iter().map(String::as_str))
        .chain(positionals.iter().map(String::as_str))
        .collect();
    let whole = parts.join(" ");
    let width = |text: &str| text.chars().count() as i64;
    if width(PREFIX) + width(&whole) <= columns {
        return format!("{PREFIX}{whole}\n");
    }
    // The lines of `parts` from `indent`, the first's after `prefix` where
    // one is given.
    let lines_of = |parts: &[&str], indent: &str, prefix: Option<&str>| -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        let mut line: Vec<&str> = Vec::new();
        let start = |prefix: Option<&str>| match prefix {
            Some(prefix) => width(prefix) - 1,
            None => width(indent) - 1,
        };
        let mut length = start(prefix);
        for part in parts {
            if length + 1 + width(part) > columns && !line.is_empty() {
                lines.push(format!("{indent}{}", line.join(" ")));
                line.clear();
                length = width(indent) - 1;
            }
            line.push(part);
            length += width(part) + 1;
        }
        if !line.is_empty() {
            lines.push(format!("{indent}{}", line.join(" ")));
        }
        if prefix.is_some() && !lines.is_empty() {
            lines[0] = lines[0].chars().skip(indent.chars().count()).collect();
        }
        lines
    };
    let optionals: Vec<&str> = optionals.iter().map(String::as_str).collect();
    let positionals: Vec<&str> = positionals.iter().map(String::as_str).collect();
    let lines = if (width(PREFIX) + width(prog)) as f64 <= 0.75 * columns as f64 {
        let indent = " ".repeat(PREFIX.len() + prog.chars().count() + 1);
        let mut first: Vec<&str> = vec![prog];
        if !optionals.is_empty() {
            first.extend(&optionals);
            let mut lines = lines_of(&first, &indent, Some(PREFIX));
            lines.extend(lines_of(&positionals, &indent, None));
            lines
        } else if !positionals.is_empty() {
            first.extend(&positionals);
            lines_of(&first, &indent, Some(PREFIX))
        } else {
            vec![prog.to_string()]
        }
    } else {
        let indent = " ".repeat(PREFIX.len());
        let all: Vec<&str> = optionals.iter().chain(&positionals).copied().collect();
        let mut lines = lines_of(&all, &indent, None);
        if lines.len() > 1 {
            lines = lines_of(&optionals, &indent, None);
            lines.extend(lines_of(&positionals, &indent, None));
        }
        std::iter::once(prog.to_string()).chain(lines).collect()
    };
    format!("{PREFIX}{}\n", lines.join("\n"))
}

/// An argument as a parser reads it (`_parse_optional`): an option's,
/// each way that it may be read, by the option's place where the parser
/// has one, with the separator and the value that it holds; or None, an
/// argument of none.
type Reading = (Option<usize>, String, Option<String>, Option<String>);

/// `text` partitioned at its first `separator`, as `str.partition` does.
fn partition(text: &str, separator: char) -> (&str, Option<&str>, &str) {
    match text.split_once(separator) {
        Some((before, after)) => (before, Some("="), after),
        None => (text, None, ""),
    }
}

/// Whether `text` reads as a negative number, as argparse's
/// `^-\d+$|^-\d*\.\d+$` matches it, of Unicode's decimal digits, its `$`
/// at the end or before a newline that ends it.
fn negative_number(text: &str) -> bool {
    let text = text.strip_suffix('\n').unwrap_or(text);
    let Some(rest) = text.strip_prefix('-') else {
        return false;
    };
    let digits = |part: &str| part.chars().all(|c| Unicode.decimal(c).is_some());
    if !rest.is_empty() && digits(rest) {
        return true;
    }
    match rest.split_once('.') {
        Some((whole, fraction)) => digits(whole) && !fraction.is_empty() && digits(fraction),
        None => false,
    }
}

/// How `parser` reads `argument` (`_parse_optional`), with each option
/// that a prefix of it names (`_get_option_tuples`).
fn reading(parser: &Parser, argument: &str) -> Option<Vec<Reading>> {
    let chars: Vec<char> = argument.chars().collect();
    if chars.first() != Some(&'-') {
        return None;
    }
    if let Some(at) = parser.find(argument) {
        return Some(vec![(Some(at), argument.to_string(), None, None)]);
    }
    if chars.len() == 1 {
        return None;
    }
    let (name, separator, value) = partition(argument, '=');
    if separator.is_some()
        && let Some(at) = parser.find(name)
    {
        return Some(vec![(
            Some(at),
            name.to_string(),
            separator.map(str::to_string),
            Some(value.to_string()),
        )]);
    }
    let mut found = Vec::new();
    let explicit = separator.map(|_| value.to_string());
    let separated = separator.map(str::to_string);
    if chars[1] == '-' {
        for (string, at) in parser.strings() {
            if string.starts_with(name) {
                found.push((
                    Some(at),
                    string.to_string(),
                    separated.clone(),
                    explicit.clone(),
                ));
            }
        }
    } else {
        let short: String = chars[..2].iter().collect();
        let tail: String = chars[2..].iter().collect();
        for (string, at) in parser.strings() {
            if string == short {
                found.push((
                    Some(at),
                    string.to_string(),
                    Some(String::new()),
                    Some(tail.clone()),
                ));
            } else if string.starts_with(name) {
                found.push((
                    Some(at),
                    string.to_string(),
                    separated.clone(),
                    explicit.clone(),
                ));
            }
        }
    }
    if !found.is_empty() {
        return Some(found);
    }
    if negative_number(argument) || argument.contains(' ') {
        return None;
    }
    Some(vec![(None, argument.to_string(), None, None)])
}

/// What a parser makes of its arguments: their pattern, `O` of an option,
/// `A` of another, `-` of the first `--`, and each option's readings by its
/// place.
fn pattern(parser: &Parser, arguments: &[String]) -> (Vec<char>, BTreeMap<usize, Vec<Reading>>) {
    let mut kinds = Vec::with_capacity(arguments.len());
    let mut options = BTreeMap::new();
    let mut after = false;
    for (at, argument) in arguments.iter().enumerate() {
        if after {
            kinds.push('A');
        } else if argument == "--" {
            kinds.push('-');
            after = true;
        } else {
            match reading(parser, argument) {
                None => kinds.push('A'),
                Some(readings) => {
                    options.insert(at, readings);
                    kinds.push('O');
                }
            }
        }
    }
    (kinds, options)
}

/// What a parser's loop found: what it took of each option, by its place,
/// the options seen, and the arguments of none, in their order.
#[derive(Default)]
struct Taken {
    values: BTreeMap<usize, Vec<String>>,
    seen: Vec<bool>,
    extras: Vec<String>,
}

/// A refusal of a parse, before its usage: argparse's words, of the
/// option that refused it where there is one.
enum Stop {
    Words(String),
    Help,
}

/// Takes the option at `start` (`consume_optional`): its value, of the
/// next argument or of its own after `=`, or none of `-h`, several of a
/// single dash's options joined as `-hh`, an argument of none an extra;
/// where its next argument may be read, the place after what it took.
fn consume(
    parser: &Parser,
    arguments: &[String],
    kinds: &[char],
    readings: &[Reading],
    start: usize,
    taken: &mut Taken,
) -> Result<usize, Stop> {
    if readings.len() > 1 {
        let names: Vec<&str> = readings.iter().map(|r| r.1.as_str()).collect();
        return Err(Stop::Words(format!(
            "ambiguous option: {} could match {}",
            arguments[start],
            names.join(", ")
        )));
    }
    let (mut option, mut string, mut separator, mut explicit) = readings[0].clone();
    let mut takes: Vec<(usize, Vec<String>)> = Vec::new();
    let stop;
    loop {
        let Some(at) = option else {
            taken.extras.push(arguments[start].clone());
            return Ok(start + 1);
        };
        let kind = parser.options[at].kind;
        let named = || parser.options[at].name();
        let arity = usize::from(kind != Kind::Help);
        if let Some(value) = explicit.clone() {
            let single = string.chars().nth(1) != Some('-');
            if arity == 0 && single && !value.is_empty() {
                if separator.as_deref().is_some_and(|s| !s.is_empty()) || value.starts_with('-') {
                    return Err(Stop::Words(format!(
                        "argument {}: ignored explicit argument {}",
                        named(),
                        python_format::repr(&value)
                    )));
                }
                takes.push((at, Vec::new()));
                let first = value.chars().next().expect("a value of a character");
                string = format!("-{first}");
                let rest: String = value.chars().skip(1).collect();
                match parser.find(&string) {
                    Some(next) => {
                        option = Some(next);
                        if rest.is_empty() {
                            separator = None;
                            explicit = None;
                        } else if let Some(after) = rest.strip_prefix('=') {
                            separator = Some("=".to_string());
                            explicit = Some(after.to_string());
                        } else {
                            separator = Some(String::new());
                            explicit = Some(rest);
                        }
                    }
                    None => {
                        taken.extras.push(format!("-{value}"));
                        stop = start + 1;
                        break;
                    }
                }
            } else if arity == 1 {
                takes.push((at, vec![value]));
                stop = start + 1;
                break;
            } else {
                return Err(Stop::Words(format!(
                    "argument {}: ignored explicit argument {}",
                    named(),
                    python_format::repr(&value)
                )));
            }
        } else {
            let next = start + 1;
            if arity == 1 && kinds.get(next) != Some(&'A') {
                return Err(Stop::Words(format!(
                    "argument {}: expected one argument",
                    named()
                )));
            }
            takes.push((at, arguments[next..next + arity].to_vec()));
            stop = next + arity;
            break;
        }
    }
    for (at, values) in takes {
        taken.seen[at] = true;
        match parser.options[at].kind {
            Kind::Help => return Err(Stop::Help),
            Kind::Store => {
                taken.values.insert(at, values);
            }
            Kind::Append => taken.values.entry(at).or_default().extend(values),
        }
    }
    Ok(stop)
}

/// The arguments of the command's positional, which takes all from the
/// first that is no option's, a leading `--` dropped (`PARSER`'s
/// `-*A[-AO]*`), or None where they don't begin so.
fn command_arguments(arguments: &[String], kinds: &[char], start: usize) -> Option<Vec<String>> {
    let first = kinds[start..].iter().position(|&k| k != '-')?;
    if kinds[start + first] != 'A' {
        return None;
    }
    let mut taken = arguments[start..].to_vec();
    if kinds[start] == '-' {
        taken.remove(0);
    }
    Some(taken)
}

/// What takes a parser's positional at a place of its arguments, of their
/// pattern: where its arguments end, None where it takes none there.
type Positional<'a> = dyn FnMut(usize, &[char], &mut Taken) -> Result<Option<usize>, Stop> + 'a;

/// Parses `arguments` by `parser` (`_parse_known_args`), each option and
/// the arguments between them in turn, `positional` taking what the
/// parser's positional takes at the first that is no option's and
/// returning its extras; then the required options' refusal.
fn parse_by(
    parser: &Parser,
    arguments: &[String],
    positional: &mut Positional<'_>,
) -> Result<Taken, Stop> {
    let (kinds, options) = pattern(parser, arguments);
    let mut taken = Taken {
        seen: vec![false; parser.options.len()],
        ..Taken::default()
    };
    let last = options.keys().next_back().copied();
    let mut start = 0;
    while last.is_some_and(|last| start <= last) {
        let next = *options
            .range(start..)
            .next()
            .expect("an option at or after the start")
            .0;
        if start != next
            && let Some(end) = positional(start, &kinds, &mut taken)?
        {
            start = end;
            continue;
        }
        if !options.contains_key(&start) {
            taken.extras.extend_from_slice(&arguments[start..next]);
            start = next;
        }
        start = consume(
            parser,
            arguments,
            &kinds,
            &options[&start],
            start,
            &mut taken,
        )?;
    }
    let end = positional(start, &kinds, &mut taken)?.unwrap_or(start);
    taken
        .extras
        .extend_from_slice(&arguments[end.min(arguments.len())..]);
    let missing: Vec<String> = parser
        .options
        .iter()
        .zip(&taken.seen)
        .filter(|(option, seen)| option.required && !**seen)
        .map(|(option, _)| option.name())
        .collect();
    if !missing.is_empty() {
        return Err(Stop::Words(format!(
            "the following arguments are required: {}",
            missing.join(", ")
        )));
    }
    Ok(taken)
}

/// A command that its parser read: its name, what the parser took, and the
/// parser.
type Command = (String, Taken, Parser);

/// The program's arguments, `arguments`, of the program named `prog`, as
/// reading.py's parser reads them (`parse_args`): its command, and the
/// values of the command's options; or why they are refused.
pub fn parse(prog: &str, program: Program, arguments: &[String]) -> Result<Arguments, Refused> {
    let main = Parser {
        prog: prog.to_string(),
        options: vec![Option_::help()],
    };
    let positionals = vec![
        format!("{{{}}}", program.commands.join(",")),
        "...".to_string(),
    ];
    let mut found: Option<Result<Command, Refused>> = None;
    let mut sub_extras: Vec<String> = Vec::new();
    let parsed = {
        let mut command =
            |start: usize, kinds: &[char], _: &mut Taken| -> Result<Option<usize>, Stop> {
                if found.is_some() || start >= arguments.len() {
                    return Ok(None);
                }
                let Some(given) = command_arguments(arguments, kinds, start) else {
                    return Ok(None);
                };
                let name = given[0].clone();
                if !program.commands.contains(&name.as_str()) {
                    let choices = program.commands.join(", ");
                    return Err(Stop::Words(format!(
                        "argument command: invalid choice: {} (choose from {choices})",
                        python_format::repr(&name)
                    )));
                }
                let sub = Parser {
                    prog: format!("{prog} {name}"),
                    options: (program.options)(&name),
                };
                let parsed = match parse_by(&sub, &given[1..], &mut |_, _, _| Ok(None)) {
                    Ok(taken) => {
                        sub_extras = taken.extras.clone();
                        Ok((name, taken, sub))
                    }
                    Err(Stop::Words(words)) => Err(sub.refused(&[], words)),
                    Err(Stop::Help) => Err(Refused::Help {
                        usage: sub.usage(&[]),
                        prog: sub.prog.clone(),
                    }),
                };
                let failed = parsed.is_err();
                found = Some(parsed);
                if failed {
                    // The subparser exits: nothing after it is parsed.
                    return Err(Stop::Words(String::new()));
                }
                Ok(Some(arguments.len()))
            };
        parse_by(&main, arguments, &mut command)
    };
    if let Some(Err(refused)) = found {
        return Err(refused);
    }
    let taken = match parsed {
        Ok(taken) => taken,
        Err(Stop::Words(words)) => return Err(main.refused(&positionals, words)),
        Err(Stop::Help) => {
            return Err(Refused::Help {
                usage: main.usage(&positionals),
                prog: main.prog.clone(),
            });
        }
    };
    let Some(Ok((name, sub_taken, sub))) = found else {
        return Err(main.refused(
            &positionals,
            "the following arguments are required: command".to_string(),
        ));
    };
    let mut extras = taken.extras;
    extras.extend(sub_extras);
    if !extras.is_empty() {
        return Err(main.refused(
            &positionals,
            format!("unrecognized arguments: {}", extras.join(" ")),
        ));
    }
    let mut values = BTreeMap::new();
    for (at, given) in sub_taken.values {
        values.insert(sub.options[at].names[0], given);
    }
    Ok(Arguments {
        command: name,
        values,
    })
}

/// A refusal of the main parser's, of `words`, as `parser.error` prints
/// it: of reading.py's files of arguments.
pub fn refused(prog: &str, program: Program, words: String) -> Refused {
    let main = Parser {
        prog: prog.to_string(),
        options: vec![Option_::help()],
    };
    let positionals = vec![
        format!("{{{}}}", program.commands.join(",")),
        "...".to_string(),
    ];
    main.refused(&positionals, words)
}
