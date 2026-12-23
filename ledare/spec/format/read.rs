// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Reading: a bench file's or a spec file's text to its model, or every
//! diagnostic of reading it, each at its place. Reading knows the format's
//! words and the shape of each, and that every expression converts; it
//! knows no block, fixture or type, which the checker reads (check.rs).
//! Ruff's syntax tree stays in this module, expression.rs and print.rs.
//!
//! A word of the format stands before `(` alone, with its brackets, a
//! keyword before `=` inside a call, and any other bare name is one that
//! the file binds, as in Stick (docs/stick_format.md, "Words, keywords and
//! names"): a bench binds its fixtures at its top, `follower =
//! fixture(...)`, and its measurements read them by name; a fixture's
//! parameters and a test's measures are labelled where they stand, as
//! Stick labels a thing, `curve := bench().transfer_curve`. The model keeps
//! leading comments as the file comment and entry notes as `doc`. A doc and a
//! reason are prose, a `"..."` string or a `"""` block read as its words
//! (prose.rs); any other string is a `"..."` string.

use std::collections::BTreeSet;

use buffa::{EnumValue, MessageField};
use circuit_references::ConnectionForm;
use formulas::reference::{Shape, malformed, shape};
use reference_kinds::{Given, Kind, Reach, Reference as Named, Wanted};
use ruff_python_ast::token::TokenKind;
use ruff_python_ast::{
    Expr as Py, ExprCall, ModModule, Number, PySourceType, Stmt, StmtAssign, StringFlags, UnaryOp,
};
use ruff_python_parser::{Mode, Parsed, parse_unchecked_source};
use ruff_text_size::{Ranged, TextRange};

use crate::diagnostic::{At, Diagnostic, File, Lines, listed, to_u32};
use crate::elements::SWITCH_VALUES;
use crate::expression;
use crate::formulas::AXES;
use crate::model::{
    Activity, AfterLayout, Argument, Axis, AxisNames, Bench, Binding, Case, ConditionOverride,
    Conditions, ConnectionRef, Controlled, DcState, Derived, Driver, Dut, Element, Expectation,
    Expression, Expressions, Fixture, FixtureParameter, FixtureUse, Flag, Formula, Gradients,
    GridPoint, Instance, Keyed, Label, LabelSide, Measure, MonteCarlo, Names, Numbers, Passive,
    PiecewiseLinear, PiecewiseLinearPoint, Place, PointRow, Points, Pulse, Range, Reason,
    Reference, References, RunOnly, Source, SourcesFor, Spec, Sweep, Switch, Table, Test,
    Tolerance, Wire, WireStep, argument, axis, element, expectation, formula, label, measure,
    source, tolerance, wire_step,
};
use crate::names::{self, Key};
use crate::print;
use crate::prose;
use crate::ratios::GREATEST_TO_LEAST_RATIO;
use crate::references;
use crate::roles::ElementKind;
use crate::transient::{self, PULSE_TIMES};

/// A look file's reading, which reads with this module's reader
/// (proposals/done/looks.md, step 3).
#[path = "look_read.rs"]
mod look_read;

pub use look_read::read_look;
pub(crate) use look_read::{
    GROUPED, MASKED, ONE_POPULATION, UNLABELLED, WITHOUT_NONE, group_list, mask_listed_refusal,
    named_refusal, simulated_name,
};

/// The largest file that reading takes, in bytes, as it is written, which
/// bounds the parser's work, and as the format writes it, which bounds the
/// model, so that a file that reads prints as one that reads: a bench is a
/// few kilobytes.
pub const MOST_LENGTH: usize = 256 * 1024;

/// The most brackets that a file nests: a bench's words nest four or five,
/// and an expression in one at most `quantity_from_python::MOST_NESTING`.
pub const MOST_NESTING: usize = 64;

/// The most tokens that may deepen a tree that an expression and the
/// brackets around it hold between their commas: every token but a name, a
/// number, a string or `True`, `False` and `None`, which are leaves, a comma,
/// a closing bracket, a newline or a comment, a keyword argument's `=`, a
/// dict entry's `:` and a label's `:=` in a list. Each operator, `.`, `if`
/// and `else`, `lambda`, `not`, `and`, `or`, a comparison and each opening
/// bracket, of a call, a subscript, a group or a collection, is charged, as
/// a chain of any of them is a chain of nodes, some of which Ruff's parser
/// reads by recursion, so that no construct is left out by being named, and
/// neither the parsing nor the tree's dropping recurses deeply. More than
/// an expression's depth, `quantity::evaluator::MOST_DEPTH`, allows, so
/// that it refuses only what would be refused anyway; the OTA's files
/// charge at most 12. At this budget and `MOST_NESTING`, reading a spec
/// takes at most 544 KiB of stack in the tests' fastbuild, of a chain of
/// starred arguments' nested calls, where a test's thread has 2 MiB.
pub const MOST_OPERATORS: usize = 256;

/// Reads `text`, a bench file: its model, or every diagnostic of reading it,
/// in the order of the text.
pub fn read_bench(text: &str) -> Result<Bench, Vec<Diagnostic>> {
    let mut reader = Reader::new(text, File::Bench);
    let bench = reader.bench_file();
    let bench = reader.done(bench)?;
    within(text, File::Bench, print::faults_bench(&bench))?;
    Ok(bench)
}

/// Reads `text`, a spec file: its model, or every diagnostic of reading it,
/// in the order of the text.
pub fn read_spec(text: &str) -> Result<Spec, Vec<Diagnostic>> {
    let mut reader = Reader::new(text, File::Spec);
    let spec = reader.spec_file();
    let spec = reader.done(spec)?;
    within(text, File::Spec, print::faults_spec(&spec))?;
    Ok(spec)
}

/// That `text`, a file of `file`'s kind, is within the guards as the
/// format writes it, as it was as written, but for `faults`, each at its
/// expression's place, else at the file's start: so that whatever reads
/// prints as what reads.
fn within(text: &str, file: File, faults: Vec<(Place, String)>) -> Result<(), Vec<Diagnostic>> {
    if faults.is_empty() {
        return Ok(());
    }
    let start = Lines::new(text).at(0, 0);
    Err(faults
        .into_iter()
        .map(|(place, message)| {
            Diagnostic::new(file, Some(At::of(&place).unwrap_or(start)), message)
        })
        .collect())
}

/// A call's arguments bound to a word's signature, and its doc, empty where
/// it has none.
struct Bound<'e> {
    positional: Vec<&'e Py>,
    keywords: Vec<(&'e str, TextRange, &'e Py)>,
    doc: String,
}

impl<'e> Bound<'e> {
    fn keyword(&self, name: &str) -> Option<&'e Py> {
        self.keywords
            .iter()
            .find(|(keyword, _, _)| *keyword == name)
            .map(|(_, _, value)| *value)
    }
}

/// A word's signature: its positional parameters (at least `least`), and
/// its keywords, each whether it must be written, in the order in which the
/// printer writes them (print.rs); `others` where it takes
/// keywords of any name, a type's parameters or a fixture's; and `doc` where
/// it is an entry, which takes a doc as its last keyword. Where it takes
/// both, as an instance does, `doc` is the format's, and a type's parameters
/// have no field of that name (`names::INSTANCE`); where it takes others
/// and no doc, as `testbench(...)` does, `doc` is a keyword as any other.
struct Signature {
    least: usize,
    most: usize,
    keywords: &'static [(&'static str, bool)],
    others: bool,
    doc: bool,
}

const fn signature(
    least: usize,
    most: usize,
    keywords: &'static [(&'static str, bool)],
) -> Signature {
    Signature {
        least,
        most,
        keywords,
        others: false,
        doc: false,
    }
}

/// An entry's signature, which takes a doc besides.
const fn entry(least: usize, most: usize, keywords: &'static [(&'static str, bool)]) -> Signature {
    Signature {
        doc: true,
        ..signature(least, most, keywords)
    }
}

struct Reader<'t> {
    text: &'t str,
    file: File,
    lines: Lines<'t>,
    diagnostics: Vec<Diagnostic>,
    file_comment: Vec<String>,
}

impl<'t> Reader<'t> {
    fn new(text: &'t str, file: File) -> Reader<'t> {
        Reader {
            text,
            file,
            lines: Lines::new(text),
            diagnostics: Vec::new(),
            file_comment: Vec::new(),
        }
    }

    fn at(&self, range: TextRange) -> At {
        self.lines
            .at(range.start().to_usize(), range.end().to_usize())
    }

    fn place(&self, range: TextRange) -> Place {
        self.at(range).place()
    }

    fn error(&mut self, range: TextRange, message: impl Into<String>) {
        let at = self.at(range);
        self.diagnostics
            .push(Diagnostic::new(self.file, Some(at), message));
    }

    fn fail<T>(&mut self, range: TextRange, message: impl Into<String>) -> Option<T> {
        self.error(range, message);
        None
    }

    /// Why `id`, an identifier as Ruff normalizes the text at `range`, can't
    /// be a name, if it can't, in the words of the text as written: `ｉｆ`
    /// reads as `if`.
    fn identifier_refusal(&self, id: &str, range: TextRange) -> Option<String> {
        names::identifier_refusal(id)?;
        let written = &self.text[range.start().to_usize()..range.end().to_usize()];
        names::identifier_refusal(written)
    }

    fn done<T>(mut self, read: Option<T>) -> Result<T, Vec<Diagnostic>> {
        match read {
            Some(read) if self.diagnostics.is_empty() => Ok(read),
            _ => {
                self.diagnostics
                    .sort_by_key(|d| d.at.map(|at| (at.start, at.end)));
                Err(self.diagnostics)
            }
        }
    }

    /// Whether the file is small and shallow enough for Ruff's parser to
    /// read without deep recursion: within `MOST_LENGTH`, `MOST_NESTING` and
    /// `MOST_OPERATORS`, which its tokens show, as the lexer recurses
    /// nowhere.
    fn guard(&mut self) -> bool {
        if self.text.len() > MOST_LENGTH {
            let at = TextRange::new(0.into(), 0.into());
            self.error(at, too_long(self.text.len()));
            return false;
        }
        let nesting = format!("a file nests at most {MOST_NESTING} brackets");
        match bounded(self.text, Mode::Module, 0, Some((MOST_NESTING, &nesting))) {
            Some((range, message)) => {
                self.error(range, message);
                false
            }
            None => true,
        }
    }

    /// The file parsed, where it is within the guard's bounds and of
    /// Python's syntax. Keeps the leading comment lines and refuses comments
    /// elsewhere at their places.
    fn parsed(&mut self) -> Option<Parsed<ModModule>> {
        if !self.guard() {
            return None;
        }
        let (file_comment, comment_end) = file_format::read_file_comment(self.text);
        self.file_comment = file_comment;
        let parsed = parse_unchecked_source(self.text, PySourceType::Python);
        for token in parsed.tokens().iter() {
            if token.kind() == TokenKind::Comment && token.range().start().to_usize() >= comment_end
            {
                self.error(token.range(), COMMENT);
            }
        }
        let mut syntax = false;
        for error in parsed.errors() {
            self.error(
                error.location,
                format!("Python syntax error: {}", error.error),
            );
            syntax = true;
        }
        for error in parsed.unsupported_syntax_errors() {
            self.error(error.range, format!("Python syntax error: {error}"));
            syntax = true;
        }
        (!syntax).then_some(parsed)
    }

    /// A file's top, `word` its call's word, `bench` or `spec`: its
    /// formulas, each bound to its name, `reference = condition().vdd / 2`;
    /// of a bench, its fixtures after them, each `follower = fixture(...)`;
    /// and then its one call of `word`, which `read` reads. Each name is
    /// bound once, and nothing else stands at the top.
    fn top<T>(
        &mut self,
        word: &str,
        read: fn(&mut Self, &ExprCall) -> Option<T>,
    ) -> Option<(Vec<Formula>, Vec<Fixture>, T)> {
        let parsed = self.parsed()?;
        let bench = self.file == File::Bench;
        let shape = if bench {
            "a bench file binds its formulas, each as name = <expression>, then its fixtures, each as follower = fixture(...), and then calls bench(...): it has no other statement".to_string()
        } else {
            format!(
                "a {word} file binds its formulas, each as name = <expression>, and then calls {word}(...): it has no other statement"
            )
        };
        let mut formulas = Vec::new();
        let mut fixtures: Vec<Fixture> = Vec::new();
        let mut bound: Vec<String> = Vec::new();
        let mut first_fixture: Option<String> = None;
        // The formulas of conditions bound so far, which a formula that
        // names one is too.
        let mut conditions: Vec<String> = Vec::new();
        let mut found = None;
        let mut ok = true;
        for statement in &parsed.syntax().body {
            match statement {
                Stmt::Assign(assign) => {
                    if found.is_some() {
                        let what = if is_fixture(&assign.value) {
                            "a fixture"
                        } else {
                            "a formula"
                        };
                        self.error(
                            assign.range,
                            format!("{what} is bound at the top of the file, above {word}(...)"),
                        );
                        ok = false;
                        continue;
                    }
                    let Some((id, range)) = self.binding(assign, &mut bound) else {
                        ok = false;
                        continue;
                    };
                    let read = if is_fixture(&assign.value) {
                        let Py::Call(call) = &*assign.value else {
                            unreachable!("a fixture is a call");
                        };
                        if !bench {
                            self.error(
                                call.func.range(),
                                format!("{id} is bound to fixture(...), which its bench binds: a {word} binds formulas, as reference = condition().vdd / 2"),
                            );
                            ok = false;
                            continue;
                        }
                        first_fixture.get_or_insert_with(|| id.clone());
                        self.fixture(id, range, call)
                            .map(|fixture| fixtures.push(fixture))
                    } else if let Some(first) = &first_fixture {
                        self.error(
                            range,
                            format!("{id} is a formula bound below a fixture: a bench binds its formulas first, then its fixtures, so bind it above {first}"),
                        );
                        ok = false;
                        continue;
                    } else {
                        self.formula(id, range, &assign.value, &conditions)
                            .map(|formula| {
                                if matches!(formula.value, Some(formula::Value::Conditions(_))) {
                                    conditions.push(formula.name.clone());
                                }
                                formulas.push(formula)
                            })
                    };
                    ok &= read.is_some();
                }
                Stmt::Expr(statement) => match &*statement.value {
                    Py::Call(call) if word_of(call) == Some(word) && found.is_none() => {
                        found = Some(call);
                    }
                    Py::Call(call) if word_of(call) == Some(word) => {
                        self.error(call.range(), format!("a {word} file has one {word}(...)"));
                    }
                    other => self.error(other.range(), shape.clone()),
                },
                other => self.error(other.range(), shape.clone()),
            }
        }
        let Some(call) = found else {
            let end = TextRange::empty(to_u32(self.text.len()).into());
            let binds = if bench {
                "a bench file binds its formulas and its fixtures and then calls bench(...), which it lacks".to_string()
            } else {
                format!(
                    "a {word} file binds its formulas and then calls {word}(...), which it lacks"
                )
            };
            return self.fail(end, binds);
        };
        let read = read(self, call);
        if !ok {
            return None;
        }
        Some((formulas, fixtures, read?))
    }

    /// A bench file: its formulas and its fixtures, each bound to its name
    /// at the top, and then its one call of `bench`.
    fn bench_file(&mut self) -> Option<Bench> {
        let (formulas, fixtures, measurements) = self.top("bench", Reader::bench)?;
        Some(Bench {
            file_comment: std::mem::take(&mut self.file_comment),
            formulas,
            fixtures,
            measurements,
            ..Default::default()
        })
    }

    /// A spec file: its formulas, each bound to its name at the top, and
    /// then its one call of `spec`.
    fn spec_file(&mut self) -> Option<Spec> {
        let (formulas, _, mut spec) = self.top("spec", Reader::spec)?;
        spec.file_comment = std::mem::take(&mut self.file_comment);
        spec.formulas = formulas;
        Some(spec)
    }

    /// The name that `assign`, a binding at the top of the file, binds, and
    /// where it stands, of a name that `bound`, the names bound above it,
    /// doesn't hold, which it is added to.
    fn binding(
        &mut self,
        assign: &StmtAssign,
        bound: &mut Vec<String>,
    ) -> Option<(String, TextRange)> {
        let what = if is_fixture(&assign.value) {
            "a fixture"
        } else {
            "a formula"
        };
        let form = if is_fixture(&assign.value) {
            "a fixture is bound to one name, as follower = fixture(...)"
        } else {
            "a formula is bound to one name, as reference = condition().vdd / 2"
        };
        let [target] = &assign.targets[..] else {
            return self.fail(assign.range, form);
        };
        let Py::Name(name) = target else {
            return self.fail(target.range(), form);
        };
        let id = name.id.to_string();
        if let Some(why) = self.identifier_refusal(&id, name.range) {
            return self.fail(name.range, why);
        }
        if let Some(why) = names::refusal(&id, what, Key::Name, false) {
            return self.fail(name.range, why);
        }
        if bound.contains(&id) {
            return self.fail(
                name.range,
                format!("{id} is bound twice: a name is bound once"),
            );
        }
        bound.push(id.clone());
        Some((id, name.range))
    }

    /// A formula bound to `name`, at `range`, of `value`: a product of
    /// conditions, a spec's, where it calls an axis or names one of
    /// `conditions`, the formulas of conditions above it, else an
    /// expression.
    fn formula(
        &mut self,
        name: String,
        range: TextRange,
        value: &Py,
        conditions: &[String],
    ) -> Option<Formula> {
        let bound = if is_conditions(value, conditions) {
            if self.file == File::Bench {
                return self.fail(
                    value.range(),
                    format!("{name} binds conditions, which a bench has none of: a spec's tests read conditions"),
                );
            }
            let (axes, added) = self.sum(value)?;
            formula::Value::Conditions(Box::new(Conditions {
                axes,
                added,
                ..Default::default()
            }))
        } else if let Py::Subscript(subscript) = value
            && let Py::Dict(_) = &*subscript.value
        {
            formula::Value::Table(Box::new(self.table(
                &subscript.value,
                &subscript.slice,
                value,
            )?))
        } else if let Py::Dict(_) = value {
            if self.file == File::Bench {
                return self.fail(value.range(), names::keyed_in_bench(&name));
            }
            formula::Value::Keyed(Box::new(self.keyed(value)?))
        } else if let Py::List(list) = value {
            if self.file == File::Bench {
                return self.fail(value.range(), names::axes_in_bench(&name));
            }
            if list.elts.is_empty() {
                return self.fail(list.range, names::AXES_FORMULA_EMPTY);
            }
            let mut found = Vec::new();
            for item in &list.elts {
                found.push(self.axis_name(item, names::AXES_FORMULA)?);
            }
            formula::Value::Axes(Box::new(Names {
                names: found,
                ..Default::default()
            }))
        } else if self.file == File::Look {
            // A look's formula may read a plot's vectors, as its columns
            // do, which names a column's (proposals/done/looks.md, step 13).
            formula::Value::Expression(Box::new(self.look_expression(value)?))
        } else {
            formula::Value::Expression(Box::new(self.expression(value, false)?))
        };
        Some(Formula {
            name,
            place: self.place(range).into(),
            value: Some(bound),
            ..Default::default()
        })
    }

    /// A table of cases, `{0: lowest, 1: middle}[condition()["output_case"]]`,
    /// `dict` subscripted by `key`, the whole `whole`: each key a number
    /// literal, once, each value an expression, and at least one.
    fn table(&mut self, dict: &Py, key: &Py, whole: &Py) -> Option<Table> {
        let Py::Dict(dict) = dict else {
            return self.fail(dict.range(), names::TABLE_IS);
        };
        if dict.items.is_empty() {
            return self.fail(dict.range, names::TABLE_EMPTY);
        }
        let mut cases: Vec<Case> = Vec::new();
        let mut ok = true;
        for item in &dict.items {
            let Some(written) = &item.key else {
                self.error(item.value.range(), "`**` in a table: write each case");
                ok = false;
                continue;
            };
            let Some(number) = self.number(written, "a table's key") else {
                ok = false;
                continue;
            };
            if cases.iter().any(|case| case.key == number) {
                self.error(written.range(), names::table_twice(number));
                ok = false;
                continue;
            }
            match self.expression(&item.value, false) {
                Some(value) => cases.push(Case {
                    key: number,
                    place: self.place(written.range()).into(),
                    value: value.into(),
                    ..Default::default()
                }),
                None => ok = false,
            }
        }
        let key = self.expression(key, false);
        if !ok {
            return None;
        }
        Some(Table {
            key: key?.into(),
            cases,
            place: self.place(whole.range()).into(),
            ..Default::default()
        })
    }

    /// A dict by key, `{"outp": output_swing, "clk": clock_swing}`: each key
    /// a string as a map's key is, once, each value an expression, and at
    /// least one, in their written order.
    fn keyed(&mut self, dict: &Py) -> Option<Keyed> {
        let found = self.dict(dict, names::KEYED_DICT, Key::Map)?;
        if found.is_empty() {
            return self.fail(dict.range(), names::KEYED_EMPTY);
        }
        let mut entries = Vec::new();
        let mut ok = true;
        for (name, range, value) in found {
            match self.expression(value, false) {
                Some(value) => entries.push(Binding {
                    name,
                    place: self.place(range).into(),
                    value: value.into(),
                    ..Default::default()
                }),
                None => ok = false,
            }
        }
        ok.then(|| Keyed {
            entries,
            place: self.place(dict.range()).into(),
            ..Default::default()
        })
    }

    /// `call`'s arguments, bound to `signature`: or none, each fault an
    /// error.
    fn bind<'e>(&mut self, call: &'e ExprCall, signature: &Signature) -> Option<Bound<'e>> {
        let word = word_of(call).unwrap_or("the call");
        let mut ok = true;
        let mut positional = Vec::new();
        for arg in &call.arguments.args {
            if let Py::Starred(starred) = arg {
                self.error(
                    starred.range,
                    format!("`*` in {word}(...): write each argument"),
                );
                ok = false;
            } else {
                positional.push(arg);
            }
        }
        if positional.len() > signature.most {
            let extra = positional[signature.most];
            let takes = match signature.most {
                0 => "no argument by position".to_string(),
                1 => "one argument by position".to_string(),
                n => format!("{n} arguments by position"),
            };
            self.error(extra.range(), format!("{word} takes {takes}"));
            ok = false;
        } else if positional.len() < signature.least {
            let takes = match signature.least {
                1 => "one argument by position".to_string(),
                n => format!("{n} arguments by position"),
            };
            self.error(
                call.range(),
                format!("{word} takes {takes}, not {}", positional.len()),
            );
            ok = false;
        }
        let mut keywords: Vec<(&'e str, TextRange, &'e Py)> = Vec::new();
        let mut doc: Option<&'e Py> = None;
        let mut documented = false;
        let names: Vec<&str> = signature.keywords.iter().map(|(name, _)| *name).collect();
        for keyword in &call.arguments.keywords {
            let Some(arg) = &keyword.arg else {
                self.error(
                    keyword.range,
                    format!("`**` in {word}(...): write each keyword"),
                );
                ok = false;
                continue;
            };
            let name = arg.id.as_str();
            // As Ruff normalizes it: `ｉｎ = ...` reads as `in`.
            if let Some(why) = self.identifier_refusal(name, arg.range) {
                self.error(arg.range, why);
                ok = false;
                continue;
            }
            if keywords.iter().any(|(seen, _, _)| *seen == name)
                || (name == names::DOC && documented)
            {
                self.error(arg.range, names::given_twice(name));
                ok = false;
                continue;
            }
            // An entry's doc. A call of keywords of any name that is no
            // entry, `testbench(...)`, takes `doc` as any other: a fixture's
            // parameter may be named so.
            if name == names::DOC && (signature.doc || !signature.others) {
                documented = true;
                let entries = match self.file {
                    File::Bench => {
                        "fixture(...), an element, wire(...), label(...) and a measurement"
                    }
                    File::Spec => "test(...), an expectation, dc_state(...) and activity(...)",
                    File::Look => "query(...)",
                };
                if !signature.doc {
                    self.error(
                        arg.range,
                        format!("{word}(...) takes no doc: a doc stands on an entry, {entries}"),
                    );
                    ok = false;
                } else if call
                    .arguments
                    .keywords
                    .last()
                    .is_some_and(|last| last.range != keyword.range)
                {
                    self.error(
                        arg.range,
                        format!(
                            "doc is the last keyword of {word}(...): write it after the others"
                        ),
                    );
                    ok = false;
                } else {
                    doc = Some(&keyword.value);
                }
                continue;
            }
            if !signature.others && !names.contains(&name) {
                let takes = if names.is_empty() {
                    format!("{word} takes no keyword")
                } else {
                    format!("{word}'s keywords are {}", listed(&names))
                };
                self.error(arg.range, format!("{word} has no keyword {name}: {takes}"));
                ok = false;
                continue;
            }
            keywords.push((name, arg.range, &keyword.value));
        }
        for (name, required) in signature.keywords {
            if *required && !keywords.iter().any(|(seen, _, _)| seen == name) {
                self.error(call.range(), format!("{word} needs {name} = ..."));
                ok = false;
            }
        }
        let doc = match doc {
            Some(doc) => match self.prose(doc, "a doc") {
                Some((text, range)) => match names::doc_refusal(&text) {
                    Some(why) => {
                        self.error(range, why);
                        ok = false;
                        String::new()
                    }
                    None => text,
                },
                None => {
                    ok = false;
                    String::new()
                }
            },
            None => String::new(),
        };
        ok.then_some(Bound {
            positional,
            keywords,
            doc,
        })
    }

    /// `expr`, a string literal of one part, and where its value stands: not
    /// triple-quoted, which is a block of prose, a doc's or a reason's
    /// (`prose`).
    fn string(&mut self, expr: &Py, what: &str) -> Option<(String, TextRange)> {
        match expr {
            Py::StringLiteral(literal) if literal.value.is_implicit_concatenated() => self.fail(
                literal.range,
                format!("strings written side by side: {what} is one string"),
            ),
            Py::StringLiteral(literal)
                if literal
                    .value
                    .iter()
                    .any(|part| part.flags.is_triple_quoted()) =>
            {
                self.fail(literal.range, prose::not_prose(what))
            }
            Py::StringLiteral(literal) => Some((literal.value.to_str().to_string(), literal.range)),
            other => self.fail(other.range(), format!("{what} is a string, as \"...\"")),
        }
    }

    /// `expr`, a prose string, a doc's or a reason's, and where it stands:
    /// a string's value, as `string` reads it, or a block's, `"""..."""`,
    /// read as its words (prose.rs), which holds no `\` and isn't raw.
    fn prose(&mut self, expr: &Py, what: &str) -> Option<(String, TextRange)> {
        let Py::StringLiteral(literal) = expr else {
            return self.string(expr, what);
        };
        let part = literal.value.iter().next().expect("a string has a part");
        if literal.value.is_implicit_concatenated() || !part.flags.is_triple_quoted() {
            return self.string(expr, what);
        }
        if part.flags.prefix().is_raw() {
            return self.fail(literal.range, prose::raw(what));
        }
        let start = part.range.start().to_usize() + part.flags.opener_len().to_usize();
        let end = part.range.end().to_usize() - part.flags.quote_len().to_usize();
        let written = &self.text[start..end];
        if let Some(slash) = written.find('\\') {
            let at = to_u32(start + slash);
            return self.fail(
                TextRange::new(at.into(), (at + 1).into()),
                prose::escaped(what),
            );
        }
        Some((prose::read(written), literal.range))
    }

    fn reference(&mut self, expr: &Py, what: &str) -> Option<Reference> {
        let (name, range) = self.string(expr, what)?;
        Some(Reference {
            name,
            place: self.place(range).into(),
            ..Default::default()
        })
    }

    /// `expr` as a reference of one of `kinds`, `net("out")`, at the argument
    /// `what`, which may reach as far as `reach`, at its whole call.
    fn referred(
        &mut self,
        expr: &Py,
        what: &str,
        kinds: &[Kind],
        reach: Reach,
    ) -> Option<Reference> {
        let wanted = Wanted { what, kinds, reach };
        let (kind, argument) = match shape(expr) {
            Shape::Reference(kind, argument) => (kind, argument),
            Shape::Malformed(kind) => return self.fail(expr.range(), malformed(kind)),
            Shape::Pin(name) => {
                return self.fail(expr.range(), wanted.refusal(Given::Pin(name)));
            }
            Shape::Str => {
                let (name, range) = self.string(expr, what)?;
                return self.fail(range, wanted.refusal(Given::Str(&name)));
            }
            Shape::Other(other) => {
                return self.fail(expr.range(), wanted.refusal(Given::Other(other)));
            }
        };
        let (name, _) = self.string(argument, &format!("{}'s name", kind.word()))?;
        let given = Named {
            kind,
            name: name.clone(),
        };
        if let Err(why) = wanted.check(&given) {
            return self.fail(expr.range(), why);
        }
        Some(Reference {
            name,
            place: self.place(expr.range()).into(),
            kind: references::held(kind),
            ..Default::default()
        })
    }

    /// `expr` as a reference of `kind` in the scope that the file describes.
    fn local(&mut self, expr: &Py, what: &str, kind: Kind) -> Option<Reference> {
        self.referred(expr, what, &[kind], Reach::Local)
    }

    fn reason(&mut self, expr: &Py, what: &str) -> Option<Reason> {
        let (why, range) = self.prose(expr, what)?;
        if why.trim().is_empty() {
            return self.fail(range, format!("{what} says why: it is empty"));
        }
        Some(Reason {
            why,
            place: self.place(range).into(),
            ..Default::default()
        })
    }

    /// The entries of a dict, each key a name of `key`'s kind, once.
    fn dict<'e>(
        &mut self,
        expr: &'e Py,
        what: &str,
        key: Key,
    ) -> Option<Vec<(String, TextRange, &'e Py)>> {
        let Py::Dict(dict) = expr else {
            return self.fail(expr.range(), format!("{what} is a dict, {{\"name\": ...}}"));
        };
        let mut entries: Vec<(String, TextRange, &'e Py)> = Vec::new();
        let mut ok = true;
        for item in &dict.items {
            let Some(key_expr) = &item.key else {
                self.error(
                    item.value.range(),
                    format!("`**` in {what}: write each entry"),
                );
                ok = false;
                continue;
            };
            let Some((name, range)) = self.string(key_expr, "a name") else {
                ok = false;
                continue;
            };
            if let Some(why) = names::refusal(&name, what, key, true) {
                self.error(range, why);
                ok = false;
                continue;
            }
            if entries.iter().any(|(seen, _, _)| *seen == name) {
                self.error(range, names::twice(what, &name));
                ok = false;
                continue;
            }
            entries.push((name, range, &item.value));
        }
        ok.then_some(entries)
    }

    /// The entries of a list of labelled entries, each `name := value`, as
    /// Stick labels a thing where it stands, which the file's expressions
    /// read by its bare name in its test or its fixture: each name the
    /// file's, once in the list, as another test may name its own so. `what`
    /// names the entries and `example` writes one. A dict, the form of an
    /// earlier version, is refused with its first entry as it is written now,
    /// its value as `now` writes the dict's.
    fn labelled<'e>(
        &mut self,
        expr: &'e Py,
        what: &str,
        example: &str,
        now: fn(&str) -> String,
    ) -> Option<Vec<(String, TextRange, &'e Py)>> {
        let items = match expr {
            Py::List(list) => &list.elts,
            Py::Dict(dict) => {
                let first = dict.items.first().and_then(|item| {
                    let Some(Py::StringLiteral(key)) = &item.key else {
                        return None;
                    };
                    let value = item.value.range();
                    Some((
                        key.value.to_str().to_string(),
                        &self.text[value.start().to_usize()..value.end().to_usize()],
                    ))
                });
                let entry = match first {
                    Some((key, value)) if names::is_name(&key) && !value.contains('\n') => {
                        format!("{key:?}: {value} as {key} := {}", now(value))
                    }
                    _ => format!("each entry as {example}"),
                };
                return self.fail(
                    dict.range,
                    format!(
                        "{what} are labelled where they stand, in a list, each name bare before :=: write {entry}, and the braces as brackets"
                    ),
                );
            }
            other => {
                return self.fail(
                    other.range(),
                    format!("{what} are a list, each labelled, as [{example}]"),
                );
            }
        };
        let mut entries: Vec<(String, TextRange, &'e Py)> = Vec::new();
        let mut ok = true;
        for item in items {
            let Py::Named(named) = item else {
                self.error(
                    item.range(),
                    format!("each of {what} is labelled with its name, as {example}"),
                );
                ok = false;
                continue;
            };
            let Py::Name(name) = &*named.target else {
                self.error(named.target.range(), "`:=` labels with a name");
                ok = false;
                continue;
            };
            let id = name.id.to_string();
            if let Some(why) = self
                .identifier_refusal(&id, name.range)
                .or_else(|| names::refusal(&id, what, Key::Name, false))
            {
                self.error(name.range, why);
                ok = false;
                continue;
            }
            if entries.iter().any(|(seen, _, _)| *seen == id) {
                self.error(name.range, names::twice(what, &id));
                ok = false;
                continue;
            }
            entries.push((id, name.range, &*named.value));
        }
        ok.then_some(entries)
    }

    /// A number literal, negative or not.
    fn number(&mut self, expr: &Py, what: &str) -> Option<f64> {
        let (negative, literal) = match expr {
            Py::UnaryOp(unary) if unary.op == UnaryOp::USub => (true, &*unary.operand),
            other => (false, other),
        };
        let value = match literal {
            Py::NumberLiteral(number) => match &number.value {
                Number::Int(int) => int.as_i64().map(|value| value as f64),
                Number::Float(value) => Some(*value),
                Number::Complex { .. } => None,
            },
            _ => None,
        };
        match (value, literal) {
            (Some(value), _) if value.is_finite() => Some(if negative { -value } else { value }),
            (_, Py::Name(name)) => self.fail(expr.range(), names::not_written(what, &name.id)),
            _ => self.fail(expr.range(), names::not_a_number(what)),
        }
    }

    fn flag(&mut self, expr: &Py, what: &str) -> Option<Flag> {
        match expr {
            Py::BooleanLiteral(literal) => Some(Flag {
                value: literal.value,
                place: self.place(literal.range).into(),
                ..Default::default()
            }),
            other => self.fail(other.range(), format!("{what} is True or False")),
        }
    }

    /// `expr` as an expression of the model, its text and place, which
    /// converts, with statistics where `statistics`.
    fn expression(&mut self, expr: &Py, statistics: bool) -> Option<Expression> {
        let range = expr.range();
        let expression = Expression {
            text: self.text[range.start().to_usize()..range.end().to_usize()].to_string(),
            place: self.place(range).into(),
            ..Default::default()
        };
        match expression::tree(&expression, statistics) {
            Ok(_) => Some(expression),
            Err(errors) => {
                for (at, message) in errors {
                    self.diagnostics
                        .push(Diagnostic::new(self.file, at, message));
                }
                None
            }
        }
    }

    /// A call of one of `words`, as `what` is.
    fn call_of<'e>(
        &mut self,
        expr: &'e Py,
        words: &[&str],
        what: &str,
    ) -> Option<(&'e ExprCall, &'e str)> {
        let forms = words
            .iter()
            .map(|word| format!("{word}(...)"))
            .collect::<Vec<_>>();
        match expr {
            Py::Call(call) => match word_of(call) {
                Some(word) if words.contains(&word) => Some((call, word)),
                _ => self.fail(
                    call.func.range(),
                    format!("{what} is {}", or_listed(&forms)),
                ),
            },
            other => self.fail(other.range(), format!("{what} is {}", or_listed(&forms))),
        }
    }

    // -----------------------------------------------------------------------
    // A bench.
    // -----------------------------------------------------------------------

    /// The bench's measurements, of its call `bench(measurements = {...})`.
    fn bench(&mut self, call: &ExprCall) -> Option<Vec<Instance>> {
        const BENCH: Signature = signature(0, 0, &[("measurements", true)]);
        if let Some(fixtures) = call.arguments.keywords.iter().find(|keyword| {
            keyword
                .arg
                .as_ref()
                .is_some_and(|arg| arg.id.as_str() == "fixtures")
        }) {
            return self.fail(
                fixtures.range,
                "fixtures are bound at the top of the file, each as follower = fixture(...), above bench(...)",
            );
        }
        let bound = self.bind(call, &BENCH)?;
        self.measurements(bound.keyword("measurements")?)
    }

    fn fixture(&mut self, name: String, range: TextRange, call: &ExprCall) -> Option<Fixture> {
        // Its parameters first, as a function's signature states them.
        const FIXTURE: Signature = entry(
            0,
            0,
            &[
                ("parameters", false),
                ("ground", true),
                ("elements", true),
                ("wires", false),
                ("labels", false),
            ],
        );
        let bound = self.bind(call, &FIXTURE)?;
        let ground = self.local(bound.keyword("ground")?, "ground", Kind::Net);
        let elements_read = self.elements(bound.keyword("elements")?);
        let parameters = match bound.keyword("parameters") {
            Some(parameters) => self.fixture_parameters(parameters),
            None => Some(Vec::new()),
        };
        let wires = match bound.keyword("wires") {
            Some(expr) => self.wires(expr),
            None => Some(Vec::new()),
        };
        let labels = match bound.keyword("labels") {
            Some(expr) => self.labels(expr),
            None => Some(Vec::new()),
        };
        let mut ok = true;
        if let (Some(elems), Some(ws), Some(ls)) = (&elements_read, &wires, &labels) {
            if elems.is_empty() && ws.is_empty() && ls.is_empty() {
                self.error(
                    call.range(),
                    format!("fixture {name} needs elements with at = (x, y)"),
                );
                ok = false;
            }
            for (elem, elem_range) in elems {
                if elem.at.is_unset() {
                    self.error(
                        *elem_range,
                        format!("element {} needs at = (x, y) in fixture {name}", elem.name),
                    );
                    ok = false;
                }
            }
        }
        if !ok {
            return None;
        }
        let elements = elements_read?.into_iter().map(|(elem, _)| elem).collect();
        Some(Fixture {
            name,
            place: self.place(range).into(),
            parameters: parameters?,
            ground: ground?.into(),
            elements,
            wires: wires?,
            labels: labels?,
            doc: bound.doc,
            ..Default::default()
        })
    }

    /// A non-negative 32-bit whole number literal, for grid coordinates and tracks.
    fn nonneg_i32(&mut self, expr: &Py, what: &str) -> Option<i32> {
        match expr {
            Py::UnaryOp(unary)
                if unary.op == UnaryOp::USub && matches!(&*unary.operand, Py::NumberLiteral(_)) =>
            {
                self.fail(
                    expr.range(),
                    format!("{what} must be non-negative: grid coordinates are >= 0"),
                )
            }
            Py::NumberLiteral(number) => match &number.value {
                Number::Int(int) => match int.as_i64().and_then(|v| i32::try_from(v).ok()) {
                    Some(v) if v >= 0 => Some(v),
                    _ => self.fail(
                        expr.range(),
                        format!("{what} is out of range for a non-negative 32-bit grid coordinate"),
                    ),
                },
                _ => self.fail(
                    expr.range(),
                    format!("{what} is a non-negative whole number, as 10"),
                ),
            },
            Py::Name(name) => self.fail(
                expr.range(),
                names::not_written(&format!("{what} is a non-negative whole number"), &name.id),
            ),
            other => self.fail(
                other.range(),
                format!("{what} is a non-negative whole number, as 10"),
            ),
        }
    }

    /// A grid point `(x, y)` of two non-negative whole numbers, parenthesized.
    fn grid_point(&mut self, expr: &Py, what: &str) -> Option<GridPoint> {
        match expr {
            Py::Tuple(tuple) if tuple.parenthesized && tuple.elts.len() == 2 => {
                let x = self.nonneg_i32(&tuple.elts[0], &format!("{what}'s x"));
                let y = self.nonneg_i32(&tuple.elts[1], &format!("{what}'s y"));
                Some(GridPoint {
                    x: x?,
                    y: y?,
                    place: self.place(expr.range()).into(),
                    ..Default::default()
                })
            }
            Py::List(_) => self.fail(
                expr.range(),
                format!("{what} is a tuple (x, y), not a list [x, y]"),
            ),
            other => self.fail(
                other.range(),
                format!("{what} is a grid point (x, y) of two non-negative whole numbers"),
            ),
        }
    }

    /// A connection of an element, `port("DUT.inp")` or `term("VDD.p")`,
    /// inside a fixture's wire or label.
    fn connection_ref(&mut self, expr: &Py, what: &str) -> Option<ConnectionRef> {
        let kinds = [Kind::Terminal, Kind::PartPort];
        let read = self.referred(expr, what, &kinds, Reach::Local)?;
        let ConnectionForm { part, name } =
            ConnectionForm::split(&read.name).expect("a connection's form is held");
        Some(ConnectionRef {
            part: part.to_string(),
            name: name.to_string(),
            place: self.place(expr.range()).into(),
            kind: read.kind,
            ..Default::default()
        })
    }

    /// `flip = True | False` (default `False`, omitted by canonical printing).
    fn flip(&mut self, expr: &Py) -> Option<bool> {
        match expr {
            Py::BooleanLiteral(literal) => Some(literal.value),
            other => self.fail(other.range(), "flip is True or False"),
        }
    }

    /// `turn = 0 | 90 | 180 | 270` (default `0`, omitted by canonical printing).
    fn turn(&mut self, expr: &Py) -> Option<i32> {
        match expr {
            Py::NumberLiteral(number) => match &number.value {
                Number::Int(int) => match int.as_i64() {
                    Some(0) => Some(0),
                    Some(90) => Some(90),
                    Some(180) => Some(180),
                    Some(270) => Some(270),
                    _ => self.fail(expr.range(), "turn is 0, 90, 180 or 270"),
                },
                _ => self.fail(expr.range(), "turn is 0, 90, 180 or 270"),
            },
            other => self.fail(other.range(), "turn is 0, 90, 180 or 270"),
        }
    }

    fn wires(&mut self, expr: &Py) -> Option<Vec<Wire>> {
        let Py::List(list) = expr else {
            return self.fail(
                expr.range(),
                "wires is a list of wire(net(\"out\"), [...]) statements",
            );
        };
        let mut wires = Vec::with_capacity(list.elts.len());
        let mut ok = true;
        for item in &list.elts {
            match self.wire(item) {
                Some(wire) => wires.push(wire),
                None => ok = false,
            }
        }
        ok.then_some(wires)
    }

    fn wire(&mut self, expr: &Py) -> Option<Wire> {
        const WIRE: Signature = entry(2, 2, &[]);
        let (call, _) = self.call_of(expr, &["wire"], "an entry of wires")?;
        if let Some(when_kw) = call
            .arguments
            .keywords
            .iter()
            .find(|kw| kw.arg.as_ref().is_some_and(|a| a.id.as_str() == "when"))
        {
            return self.fail(
                when_kw.range,
                "a fixture's wire takes no when: fixtures have no variants",
            );
        }
        let bound = self.bind(call, &WIRE)?;
        let net = self.local(bound.positional[0], "wire's net", Kind::Net);
        let steps = match bound.positional[1] {
            Py::List(list) => {
                let mut steps = Vec::with_capacity(list.elts.len());
                let mut ok = true;
                for item in &list.elts {
                    match self.wire_step(item) {
                        Some(step) => steps.push(step),
                        None => ok = false,
                    }
                }
                ok.then_some(steps)
            }
            other => self.fail(
                other.range(),
                "wire's steps is a list of ports, terminals, points and tracks, [...]",
            ),
        };
        Some(Wire {
            net: net?.name,
            place: self.place(call.range()).into(),
            steps: steps?,
            doc: bound.doc,
            ..Default::default()
        })
    }

    fn wire_step(&mut self, expr: &Py) -> Option<WireStep> {
        let place = self.place(expr.range()).into();
        let kind = match expr {
            Py::StringLiteral(_) => {
                wire_step::Kind::Connection(Box::new(self.connection_ref(expr, "a wire step")?))
            }
            Py::Tuple(_) => wire_step::Kind::Point(Box::new(self.grid_point(expr, "a wire step")?)),
            Py::List(_) => {
                return self.fail(
                    expr.range(),
                    "a point in a wire is a tuple (x, y), not a list [x, y]",
                );
            }
            Py::Call(call) => {
                const TRACK: Signature = signature(1, 1, &[]);
                match word_of(call) {
                    Some("x") => {
                        let bound = self.bind(call, &TRACK)?;
                        let v = self.nonneg_i32(bound.positional[0], "x(...)'s coordinate")?;
                        wire_step::Kind::TrackX(v)
                    }
                    Some("y") => {
                        let bound = self.bind(call, &TRACK)?;
                        let v = self.nonneg_i32(bound.positional[0], "y(...)'s coordinate")?;
                        wire_step::Kind::TrackY(v)
                    }
                    Some("term" | "port" | "pin") => wire_step::Kind::Connection(Box::new(
                        self.connection_ref(expr, "a wire step")?,
                    )),
                    _ => {
                        return self.fail(
                            call.range(),
                            "a wire step is a port, port(\"DUT.inp\"), a terminal, term(\"VDD.p\"), a point (x, y), or a track x(n) or y(n)",
                        );
                    }
                }
            }
            other => {
                return self.fail(
                    other.range(),
                    "a wire step is a port, port(\"DUT.inp\"), a terminal, term(\"VDD.p\"), a point (x, y), or a track x(n) or y(n)",
                );
            }
        };
        Some(WireStep {
            place,
            kind: Some(kind),
            ..Default::default()
        })
    }

    fn labels(&mut self, expr: &Py) -> Option<Vec<Label>> {
        let Py::List(list) = expr else {
            return self.fail(
                expr.range(),
                "labels is a list of label(net(\"out\"), at = ...) statements",
            );
        };
        let mut labels = Vec::with_capacity(list.elts.len());
        let mut ok = true;
        for item in &list.elts {
            match self.label(item) {
                Some(label) => labels.push(label),
                None => ok = false,
            }
        }
        ok.then_some(labels)
    }

    fn label(&mut self, expr: &Py) -> Option<Label> {
        const LABEL: Signature = entry(1, 1, &[("at", true), ("side", false)]);
        let (call, _) = self.call_of(expr, &["label"], "an entry of labels")?;
        if let Some(when_kw) = call
            .arguments
            .keywords
            .iter()
            .find(|kw| kw.arg.as_ref().is_some_and(|a| a.id.as_str() == "when"))
        {
            return self.fail(
                when_kw.range,
                "a fixture's label takes no when: fixtures have no variants",
            );
        }
        let bound = self.bind(call, &LABEL)?;
        let net = self.local(bound.positional[0], "label's net", Kind::Net);
        let at_expr = bound.keyword("at")?;
        let at = match at_expr {
            Py::StringLiteral(_) | Py::Call(_) => self
                .connection_ref(at_expr, "label's at")
                .map(|p| label::At::Connection(Box::new(p))),
            Py::Tuple(_) => self
                .grid_point(at_expr, "label's at")
                .map(|pt| label::At::Point(Box::new(pt))),
            Py::List(_) => self.fail(
                at_expr.range(),
                "label's at is a terminal or a port, port(\"DUT.vdd\"), or a tuple (x, y), not a list [x, y]",
            ),
            other => self.fail(
                other.range(),
                "label's at is a terminal or a port, port(\"DUT.vdd\"), or (x, y)",
            ),
        };
        let side = match bound.keyword("side") {
            None | Some(Py::NoneLiteral(_)) => Some((
                EnumValue::from(LabelSide::LABEL_SIDE_UNSPECIFIED),
                MessageField::none(),
            )),
            Some(side_expr) => self.string(side_expr, "label's side").and_then(|(s, r)| {
                let parsed = match s.as_str() {
                    "top" => LabelSide::TOP,
                    "bottom" => LabelSide::BOTTOM,
                    "left" => LabelSide::LEFT,
                    "right" => LabelSide::RIGHT,
                    _ => {
                        return self.fail(
                            r,
                            format!(
                                "label's side is {}: expected \"top\", \"bottom\", \"left\" or \"right\"",
                                print::quote(&s)
                            ),
                        );
                    }
                };
                Some((EnumValue::from(parsed), self.place(r).into()))
            }),
        };
        let (side, side_place) = side?;
        Some(Label {
            net: net?.name,
            place: self.place(call.range()).into(),
            at: Some(at?),
            side,
            side_place,
            doc: bound.doc,
            ..Default::default()
        })
    }

    /// A fixture's parameters, `[common_mode := parameter("V")]`, each
    /// labelled with its name, which its elements' values read, and stating
    /// its dimension.
    fn fixture_parameters(&mut self, expr: &Py) -> Option<Vec<FixtureParameter>> {
        let entries = self.labelled(
            expr,
            "a fixture's parameters",
            names::PARAMETER_EXAMPLE,
            |dimension| format!("parameter({dimension})"),
        )?;
        let mut parameters = Vec::new();
        let mut ok = true;
        for (name, range, value) in entries {
            let dimension = self
                .call_of(value, &["parameter"], &format!("parameter {name}"))
                .and_then(|(call, _)| self.bind(call, &signature(1, 1, &[])))
                .and_then(|bound| self.string(bound.positional[0], "a parameter's dimension"));
            let Some((dimension, at)) = dimension else {
                ok = false;
                continue;
            };
            if let Some(why) = names::dimension_refusal(&dimension) {
                self.error(at, why);
                ok = false;
                continue;
            }
            parameters.push(FixtureParameter {
                name,
                place: self.place(range).into(),
                dimension,
                ..Default::default()
            });
        }
        ok.then_some(parameters)
    }

    fn elements(&mut self, expr: &Py) -> Option<Vec<(Element, TextRange)>> {
        let entries = self.dict(expr, "elements", Key::Element)?;
        let words: Vec<&str> = ElementKind::ALL.iter().map(|kind| kind.word()).collect();
        let mut elements = Vec::new();
        let mut ok = true;
        for (name, range, value) in entries {
            let what = format!("element {name}");
            let Some((call, word)) = self.call_of(value, &words, &what) else {
                ok = false;
                continue;
            };
            let kind = ElementKind::of_word(word).expect("a word of a kind");
            if kind == ElementKind::Dut && !self.no_child(call) {
                ok = false;
                continue;
            }
            const DUT: Signature = entry(0, 0, &[("at", false), ("flip", false), ("turn", false)]);
            const SOURCE: Signature = entry(
                1,
                1,
                &[
                    ("ac", false),
                    ("ac_phase", false),
                    ("transient", false),
                    ("at", false),
                    ("flip", false),
                    ("turn", false),
                ],
            );
            const PASSIVE: Signature =
                entry(1, 1, &[("at", false), ("flip", false), ("turn", false)]);
            const DRIVER: Signature = entry(
                1,
                1,
                &[
                    ("child", false),
                    ("input", false),
                    ("at", false),
                    ("flip", false),
                    ("turn", false),
                ],
            );
            // Its four values by keyword, each written, which `switch`
            // holds of the bound call, naming the element and each that is
            // missing (elements.rs, `SWITCH_VALUES`).
            const SWITCH: Signature = entry(
                0,
                0,
                &[
                    ("on", false),
                    ("off", false),
                    ("threshold", false),
                    ("width", false),
                    ("at", false),
                    ("flip", false),
                    ("turn", false),
                ],
            );
            const CONTROLLED: Signature =
                entry(1, 1, &[("at", false), ("flip", false), ("turn", false)]);
            let signature = match kind {
                ElementKind::Dut => &DUT,
                ElementKind::VoltageSource | ElementKind::CurrentSource => &SOURCE,
                ElementKind::Resistor | ElementKind::Capacitor | ElementKind::Inductor => &PASSIVE,
                ElementKind::Driver => &DRIVER,
                ElementKind::Switch => &SWITCH,
                ElementKind::Vcvs | ElementKind::Vccs => &CONTROLLED,
            };
            let Some(bound) = self.bind(call, signature) else {
                ok = false;
                continue;
            };
            let at = match bound.keyword("at") {
                Some(expr) => match self.grid_point(expr, "at") {
                    Some(pt) => MessageField::some(pt),
                    None => {
                        ok = false;
                        MessageField::none()
                    }
                },
                None => MessageField::none(),
            };
            let flip = match bound.keyword("flip") {
                Some(expr) => match self.flip(expr) {
                    Some(v) => v,
                    None => {
                        ok = false;
                        false
                    }
                },
                None => false,
            };
            let turn = match bound.keyword("turn") {
                Some(expr) => match self.turn(expr) {
                    Some(v) => v,
                    None => {
                        ok = false;
                        0
                    }
                },
                None => 0,
            };
            let read = match kind {
                ElementKind::Dut => Some(element::Kind::Dut(Box::default())),
                ElementKind::VoltageSource => self
                    .source(&bound)
                    .map(|source| element::Kind::VoltageSource(Box::new(source))),
                ElementKind::CurrentSource => self
                    .source(&bound)
                    .map(|source| element::Kind::CurrentSource(Box::new(source))),
                ElementKind::Resistor => self
                    .passive(&bound)
                    .map(|passive| element::Kind::Resistor(Box::new(passive))),
                ElementKind::Capacitor => self
                    .passive(&bound)
                    .map(|passive| element::Kind::Capacitor(Box::new(passive))),
                ElementKind::Inductor => self
                    .passive(&bound)
                    .map(|passive| element::Kind::Inductor(Box::new(passive))),
                ElementKind::Driver => self
                    .gate(&bound, &name)
                    .map(|driver| element::Kind::Driver(Box::new(driver))),
                ElementKind::Switch => self
                    .switch(&bound, &name, call.range())
                    .map(|switch| element::Kind::Switch(Box::new(switch))),
                ElementKind::Vcvs => self
                    .controlled(&bound)
                    .map(|controlled| element::Kind::Vcvs(Box::new(controlled))),
                ElementKind::Vccs => self
                    .controlled(&bound)
                    .map(|controlled| element::Kind::Vccs(Box::new(controlled))),
            };
            match read {
                Some(kind) => elements.push((
                    Element {
                        name,
                        place: self.place(range).into(),
                        kind: Some(kind),
                        doc: bound.doc,
                        at,
                        flip,
                        turn,
                        ..Default::default()
                    },
                    range,
                )),
                None => ok = false,
            }
        }
        ok.then_some(elements)
    }

    /// Whether `dut`, a call of `dut`, names no child, as the block under
    /// test takes none; a child that it names, as `dut("X1")` named a
    /// driver's, is refused with what to write, the driver's `child`.
    fn no_child(&mut self, dut: &ExprCall) -> bool {
        let Some(named) = dut.arguments.args.first() else {
            return true;
        };
        let why = match named {
            // `dut("")` named the block itself, as `dut()` does.
            Py::StringLiteral(literal) if literal.value.to_str().is_empty() => {
                "dut() is the block under test and names no child: a driver of the block itself is driver(dut())".to_string()
            }
            Py::StringLiteral(literal) => format!(
                "dut() is the block under test and names no child: a driver of its child names it, driver(dut(), child = {})",
                Kind::Part.written(literal.value.to_str())
            ),
            _ => "dut() is the block under test and takes no argument".to_string(),
        };
        self.error(named.range(), why);
        false
    }

    /// A driver, whose copies of its gate drive the element `name`'s
    /// output: the block under test, `dut()`, or a child of it,
    /// `child = part("X1")`; and the input of the gate that its
    /// copies chain, `input = "a"`, where it names one.
    fn gate(&mut self, driver: &Bound, name: &str) -> Option<Driver> {
        const GATE: Signature = signature(0, 0, &[]);
        let (call, _) = self.call_of(driver.positional[0], &["dut"], &format!("{name}'s gate"))?;
        if !self.no_child(call) {
            return None;
        }
        self.bind(call, &GATE)?;
        let child = match driver.keyword("child") {
            Some(child) => Some(self.local(child, "child", Kind::Part)?),
            None => None,
        };
        let input = match driver.keyword("input") {
            Some(input) => Some(self.reference(input, "input, an input of the gate,")?),
            None => None,
        };
        Some(Driver {
            gate: MessageField::some(Dut::default()),
            child: child.into(),
            input: input.into(),
            ..Default::default()
        })
    }

    fn source(&mut self, bound: &Bound) -> Option<Source> {
        let dc = self.expression(bound.positional[0], false);
        let ac = match bound.keyword("ac") {
            Some(ac) => Some(self.expression(ac, false)?),
            None => None,
        };
        let ac_phase = match bound.keyword("ac_phase") {
            Some(phase) => Some(self.expression(phase, false)?),
            None => None,
        };
        let transient = match bound.keyword("transient") {
            Some(transient) => Some(self.transient(transient)?),
            None => None,
        };
        Some(Source {
            dc: dc?.into(),
            ac: ac.into(),
            ac_phase: ac_phase.into(),
            transient,
            ..Default::default()
        })
    }

    /// A source's waveform in a transient, `pulse(initial, pulsed, delay =
    /// ..., rise = ..., fall = ..., width = ..., period = ...)` or
    /// `piecewise_linear([(time, value), ...])` (transient.rs).
    fn transient(&mut self, expr: &Py) -> Option<source::Transient> {
        const PULSE: Signature = signature(
            2,
            2,
            &[
                (PULSE_TIMES[0], true),
                (PULSE_TIMES[1], true),
                (PULSE_TIMES[2], true),
                (PULSE_TIMES[3], true),
                (PULSE_TIMES[4], true),
            ],
        );
        let (call, word) = self.call_of(expr, transient::TRANSIENTS, "a source's transient")?;
        if word == transient::PIECEWISE_LINEAR {
            return self.piecewise_linear(call);
        }
        let bound = self.bind(call, &PULSE)?;
        let mut read = |expr: &Py| self.expression(expr, false);
        let initial = read(bound.positional[0]);
        let pulsed = read(bound.positional[1]);
        let times = PULSE_TIMES.map(|keyword| bound.keyword(keyword).and_then(&mut read));
        let [delay, rise, fall, width, period] = times;
        Some(source::Transient::Pulse(Box::new(Pulse {
            initial: initial?.into(),
            pulsed: pulsed?.into(),
            delay: delay?.into(),
            rise: rise?.into(),
            fall: fall?.into(),
            width: width?.into(),
            period: period?.into(),
            ..Default::default()
        })))
    }

    /// A piecewise linear waveform, `piecewise_linear([(time, value), ...])`: its one
    /// argument a list of one point or more, each a pair in parentheses of
    /// two expressions, its time and its value.
    fn piecewise_linear(&mut self, call: &ExprCall) -> Option<source::Transient> {
        const PIECEWISE_LINEAR: Signature = signature(1, 1, &[]);
        const FORM: &str = "a list of (time, value) pairs, as [(q(\"0 s\"), q(\"0 V\")), (q(\"1 ns\"), q(\"1 V\"))]";
        let bound = self.bind(call, &PIECEWISE_LINEAR)?;
        let Py::List(list) = bound.positional[0] else {
            return self.fail(
                bound.positional[0].range(),
                format!("a piecewise linear waveform's points are {FORM}"),
            );
        };
        if list.elts.is_empty() {
            return self.fail(
                list.range,
                format!("a piecewise linear waveform has a point at least: its points are {FORM}"),
            );
        }
        let mut points = Vec::new();
        let mut ok = true;
        for item in &list.elts {
            let pair = match item {
                Py::Tuple(tuple) if tuple.parenthesized && tuple.elts.len() == 2 => tuple,
                other => {
                    self.error(
                        other.range(),
                        format!(
                            "each of a piecewise linear waveform's points is a (time, value) pair: its points are {FORM}"
                        ),
                    );
                    ok = false;
                    continue;
                }
            };
            let time = self.expression(&pair.elts[0], false);
            let value = self.expression(&pair.elts[1], false);
            match (time, value) {
                (Some(time), Some(value)) => points.push(PiecewiseLinearPoint {
                    time: time.into(),
                    value: value.into(),
                    ..Default::default()
                }),
                _ => ok = false,
            }
        }
        if !ok {
            return None;
        }
        Some(source::Transient::PiecewiseLinear(Box::new(
            PiecewiseLinear {
                points,
                ..Default::default()
            },
        )))
    }

    fn passive(&mut self, bound: &Bound) -> Option<Passive> {
        Some(Passive {
            value: self.expression(bound.positional[0], false)?.into(),
            ..Default::default()
        })
    }

    /// A controlled source's one value, its gain or its transconductance,
    /// which it takes by position.
    fn controlled(&mut self, bound: &Bound) -> Option<Controlled> {
        Some(Controlled {
            value: self.expression(bound.positional[0], false)?.into(),
            ..Default::default()
        })
    }

    /// A switch's four values, the element `name`'s, each written: one that
    /// is missing is refused at the call, `range`, naming the element and
    /// each that it lacks, as none has a default.
    fn switch(&mut self, bound: &Bound, name: &str, range: TextRange) -> Option<Switch> {
        let missing: Vec<&str> = SWITCH_VALUES
            .iter()
            .map(|value| value.keyword)
            .filter(|keyword| bound.keyword(keyword).is_none())
            .collect();
        let keywords: Vec<String> = SWITCH_VALUES
            .iter()
            .map(|value| format!("{} = ...", value.keyword))
            .collect();
        if !missing.is_empty() {
            self.error(
                range,
                format!(
                    "{name} is a switch without its {}: a switch writes {}, none of which has a default",
                    listed(&missing),
                    listed(&keywords)
                ),
            );
        }
        // Each that is written read, so that its errors stand too.
        let [on, off, threshold, width] = SWITCH_VALUES.map(|value| {
            bound
                .keyword(value.keyword)
                .and_then(|expr| self.expression(expr, false))
        });
        if !missing.is_empty() {
            return None;
        }
        Some(Switch {
            on: on?.into(),
            off: off?.into(),
            threshold: threshold?.into(),
            width: width?.into(),
            ..Default::default()
        })
    }

    fn measurements(&mut self, expr: &Py) -> Option<Vec<Instance>> {
        let entries = self.dict(expr, "measurements", Key::Name)?;
        let mut instances = Vec::new();
        let mut ok = true;
        for (name, range, value) in entries {
            match self.instance(name, range, value) {
                Some(instance) => instances.push(instance),
                None => ok = false,
            }
        }
        ok.then_some(instances)
    }

    fn instance(&mut self, name: String, range: TextRange, expr: &Py) -> Option<Instance> {
        let form = format!(
            "measurement {name} is an instance of a type, as amplifier_offset(follower, inp = net(\"inp\"), ...)"
        );
        let Py::Call(call) = expr else {
            return self.fail(expr.range(), form);
        };
        let Py::Name(word) = &*call.func else {
            return self.fail(call.func.range(), form);
        };
        if let Some(why) = self.identifier_refusal(word.id.as_str(), word.range) {
            return self.fail(word.range, why);
        }
        if !names::is_name(word.id.as_str()) {
            return self.fail(word.range, form);
        }
        let any = Signature {
            others: true,
            ..entry(1, 1, &[])
        };
        let bound = self.bind(call, &any)?;
        let fixture = self.fixture_use(bound.positional[0]);
        let mut arguments = Vec::new();
        let mut at = None;
        let mut ok = true;
        for (keyword, keyword_range, value) in &bound.keywords {
            if *keyword == names::AT {
                match self.condition_override(value) {
                    Some(read) => at = Some(read),
                    None => ok = false,
                }
                continue;
            }
            match self.argument(keyword, *keyword_range, value) {
                Some(argument) => arguments.push(argument),
                None => ok = false,
            }
        }
        if !ok {
            return None;
        }
        Some(Instance {
            name,
            place: self.place(range).into(),
            r#type: Reference {
                name: word.id.to_string(),
                place: self.place(word.range).into(),
                ..Default::default()
            }
            .into(),
            fixture: fixture?.into(),
            arguments,
            at: at.into(),
            doc: bound.doc,
            ..Default::default()
        })
    }

    /// A fixture, by its name, or given its parameters, `testbench(...)`
    /// of it: of a bench, by the name that binds it, `follower`,
    /// `testbench(open_loop, common_mode = condition().vdd / 2)`; of a spec,
    /// as the bench names it, `bench().follower`.
    fn fixture_use(&mut self, expr: &Py) -> Option<FixtureUse> {
        if let Py::Call(call) = expr
            && word_of(call) == Some("testbench")
        {
            let any = Signature {
                others: true,
                ..signature(1, 1, &[])
            };
            let bound = self.bind(call, &any)?;
            let fixture = self.fixture_reference(bound.positional[0]);
            if bound.keywords.is_empty() {
                let shown = &self.text[bound.positional[0].range().start().to_usize()
                    ..bound.positional[0].range().end().to_usize()];
                return self.fail(
                    call.range(),
                    format!("testbench({shown}) gives no parameter: write {shown} alone"),
                );
            }
            let mut parameters = Vec::new();
            let mut ok = true;
            for (keyword, range, value) in &bound.keywords {
                match self.expression(value, false) {
                    Some(value) => parameters.push(Binding {
                        name: keyword.to_string(),
                        place: self.place(*range).into(),
                        value: value.into(),
                        ..Default::default()
                    }),
                    None => ok = false,
                }
            }
            let fixture = fixture?;
            return ok.then(|| FixtureUse {
                fixture: fixture.into(),
                parameters,
                ..Default::default()
            });
        }
        Some(FixtureUse {
            fixture: self.fixture_reference(expr)?.into(),
            ..Default::default()
        })
    }

    /// A fixture by its name: of a bench, the name that binds it; of a
    /// spec, as the bench names it, `bench().follower`.
    fn fixture_reference(&mut self, expr: &Py) -> Option<Reference> {
        let (named, given) = match self.file {
            File::Bench => (
                "follower",
                "testbench(open_loop, common_mode = condition().vdd / 2)",
            ),
            File::Spec | File::Look => (
                "bench().follower",
                "testbench(bench().open_loop, common_mode = condition().vdd / 2)",
            ),
        };
        match (self.file, expr) {
            (File::Bench, Py::Name(name)) if names::identifier_refusal(&name.id).is_some() => {
                let why = self
                    .identifier_refusal(&name.id, name.range)
                    .expect("a refusal");
                self.fail(name.range, why)
            }
            (File::Bench, Py::Name(name)) => Some(Reference {
                name: name.id.to_string(),
                place: self.place(name.range).into(),
                ..Default::default()
            }),
            (File::Spec | File::Look, Py::Attribute(_)) => {
                self.bench_reference(expr, "a fixture of the bench")
            }
            (File::Spec | File::Look, Py::Name(name)) => self.fail(
                name.range,
                format!(
                    "a {} reads a fixture of its bench as bench().{}",
                    if self.file == File::Look {
                        "look"
                    } else {
                        "spec"
                    },
                    name.id
                ),
            ),
            (_, Py::StringLiteral(literal)) => {
                let name = literal.value.to_str();
                let written = match self.file {
                    File::Bench => name.to_string(),
                    File::Spec | File::Look => format!("bench().{name}"),
                };
                self.fail(
                    literal.range,
                    format!("a fixture is named by its name, not a string: write {written}"),
                )
            }
            (_, Py::Call(call)) if matches!(&*call.func, Py::Name(_)) => {
                let name = word_of(call).expect("a call of a name");
                let written = match self.file {
                    File::Bench => name.to_string(),
                    File::Spec | File::Look => format!("bench().{name}"),
                };
                self.fail(
                    call.func.range(),
                    format!(
                        "{name}(...) calls a name, which stands before no `(`: a fixture is given its parameters as testbench({written}, ...)"
                    ),
                )
            }
            (_, other) => self.fail(
                other.range(),
                format!("a fixture is named by its name, as {named}, or given its parameters, as {given}"),
            ),
        }
    }

    /// A type's parameter: a reference, `net("out")`, or a list of them, a
    /// string, a bool, an expression or a list of expressions, a repeated
    /// quantity's or number's; `[]` reads as a list of no references, which a
    /// repeated quantity or number takes as none. A string or a list of them
    /// reads where a role takes a reference, as the checker, which knows the
    /// role, says what to write.
    fn argument(&mut self, name: &str, range: TextRange, expr: &Py) -> Option<Argument> {
        let value = match expr {
            Py::StringLiteral(_) => {
                argument::Value::Reference(Box::new(self.reference(expr, name)?))
            }
            _ if refers(expr) => argument::Value::Reference(Box::new(self.referred(
                expr,
                name,
                &Kind::ALL,
                Reach::Inside,
            )?)),
            Py::List(list)
                if !list.elts.is_empty() && list.elts.iter().all(|item| !names_one(item)) =>
            {
                let mut values = Vec::new();
                let mut ok = true;
                for item in &list.elts {
                    match self.expression(item, false) {
                        Some(value) => values.push(value),
                        None => ok = false,
                    }
                }
                if !ok {
                    return None;
                }
                argument::Value::Expressions(Box::new(Expressions {
                    values,
                    place: self.place(list.range).into(),
                    ..Default::default()
                }))
            }
            Py::List(list) if list.elts.iter().any(|item| !names_one(item)) => {
                return self.fail(
                    list.range,
                    format!(
                        "{name} is a list of references, as [source(\"VDD\")], or of expressions, as [q(\"1 ns\")], not of both"
                    ),
                );
            }
            Py::List(list) => {
                let mut names = Vec::new();
                let mut ok = true;
                for item in &list.elts {
                    let each = format!("each of {name}");
                    let read = if refers(item) {
                        self.referred(item, &each, &Kind::ALL, Reach::Inside)
                    } else {
                        self.reference(item, &each)
                    };
                    match read {
                        Some(reference) => names.push(reference),
                        None => ok = false,
                    }
                }
                if !ok {
                    return None;
                }
                argument::Value::References(Box::new(References {
                    names,
                    place: self.place(list.range).into(),
                    ..Default::default()
                }))
            }
            Py::BooleanLiteral(_) => argument::Value::Flag(Box::new(self.flag(expr, name)?)),
            Py::Call(call) if word_of(call) == Some("sources_for") => {
                argument::Value::SourcesFor(Box::new(self.sources_for(call, name)?))
            }
            other => argument::Value::Expression(Box::new(self.expression(other, false)?)),
        };
        Some(Argument {
            name: name.to_string(),
            place: self.place(range).into(),
            value: Some(value),
            ..Default::default()
        })
    }

    /// `sources_for(dut_port_group("group"), [source("S0"), ...], terminal =
    /// "p" | "n")`: a
    /// repeated source role checked against a DUT port group's order.
    fn sources_for(&mut self, call: &ExprCall, name: &str) -> Option<SourcesFor> {
        const SOURCES_FOR: Signature = signature(2, 2, &[("terminal", true)]);
        let bound = self.bind(call, &SOURCES_FOR)?;
        let group = self.local(
            bound.positional[0],
            "sources_for's first argument",
            Kind::DutPortGroup,
        );
        let sources_expr = bound.positional[1];
        let sources = match sources_expr {
            Py::List(list) => {
                let mut names = Vec::new();
                let mut ok = true;
                for item in &list.elts {
                    match self.local(item, &format!("each source of {name}"), Kind::Source) {
                        Some(reference) => names.push(reference),
                        None => ok = false,
                    }
                }
                ok.then_some((names, list.range))
            }
            other => self.fail(
                other.range(),
                "sources_for's second argument is a list of sources, as [source(\"VB0\"), source(\"VB1\")]",
            ),
        };
        let terminal = self.reference(bound.keyword("terminal")?, "terminal");
        let (group, (sources, sources_range), terminal) = (group?, sources?, terminal?);
        Some(SourcesFor {
            group: group.into(),
            sources,
            terminal: terminal.into(),
            place: self.place(call.range()).into(),
            sources_place: self.place(sources_range).into(),
            ..Default::default()
        })
    }

    fn condition_override(&mut self, expr: &Py) -> Option<ConditionOverride> {
        const PVT: Signature = signature(
            0,
            0,
            &[("corner", false), ("temperature", false), ("supply", false)],
        );
        if let Py::Call(call) = expr
            && word_of(call) == Some("condition")
        {
            return self.fail(
                call.func.range(),
                "condition() is the condition that an expression reads: an instance's own is pvt(...), as at = pvt(corner = \"tt\", temperature = 27, supply = 1.0)",
            );
        }
        let (call, _) = self.call_of(expr, &["pvt"], "at")?;
        let bound = self.bind(call, &PVT)?;
        if bound.keywords.is_empty() {
            return self.fail(call.range(), names::PVT_EMPTY);
        }
        let corner = match bound.keyword("corner") {
            Some(corner) => Some(self.reference(corner, "a corner")?),
            None => None,
        };
        let temperature = match bound.keyword("temperature") {
            Some(temperature) => Some(self.number(temperature, names::TEMPERATURE)?),
            None => None,
        };
        let supply = match bound.keyword("supply") {
            Some(supply) => Some(self.number(supply, names::SUPPLY)?),
            None => None,
        };
        Some(ConditionOverride {
            place: self.place(call.range()).into(),
            corner: corner.into(),
            temperature,
            supply,
            ..Default::default()
        })
    }

    // -----------------------------------------------------------------------
    // A spec.
    // -----------------------------------------------------------------------

    fn spec(&mut self, call: &ExprCall) -> Option<Spec> {
        const SPEC: Signature = signature(
            0,
            0,
            &[
                ("dc_states", false),
                ("no_dc_state", false),
                ("activities", false),
                ("no_activity", false),
                ("no_steering", false),
                ("tests", true),
            ],
        );
        let bound = self.bind(call, &SPEC)?;
        let mut ok = true;
        let mut reason = |reader: &mut Self, keyword: &str, what: &str| match bound.keyword(keyword)
        {
            Some(expr) => {
                let read = reader.reason(expr, what);
                ok &= read.is_some();
                read
            }
            None => None,
        };
        let no_dc_state = reason(self, "no_dc_state", "no_dc_state");
        let no_activity = reason(self, "no_activity", "no_activity");
        let no_steering = reason(self, "no_steering", "no_steering");
        let dc_states = match bound.keyword("dc_states") {
            Some(states) => self.dc_states(states),
            None => Some(Vec::new()),
        };
        let activities = match bound.keyword("activities") {
            Some(activities) => self.activities(activities),
            None => Some(Vec::new()),
        };
        let tests = self.tests(bound.keyword("tests")?);
        if !ok {
            return None;
        }
        Some(Spec {
            dc_states: dc_states?,
            no_dc_state: no_dc_state.into(),
            activities: activities?,
            no_activity: no_activity.into(),
            no_steering: no_steering.into(),
            tests: tests?,
            ..Default::default()
        })
    }

    fn dc_states(&mut self, expr: &Py) -> Option<Vec<DcState>> {
        const DC_STATE: Signature = entry(1, 1, &[("typical", false), ("steered", false)]);
        let entries = self.dict(expr, "dc_states", Key::Name)?;
        let mut states = Vec::new();
        let mut ok = true;
        for (name, range, value) in entries {
            let read = (|| {
                let (call, _) = self.call_of(value, &["dc_state"], &format!("DC state {name}"))?;
                let bound = self.bind(call, &DC_STATE)?;
                let fixture = self.fixture_use(bound.positional[0]);
                let typical = match bound.keyword("typical") {
                    Some(typical) => Some(self.flag(typical, "typical")?.value),
                    None => Some(false),
                };
                let steered = match bound.keyword("steered") {
                    Some(steered) => Some(self.local(steered, "steered", Kind::OwnPort)?),
                    None => None,
                };
                Some(DcState {
                    name: name.clone(),
                    place: self.place(range).into(),
                    fixture: fixture?.into(),
                    typical: typical?,
                    steered: steered.into(),
                    doc: bound.doc,
                    ..Default::default()
                })
            })();
            match read {
                Some(state) => states.push(state),
                None => ok = false,
            }
        }
        ok.then_some(states)
    }

    fn activities(&mut self, expr: &Py) -> Option<Vec<Activity>> {
        const ACTIVITY: Signature = entry(
            1,
            1,
            &[
                ("stop", true),
                ("step", true),
                ("max_step", false),
                ("period", true),
                ("steered", false),
            ],
        );
        let entries = self.dict(expr, "activities", Key::Name)?;
        let mut activities = Vec::new();
        let mut ok = true;
        for (name, range, value) in entries {
            let read = (|| {
                let (call, _) = self.call_of(value, &["activity"], &format!("activity {name}"))?;
                let bound = self.bind(call, &ACTIVITY)?;
                let fixture = self.fixture_use(bound.positional[0]);
                let stop = self.expression(bound.keyword("stop")?, false);
                let step = self.expression(bound.keyword("step")?, false);
                let max_step = match bound.keyword("max_step") {
                    Some(max_step) => Some(self.expression(max_step, false)?),
                    None => None,
                };
                let period = self.expression(bound.keyword("period")?, false);
                let steered = match bound.keyword("steered") {
                    Some(Py::List(list)) => {
                        let mut names = Vec::new();
                        for item in &list.elts {
                            names.push(self.local(item, "each of steered", Kind::OwnPort)?);
                        }
                        names
                    }
                    Some(one) => {
                        vec![self.local(one, "steered", Kind::OwnPort)?]
                    }
                    None => Vec::new(),
                };
                Some(Activity {
                    name: name.clone(),
                    place: self.place(range).into(),
                    fixture: fixture?.into(),
                    stop: stop?.into(),
                    step: step?.into(),
                    max_step: max_step.into(),
                    period: period?.into(),
                    steered,
                    doc: bound.doc,
                    ..Default::default()
                })
            })();
            match read {
                Some(activity) => activities.push(activity),
                None => ok = false,
            }
        }
        ok.then_some(activities)
    }

    fn tests(&mut self, expr: &Py) -> Option<Vec<Test>> {
        const TEST: Signature = entry(
            0,
            0,
            &[
                ("run_only", false),
                ("conditions", false),
                ("measures", false),
                ("derived", false),
                ("after_layout", false),
                ("expect", true),
            ],
        );
        let entries = self.dict(expr, "tests", Key::Name)?;
        let mut tests = Vec::new();
        let mut ok = true;
        for (name, range, value) in entries {
            if let Some(why) = names::test_refusal(&name) {
                self.error(range, why);
                ok = false;
                continue;
            }
            let read = (|| {
                let (call, _) = self.call_of(value, &["test"], &format!("test {name}"))?;
                let bound = self.bind(call, &TEST)?;
                let conditions = match bound.keyword("conditions") {
                    Some(conditions) => self.sum(conditions),
                    None => Some((Vec::new(), Vec::new())),
                };
                let measures = match bound.keyword("measures") {
                    Some(measures) => self.measures(measures),
                    None => Some(Vec::new()),
                };
                let derived = match bound.keyword("derived") {
                    Some(derived) => self.derived(derived),
                    None => Some(Vec::new()),
                };
                let after_layout = match bound.keyword("after_layout") {
                    Some(after) => self.after_layout_call(after, &name).map(Some),
                    None => Some(None),
                };
                let run_only = match bound.keyword("run_only") {
                    Some(marked) => self.run_only(marked).map(Some),
                    None => Some(None),
                };
                let expectations = self.expectations(bound.keyword("expect")?);
                let (conditions, added) = conditions?;
                let after_layout = after_layout?;
                Some(Test {
                    name: name.clone(),
                    place: self.place(range).into(),
                    conditions,
                    added,
                    measures: measures?,
                    derived: derived?,
                    expectations: expectations?,
                    doc: bound.doc,
                    after_layout: after_layout.into(),
                    run_only: run_only?.into(),
                    ..Default::default()
                })
            })();
            match read {
                Some(test) => tests.push(test),
                None => ok = false,
            }
        }
        ok.then_some(tests)
    }

    /// A non-empty list of distinct PDK names, as `pdks = ["<pdk>"]`.
    fn pdk_list(&mut self, expr: &Py) -> Option<Vec<Reference>> {
        let Py::List(list) = expr else {
            return self.fail(expr.range(), "pdks is a list of PDK names, as [\"<pdk>\"]");
        };
        if list.elts.is_empty() {
            return self.fail(
                list.range,
                "pdks lists at least one PDK, as [\"<pdk>\"]: omit pdks to apply to every PDK",
            );
        }
        let mut names: Vec<Reference> = Vec::new();
        let mut ok = true;
        for item in &list.elts {
            let Some((name, range)) = self.string(item, "a PDK name") else {
                ok = false;
                continue;
            };
            if name.is_empty() || name.chars().any(char::is_control) {
                self.error(
                    range,
                    format!(
                        "{} is no PDK name: write a non-empty name without control characters",
                        print::quote(&name)
                    ),
                );
                ok = false;
                continue;
            }
            if names.iter().any(|seen| seen.name == name) {
                self.error(range, names::twice("pdks", &name));
                ok = false;
                continue;
            }
            names.push(Reference {
                name,
                place: self.place(range).into(),
                ..Default::default()
            });
        }
        ok.then_some(names)
    }

    /// A test's mark that its spec's checks run it, and only the tests so
    /// marked: `run_only = True`, or the conditions of the test's that they
    /// run it at, a sum of products of axes and formulas of conditions, as
    /// its own `conditions` are; a reading's, which lint refuses in a
    /// commit. `False` is no mark, which the test leaves out.
    fn run_only(&mut self, expr: &Py) -> Option<RunOnly> {
        match expr {
            Py::BooleanLiteral(literal) if literal.value => Some(RunOnly {
                place: self.place(literal.range).into(),
                ..Default::default()
            }),
            Py::BooleanLiteral(literal) => self.fail(
                literal.range,
                "run_only = False marks nothing: remove run_only to run the test with the others",
            ),
            Py::Call(_) | Py::Name(_) | Py::BinOp(_) => {
                let (conditions, added) = self.sum(expr)?;
                Some(RunOnly {
                    place: self.place(expr.range()).into(),
                    conditions,
                    added,
                    ..Default::default()
                })
            }
            other => self.fail(
                other.range(),
                "run_only is True, which runs the test and only the tests so marked, or the \
                 conditions of the test's that they run it at, as corners(\"tt\") * \
                 temperatures(27)",
            ),
        }
    }

    /// Post-layout subset overrides on a test:
    /// `after_layout(conditions = ..., samples = ..., pdks = [...], why = "...")`.
    fn after_layout_call(&mut self, expr: &Py, test_name: &str) -> Option<AfterLayout> {
        const AFTER_LAYOUT: Signature = signature(
            0,
            0,
            &[
                ("conditions", false),
                ("samples", false),
                ("pdks", false),
                ("why", true),
            ],
        );
        let (call, _) = self.call_of(
            expr,
            &["after_layout"],
            &format!("after_layout of test {test_name}"),
        )?;
        let bound = self.bind(call, &AFTER_LAYOUT)?;
        let conditions = match bound.keyword("conditions") {
            Some(conditions) => self.sum(conditions),
            None => Some((Vec::new(), Vec::new())),
        };
        let samples = match bound.keyword("samples") {
            Some(samples) => {
                let parsed = match samples {
                    Py::NumberLiteral(number) => match &number.value {
                        Number::Int(int) => {
                            int.as_u64().and_then(|count| u32::try_from(count).ok())
                        }
                        _ => None,
                    },
                    _ => None,
                };
                match parsed {
                    Some(count) if count >= names::LEAST_SAMPLES => {
                        Some((count, Some(samples.range())))
                    }
                    Some(0) => {
                        self.error(
                            samples.range(),
                            "samples must be a whole number of at least 2 (omitting Monte Carlo after layout is not supported here)",
                        );
                        None
                    }
                    _ => {
                        let what = "samples is a whole number of samples, at least 2, as 20";
                        self.error(
                            samples.range(),
                            match samples {
                                Py::Name(name) => names::not_written(what, &name.id),
                                _ => what.to_string(),
                            },
                        );
                        None
                    }
                }
            }
            None => Some((0, None)),
        };
        let pdks = match bound.keyword("pdks") {
            Some(pdks) => self.pdk_list(pdks),
            None => Some(Vec::new()),
        };
        let why = self.reason(bound.keyword("why")?, "after_layout's why");
        let (conditions, added) = conditions?;
        let (samples, samples_range) = samples?;
        let pdks = pdks?;
        let why = why?;
        if conditions.is_empty() && samples == 0 {
            return self.fail(
                call.range(),
                "after_layout must set at least one of conditions or samples",
            );
        }
        Some(AfterLayout {
            place: self.place(call.range()).into(),
            conditions,
            added,
            samples,
            samples_place: samples_range.map(|r| self.place(r)).into(),
            pdks,
            why: why.into(),
            ..Default::default()
        })
    }

    /// A sum of products of axes, as conditions.py's `+` joins two sets,
    /// `corners("tt") * temperatures(-40, 27, 125) + corners("ff") *
    /// temperatures(-40)`: its first product's axes, and each product that
    /// it adds after it, in their order; one product adds none.
    fn sum(&mut self, expr: &Py) -> Option<(Vec<Axis>, Vec<Conditions>)> {
        let mut terms = Vec::new();
        let mut stack = vec![expr];
        while let Some(expr) = stack.pop() {
            match expr {
                Py::BinOp(binary) if binary.op == ruff_python_ast::Operator::Add => {
                    stack.push(&binary.right);
                    stack.push(&binary.left);
                }
                other => terms.push(other),
            }
        }
        let mut products = Vec::new();
        let mut ok = true;
        for term in terms {
            match self.conditions(term) {
                Some(axes) => products.push(axes),
                None => ok = false,
            }
        }
        if !ok {
            return None;
        }
        let mut products = products.into_iter();
        let first = products.next().unwrap_or_default();
        let added = products
            .map(|axes| Conditions {
                axes,
                ..Default::default()
            })
            .collect();
        Some((first, added))
    }

    /// A product of axes, `corners() * temperatures(-40, 27, 125)`.
    fn conditions(&mut self, expr: &Py) -> Option<Vec<Axis>> {
        let mut leaves = Vec::new();
        let mut stack = vec![expr];
        while let Some(expr) = stack.pop() {
            match expr {
                Py::BinOp(binary) if binary.op == ruff_python_ast::Operator::Mult => {
                    stack.push(&binary.right);
                    stack.push(&binary.left);
                }
                other => leaves.push(other),
            }
        }
        let mut axes = Vec::new();
        let mut ok = true;
        for leaf in leaves {
            match self.axis(leaf) {
                Some(axis) => axes.push(axis),
                None => ok = false,
            }
        }
        ok.then_some(axes)
    }

    /// An axis of conditions: a call of an axis's word, or a formula of
    /// conditions, by its name.
    fn axis(&mut self, expr: &Py) -> Option<Axis> {
        if let Py::Name(name) = expr {
            if let Some(why) = self.identifier_refusal(&name.id, name.range) {
                return self.fail(name.range, why);
            }
            return Some(Axis {
                place: self.place(name.range).into(),
                kind: Some(axis::Kind::Formula(Box::new(Reference {
                    name: name.id.to_string(),
                    place: self.place(name.range).into(),
                    ..Default::default()
                }))),
                ..Default::default()
            });
        }
        if let Py::BinOp(binary) = expr
            && binary.op == ruff_python_ast::Operator::Add
        {
            return self.fail(
                expr.range(),
                "a product of conditions multiplies axes and formulas of conditions, and no sum written in it: bind the sum to a formula, both = corners(\"tt\") + corners(\"ff\") * temperatures(-40), and multiply by its name",
            );
        }
        let mut forms: Vec<String> = AXES.iter().map(|word| format!("{word}(...)")).collect();
        forms.push("a formula of conditions, by its name".to_string());
        let is = format!("an axis of conditions is {}", or_listed(&forms));
        let (call, word) = match expr {
            Py::Call(call) => match word_of(call) {
                Some(word) if AXES.contains(&word) => (call, word),
                _ => return self.fail(call.func.range(), is),
            },
            other => return self.fail(other.range(), is),
        };
        if word == "points" {
            let points = self.points(call)?;
            return Some(Axis {
                place: self.place(call.range()).into(),
                kind: Some(axis::Kind::Points(Box::new(points))),
                ..Default::default()
            });
        }
        let bound = self.bind(call, &signature(0, usize::MAX, &[]))?;
        let kind = match word {
            "corners" | "passive_corners" => {
                let mut names = Vec::new();
                for arg in &bound.positional {
                    names.push(self.reference(arg, "a corner")?);
                }
                let names = Names {
                    names,
                    ..Default::default()
                };
                if word == "corners" {
                    axis::Kind::Corners(Box::new(names))
                } else {
                    axis::Kind::PassiveCorners(Box::new(names))
                }
            }
            "sweep" => axis::Kind::Sweep(Box::new(self.sweep(call, &bound.positional)?)),
            _ => {
                if bound.positional.is_empty() {
                    return self.fail(call.range(), format!("{word} takes one value or more"));
                }
                let what = if word == "temperatures" {
                    names::TEMPERATURE
                } else {
                    names::SUPPLY
                };
                let mut values = Vec::new();
                for arg in &bound.positional {
                    values.push(self.number(arg, what)?);
                }
                let numbers = Numbers {
                    values,
                    ..Default::default()
                };
                if word == "temperatures" {
                    axis::Kind::Temperatures(Box::new(numbers))
                } else {
                    axis::Kind::Supplies(Box::new(numbers))
                }
            }
        };
        Some(Axis {
            place: self.place(call.range()).into(),
            kind: Some(kind),
            ..Default::default()
        })
    }

    /// An axis of the block's own, `sweep("iin", q("5e-6 A"), q("20e-6 A"))`:
    /// its name, a string, as a test's, none of the condition's own; then its
    /// values, one or more, each a quantity written in place
    /// (`expression::written_quantity`).
    fn sweep(&mut self, call: &ExprCall, positional: &[&Py]) -> Option<Sweep> {
        let takes = "sweep takes the axis's name, a string, and its values, each a quantity written in place, as sweep(\"iin\", q(\"5 uA\"), q(\"20 uA\"))";
        let [name, values @ ..] = positional else {
            return self.fail(call.range(), takes);
        };
        if values.is_empty() {
            return self.fail(call.range(), takes);
        }
        let (name, range) = self.string(name, "an axis's name")?;
        if let Some(why) = names::axis_refusal(&name) {
            return self.fail(range, why);
        }
        let mut read = Vec::new();
        let mut ok = true;
        for value in values {
            let Some(expression) = self.expression(value, false) else {
                ok = false;
                continue;
            };
            if let Err((at, why)) = expression::written_quantity(&expression) {
                self.diagnostics.push(Diagnostic::new(self.file, at, why));
                ok = false;
                continue;
            }
            read.push(expression);
        }
        ok.then(|| Sweep {
            name: Reference {
                name,
                place: self.place(range).into(),
                ..Default::default()
            }
            .into(),
            values: read,
            ..Default::default()
        })
    }

    /// An axis of the block's own whose points assign several values at once,
    /// `points("transition", columns = ["before", "after"], rows = [[q("0 1"),
    /// q("7 1")], ...])`: its name, a string, as a sweep's; `columns`, a
    /// non-empty list of distinct column names; and `rows`, a non-empty list
    /// of rows, each a list of one quantity written in place per column.
    fn points(&mut self, call: &ExprCall) -> Option<Points> {
        const POINTS: Signature = signature(1, 1, &[("columns", true), ("rows", true)]);
        let bound = self.bind(call, &POINTS)?;
        let (name, name_range) = self.string(bound.positional[0], "an axis's name")?;
        let mut ok = true;
        if let Some(why) = names::axis_refusal(&name) {
            self.error(name_range, why);
            ok = false;
        }
        let columns_expr = bound.keyword("columns").expect("required keyword");
        let rows_expr = bound.keyword("rows").expect("required keyword");
        let mut columns = Vec::new();
        let mut columns_ok = true;
        match columns_expr {
            Py::List(list) if list.elts.is_empty() => {
                self.error(list.range, names::POINTS_COLUMNS_EMPTY);
                ok = false;
                columns_ok = false;
            }
            Py::List(list) => {
                let mut seen = BTreeSet::new();
                for item in &list.elts {
                    let Some((col, range)) = self.string(item, "a column's name") else {
                        ok = false;
                        columns_ok = false;
                        continue;
                    };
                    if let Some(why) = names::column_refusal(&col) {
                        self.error(range, why);
                        ok = false;
                    }
                    if !seen.insert(col.clone()) {
                        self.error(range, names::points_column_twice(&col));
                        ok = false;
                    }
                    columns.push(Reference {
                        name: col,
                        place: self.place(range).into(),
                        ..Default::default()
                    });
                }
            }
            other => {
                self.error(
                    other.range(),
                    "points' columns is a list of strings, as columns = [\"before\", \"after\"]",
                );
                ok = false;
                columns_ok = false;
            }
        }
        let col_names: Vec<&str> = columns.iter().map(|c| c.name.as_str()).collect();
        let mut rows = Vec::new();
        match rows_expr {
            Py::List(list) if list.elts.is_empty() => {
                self.error(list.range, names::POINTS_ROWS_EMPTY);
                ok = false;
            }
            Py::List(list) => {
                for (row_index, item) in list.elts.iter().enumerate() {
                    let Py::List(row_list) = item else {
                        self.error(
                            item.range(),
                            "each row of points is a list of quantities written in place, as [q(\"0 1\"), q(\"7 1\")]",
                        );
                        ok = false;
                        continue;
                    };
                    if columns_ok && row_list.elts.len() != columns.len() {
                        self.error(
                            row_list.range,
                            names::points_row_len(
                                &name,
                                row_index + 1,
                                row_list.elts.len(),
                                &col_names,
                            ),
                        );
                        ok = false;
                    }
                    let mut values = Vec::new();
                    for value in &row_list.elts {
                        let Some(expression) = self.expression(value, false) else {
                            ok = false;
                            continue;
                        };
                        if let Err((at, why)) = expression::written_quantity(&expression) {
                            self.diagnostics.push(Diagnostic::new(self.file, at, why));
                            ok = false;
                            continue;
                        }
                        values.push(expression);
                    }
                    rows.push(PointRow {
                        values,
                        place: self.place(row_list.range).into(),
                        ..Default::default()
                    });
                }
            }
            other => {
                self.error(
                    other.range(),
                    "points' rows is a list of rows, each a list of quantities written in place, as rows = [[q(\"0 1\"), q(\"7 1\")]]",
                );
                ok = false;
            }
        }
        ok.then(|| Points {
            name: Reference {
                name,
                place: self.place(name_range).into(),
                ..Default::default()
            }
            .into(),
            columns,
            rows,
            ..Default::default()
        })
    }

    /// A test's measures, `[curve := bench().transfer_curve]`, each labelled
    /// with the name that its expectations read it by.
    fn measures(&mut self, expr: &Py) -> Option<Vec<Measure>> {
        let entries = self.labelled(expr, "measures", names::MEASURE_EXAMPLE, str::to_string)?;
        let mut measures = Vec::new();
        let mut ok = true;
        for (name, range, value) in entries {
            match self.measure(name, range, value) {
                Some(measure) => measures.push(measure),
                None => ok = false,
            }
        }
        ok.then_some(measures)
    }

    fn measure(&mut self, name: String, range: TextRange, expr: &Py) -> Option<Measure> {
        let (instance, population) = match expr {
            Py::Call(call) if word_of(call) == Some("wiring_ablation") => {
                return self.fail(call.func.range(), names::ABLATED_IN_A_SPEC);
            }
            Py::Call(_) => {
                let (call, word) = self.call_of(
                    expr,
                    &["monte_carlo", "gradients"],
                    &format!("measure {name}"),
                )?;
                if word == "monte_carlo" {
                    // A look's words, which say which devices draw: a
                    // spec's samples are its use's, every device drawing.
                    if let Some(found) = call.arguments.keywords.iter().find(|keyword| {
                        keyword
                            .arg
                            .as_ref()
                            .is_some_and(|arg| matches!(arg.id.as_str(), "only" | "without"))
                    }) {
                        let arg = found.arg.as_ref().expect("a keyword's name");
                        return self.fail(arg.range, names::masked_in_a_spec(arg.id.as_str()));
                    }
                    let bound = self.bind(call, &signature(1, 1, &[("samples", true)]))?;
                    let instance = self.measurement_reference(bound.positional[0]);
                    let samples = bound.keyword("samples")?;
                    let count = match samples {
                        Py::NumberLiteral(number) => match &number.value {
                            Number::Int(int) => int
                                .as_u64()
                                .and_then(|count| u32::try_from(count).ok())
                                .filter(|count| *count >= names::LEAST_SAMPLES),
                            _ => None,
                        },
                        _ => None,
                    };
                    let Some(count) = count else {
                        let what = "samples is a whole number of samples, at least 2, as 50";
                        return self.fail(
                            samples.range(),
                            match samples {
                                Py::Name(name) => names::not_written(what, &name.id),
                                _ => what.to_string(),
                            },
                        );
                    };
                    (
                        instance?,
                        Some(measure::Population::MonteCarlo(Box::new(MonteCarlo {
                            samples: count,
                            place: self.place(call.range()).into(),
                            ..Default::default()
                        }))),
                    )
                } else {
                    let bound = self.bind(call, &signature(1, 1, &[]))?;
                    (
                        self.measurement_reference(bound.positional[0])?,
                        Some(measure::Population::Gradients(Box::new(Gradients {
                            place: self.place(call.range()).into(),
                            ..Default::default()
                        }))),
                    )
                }
            }
            other => (self.measurement_reference(other)?, None),
        };
        Some(Measure {
            name,
            place: self.place(range).into(),
            instance: instance.into(),
            population,
            ..Default::default()
        })
    }

    /// `bench().<name>`, a measurement of the bench.
    fn measurement_reference(&mut self, expr: &Py) -> Option<Reference> {
        self.bench_reference(expr, "a measurement of the bench")
    }

    /// `bench().<name>`, what the bench names `<name>`, as `what` is.
    fn bench_reference(&mut self, expr: &Py, what: &str) -> Option<Reference> {
        if let Py::Attribute(attribute) = expr {
            match &*attribute.value {
                Py::Call(call) if word_of(call) == Some("bench") => {
                    if let Some(why) =
                        self.identifier_refusal(&attribute.attr.id, attribute.attr.range)
                    {
                        return self.fail(attribute.attr.range, why);
                    }
                    if !call.arguments.is_empty() {
                        return self.fail(
                            call.range(),
                            "bench() takes no argument: a spec reads what its bench names, as bench().offset",
                        );
                    }
                    return Some(Reference {
                        name: attribute.attr.id.to_string(),
                        place: self.place(attribute.attr.range).into(),
                        ..Default::default()
                    });
                }
                Py::Name(base) if base.id.as_str() == "bench" => {
                    return self.fail(
                        base.range,
                        format!(
                            "bench is a word, which stands before `(`: write bench().{}",
                            attribute.attr.id
                        ),
                    );
                }
                _ => {}
            }
        }
        self.fail(
            expr.range(),
            format!("{what} is read by its name there, as bench().offset"),
        )
    }

    /// A test's derived values, `[kick := greatest(abs(cycles.cycles[1:].kickback))]`,
    /// each labelled with the name that later derived values and expectations
    /// read it by.
    fn derived(&mut self, expr: &Py) -> Option<Vec<Derived>> {
        let entries = self.labelled(expr, "derived", names::DERIVED_EXAMPLE, str::to_string)?;
        let mut derived = Vec::new();
        let mut ok = true;
        for (name, range, value) in entries {
            match self.derived_entry(name, range, value) {
                Some(entry) => derived.push(entry),
                None => ok = false,
            }
        }
        ok.then_some(derived)
    }

    fn derived_entry(&mut self, name: String, range: TextRange, expr: &Py) -> Option<Derived> {
        let mut sum = false;
        let mut greatest = false;
        let mut least = false;
        let mut peak_to_peak = false;
        let mut greatest_to_least_ratio = false;
        let (mut over, mut per) = (None, None);
        let inner = match expr {
            Py::Call(call) if word_of(call) == Some(EACH) => {
                return self.fail(
                    call.range(),
                    "a derived value holds one figure, not each(...)'s several: reduce the collection with sum(...), greatest(...), least(...), peak_to_peak(...) or greatest_to_least_ratio(...), or write each(...) in expect",
                );
            }
            Py::Call(call) if word_of(call) == Some(WORST) => {
                return self.fail(
                    call.range(),
                    "a derived value holds one figure, not worst(...)'s several: reduce the collection with sum(...), greatest(...), least(...), peak_to_peak(...) or greatest_to_least_ratio(...), or write worst(...) in expect",
                );
            }
            Py::Call(call) if word_of(call) == Some(SUM) => {
                let read = &call.arguments;
                self.no_sum_over(call)?;
                let ([path], []) = (read.args.as_ref(), read.keywords.as_ref()) else {
                    return self.fail(call.range(), SUM_READS);
                };
                if let Py::Dict(_) = path {
                    return self.fail(call.range(), SUM_READS);
                }
                sum = true;
                path
            }
            Py::Call(call) if word_of(call) == Some(GREATEST) => {
                let (path, axes) = self.reduction(call, GREATEST, GREATEST_READS)?;
                (over, per) = axes;
                greatest = true;
                path
            }
            Py::Call(call) if word_of(call) == Some(LEAST) => {
                let (path, axes) = self.reduction(call, LEAST, LEAST_READS)?;
                (over, per) = axes;
                least = true;
                path
            }
            Py::Call(call) if word_of(call) == Some(PEAK_TO_PEAK) => {
                let (path, axes) = self.reduction(call, PEAK_TO_PEAK, PEAK_TO_PEAK_READS)?;
                (over, per) = axes;
                peak_to_peak = true;
                path
            }
            Py::Call(call) if word_of(call) == Some(GREATEST_TO_LEAST_RATIO) => {
                let (path, axes) =
                    self.reduction(call, GREATEST_TO_LEAST_RATIO, GREATEST_TO_LEAST_RATIO_READS)?;
                (over, per) = axes;
                greatest_to_least_ratio = true;
                path
            }
            other => other,
        };
        let value = self.expression(inner, true)?;
        Some(Derived {
            name,
            place: self.place(range).into(),
            value: value.into(),
            sum,
            greatest,
            least,
            peak_to_peak,
            greatest_to_least_ratio,
            over: over.into(),
            per: per.into(),
            ..Default::default()
        })
    }

    fn expectations(&mut self, expr: &Py) -> Option<Vec<Expectation>> {
        let Py::List(list) = expr else {
            return self.fail(expr.range(), "expect is a list, [at_least(...), ...]");
        };
        if list.elts.is_empty() {
            return self.fail(list.range, "a test expects something: expect is empty");
        }
        let mut expectations = Vec::new();
        let mut ok = true;
        for item in &list.elts {
            match self.expectation(item) {
                Some(expectation) => expectations.push(expectation),
                None => ok = false,
            }
        }
        ok.then_some(expectations)
    }

    fn expectation(&mut self, expr: &Py) -> Option<Expectation> {
        const FORMS: &[&str] = &["at_least", "at_most", "between", "within", "is_true"];
        const KEYWORDS: &[(&str, bool)] = &[("label", true), ("holds", false)];
        const WITHIN_KEYWORDS: &[(&str, bool)] = &[
            (names::ABSOLUTE, false),
            (names::RELATIVE, false),
            (names::FACTOR, false),
            ("label", true),
            ("holds", false),
        ];
        let (call, form) = self.call_of(expr, FORMS, "an expectation")?;
        let (count, keywords) = match form {
            "is_true" => (1, KEYWORDS),
            "at_least" | "at_most" => (2, KEYWORDS),
            "within" => (2, WITHIN_KEYWORDS),
            _ => (3, KEYWORDS),
        };
        let bound = self.bind(call, &entry(count, count, keywords))?;
        // A band's kind, the one keyword of the three that it is given.
        let band = if form == "within" {
            let given: Vec<(&str, TextRange, &Py)> = bound
                .keywords
                .iter()
                .copied()
                .filter(|(name, _, _)| names::BANDS.contains(name))
                .collect();
            match given.as_slice() {
                [] => return self.fail(call.range(), names::WITHIN_TAKES),
                [one] => Some(*one),
                [first, second, ..] => {
                    return self.fail(
                        second.1,
                        format!(
                            "within takes one of absolute, relative and factor, not both {} and {}",
                            first.0, second.0
                        ),
                    );
                }
            }
        } else {
            None
        };
        let (label, label_range) = self.string(bound.keyword("label")?, "a label")?;
        let holds = match bound.keyword("holds") {
            Some(holds) => Some(self.reference(holds, "what a limit holds, a guideline's name")?),
            None => None,
        };
        if label.trim().is_empty() {
            return self.fail(
                label_range,
                "a label names the expectation in its report: it is empty",
            );
        }
        // A value written `each(...)`, several figures, each held to the
        // limit apart: a path across a collection, or a dict written here,
        // its entries in their order; `worst(...)` of such a path, every
        // figure held to it; or `sum(...)`, `greatest(...)`, `least(...)`,
        // `peak_to_peak(...)` or `greatest_to_least_ratio(...)` of one, its
        // figures reduced to one; and the flag.
        let mut each = false;
        let mut every = false;
        let mut sum = false;
        let mut greatest = false;
        let mut least = false;
        let mut peak_to_peak = false;
        let mut greatest_to_least_ratio = false;
        let (mut over, mut per) = (None, None);
        let mut entries = Some(Vec::new());
        let mut operands = Vec::new();
        for (index, arg) in bound.positional.iter().enumerate() {
            let arg = match arg {
                Py::Call(call) if index == 0 && word_of(call) == Some(EACH) => {
                    let read = &call.arguments;
                    let [map] = read.args.as_ref() else {
                        return self.fail(call.range(), EACH_READS);
                    };
                    if !read.keywords.is_empty() {
                        return self.fail(call.range(), EACH_READS);
                    }
                    each = true;
                    if let Py::Dict(_) = map {
                        entries = self.each_entries(map);
                        continue;
                    }
                    map
                }
                Py::Call(call) if index == 0 && word_of(call) == Some(WORST) => {
                    let read = &call.arguments;
                    let ([path], []) = (read.args.as_ref(), read.keywords.as_ref()) else {
                        return self.fail(call.range(), WORST_READS);
                    };
                    if let Py::Dict(_) = path {
                        return self.fail(call.range(), WORST_READS);
                    }
                    every = true;
                    path
                }
                Py::Call(call) if index == 0 && word_of(call) == Some(SUM) => {
                    let read = &call.arguments;
                    self.no_sum_over(call)?;
                    let ([path], []) = (read.args.as_ref(), read.keywords.as_ref()) else {
                        return self.fail(call.range(), SUM_READS);
                    };
                    if let Py::Dict(_) = path {
                        return self.fail(call.range(), SUM_READS);
                    }
                    sum = true;
                    path
                }
                Py::Call(call) if index == 0 && word_of(call) == Some(GREATEST) => {
                    let (path, axes) = self.reduction(call, GREATEST, GREATEST_READS)?;
                    (over, per) = axes;
                    greatest = true;
                    path
                }
                Py::Call(call) if index == 0 && word_of(call) == Some(LEAST) => {
                    let (path, axes) = self.reduction(call, LEAST, LEAST_READS)?;
                    (over, per) = axes;
                    least = true;
                    path
                }
                Py::Call(call) if index == 0 && word_of(call) == Some(PEAK_TO_PEAK) => {
                    let (path, axes) = self.reduction(call, PEAK_TO_PEAK, PEAK_TO_PEAK_READS)?;
                    (over, per) = axes;
                    peak_to_peak = true;
                    path
                }
                Py::Call(call) if index == 0 && word_of(call) == Some(GREATEST_TO_LEAST_RATIO) => {
                    let (path, axes) = self.reduction(
                        call,
                        GREATEST_TO_LEAST_RATIO,
                        GREATEST_TO_LEAST_RATIO_READS,
                    )?;
                    (over, per) = axes;
                    greatest_to_least_ratio = true;
                    path
                }
                other if index > 0 => {
                    operands.push(self.limit_operand(other));
                    continue;
                }
                other => other,
            };
            operands.push(self.expression(arg, true));
        }
        let by = band.map(|(name, _, value)| (name, self.limit_operand(value)));
        let operands: Vec<Expression> = operands.into_iter().collect::<Option<_>>()?;
        let by = match by {
            Some((name, operand)) => Some((name, operand?)),
            None => None,
        };
        let entries = entries?;
        let mut operands = operands.into_iter();
        let value = if entries.is_empty() {
            Some(operands.next().expect("a value"))
        } else {
            None
        };
        let mut next = || operands.next().expect("the form's operands");
        let limit = match form {
            "is_true" => expectation::Limit::IsTrue(true),
            "at_least" => expectation::Limit::AtLeast(Box::new(next())),
            "at_most" => expectation::Limit::AtMost(Box::new(next())),
            "between" => expectation::Limit::Between(Box::new(Range {
                low: next().into(),
                high: next().into(),
                ..Default::default()
            })),
            _ => {
                let (name, operand) = by.expect("a band's kind");
                let operand = Box::new(operand);
                let by = match name {
                    names::ABSOLUTE => tolerance::By::Absolute(operand),
                    names::RELATIVE => tolerance::By::Relative(operand),
                    _ => tolerance::By::Factor(operand),
                };
                expectation::Limit::Within(Box::new(Tolerance {
                    target: next().into(),
                    by: Some(by),
                    ..Default::default()
                }))
            }
        };
        let found = Expectation {
            label,
            place: self.place(label_range).into(),
            value: value.into(),
            limit: Some(limit),
            doc: bound.doc,
            holds: holds.into(),
            each,
            every,
            sum,
            greatest,
            least,
            peak_to_peak,
            greatest_to_least_ratio,
            over: over.into(),
            per: per.into(),
            entries,
            ..Default::default()
        };
        // Its label, of a label's characters, and `{}` in `each(...)`'s
        // alone, once, as the model's structure holds it.
        if let Some(why) = names::label_refusal(&found.label, Some(names::Measured::of(&found))) {
            return self.fail(label_range, why);
        }
        Some(found)
    }

    /// An operand of an expectation's limit, a bound, a target or a band's
    /// tolerance: an expression, or a bound of each key's own, `each(...)`
    /// of a path across a collection with the value's keys,
    /// `each(point.weights)`.
    fn limit_operand(&mut self, arg: &Py) -> Option<Expression> {
        match arg {
            Py::Call(call) if word_of(call) == Some(EACH) => {
                let read = &call.arguments;
                let ([path], []) = (read.args.as_ref(), read.keywords.as_ref()) else {
                    return self.fail(call.range(), names::EACH_LIMIT);
                };
                if let Py::Dict(_) = path {
                    return self.fail(call.range(), names::EACH_LIMIT);
                }
                let mut bound = self.expression(path, true)?;
                bound.each = true;
                Some(bound)
            }
            other => self.expression(other, true),
        }
    }

    /// The argument of a reduction, `greatest(...)`, `least(...)`,
    /// `peak_to_peak(...)` or `greatest_to_least_ratio(...)`, `call` of
    /// `word`, one by position, and, of a reduction over the test's
    /// conditions, its `over` and `per`, the axes that it collapses and those
    /// that it keeps (`axis_names`): `per` beside `over` alone, each given
    /// once.
    #[allow(clippy::type_complexity)]
    fn reduction<'e>(
        &mut self,
        call: &'e ExprCall,
        word: &str,
        reads: &str,
    ) -> Option<(&'e Py, (Option<AxisNames>, Option<AxisNames>))> {
        let read = &call.arguments;
        let [path] = read.args.as_ref() else {
            return self.fail(call.range(), reads);
        };
        if let Py::Dict(_) = path {
            return self.fail(call.range(), reads);
        }
        let (mut over, mut per) = (None, None);
        for keyword in &read.keywords {
            let Some(arg) = &keyword.arg else {
                return self.fail(
                    keyword.range,
                    format!("`**` in {word}(...): write each keyword"),
                );
            };
            let name = arg.id.as_str();
            let slot = match name {
                OVER => &mut over,
                PER => &mut per,
                _ => {
                    return self.fail(
                        arg.range,
                        format!("{word} has no keyword {name}: {}", names::OVER_PER),
                    );
                }
            };
            if slot.is_some() {
                return self.fail(arg.range, names::given_twice(name));
            }
            *slot = Some(self.axis_names(&keyword.value, name)?);
        }
        if per.is_some() && over.is_none() {
            return self.fail(call.range(), names::PER_ALONE);
        }
        Some((path, (over, per)))
    }

    /// The axes that a reduction over conditions names in `keyword`, `over`
    /// or `per`, `expr`: an axis's name, `"temperature"`, a list of them,
    /// `["corner", "supply"]`, of one or more, or a spec's formula of a list
    /// of axes' names, by its name, `kept`.
    fn axis_names(&mut self, expr: &Py, keyword: &str) -> Option<AxisNames> {
        let what = names::axis_names_are(keyword);
        match expr {
            Py::Name(name) => {
                let id = name.id.to_string();
                if let Some(why) = self.identifier_refusal(&id, name.range) {
                    return self.fail(name.range, why);
                }
                Some(AxisNames {
                    formula: Reference {
                        name: id,
                        place: self.place(name.range).into(),
                        ..Default::default()
                    }
                    .into(),
                    ..Default::default()
                })
            }
            Py::List(list) => {
                if list.elts.is_empty() {
                    return self.fail(list.range, names::axis_names_empty(keyword));
                }
                let mut found = Vec::new();
                for item in &list.elts {
                    found.push(self.axis_name(item, &what)?);
                }
                Some(AxisNames {
                    names: found,
                    ..Default::default()
                })
            }
            Py::StringLiteral(_) => Some(AxisNames {
                names: vec![self.axis_name(expr, &what)?],
                ..Default::default()
            }),
            other => self.fail(other.range(), what),
        }
    }

    /// An axis's name, a string, `expr`, as `what` says it is written.
    fn axis_name(&mut self, expr: &Py, what: &str) -> Option<Reference> {
        let Py::StringLiteral(_) = expr else {
            return self.fail(expr.range(), what);
        };
        let found = self.reference(expr, "an axis's name")?;
        if let Some(why) = names::refusal(&found.name, "an axis", Key::Name, true) {
            let range = expr.range();
            return self.fail(range, why);
        }
        Some(found)
    }

    /// That `call`, `sum(...)`, takes no `over` or `per`: a sum over the
    /// conditions is refused, as corners are no population.
    fn no_sum_over(&mut self, call: &ExprCall) -> Option<()> {
        for keyword in &call.arguments.keywords {
            if let Some(arg) = &keyword.arg
                && matches!(arg.id.as_str(), OVER | PER)
            {
                return self.fail(arg.range, names::NO_SUM_OVER);
            }
        }
        Some(())
    }

    /// The figures of `each({...})`, its dict `map`: each key a name, once,
    /// and each value an expression as an expectation's value is, in their
    /// written order; at least one.
    fn each_entries(&mut self, map: &Py) -> Option<Vec<Binding>> {
        let found = self.dict(map, names::EACH_DICT, Key::Name)?;
        if found.is_empty() {
            return self.fail(map.range(), names::EACH_EMPTY);
        }
        let mut entries = Vec::new();
        let mut ok = true;
        for (name, range, value) in found {
            match self.expression(value, true) {
                Some(value) => entries.push(Binding {
                    name,
                    place: self.place(range).into(),
                    value: value.into(),
                    ..Default::default()
                }),
                None => ok = false,
            }
        }
        ok.then_some(entries)
    }
}

/// The word of an expectation's value of several, each held to the limit
/// apart: a map of a measure's figures, `each(headroom.voltages)`, or a
/// dict written in the file, `each({"low": low.dc_gain, ...})`.
pub(crate) const EACH: &str = "each";

/// The word of an expectation's value of several, every one held to the
/// limit, one measurement of the one nearest failing:
/// `worst(curve.current_budget)`.
pub(crate) const WORST: &str = "worst";

/// The word of an expectation's value of the sum of several figures, one
/// measurement: `sum(abs(layout().coupling["ibias"]))`.
pub(crate) const SUM: &str = "sum";

/// The word of an expectation's value of the greatest of several figures, one
/// measurement: `greatest(abs(cycles.cycles[1:].kickback))`.
pub(crate) const GREATEST: &str = "greatest";

/// The word of an expectation's value of the least of several figures, one
/// measurement: `least(cycles.cycles[1:].kickback)`.
pub(crate) const LEAST: &str = "least";

/// The word of an expectation's value of the greatest less the least of
/// several figures, one measurement: `peak_to_peak(cycles.cycles[1:].kickback)`.
pub(crate) const PEAK_TO_PEAK: &str = "peak_to_peak";

/// The keyword of a reduction over the test's conditions that names the
/// axes that it collapses.
pub(crate) const OVER: &str = "over";

/// The keyword of a reduction over the test's conditions that names the
/// axes that it keeps.
pub(crate) const PER: &str = "per";

/// What `sum(...)` reads, as its refusals say.
const SUM_READS: &str = "sum(...) adds the figures of one path across a collection's elements, or of an expression of it, as sum(abs(layout().coupling[\"ibias\"])) or sum(curve.current_budget)";

/// What `greatest(...)` reads, as its refusals say.
const GREATEST_READS: &str = "greatest(...) takes the greatest of the figures of one path across a collection's elements, or of an expression of it, as greatest(abs(cycles.cycles[1:].kickback)) or greatest(curve.current_budget)";

/// What `least(...)` reads, as its refusals say.
const LEAST_READS: &str = "least(...) takes the least of the figures of one path across a collection's elements, or of an expression of it, as least(cycles.cycles[1:].kickback) or least(curve.current_budget)";

/// What `peak_to_peak(...)` reads, as its refusals say.
const PEAK_TO_PEAK_READS: &str = "peak_to_peak(...) takes the greatest less the least of the figures of one path across a collection's elements, or of an expression of it, as peak_to_peak(cycles.cycles[1:].kickback) or peak_to_peak(curve.current_budget)";

/// What `greatest_to_least_ratio(...)` reads, as its refusals say.
const GREATEST_TO_LEAST_RATIO_READS: &str = "greatest_to_least_ratio(...) takes the greatest over the least of the figures of one path across a collection's elements, or of an expression of it, as greatest_to_least_ratio(each_output.currents) or greatest_to_least_ratio(abs(curve.current_budget))";

/// What `worst(...)` reads, as its refusals say.
const WORST_READS: &str = "worst(...) reads one path of a measure's result across a collection's elements, as worst(curve.current_budget) or worst(cycles.cycles[1:].decision_time)";

/// What `each(...)` reads, as its refusals say.
const EACH_READS: &str = "each(...) reads one path of a measure's result across a collection's elements, as each(headroom.voltages) or each(curve.current_budget), or one dict of figures, as each({\"low\": low.dc_gain, \"high\": high.dc_gain})";

/// Why a file of `length` bytes, as written or as the format writes it,
/// is too long.
pub(crate) fn too_long(length: usize) -> String {
    format!(
        "a file is at most {MOST_LENGTH} bytes long, as it is written and as the format writes it, and this is {length}: a bench or a spec is a few kilobytes"
    )
}

/// Where and why `text`, lexed in `mode`, is past the bounds that keep
/// Ruff's parser from recursing deeply, if it is: more than `MOST_OPERATORS`
/// tokens that deepen a tree charged to an expression and the brackets
/// around it, `outer` of them charged before `text` by the brackets that
/// it stands in, or, with `nesting`, more brackets nested than its limit,
/// refused with its words. Its tokens show both, as the lexer recurses
/// nowhere: so a bracket inside a string is no bracket. A text made
/// canonical nests no deeper, but may be charged more, as a pair of
/// parentheses that it leaves out closed its operators' charge, so the
/// reader holds the canonical text to the charge too (print.rs, `faults`).
pub(crate) fn bounded(
    text: &str,
    mode: Mode,
    outer: usize,
    nesting: Option<(usize, &str)>,
) -> Option<(TextRange, String)> {
    // The lexer is Ruff's own, which its parser runs; doc(hidden) in the
    // pinned version, whose upgrade is an MR of its own.
    let mut lexer = ruff_python_parser::lexer::lex(text, mode);
    // Each open bracket, by its token, and what has been charged since its
    // last comma; a newline inside brackets continues their expression, and
    // one outside them ends a statement, where no bracket is open. An
    // opening bracket is charged to the bracket around it, which keeps the
    // charge until its next comma.
    let mut levels: Vec<(TokenKind, usize)> = vec![(TokenKind::EndOfFile, 0)];
    loop {
        let kind = lexer.next_token();
        let range = lexer.current_range();
        let within = levels.last().expect("a level").0;
        match kind {
            TokenKind::EndOfFile => return None,
            TokenKind::Identifier
            | TokenKind::Int
            | TokenKind::Float
            | TokenKind::Complex
            | TokenKind::String
            | TokenKind::True
            | TokenKind::False
            | TokenKind::None
            | TokenKind::Comment
            | TokenKind::NonLogicalNewline => continue,
            TokenKind::Equal if within == TokenKind::Lpar => continue,
            TokenKind::Colon if within == TokenKind::Lbrace => continue,
            // A label's `:=`, in a list of labelled entries, as a dict
            // entry's `:`.
            TokenKind::ColonEqual if within == TokenKind::Lsqb => continue,
            TokenKind::Comma | TokenKind::Newline => {
                levels.last_mut().expect("a level").1 = 0;
                continue;
            }
            TokenKind::Rpar | TokenKind::Rsqb | TokenKind::Rbrace => {
                if levels.len() > 1 {
                    levels.pop();
                }
                continue;
            }
            _ => {}
        }
        levels.last_mut().expect("a level").1 += 1;
        if outer + levels.iter().map(|(_, charged)| charged).sum::<usize>() > MOST_OPERATORS {
            return Some((
                range,
                format!(
                    "more than {MOST_OPERATORS} operators, brackets and keywords in an expression and the brackets around it: compute a part of it apart"
                ),
            ));
        }
        if matches!(kind, TokenKind::Lpar | TokenKind::Lsqb | TokenKind::Lbrace) {
            levels.push((kind, 0));
            if let Some((most, words)) = nesting
                && levels.len() > most + 1
            {
                return Some((range, words.to_string()));
            }
        }
    }
}

/// What a comment outside the file comment is refused with.
const COMMENT: &str = "a comment: `#` lines belong at the top of a bench or spec; a note is a doc = \"...\" on the entry that it describes";

/// Whether `value`, bound at the top of a bench, is a fixture.
fn is_fixture(value: &Py) -> bool {
    matches!(value, Py::Call(call) if word_of(call) == Some("fixture"))
}

/// Whether `value`, a formula's, is conditions: a sum, of `+`, of products,
/// of `*`, of which a factor calls an axis, `corners(...)`,
/// `passive_corners(...)`, `temperatures(...)`, `supplies(...)`,
/// `sweep(...)` or `points(...)`, or names one of `conditions`, the formulas of conditions
/// above it, so that a formula's kind is what the bindings that it reads
/// make it: an alias of conditions, `other = pvt`, is conditions. Read
/// without recursing along it.
fn is_conditions(value: &Py, conditions: &[String]) -> bool {
    let mut stack = vec![value];
    while let Some(expr) = stack.pop() {
        match expr {
            Py::BinOp(binary)
                if matches!(
                    binary.op,
                    ruff_python_ast::Operator::Mult | ruff_python_ast::Operator::Add
                ) =>
            {
                stack.push(&binary.right);
                stack.push(&binary.left);
            }
            Py::Call(call) if word_of(call).is_some_and(|word| AXES.contains(&word)) => {
                return true;
            }
            Py::Name(name) if conditions.iter().any(|found| found == name.id.as_str()) => {
                return true;
            }
            _ => {}
        }
    }
    false
}

/// Whether `expr` is a kind's word's call, `net(...)`, whatever it is around.
fn refers(expr: &Py) -> bool {
    matches!(
        shape(expr),
        Shape::Reference(..) | Shape::Malformed(_) | Shape::Pin(_)
    )
}

/// Whether `expr` names something, by a reference or by a string.
fn names_one(expr: &Py) -> bool {
    refers(expr) || matches!(expr, Py::StringLiteral(_))
}

/// The word that `call` calls, where it is a name.
fn word_of(call: &ExprCall) -> Option<&str> {
    match &*call.func {
        Py::Name(name) => Some(name.id.as_str()),
        _ => None,
    }
}

/// `items` joined by "or": "a", "a or b", "a, b or c".
fn or_listed(items: &[String]) -> String {
    match items {
        [] => "nothing".to_string(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
    }
}
