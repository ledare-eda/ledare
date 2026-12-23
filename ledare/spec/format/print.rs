// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Printing: a bench's or a spec's model as its canonical text
//! (bench_format.md, "Formatting"), as Stick's front end prints a diagram's
//! (ledare/layout/stick/frontend/print.rs).
//!
//! The model becomes a tree of calls, lists, dicts and expressions, each
//! printed on one line where it fits in [`WIDTH`] characters, and else
//! broken after its opening bracket, one element to a line with a trailing
//! comma. `fixture`, `bench`, `spec` and `test` are always broken, and so
//! are the dicts of a fixture's elements, a bench's measurements and a
//! spec's DC states, activities and tests. A dict or a list keeps the
//! model's order: an element's is its netlist's, and a test's, a measure's
//! and an expectation's its report's. A test's measures and a fixture's
//! parameters are lists of labels, `curve := bench().transfer_curve`.
//!
//! An expression, which the model holds as its text, prints from the tree
//! that Ruff's parser reads of it, as the reader reads it, with the
//! parentheses alone that Python's precedences need to keep that tree, so
//! that its order of evaluation, and so the doubles that it gives, are
//! kept; and where it doesn't fit, it is broken before the operators of its
//! outermost operation, or after a call's opening bracket.
//!
//! A string is written as JSON writes it, on one line however long; but a
//! prose string, a doc or a reason, that doesn't fit on its line or holds a
//! paragraph break is a `"""` block wrapped at its words, where reading the
//! block back gives the string exactly (prose.rs).

use reference_kinds::Kind;
use ruff_python_ast::{Expr as Py, Number, Operator, StringFlags, UnaryOp};
use ruff_python_parser::Mode;
use ruff_text_size::{Ranged, TextRange, TextSize};

use crate::diagnostic::{Diagnostic, File, to_u32};
use crate::elements;
use crate::expression;
use crate::model::{
    Activity, AfterLayout, Axis, AxisNames, Bench, ConditionOverride, Conditions, DcState, Derived,
    Element, Expectation, Expression, Fixture, FixtureUse, Formula, GridPoint, Instance, Label,
    LabelSide, Measure, Place, Reason, Reference, Source, Spec, Test, Wire, WireStep, argument,
    axis, element, expectation, formula, label, measure, source, tolerance, wire_step,
};
use crate::names;
use crate::prose;
use crate::read::{self, read_bench, read_spec};
use crate::references::written_kind;
use crate::transient;
use crate::walk;

/// A look file's printing, with this module's layout (proposals/done/looks.md,
/// step 3).
#[path = "look_print.rs"]
mod look_print;

pub(crate) use look_print::faults_look;
pub use look_print::print_look;

/// The lines' width, in characters, that a call, list, dict or expression
/// is broken to fit, and a prose string's block is wrapped to. Any other
/// string is never broken, nor a prose string that no block writes exactly,
/// and a line may be longer for it.
pub const WIDTH: usize = 100;

/// One level of indentation.
pub(crate) const INDENT: &str = "    ";

/// The canonical text of `bench`: its file comment, its formulas, one to a
/// line, its fixtures, each bound to its name, and then `bench(...)`.
pub fn print_bench(bench: &Bench) -> String {
    laid(&bench.file_comment, &bench_parts(bench))
}

/// The canonical text of `spec`: its file comment, its formulas, one to a
/// line, then its one `spec(...)`.
pub fn print_spec(spec: &Spec) -> String {
    laid(&spec.file_comment, &spec_parts(spec))
}

/// A statement of a file as the printer lays it out: what stands before
/// its value, `follower = `, its value, what the guard of tokens charges
/// before it at the file's top, the binding's `=`, and whether it follows
/// the statement before it without a blank line, as a formula follows a
/// formula.
struct Part {
    prefix: String,
    value: P,
    charged: usize,
    close: bool,
}

/// A formula's statement: on one line where it fits, else broken, in
/// parentheses where its expression would break outside brackets, which a
/// statement at the file's top can't, as Stick parenthesizes a formula that
/// it breaks; a call, broken after its own bracket, needs none.
fn formula_part(bound: &Formula, close: bool) -> Part {
    let prefix = format!("{} = ", bound.name);
    let value = match &bound.value {
        Some(formula::Value::Expression(value)) => expression(value),
        Some(formula::Value::Conditions(conditions)) => {
            match sum(&conditions.axes, &conditions.added) {
                Some(x) => P::Expression(x, (*bound.place).clone()),
                None => P::Text("None".to_string()),
            }
        }
        // Its cases as a dict, keyed by numbers as its file writes them,
        // whole ones without a point, then its key in brackets.
        Some(formula::Value::Table(table)) => P::Indexed(
            Box::new(dict(
                table
                    .cases
                    .iter()
                    .map(|case| (key_number(case.key), expression(&case.value)))
                    .collect(),
                false,
            )),
            Box::new(expression(&table.key)),
        ),
        // A list of axes' names, each a string.
        Some(formula::Value::Axes(axes)) => list(
            axes.names.iter().map(|name| string(&name.name)).collect(),
            false,
        ),
        // Its entries as a dict, keyed by strings, in their order.
        Some(formula::Value::Keyed(keyed)) => dict(
            keyed
                .entries
                .iter()
                .map(|entry| (quote(&entry.name), expression(&entry.value)))
                .collect(),
            false,
        ),
        None => P::Text("None".to_string()),
    };
    let value = match value {
        P::Expression(x, place)
            if (breaks_bare(&x) && !fits(&format!("{prefix}{}", flat_x(&x))))
                || matches!(&x, X::Atom(text) if text.contains(['\n', '\r'])) =>
        {
            P::Expression(X::Group(Box::new(x)), place)
        }
        other => other,
    };
    Part {
        prefix,
        value,
        charged: 1,
        close,
    }
}

/// Whether `x`, broken, would continue over lines outside brackets: an
/// operation's operands, which its operators break, under its signs.
fn breaks_bare(x: &X) -> bool {
    match x {
        X::Chain(..) => true,
        X::Unary(_, operand) => breaks_bare(operand),
        X::Atom(_) | X::Call(..) | X::Group(_) | X::Part(_) => false,
    }
}

/// `formulas`' statements, each after the one before it without a blank
/// line.
fn formula_parts(formulas: &[Formula]) -> Vec<Part> {
    formulas
        .iter()
        .enumerate()
        .map(|(index, bound)| formula_part(bound, index > 0))
        .collect()
}

fn bench_parts(bench: &Bench) -> Vec<Part> {
    let mut parts = formula_parts(&bench.formulas);
    parts.extend(bench.fixtures.iter().map(|bound| Part {
        prefix: format!("{} = ", bound.name),
        value: fixture(bound),
        charged: 1,
        close: false,
    }));
    let measurements = bench
        .measurements
        .iter()
        .map(|measured| (quote(&measured.name), instance(measured)))
        .collect();
    parts.push(Part {
        prefix: String::new(),
        value: broken(
            "bench",
            Vec::new(),
            Keywords::new()
                .add("measurements", dict(measurements, true))
                .done(),
        ),
        charged: 0,
        close: false,
    });
    parts
}

fn spec_parts(spec: &Spec) -> Vec<Part> {
    let entries = |entries: Vec<(String, P)>| (!entries.is_empty()).then(|| dict(entries, true));
    let dc_states = spec
        .dc_states
        .iter()
        .map(|state| (quote(&state.name), dc_state(state)))
        .collect();
    let activities = spec
        .activities
        .iter()
        .map(|done| (quote(&done.name), activity(done)))
        .collect();
    let tests = spec
        .tests
        .iter()
        .map(|run| (quote(&run.name), test(run)))
        .collect();
    let mut parts = formula_parts(&spec.formulas);
    parts.push(Part {
        prefix: String::new(),
        value: broken(
            "spec",
            Vec::new(),
            Keywords::new()
                .some("dc_states", entries(dc_states))
                .some("no_dc_state", reason(spec.no_dc_state.as_option()))
                .some("activities", entries(activities))
                .some("no_activity", reason(spec.no_activity.as_option()))
                .some("no_steering", reason(spec.no_steering.as_option()))
                .add("tests", dict(tests, true))
                .done(),
        ),
        charged: 0,
        close: false,
    });
    parts
}

/// The file comment and each statement, a blank line between two but where
/// the later follows closely, a formula after a formula.
fn laid(file_comment: &[String], parts: &[Part]) -> String {
    let mut lines = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        if index > 0 && !part.close {
            lines.push(String::new());
        }
        lines.extend(fmt(&part.value, "", &part.prefix, ""));
    }
    file_format::with_file_comment(file_comment, text(lines))
}

/// What the reader refuses of a model as the format writes it, each at its
/// place, unset for the file: a malformed file comment line, an expression
/// whose canonical text among the brackets the printer writes around it
/// charges more than
/// `MOST_OPERATORS` tokens, as its parentheses, which the canonical text
/// leaves out, closed their operators' charge in the text as written; the
/// canonical text past the guard of tokens or `MOST_LENGTH`. So that a
/// model that reads prints as a text that reads.
pub(crate) fn faults_bench(bench: &Bench) -> Vec<(Place, String)> {
    faults(&bench.file_comment, &bench_parts(bench))
}

/// As [`faults_bench`], of a spec.
pub(crate) fn faults_spec(spec: &Spec) -> Vec<(Place, String)> {
    faults(&spec.file_comment, &spec_parts(spec))
}

fn faults(file_comment: &[String], parts: &[Part]) -> Vec<(Place, String)> {
    let mut found = Vec::new();
    for part in parts {
        charges(&part.value, part.charged, &mut found);
    }
    if let Some(index) = file_comment
        .iter()
        .position(|line| !file_format::is_file_comment_line(line))
    {
        found.push((
            Place::default(),
            format!(
                "file_comment entry {} must be a single line without trailing horizontal whitespace",
                index + 1
            ),
        ));
        return found;
    }
    let printed = laid(file_comment, parts);
    let nesting = format!("a file nests at most {} brackets", read::MOST_NESTING);
    if let Some((_, message)) = read::bounded(
        &printed,
        Mode::Module,
        0,
        Some((read::MOST_NESTING, &nesting)),
    ) && found.is_empty()
    {
        found.push((
            Place::default(),
            format!("as the format writes it, {message}"),
        ));
    }
    if printed.len() > read::MOST_LENGTH {
        found.push((Place::default(), read::too_long(printed.len())));
    }
    found
}

/// Each expression of `p` whose canonical text, after `charged` tokens of
/// the brackets around `p`, is past the guard's charge, at its place.
fn charges(p: &P, charged: usize, found: &mut Vec<(Place, String)>) {
    // A bracket of `p`'s is charged to the level around it, and each of its
    // elements starts a level of its own after it, as a comma does.
    match p {
        P::Call { args, keywords, .. } => {
            for arg in args {
                charges(arg, charged + 1, found);
            }
            for (_, value) in keywords {
                charges(value, charged + 1, found);
            }
        }
        P::List { items, .. } | P::Tuple(items) => {
            for item in items {
                charges(item, charged + 1, found);
            }
        }
        P::Dict { entries, .. } => {
            for (_, value) in entries {
                charges(value, charged + 1, found);
            }
        }
        P::Indexed(value, index) => {
            charges(value, charged, found);
            charges(index, charged + 1, found);
        }
        // A label's `:=` is charged nothing, as a dict entry's `:`.
        P::Label(_, value) => charges(value, charged, found),
        P::Expression(x, place) => {
            if let Some((_, message)) =
                read::bounded(&flat_x(x), Mode::ParenthesizedExpression, charged, None)
            {
                found.push((
                    place.clone(),
                    format!("as the format writes it, without the parentheses that its tree doesn't need, {message}"),
                ));
            }
        }
        P::Text(_) | P::Prose(_) => {}
    }
}

/// The canonical text of `text`, a file of `file`'s kind, read for its
/// shape alone: its words, keywords, literals, names and expressions as
/// trees, with no type's description, no block's schema and no name
/// resolved, as the reader reads it (`read_bench`, `read_spec`). Or the
/// diagnostics of why it doesn't read; or, where the canonical text
/// doesn't read back to the model but for its places and its expressions'
/// texts, why it is left as it is, so that no formatter writes a text that
/// means another or nothing.
pub fn format(text: &str, file: File) -> Result<String, Vec<Diagnostic>> {
    match file {
        File::Bench => {
            let bench = read_bench(text)?;
            let printed = print_bench(&bench);
            let again = read_bench(&printed).map(|again| same_bench(&again, &bench));
            verified(file, printed, again)
        }
        File::Spec => {
            let spec = read_spec(text)?;
            let printed = print_spec(&spec);
            let again = read_spec(&printed).map(|again| same_spec(&again, &spec));
            verified(file, printed, again)
        }
        File::Look => {
            let look = read::read_look(text)?;
            let printed = print_look(&look);
            let again = read::read_look(&printed).map(|again| look_print::same_look(&again, &look));
            verified(file, printed, again)
        }
    }
}

/// `printed`, a canonical text of `file`'s kind, where it read back to its
/// model; else why it is refused.
pub(crate) fn verified(
    file: File,
    printed: String,
    again: Result<bool, Vec<Diagnostic>>,
) -> Result<String, Vec<Diagnostic>> {
    let refused = |why: String| {
        Err(vec![Diagnostic::new(
            file,
            None,
            format!(
                "its canonical text {why}, so it is left as it is: a fault of the format's printer"
            ),
        )])
    };
    match again {
        Ok(true) => Ok(printed),
        Ok(false) => refused("reads back to another model".to_string()),
        Err(diagnostics) => {
            let first = &diagnostics[0];
            let at = first
                .at
                .map(|at| format!(" at {}:{}", at.line, at.column))
                .unwrap_or_default();
            refused(format!("doesn't read{at}: {}", first.message))
        }
    }
}

/// `model` with its places unset and each expression's text its canonical
/// text, which is its tree's.
fn normal_bench(model: &Bench) -> Bench {
    let mut model = model.clone();
    walk::bench(&mut model, &mut |e| e.text = flat_x(&canonical(e)));
    model
}

fn normal_spec(model: &Spec) -> Spec {
    let mut model = model.clone();
    walk::spec(&mut model, &mut |e| e.text = flat_x(&canonical(e)));
    model
}

/// Whether two benches are one but for their places and their
/// expressions' texts, of one tree each.
fn same_bench(a: &Bench, b: &Bench) -> bool {
    normal_bench(a) == normal_bench(b)
}

fn same_spec(a: &Spec, b: &Spec) -> bool {
    normal_spec(a) == normal_spec(b)
}

fn text(lines: Vec<String>) -> String {
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

/// `value` as a string literal: in double quotes, with `"`, `\` and the
/// control characters escaped, as Python's `json.dumps` writes it with
/// `ensure_ascii=False`, as Stick's printer writes one.
pub fn quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `value` as Python's `repr` writes a float: the fewest digits that read
/// back to it, in positional notation from 1e-4 to below 1e16, else in
/// scientific notation, `1e-05`, `1.5e+16`. An infinity is `1e999`, which
/// reads as one, as a float literal past the largest double does.
/// A table's key as its file writes it: a whole number without a point,
/// `0`, else as `float` writes a number.
fn key_number(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 && !(value == 0.0 && value.is_sign_negative()) {
        format!("{}", value as i64)
    } else {
        float(value)
    }
}

pub(crate) fn float(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_string();
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    if value.is_infinite() {
        return format!("{sign}1e999");
    }
    if value == 0.0 {
        return format!("{sign}0.0");
    }
    // Rust's shortest digits that read back, `d.ddde±x`.
    let shortest = format!("{:e}", value.abs());
    let (mantissa, exponent) = shortest.split_once('e').expect("an exponent");
    let exponent: i32 = exponent.parse().expect("an exponent's digits");
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    // Where the decimal point stands after the digits' first.
    let point = exponent + 1;
    let written = if -4 < point && point <= 16 {
        let point = point.unsigned_abs() as usize;
        if exponent < 0 {
            format!("0.{}{digits}", "0".repeat(point))
        } else if point >= digits.len() {
            format!("{digits}{}.0", "0".repeat(point - digits.len()))
        } else {
            format!("{}.{}", &digits[..point], &digits[point..])
        }
    } else {
        let (first, rest) = digits.split_at(1);
        let fraction = if rest.is_empty() {
            String::new()
        } else {
            format!(".{rest}")
        };
        let direction = if exponent < 0 { "-" } else { "+" };
        format!(
            "{first}{fraction}e{direction}{:02}",
            exponent.unsigned_abs()
        )
    };
    format!("{sign}{written}")
}

/// A temperature, in degC: a whole number as an integer, `-40`, where a
/// double holds it exactly, else as a float.
fn temperature(value: f64) -> String {
    const EXACT: f64 = 9_007_199_254_740_992.0;
    if value.fract() == 0.0 && value.abs() < EXACT {
        format!("{}", value as i64)
    } else {
        float(value)
    }
}

// ---------------------------------------------------------------------------
// The layout.
// ---------------------------------------------------------------------------

/// What the printer lays out.
enum P {
    /// `word(args, keyword = value)`, broken even where it fits if `force`.
    Call {
        word: String,
        args: Vec<P>,
        keywords: Vec<(String, P)>,
        force: bool,
    },
    /// `[items]`, broken even where it fits if `force`.
    List { items: Vec<P>, force: bool },
    /// `(items)`, a pair of a piecewise linear waveform's point.
    Tuple(Vec<P>),
    /// `{"key": value}`, its keys quoted, broken even where it fits if
    /// `force`.
    Dict {
        entries: Vec<(String, P)>,
        force: bool,
    },
    /// `value[index]`, a table's dict and its key.
    Indexed(Box<P>, Box<P>),
    /// `name := value`, an entry labelled with its name where it stands, a
    /// test's measure or a fixture's parameter.
    Label(String, Box<P>),
    /// An expression, and where its model stands.
    Expression(X, Place),
    /// A name or a literal, which is never broken.
    Text(String),
    /// A prose string's value, a doc's or a reason's: `"..."`, or a `"""`
    /// block where it is wrap-safe and doesn't fit on its line or holds a
    /// paragraph break (prose.rs).
    Prose(String),
}

/// An expression as the printer lays it out.
enum X {
    /// A literal, a name, a path or a call that is never broken, as
    /// `q("1 V")` and `p()`; or the text of an expression that doesn't
    /// read, as it is.
    Atom(String),
    /// A call of a function with its arguments, `to(x, "m")`.
    Call(String, Vec<X>),
    /// An operand in parentheses, which its precedence needs.
    Group(Box<X>),
    /// `-x`, `+x`.
    Unary(&'static str, Box<X>),
    /// The operands of the outermost operation, of one precedence, each
    /// after the first with its operator: `a * b / c`.
    Chain(Box<X>, Vec<(&'static str, X)>),
    /// A structured call laid out as a [`P`], as `points(...)` in a product
    /// of conditions.
    Part(Box<P>),
}

/// Whether `line` is one line within [`WIDTH`].
fn fits(line: &str) -> bool {
    !line.contains('\n') && line.chars().count() <= WIDTH
}

/// Whether `p` must be broken: a call or a dict that is, and isn't empty, a
/// prose string's block of paragraphs, or one that holds one. A call that
/// holds a prose string that doesn't fit on its own line doesn't fit on
/// one line either, as the call's words and its other arguments stand
/// before it there.
fn forced(p: &P) -> bool {
    match p {
        P::Call {
            args,
            keywords,
            force,
            ..
        } => {
            (*force && !(args.is_empty() && keywords.is_empty()))
                || args.iter().any(forced)
                || keywords.iter().any(|(_, value)| forced(value))
        }
        P::List { items, force } => (*force && !items.is_empty()) || items.iter().any(forced),
        P::Tuple(items) => items.iter().any(forced),
        P::Dict { entries, force } => {
            (*force && !entries.is_empty()) || entries.iter().any(|(_, value)| forced(value))
        }
        P::Indexed(value, index) => forced(value) || forced(index),
        P::Label(_, value) => forced(value),
        P::Prose(value) => {
            #[cfg(test)]
            if AS_WRITTEN.get() {
                return prose::wrap_safe(value);
            }
            prose::wrap_safe(value) && value.contains("\n\n")
        }
        P::Expression(..) | P::Text(_) => false,
    }
}

/// `p`'s lines at `indent`, after `prefix` and before `suffix`.
fn fmt(p: &P, indent: &str, prefix: &str, suffix: &str) -> Vec<String> {
    #[cfg(test)]
    if AS_WRITTEN.get()
        && let P::Prose(value) = p
        && prose::wrap_safe(value)
    {
        return prose::untidy(value, indent, prefix, suffix);
    }
    let one = || format!("{indent}{prefix}{}{suffix}", flat(p));
    if !forced(p) && fits(&one()) {
        return vec![one()];
    }
    let inner = format!("{indent}{INDENT}");
    match p {
        P::Call {
            word,
            args,
            keywords,
            ..
        } if !(args.is_empty() && keywords.is_empty()) => {
            let mut lines = vec![format!("{indent}{prefix}{word}(")];
            for arg in args {
                lines.extend(fmt(arg, &inner, "", ","));
            }
            for (name, value) in keywords {
                lines.extend(fmt(value, &inner, &format!("{name} = "), ","));
            }
            lines.push(format!("{indent}){suffix}"));
            lines
        }
        P::List { items, .. } if !items.is_empty() => {
            let mut lines = vec![format!("{indent}{prefix}[")];
            for item in items {
                lines.extend(fmt(item, &inner, "", ","));
            }
            lines.push(format!("{indent}]{suffix}"));
            lines
        }
        P::Tuple(items) if !items.is_empty() => {
            let mut lines = vec![format!("{indent}{prefix}(")];
            for item in items {
                lines.extend(fmt(item, &inner, "", ","));
            }
            lines.push(format!("{indent}){suffix}"));
            lines
        }
        P::Dict { entries, .. } if !entries.is_empty() => {
            let mut lines = vec![format!("{indent}{prefix}{{")];
            for (key, value) in entries {
                lines.extend(fmt(value, &inner, &format!("{key}: "), ","));
            }
            lines.push(format!("{indent}}}{suffix}"));
            lines
        }
        P::Indexed(value, index) => {
            fmt(value, indent, prefix, &format!("[{}]{suffix}", flat(index)))
        }
        P::Label(name, value) => fmt(value, indent, &format!("{prefix}{name} := "), suffix),
        P::Expression(x, _) => lay_out(x, indent, prefix, suffix),
        // A prose string that doesn't fit on its line or holds a paragraph
        // break, where its block reads back as it.
        P::Prose(value) if prose::wrap_safe(value) => prose::block(value, indent, prefix, suffix),
        _ => vec![one()],
    }
}

/// `p` on one line.
fn flat(p: &P) -> String {
    match p {
        P::Call {
            word,
            args,
            keywords,
            ..
        } => {
            let mut parts: Vec<String> = args.iter().map(flat).collect();
            parts.extend(
                keywords
                    .iter()
                    .map(|(name, value)| format!("{name} = {}", flat(value))),
            );
            format!("{word}({})", parts.join(", "))
        }
        P::List { items, .. } => format!(
            "[{}]",
            items.iter().map(flat).collect::<Vec<_>>().join(", ")
        ),
        P::Tuple(items) => format!(
            "({})",
            items.iter().map(flat).collect::<Vec<_>>().join(", ")
        ),
        P::Dict { entries, .. } => format!(
            "{{{}}}",
            entries
                .iter()
                .map(|(key, value)| format!("{key}: {}", flat(value)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        P::Indexed(value, index) => format!("{}[{}]", flat(value), flat(index)),
        P::Label(name, value) => format!("{name} := {}", flat(value)),
        P::Expression(x, _) => flat_x(x),
        P::Text(text) => text.clone(),
        P::Prose(value) => quote(value),
    }
}

/// `x` on one line.
fn flat_x(x: &X) -> String {
    match x {
        X::Atom(text) => text.clone(),
        X::Call(name, args) => format!(
            "{name}({})",
            args.iter().map(flat_x).collect::<Vec<_>>().join(", ")
        ),
        X::Group(within) => format!("({})", flat_x(within)),
        X::Unary(op, operand) => format!("{op}{}", flat_x(operand)),
        X::Chain(first, rest) => {
            let mut text = flat_x(first);
            for (op, operand) in rest {
                text.push_str(&format!(" {op} {}", flat_x(operand)));
            }
            text
        }
        X::Part(part) => flat(part),
    }
}

/// `x`'s lines at `indent`, after `prefix` and before `suffix`: on one line
/// where it fits; else a call broken after its opening bracket, one
/// argument to a line, and an operation's operands, the first line holding
/// as many as fit and each other on a line of its own after its operator,
/// at the indent of the first, as the brackets around every expression
/// continue it.
fn lay_out(x: &X, indent: &str, prefix: &str, suffix: &str) -> Vec<String> {
    let one = format!("{indent}{prefix}{}{suffix}", flat_x(x));
    if fits(&one) {
        return vec![one];
    }
    let inner = format!("{indent}{INDENT}");
    match x {
        X::Atom(_) => vec![one],
        X::Call(name, args) => {
            let mut lines = vec![format!("{indent}{prefix}{name}(")];
            for arg in args {
                lines.extend(lay_out(arg, &inner, "", ","));
            }
            lines.push(format!("{indent}){suffix}"));
            lines
        }
        X::Group(within) => {
            let mut lines = vec![format!("{indent}{prefix}(")];
            lines.extend(lay_out(within, &inner, "", ""));
            lines.push(format!("{indent}){suffix}"));
            lines
        }
        X::Unary(op, operand) => lay_out(operand, indent, &format!("{prefix}{op}"), suffix),
        X::Chain(first, rest) => {
            // The first line with each count of operands after the first,
            // all but the last, which ends with the suffix.
            let mut heads = vec![format!("{indent}{prefix}{}", flat_x(first))];
            for (op, operand) in &rest[..rest.len() - 1] {
                let head = heads.last().expect("a head");
                heads.push(format!("{head} {op} {}", flat_x(operand)));
            }
            let (mut lines, from) = match heads.iter().rposition(|head| fits(head)) {
                Some(taken) => (vec![heads[taken].clone()], taken),
                None => (lay_out(first, indent, prefix, ""), 0),
            };
            for (index, (op, operand)) in rest.iter().enumerate().skip(from) {
                let last = index + 1 == rest.len();
                lines.extend(lay_out(
                    operand,
                    indent,
                    &format!("{op} "),
                    if last { suffix } else { "" },
                ));
            }
            lines
        }
        X::Part(part) => fmt(part, indent, prefix, suffix),
    }
}

// ---------------------------------------------------------------------------
// Expressions.
// ---------------------------------------------------------------------------

// The precedences of an expression's operations, lowest first, as Python's
// grammar binds them: a sum's terms, a term's factors, a sign's operand, a
// power's base, and an atom.
const SUM: u8 = 1;
const TERM: u8 = 2;
const UNARY: u8 = 3;
const POWER: u8 = 4;
const ATOM: u8 = 5;

/// The precedence of an operator of an expression's.
fn level(op: Operator) -> Option<u8> {
    match op {
        Operator::Add | Operator::Sub => Some(SUM),
        Operator::Mult | Operator::Div => Some(TERM),
        Operator::Pow => Some(POWER),
        _ => None,
    }
}

fn precedence(expr: &Py) -> u8 {
    match expr {
        Py::BinOp(binary) => level(binary.op).unwrap_or(0),
        Py::UnaryOp(_) => UNARY,
        _ => ATOM,
    }
}

/// `expression` as the printer lays it out: from the tree that Ruff's
/// parser reads of its text, as the reader reads it. The reader refuses an
/// expression that the printer can't lay out (expression.rs, `tree`), so
/// every expression of a model that reads prints so; an expression that
/// doesn't read, a GUI's, prints as its text, which reading then refuses,
/// and `None` where it is empty.
fn canonical(expression: &Expression) -> X {
    let text = expression.text.as_str();
    if text.trim().is_empty() {
        return X::Atom("None".to_string());
    }
    // An expression that reads is within the reader's bounds of length,
    // nesting and depth, which bound Ruff's parser and the printer's
    // recursion; statistics are taken wherever they stand, and a look's
    // vectors, `v(net("outp"))`.
    if expression::tree(expression, true).is_err() && expression::look_tree(expression).is_err() {
        return X::Atom(text.to_string());
    }
    let range = TextRange::up_to(TextSize::new(to_u32(text.len())));
    let parsed = ruff_python_parser::parse_parenthesized_expression_range(text, range)
        .expect("an expression that reads parses");
    x(parsed.expr()).expect("an expression that reads lays out")
}

/// The canonical single-line text of `expression`, used by fixture scenes to
/// show an element's written value beside its symbol.
pub fn canonical_expression(expression: &Expression) -> String {
    flat_x(&canonical(expression))
}

/// The canonical text of `expr`, an expression that converts, on one line;
/// or where and why the printer can't write it, which the reader refuses.
pub(crate) fn canonical_text(expr: &Py) -> Result<String, Refusal> {
    x(expr).map(|laid| flat_x(&laid))
}

/// Where, in an expression's text, and why the printer can't write it.
pub(crate) type Refusal = (TextRange, String);

fn refused<T>(expr: &Py) -> Result<T, Refusal> {
    Err((
        expr.range(),
        "the format writes no such expression: it holds numbers, quantities as q(\"0.95 V\"), names, `+ - * / **`, parentheses and calls of the functions".to_string(),
    ))
}

/// `name`, an identifier of an expression's, as Ruff normalizes it, where
/// it reads as itself: not one of Python's own words, which `ｉｆ` is as
/// it normalizes.
fn identifier(name: &str, range: TextRange) -> Result<String, Refusal> {
    match crate::names::identifier_refusal(name) {
        Some(why) => Err((range, why)),
        None => Ok(name.to_string()),
    }
}

/// `expr` as the printer lays it out, where it is of the expressions'
/// syntax: numbers, strings, names, paths, calls by position, signs and
/// `+ - * / **`.
fn x(expr: &Py) -> Result<X, Refusal> {
    match expr {
        Py::NumberLiteral(number) => Ok(X::Atom(match &number.value {
            Number::Int(int) => int.to_string(),
            Number::Float(value) => float(*value),
            Number::Complex { .. } => return refused(expr),
        })),
        // A string of an expression, a quantity's, a unit's or a map's key,
        // is no prose, which alone is written as a block.
        Py::StringLiteral(literal)
            if literal
                .value
                .iter()
                .any(|part| part.flags.is_triple_quoted()) =>
        {
            Err((literal.range, prose::not_prose("a string of an expression")))
        }
        Py::StringLiteral(literal) if !literal.value.is_implicit_concatenated() => {
            Ok(X::Atom(quote(literal.value.to_str())))
        }
        Py::Name(name) => Ok(X::Atom(identifier(&name.id, name.range)?)),
        Py::Attribute(_) | Py::Subscript(_) => path(expr).map(X::Atom),
        Py::Call(call) => {
            let Py::Name(name) = &*call.func else {
                return refused(expr);
            };
            if !call.arguments.keywords.is_empty() {
                return refused(expr);
            }
            let args = call
                .arguments
                .args
                .iter()
                .map(|arg| match arg {
                    Py::Starred(_) => refused(arg),
                    other => x(other),
                })
                .collect::<Result<Vec<X>, Refusal>>()?;
            let name = identifier(&name.id, name.range)?;
            // A quantity, `q("1 V")`, a call of a word, `p()`, and a
            // look's vector, `v(net("outp"))`, are never broken.
            if args.is_empty()
                || name == quantity_from_python::QUANTITY
                || [expression::VOLTAGE, expression::CURRENT].contains(&name.as_str())
            {
                Ok(X::Atom(flat_x(&X::Call(name, args))))
            } else {
                Ok(X::Call(name, args))
            }
        }
        Py::UnaryOp(unary) => {
            let op = match unary.op {
                UnaryOp::USub => "-",
                UnaryOp::UAdd => "+",
                _ => return refused(expr),
            };
            // A sign's operand is a factor: a sign, a power or an atom.
            Ok(X::Unary(op, Box::new(operand(&unary.operand, UNARY)?)))
        }
        Py::BinOp(binary) if binary.op == Operator::Pow => {
            // A power's base is an atom; its exponent a factor, a power
            // that continues the chain, as `**` binds to the right.
            let mut bases = Vec::new();
            let mut node = expr;
            while let Py::BinOp(power) = node
                && power.op == Operator::Pow
            {
                bases.push(operand(&power.left, ATOM)?);
                node = &power.right;
            }
            let mut operands = bases.into_iter();
            let first = operands.next().expect("a base");
            let mut rest: Vec<(&'static str, X)> = operands.map(|base| ("**", base)).collect();
            rest.push(("**", operand(node, UNARY)?));
            Ok(X::Chain(Box::new(first), rest))
        }
        Py::BinOp(binary) => {
            // A sum's or a term's operands, to the left as they bind: each
            // right operand above the operation's precedence, and the
            // leftmost at it or above.
            let Some(level) = level(binary.op) else {
                return refused(expr);
            };
            let mut rest = Vec::new();
            let mut node = expr;
            while let Py::BinOp(operation) = node
                && self::level(operation.op) == Some(level)
            {
                rest.push((symbol(operation.op), operand(&operation.right, level + 1)?));
                node = &operation.left;
            }
            rest.reverse();
            Ok(X::Chain(Box::new(operand(node, level)?), rest))
        }
        _ => refused(expr),
    }
}

/// `expr`, an operand that stands where an operation of `least`'s
/// precedence or above does, in parentheses where it is below.
fn operand(expr: &Py, least: u8) -> Result<X, Refusal> {
    let laid = x(expr)?;
    Ok(if precedence(expr) < least {
        X::Group(Box::new(laid))
    } else {
        laid
    })
}

fn symbol(op: Operator) -> &'static str {
    match op {
        Operator::Add => "+",
        Operator::Sub => "-",
        Operator::Mult => "*",
        Operator::Div => "/",
        _ => "**",
    }
}

/// A path, `loop.phase_margin`, `p().bias_current` or
/// `levels.currents["VDD"]`: its root, a name or a call, then each
/// attribute and key, read without recursing along it.
fn path(expr: &Py) -> Result<String, Refusal> {
    let mut parts = Vec::new();
    let mut base = expr;
    loop {
        match base {
            Py::Attribute(attribute) => {
                parts.push(format!(
                    ".{}",
                    identifier(&attribute.attr.id, attribute.attr.range)?
                ));
                base = &attribute.value;
            }
            Py::Subscript(subscript) => {
                let inner = match &*subscript.slice {
                    // A range of a list's positions, `[1:]`, without a step.
                    Py::Slice(range) if range.step.is_none() => {
                        let bound = |bound: &Option<Box<Py>>| match bound {
                            None => Ok(String::new()),
                            Some(expr) => x(expr).map(|x| flat_x(&x)),
                        };
                        format!("{}:{}", bound(&range.lower)?, bound(&range.upper)?)
                    }
                    other => flat_x(&x(other)?),
                };
                parts.push(format!("[{inner}]"));
                base = &subscript.value;
            }
            Py::Name(_) | Py::Call(_) => break,
            _ => return refused(base),
        }
    }
    parts.push(flat_x(&x(base)?));
    parts.reverse();
    Ok(parts.concat())
}

// ---------------------------------------------------------------------------
// The model.
// ---------------------------------------------------------------------------

fn string(value: &str) -> P {
    P::Text(quote(value))
}

fn expression(expression: &Expression) -> P {
    #[cfg(test)]
    if AS_WRITTEN.get() {
        return P::Expression(X::Atom(expression.text.clone()), Place::default());
    }
    P::Expression(canonical(expression), (*expression.place).clone())
}

#[cfg(test)]
thread_local! {
    /// Whether the printer writes each expression as its text is, so that
    /// the printer's tests make files of untidy expressions to format
    /// (print_tests.rs).
    pub(crate) static AS_WRITTEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// `reference` as its author writes it, never broken.
fn reference(reference: &Reference) -> P {
    P::Text(crate::references::written(reference))
}

/// A reference of `kind`, where the model holds its name alone.
fn reference_of(kind: Kind, name: &str) -> P {
    P::Text(kind.written(name))
}

fn call(word: &str, args: Vec<P>, keywords: Vec<(String, P)>) -> P {
    P::Call {
        word: word.to_string(),
        args,
        keywords,
        force: false,
    }
}

/// A call that is always broken.
fn broken(word: &str, args: Vec<P>, keywords: Vec<(String, P)>) -> P {
    P::Call {
        word: word.to_string(),
        args,
        keywords,
        force: true,
    }
}

fn list(items: Vec<P>, force: bool) -> P {
    P::List { items, force }
}

fn dict(entries: Vec<(String, P)>, force: bool) -> P {
    P::Dict { entries, force }
}

/// A call's keywords, in its word's signature's order (read.rs), and its
/// doc last.
struct Keywords(Vec<(String, P)>);

impl Keywords {
    fn new() -> Keywords {
        Keywords(Vec::new())
    }

    fn add(mut self, name: &str, value: P) -> Keywords {
        self.0.push((name.to_string(), value));
        self
    }

    /// `value` where it is given.
    fn some(self, name: &str, value: Option<P>) -> Keywords {
        match value {
            Some(value) => self.add(name, value),
            None => self,
        }
    }

    /// The keywords, and the entry's `doc` last where it has one, which is
    /// prose.
    fn doc(self, doc: &str) -> Vec<(String, P)> {
        self.some(
            crate::names::DOC,
            (!doc.is_empty()).then(|| P::Prose(doc.to_string())),
        )
        .0
    }

    fn done(self) -> Vec<(String, P)> {
        self.0
    }
}

/// A reason for a hook that a spec lacks, which is prose.
fn reason(reason: Option<&Reason>) -> Option<P> {
    reason.map(|reason| P::Prose(reason.why.clone()))
}

/// A fixture by its name, as `file` names it, `follower` or
/// `bench().follower`, or given its parameters, `testbench(...)` of it.
fn fixture_use(used: &FixtureUse, file: File) -> P {
    let name = match file {
        File::Bench => used.fixture.name.clone(),
        File::Spec | File::Look => format!("bench().{}", used.fixture.name),
    };
    if used.parameters.is_empty() {
        return P::Text(name);
    }
    call(
        "testbench",
        vec![P::Text(name)],
        used.parameters
            .iter()
            .map(|binding| (binding.name.clone(), expression(&binding.value)))
            .collect(),
    )
}

fn grid_point(point: &GridPoint) -> P {
    P::Text(format!("({}, {})", point.x, point.y))
}

fn wire_step(step: &WireStep) -> P {
    match &step.kind {
        Some(wire_step::Kind::Connection(connection)) => reference_of(
            written_kind(connection),
            &circuit_references::connection(&connection.part, &connection.name),
        ),
        Some(wire_step::Kind::Point(point)) => grid_point(point),
        Some(wire_step::Kind::TrackX(v)) => P::Text(format!("x({v})")),
        Some(wire_step::Kind::TrackY(v)) => P::Text(format!("y({v})")),
        None => P::Text("None".to_string()),
    }
}

fn wire(wire: &Wire) -> P {
    call(
        "wire",
        vec![
            reference_of(Kind::Net, &wire.net),
            list(wire.steps.iter().map(wire_step).collect(), false),
        ],
        Keywords::new().doc(&wire.doc),
    )
}

fn label(label: &Label) -> P {
    let at = match &label.at {
        Some(label::At::Connection(connection)) => reference_of(
            written_kind(connection),
            &circuit_references::connection(&connection.part, &connection.name),
        ),
        Some(label::At::Point(point)) => grid_point(point),
        None => P::Text("None".to_string()),
    };
    let side = match label.side.as_known() {
        Some(LabelSide::TOP) => Some(string("top")),
        Some(LabelSide::BOTTOM) => Some(string("bottom")),
        Some(LabelSide::LEFT) => Some(string("left")),
        Some(LabelSide::RIGHT) => Some(string("right")),
        Some(LabelSide::LABEL_SIDE_UNSPECIFIED) | None => None,
    };
    call(
        "label",
        vec![reference_of(Kind::Net, &label.net)],
        Keywords::new()
            .add("at", at)
            .some("side", side)
            .doc(&label.doc),
    )
}

fn fixture(fixture: &Fixture) -> P {
    let parameters = (!fixture.parameters.is_empty()).then(|| {
        list(
            fixture
                .parameters
                .iter()
                .map(|parameter| {
                    let declared =
                        call("parameter", vec![string(&parameter.dimension)], Vec::new());
                    P::Label(parameter.name.clone(), Box::new(declared))
                })
                .collect(),
            false,
        )
    });
    let elements = fixture
        .elements
        .iter()
        .map(|drawn| (quote(&drawn.name), element(drawn)))
        .collect();
    let wires =
        (!fixture.wires.is_empty()).then(|| list(fixture.wires.iter().map(wire).collect(), true));
    let labels = (!fixture.labels.is_empty())
        .then(|| list(fixture.labels.iter().map(label).collect(), true));
    let keywords = Keywords::new()
        .some("parameters", parameters)
        .add("ground", reference(&fixture.ground))
        .add("elements", dict(elements, true))
        .some("wires", wires)
        .some("labels", labels);
    broken("fixture", Vec::new(), keywords.doc(&fixture.doc))
}

fn element(element: &Element) -> P {
    let (word, args, keywords) = match &element.kind {
        Some(element::Kind::Dut(_)) => ("dut", Vec::new(), Keywords::new()),
        Some(element::Kind::VoltageSource(source)) => (
            "vsource",
            vec![expression(&source.dc)],
            source_keywords(source),
        ),
        Some(element::Kind::CurrentSource(source)) => (
            "isource",
            vec![expression(&source.dc)],
            source_keywords(source),
        ),
        Some(element::Kind::Resistor(passive)) => (
            "resistor",
            vec![expression(&passive.value)],
            Keywords::new(),
        ),
        Some(element::Kind::Capacitor(passive)) => (
            "capacitor",
            vec![expression(&passive.value)],
            Keywords::new(),
        ),
        Some(element::Kind::Inductor(passive)) => (
            "inductor",
            vec![expression(&passive.value)],
            Keywords::new(),
        ),
        // Its gate, the block under test, a child of it by its name where it
        // names one, and the input that its copies chain, where it names
        // one.
        Some(element::Kind::Driver(driver)) => (
            "driver",
            vec![call("dut", Vec::new(), Vec::new())],
            Keywords::new()
                .some("child", driver.child.as_option().map(reference))
                .some(
                    "input",
                    driver.input.as_option().map(|input| string(&input.name)),
                ),
        ),
        // Its four values by keyword, in their signature's order.
        Some(element::Kind::Switch(switch)) => (
            "switch",
            Vec::new(),
            elements::switch_values(switch)
                .into_iter()
                .fold(Keywords::new(), |keywords, (value, written)| {
                    keywords.add(value.keyword, expression(written))
                }),
        ),
        Some(element::Kind::Vcvs(controlled)) => {
            ("vcvs", vec![expression(&controlled.value)], Keywords::new())
        }
        Some(element::Kind::Vccs(controlled)) => {
            ("vccs", vec![expression(&controlled.value)], Keywords::new())
        }
        None => return P::Text("None".to_string()),
    };
    let keywords = keywords
        .some("at", element.at.as_option().map(grid_point))
        .some("flip", element.flip.then(|| P::Text("True".to_string())))
        .some(
            "turn",
            (element.turn != 0).then(|| P::Text(element.turn.to_string())),
        )
        .doc(&element.doc);
    call(word, args, keywords)
}

/// A source's keywords: its AC magnitude and its waveform in a transient,
/// where it has them (transient.rs).
fn source_keywords(source: &Source) -> Keywords {
    let transient = source.transient.as_ref().map(|transient| match transient {
        source::Transient::Pulse(pulse) => call(
            transient::PULSE,
            transient::pulse_levels(pulse)
                .into_iter()
                .map(expression)
                .collect(),
            transient::pulse_times(pulse)
                .into_iter()
                .fold(Keywords::new(), |keywords, (name, value)| {
                    keywords.add(name, expression(value))
                })
                .done(),
        ),
        source::Transient::PiecewiseLinear(waveform) => call(
            transient::PIECEWISE_LINEAR,
            vec![list(
                transient::piecewise_linear_points(waveform)
                    .into_iter()
                    .map(|(time, value)| P::Tuple(vec![expression(time), expression(value)]))
                    .collect(),
                false,
            )],
            Vec::new(),
        ),
    });
    Keywords::new()
        .some("ac", source.ac.as_option().map(expression))
        .some("ac_phase", source.ac_phase.as_option().map(expression))
        .some("transient", transient)
}

/// An instance: its type's parameters in the model's order, as the
/// formatter knows no type's fields, then `at` and `doc`.
fn instance(instance: &Instance) -> P {
    instance_in(instance, File::Bench)
}

/// An instance as `file` writes it, its fixture by its name there (`fixture_use`).
fn instance_in(instance: &Instance, file: File) -> P {
    let keywords = arguments(&instance.arguments);
    call(
        &instance.r#type.name,
        vec![fixture_use(&instance.fixture, file)],
        keywords
            .some(crate::names::AT, instance.at.as_option().map(pvt))
            .doc(&instance.doc),
    )
}

/// A type's parameters, each by its keyword, in the model's order.
fn arguments(arguments: &[crate::model::Argument]) -> Keywords {
    let mut keywords = Keywords::new();
    for argument in arguments {
        let value = match &argument.value {
            Some(argument::Value::Expression(value)) => expression(value),
            Some(argument::Value::Reference(name)) => reference(name),
            Some(argument::Value::References(names)) => {
                list(names.names.iter().map(reference).collect(), false)
            }
            Some(argument::Value::Expressions(values)) => {
                list(values.values.iter().map(expression).collect(), false)
            }
            Some(argument::Value::Flag(flag)) => {
                P::Text(if flag.value { "True" } else { "False" }.to_string())
            }
            Some(argument::Value::SourcesFor(sf)) => call(
                "sources_for",
                vec![
                    reference(&sf.group),
                    list(sf.sources.iter().map(reference).collect(), false),
                ],
                Keywords::new()
                    .add("terminal", string(&sf.terminal.name))
                    .done(),
            ),
            None => P::Text("None".to_string()),
        };
        keywords = keywords.add(&argument.name, value);
    }
    keywords
}

fn pvt(over: &ConditionOverride) -> P {
    call(
        "pvt",
        Vec::new(),
        Keywords::new()
            .some("corner", over.corner.as_option().map(|c| string(&c.name)))
            .some(
                "temperature",
                over.temperature.map(|t| P::Text(temperature(t))),
            )
            .some("supply", over.supply.map(|s| P::Text(float(s))))
            .done(),
    )
}

fn dc_state(state: &DcState) -> P {
    call(
        "dc_state",
        vec![fixture_use(&state.fixture, File::Spec)],
        Keywords::new()
            .some(
                "typical",
                state.typical.then(|| P::Text("True".to_string())),
            )
            .some("steered", state.steered.as_option().map(reference))
            .doc(&state.doc),
    )
}

/// An activity: its steered ports a string where it is one, as a DC
/// state's is, else a list, so that the printer adds no bracket that its
/// text lacks.
fn activity(activity: &Activity) -> P {
    let steered = match &activity.steered[..] {
        [] => None,
        [port] => Some(reference(port)),
        ports => Some(list(ports.iter().map(reference).collect(), false)),
    };
    call(
        "activity",
        vec![fixture_use(&activity.fixture, File::Spec)],
        Keywords::new()
            .add("stop", expression(&activity.stop))
            .add("step", expression(&activity.step))
            .some("max_step", activity.max_step.as_option().map(expression))
            .add("period", expression(&activity.period))
            .some("steered", steered)
            .doc(&activity.doc),
    )
}

/// A product of `axes`, as an expression's chain of `*`; none where it has
/// none.
fn product(axes: &[Axis]) -> Option<X> {
    let (first, rest) = axes.split_first()?;
    let first = axis(first);
    if rest.is_empty() {
        return Some(first);
    }
    let rest = rest.iter().map(|other| ("*", axis(other))).collect();
    Some(X::Chain(Box::new(first), rest))
}

/// A sum of products of axes, `a * b + c * d`: the first product, `axes`,
/// then each that it adds, `added`, as an expression's chain of `+` of
/// chains of `*`; none where it has no first.
fn sum(axes: &[Axis], added: &[Conditions]) -> Option<X> {
    let first = product(axes)?;
    let rest: Vec<(&'static str, X)> = added
        .iter()
        .filter_map(|found| product(&found.axes))
        .map(|x| ("+", x))
        .collect();
    if rest.is_empty() {
        return Some(first);
    }
    Some(X::Chain(Box::new(first), rest))
}

fn after_layout(after: &AfterLayout) -> P {
    let conditions = sum(&after.conditions, &after.added).map(|x| {
        let place = (*after.conditions[0].place).clone();
        P::Expression(x, place)
    });
    let samples = (after.samples > 0).then(|| P::Text(after.samples.to_string()));
    let pdks = (!after.pdks.is_empty())
        .then(|| list(after.pdks.iter().map(|p| string(&p.name)).collect(), false));
    call(
        "after_layout",
        Vec::new(),
        Keywords::new()
            .some("conditions", conditions)
            .some("samples", samples)
            .some("pdks", pdks)
            .some("why", reason(after.why.as_option()))
            .done(),
    )
}

fn test(test: &Test) -> P {
    let conditions = sum(&test.conditions, &test.added).map(|x| {
        let place = (*test.conditions[0].place).clone();
        P::Expression(x, place)
    });
    let measures = (!test.measures.is_empty()).then(|| {
        list(
            test.measures
                .iter()
                .map(|read| P::Label(read.name.clone(), Box::new(measure(read))))
                .collect(),
            false,
        )
    });
    let derived = (!test.derived.is_empty()).then(|| {
        list(
            test.derived
                .iter()
                .map(|entry| P::Label(entry.name.clone(), Box::new(derived_value(entry))))
                .collect(),
            false,
        )
    });
    // A reading's mark first, where it is seen beside the test's name: its
    // conditions, as a test's own are printed, or `True`.
    let run_only =
        test.run_only
            .as_option()
            .map(|marked| match sum(&marked.conditions, &marked.added) {
                Some(x) => P::Expression(x, (*marked.conditions[0].place).clone()),
                None => P::Text("True".to_string()),
            });
    broken(
        "test",
        Vec::new(),
        Keywords::new()
            .some("run_only", run_only)
            .some("conditions", conditions)
            .some("measures", measures)
            .some("derived", derived)
            .some(
                "after_layout",
                test.after_layout.as_option().map(after_layout),
            )
            .add(
                "expect",
                list(test.expectations.iter().map(expectation).collect(), false),
            )
            .doc(&test.doc),
    )
}

fn derived_value(entry: &Derived) -> P {
    let inner = expression(&entry.value);
    let over = reduced_over(entry.over.as_option(), entry.per.as_option());
    if entry.sum {
        call("sum", vec![inner], Vec::new())
    } else if entry.greatest {
        call("greatest", vec![inner], over)
    } else if entry.least {
        call("least", vec![inner], over)
    } else if entry.peak_to_peak {
        call("peak_to_peak", vec![inner], over)
    } else if entry.greatest_to_least_ratio {
        call("greatest_to_least_ratio", vec![inner], over)
    } else {
        inner
    }
}

/// A reduction over conditions' keywords, `over` and then `per`, each set
/// one written as `axis_names` writes it; none of a reduction across a
/// collection.
fn reduced_over(over: Option<&AxisNames>, per: Option<&AxisNames>) -> Vec<(String, P)> {
    Keywords::new()
        .some("over", over.map(axis_names))
        .some("per", per.map(axis_names))
        .done()
}

/// Axes' names as `over` or `per` writes them: a formula of them by its
/// name, one name as a string, several as a list of strings.
fn axis_names(axes: &AxisNames) -> P {
    if let Some(formula) = axes.formula.as_option() {
        return P::Text(formula.name.clone());
    }
    match axes.names.as_slice() {
        [one] => string(&one.name),
        several => list(
            several.iter().map(|name| string(&name.name)).collect(),
            false,
        ),
    }
}

/// An axis of conditions, as an expression's call: a temperature in degC
/// as [`temperature`] writes it, a supply's fraction as a float, an axis of
/// the block's own its name and its values as their expressions print; or a
/// formula of conditions, by its name.
fn axis(axis: &Axis) -> X {
    let (word, args): (&str, Vec<X>) = match &axis.kind {
        Some(axis::Kind::Formula(name)) => return X::Atom(name.name.clone()),
        Some(axis::Kind::Corners(names)) => (
            "corners",
            names
                .names
                .iter()
                .map(|n| X::Atom(quote(&n.name)))
                .collect(),
        ),
        Some(axis::Kind::PassiveCorners(names)) => (
            "passive_corners",
            names
                .names
                .iter()
                .map(|n| X::Atom(quote(&n.name)))
                .collect(),
        ),
        Some(axis::Kind::Temperatures(numbers)) => (
            "temperatures",
            numbers
                .values
                .iter()
                .map(|value| X::Atom(temperature(*value)))
                .collect(),
        ),
        Some(axis::Kind::Supplies(numbers)) => (
            "supplies",
            numbers
                .values
                .iter()
                .map(|value| X::Atom(float(*value)))
                .collect(),
        ),
        // An axis of the block's own, its name and then each value as its
        // expression prints, `q("5e-6 A")`.
        Some(axis::Kind::Sweep(sweep)) => (
            "sweep",
            std::iter::once(X::Atom(quote(&sweep.name.name)))
                .chain(sweep.values.iter().map(canonical))
                .collect(),
        ),
        // A table of points, `points("transition", columns = [...], rows = [...])`.
        Some(axis::Kind::Points(points)) => {
            let columns = list(
                points.columns.iter().map(|c| string(&c.name)).collect(),
                false,
            );
            let rows = list(
                points
                    .rows
                    .iter()
                    .map(|row| list(row.values.iter().map(expression).collect(), false))
                    .collect(),
                false,
            );
            return X::Part(Box::new(call(
                "points",
                vec![string(&points.name.name)],
                Keywords::new()
                    .add("columns", columns)
                    .add("rows", rows)
                    .done(),
            )));
        }
        None => return X::Atom("None".to_string()),
    };
    if args.is_empty() {
        X::Atom(format!("{word}()"))
    } else {
        X::Call(word.to_string(), args)
    }
}

fn measure(measure: &Measure) -> P {
    let instance = P::Text(format!("bench().{}", measure.instance.name));
    match &measure.population {
        None => instance,
        Some(measure::Population::MonteCarlo(samples)) => call(
            "monte_carlo",
            vec![instance],
            Keywords::new()
                .add("samples", P::Text(samples.samples.to_string()))
                .done(),
        ),
        Some(measure::Population::Gradients(_)) => call("gradients", vec![instance], Vec::new()),
    }
}

fn expectation(expectation: &Expectation) -> P {
    // A bound of each key's own, `each(point.weights)`.
    let bound = |found: &Expression| {
        if found.each {
            call("each", vec![expression(found)], Vec::new())
        } else {
            expression(found)
        }
    };
    // A band's kind, its keyword and its tolerance.
    let mut band = None;
    let (word, limits) = match &expectation.limit {
        Some(expectation::Limit::IsTrue(_)) => ("is_true", Vec::new()),
        Some(expectation::Limit::AtLeast(limit)) => ("at_least", vec![bound(limit)]),
        Some(expectation::Limit::AtMost(limit)) => ("at_most", vec![bound(limit)]),
        Some(expectation::Limit::Between(range)) => {
            ("between", vec![bound(&range.low), bound(&range.high)])
        }
        Some(expectation::Limit::Within(tolerance)) => {
            band = match &tolerance.by {
                Some(tolerance::By::Absolute(by)) => Some((names::ABSOLUTE, bound(by))),
                Some(tolerance::By::Relative(by)) => Some((names::RELATIVE, bound(by))),
                Some(tolerance::By::Factor(by)) => Some((names::FACTOR, bound(by))),
                None => None,
            };
            ("within", vec![bound(&tolerance.target)])
        }
        None => return P::Text("None".to_string()),
    };
    // Several figures, each held apart: a dict written in the file, its
    // entries in their order, or a map of a measure's figures.
    let value = if expectation.each && !expectation.entries.is_empty() {
        let entries = expectation
            .entries
            .iter()
            .map(|entry| (quote(&entry.name), expression(&entry.value)))
            .collect();
        call("each", vec![dict(entries, false)], Vec::new())
    } else if expectation.each {
        call("each", vec![expression(&expectation.value)], Vec::new())
    } else if expectation.every {
        call("worst", vec![expression(&expectation.value)], Vec::new())
    } else if expectation.sum {
        call("sum", vec![expression(&expectation.value)], Vec::new())
    } else if expectation.greatest {
        call(
            "greatest",
            vec![expression(&expectation.value)],
            reduced_over(expectation.over.as_option(), expectation.per.as_option()),
        )
    } else if expectation.least {
        call(
            "least",
            vec![expression(&expectation.value)],
            reduced_over(expectation.over.as_option(), expectation.per.as_option()),
        )
    } else if expectation.peak_to_peak {
        call(
            "peak_to_peak",
            vec![expression(&expectation.value)],
            reduced_over(expectation.over.as_option(), expectation.per.as_option()),
        )
    } else if expectation.greatest_to_least_ratio {
        call(
            "greatest_to_least_ratio",
            vec![expression(&expectation.value)],
            reduced_over(expectation.over.as_option(), expectation.per.as_option()),
        )
    } else {
        expression(&expectation.value)
    };
    let mut args = vec![value];
    args.extend(limits);
    let keywords = match band {
        Some((name, by)) => Keywords::new().add(name, by),
        None => Keywords::new(),
    };
    call(
        word,
        args,
        keywords
            .add("label", string(&expectation.label))
            .some(
                "holds",
                expectation
                    .holds
                    .as_option()
                    .map(|holds| string(&holds.name)),
            )
            .doc(&expectation.doc),
    )
}
