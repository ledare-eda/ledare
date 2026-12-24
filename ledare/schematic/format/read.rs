// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Reading: a `.schi` file's text to its [`Document`], or its diagnostics
//! (proposals/done/schematic_format.md, "The format"; "The front end", its first
//! two steps; proposals/done/schematic_geometry.md). Ruff's syntax tree stays in
//! this module and in the crate `formulas`, which reads each formula of it
//! (`formulas::read`): this module is the formulas' [`Host`], which binds the
//! names that a formula uses and reads its strings.
//!
//! It holds the file to the format's structure: the bindings, then one
//! call of `schematic`, each word looked up in the vocabulary's tables or
//! the format's own (words.rs) with its arguments and keywords, each part's
//! name once. Where it reads against a block's schema, it also types every
//! formula and path, binds every name, and checks every name's form; where it reads a text's shape alone, for the formatter, it does
//! none of those.
//!
//! An entry's `when` narrows what the entry reads: the reader reads each of
//! its switches' formulas for the tests of `None` that hold where the switch
//! does, or fail under `not` (`formulas::Holds`), and types the entry's
//! formulas and paths where they hold, so that `when = dummies`, with
//! `dummies = p().dummy_switches != None`, reads
//! `p().dummy_switches.precharge` (proposals/done/schematic_format.md, "What a
//! file reads").

use std::collections::{BTreeMap, BTreeSet};

use circuit_references::ConnectionForm;
use circuit_rust_proto::ledare::port as circuit_port;
use formulas::read::Host;
use formulas::reference::Written;
use formulas::types::FormulaType;
use formulas::{Diagnostic, Expr, Holds, Type, Typer};
use reference_kinds::{Kind, Reach, Wanted};
use ruff_python_ast::token::TokenKind;
use ruff_python_ast::{Expr as Py, ExprCall, Number, PySourceType, Stmt, StringFlags, UnaryOp};
use ruff_python_parser::{Mode, parse_unchecked_source};
use ruff_text_size::{Ranged, TextRange};
use schematic_words::{
    COPIES, DEVICE_WORDS, DUMMY_SWITCH_SIZE, DeviceWord, GroupWord, Keyword, Name, PORT_WORDS,
    PortWord, PresetWord, SIZE, SizeDefault, SizeRefused,
};

use crate::document::*;
use crate::paths::{self, Message};
use crate::prose;
use crate::schema::Schema;
use crate::types::{Bool, Int, Level};
use crate::words::{self, IntentKindWord, Word};

/// The parsed payload of a part call (`nmos(...)`, `instance(...)`, etc.): its
/// kind, placement, optional `when`, and optional `doc`.
type ReadPart = (PartKind, Placement, Option<When>, Option<Spanned<String>>);

/// Reads `text`, a `.schi` file, against `schema`: a `Document` whose names
/// all resolve, whose formulas and paths all type, and whose names are of
/// their forms; or every diagnostic of reading, in the order of the text.
pub fn read(text: &str, schema: &Schema) -> Result<Document, Vec<Diagnostic>> {
    Reader::new(text, schema, true).read()
}

/// Reads `text`'s shape alone: its words, keywords, positions and literals,
/// without binding a name, typing a formula or a path, or checking a name's
/// form. What the formatter prints, as it knows no block's schema, and what
/// a program that shows a file's entries as it states them reads, as an
/// interactive view its intents and their docs (ledare/view/schematic),
/// where the block's build has already read and typed the file.
pub fn read_shape(text: &str) -> Result<Document, Vec<Diagnostic>> {
    let schema = Schema::empty();
    Reader::new(text, &schema, false).read()
}

fn span(range: TextRange) -> Span {
    Span::new(range.start().to_u32(), range.end().to_u32())
}

/// The word that `call` calls, if its function is a name.
fn word(call: &ExprCall) -> Option<&str> {
    match &*call.func {
        Py::Name(name) => Some(name.id.as_str()),
        _ => None,
    }
}

/// `items` as a reader reads a list of them: "`a`", "`a` or `b`", "`a`,
/// `b` or `c`", joined by `last`.
fn listed(items: &[String], last: &str) -> String {
    match items.split_last() {
        None => String::new(),
        Some((one, [])) => one.clone(),
        Some((final_item, rest)) => format!("{} {last} {final_item}", rest.join(", ")),
    }
}

/// Words, each with its brackets: "`inp(...)`".
fn calls(words: impl Iterator<Item = &'static str>) -> Vec<String> {
    words.map(|word| format!("`{word}(...)`")).collect()
}

/// Where a call stands, and the words that it may be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Position {
    Ports,
    PortGroupMembers,
    Symbol,
    Parts,
    Wires,
    WireSteps,
    Labels,
    DrawnPins,
    Intents,
    Requires,
}

impl Position {
    /// Whether `word` may stand here.
    fn takes(self, word: Word) -> bool {
        match self {
            Position::Ports => matches!(word, Word::Port(_) | Word::PortGroup),
            Position::PortGroupMembers => matches!(word, Word::Port(_)),
            Position::Symbol => matches!(
                word,
                Word::SymbolBox | Word::SymbolTriangle | Word::SymbolTrapezoid | Word::SymbolDrawn
            ),
            Position::Parts => matches!(word, Word::Device(_) | Word::Instance),
            Position::Wires => matches!(word, Word::Wire),
            Position::WireSteps => matches!(
                word,
                Word::Reference(Kind::Terminal | Kind::OwnPort) | Word::TrackX | Word::TrackY
            ),
            Position::Labels => matches!(word, Word::Label),
            Position::DrawnPins => matches!(word, Word::SymbolPin),
            Position::Intents => {
                matches!(word, Word::Intent(_) | Word::Group(_) | Word::PresetMatch)
            }
            Position::Requires => matches!(word, Word::Require),
        }
    }

    /// What it takes, as a refusal says it.
    fn description(self) -> String {
        match self {
            Position::Ports => format!(
                "`ports` takes a port's word ({}) or `port_group(...)`",
                listed(&calls(PORT_WORDS.iter().map(|w| w.word)), "or")
            ),
            Position::PortGroupMembers => format!(
                "`port_group` takes a port's word ({})",
                listed(&calls(PORT_WORDS.iter().map(|w| w.word)), "or")
            ),
            Position::Symbol => "`symbol` takes `box(...)`, `triangle(...)`, `trapezoid(...)` or \
                                 `drawn(...)`"
                .to_string(),
            Position::Parts => format!(
                "a part in `parts` is a device's word, {}, or `instance(...)`",
                listed(&calls(DEVICE_WORDS.iter().map(|w| w.word)), "or")
            ),
            Position::Wires => "`wires` takes `wire(...)`".to_string(),
            Position::WireSteps => {
                "a wire step is `term(\"M1.d\")`, `port(\"X1.y\")`, `port(\"inp\")`, `(x, y)`, \
                 `x(n)` or `y(n)`"
                    .to_string()
            }
            Position::Labels => "`labels` takes `label(...)`".to_string(),
            Position::DrawnPins => {
                "`drawn`'s `pins` values take `symbol_pin((x, y), \"dir\")`".to_string()
            }
            Position::Intents => "`intents` takes an intent's word, as `mirrored(...)`, \
                                  `precise_match(...)`, `preset_match(...)` or \
                                  `common_centroid(...)`"
                .to_string(),
            Position::Requires => "`requires` takes `require(...)`".to_string(),
        }
    }
}

/// A word's signature: its positional parameters, each required, its
/// keywords, each with whether a call must write it, and whether it takes a
/// `when`, as an entry that only some variants have, and a `doc`.
struct Sig {
    positional: &'static [&'static str],
    keywords: Vec<(&'static str, bool)>,
    when: bool,
    doc: bool,
}

/// The keywords of a table's entry, each required where it has no default.
fn keywords(keywords: &[Keyword]) -> Vec<(&'static str, bool)> {
    keywords
        .iter()
        .map(|keyword| (keyword.name, keyword.default.is_none()))
        .collect()
}

/// The arguments of a call, bound to its word's signature.
struct Args<'e> {
    word: &'static str,
    range: Span,
    positional: Vec<&'e Py>,
    keywords: BTreeMap<&'static str, &'e Py>,
    when: Option<When>,
    doc: Option<Spanned<String>>,
}

impl<'e> Args<'e> {
    fn keyword(&self, name: &str) -> Option<&'e Py> {
        self.keywords.get(name).copied()
    }

    /// A keyword that the signature requires, so the binding found it.
    fn required(&self, name: &str) -> &'e Py {
        self.keywords[name]
    }

    /// `word`'s `name`, as a refusal names an argument.
    fn what(&self, name: &str) -> String {
        format!("`{}`'s `{name}`", self.word)
    }
}

/// What a refusal of `pdk()` says.
const NO_PDK: &str = "`pdk()` in a schematic: a `.schi` file reads no PDK's name, and a \
                      schematic that must differ between PDKs reads a parameter";

/// Where a formula reads `pdk()`, if it does.
fn pdk_in(node: &Node) -> Option<Span> {
    match &node.expr {
        Expr::Pdk => Some(node.range),
        Expr::Bool(_)
        | Expr::Int(_)
        | Expr::Str(_)
        | Expr::None
        | Expr::List(_)
        | Expr::Reference(_)
        | Expr::References(_)
        | Expr::Name(_)
        | Expr::Parameter(_) => None,
        Expr::If { test, body, orelse } => pdk_in(test)
            .or_else(|| pdk_in(body))
            .or_else(|| pdk_in(orelse)),
        Expr::Table { entries, key } => {
            pdk_in(key).or_else(|| entries.iter().find_map(|(_, value)| pdk_in(value)))
        }
        Expr::Not(operand) | Expr::Neg(operand) => pdk_in(operand),
        Expr::Arith { left, right, .. } | Expr::Compare { left, right, .. } => {
            pdk_in(left).or_else(|| pdk_in(right))
        }
        Expr::Logic { operands, .. } => operands.iter().find_map(pdk_in),
    }
}

struct Reader<'t> {
    text: &'t str,
    schema: &'t Schema,
    /// Whether to bind names, type formulas and paths and check names'
    /// forms: not for the formatter.
    checking: bool,
    diagnostics: Vec<Diagnostic>,
    typer: Typer<'t>,
    /// The formulas bound at the top of the file, by name: the index of
    /// their binding.
    top: BTreeMap<String, usize>,
    /// The index of the binding being read; that of `schematic(...)` while
    /// it is.
    current: usize,
    /// The formulas that something uses.
    used: BTreeSet<String>,
    /// The names that formulas use and that no formula binds.
    unbound: Vec<(String, Span)>,
    /// Each port's name and where it is first stated, whether or not the
    /// rest of its call reads.
    port_names: BTreeMap<String, u32>,
    /// Each port group's name and where it is first stated, whether or not the
    /// rest of its call reads.
    port_group_names: BTreeMap<String, u32>,
    /// Each read port's word by name, used to refuse `side` on `supply`/`ground`
    /// labels immediately during `read`.
    port_roles: BTreeMap<String, &'static PortWord>,
    /// Each connection of a part that the text names, held to what the part
    /// is once every part is read.
    connections: Vec<ConnectionRef>,
    /// Each formula bound at the top, by name, where the reader checks: what
    /// a `when`'s switches are read for.
    bound: BTreeMap<String, Node>,
    /// What holds where the entry being read exists, by its `when`: what its
    /// formulas and paths are typed where. Nothing outside an entry.
    holds: Holds,
}

impl<'t> Reader<'t> {
    fn new(text: &'t str, schema: &'t Schema, checking: bool) -> Reader<'t> {
        Reader {
            text,
            schema,
            checking,
            diagnostics: Vec::new(),
            typer: Typer::new(schema.formulas()),
            top: BTreeMap::new(),
            current: 0,
            used: BTreeSet::new(),
            unbound: Vec::new(),
            port_names: BTreeMap::new(),
            port_group_names: BTreeMap::new(),
            port_roles: BTreeMap::new(),
            connections: Vec::new(),
            bound: BTreeMap::new(),
            holds: Holds::default(),
        }
    }

    fn error(&mut self, range: Span, message: impl Into<String>) {
        self.diagnostics.push(Diagnostic::new(range, message));
    }

    fn fail<T>(&mut self, range: Span, message: impl Into<String>) -> Option<T> {
        self.error(range, message);
        None
    }

    /// The line, from 1, of the byte `offset` of the text.
    fn line(&self, offset: u32) -> usize {
        let offset = (offset as usize).min(self.text.len());
        self.text[..offset].matches('\n').count() + 1
    }

    fn read(mut self) -> Result<Document, Vec<Diagnostic>> {
        let (file_comment, comment_end) = file_format::read_file_comment(self.text);
        let parsed = parse_unchecked_source(self.text, PySourceType::Python);
        for token in parsed.tokens().iter() {
            match token.kind() {
                TokenKind::Comment if token.range().start().to_usize() >= comment_end => self.error(
                    span(token.range()),
                    "a comment: `#` lines belong at the top of a `.schi` file; a note is a `doc`, \
                     which stays with its entry",
                ),
                TokenKind::Identifier => {
                    if let Some(why) = identifier_refusal(&self.text[token.range()]) {
                        self.error(span(token.range()), why);
                    }
                }
                _ => {}
            }
        }
        let syntax: Vec<Diagnostic> = parsed
            .errors()
            .iter()
            .map(|error| {
                Diagnostic::new(
                    span(error.location),
                    format!("Python syntax error: {}", error.error),
                )
            })
            .chain(parsed.unsupported_syntax_errors().iter().map(|error| {
                Diagnostic::new(span(error.range), format!("Python syntax error: {error}"))
            }))
            .collect();
        if !syntax.is_empty() {
            self.diagnostics.extend(syntax);
            return Err(self.sorted());
        }
        let body = &parsed.syntax().body;
        for (index, statement) in body.iter().enumerate() {
            if let Stmt::Assign(assign) = statement
                && let [Py::Name(name)] = assign.targets.as_slice()
            {
                self.top.entry(name.id.to_string()).or_insert(index);
            }
        }
        const SHAPE: &str = "a `.schi` file is named formulas, `name = formula`, then `schematic(...)`, and nothing \
             else";
        let mut formulas = Vec::new();
        // Whether `schematic(...)` was met, and what it read to.
        let mut schematic: Option<Option<Schematic>> = None;
        for (index, statement) in body.iter().enumerate() {
            self.current = index;
            match statement {
                Stmt::Assign(assign) => {
                    if schematic.is_some() {
                        self.error(
                            span(assign.range),
                            "`=` binds a formula at the top of the file, above `schematic(...)`",
                        );
                        continue;
                    }
                    if let Some(binding) =
                        self.binding(index, &assign.targets, &assign.value, span(assign.range))
                    {
                        formulas.push(binding);
                    }
                }
                Stmt::Expr(expression) => match &*expression.value {
                    Py::Call(call) if word(call) == Some("schematic") => {
                        if schematic.is_some() {
                            self.error(span(call.range()), "a file has one `schematic(...)`");
                            continue;
                        }
                        schematic = Some(self.schematic(call));
                    }
                    other => self.error(span(other.range()), SHAPE),
                },
                other => self.error(
                    span(other.range()),
                    format!("{SHAPE}: it has no other Python statement"),
                ),
            }
        }
        let end = Span::new(self.text.len() as u32, self.text.len() as u32);
        let Some(schematic) = schematic else {
            self.error(end, "the file ends in `schematic(...)`, which it lacks");
            return Err(self.sorted());
        };
        if self.checking {
            self.check_names(&formulas);
        }
        match schematic {
            Some(schematic) if self.diagnostics.is_empty() => Ok(Document {
                file_comment,
                formulas,
                schematic,
            }),
            _ => Err(self.sorted()),
        }
    }

    fn sorted(mut self) -> Vec<Diagnostic> {
        self.diagnostics
            .sort_by_key(|diagnostic| (diagnostic.range.start, diagnostic.range.end));
        self.diagnostics
    }

    // Names.

    fn binding(
        &mut self,
        index: usize,
        targets: &[Py],
        value: &Py,
        range: Span,
    ) -> Option<Binding> {
        let [Py::Name(name)] = targets else {
            return self.fail(range, "`=` binds one name to a formula: `name = formula`");
        };
        let name = Spanned {
            value: name.id.to_string(),
            range: span(name.range),
        };
        if self.top.get(&name.value) != Some(&index) {
            self.error(
                name.range,
                format!(
                    "the formula `{}` is bound twice: a formula is bound once",
                    name.value
                ),
            );
        }
        let node = self.node(value)?;
        if self.checking {
            if let Some(at) = pdk_in(&node) {
                return self.fail(at, NO_PDK);
            }
            self.typer.bind(&name.value, &node);
            self.diagnostics.extend(self.typer.take_diagnostics());
            self.bound
                .entry(name.value.clone())
                .or_insert_with(|| node.clone());
        }
        Some(Binding {
            name,
            value: node,
            range,
        })
    }

    fn check_names(&mut self, formulas: &[Binding]) {
        for (name, range) in std::mem::take(&mut self.unbound) {
            self.error(range, format!("`{name}` is bound nowhere"));
        }
        for binding in formulas {
            if !self.used.contains(&binding.name.value) {
                self.error(
                    binding.name.range,
                    format!("the formula `{}` is used nowhere", binding.name.value),
                );
            }
        }
    }

    // Formulas and paths.

    /// The formula that `expr` writes, as the crate `formulas` reads one.
    fn node(&mut self, expr: &Py) -> Option<Node> {
        formulas::read::node(self, expr)
    }

    /// What holds where `when` does: each switch's formula read for the
    /// tests of `None` that hold where it does, or fail where it is under
    /// `not`.
    fn holds_of(&self, when: &When) -> Holds {
        when.terms.iter().fold(Holds::default(), |holds, term| {
            match self.bound.get(&term.switch.value) {
                Some(formula) => holds.and(Holds::of(formula, !term.negated)),
                None => holds,
            }
        })
    }

    /// A formula at a position of type `T`, which a refusal calls `what`,
    /// typed where what its entry's `when` says holds.
    fn formula<T: FormulaType>(&mut self, expr: &Py, what: &str) -> Option<Node> {
        let node = self.node(expr)?;
        if self.checking {
            if let Some(at) = pdk_in(&node) {
                return self.fail(at, NO_PDK);
            }
            self.typer.position_where::<T>(&node, what, &self.holds);
            let diagnostics = self.typer.take_diagnostics();
            if !diagnostics.is_empty() {
                self.diagnostics.extend(diagnostics);
                return None;
            }
        }
        Some(node)
    }

    /// A path to a `message` of the parameters, `p().input`, at a position
    /// that a refusal calls `what`: no formula, as no formula yields a
    /// message. It is typed where what its entry's `when` says holds.
    fn path(&mut self, expr: &Py, what: &str, message: Message) -> Option<Path> {
        let mut fields = Vec::new();
        let mut at = expr;
        while let Py::Attribute(attribute) = at {
            fields.push(Spanned {
                value: attribute.attr.id.to_string(),
                range: span(attribute.attr.range),
            });
            at = &attribute.value;
        }
        fields.reverse();
        match at {
            Py::Call(call) if word(call) == Some("p") => {
                if !call.arguments.is_empty() {
                    return self.fail(span(call.range()), "`p()` takes no arguments");
                }
            }
            _ => {
                return self.fail(
                    span(expr.range()),
                    format!(
                        "{what} takes a path to a `{}` of `p()`, as `p().input`: no formula \
                         yields a message",
                        message.full_name()
                    ),
                );
            }
        }
        let path = Path {
            fields,
            range: span(expr.range()),
        };
        if self.checking
            && let Err(diagnostic) =
                paths::type_path(self.schema, &path, message, what, &self.holds)
        {
            self.diagnostics.push(diagnostic);
            return None;
        }
        Some(path)
    }

    // Literals.

    /// A string literal at `what`, not triple-quoted, which is a block of
    /// prose, a `doc`'s and a `why`'s alone (`prose`).
    fn string(&mut self, expr: &Py, what: &str) -> Option<Spanned<String>> {
        match expr {
            Py::StringLiteral(literal) if literal.value.is_implicit_concatenated() => self.fail(
                span(literal.range),
                "strings written side by side: a string is one literal, never broken",
            ),
            Py::StringLiteral(literal)
                if literal
                    .value
                    .iter()
                    .any(|part| part.flags.is_triple_quoted()) =>
            {
                self.fail(span(literal.range), prose::not_prose(what))
            }
            Py::StringLiteral(literal) => {
                let written =
                    &self.text[literal.range.start().to_usize()..literal.range.end().to_usize()];
                // Ruff decodes an escape of a lone surrogate, which a Rust
                // string can't hold, as U+FFFD without an error.
                if surrogate_escape(written) {
                    return self.fail(
                        span(literal.range),
                        "an escape of a lone surrogate, `\\ud800` to `\\udfff`, which a string \
                         can't hold",
                    );
                }
                Some(Spanned {
                    value: literal.value.to_str().to_string(),
                    range: span(literal.range),
                })
            }
            other => self.fail(
                span(other.range()),
                format!("{what} is a string literal, `\"...\"`"),
            ),
        }
    }

    /// Prose, at `what`: a string literal, as `string` reads it, or a block,
    /// `"""..."""`, read as its words (`prose_blocks`), which holds no `\`
    /// and isn't raw.
    fn prose(&mut self, expr: &Py, what: &str) -> Option<Spanned<String>> {
        let Py::StringLiteral(literal) = expr else {
            return self.string(expr, what);
        };
        let part = literal.value.iter().next().expect("a string has a part");
        if literal.value.is_implicit_concatenated() || !part.flags.is_triple_quoted() {
            return self.string(expr, what);
        }
        if part.flags.prefix().is_raw() {
            return self.fail(span(literal.range), prose::raw(what));
        }
        let start = part.range.start().to_usize() + part.flags.opener_len().to_usize();
        let end = part.range.end().to_usize() - part.flags.quote_len().to_usize();
        let written = &self.text[start..end];
        if let Some(slash) = written.find('\\') {
            let at = (start + slash) as u32;
            return self.fail(Span::new(at, at + 1), prose::escaped(what));
        }
        Some(Spanned {
            value: prose::read(written),
            range: span(literal.range),
        })
    }

    /// `True` or `False`, at `what`.
    fn bool(&mut self, expr: &Py, what: &str) -> Option<bool> {
        match expr {
            Py::BooleanLiteral(literal) => Some(literal.value),
            other => self.fail(span(other.range()), format!("{what} is `True` or `False`")),
        }
    }

    /// An integer literal, at `what`, maybe negative.
    fn int(&mut self, expr: &Py, what: &str) -> Option<Spanned<i64>> {
        let range = span(expr.range());
        let (number, negative) = match expr {
            Py::NumberLiteral(number) => (number, false),
            Py::UnaryOp(unary) if unary.op == UnaryOp::USub => match &*unary.operand {
                Py::NumberLiteral(number) => (number, true),
                _ => return self.fail(range, format!("{what} is an integer literal")),
            },
            _ => return self.fail(range, format!("{what} is an integer literal")),
        };
        let Number::Int(int) = &number.value else {
            return self.fail(
                range,
                format!("{what} is a number that isn't an integer: a ratio is exact"),
            );
        };
        // The magnitude with its sign, so that the least integer, whose
        // magnitude no i64 holds, reads.
        let value = if negative {
            int.as_u64()
                .and_then(|magnitude| 0i64.checked_sub_unsigned(magnitude))
        } else {
            int.as_i64()
        };
        match value {
            Some(value) => Some(Spanned { value, range }),
            None => self.fail(range, "an integer too large for 64 bits"),
        }
    }

    /// A reference of `kind`, `net("tail")`, at `what`: its name, at the whole
    /// call. A port's is of a schematic port's narrower form.
    fn reference(&mut self, expr: &Py, what: &str, kind: Kind) -> Option<Spanned<String>> {
        let written = self.of_kinds(expr, what, &[kind])?;
        if self.checking
            && kind == Kind::OwnPort
            && let Err(refused) = Name::port(&written.name.value)
        {
            return self.fail(written.range, refused.to_string());
        }
        Some(Spanned {
            value: written.name.value,
            range: written.range,
        })
    }

    /// A reference of one of `kinds`, at `what`.
    fn of_kinds(&mut self, expr: &Py, what: &str, kinds: &[Kind]) -> Option<Written> {
        let wanted = Wanted {
            what,
            kinds,
            reach: Reach::Local,
        };
        formulas::reference::reference(self, expr, wanted, self.checking)
    }

    /// A list of references of `kind`, at `what`.
    fn references(&mut self, expr: &Py, what: &str, kind: Kind) -> Option<Names> {
        let Py::List(list) = expr else {
            return self.fail(
                span(expr.range()),
                format!(
                    "{what} is a list of {}, `[{}(\"...\")]`",
                    kind.plural(),
                    kind.word()
                ),
            );
        };
        let mut names = Vec::new();
        let mut ok = true;
        for element in &list.elts {
            match self.reference(element, what, kind) {
                Some(name) => names.push(name),
                None => ok = false,
            }
        }
        ok.then_some(names)
    }

    /// A list of string literals, at `what`: a preset's intents' words.
    fn names(&mut self, expr: &Py, what: &str) -> Option<Names> {
        let Py::List(list) = expr else {
            return self.fail(
                span(expr.range()),
                format!("{what} is a list of string literals, each a group property's word"),
            );
        };
        let mut names = Vec::new();
        let mut ok = true;
        for element in &list.elts {
            match self.string(element, what) {
                Some(name) => names.push(name),
                None => ok = false,
            }
        }
        ok.then_some(names)
    }

    /// A list of string literals at the keyword `name` of `args`, of a word
    /// whose table's keywords are `table`; where the call leaves it out, its
    /// default, empty.
    fn names_or_default(&mut self, args: &Args, table: &[Keyword], name: &str) -> Option<Names> {
        match args.keyword(name) {
            None => {
                assert!(
                    words::default_empty(table, name),
                    "the format reads `{name}` left out as empty, its table's default"
                );
                Some(Vec::new())
            }
            Some(expr) => self.names(expr, &args.what(name)),
        }
    }

    /// The bool at the keyword `name` of `args`, of a word whose table's
    /// keywords are `table`; where the call leaves it out, its default.
    fn bool_or_default(&mut self, args: &Args, table: &[Keyword], name: &str) -> Option<bool> {
        match args.keyword(name) {
            None => Some(words::default_bool(table, name)),
            Some(expr) => self.bool(expr, &args.what(name)),
        }
    }

    /// Whether the keyword `name` of `args` says `None`, written or left
    /// out, where its word's table, `table`, gives `None` for one left out.
    fn unset_or_default(args: &Args, table: &[Keyword], name: &str) -> bool {
        match args.keyword(name) {
            None => {
                assert!(
                    words::default_unset(table, name),
                    "the format reads `{name}` left out as None, its table's default"
                );
                true
            }
            Some(expr) => matches!(expr, Py::NoneLiteral(_)),
        }
    }

    // Calls.

    /// Binds `call`'s arguments to `word`'s signature. Where the word takes
    /// a `when`, the entry's formulas and paths, which its reader reads
    /// after this, are typed where what its `when` says holds, until the
    /// entry's reader is done.
    fn bind<'e>(&mut self, call: &'e ExprCall, word: &'static str, sig: &Sig) -> Option<Args<'e>> {
        let range = span(call.range());
        let mut ok = true;
        let mut args = Args {
            word,
            range,
            positional: Vec::new(),
            keywords: BTreeMap::new(),
            when: None,
            doc: None,
        };
        for arg in &call.arguments.args {
            if let Py::Starred(starred) = arg {
                self.error(span(starred.range), "`*` is outside the format");
                ok = false;
            } else if args.positional.len() < sig.positional.len() {
                args.positional.push(arg);
            } else {
                let takes = match sig.positional.len() {
                    0 => "no argument by position".to_string(),
                    1 => "one argument by position".to_string(),
                    n => format!("{n} arguments by position"),
                };
                self.error(span(arg.range()), format!("`{word}` takes {takes}"));
                ok = false;
            }
        }
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let last = call.arguments.keywords.last().map(|keyword| keyword.range);
        let mut known: Vec<&str> = sig.keywords.iter().map(|(name, _)| *name).collect();
        if sig.when {
            known.push("when");
        }
        if sig.doc {
            known.push("doc");
        }
        for keyword in &call.arguments.keywords {
            let Some(name) = &keyword.arg else {
                self.error(
                    span(keyword.range),
                    "`**` is outside the format: write each keyword",
                );
                ok = false;
                continue;
            };
            let name = name.id.as_str();
            let at = span(keyword.range);
            if !seen.insert(name.to_string()) {
                self.error(at, format!("the keyword `{name}` is written twice"));
                ok = false;
                continue;
            }
            if name == "doc" && sig.doc {
                if last != Some(keyword.range) {
                    self.error(
                        at,
                        format!("`doc` is the last keyword of `{word}`: write it after the others"),
                    );
                    ok = false;
                    continue;
                }
                match self.prose(&keyword.value, "a `doc`") {
                    Some(doc) if self.checking && doc.value.trim().is_empty() => {
                        self.error(
                            doc.range,
                            "a blank `doc`: a doc describes its entry, as a docstring does: \
                             write it, or leave `doc` out",
                        );
                        ok = false;
                    }
                    Some(doc) => args.doc = Some(doc),
                    None => ok = false,
                }
                continue;
            }
            if name == "when" && sig.when {
                match formulas::read::when(self, &keyword.value) {
                    Some(when) => {
                        if self.checking {
                            self.holds = self.holds_of(&when);
                        }
                        args.when = Some(when);
                    }
                    None => ok = false,
                }
                continue;
            }
            if let Some((known, _)) = sig.keywords.iter().find(|(k, _)| *k == name) {
                args.keywords.insert(known, &keyword.value);
            } else if name == "when" && PortWord::named(word).is_some() {
                self.error(
                    at,
                    "a port takes no `when`: every variant has the block's ports, as no drawn \
                     block's ports follow from its parameters, and a block whose ports do is a \
                     script",
                );
                ok = false;
            } else if name == "when" && word == schematic_words::PORT_GROUP {
                self.error(
                    at,
                    "a port group takes no `when`: every variant has the block's ports, as no \
                     drawn block's ports follow from its parameters, and a block whose ports do \
                     is a script",
                );
                ok = false;
            } else if sig.positional.contains(&name) {
                self.error(
                    at,
                    format!("`{word}`'s `{name}` is positional: write it without `{name} = `"),
                );
                ok = false;
            } else {
                let which = match known.as_slice() {
                    [] => "it takes no keywords".to_string(),
                    [one] => format!("its keyword is `{one}`"),
                    _ => format!(
                        "its keywords are {}",
                        listed(
                            &known.iter().map(|k| format!("`{k}`")).collect::<Vec<_>>(),
                            "and"
                        )
                    ),
                };
                self.error(at, format!("`{word}` takes no `{name}`: {which}"));
                ok = false;
            }
        }
        if args.positional.len() < sig.positional.len() {
            self.error(
                range,
                format!(
                    "`{word}` takes its `{}`, which is left out",
                    sig.positional[args.positional.len()]
                ),
            );
            ok = false;
        }
        for (name, required) in &sig.keywords {
            if *required && !args.keywords.contains_key(name) {
                self.error(
                    range,
                    format!("`{word}` takes `{name} = `, which is left out"),
                );
                ok = false;
            }
        }
        ok.then_some(args)
    }

    /// The call at `expr`, at `position`, and its word: or the diagnostic of
    /// why it isn't one that stands there.
    fn call_at<'e>(&mut self, expr: &'e Py, position: Position) -> Option<(&'e ExprCall, Word)> {
        let Py::Call(call) = expr else {
            return self.fail(span(expr.range()), position.description());
        };
        let Some(name) = word(call) else {
            return self.fail(span(call.func.range()), "a word is a name, as `inp(...)`");
        };
        let Some(known) = Word::named(name) else {
            if name == "pin" && position == Position::DrawnPins {
                return self.fail(span(call.range()), position.description());
            }
            return self.fail(span(call.func.range()), format!("unknown word `{name}`"));
        };
        if !position.takes(known) {
            return self.fail(
                span(call.range()),
                format!("`{name}(...)` can't stand here: {}", position.description()),
            );
        }
        Some((call, known))
    }

    /// The entries of a literal list at `what`, each read by `read`.
    fn each<T>(
        &mut self,
        expr: Option<&Py>,
        what: &str,
        mut read: impl FnMut(&mut Self, &Py) -> Option<T>,
    ) -> Vec<T> {
        let Some(expr) = expr else {
            return Vec::new();
        };
        let Py::List(list) = expr else {
            self.error(span(expr.range()), format!("{what} is a list, `[...]`"));
            return Vec::new();
        };
        list.elts
            .iter()
            .filter_map(|element| read(self, element))
            .collect()
    }

    // The schematic.

    fn schematic(&mut self, call: &ExprCall) -> Option<Schematic> {
        let sig = Sig {
            positional: &[],
            keywords: vec![
                ("ports", true),
                ("symbol", false),
                ("parts", true),
                ("wires", false),
                ("labels", false),
                ("intents", false),
                ("requires", false),
            ],
            when: false,
            doc: true,
        };
        let args = self.bind(call, "schematic", &sig)?;

        let ports_expr = args.required("ports");
        let diags_before_ports = self.diagnostics.len();
        let ports = self.each(Some(ports_expr), "`ports`", |r, e| r.port_entry(e));
        let ports_ok = self.diagnostics.len() == diags_before_ports;

        let symbol = match args.keyword("symbol") {
            None | Some(Py::NoneLiteral(_)) => Some(None),
            Some(expr) => self.block_symbol(expr, &ports, ports_ok).map(Some),
        };

        let parts = self.parts(args.required("parts"));
        let wires = self.each(args.keyword("wires"), "`wires`", |r, e| r.wire(e));
        let labels = self.each(args.keyword("labels"), "`labels`", |r, e| r.label(e));
        let intents = self.each(args.keyword("intents"), "`intents`", |r, e| r.intent(e));
        let requires = self.each(args.keyword("requires"), "`requires`", |r, e| r.require(e));
        if self.checking {
            self.hold_connections(&parts);
        }
        Some(Schematic {
            ports,
            ports_range: span(ports_expr.range()),
            symbol: symbol?,
            parts,
            wires,
            labels,
            intents,
            requires,
            doc: args.doc,
            range: args.range,
        })
    }

    /// One entry in `ports`: a port declaration or `port_group(name, [...])`.
    fn port_entry(&mut self, expr: &Py) -> Option<PortEntry> {
        let (call, word) = self.call_at(expr, Position::Ports)?;
        match word {
            Word::Port(port) => self.port_call(call, port).map(PortEntry::Port),
            Word::PortGroup => self.port_group_call(call).map(PortEntry::Group),
            _ => unreachable!("`ports` takes a port's word or `port_group` alone"),
        }
    }

    /// A port group, `port_group("outputs", [out("outa"), ...])`.
    fn port_group_call(&mut self, call: &ExprCall) -> Option<PortGroup> {
        // A group stated twice is refused whether or not the rest of either
        // call reads, including when two declarations are adjacent.
        if let Some(Py::StringLiteral(literal)) = call.arguments.args.first()
            && !literal.value.is_implicit_concatenated()
        {
            self.port_group_once(literal.value.to_str(), span(call.range()));
        }
        let sig = Sig {
            positional: &["name", "ports"],
            keywords: Vec::new(),
            when: false,
            doc: true,
        };
        let args = self.bind(call, schematic_words::PORT_GROUP, &sig)?;
        let name = self.string(args.positional[0], "a port group's name");
        if self.checking
            && let Some(name) = &name
            && let Err(refused) = Name::port_group(&name.value)
        {
            self.error(name.range, refused.to_string());
        }
        let members_expr = args.positional[1];
        let ports = match members_expr {
            Py::List(list) => {
                if self.checking && list.elts.is_empty() {
                    let group_label = name
                        .as_ref()
                        .map(|n| format!("port group `{}`", n.value))
                        .unwrap_or_else(|| "`port_group`".to_string());
                    self.error(
                        span(list.range),
                        format!(
                            "{group_label} has no ports: a port group must contain at least one \
                             port"
                        ),
                    );
                }
                let mut members = Vec::with_capacity(list.elts.len());
                let mut ok = true;
                for element in &list.elts {
                    match self.port_in_group(element) {
                        Some(port) => members.push(port),
                        None => ok = false,
                    }
                }
                ok.then_some(members)
            }
            other => self.fail(
                span(other.range()),
                "`port_group`'s `ports` is a list of ports, `[...]`",
            ),
        };
        Some(PortGroup {
            name: name?,
            ports: ports?,
            doc: args.doc,
            range: args.range,
        })
    }

    /// A member port inside `port_group(...)`; nested port groups are refused.
    fn port_in_group(&mut self, expr: &Py) -> Option<Port> {
        if let Py::Call(call) = expr
            && word(call) == Some(schematic_words::PORT_GROUP)
        {
            return self.fail(
                span(call.range()),
                "`port_group` can't contain another `port_group`",
            );
        }
        let (call, word) = self.call_at(expr, Position::PortGroupMembers)?;
        let Word::Port(port) = word else {
            unreachable!("`port_group` takes a port's word alone");
        };
        self.port_call(call, port)
    }

    /// A port, `inp("a", at = ...)`.
    fn port_call(&mut self, call: &ExprCall, port: &'static PortWord) -> Option<Port> {
        // A port stated twice is refused whether or not the rest of either
        // call reads.
        if let Some(Py::StringLiteral(literal)) = call.arguments.args.first()
            && !literal.value.is_implicit_concatenated()
        {
            self.port_once(literal.value.to_str(), span(call.range()));
        }
        let mut kw = keywords(port.keywords());
        kw.push(("at", false));
        let sig = Sig {
            positional: &["name"],
            keywords: kw,
            when: false,
            doc: true,
        };
        let args = self.bind(call, port.word, &sig)?;
        let name = self.string(args.positional[0], "a port's name");
        if let Some(name) = &name {
            self.port_roles.entry(name.value.clone()).or_insert(port);
            if self.checking
                && let Err(refused) = Name::port(&name.value)
            {
                self.error(name.range, refused.to_string());
            }
        }
        let table = port.keywords();
        let complement = match args.keyword("complement") {
            // A word that takes no complement has none: `bind` refuses the
            // keyword.
            _ if !port.complement => Some(None),
            _ if Reader::unset_or_default(&args, table, "complement") => Some(None),
            None => unreachable!("a keyword left out is its default"),
            Some(expr) => self
                .reference(expr, "`complement`", Kind::OwnPort)
                .map(Some),
        };
        let no_connect = self.bool_or_default(&args, table, "no_connect");
        let at = match args.keyword("at") {
            None => Some(None),
            Some(expr) => self.port_at(expr),
        };
        Some(Port {
            word: port,
            name: name?,
            complement: complement?,
            no_connect: no_connect?,
            at: at?,
            doc: args.doc,
            range: args.range,
        })
    }

    /// A 32-bit integer literal, optionally refusing negatives when checking.
    fn i32_literal(&mut self, expr: &Py, what: &str, allow_negative: bool) -> Option<Spanned<i32>> {
        let range = span(expr.range());
        let (number, negative) = match expr {
            Py::NumberLiteral(number) => (number, false),
            Py::UnaryOp(unary) if unary.op == UnaryOp::USub => match &*unary.operand {
                Py::NumberLiteral(number) => (number, true),
                _ => return self.fail(range, format!("{what} is an integer literal")),
            },
            _ => return self.fail(range, format!("{what} is an integer literal")),
        };
        let Number::Int(int) = &number.value else {
            return self.fail(range, format!("{what} is an integer literal"));
        };
        let value = if negative {
            int.as_u64()
                .and_then(|magnitude| 0i64.checked_sub_unsigned(magnitude))
        } else {
            int.as_i64()
        };
        let Some(value) = value.and_then(|v| i32::try_from(v).ok()) else {
            return self.fail(
                range,
                format!("{what} is out of range for a 32-bit integer"),
            );
        };
        if self.checking && !allow_negative && value < 0 {
            return self.fail(range, format!("{what} must be non-negative, got {value}"));
        }
        Some(Spanned { value, range })
    }

    /// An integer grid point `(x, y)`.
    fn point(&mut self, expr: &Py, what: &str, allow_negative: bool) -> Option<Point> {
        let range = span(expr.range());
        let Py::Tuple(tuple) = expr else {
            return self.fail(range, format!("{what} is an integer pair, `(x, y)`"));
        };
        if tuple.elts.len() != 2 {
            return self.fail(range, format!("{what} is an integer pair, `(x, y)`"));
        }
        let x = self.i32_literal(&tuple.elts[0], what, allow_negative);
        let y = self.i32_literal(&tuple.elts[1], what, allow_negative);
        Some(Point {
            x: x?.value,
            y: y?.value,
            range,
        })
    }

    /// A connection of a part, `term("M1.d")` or `port("X1.y")`, at `what`.
    fn connection_ref(&mut self, expr: &Py, what: &str) -> Option<ConnectionRef> {
        let written = self.of_kinds(expr, what, &[Kind::Terminal, Kind::PartPort])?;
        self.connection(what, written)
    }

    /// The connection of a part that `written` names, at `what`.
    fn connection(&mut self, what: &str, written: Written) -> Option<ConnectionRef> {
        let Some(ConnectionForm { part, name }) = ConnectionForm::split(&written.name.value) else {
            // The form is held where the reader checks, and a shape that
            // prints is one that reads back.
            return self.fail(
                written.range,
                format!(
                    "{what} is a part, a dot and the name of its terminal or port, \
                     `term(\"M1.d\")` or `port(\"X1.y\")`"
                ),
            );
        };
        let found = ConnectionRef {
            kind: written.kind,
            part: part.to_string(),
            name: name.to_string(),
            range: written.range,
        };
        self.connections.push(found.clone());
        Some(found)
    }

    /// Holds the word of each connection that the text names to what its part
    /// is: a device has terminals, and a block ports. A part that `parts`
    /// hasn't is refused where the drawing is checked.
    fn hold_connections(&mut self, parts: &[Part]) {
        for named in std::mem::take(&mut self.connections) {
            let Some(part) = parts.iter().find(|part| part.name.value == named.part) else {
                continue;
            };
            let block = matches!(part.kind, PartKind::Instance(_));
            let name = circuit_references::connection(&named.part, &named.name);
            if let Some(why) = named.kind.mistaken(&name, &named.part, block) {
                self.error(named.range, why);
            }
        }
    }

    /// A port's `at` keyword: `None`, `(x, y)`, or `term("M1.d")`.
    fn port_at(&mut self, expr: &Py) -> Option<Option<PortAt>> {
        match expr {
            Py::NoneLiteral(_) => Some(None),
            Py::Tuple(_) => self
                .point(expr, "`at`", false)
                .map(|pt| Some(PortAt::Point(pt))),
            Py::StringLiteral(_) | Py::Call(_) => self
                .connection_ref(expr, "`at`")
                .map(|connection| Some(PortAt::Connection(connection))),
            other => self.fail(
                span(other.range()),
                "`at` is `(x, y)`, a terminal, `term(\"M1.d\")`, or a port of a part, \
                 `port(\"X1.y\")`",
            ),
        }
    }

    /// Reads `at`, optional `flip` (default `False`), and optional `turn`
    /// (default `0`, in `{0, 90, 180, 270}`).
    fn placement(&mut self, args: &Args) -> Option<Placement> {
        let at = self.point(args.required("at"), &args.what("at"), false);
        let flip = match args.keyword("flip") {
            None => Some(false),
            Some(expr) => self.bool(expr, &args.what("flip")),
        };
        let turn = match args.keyword("turn") {
            None => Some(0),
            Some(expr) => {
                let value = self.i32_literal(expr, &args.what("turn"), true);
                match value {
                    Some(v) if matches!(v.value, 0 | 90 | 180 | 270) => Some(v.value),
                    Some(v) => self.fail(
                        v.range,
                        format!("`turn` is {}: expected 0, 90, 180 or 270", v.value),
                    ),
                    None => None,
                }
            }
        };
        Some(Placement {
            at: at?,
            flip: flip?,
            turn: turn?,
        })
    }

    /// A wire statement, `wire(net, steps, when = ..., doc = ...)`.
    fn wire(&mut self, expr: &Py) -> Option<Wire> {
        let read = self.wire_call(expr);
        self.holds = Holds::default();
        read
    }

    fn wire_call(&mut self, expr: &Py) -> Option<Wire> {
        let (call, _) = self.call_at(expr, Position::Wires)?;
        let sig = Sig {
            positional: &["net", "steps"],
            keywords: Vec::new(),
            when: true,
            doc: true,
        };
        let args = self.bind(call, "wire", &sig)?;
        let net = self.reference(args.positional[0], "`wire`'s `net`", Kind::Net);
        let steps_expr = args.positional[1];
        let steps_range = span(steps_expr.range());
        let steps = match steps_expr {
            Py::List(list) => {
                let mut steps = Vec::with_capacity(list.elts.len());
                let mut ok = true;
                for element in &list.elts {
                    match self.wire_step(element) {
                        Some(step) => steps.push(step),
                        None => ok = false,
                    }
                }
                ok.then_some(steps)
            }
            other => self.fail(
                span(other.range()),
                "`wire`'s `steps` is a list of wire steps, `[...]`",
            ),
        };
        Some(Wire {
            net: net?,
            steps: steps?,
            steps_range,
            when: args.when,
            doc: args.doc,
            range: args.range,
        })
    }

    /// A wire's step at a connection: a part's, or a port of the schematic's
    /// own.
    fn endpoint(&mut self, expr: &Py) -> Option<WireStep> {
        let what = "a wire step";
        let written =
            self.of_kinds(expr, what, &[Kind::Terminal, Kind::PartPort, Kind::OwnPort])?;
        if written.kind != Kind::OwnPort {
            return self.connection(what, written).map(WireStep::Connection);
        }
        if self.checking
            && let Err(refused) = Name::port(&written.name.value)
        {
            return self.fail(written.range, refused.to_string());
        }
        Some(WireStep::Port(Spanned {
            value: written.name.value,
            range: written.range,
        }))
    }

    fn wire_step(&mut self, expr: &Py) -> Option<WireStep> {
        match expr {
            Py::Tuple(_) => self.point(expr, "a wire step", false).map(WireStep::Point),
            Py::StringLiteral(_) => self.endpoint(expr),
            Py::Call(call) if matches!(word(call), Some("term" | "port" | "pin")) => {
                self.endpoint(expr)
            }
            Py::Call(_) => {
                let (call, word) = self.call_at(expr, Position::WireSteps)?;
                match word {
                    Word::TrackX => {
                        let sig = Sig {
                            positional: &["coord"],
                            keywords: Vec::new(),
                            when: false,
                            doc: false,
                        };
                        let args = self.bind(call, "x", &sig)?;
                        let val =
                            self.i32_literal(args.positional[0], "`x`'s coordinate", false)?;
                        Some(WireStep::X(val, args.range))
                    }
                    Word::TrackY => {
                        let sig = Sig {
                            positional: &["coord"],
                            keywords: Vec::new(),
                            when: false,
                            doc: false,
                        };
                        let args = self.bind(call, "y", &sig)?;
                        let val =
                            self.i32_literal(args.positional[0], "`y`'s coordinate", false)?;
                        Some(WireStep::Y(val, args.range))
                    }
                    _ => unreachable!("`WireSteps` accepts `term`, `port`, `x` and `y` alone"),
                }
            }
            other => self.fail(span(other.range()), Position::WireSteps.description()),
        }
    }

    /// A label statement, `label(net, at = ..., side = ..., when = ..., doc = ...)`.
    fn label(&mut self, expr: &Py) -> Option<Label> {
        let read = self.label_call(expr);
        self.holds = Holds::default();
        read
    }

    fn label_call(&mut self, expr: &Py) -> Option<Label> {
        let (call, _) = self.call_at(expr, Position::Labels)?;
        let sig = Sig {
            positional: &["net"],
            keywords: vec![("at", true), ("side", false)],
            when: true,
            doc: true,
        };
        let args = self.bind(call, "label", &sig)?;
        let net = self.reference(args.positional[0], "`label`'s `net`", Kind::Net);
        let at_expr = args.required("at");
        let at = match at_expr {
            Py::Tuple(_) => self
                .point(at_expr, "`label`'s `at`", false)
                .map(LabelAt::Point),
            Py::StringLiteral(_) | Py::Call(_) => self
                .connection_ref(at_expr, "`label`'s `at`")
                .map(LabelAt::Connection),
            other => self.fail(
                span(other.range()),
                "`label`'s `at` is `(x, y)`, a terminal, `term(\"M1.d\")`, or a port of a part, \
                 `port(\"X1.y\")`",
            ),
        };
        let side = match args.keyword("side") {
            None | Some(Py::NoneLiteral(_)) => Some(None),
            Some(expr) => {
                let s = self.string(expr, "`label`'s `side`");
                match s {
                    None => None,
                    Some(s) => match LabelSide::parse(&s.value) {
                        Some(parsed) => {
                            if self.checking
                                && let Some(net) = &net
                                && let Some(port_word) = self.port_roles.get(&net.value)
                                && matches!(
                                    port_word.role,
                                    circuit_port::Role::SUPPLY | circuit_port::Role::GROUND
                                )
                            {
                                let role = if port_word.role == circuit_port::Role::SUPPLY {
                                    "supply"
                                } else {
                                    "ground"
                                };
                                self.error(
                                    s.range,
                                    format!(
                                        "label for {role} net `{}` takes no `side`: it is always \
                                         drawn upright",
                                        net.value
                                    ),
                                );
                                None
                            } else {
                                Some(Some(Spanned {
                                    value: parsed,
                                    range: s.range,
                                }))
                            }
                        }
                        None => self.fail(
                            s.range,
                            format!(
                                "`label`'s `side` is {}: expected `\"top\"`, `\"bottom\"`, \
                                 `\"left\"` or `\"right\"`",
                                formulas::print::quote(&s.value)
                            ),
                        ),
                    },
                }
            }
        };
        Some(Label {
            net: net?,
            at: at?,
            side: side?,
            when: args.when,
            doc: args.doc,
            range: args.range,
        })
    }

    /// A block symbol: `box(...)`, `triangle(...)`, `trapezoid(...)`, or
    /// `drawn(...)`. Validated eagerly against `ports` when `self.checking &&
    /// ports_ok`.
    fn block_symbol(
        &mut self,
        expr: &Py,
        ports: &[PortEntry],
        ports_ok: bool,
    ) -> Option<BlockSymbol> {
        let (call, word) = self.call_at(expr, Position::Symbol)?;
        let symbol = match word {
            Word::SymbolBox => self.outline_symbol(call, OutlineKind::Box)?,
            Word::SymbolTriangle => self.outline_symbol(call, OutlineKind::Triangle)?,
            Word::SymbolTrapezoid => self.outline_symbol(call, OutlineKind::Trapezoid)?,
            Word::SymbolDrawn => self.drawn_symbol(call)?,
            _ => unreachable!("`Symbol` takes `box`, `triangle`, `trapezoid` or `drawn` alone"),
        };
        if self.checking
            && ports_ok
            && let Err(diagnostics) =
                crate::geometry::build_symbol(Some(&symbol), ports, symbol.range())
        {
            self.diagnostics.extend(diagnostics);
            return None;
        }
        Some(symbol)
    }

    fn outline_symbol(&mut self, call: &ExprCall, kind: OutlineKind) -> Option<BlockSymbol> {
        let sig = Sig {
            positional: &[],
            keywords: vec![
                ("left", false),
                ("right", false),
                ("top", false),
                ("bottom", false),
                ("size", false),
                ("names", false),
                ("label", false),
                ("art", false),
            ],
            when: false,
            doc: false,
        };
        let args = self.bind(call, kind.word(), &sig)?;
        let left = self.outline_slots(args.keyword("left"), &args.what("left"));
        let right = self.outline_slots(args.keyword("right"), &args.what("right"));
        let top = self.outline_slots(args.keyword("top"), &args.what("top"));
        let bottom = self.outline_slots(args.keyword("bottom"), &args.what("bottom"));
        let size = match args.keyword("size") {
            None | Some(Py::NoneLiteral(_)) => Some(None),
            Some(expr) => self.point(expr, &args.what("size"), false).map(|pt| {
                Some(Spanned {
                    value: (pt.x, pt.y),
                    range: pt.range,
                })
            }),
        };
        let names = match args.keyword("names") {
            None | Some(Py::NoneLiteral(_)) => Some(Vec::new()),
            Some(expr) => self.outline_names(expr, &args.what("names")),
        };
        let label = match args.keyword("label") {
            None | Some(Py::NoneLiteral(_)) => Some(None),
            Some(expr) => self.string(expr, &args.what("label")).map(Some),
        };
        let art = match args.keyword("art") {
            None | Some(Py::NoneLiteral(_)) => Some(None),
            Some(expr) => self.art_string(expr, &args.what("art")).map(Some),
        };
        Some(BlockSymbol::Outline(OutlineSymbol {
            kind,
            left: left?,
            right: right?,
            top: top?,
            bottom: bottom?,
            size: size?,
            names: names?,
            label: label?,
            art: art?,
            range: args.range,
        }))
    }

    fn outline_slots(&mut self, expr: Option<&Py>, what: &str) -> Option<Vec<OutlineSlot>> {
        let Some(expr) = expr else {
            return Some(Vec::new());
        };
        if matches!(expr, Py::NoneLiteral(_)) {
            return Some(Vec::new());
        }
        let Py::List(list) = expr else {
            return self.fail(
                span(expr.range()),
                format!("{what} is a list of ports or `None`, `[port(\"a\"), None, port(\"b\")]`"),
            );
        };
        let mut slots = Vec::with_capacity(list.elts.len());
        let mut ok = true;
        for element in &list.elts {
            match element {
                Py::NoneLiteral(_) => slots.push(OutlineSlot {
                    port: None,
                    range: span(element.range()),
                }),
                _ => match self.reference(element, what, Kind::OwnPort) {
                    Some(name) => slots.push(OutlineSlot {
                        port: Some(name.value),
                        range: name.range,
                    }),
                    None => ok = false,
                },
            }
        }
        ok.then_some(slots)
    }

    fn outline_names(
        &mut self,
        expr: &Py,
        what: &str,
    ) -> Option<Vec<(Spanned<String>, Spanned<String>)>> {
        let Py::Dict(dict) = expr else {
            return self.fail(
                span(expr.range()),
                format!("{what} is a dict from port to display text, `{{port(\"inp\"): \"+\"}}`"),
            );
        };
        let mut entries = Vec::with_capacity(dict.items.len());
        let mut seen = BTreeSet::new();
        let mut ok = true;
        for item in &dict.items {
            let Some(key) = &item.key else {
                self.error(
                    span(item.value.range()),
                    "`**` is outside the format: write each entry",
                );
                ok = false;
                continue;
            };
            let k = self.reference(key, what, Kind::OwnPort);
            let v = self.string(&item.value, what);
            match (k, v) {
                (Some(k), Some(v)) => {
                    if !seen.insert(k.value.clone()) {
                        self.error(
                            k.range,
                            format!("{what} names port `{}` more than once", k.value),
                        );
                        ok = false;
                    } else {
                        entries.push((k, v));
                    }
                }
                _ => ok = false,
            }
        }
        ok.then_some(entries)
    }

    fn drawn_symbol(&mut self, call: &ExprCall) -> Option<BlockSymbol> {
        let sig = Sig {
            positional: &[],
            keywords: vec![("box", true), ("pins", true), ("art", true)],
            when: false,
            doc: false,
        };
        let args = self.bind(call, "drawn", &sig)?;
        let box_expr = args.required("box");
        let box_range = span(box_expr.range());
        let box_corners = match box_expr {
            Py::Tuple(tuple) if tuple.elts.len() == 2 => {
                let min = self.point(&tuple.elts[0], "`drawn`'s `box`", true);
                let max = self.point(&tuple.elts[1], "`drawn`'s `box`", true);
                match (min, max) {
                    (Some(min), Some(max)) => Some((min, max)),
                    _ => None,
                }
            }
            other => self.fail(
                span(other.range()),
                "`drawn`'s `box` is a pair of grid corners, `((x1, y1), (x2, y2))`",
            ),
        };
        let pins = self.drawn_pins(args.required("pins"));
        let art = self.art_string(args.required("art"), "`drawn`'s `art`");
        let (box_min, box_max) = box_corners?;
        Some(BlockSymbol::Drawn(DrawnSymbol {
            box_min,
            box_max,
            box_range,
            pins: pins?,
            art: art?,
            range: args.range,
        }))
    }

    fn drawn_pins(&mut self, expr: &Py) -> Option<Vec<DrawnPin>> {
        let Py::Dict(dict) = expr else {
            return self.fail(
                span(expr.range()),
                "`drawn`'s `pins` is a dict `{port(\"a\"): symbol_pin((x, y), \"left\"), ...}`",
            );
        };
        let mut pins = Vec::with_capacity(dict.items.len());
        let mut seen = BTreeSet::new();
        let mut ok = true;
        for item in &dict.items {
            let Some(key) = &item.key else {
                self.error(
                    span(item.value.range()),
                    "`**` is outside the format: write each connection",
                );
                ok = false;
                continue;
            };
            let name = self.reference(key, "a key of `drawn`'s `pins`", Kind::OwnPort);
            let pin_call = self.call_at(&item.value, Position::DrawnPins);
            let parsed_pin = pin_call.and_then(|(call, _)| {
                let sig = Sig {
                    positional: &["at", "direction"],
                    keywords: Vec::new(),
                    when: false,
                    doc: false,
                };
                let args = self.bind(call, "symbol_pin", &sig)?;
                let at = self.point(args.positional[0], "`symbol_pin`'s coordinate", true);
                let dir = self.string(args.positional[1], "`symbol_pin`'s direction");
                Some((at?, dir?))
            });
            match (name, parsed_pin) {
                (Some(name), Some((at, direction))) => {
                    if !seen.insert(name.value.clone()) {
                        self.error(
                            name.range,
                            format!("`drawn`'s `pins` names `{}` more than once", name.value),
                        );
                        ok = false;
                    } else {
                        let range =
                            Span::new(span(key.range()).start, span(item.value.range()).end);
                        pins.push(DrawnPin {
                            name,
                            at,
                            direction,
                            range,
                        });
                    }
                }
                _ => ok = false,
            }
        }
        ok.then_some(pins)
    }

    /// Reads SVG artwork text from a single-quoted or triple-quoted (raw or
    /// regular) string literal, dedenting triple-quoted blocks so formatting
    /// round-trips losslessly.
    fn art_string(&mut self, expr: &Py, what: &str) -> Option<Spanned<String>> {
        let Py::StringLiteral(literal) = expr else {
            return self.fail(
                span(expr.range()),
                format!("{what} is a string literal, `r\"\"\"...\"\"\"` or `\"...\"`"),
            );
        };
        if literal.value.is_implicit_concatenated() {
            return self.fail(
                span(literal.range),
                "strings written side by side: a string is one literal, never broken",
            );
        }
        let part = literal.value.iter().next().expect("a string has a part");
        let written = &self.text[literal.range.start().to_usize()..literal.range.end().to_usize()];
        if surrogate_escape(written) {
            return self.fail(
                span(literal.range),
                "an escape of a lone surrogate, `\\ud800` to `\\udfff`, which a string can't hold",
            );
        }
        let raw = literal.value.to_str();
        let value = if part.flags.is_triple_quoted() {
            dedent_art(raw)
        } else {
            raw.to_string()
        };
        Some(Spanned {
            value,
            range: span(literal.range),
        })
    }

    /// Refuses a port named `name` stated twice, at the second's call,
    /// `range`.
    fn port_once(&mut self, name: &str, range: Span) {
        match self.port_names.get(name) {
            Some(first) => {
                let line = self.line(*first);
                self.error(
                    range,
                    format!("the port `{name}` is stated twice, first at line {line}"),
                );
            }
            None => {
                self.port_names.insert(name.to_string(), range.start);
            }
        }
    }

    /// Refuses a port group named `name` stated twice, at the second's call,
    /// `range`.
    fn port_group_once(&mut self, name: &str, range: Span) {
        match self.port_group_names.get(name) {
            Some(first) => {
                let line = self.line(*first);
                self.error(
                    range,
                    format!("the port group `{name}` is stated twice, first at line {line}"),
                );
            }
            None => {
                self.port_group_names.insert(name.to_string(), range.start);
            }
        }
    }

    /// `parts`, a dict from each drawn element's name to its part, each name
    /// once.
    fn parts(&mut self, expr: &Py) -> Vec<Part> {
        let Py::Dict(dict) = expr else {
            self.error(
                span(expr.range()),
                "`parts` is a dict, `{\"M1\": nmos(...), ...}`, from each drawn element's name to \
                 its part",
            );
            return Vec::new();
        };
        let mut parts: Vec<Part> = Vec::new();
        // Each name and where it is first stated, whether or not its part
        // reads.
        let mut first: BTreeMap<String, u32> = BTreeMap::new();
        for item in &dict.items {
            let Some(key) = &item.key else {
                self.error(
                    span(item.value.range()),
                    "`**` is outside the format: write each part",
                );
                continue;
            };
            let name = self.string(key, "a part's name");
            let read = self.part(&item.value);
            self.holds = Holds::default();
            let Some(name) = name else {
                continue;
            };
            if let Some(at) = first.get(&name.value) {
                let line = self.line(*at);
                self.error(
                    name.range,
                    format!(
                        "the part `{}` is stated twice, first at line {line}",
                        name.value
                    ),
                );
                continue;
            }
            first.insert(name.value.clone(), name.range.start);
            if self.checking
                && let Err(refused) = Name::part(&name.value)
            {
                self.error(name.range, refused.to_string());
            }
            if let Some((kind, placement, when, doc)) = read {
                parts.push(Part {
                    range: Span::new(span(key.range()).start, span(item.value.range()).end),
                    name,
                    kind,
                    placement,
                    when,
                    doc,
                });
            }
        }
        parts
    }

    /// A part's call, `nmos(...)` or `instance(...)`, its placement, its
    /// `when` and its doc.
    fn part(&mut self, expr: &Py) -> Option<ReadPart> {
        let (call, word) = self.call_at(expr, Position::Parts)?;
        match word {
            Word::Device(device) => self.device(call, device),
            Word::Instance => self.instance(call),
            _ => unreachable!("`parts` takes a device's word and `instance` alone"),
        }
    }

    /// A device, `nmos("core", size = p().input, at = (10, 10))`.
    fn device(&mut self, call: &ExprCall, word: &'static DeviceWord) -> Option<ReadPart> {
        let mut known: Vec<(&'static str, bool)> = word
            .sizes
            .iter()
            .map(|size| (size.size.keyword(), false))
            .collect();
        known.extend(word.by_size.iter().map(|keyword| (keyword.name, false)));
        known.push(("at", true));
        known.push(("flip", false));
        known.push(("turn", false));
        let sig = Sig {
            positional: &["class"],
            keywords: known,
            when: true,
            doc: true,
        };
        let args = self.bind(call, word.word, &sig)?;
        let class = self.string(args.positional[0], "a device's class");
        let sizes: Vec<&str> = word.sizes.iter().map(|size| size.size.keyword()).collect();
        let sizing = if let Some(size) = args.keyword(SIZE.name) {
            if let Some(also) = sizes.iter().find(|size| args.keyword(size).is_some()) {
                let in_place = listed(
                    &sizes
                        .iter()
                        .map(|size| format!("`{size}`"))
                        .collect::<Vec<_>>(),
                    "and",
                );
                return self.fail(
                    args.range,
                    format!("`size` is in place of {in_place}, and the call gives `{also}` too"),
                );
            }
            let copies = args.keyword(COPIES.name);
            match size {
                Py::Call(size_call)
                    if Word::named(self::word(size_call).unwrap_or_default())
                        == Some(Word::Size(&DUMMY_SWITCH_SIZE)) =>
                {
                    if copies.is_some() {
                        return self.fail(
                            args.range,
                            format!(
                                "`{}` takes no `copies` beside it: its ratio says how wide the \
                                 dummy is, and its multiplier is its switch's",
                                DUMMY_SWITCH_SIZE.word
                            ),
                        );
                    }
                    self.dummy_switch_size(size_call)
                }
                _ => {
                    let path = self.path(size, "`size`", Message::MosfetSize);
                    let copies = match copies {
                        None => Some(None),
                        Some(expr) => self.formula::<Int>(expr, &args.what(COPIES.name)).map(Some),
                    };
                    match (path, copies) {
                        (Some(size), Some(copies)) => Some(Sizing::Size { size, copies }),
                        _ => None,
                    }
                }
            }
        } else if args.keyword(COPIES.name).is_some() {
            self.fail(
                args.range,
                "`copies` stands beside `size` alone: where a part takes its sizes by keyword, \
                 `multiplier` says it",
            )
        } else {
            let mut given = Vec::new();
            let mut ok = true;
            for keyword in word.sizes {
                let name = keyword.size.keyword();
                match args.keyword(name) {
                    Some(expr) => {
                        let what = args.what(name);
                        let node = if keyword.default == SizeDefault::ClassOwn {
                            self.formula::<Option<Int>>(expr, &what)
                        } else {
                            self.formula::<Int>(expr, &what)
                        };
                        match node {
                            Some(node) => given.push((keyword.size, node)),
                            None => ok = false,
                        }
                    }
                    None if keyword.default == SizeDefault::Required => {
                        let left_out = SizeRefused::LeftOut {
                            word: word.word,
                            size: keyword.size,
                        };
                        self.error(args.range, left_out.to_string());
                        ok = false;
                    }
                    None => {}
                }
            }
            ok.then_some(Sizing::Keywords(given))
        };
        let placement = self.placement(&args);
        let device = Device {
            word,
            class: class?,
            sizing: sizing?,
            range: args.range,
        };
        Some((PartKind::Device(device), placement?, args.when, args.doc))
    }

    /// A dummy switch's size, `dummy_switch_size(p().switch, ratio)`, at a
    /// MOSFET's `size`: its switch's size by its path, and its ratio, as a
    /// dummy switch's intent takes one.
    fn dummy_switch_size(&mut self, call: &ExprCall) -> Option<Sizing> {
        let word = DUMMY_SWITCH_SIZE.word;
        let sig = Sig {
            positional: DUMMY_SWITCH_SIZE.positional,
            keywords: Vec::new(),
            when: false,
            doc: false,
        };
        let args = self.bind(call, word, &sig)?;
        let what = |name: &str| format!("`{word}`'s `{name}`");
        let switch = self.path(args.positional[0], &what("size"), Message::MosfetSize);
        let ratio = self.ratio(args.positional[1], &what("ratio"));
        Some(Sizing::DummySwitch {
            switch: switch?,
            ratio: ratio?,
            range: args.range,
        })
    }

    /// An instance of a child, `instance(child("field"), at = (10, 10))`.
    fn instance(&mut self, call: &ExprCall) -> Option<ReadPart> {
        let known = vec![("at", true), ("flip", false), ("turn", false)];
        let sig = Sig {
            positional: &["child"],
            keywords: known,
            when: true,
            doc: true,
        };
        let args = self.bind(call, "instance", &sig)?;
        let child = args.positional[0];
        const REFUSED: &str = "`instance` places a child, `child(\"field\")`: the child that the \
                               block's BUILD names for that field of its parameters";
        let Py::Call(child_call) = child else {
            return self.fail(span(child.range()), REFUSED);
        };
        if word(child_call) != Some("child") {
            return self.fail(span(child.range()), REFUSED);
        }
        let child_sig = Sig {
            positional: &["field"],
            keywords: Vec::new(),
            when: false,
            doc: false,
        };
        let child_args = self.bind(child_call, "child", &child_sig)?;
        let field = self.string(child_args.positional[0], "a child's field");
        let placement = self.placement(&args);
        let instance = Instance {
            child: field?,
            range: args.range,
        };
        Some((
            PartKind::Instance(instance),
            placement?,
            args.when,
            args.doc,
        ))
    }

    /// An intent, `mirrored(part("M1"), part("M2"))`.
    fn intent(&mut self, expr: &Py) -> Option<Intent> {
        let read = self.intent_call(expr);
        self.holds = Holds::default();
        read
    }

    /// An intent's call, read where what its `when` says holds.
    fn intent_call(&mut self, expr: &Py) -> Option<Intent> {
        let (call, word) = self.call_at(expr, Position::Intents)?;
        let (kind, args) = match word {
            Word::Intent(word) => self.intent_of(call, word)?,
            Word::Group(word) => self.group(call, word)?,
            Word::PresetMatch => self.preset_match(call)?,
            _ => unreachable!("`intents` takes an intent's word alone"),
        };
        Some(Intent {
            kind,
            when: args.when,
            doc: args.doc,
            range: args.range,
        })
    }

    /// An intent of a word of the vocabulary's table but a group's.
    fn intent_of<'e>(
        &mut self,
        call: &'e ExprCall,
        word: IntentKindWord,
    ) -> Option<(IntentKind, Args<'e>)> {
        let table = word.table();
        let sig = Sig {
            positional: table.positional,
            keywords: keywords(table.keywords),
            when: true,
            doc: true,
        };
        let args = self.bind(call, table.word, &sig)?;
        let what = |name: &str| format!("`{}`'s `{name}`", table.word);
        let kind = match word {
            IntentKindWord::Preset(preset) => {
                let members = self.references(args.positional[0], &what("members"), Kind::Part);
                let (electrical, without) = self.preset_keywords(&args);
                IntentKind::Preset {
                    word: preset,
                    members: members?,
                    electrical: electrical?,
                    without: without?,
                }
            }
            IntentKindWord::Pair(pair) => {
                let a = self.reference(args.positional[0], &what("a"), Kind::Part);
                let b = self.reference(args.positional[1], &what("b"), Kind::Part);
                IntentKind::Pair {
                    word: pair,
                    a: a?,
                    b: b?,
                }
            }
            IntentKindWord::ParasiticSymmetry => {
                let nets = match args.keyword("nets") {
                    None => self.names_or_default(&args, table.keywords, "nets"),
                    Some(expr) => self.references(expr, &what("nets"), Kind::Net),
                };
                let capacitance = self.bool_or_default(&args, table.keywords, "capacitance");
                let resistance = self.bool_or_default(&args, table.keywords, "resistance");
                const EXCLUDED: &str = "exclude_capacitances";
                let excluded = match args.keyword(EXCLUDED) {
                    None => {
                        assert!(
                            words::default_empty(table.keywords, EXCLUDED),
                            "the format reads `{EXCLUDED}` left out as empty, its table's default"
                        );
                        Some(Vec::new())
                    }
                    Some(expr) => self.pairs(expr, &what(EXCLUDED)),
                };
                IntentKind::ParasiticSymmetry {
                    nets: nets?,
                    capacitance: capacitance?,
                    resistance: resistance?,
                    exclude_capacitances: excluded?,
                }
            }
            IntentKindWord::AgingCritical => IntentKind::AgingCritical {
                device: self.reference(args.positional[0], &what("device"), Kind::Part)?,
            },
            IntentKindWord::Net(net) => IntentKind::Net {
                word: net,
                net: self.reference(args.positional[0], &what("net"), Kind::Net)?,
            },
            IntentKindWord::ForwardBiased => {
                let junction = self
                    .of_kinds(args.positional[0], &what("junction"), &[Kind::Terminal])
                    .and_then(|written| self.connection(&what("junction"), written));
                let why = self.prose(args.required("why"), &what("why"));
                if self.checking
                    && let Some(why) = &why
                    && why.value.trim().is_empty()
                {
                    return self.fail(
                        why.range,
                        "a blank `why`: a `why` says why the circuit may forward-bias the \
                         junction, which the circuit carries",
                    );
                }
                IntentKind::ForwardBiased {
                    junction: junction?,
                    why: why?,
                }
            }
            IntentKindWord::DummySwitch => {
                let dummy = self.reference(args.positional[0], &what("dummy"), Kind::Part);
                let switch = self.reference(args.required("switch"), &what("switch"), Kind::Part);
                let node = self.reference(args.required("node"), &what("node"), Kind::Net);
                let ratio = self.ratio(args.required("ratio"), &what("ratio"));
                IntentKind::DummySwitch {
                    dummy: dummy?,
                    switch: switch?,
                    node: node?,
                    ratio: ratio?,
                }
            }
        };
        Some((kind, args))
    }

    /// A preset's `electrical` and `without`, as `args` give them, each
    /// where it is left out its table's default, the presets' keywords.
    #[allow(clippy::type_complexity)]
    fn preset_keywords(&mut self, args: &Args) -> (Option<Option<Names>>, Option<Names>) {
        let table = PresetWord::PreciseMatch.word().keywords;
        let electrical = match args.keyword("electrical") {
            _ if Reader::unset_or_default(args, table, "electrical") => Some(None),
            None => unreachable!("a keyword left out is its default"),
            Some(expr) => self.names(expr, &args.what("electrical")).map(Some),
        };
        let without = self.names_or_default(args, table, "without");
        (electrical, without)
    }

    /// A group property alone over its members, `common_centroid([...])`.
    fn group<'e>(
        &mut self,
        call: &'e ExprCall,
        word: &'static GroupWord,
    ) -> Option<(IntentKind, Args<'e>)> {
        let sig = Sig {
            positional: GroupWord::POSITIONAL,
            keywords: Vec::new(),
            when: true,
            doc: true,
        };
        let args = self.bind(call, word.word, &sig)?;
        let members = self.references(args.positional[0], &args.what("members"), Kind::Part)?;
        Some((IntentKind::Group { word, members }, args))
    }

    /// `preset_match(members, level = ...)`, the preset that a parameter
    /// chooses, which takes a preset's keywords besides.
    fn preset_match<'e>(&mut self, call: &'e ExprCall) -> Option<(IntentKind, Args<'e>)> {
        let mut known = vec![("level", true)];
        known.extend(keywords(PresetWord::PreciseMatch.word().keywords));
        let sig = Sig {
            positional: &["members"],
            keywords: known,
            when: true,
            doc: true,
        };
        let args = self.bind(call, "preset_match", &sig)?;
        let members = self.references(args.positional[0], &args.what("members"), Kind::Part);
        let level = self.formula::<Level>(args.required("level"), &args.what("level"));
        let (electrical, without) = self.preset_keywords(&args);
        let kind = IntentKind::PresetMatch {
            members: members?,
            level: level?,
            electrical: electrical?,
            without: without?,
        };
        Some((kind, args))
    }

    /// A list of pairs of nets, each `(net("a"), net("b"))`, at `what`.
    fn pairs(&mut self, expr: &Py, what: &str) -> Option<Vec<(Spanned<String>, Spanned<String>)>> {
        let refused = format!("{what} is a list of pairs of nets, each `(net(\"a\"), net(\"b\"))`");
        let Py::List(list) = expr else {
            return self.fail(span(expr.range()), refused);
        };
        let mut pairs = Vec::new();
        let mut ok = true;
        for element in &list.elts {
            match element {
                Py::Tuple(tuple) if tuple.elts.len() == 2 => {
                    let a = self.reference(&tuple.elts[0], what, Kind::Net);
                    let b = self.reference(&tuple.elts[1], what, Kind::Net);
                    match (a, b) {
                        (Some(a), Some(b)) => pairs.push((a, b)),
                        _ => ok = false,
                    }
                }
                other => {
                    self.error(span(other.range()), refused.clone());
                    ok = false;
                }
            }
        }
        ok.then_some(pairs)
    }

    /// A dummy switch's ratio, at `what`: an int, a pair of ints, or a path
    /// to a `ledare.Ratio`.
    fn ratio(&mut self, expr: &Py, what: &str) -> Option<Ratio> {
        match expr {
            Py::Attribute(_) => self.path(expr, what, Message::Ratio).map(Ratio::Path),
            Py::Tuple(tuple) if tuple.elts.len() == 2 => {
                let numerator = self.int(&tuple.elts[0], what);
                let denominator = self.int(&tuple.elts[1], what);
                let (numerator, denominator) = (numerator?.value, denominator?.value);
                let range = span(tuple.range);
                if self.checking && schematic_words::Ratio::new(numerator, denominator).is_none() {
                    return self.fail(
                        range,
                        format!("{what} is ({numerator}, {denominator}), whose denominator is 0"),
                    );
                }
                Some(Ratio::Pair {
                    numerator,
                    denominator,
                    range,
                })
            }
            Py::NumberLiteral(_) | Py::UnaryOp(_) => self.int(expr, what).map(Ratio::Int),
            other => self.fail(
                span(other.range()),
                format!(
                    "{what} is an int, a pair of ints, its numerator and its denominator, as \
                     `(1, 2)`, or a path to a `ledare.Ratio` of `p()`, as `p().ratio`"
                ),
            ),
        }
    }

    /// A test of the parameters, `require(test, why = "...")`.
    fn require(&mut self, expr: &Py) -> Option<Require> {
        let (call, _) = self.call_at(expr, Position::Requires)?;
        let sig = Sig {
            positional: &["test"],
            keywords: vec![("why", true)],
            when: false,
            doc: false,
        };
        let args = self.bind(call, "require", &sig)?;
        let test = self.formula::<Bool>(args.positional[0], "`require`'s test");
        let why = self.prose(args.required("why"), &args.what("why"));
        if self.checking
            && let Some(why) = &why
            && why.value.trim().is_empty()
        {
            return self.fail(
                why.range,
                "a blank `why`: a `why` says why the schematic requires it, which a variant that \
                 fails it reads",
            );
        }
        Some(Require {
            test: test?,
            why: why?,
            range: args.range,
        })
    }
}

impl Host for Reader<'_> {
    fn diagnostic(&mut self, diagnostic: Diagnostic) {
        self.diagnostics.push(diagnostic);
    }

    /// A formula's name in a formula: bound above, or the diagnostic of why
    /// not.
    fn formula_name(&mut self, name: &str, range: Span) {
        if !self.checking {
            return;
        }
        match self.top.get(name) {
            Some(index) if *index < self.current => {
                self.used.insert(name.to_string());
            }
            Some(_) => {
                self.used.insert(name.to_string());
                self.error(
                    range,
                    format!(
                        "`{name}` is used above its binding: a formula names formulas bound \
                         above it"
                    ),
                );
            }
            None => self.unbound.push((name.to_string(), range)),
        }
    }

    fn formula_type(&self, name: &str) -> Option<Type> {
        if !self.checking {
            return None;
        }
        self.typer.formula(name).cloned()
    }

    fn string_literal(&mut self, expr: &Py, what: &str) -> Option<Spanned<String>> {
        self.string(expr, what)
    }

    fn call_refusal(&self, word: &str) -> String {
        format!("`{word}(...)` in a formula: a formula calls `p()` only, to read a parameter")
    }

    fn label_refusal(&self) -> String {
        "`:=` in a formula: a `.schi` file labels nothing, and a formula is bound with `=` at the \
         top of the file"
            .to_string()
    }
}

/// Why `written`, an identifier as the text writes it, a binding's, a
/// name's, a word's, a keyword's or a field's, is refused, if it is: Ruff
/// reads an identifier as Python does, its characters normalized (NFKC), so
/// that one that normalizes to another, `ﬁx` to `fix`, would print as that
/// other, and one that normalizes to one of Python's own words, `ｉｆ` to
/// `if`, as no name; as the bench format refuses both
/// (ledare/spec/format/names.rs). NFKC changes no ASCII identifier.
fn identifier_refusal(written: &str) -> Option<String> {
    if written.is_ascii() {
        return None;
    }
    let read = ruff_python_parser::parse_expression(written)
        .ok()
        .and_then(|parsed| match parsed.expr() {
            Py::Name(name) => Some(name.id.to_string()),
            _ => None,
        });
    match read {
        Some(read) if read == written => None,
        Some(read) if is_reserved(&read) => Some(format!(
            "`{written}` reads as `{read}`, one of Python's own words, which no name can be: \
             name it otherwise"
        )),
        Some(read) => Some(format!(
            "`{written}` reads as `{read}`, another name: write `{read}`"
        )),
        None => Some(format!(
            "`{written}` is no name that a `.schi` file can write"
        )),
    }
}

/// Whether `word` is one of Python's own words, as its lexer reads it: a
/// hard keyword, or `True`, `False` or `None`.
fn is_reserved(word: &str) -> bool {
    let mut lexer = ruff_python_parser::lexer::lex(word, Mode::Expression);
    let kind = lexer.next_token();
    lexer.current_range().len().to_usize() == word.len()
        && (kind.is_non_soft_keyword()
            || matches!(kind, TokenKind::True | TokenKind::False | TokenKind::None))
}

/// Whether `written`, a string literal as the text writes it, prefix and
/// quotes included, escapes a lone surrogate (`\ud800` to `\udfff`, or the
/// same as `\U`), which a raw string doesn't.
fn surrogate_escape(written: &str) -> bool {
    let quote = written.find(['"', '\'']).unwrap_or(0);
    if written[..quote].contains(['r', 'R']) {
        return false;
    }
    let mut chars = written[quote..].chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            continue;
        }
        let digits = match chars.next() {
            Some('u') => 4,
            Some('U') => 8,
            _ => continue,
        };
        let hex: String = chars.clone().take(digits).collect();
        if u32::from_str_radix(&hex, 16).is_ok_and(|code| (0xd800..=0xdfff).contains(&code)) {
            return true;
        }
    }
    false
}

/// Strips leading/trailing blank lines and common leading indentation from a
/// triple-quoted SVG artwork string so formatted `r"""..."""` blocks round-trip
/// losslessly.
fn dedent_art(raw: &str) -> String {
    let normalized = raw.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    let Some(start) = lines.iter().position(|line| !line.trim().is_empty()) else {
        return String::new();
    };
    let end = lines
        .iter()
        .rposition(|line| !line.trim().is_empty())
        .expect("start found a non-empty line");
    let slice = &lines[start..=end];
    let min_indent = slice
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            line.bytes()
                .take_while(|b| *b == b' ' || *b == b'\t')
                .count()
        })
        .min()
        .unwrap_or(0);
    slice
        .iter()
        .map(|line| {
            if line.trim().is_empty() {
                ""
            } else {
                &line[min_indent..]
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}
