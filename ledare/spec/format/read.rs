//! Reading: a bench file's or a spec file's text to its model, or every
//! diagnostic of reading it, each at its place. Reading knows the format's
//! words and the shape of each, and that every expression converts; it
//! knows no block, fixture or type, which the checker reads (check.rs).
//! Ruff's syntax tree stays in this module and expression.rs.

use ruff_python_ast::token::TokenKind;
use ruff_python_ast::{Expr as Py, ExprCall, Number, PySourceType, Stmt, StringFlags, UnaryOp};
use ruff_python_parser::{Mode, parse_unchecked_source};
use ruff_text_size::{Ranged, TextRange};

use crate::diagnostic::{At, Diagnostic, File, Lines, listed, to_u32};
use crate::expression;
use crate::model::{
    Activity, Argument, Axis, Bench, Binding, ConditionOverride, DcState, Drawing, Element,
    Expectation, Expression, Fixture, FixtureParameter, FixtureUse, Flag, Gradients, Instance,
    Measure, MonteCarlo, Names, Numbers, Passive, Place, Range, Reason, Reference, References,
    Source, Spec, Test, Tolerance, argument, axis, element, expectation, measure,
};
use crate::names::{self, Key};
use crate::roles::ElementKind;

/// The largest file that reading takes, in bytes: a bench is a few
/// kilobytes.
pub const MOST_LENGTH: usize = 256 * 1024;

/// The most brackets that a file nests: a bench's words nest four or five,
/// and an expression in one at most `quantity_from_python::MOST_NESTING`.
pub const MOST_NESTING: usize = 64;

/// The most tokens that may deepen a tree that an expression and the
/// brackets around it hold between their commas: every token but a name, a
/// number, a string or `True`, `False` and `None`, which are leaves, a comma,
/// a closing bracket, a newline or a comment, a keyword argument's `=` and a
/// dict entry's `:`. Each operator, `.`, `if` and `else`, `lambda`, `not`,
/// `and`, `or`, a comparison and each opening bracket, of a call, a subscript,
/// a group or a collection, is charged, as a chain of any of them is a chain
/// of nodes, some of which Ruff's parser reads by recursion, so that no
/// construct is left out by being named, and neither the parsing nor the
/// tree's dropping recurses deeply. More than an expression's depth,
/// `quantity::evaluator::MOST_DEPTH`, allows, so that it refuses only what
/// would be refused anyway; the OTA's files charge at most 12. At this
/// budget and `MOST_NESTING`, reading a spec takes at most 544 KiB of stack
/// in the tests' fastbuild, of a chain of starred arguments' nested calls,
/// where a test's thread has 2 MiB.
pub const MOST_OPERATORS: usize = 256;

/// Reads `text`, a bench file: its model, or every diagnostic of reading it,
/// in the order of the text.
pub fn read_bench(text: &str) -> Result<Bench, Vec<Diagnostic>> {
    let mut reader = Reader::new(text, File::Bench);
    let bench = reader.file("bench", Reader::bench);
    reader.done(bench)
}

/// Reads `text`, a spec file: its model, or every diagnostic of reading it,
/// in the order of the text.
pub fn read_spec(text: &str) -> Result<Spec, Vec<Diagnostic>> {
    let mut reader = Reader::new(text, File::Spec);
    let spec = reader.file("spec", Reader::spec);
    reader.done(spec)
}

/// A call's arguments bound to a word's signature.
struct Bound<'e> {
    positional: Vec<&'e Py>,
    keywords: Vec<(&'e str, TextRange, &'e Py)>,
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
/// its keywords, each whether it must be written; `others` where it takes
/// keywords of any name, a type's parameters.
struct Signature {
    least: usize,
    most: usize,
    keywords: &'static [(&'static str, bool)],
    others: bool,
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
    }
}

struct Reader<'t> {
    text: &'t str,
    file: File,
    lines: Lines<'t>,
    diagnostics: Vec<Diagnostic>,
}

impl<'t> Reader<'t> {
    fn new(text: &'t str, file: File) -> Reader<'t> {
        Reader {
            text,
            file,
            lines: Lines::new(text),
            diagnostics: Vec::new(),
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
            self.error(
                at,
                format!("a file is at most {MOST_LENGTH} bytes long: a bench or a spec is a few kilobytes"),
            );
            return false;
        }
        // The lexer is Ruff's own, which its parser runs; doc(hidden) in
        // the pinned version, whose upgrade is an MR of its own.
        let mut lexer = ruff_python_parser::lexer::lex(self.text, Mode::Module);
        // Each open bracket, by its token, and what has been charged since
        // its last comma; a newline inside brackets continues their
        // expression, and one outside them ends a statement, where no
        // bracket is open. An opening bracket is charged to the bracket
        // around it, which keeps the charge until its next comma.
        let mut levels: Vec<(TokenKind, usize)> = vec![(TokenKind::EndOfFile, 0)];
        loop {
            let kind = lexer.next_token();
            let range = lexer.current_range();
            let within = levels.last().expect("a level").0;
            match kind {
                TokenKind::EndOfFile => return true,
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
            if levels.iter().map(|(_, charged)| charged).sum::<usize>() > MOST_OPERATORS {
                self.error(
                    range,
                    format!(
                        "more than {MOST_OPERATORS} operators, brackets and keywords in an expression and the brackets around it: compute a part of it apart"
                    ),
                );
                return false;
            }
            if matches!(kind, TokenKind::Lpar | TokenKind::Lsqb | TokenKind::Lbrace) {
                levels.push((kind, 0));
                if levels.len() > MOST_NESTING + 1 {
                    self.error(
                        range,
                        format!("a file nests at most {MOST_NESTING} brackets"),
                    );
                    return false;
                }
            }
        }
    }

    /// The file's one call of `word`, read by `read`.
    fn file<T>(&mut self, word: &str, read: fn(&mut Self, &ExprCall) -> Option<T>) -> Option<T> {
        if !self.guard() {
            return None;
        }
        let parsed = parse_unchecked_source(self.text, PySourceType::Python);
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
        if syntax {
            return None;
        }
        let shape = format!(
            "a {word} file is one call, {word}(...), and comments: it has no other statement"
        );
        let mut found = None;
        for statement in &parsed.syntax().body {
            match statement {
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
            return self.fail(
                end,
                format!("a {word} file is a call {word}(...), which it lacks"),
            );
        };
        read(self, call)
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
            if keywords.iter().any(|(seen, _, _)| *seen == name) {
                self.error(arg.range, names::given_twice(name));
                ok = false;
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
        ok.then_some(Bound {
            positional,
            keywords,
        })
    }

    /// `expr`, a string literal of one part, and where its value stands.
    fn string(&mut self, expr: &Py, what: &str) -> Option<(String, TextRange)> {
        match expr {
            Py::StringLiteral(literal) if literal.value.is_implicit_concatenated() => self.fail(
                literal.range,
                format!("strings written side by side: {what} is one string"),
            ),
            Py::StringLiteral(literal) => Some((literal.value.to_str().to_string(), literal.range)),
            other => self.fail(other.range(), format!("{what} is a string, as \"...\"")),
        }
    }

    fn reference(&mut self, expr: &Py, what: &str) -> Option<Reference> {
        let (name, range) = self.string(expr, what)?;
        Some(Reference {
            name,
            place: self.place(range).into(),
            ..Default::default()
        })
    }

    fn reason(&mut self, expr: &Py, what: &str) -> Option<Reason> {
        let (why, range) = self.string(expr, what)?;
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
            if let Some(why) = names::refusal(&name, what, key) {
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
        match value {
            Some(value) if value.is_finite() => Some(if negative { -value } else { value }),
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

    fn bench(&mut self, call: &ExprCall) -> Option<Bench> {
        const BENCH: Signature = signature(0, 0, &[("fixtures", true), ("measurements", true)]);
        let bound = self.bind(call, &BENCH)?;
        let fixtures = self.fixtures(bound.keyword("fixtures")?);
        let measurements = self.measurements(bound.keyword("measurements")?);
        Some(Bench {
            fixtures: fixtures?,
            measurements: measurements?,
            ..Default::default()
        })
    }

    fn fixtures(&mut self, expr: &Py) -> Option<Vec<Fixture>> {
        let entries = self.dict(expr, "fixtures", Key::Name)?;
        let mut fixtures = Vec::new();
        let mut ok = true;
        for (name, range, value) in entries {
            match self.fixture(name, range, value) {
                Some(fixture) => fixtures.push(fixture),
                None => ok = false,
            }
        }
        ok.then_some(fixtures)
    }

    fn fixture(&mut self, name: String, range: TextRange, expr: &Py) -> Option<Fixture> {
        const FIXTURE: Signature = signature(
            0,
            0,
            &[
                ("drawing", true),
                ("ground", true),
                ("elements", true),
                ("parameters", false),
            ],
        );
        let (call, _) = self.call_of(expr, &["fixture"], &format!("fixture {name}"))?;
        let bound = self.bind(call, &FIXTURE)?;
        let drawing = self.drawing(bound.keyword("drawing")?);
        let ground = self.reference(bound.keyword("ground")?, "ground, a net of the drawing,");
        let elements = self.elements(bound.keyword("elements")?);
        let parameters = match bound.keyword("parameters") {
            Some(parameters) => self.fixture_parameters(parameters),
            None => Some(Vec::new()),
        };
        Some(Fixture {
            name,
            place: self.place(range).into(),
            parameters: parameters?,
            drawing: drawing?.into(),
            ground: ground?.into(),
            elements: elements?,
            ..Default::default()
        })
    }

    /// A drawing: a string whose text is its value, without escapes, so
    /// that its parser's lines and columns are the file's.
    fn drawing(&mut self, expr: &Py) -> Option<Drawing> {
        let Py::StringLiteral(literal) = expr else {
            return self.fail(
                expr.range(),
                "a drawing is a string, as \"\"\"...\"\"\" over its lines",
            );
        };
        if literal.value.is_implicit_concatenated() {
            return self.fail(
                literal.range,
                "strings written side by side: a drawing is one string",
            );
        }
        let part = literal.value.iter().next().expect("a string has a part");
        let opener = part.flags.opener_len().to_usize();
        let closer = part.flags.quote_len().to_usize();
        let start = part.range.start().to_usize() + opener;
        let end = part.range.end().to_usize() - closer;
        let written = &self.text[start..end];
        if !part.flags.prefix().is_raw() && written.contains('\\') {
            return self.fail(
                part.range,
                "a drawing holds `\\`, which a string reads as an escape: write it raw, r\"\"\"...\"\"\"",
            );
        }
        Some(Drawing {
            text: written.to_string(),
            place: self
                .at(TextRange::new(to_u32(start).into(), to_u32(end).into()))
                .place()
                .into(),
            ..Default::default()
        })
    }

    fn fixture_parameters(&mut self, expr: &Py) -> Option<Vec<FixtureParameter>> {
        let entries = self.dict(expr, "a fixture's parameters", Key::Scoped)?;
        let mut parameters = Vec::new();
        let mut ok = true;
        for (name, range, value) in entries {
            let Some((dimension, at)) = self.string(value, "a parameter's dimension") else {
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

    fn elements(&mut self, expr: &Py) -> Option<Vec<Element>> {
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
            let read = match kind {
                ElementKind::Dut => self
                    .bind(call, &signature(0, 0, &[]))
                    .map(|_| element::Kind::Dut(Box::default())),
                ElementKind::VoltageSource | ElementKind::CurrentSource => {
                    self.source(call).map(|source| match kind {
                        ElementKind::VoltageSource => {
                            element::Kind::VoltageSource(Box::new(source))
                        }
                        _ => element::Kind::CurrentSource(Box::new(source)),
                    })
                }
                ElementKind::Resistor | ElementKind::Capacitor | ElementKind::Inductor => {
                    self.passive(call).map(|passive| match kind {
                        ElementKind::Resistor => element::Kind::Resistor(Box::new(passive)),
                        ElementKind::Capacitor => element::Kind::Capacitor(Box::new(passive)),
                        _ => element::Kind::Inductor(Box::new(passive)),
                    })
                }
            };
            match read {
                Some(kind) => elements.push(Element {
                    name,
                    place: self.place(range).into(),
                    kind: Some(kind),
                    ..Default::default()
                }),
                None => ok = false,
            }
        }
        ok.then_some(elements)
    }

    fn source(&mut self, call: &ExprCall) -> Option<Source> {
        let bound = self.bind(call, &signature(1, 1, &[("ac", false)]))?;
        let dc = self.expression(bound.positional[0], false);
        let ac = match bound.keyword("ac") {
            Some(ac) => Some(self.expression(ac, false)?),
            None => None,
        };
        Some(Source {
            dc: dc?.into(),
            ac: ac.into(),
            ..Default::default()
        })
    }

    fn passive(&mut self, call: &ExprCall) -> Option<Passive> {
        let bound = self.bind(call, &signature(1, 1, &[]))?;
        Some(Passive {
            value: self.expression(bound.positional[0], false)?.into(),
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
            "measurement {name} is an instance of a type, as amplifier_offset(\"follower\", inp = \"inp\", ...)"
        );
        let Py::Call(call) = expr else {
            return self.fail(expr.range(), form);
        };
        let Py::Name(word) = &*call.func else {
            return self.fail(call.func.range(), form);
        };
        if !names::is_name(word.id.as_str()) {
            return self.fail(word.range, form);
        }
        let any = Signature {
            others: true,
            ..signature(1, 1, &[])
        };
        let bound = self.bind(call, &any)?;
        let fixture = self.fixture_use(bound.positional[0]);
        let mut arguments = Vec::new();
        let mut at = None;
        let mut ok = true;
        for (keyword, keyword_range, value) in &bound.keywords {
            if *keyword == "at" {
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
            ..Default::default()
        })
    }

    /// A fixture, by its name, or with its parameters as a call of its
    /// name: `"follower"`, `open_loop(common_mode = condition.vdd / 2)`.
    fn fixture_use(&mut self, expr: &Py) -> Option<FixtureUse> {
        match expr {
            Py::StringLiteral(_) => Some(FixtureUse {
                fixture: self.reference(expr, "a fixture")?.into(),
                ..Default::default()
            }),
            Py::Call(call) => {
                let Py::Name(name) = &*call.func else {
                    return self.fail(call.func.range(), FIXTURE_USE);
                };
                let any = Signature {
                    others: true,
                    ..signature(0, 0, &[])
                };
                let bound = self.bind(call, &any)?;
                if bound.keywords.is_empty() {
                    return self.fail(
                        call.range(),
                        format!(
                            "{}() gives no parameter: name a fixture that takes none as a string, \"{}\"",
                            name.id, name.id
                        ),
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
                ok.then(|| FixtureUse {
                    fixture: Reference {
                        name: name.id.to_string(),
                        place: self.place(name.range).into(),
                        ..Default::default()
                    }
                    .into(),
                    parameters,
                    ..Default::default()
                })
            }
            other => self.fail(other.range(), FIXTURE_USE),
        }
    }

    /// A type's parameter: a string, a list of strings, a bool or an
    /// expression.
    fn argument(&mut self, name: &str, range: TextRange, expr: &Py) -> Option<Argument> {
        let value = match expr {
            Py::StringLiteral(_) => {
                argument::Value::Reference(Box::new(self.reference(expr, name)?))
            }
            Py::List(list) => {
                let mut names = Vec::new();
                let mut ok = true;
                for item in &list.elts {
                    match self.reference(item, &format!("each of {name}")) {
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
            other => argument::Value::Expression(Box::new(self.expression(other, false)?)),
        };
        Some(Argument {
            name: name.to_string(),
            place: self.place(range).into(),
            value: Some(value),
            ..Default::default()
        })
    }

    fn condition_override(&mut self, expr: &Py) -> Option<ConditionOverride> {
        const CONDITION: Signature = signature(
            0,
            0,
            &[("corner", false), ("temperature", false), ("supply", false)],
        );
        let (call, _) = self.call_of(expr, &["condition"], "at")?;
        let bound = self.bind(call, &CONDITION)?;
        if bound.keywords.is_empty() {
            return self.fail(
                call.range(),
                "condition(...) changes the corner, the temperature or the supply: give one",
            );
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
        const DC_STATE: Signature = signature(1, 1, &[("typical", false), ("steered", false)]);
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
                    Some(steered) => Some(self.reference(steered, "steered, an input port,")?),
                    None => None,
                };
                Some(DcState {
                    name: name.clone(),
                    place: self.place(range).into(),
                    fixture: fixture?.into(),
                    typical: typical?,
                    steered: steered.into(),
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
        const ACTIVITY: Signature = signature(
            1,
            1,
            &[
                ("stop", true),
                ("step", true),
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
                let period = self.expression(bound.keyword("period")?, false);
                let steered = match bound.keyword("steered") {
                    Some(Py::List(list)) => {
                        let mut names = Vec::new();
                        for item in &list.elts {
                            names.push(self.reference(item, "each of steered, an input port,")?);
                        }
                        names
                    }
                    Some(one) => {
                        vec![self.reference(one, "steered, an input port or a list of them,")?]
                    }
                    None => Vec::new(),
                };
                Some(Activity {
                    name: name.clone(),
                    place: self.place(range).into(),
                    fixture: fixture?.into(),
                    stop: stop?.into(),
                    step: step?.into(),
                    period: period?.into(),
                    steered,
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
        const TEST: Signature = signature(
            0,
            0,
            &[("conditions", false), ("measures", false), ("expect", true)],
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
                    Some(conditions) => self.conditions(conditions),
                    None => Some(Vec::new()),
                };
                let measures = match bound.keyword("measures") {
                    Some(measures) => self.measures(measures),
                    None => Some(Vec::new()),
                };
                let expectations = self.expectations(bound.keyword("expect")?);
                Some(Test {
                    name: name.clone(),
                    place: self.place(range).into(),
                    conditions: conditions?,
                    measures: measures?,
                    expectations: expectations?,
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

    fn axis(&mut self, expr: &Py) -> Option<Axis> {
        const WORDS: &[&str] = &["corners", "passive_corners", "temperatures", "supplies"];
        let (call, word) = self.call_of(expr, WORDS, "an axis of conditions")?;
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

    fn measures(&mut self, expr: &Py) -> Option<Vec<Measure>> {
        let entries = self.dict(expr, "measures", Key::Scoped)?;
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
            Py::Call(_) => {
                let (call, word) = self.call_of(
                    expr,
                    &["monte_carlo", "gradients"],
                    &format!("measure {name}"),
                )?;
                if word == "monte_carlo" {
                    let bound = self.bind(call, &signature(1, 1, &[("samples", true)]))?;
                    let instance = self.instance_reference(bound.positional[0]);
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
                        return self.fail(
                            samples.range(),
                            "samples is a whole number of samples, at least 2, as 50",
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
                        self.instance_reference(bound.positional[0])?,
                        Some(measure::Population::Gradients(Box::new(Gradients {
                            place: self.place(call.range()).into(),
                            ..Default::default()
                        }))),
                    )
                }
            }
            other => (self.instance_reference(other)?, None),
        };
        Some(Measure {
            name,
            place: self.place(range).into(),
            instance: instance.into(),
            population,
            ..Default::default()
        })
    }

    /// `bench.<name>`, an instance of the bench.
    fn instance_reference(&mut self, expr: &Py) -> Option<Reference> {
        match expr {
            Py::Attribute(attribute) if matches!(&*attribute.value, Py::Name(base) if base.id.as_str() == "bench") => {
                Some(Reference {
                    name: attribute.attr.id.to_string(),
                    place: self.place(attribute.attr.range).into(),
                    ..Default::default()
                })
            }
            other => self.fail(
                other.range(),
                "a measure reads a measurement of the bench by its name, as bench.offset",
            ),
        }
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
        const FORMS: &[&str] = &[
            "at_least",
            "at_most",
            "between",
            "within",
            "within_relative",
        ];
        let (call, form) = self.call_of(expr, FORMS, "an expectation")?;
        let count = if matches!(form, "at_least" | "at_most") {
            2
        } else {
            3
        };
        let bound = self.bind(call, &signature(count, count, &[("label", true)]))?;
        let (label, label_range) = self.string(bound.keyword("label")?, "a label")?;
        if label.trim().is_empty() {
            return self.fail(
                label_range,
                "a label names the expectation in its report: it is empty",
            );
        }
        let mut operands = Vec::new();
        for arg in &bound.positional {
            operands.push(self.expression(arg, true));
        }
        let operands: Vec<Expression> = operands.into_iter().collect::<Option<_>>()?;
        let mut operands = operands.into_iter();
        let value = operands.next().expect("a value");
        let mut next = || operands.next().expect("the form's operands");
        let limit = match form {
            "at_least" => expectation::Limit::AtLeast(Box::new(next())),
            "at_most" => expectation::Limit::AtMost(Box::new(next())),
            "between" => expectation::Limit::Between(Box::new(Range {
                low: next().into(),
                high: next().into(),
                ..Default::default()
            })),
            _ => {
                let tolerance = Tolerance {
                    target: next().into(),
                    tolerance: next().into(),
                    ..Default::default()
                };
                if form == "within" {
                    expectation::Limit::Within(Box::new(tolerance))
                } else {
                    expectation::Limit::WithinRelative(Box::new(tolerance))
                }
            }
        };
        Some(Expectation {
            label,
            place: self.place(label_range).into(),
            value: value.into(),
            limit: Some(limit),
            ..Default::default()
        })
    }
}

const FIXTURE_USE: &str = "a fixture is named by a string, as \"follower\", or with its parameters, as open_loop(common_mode = condition.vdd / 2)";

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
