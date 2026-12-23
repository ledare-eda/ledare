// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Reading: a stick diagram's text to its [`Document`], or its diagnostics
//! (stick_format.md, "Reading refuses"). Ruff's syntax tree stays in this
//! module, and in the crate `formulas`, which reads each formula of it
//! (`formulas::read`): this module is its [`Host`], which binds the names
//! that a formula uses and reads its strings.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use formulas::read::Host;
use formulas::reference::{Shape, shape};
use formulas::{Diagnostic, Schema, Type, Typer};
use reference_kinds::{Kind as Circuit, Reach, Wanted, pin_of_name};
use ruff_python_ast::token::TokenKind;
use ruff_python_ast::{Expr as Py, ExprCall, PySourceType, Stmt, StmtFunctionDef, StringFlags};
use ruff_python_parser::parse_unchecked_source;
use ruff_text_size::{Ranged, TextRange};

use crate::document::kinds::{self, Kind, RefKind};
use crate::document::types::{self, FormulaType};
use crate::document::*;
use crate::lists::{self, List};

#[cfg(test)]
#[path = "read_tests.rs"]
mod tests;

/// Parsed entries and overall span of a literal identifier-keyed dict.
type LiteralIdDict<T> = (Vec<(Spanned<String>, T)>, Span);

/// Reads `text`, a stick diagram, against `schema`: a `Document` whose names
/// all resolve to things of the kinds that their positions allow and whose
/// formulas all type, or every diagnostic of reading, in the order of the
/// text.
pub fn read(text: &str, schema: &Schema) -> Result<Document, Vec<Diagnostic>> {
    Reader::new(text, schema, true).read()
}

/// Reads `text`, a derived source, a scope of a diagram printed apart
/// ([`crate::print::derived`]), as [`read`] reads a diagram, but that it
/// defines no subcell, and each subcell that its rows of cells call is
/// defined in another file, whose part the caller gives
/// ([`crate::resolve_derived`]; stick_format.md, "Subcells").
pub fn read_derived(text: &str, schema: &Schema) -> Result<Document, Vec<Diagnostic>> {
    let mut reader = Reader::new(text, schema, true);
    reader.derived = true;
    reader.read()
}

/// What the subcell `def` binds of its own under `name`, in words, "a
/// formula" or "a label", where it binds it: its formulas, then the labels
/// of its layout's things.
fn own_binding(def: &Subcell, name: &str) -> Option<&'static str> {
    if def.formulas.iter().any(|b| b.name.value == name) {
        return Some("a formula");
    }
    crate::edit::definitions_in(&def.layout)
        .iter()
        .any(|(label, _, _)| label == name)
        .then_some("a label")
}

/// The name that `text` is, read as the reader reads every name, by Ruff's
/// parser: a Python identifier, normalized as Python normalizes one (NFKC,
/// so that `ﬁx` reads as `fix`); `None` where `text` alone is no name, as a
/// keyword, a literal, a character that a name can't hold, or a name with
/// anything around it.
pub(crate) fn name(text: &str) -> Option<String> {
    let parsed = ruff_python_parser::parse_expression(text).ok()?;
    match parsed.expr() {
        Py::Name(name) if name.range.len().to_usize() == text.len() => Some(name.id.to_string()),
        _ => None,
    }
}

/// Reads `text`'s shape alone: its words, keywords, positions, literals and
/// labels, without resolving a name or typing a formula. What the formatter
/// prints, as it knows no block's schema.
pub(crate) fn read_shape(text: &str) -> Result<Document, Vec<Diagnostic>> {
    let schema = Schema::empty();
    Reader::new(text, &schema, false).read()
}

fn span(range: TextRange) -> Span {
    Span::new(range.start().to_u32(), range.end().to_u32())
}

/// Every word of the format.
const WORDS: &[&str] = &[
    "layout",
    "frame",
    "row",
    "resistors",
    "capacitors",
    "capacitor_units",
    "diodes",
    "cells",
    "cell",
    "rail",
    "track",
    "wire",
    "column",
    "left_end",
    "right_end",
    "left",
    "right",
    "via",
    "contacts",
    "gate",
    "free_end",
    "among",
    "in_order",
    "contact_set",
    "inner",
    "outer",
    "strap",
    "mirror_x",
    "mirror_y",
    "half_turn",
    "spacing",
    "allow_min_space",
    "no_widening",
    "no_end_pads",
    "keep_clear",
    "same_metal",
    "min_width",
    "shield",
    "allow_unrelated_conductors",
    "abut",
    "require",
    "single_cuts",
    "left_to_right",
    "top_to_bottom",
    "least_gap",
    "exact_gap",
    "max_centre_distance",
    "meet",
    "line_up",
    "exclude_fill",
    "align_lines",
    "line_at",
    "interface",
    "expose",
    "forward",
    "forward_group",
    "union",
    "edge_part",
    "run_at_end",
    "between_joins",
    "axis",
    "midline",
    "landmark",
    "landmark_of",
    "connect",
    "continuable",
    "reaches",
    "schematic",
    "net",
    "term",
    "pin",
    "part",
    "port",
    "port_group",
    "p",
    "pdk",
];

const STATEMENTS: &[&str] = &[
    "spacing",
    "allow_min_space",
    "no_widening",
    "no_end_pads",
    "keep_clear",
    "same_metal",
    "min_width",
    "shield",
    "allow_unrelated_conductors",
    "require",
    "single_cuts",
    "left_to_right",
    "top_to_bottom",
    "least_gap",
    "exact_gap",
    "max_centre_distance",
    "meet",
    "line_up",
    "exclude_fill",
    "align_lines",
    "line_at",
];

/// A word's signature: its positional parameters (the first `required` of
/// them required), the one that takes the rest, its keywords (and whether
/// each must be written), and whether it takes `when` and `why`.
struct Sig {
    positional: &'static [&'static str],
    required: usize,
    rest: Option<&'static str>,
    keywords: &'static [(&'static str, bool)],
    entry: bool,
}

const fn sig(
    positional: &'static [&'static str],
    rest: Option<&'static str>,
    keywords: &'static [(&'static str, bool)],
    entry: bool,
) -> Sig {
    Sig {
        positional,
        required: positional.len(),
        rest,
        keywords,
        entry,
    }
}

/// The arguments of a call, bound to its word's signature.
struct Args<'e> {
    word: &'static str,
    range: Span,
    positional: Vec<&'e Py>,
    rest: Vec<&'e Py>,
    keywords: BTreeMap<&'static str, &'e Py>,
    why: Option<&'e Py>,
    when: Option<&'e Py>,
}

impl<'e> Args<'e> {
    fn keyword(&self, name: &str) -> Option<&'e Py> {
        self.keywords.get(name).copied()
    }

    /// A keyword that the signature requires, so the binding found it.
    fn required(&self, name: &str) -> &'e Py {
        self.keywords[name]
    }
}

/// A reference to check once every label is known.
struct Reference {
    name: String,
    range: Span,
    kinds: &'static [Kind],
    allowed: &'static str,
    /// What to write instead of a thing of a kind that it doesn't take
    /// (`RefKind::advice`).
    advice: fn(Kind) -> Option<&'static str>,
}

/// A subcell's scope, while the reader reads its `def`: its own formulas,
/// and the names that its formulas and `when`s name, which it resolves once
/// it knows the scope's labels too, as Python binds a name in a function's
/// scope wherever the function binds it.
struct Local {
    /// The subcell's name.
    name: String,
    /// Its formulas, by name: the index of their statement in its body.
    formulas: BTreeMap<String, usize>,
    /// The index of the statement being read in its body; the number of its
    /// statements while its layout is.
    current: usize,
    /// Each name that a formula or a `when` of it names, where, and the
    /// statement read then.
    named: Vec<(String, Span, usize)>,
    /// Its formulas that something of it uses.
    used: BTreeSet<String>,
}

/// A call of a subcell, `cell(name())`.
struct Call {
    /// The subcell that calls it, or `None` for the block's own layout.
    caller: Option<String>,
    /// The name that it calls.
    name: String,
    /// The call.
    range: Span,
}

struct Reader<'t> {
    text: &'t str,
    schema: &'t Schema,
    /// Whether to resolve names and type formulas: not for the formatter.
    checking: bool,
    diagnostics: Vec<Diagnostic>,
    typer: Typer<'t>,
    /// The formulas bound at the top of the file, by name: the index of
    /// their binding.
    top: BTreeMap<String, usize>,
    /// The subcells that the file defines, by name: the index of their
    /// `def`.
    defs: BTreeMap<String, usize>,
    /// The index of the binding being read; the number of bindings while the
    /// layout is.
    current: usize,
    /// The top-level formula being read, if one is.
    reading: Option<String>,
    /// The subcell whose `def` is being read, if one is: names in it are
    /// its scope's first.
    local: Option<Local>,
    /// The top-level formulas that something uses, in any scope.
    used: BTreeSet<String>,
    /// Of each top-level formula, the top-level formulas that it names.
    names_of: BTreeMap<String, BTreeSet<String>>,
    /// Each label's definitions in the scope being read: their kinds and
    /// places.
    labels: BTreeMap<String, Vec<(Kind, Span)>>,
    /// The references to labels in the scope being read.
    references: Vec<Reference>,
    /// The names that formulas and `when`s of the scope being read use and
    /// that no formula of it binds.
    unbound: Vec<(String, Span)>,
    /// Every call of a subcell, in the order of the text.
    calls: Vec<Call>,
    /// Whether the block's own layout is being read.
    in_layout: bool,
    /// The top-level formulas that the block's own layout names.
    layout_names: BTreeSet<String>,
    /// Whether the text is a derived source (`read_derived`), whose calls
    /// are of subcells that another file defines.
    derived: bool,
}

impl<'t> Reader<'t> {
    fn new(text: &'t str, schema: &'t Schema, checking: bool) -> Reader<'t> {
        Reader {
            text,
            schema,
            checking,
            diagnostics: Vec::new(),
            typer: Typer::new(schema),
            top: BTreeMap::new(),
            defs: BTreeMap::new(),
            current: 0,
            reading: None,
            local: None,
            used: BTreeSet::new(),
            names_of: BTreeMap::new(),
            labels: BTreeMap::new(),
            references: Vec::new(),
            unbound: Vec::new(),
            calls: Vec::new(),
            in_layout: false,
            layout_names: BTreeSet::new(),
            derived: false,
        }
    }

    fn error(&mut self, range: Span, message: impl Into<String>) {
        self.diagnostics.push(Diagnostic::new(range, message));
    }

    fn fail<T>(&mut self, range: Span, message: impl Into<String>) -> Option<T> {
        self.error(range, message);
        None
    }

    fn read(mut self) -> Result<Document, Vec<Diagnostic>> {
        let (file_comment, comment_end) = file_format::read_file_comment(self.text);
        let parsed = parse_unchecked_source(self.text, PySourceType::Python);
        for token in parsed.tokens().iter() {
            if token.kind() == TokenKind::Comment && token.range().start().to_usize() >= comment_end
            {
                self.error(
                    span(token.range()),
                    "a comment: `#` lines belong at the top of a stick diagram; a note is a `why`, \
                     which stays with its entry, or a docstring, the file's or a subcell's",
                );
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
            match statement {
                Stmt::Assign(assign) => {
                    if let [Py::Name(name)] = assign.targets.as_slice() {
                        self.top.entry(name.id.to_string()).or_insert(index);
                    }
                }
                Stmt::FunctionDef(def) => {
                    self.defs.entry(def.name.id.to_string()).or_insert(index);
                }
                _ => {}
            }
        }
        // The file's note, its docstring, is its first statement.
        let note = match body.first() {
            Some(Stmt::Expr(expression)) if matches!(&*expression.value, Py::StringLiteral(_)) => {
                self.note(&expression.value)
            }
            _ => None,
        };
        let noted = usize::from(body.first().is_some_and(docstring));
        // The top-level formulas first, each of which names those bound
        // above it, then the subcells, which see them all, as a Python
        // function sees every global bound when it is called, and then the
        // layout, which calls them.
        let last = body.iter().rposition(|statement| {
            matches!(statement, Stmt::Expr(e) if matches!(&*e.value, Py::Call(call) if word(call) == Some("layout")))
        });
        let mut formulas = Vec::new();
        let mut layouts = Vec::new();
        let mut defs = Vec::new();
        for (index, statement) in body.iter().enumerate().skip(noted) {
            self.current = index;
            match statement {
                Stmt::Assign(assign) => {
                    if last.is_some_and(|last| index > last) {
                        self.error(
                            span(assign.range),
                            "`=` binds a formula at the top of the file, above the layout",
                        );
                        continue;
                    }
                    self.reading = match assign.targets.as_slice() {
                        [Py::Name(name)] => Some(name.id.to_string()),
                        _ => None,
                    };
                    if let Some(binding) =
                        self.binding(index, &assign.targets, &assign.value, span(assign.range))
                    {
                        formulas.push(binding);
                    }
                    self.reading = None;
                }
                Stmt::FunctionDef(def) => {
                    if self.derived {
                        self.error(
                            span(def.name.range),
                            "a `def` in a derived source, which is one scope printed apart, its \
                             subcells' derived sources apart from it",
                        );
                        continue;
                    }
                    if last.is_some_and(|last| index > last) {
                        self.error(
                            span(def.name.range),
                            "a `def` comes before `layout(...)`, which ends the file",
                        );
                        continue;
                    }
                    defs.push((index, def));
                }
                Stmt::Expr(expression) => match &*expression.value {
                    Py::Call(call) if word(call) == Some("layout") => layouts.push((index, call)),
                    Py::StringLiteral(literal) => self.error(
                        span(literal.range),
                        "a string standing alone: a note is the file's docstring, its first \
                         statement, or a subcell's, its body's first",
                    ),
                    other => self.error(
                        span(other.range()),
                        "a stick diagram is its note, named formulas, `name = formula`, and \
                         subcells, `def name():`, then `layout(...)`, and nothing else",
                    ),
                },
                other => self.error(
                    span(other.range()),
                    "a stick diagram is its note, named formulas, `name = formula`, and \
                     subcells, `def name():`, then `layout(...)`, and nothing else: it has no \
                     other Python statement",
                ),
            }
        }
        let mut subcells = Vec::new();
        for (index, def) in defs {
            if let Some(subcell) = self.subcell(index, def) {
                subcells.push(subcell);
            }
        }
        self.current = body.len();
        let mut layout: Option<Layout> = None;
        for (index, call) in layouts {
            self.current = index;
            if layout.is_some() {
                self.error(span(call.range()), "a file has one `layout(...)`");
                continue;
            }
            self.in_layout = true;
            layout = Some(self.layout(call).unwrap_or_else(|| empty_layout(call)));
            self.in_layout = false;
        }
        let end = Span::new(self.text.len() as u32, self.text.len() as u32);
        let Some(layout) = layout else {
            self.error(end, "the file ends in `layout(...)`, which it lacks");
            return Err(self.sorted());
        };
        if self.checking {
            self.check_calls(&subcells);
            let used = std::mem::take(&mut self.used);
            self.check_names(&formulas, &used, &subcells);
        }
        if self.diagnostics.is_empty() {
            let names = std::mem::take(&mut self.layout_names);
            let globals = self.closure(names);
            let mut document = Document {
                schema: Arc::new(self.schema.clone()),
                file_comment,
                note,
                formulas,
                subcells,
                layout,
                globals,
            };
            crate::canonical::order_joins(&mut document);
            Ok(document)
        } else {
            Err(self.sorted())
        }
    }

    // Notes and subcells.

    /// A note: a docstring, prose as a `why` is.
    fn note(&mut self, expr: &Py) -> Option<Spanned<String>> {
        let note = self.prose_of(expr, "a note")?;
        if self.checking && note.value.trim().is_empty() {
            self.error(
                note.range,
                "a blank note: a docstring says what its diagram, or its subcell, is",
            );
        }
        Some(note)
    }

    /// `def name(): ...`, a subcell: its name, its note, its formulas and
    /// its layout, read in its own scope.
    fn subcell(&mut self, index: usize, def: &StmtFunctionDef) -> Option<Subcell> {
        let name = Spanned {
            value: def.name.id.to_string(),
            range: span(def.name.range),
        };
        let range = span(def.range);
        let mut ok = true;
        if def.is_async {
            self.error(range, "`async def`: a subcell is a `def` of no arguments");
            ok = false;
        }
        for decorator in &def.decorator_list {
            self.error(
                span(decorator.range),
                "a decorator: a subcell is a `def` of no arguments, which nothing wraps",
            );
            ok = false;
        }
        if let Some(type_params) = &def.type_params {
            self.error(
                span(type_params.range),
                "type parameters: a subcell is a `def` of no arguments",
            );
            ok = false;
        }
        if !def.parameters.is_empty() {
            self.error(
                span(def.parameters.range),
                format!(
                    "`{}` takes arguments: a subcell takes none, as its row of cells calls it, \
                     `cell({}())`; it reads the file's top-level formulas and its own",
                    name.value, name.value
                ),
            );
            ok = false;
        }
        if let Some(returns) = &def.returns {
            self.error(
                span(returns.range()),
                "an annotation: a subcell's `def` writes none, as it returns `layout(...)`",
            );
            ok = false;
        }
        if WORDS.contains(&name.value.as_str()) {
            self.error(
                name.range,
                format!(
                    "`{}` is a word of the format: a subcell takes a name of its own",
                    name.value
                ),
            );
            ok = false;
        }
        if self.defs.get(&name.value) != Some(&index) {
            self.error(
                name.range,
                format!(
                    "the subcell `{}` is defined twice: a subcell is defined once",
                    name.value
                ),
            );
            ok = false;
        } else if self.top.contains_key(&name.value) {
            self.error(
                name.range,
                format!(
                    "`{}` is bound as a formula, and subcells share one namespace with the \
                     top-level formulas",
                    name.value
                ),
            );
            ok = false;
        }
        // Its own scope: the top's labels, references and names put by, and
        // a typer that knows every top-level formula, which its own
        // formulas' types shadow.
        let top_typer = self.typer.clone();
        let top_labels = std::mem::take(&mut self.labels);
        let top_references = std::mem::take(&mut self.references);
        let top_unbound = std::mem::take(&mut self.unbound);
        let mut local = Local {
            name: name.value.clone(),
            formulas: BTreeMap::new(),
            current: 0,
            named: Vec::new(),
            used: BTreeSet::new(),
        };
        for (index, statement) in def.body.iter().enumerate() {
            if let Stmt::Assign(assign) = statement
                && let [Py::Name(target)] = assign.targets.as_slice()
            {
                local.formulas.entry(target.id.to_string()).or_insert(index);
            }
        }
        self.local = Some(local);
        let noted = usize::from(def.body.first().is_some_and(docstring));
        let note = match def.body.first() {
            Some(Stmt::Expr(expression)) if noted == 1 => self.note(&expression.value),
            _ => None,
        };
        let mut formulas = Vec::new();
        let mut layout: Option<Layout> = None;
        let shape = "a subcell's body is its note, its formulas, `name = formula`, then `return \
                     layout(...)`, and nothing else";
        for (index, statement) in def.body.iter().enumerate().skip(noted) {
            if let Some(local) = &mut self.local {
                local.current = index;
            }
            if layout.is_some() {
                self.error(
                    span(statement.range()),
                    "a statement after `return layout(...)`, which ends a subcell's body",
                );
                break;
            }
            match statement {
                Stmt::Assign(assign) => {
                    if let Some(binding) =
                        self.binding(index, &assign.targets, &assign.value, span(assign.range))
                    {
                        formulas.push(binding);
                    }
                }
                Stmt::Return(returned) => match returned.value.as_deref() {
                    Some(Py::Call(call)) if word(call) == Some("layout") => {
                        if let Some(local) = &mut self.local {
                            local.current = def.body.len();
                        }
                        layout = Some(self.layout(call).unwrap_or_else(|| empty_layout(call)));
                    }
                    _ => {
                        self.error(
                            span(returned.range),
                            "a subcell returns `layout(...)`, its layout",
                        );
                        layout = Some(Layout {
                            interface: None,
                            frames: Vec::new(),
                            align: None,
                            straps: Vec::new(),
                            statements: Vec::new(),
                            range: span(returned.range),
                        });
                    }
                },
                Stmt::FunctionDef(inner) => self.error(
                    span(inner.name.range),
                    format!(
                        "a `def` inside a `def`: define it at the top level and call it from \
                         `{}`",
                        name.value
                    ),
                ),
                Stmt::Expr(expression) if matches!(&*expression.value, Py::StringLiteral(_)) => {
                    self.error(
                        span(expression.range),
                        "a string standing alone: a subcell's note is its docstring, its body's \
                         first statement",
                    )
                }
                other => self.error(span(other.range()), shape),
            }
        }
        if layout.is_none() {
            self.error(
                name.range,
                format!(
                    "the subcell `{}` ends in `return layout(...)`, which it lacks",
                    name.value
                ),
            );
        }
        let local = self.local.take().expect("the subcell's scope");
        let globals = self.resolve_local(local, &formulas);
        self.typer = top_typer;
        self.labels = top_labels;
        self.references = top_references;
        self.unbound = top_unbound;
        (ok).then_some(Subcell {
            name,
            note,
            formulas,
            layout: layout?,
            globals,
            range,
        })
    }

    /// Resolves each name that the subcell `local` names, as Python does in
    /// a function's scope: its own formula where it binds one, a thing of
    /// its own where it labels one, else a top-level formula; and checks
    /// its scope's names. The top-level formulas that it reads, transitively
    /// and in the order of the file.
    fn resolve_local(&mut self, local: Local, formulas: &[Binding]) -> Vec<String> {
        let Local {
            formulas: own,
            named,
            mut used,
            ..
        } = local;
        let mut direct: BTreeSet<String> = BTreeSet::new();
        for (name, range, at) in named {
            if let Some(&index) = own.get(&name) {
                used.insert(name.clone());
                if self.checking && index >= at {
                    self.error(
                        range,
                        format!(
                            "`{name}` is used above its binding: a formula names formulas bound \
                             above it, and `{name}` is its subcell's own"
                        ),
                    );
                }
            } else if self.labels.contains_key(&name) {
                self.unbound.push((name, range));
            } else if self.top.contains_key(&name) {
                self.used.insert(name.clone());
                direct.insert(name);
            } else if self.defs.contains_key(&name) {
                if self.checking {
                    self.error(range, subcell_named(&name));
                }
            } else {
                self.unbound.push((name, range));
            }
        }
        if self.checking {
            self.check_names(formulas, &used, &[]);
        }
        self.closure(direct)
    }

    /// The top-level formulas `direct`, and those that they name,
    /// transitively, in the order of the file.
    fn closure(&self, direct: BTreeSet<String>) -> Vec<String> {
        let mut globals = direct.clone();
        let mut queue: Vec<String> = direct.into_iter().collect();
        while let Some(name) = queue.pop() {
            for named in self.names_of.get(&name).into_iter().flatten() {
                if globals.insert(named.clone()) {
                    queue.push(named.clone());
                }
            }
        }
        let mut globals: Vec<String> = globals.into_iter().collect();
        globals.sort_by_key(|name| self.top.get(name).copied().unwrap_or(usize::MAX));
        globals
    }

    /// Refuses each call that names no subcell, each subcell called twice or
    /// never, and each cycle of calls, so that the calls are a tree: a call
    /// from a subcell nests it, at a level that the block's
    /// `subcell_depth` bounds, which the build reads (`parts::beyond`).
    ///
    /// A call is looked up as a name is, in Python's function scope: in a
    /// subcell, a name that it binds itself, a formula or a label of its
    /// own, shadows the file's, a subcell's among them, so its call names no
    /// subcell, as the subcell's derived source, which prints its own
    /// formulas at its top, reads it too (`read_derived`).
    fn check_calls(&mut self, subcells: &[Subcell]) {
        let calls = std::mem::take(&mut self.calls);
        let mut called: BTreeMap<&str, Span> = BTreeMap::new();
        for call in &calls {
            let name = call.name.as_str();
            if let Some(caller) = &call.caller
                && let Some(def) = subcells.iter().find(|s| &s.name.value == caller)
                && let Some(own) = own_binding(def, name)
            {
                self.error(
                    call.range,
                    format!(
                        "`{name}()` calls `{name}`, {own} of the subcell `{caller}`'s, which \
                         shadows the file's `{name}` there, as a name of a function's own does in \
                         Python: a row of cells calls a subcell, and the subcell's own `{name}` \
                         is none, so rename it"
                    ),
                );
                continue;
            }
            // A derived source's calls are of subcells defined elsewhere, but
            // for a name that it binds itself, a formula or a label, which
            // the call names, as in the whole file's def that it prints.
            let own = self.top.contains_key(name) || self.labels.contains_key(name);
            if !self.defs.contains_key(name) && !(self.derived && !own) {
                let message = if self.labels.contains_key(name) && !self.top.contains_key(name) {
                    format!(
                        "`{name}()` calls a label: a row of cells calls a subcell, `def \
                         {name}():` at the file's top, and a thing that a label names is no \
                         subcell"
                    )
                } else if self.top.contains_key(name) {
                    format!(
                        "`{name}()` calls a formula: a row of cells calls a subcell, `def \
                         {name}():` at the file's top, and a formula is no subcell"
                    )
                } else {
                    format!(
                        "`{name}()` calls no subcell of the file: a row of cells calls a \
                         subcell, `def {name}():` at the file's top"
                    )
                };
                self.error(call.range, message);
                continue;
            }
            if called.contains_key(name) {
                self.error(
                    call.range,
                    format!(
                        "`{name}()` is called a second time: a subcell is placed exactly once, \
                         by one row of cells"
                    ),
                );
            } else {
                called.insert(name, call.range);
            }
        }
        for subcell in subcells {
            if !called.contains_key(subcell.name.value.as_str()) {
                self.error(
                    subcell.name.range,
                    format!(
                        "the subcell `{0}` is called from nowhere: a row of cells places it, \
                         `cell({0}())`",
                        subcell.name.value
                    ),
                );
            }
        }
        // The cycles among the calls from subcells: a call is on one where
        // its caller and its callee are of one strongly connected component
        // of the calls, which one pass finds, visiting each subcell and each
        // pair of caller and callee once; only then is the cycle's path
        // sought, within the component.
        let names: Vec<String> = self.defs.keys().cloned().collect();
        let index: BTreeMap<&str, usize> = names
            .iter()
            .enumerate()
            .map(|(i, n)| (n.as_str(), i))
            .collect();
        let mut edges: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); names.len()];
        for call in &calls {
            if let (Some(caller), Some(&callee)) = (
                call.caller.as_deref().and_then(|c| index.get(c)),
                index.get(call.name.as_str()),
            ) {
                edges[*caller].insert(callee);
            }
        }
        let component = components(&edges);
        let mut cyclic: BTreeSet<Span> = BTreeSet::new();
        let mut found: Vec<(Span, String)> = Vec::new();
        for call in &calls {
            let (Some(&caller), Some(&callee)) = (
                call.caller.as_deref().and_then(|c| index.get(c)),
                index.get(call.name.as_str()),
            ) else {
                continue;
            };
            if component[caller] != component[callee] || !cyclic.insert(call.range) {
                continue;
            }
            // The shortest way back from the callee to the caller, within
            // their component.
            let mut from: BTreeMap<usize, usize> = BTreeMap::new();
            let mut queue = std::collections::VecDeque::from([callee]);
            let mut seen = BTreeSet::from([callee]);
            while let Some(at) = queue.pop_front() {
                if at == caller {
                    break;
                }
                for &next in &edges[at] {
                    if component[next] == component[caller] && seen.insert(next) {
                        from.insert(next, at);
                        queue.push_back(next);
                    }
                }
            }
            let mut path = vec![caller];
            let mut at = caller;
            while at != callee {
                at = from[&at];
                path.push(at);
            }
            path.push(caller);
            path.reverse();
            let path: Vec<String> = path.iter().map(|&i| format!("`{}`", names[i])).collect();
            found.push((
                call.range,
                format!(
                    "a cycle of calls, {}: a subcell can't place itself",
                    path.join(" → ")
                ),
            ));
        }
        for (range, message) in found {
            self.error(range, message);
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
        let first = match &self.local {
            Some(local) => local.formulas.get(&name.value),
            None => self.top.get(&name.value),
        };
        if first != Some(&index) {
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
            self.typer.bind(&name.value, &node);
            self.diagnostics.extend(self.typer.take_diagnostics());
        }
        Some(Binding {
            name,
            value: node,
            range,
        })
    }

    fn label(&mut self, label: Option<Spanned<String>>, kind: Kind) -> Option<Spanned<String>> {
        if let Some(label) = &label
            && self.checking
        {
            self.labels
                .entry(label.value.clone())
                .or_default()
                .push((kind, label.range));
        }
        label
    }

    fn reference<K: RefKind>(&mut self, expr: &Py, what: &str) -> Option<Ref<K>> {
        match expr {
            Py::Name(name) => Some(self.reference_named(name.id.as_str(), span(name.range))),
            Py::Named(named) => self.fail(
                span(named.range),
                format!("{what} is a reference, a name: `:=` stands only at a definition position"),
            ),
            Py::Call(call) => self.fail(
                span(call.range()),
                format!(
                    "{what} is a reference, a name: a thing is defined where it stands, and \
                     named everywhere else"
                ),
            ),
            other => self.fail(
                span(other.range()),
                format!("{what} is a reference: the name of a {}", K::NAME),
            ),
        }
    }

    fn reference_named<K: RefKind>(&mut self, name: &str, range: Span) -> Ref<K> {
        if self.checking {
            self.references.push(Reference {
                name: name.to_string(),
                range,
                kinds: K::KINDS,
                allowed: K::NAME,
                advice: K::advice,
            });
        }
        Ref::new(name.to_string(), range)
    }

    /// Checks the names of the scope read: its labels against its formulas,
    /// `formulas`, and at the file's top against its subcells, `subcells`,
    /// which share the top's namespace; its references and the names that
    /// no formula of it binds; and its formulas, each of which something
    /// uses (`used`).
    fn check_names(&mut self, formulas: &[Binding], used: &BTreeSet<String>, subcells: &[Subcell]) {
        let formula_names: BTreeSet<&str> =
            formulas.iter().map(|b| b.name.value.as_str()).collect();
        let subcell_names: BTreeSet<&str> =
            subcells.iter().map(|s| s.name.value.as_str()).collect();
        let mut kinds: BTreeMap<String, Kind> = BTreeMap::new();
        let labels = std::mem::take(&mut self.labels);
        for (name, definitions) in &labels {
            let (kind, _) = definitions[0];
            kinds.insert(name.clone(), kind);
            if formula_names.contains(name.as_str()) {
                for (_, range) in definitions {
                    self.error(
                        *range,
                        format!(
                            "`{name}` is bound as a formula, and labels share one namespace \
                             with formulas"
                        ),
                    );
                }
            } else if subcell_names.contains(name.as_str()) {
                for (_, range) in definitions {
                    self.error(
                        *range,
                        format!(
                            "`{name}` is a subcell's name, and the block's labels share one \
                             namespace with its subcells and formulas"
                        ),
                    );
                }
            }
            for (other, range) in &definitions[1..] {
                if *other != kind {
                    self.error(
                        *range,
                        format!(
                            "the label `{name}` is on a {kind} too: a label's definitions are of \
                             one kind"
                        ),
                    );
                }
            }
        }
        let references = std::mem::take(&mut self.references);
        let mut named: BTreeSet<&str> = BTreeSet::new();
        for reference in &references {
            named.insert(reference.name.as_str());
            match kinds.get(&reference.name) {
                Some(kind) if reference.kinds.contains(kind) => {}
                Some(kind) => self.error(
                    reference.range,
                    format!(
                        "`{}` is a {kind}, and this position takes a {}{}",
                        reference.name,
                        reference.allowed,
                        (reference.advice)(*kind).map_or(String::new(), |a| format!(": {a}"))
                    ),
                ),
                None if formula_names.contains(reference.name.as_str()) => self.error(
                    reference.range,
                    format!(
                        "`{}` is a formula, and this position takes a reference to a {}: no \
                         formula yields a thing",
                        reference.name, reference.allowed
                    ),
                ),
                None if self.defs.contains_key(&reference.name) => self.error(
                    reference.range,
                    format!(
                        "`{}` is a subcell, and this position takes a reference to a {}: name \
                         the row of cells that calls it by its label",
                        reference.name, reference.allowed
                    ),
                ),
                None => self.error(
                    reference.range,
                    format!(
                        "`{}` is bound nowhere: no label names a {}",
                        reference.name, reference.allowed
                    ),
                ),
            }
        }
        for (name, range) in std::mem::take(&mut self.unbound) {
            match kinds.get(&name) {
                Some(kind) => self.error(
                    range,
                    format!("`{name}` is a {kind}: a formula names formulas, and no formula yields a thing"),
                ),
                None => self.error(range, format!("`{name}` is bound nowhere")),
            }
        }
        for binding in formulas {
            if !used.contains(&binding.name.value) {
                self.error(
                    binding.name.range,
                    format!("the formula `{}` is used nowhere", binding.name.value),
                );
            }
        }
        for (name, definitions) in &labels {
            for (kind, range) in definitions {
                if kind.labelled_where_named() && !named.contains(name.as_str()) {
                    self.error(
                        *range,
                        format!(
                            "nothing names `{name}`: a {kind} is labelled only where a statement \
                             names it"
                        ),
                    );
                }
            }
        }
    }

    // Formulas.

    /// A formula at a position of type `T`, `what`.
    fn formula<T: FormulaType>(&mut self, expr: &Py, what: &str) -> Option<Formula<T>> {
        let node = self.node(expr)?;
        if self.checking {
            self.typer.position::<T>(&node, what);
        }
        self.diagnostics.extend(self.typer.take_diagnostics());
        Some(Formula::new(node))
    }

    /// The formula that `expr` writes, as the crate `formulas` reads one.
    fn node(&mut self, expr: &Py) -> Option<Node> {
        formulas::read::node(self, expr)
    }

    // Literals.

    /// A string literal at `what`, not triple-quoted, which is a block of
    /// prose, a `why`'s alone (`prose`).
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
                self.fail(
                    span(literal.range),
                    format!(
                        "{what} is a string literal, `\"...\"`: {}, which only a `why` is",
                        prose_blocks::IS
                    ),
                )
            }
            Py::StringLiteral(literal) => {
                let value = literal.value.to_str();
                // Ruff decodes an escape of a lone surrogate, which a Rust
                // string can't hold, as U+FFFD without an error.
                let written =
                    &self.text[literal.range.start().to_usize()..literal.range.end().to_usize()];
                if surrogate_escape(written) {
                    return self.fail(
                        span(literal.range),
                        "an escape of a lone surrogate, `\\ud800` to `\\udfff`, which a string \
                         can't hold",
                    );
                }
                Some(Spanned {
                    value: value.to_string(),
                    range: span(literal.range),
                })
            }
            other => self.fail(
                span(other.range()),
                format!("{what} is a string literal, `\"...\"`"),
            ),
        }
    }

    /// The name in a reference of `kind`, `net("tail")`, at `what`: a thing
    /// of the drawing's own scope. Its place is the whole reference's.
    fn named(&mut self, expr: &Py, what: &str, kind: Circuit) -> Option<Spanned<String>> {
        let wanted = Wanted {
            what,
            kinds: &[kind],
            reach: Reach::Local,
        };
        let written = formulas::reference::reference(self, expr, wanted, self.checking)?;
        Some(Spanned {
            value: written.name.value,
            range: written.range,
        })
    }

    /// What an entry of an interface names, the first argument of `word`: in
    /// the block's own layout a port that its schematic declares, and in a
    /// subcell, which has no ports, a net that leaves it ([`Crossing`]). A
    /// derived source is either's, and holds what its diagram's text wrote,
    /// and the shape alone of a text is read of either.
    fn crossing(&mut self, expr: &Py, word: &str) -> Option<(Crossing, Spanned<String>)> {
        let what = format!("`{word}`'s `port`");
        let written = match expr {
            Py::Call(call) => self::word(call),
            _ => None,
        };
        let here = if self.local.is_some() {
            Crossing::Net
        } else {
            Crossing::Port
        };
        let of = match written {
            Some("port") => Crossing::Port,
            Some("net") => Crossing::Net,
            _ => here,
        };
        let name = self.named(expr, &what, of.kind())?;
        if of != here && self.checking && !self.derived {
            let why = match here {
                Crossing::Net => format!(
                    "a subcell has no ports: name the net that leaves it, `{}`",
                    here.written(&name.value)
                ),
                Crossing::Port => format!(
                    "the block's own layout names a port that its schematic declares, `{}`",
                    here.written(if name.value.contains('.') {
                        "inp"
                    } else {
                        &name.value
                    })
                ),
            };
            return self.fail(
                name.range,
                format!("{what} is `{}`: {why}", of.written(&name.value)),
            );
        }
        Some((of, name))
    }

    /// A connection of a part, `port("X1.vdd")` or `term("R1.a")`, one of
    /// `kinds`, at `what`: its name at the reference, its kind, its part's
    /// name, `X1`, and its own there, `vdd`. The document holds the two
    /// apart, so a name without them is refused even where only the text's
    /// shape is read.
    fn connection(
        &mut self,
        expr: &Py,
        what: &str,
        kinds: &[Circuit],
    ) -> Option<(Spanned<String>, Circuit, String, String)> {
        let wanted = Wanted {
            what,
            kinds,
            reach: Reach::Local,
        };
        let written = formulas::reference::reference(self, expr, wanted, self.checking)?;
        let named = Spanned {
            value: written.name.value,
            range: written.range,
        };
        let Some((part, own)) = named.value.rsplit_once('.') else {
            let why = written.kind.check(&named.value, Reach::Local).err()?;
            return self.fail(named.range, why);
        };
        let (part, own) = (part.to_string(), own.to_string());
        Some((named, written.kind, part, own))
    }

    /// A `why`, prose: a string literal, as `string` reads it, or a block,
    /// `"""..."""`, read as its words (ledare/file_format/prose), which holds no
    /// `\` and isn't raw (stick_format.md, "Formatting").
    fn prose(&mut self, expr: &Py) -> Option<Spanned<String>> {
        self.prose_of(expr, "`why`")
    }

    /// Prose at `what`, a `why` or a note, read as [`prose`](Reader::prose)
    /// reads a `why`.
    fn prose_of(&mut self, expr: &Py, what: &str) -> Option<Spanned<String>> {
        let Py::StringLiteral(literal) = expr else {
            return self.string(expr, what);
        };
        let part = literal.value.iter().next().expect("a string has a part");
        if literal.value.is_implicit_concatenated() || !part.flags.is_triple_quoted() {
            return self.string(expr, what);
        }
        if part.flags.prefix().is_raw() {
            return self.fail(
                span(literal.range),
                format!(
                    "{what} is prose, which r\"\"\"...\"\"\" doesn't write: write \"\"\"...\"\"\", \
                     which {}, or \"...\", whose whitespace is exact",
                    prose_blocks::IS
                ),
            );
        }
        let start = part.range.start().to_usize() + part.flags.opener_len().to_usize();
        let end = part.range.end().to_usize() - part.flags.quote_len().to_usize();
        let written = &self.text[start..end];
        if let Some(slash) = written.find('\\') {
            let at = (start + slash) as u32;
            return self.fail(
                Span::new(at, at + 1),
                format!(
                    "a block of prose holds no `\\`, which a string reads as an escape: write \
                     {what} as \"...\", whose escapes are exact"
                ),
            );
        }
        Some(Spanned {
            value: prose_blocks::read(written),
            range: span(literal.range),
        })
    }

    fn entry(&mut self, args: &Args) -> Entry {
        let why = args.why.and_then(|why| self.prose(why));
        if self.checking
            && let Some(why) = &why
            && why.value.trim().is_empty()
        {
            self.error(
                why.range,
                "a blank `why`: a `why` says why, which a reader of the diagram, or of the \
                 sign-off table, reads",
            );
        }
        let when = args.when.and_then(|when| self.when(when));
        Entry { why, when }
    }

    /// An entry's `when`, as the crate `formulas` reads one, its switches
    /// typed where the reader checks.
    fn when(&mut self, expr: &Py) -> Option<When> {
        formulas::read::when(self, expr)
    }

    // Calls.

    /// The call `word(...)` at a definition position that takes `allowed`,
    /// and its label: or the diagnostic of why it isn't one.
    fn definition<'e>(
        &mut self,
        expr: &'e Py,
        allowed: &[&str],
        position: &str,
    ) -> Option<(Option<Spanned<String>>, &'e ExprCall, &'static str)> {
        let (label, value) = match expr {
            Py::Named(named) => {
                let Py::Name(target) = &*named.target else {
                    return self.fail(span(named.target.range()), "`:=` labels with a name");
                };
                (
                    Some(Spanned {
                        value: target.id.to_string(),
                        range: span(target.range),
                    }),
                    &*named.value,
                )
            }
            other => (None, other),
        };
        let call = match value {
            Py::Call(call) => call,
            Py::Name(name) if label.is_some() => {
                return self.fail(
                    span(name.range),
                    format!(
                        "`:=` labels a thing where a call of its word defines it, and `{}` is a \
                         name of a thing defined elsewhere",
                        name.id
                    ),
                );
            }
            Py::Name(name) if label.is_none() => {
                return self.fail(
                    span(name.range),
                    format!(
                        "a bare name at a definition position: {position} takes {}, and `{}` \
                         would be a thing defined elsewhere",
                        list_words(allowed),
                        name.id
                    ),
                );
            }
            other => {
                return self.fail(
                    span(other.range()),
                    format!("{position} takes {}", list_words(allowed)),
                );
            }
        };
        let Some(name) = word(call) else {
            return self.fail(span(call.func.range()), "a word is a name, as `row(...)`");
        };
        let Some(known) = WORDS.iter().copied().find(|w| *w == name) else {
            return self.fail(span(call.func.range()), format!("unknown word `{name}`"));
        };
        if !allowed.contains(&known) {
            return self.fail(
                span(call.range()),
                format!(
                    "`{name}(...)` can't stand here: {position} takes {}",
                    list_words(allowed)
                ),
            );
        }
        Some((label, call, known))
    }

    /// Binds `call`'s arguments to `word`'s signature.
    fn bind<'e>(&mut self, call: &'e ExprCall, word: &'static str, sig: &Sig) -> Option<Args<'e>> {
        let range = span(call.range());
        let mut ok = true;
        let mut args = Args {
            word,
            range,
            positional: Vec::new(),
            rest: Vec::new(),
            keywords: BTreeMap::new(),
            why: None,
            when: None,
        };
        for arg in &call.arguments.args {
            if let Py::Starred(starred) = arg {
                self.error(span(starred.range), "`*` is outside the format");
                ok = false;
            } else if args.positional.len() < sig.positional.len() {
                args.positional.push(arg);
            } else if sig.rest.is_some() {
                args.rest.push(arg);
            } else {
                let hint = match word {
                    // A layout script's are given a net.
                    "contacts" | "gate" => ": its net is that of its wire, rail or strap",
                    "pin" => ": the pin's name is its `key = `",
                    _ => "",
                };
                self.error(
                    span(arg.range()),
                    format!(
                        "`{word}` takes {} positional argument{}{hint}",
                        sig.positional.len(),
                        if sig.positional.len() == 1 { "" } else { "s" }
                    ),
                );
                ok = false;
            }
        }
        let mut seen: BTreeSet<String> = BTreeSet::new();
        for keyword in &call.arguments.keywords {
            let Some(name) = &keyword.arg else {
                self.error(span(keyword.range), "`**` is outside the format");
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
            if let Some((known, _)) = sig.keywords.iter().find(|(k, _)| *k == name) {
                args.keywords.insert(known, &keyword.value);
            } else if sig.entry && name == "why" {
                args.why = Some(&keyword.value);
            } else if sig.entry && name == "when" {
                args.when = Some(&keyword.value);
            } else if sig.positional.contains(&name) || sig.rest == Some(name) {
                self.error(
                    at,
                    format!("`{word}`'s `{name}` is positional: write it without `{name} = `"),
                );
                ok = false;
            } else if name == "head_cuts" {
                self.error(
                    at,
                    format!(
                        "unknown keyword: `{word}` has no `head_cuts`, which states the cuts of \
                         the heads that a `gate` join lands on, so only a `gate` join takes it"
                    ),
                );
                ok = false;
            } else {
                self.error(at, format!("unknown keyword: `{word}` has no `{name}`"));
                ok = false;
            }
        }
        if args.positional.len() < sig.required {
            self.error(
                range,
                format!(
                    "`{word}` takes its `{}`, which is left out",
                    sig.positional[args.positional.len()]
                ),
            );
            ok = false;
        }
        for (name, required) in sig.keywords {
            if *required && !args.keywords.contains_key(name) {
                let message = match (word, *name) {
                    ("resistors", "tap") => {
                        "`resistors` takes `tap = `, which is left out: write `tap = \"down\"` \
                         (tap below) or `tap = \"up\"` (tap above)"
                            .to_string()
                    }
                    _ => format!("`{word}` takes `{name} = `, which is left out"),
                };
                self.error(range, message);
                ok = false;
            }
        }
        ok.then_some(args)
    }

    /// The entries of a literal list at `what`.
    fn entries<'e>(&mut self, expr: &'e Py, what: &str) -> Option<&'e [Py]> {
        match expr {
            Py::List(list) => Some(&list.elts),
            other => self.fail(
                span(other.range()),
                format!("{what} is a literal list, `[...]`: an entry comes and goes with `when`"),
            ),
        }
    }

    fn each<T>(
        &mut self,
        expr: Option<&Py>,
        what: &str,
        mut read: impl FnMut(&mut Self, &Py) -> Option<T>,
    ) -> Vec<T> {
        let Some(expr) = expr else {
            return Vec::new();
        };
        let Some(elements) = self.entries(expr, what) else {
            return Vec::new();
        };
        elements
            .iter()
            .filter_map(|element| read(self, element))
            .collect()
    }

    fn optional<T: FormulaType>(&mut self, args: &Args, keyword: &str) -> Option<Formula<T>> {
        let expr = args.keyword(keyword)?;
        let what = format!("`{}`'s `{keyword}`", args.word);
        self.formula(expr, &what)
    }

    fn net(&mut self, expr: &Py, word: &str) -> Spanned<String> {
        self.named(expr, &format!("the net of `{word}`"), Circuit::Net)
            .unwrap_or(Spanned {
                value: String::new(),
                range: span(expr.range()),
            })
    }

    // The layout.

    fn layout(&mut self, call: &ExprCall) -> Option<Layout> {
        const SIG: Sig = sig(
            &[],
            None,
            &[
                ("interface", false),
                ("frames", true),
                ("align", false),
                ("straps", false),
                ("statements", false),
            ],
            false,
        );
        let args = self.bind(call, "layout", &SIG)?;
        let interface = match args.keyword("interface") {
            Some(expr) => Some(self.interface(expr)?),
            None => None,
        };
        let frames = self.each(args.keyword("frames"), "`frames`", |r, e| r.frame(e));
        let align = self.optional(&args, "align");
        let straps = self.each(args.keyword("straps"), "`straps`", |r, e| r.strap(e));
        let statements = self.each(args.keyword("statements"), "`statements`", |r, e| {
            r.statement(e)
        });
        if self.checking {
            self.split_lists(&statements);
        }
        Some(Layout {
            interface,
            frames,
            align,
            straps,
            statements,
            range: args.range,
        })
    }

    fn interface(&mut self, expr: &Py) -> Option<Interface> {
        const SIG: Sig = sig(
            &[],
            None,
            &[
                ("exports", true),
                ("landmarks", false),
                ("guarantees", false),
                ("requires_from_parent", false),
            ],
            false,
        );
        let (label, call, _) = self.definition(expr, &["interface"], "`layout`'s `interface`")?;
        self.unlabelled(&label, "interface");
        let args = self.bind(call, "interface", &SIG)?;
        let ports = self.each(
            args.keyword("exports"),
            "`interface`'s `exports`",
            |r, e| r.port_entry(e),
        );
        let (landmarks, landmarks_range) = match args.keyword("landmarks") {
            Some(dict_expr) => {
                let (entries, range) =
                    self.literal_id_dict(dict_expr, "`interface`'s `landmarks`", false, |r, v| {
                        r.line_expr(v, "a landmark definition")
                    })?;
                (entries, Some(range))
            }
            None => (Vec::new(), None),
        };
        let guarantees = self.each(
            args.keyword("guarantees"),
            "`interface`'s `guarantees`",
            |r, e| r.guarantee_decl(e),
        );
        let requires_from_parent = self.each(
            args.keyword("requires_from_parent"),
            "`interface`'s `requires_from_parent`",
            |r, e| r.connect_decl(e),
        );
        Some(Interface {
            ports,
            landmarks,
            landmarks_range,
            guarantees,
            requires_from_parent,
            range: args.range,
        })
    }

    /// Reads a literal dictionary with unique non-empty identifier keys before
    /// reading any value; rejects `**` unpacking.
    fn literal_id_dict<T>(
        &mut self,
        expr: &Py,
        what: &str,
        require_non_empty: bool,
        mut read_value: impl FnMut(&mut Self, &Py) -> Option<T>,
    ) -> Option<LiteralIdDict<T>> {
        let Py::Dict(dict) = expr else {
            return self.fail(
                span(expr.range()),
                format!("{what} must be a literal dict `{{\"name\": ...}}`"),
            );
        };
        let range = span(dict.range);
        if require_non_empty && dict.items.is_empty() {
            return self.fail(range, format!("{what} must not be empty"));
        }
        // Validate every key (non-unpacking, string literal, non-empty
        // identifier, unique within dict) before evaluating any value.
        let mut keys: Vec<(Spanned<String>, &Py)> = Vec::with_capacity(dict.items.len());
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut key_failed = false;
        for item in &dict.items {
            let Some(key_expr) = &item.key else {
                self.error(
                    span(item.value.range()),
                    format!("`**` unpacking is not allowed in {what}"),
                );
                key_failed = true;
                continue;
            };
            let Some(key) = self.string(key_expr, &format!("a key in {what}")) else {
                key_failed = true;
                continue;
            };
            if key.value.is_empty() || !file_format::is_identifier(&key.value) {
                self.error(
                    key.range,
                    format!(
                        "{what} key {:?} is not a valid identifier: keys must be non-empty \
                         identifiers",
                        key.value
                    ),
                );
                key_failed = true;
                continue;
            }
            if !seen.insert(key.value.clone()) {
                self.error(
                    key.range,
                    format!("{what} defines key {:?} more than once", key.value),
                );
                key_failed = true;
                continue;
            }
            keys.push((key, &item.value));
        }
        if key_failed {
            return None;
        }
        let mut out = Vec::with_capacity(keys.len());
        let mut val_failed = false;
        for (key, value_expr) in keys {
            match read_value(self, value_expr) {
                Some(v) => out.push((key, v)),
                None => val_failed = true,
            }
        }
        if val_failed {
            return None;
        }
        Some((out, range))
    }

    fn id_string_list(
        &mut self,
        expr: &Py,
        what: &str,
        require_non_empty: bool,
    ) -> Option<(Vec<Spanned<String>>, Span)> {
        let Py::List(list) = expr else {
            return self.fail(
                span(expr.range()),
                format!("{what} must be a list of pin key strings"),
            );
        };
        let range = span(list.range);
        if require_non_empty && list.elts.is_empty() {
            return self.fail(range, format!("{what} must not be empty"));
        }
        let mut out = Vec::with_capacity(list.elts.len());
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut failed = false;
        for elt in &list.elts {
            let Some(s) = self.string(elt, &format!("an entry of {what}")) else {
                failed = true;
                continue;
            };
            if s.value.is_empty() || !file_format::is_identifier(&s.value) {
                self.error(
                    s.range,
                    format!("{what} entry {:?} is not a valid pin identifier", s.value),
                );
                failed = true;
                continue;
            }
            if !seen.insert(s.value.clone()) {
                self.error(
                    s.range,
                    format!("{what} names {:?} twice: name each pin once", s.value),
                );
                failed = true;
                continue;
            }
            out.push(s);
        }
        if failed {
            return None;
        }
        Some((out, range))
    }

    fn port_entry(&mut self, expr: &Py) -> Option<PortEntry> {
        let (label, call, word) = self.definition(
            expr,
            &["expose", "forward", "forward_group"],
            "`interface`'s `exports`",
        )?;
        self.unlabelled(&label, word);
        match word {
            "expose" => self.port_decl_call(call).map(PortEntry::Port),
            "forward" => self.forward_decl_call(call).map(PortEntry::Forward),
            "forward_group" => self
                .forward_group_decl_call(call)
                .map(PortEntry::ForwardGroup),
            _ => None,
        }
    }

    fn port_decl_call(&mut self, call: &ExprCall) -> Option<PortDecl> {
        const SIG: Sig = Sig {
            required: 1,
            ..sig(
                &["port", "access"],
                None,
                &[("pins", false), ("optional_pins", false)],
                true,
            )
        };
        let args = self.bind(call, "expose", &SIG)?;
        let (of, name) = self.crossing(args.positional[0], "expose")?;
        let access_arg = args.positional.get(1).copied();
        let pins_arg = args.keyword("pins");
        let optional_arg = args.keyword("optional_pins");
        let body = match (access_arg, pins_arg) {
            (Some(_), Some(_)) => {
                return self.fail(
                    args.range,
                    "`expose` takes either a positional `access` or `pins = {...}`, not both",
                );
            }
            (None, None) => {
                return self.fail(
                    args.range,
                    "`expose` requires either a positional `access` or `pins = {...}`",
                );
            }
            (Some(access_expr), None) => {
                if let Some(opt) = optional_arg {
                    return self.fail(
                        span(opt.range()),
                        "`optional_pins` can only be given on an `expose` using `pins = {...}`",
                    );
                }
                PortBody::Single(self.access_expr(access_expr, "`expose`'s `access`")?)
            }
            (None, Some(pins_expr)) => {
                let (pins, pins_range) =
                    self.literal_id_dict(pins_expr, "`expose`'s `pins`", true, |r, v| {
                        r.access_expr(v, "a pin in `expose`'s `pins`")
                    })?;
                let (optional_pins, optional_range) = match optional_arg {
                    Some(opt) => {
                        let (list, range) =
                            self.id_string_list(opt, "`expose`'s `optional_pins`", false)?;
                        (list, Some(range))
                    }
                    None => (Vec::new(), None),
                };
                PortBody::Pins {
                    pins,
                    pins_range,
                    optional_pins,
                    optional_range,
                }
            }
        };
        let entry = self.entry(&args);
        Some(PortDecl {
            of,
            name,
            body,
            entry,
            range: args.range,
        })
    }

    fn forward_decl_call(&mut self, call: &ExprCall) -> Option<ForwardDecl> {
        const SIG: Sig = sig(&["port"], None, &[], true);
        let args = self.bind(call, "forward", &SIG)?;
        let (pin, _, instance, child_port) = self.connection(
            args.positional[0],
            "`forward`'s `port`",
            &[Circuit::PartPort],
        )?;
        let entry = self.entry(&args);
        Some(ForwardDecl {
            pin,
            instance,
            child_port,
            entry,
            range: args.range,
        })
    }

    fn forward_group_decl_call(&mut self, call: &ExprCall) -> Option<ForwardGroupDecl> {
        const SIG: Sig = sig(&["instance", "group"], None, &[("without", false)], true);
        let args = self.bind(call, "forward_group", &SIG)?;
        let instance = self.named(
            args.positional[0],
            "`forward_group`'s `instance`",
            Circuit::Part,
        )?;
        let group = self.string(args.positional[1], "`forward_group`'s `group`")?;
        if group.value.is_empty() {
            return self.fail(
                group.range,
                "`forward_group`'s `group` must be a non-empty group name",
            );
        }
        let (without, without_range) = match args.keyword("without") {
            Some(expr) => {
                let (list, range) = self.port_name_list(expr, "`forward_group`'s `without`")?;
                (list, Some(range))
            }
            None => (Vec::new(), None),
        };
        let entry = self.entry(&args);
        Some(ForwardGroupDecl {
            instance,
            group,
            without,
            without_range,
            entry,
            range: args.range,
        })
    }

    fn port_name_list(&mut self, expr: &Py, what: &str) -> Option<(Vec<Spanned<String>>, Span)> {
        let Py::List(list) = expr else {
            return self.fail(
                span(expr.range()),
                format!("{what} must be a list of child port name strings"),
            );
        };
        let range = span(list.range);
        let mut out = Vec::with_capacity(list.elts.len());
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut failed = false;
        for elt in &list.elts {
            let Some(s) = self.string(elt, &format!("an entry of {what}")) else {
                failed = true;
                continue;
            };
            if s.value.is_empty() {
                self.error(s.range, format!("{what} entries must be non-empty strings"));
                failed = true;
                continue;
            }
            if !seen.insert(s.value.clone()) {
                self.error(
                    s.range,
                    format!(
                        "{what} names {:?} twice: name each excluded port once",
                        s.value
                    ),
                );
                failed = true;
                continue;
            }
            out.push(s);
        }
        if failed {
            return None;
        }
        Some((out, range))
    }

    fn pin_call(&mut self, call: &ExprCall, what: &str, require_key: bool) -> Option<PinEntry> {
        const KEYED: Sig = sig(&["port"], None, &[("key", true)], false);
        const SIG: Sig = sig(&["port"], None, &[("key", false)], false);
        if let Some(Py::StringLiteral(name)) = call.arguments.args.first() {
            return self.fail(span(call.range()), pin_of_name(name.value.to_str()));
        }
        let args = self.bind(call, "pin", if require_key { &KEYED } else { &SIG })?;
        let what_port = format!("`pin`'s `port` in {what}");
        let (_, kind, device, terminal) =
            self.connection(args.positional[0], &what_port, &[Circuit::PartPort])?;
        let pin_key = match args.keyword("key") {
            Some(key_expr) => Some(self.pin_key(key_expr, &format!("`pin`'s `key` in {what}"))?),
            None => None,
        };
        Some(PinEntry {
            device,
            terminal,
            kind,
            pin_key,
            range: args.range,
        })
    }

    /// The key of a pin, `what` of a call: a string that is an identifier.
    fn pin_key(&mut self, expr: &Py, what: &str) -> Option<Spanned<String>> {
        let key = self.string(expr, what)?;
        if key.value.is_empty() || !file_format::is_identifier(&key.value) {
            return self.fail(
                key.range,
                format!("{what}: {:?} is not a valid identifier", key.value),
            );
        }
        Some(key)
    }

    fn access_expr(&mut self, expr: &Py, what: &str) -> Option<AccessExpr> {
        if let Py::Name(name) = expr {
            return Some(AccessExpr::Run(
                self.reference_named(name.id.as_str(), span(name.range)),
            ));
        }
        let Py::Call(call) = expr else {
            return self.fail(
                span(expr.range()),
                format!(
                    "{what} must be a conductor label, `edge_part(...)`, `run_at_end(...)`, \
                     `between_joins(...)`, `pin(...)`, `contact_set(...)`, or `union(...)`"
                ),
            );
        };
        match word(call) {
            Some("edge_part") => {
                const SIG: Sig = sig(&["run", "edge"], None, &[], false);
                let args = self.bind(call, "edge_part", &SIG)?;
                let run = self.reference(args.positional[0], "`edge_part`'s `run`")?;
                let edge = self.formula(args.positional[1], "`edge_part`'s `edge`")?;
                Some(AccessExpr::EdgePart {
                    run,
                    edge,
                    range: args.range,
                })
            }
            Some("run_at_end") => {
                const SIG: Sig = sig(&["run", "edge"], None, &[], false);
                let args = self.bind(call, "run_at_end", &SIG)?;
                let run = self.reference(args.positional[0], "`run_at_end`'s `run`")?;
                let edge = self.formula(args.positional[1], "`run_at_end`'s `edge`")?;
                Some(AccessExpr::RunAtEnd {
                    run,
                    edge,
                    range: args.range,
                })
            }
            Some("between_joins") => {
                const SIG: Sig = sig(&["run", "first", "last"], None, &[], false);
                let args = self.bind(call, "between_joins", &SIG)?;
                let run = self.reference(args.positional[0], "`between_joins`'s `run`")?;
                let first = self.join_endpoint(args.positional[1], "`between_joins`'s `first`")?;
                let last = self.join_endpoint(args.positional[2], "`between_joins`'s `last`")?;
                Some(AccessExpr::BetweenJoins {
                    run,
                    first: Box::new(first),
                    last: Box::new(last),
                    range: args.range,
                })
            }
            Some("pin") => {
                let pin = self.pin_call(call, what, false)?;
                Some(AccessExpr::Pin {
                    range: pin.range,
                    pin,
                })
            }
            Some("contact_set" | "inner" | "outer") => {
                Some(AccessExpr::ContactSet(self.contact_set(expr, what)?))
            }
            Some("union") => {
                const SIG: Sig = sig(&["first", "second"], Some("more"), &[], false);
                let args = self.bind(call, "union", &SIG)?;
                let mut items = Vec::with_capacity(2 + args.rest.len());
                items.push(self.access_expr(args.positional[0], "`union`'s first operand")?);
                items.push(self.access_expr(args.positional[1], "`union`'s second operand")?);
                for extra in &args.rest {
                    items.push(self.access_expr(extra, "an operand of `union`")?);
                }
                Some(AccessExpr::Union {
                    items,
                    range: args.range,
                })
            }
            _ => self.fail(
                span(call.range()),
                format!(
                    "{what} must be a conductor label, `edge_part(...)`, `run_at_end(...)`, \
                     `between_joins(...)`, `pin(...)`, `contact_set(...)`, or `union(...)`"
                ),
            ),
        }
    }

    /// Reads an endpoint reference in `between_joins(run, first, last)`,
    /// rejecting construction options such as `cuts`, `head_cuts`, or
    /// `no_end_pads`.
    fn join_endpoint(&mut self, expr: &Py, what: &str) -> Option<JoinEndpoint> {
        if let Py::Name(name) = expr {
            return Some(JoinEndpoint::Label(
                self.reference_named(name.id.as_str(), span(name.range)),
            ));
        }
        let Py::Call(call) = expr else {
            return self.fail(
                span(expr.range()),
                format!(
                    "{what} must be a column/track/rail/via/join label, `contacts(...)`, \
                     `gate(...)`, or `contact_set(...)`"
                ),
            );
        };
        match word(call) {
            Some("contact_set") => {
                // Ensure no construction options like `cuts` / `no_end_pads` are passed.
                Some(JoinEndpoint::ContactSet(self.contact_set(expr, what)?))
            }
            Some("contacts") => {
                const SIG: Sig = sig(
                    &["of"],
                    None,
                    &[("only", false), ("without", false), ("key", false)],
                    false,
                );
                let args = self.selection(call, "contacts", &SIG, what)?;
                let of =
                    self.contacts_of(args.positional[0], &format!("`contacts`' `of` in {what}"))?;
                let pins = self.pin_filter(&args, "`contacts`")?;
                Some(JoinEndpoint::Contacts {
                    of,
                    parts: Vec::new(),
                    pins,
                    range: args.range,
                })
            }
            Some("gate") => {
                const SIG: Sig = sig(&["of"], None, &[], false);
                let args = self.selection(call, "gate", &SIG, what)?;
                let of = self.of(args.positional[0], &format!("`gate`'s `of` in {what}"))?;
                Some(JoinEndpoint::Gate {
                    of,
                    parts: Vec::new(),
                    range: args.range,
                })
            }
            Some("inner" | "outer") => {
                // Whether the innermost call selects the run's own joins,
                // `contacts(...)` or `gate(...)`, or is a `contact_set(...)`.
                let mut cur = expr;
                while let Py::Call(c) = cur
                    && matches!(word(c), Some("inner" | "outer"))
                {
                    let Some(first_arg) = c.arguments.args.first() else {
                        break;
                    };
                    cur = first_arg;
                }
                if !matches!(cur, Py::Call(c) if matches!(word(c), Some("contacts" | "gate"))) {
                    return Some(JoinEndpoint::ContactSet(self.contact_set(expr, what)?));
                }
                let end = if word(call) == Some("inner") {
                    PartEnd::Inner
                } else {
                    PartEnd::Outer
                };
                const SIG: Sig = Sig {
                    required: 1,
                    ..sig(&["set", "n"], None, &[], false)
                };
                let w = end.word();
                let args = self.bind(call, w, &SIG)?;
                let n = match args.positional.get(1) {
                    Some(n) => Some(self.formula(n, &format!("`{w}`'s `n`"))?),
                    None => None,
                };
                let mut endpoint =
                    self.join_endpoint(args.positional[0], &format!("`{w}`'s `set`"))?;
                if let JoinEndpoint::Contacts {
                    pins: Some(filter), ..
                } = &endpoint
                {
                    return self.fail(
                        filter.range,
                        format!(
                            "`{w}` can't wrap `contacts` with `{}`: choose pins by \
                             `inner`/`outer` or by `only`/`without`, not both",
                            filter.kind.word()
                        ),
                    );
                }
                let (half, parts, range) = match &mut endpoint {
                    JoinEndpoint::Contacts {
                        of, parts, range, ..
                    } => (matches!(of, ContactsOf::Half(_)), parts, range),
                    JoinEndpoint::Gate { of, parts, range } => {
                        (matches!(of, Of::Half(_)), parts, range)
                    }
                    _ => unreachable!("the innermost call selects joins"),
                };
                if parts.is_empty() && !half {
                    return self.fail(
                        args.range,
                        format!(
                            "`{w}` takes a part of a half's contacts or gate straps, \
                             `contacts(left(row))` or `gate(right(row))`"
                        ),
                    );
                }
                parts.push(Part {
                    end,
                    n,
                    range: args.range,
                });
                *range = args.range;
                Some(endpoint)
            }
            _ => self.fail(
                span(call.range()),
                format!(
                    "{what} must be a column/track/rail/via/join label, `contacts(...)`, \
                     `gate(...)`, or `contact_set(...)`"
                ),
            ),
        }
    }

    /// The arguments of `contacts(...)` or `gate(...)` that selects joins of
    /// the run in `what`; one that asks for something of the joins is refused.
    fn selection<'e>(
        &mut self,
        call: &'e ExprCall,
        word: &'static str,
        signature: &Sig,
        what: &str,
    ) -> Option<Args<'e>> {
        let asked = call.arguments.keywords.iter().find_map(|k| {
            let name = k.arg.as_ref()?;
            let name = name.as_str();
            ["cuts", "head_cuts", "continues"]
                .into_iter()
                .find(|asked| *asked == name)
                .map(|asked| (asked, k.range()))
        });
        if let Some((asked, range)) = asked {
            return self.fail(
                span(range),
                format!(
                    "`{asked}` on `{word}` in {what}, which selects joins that the run has: \
                     state it on the run's own join"
                ),
            );
        }
        self.bind(call, word, signature)
    }

    fn midline_source(&mut self, expr: &Py, what: &str) -> Option<MidlineSource> {
        if let Py::Name(name) = expr {
            return Some(MidlineSource::Conductor(
                self.reference_named(name.id.as_str(), span(name.range)),
            ));
        }
        let Py::Call(call) = expr else {
            return self.fail(
                span(expr.range()),
                format!(
                    "{what} must be a conductor label, `pin(...)`, or `contact_set(...)` (nested \
                     midlines and bare strings are not allowed)"
                ),
            );
        };
        match word(call) {
            Some("pin") => {
                let pin = self.pin_call(call, what, false)?;
                Some(MidlineSource::Pin {
                    range: pin.range,
                    pin,
                })
            }
            Some("contact_set" | "inner" | "outer") => {
                Some(MidlineSource::ContactSet(self.contact_set(expr, what)?))
            }
            Some("midline") => self.fail(
                span(call.range()),
                "nested `midline(...)` is not allowed: pass conductors directly",
            ),
            _ => self.fail(
                span(call.range()),
                format!("{what} must be a conductor label, `pin(...)`, or `contact_set(...)`"),
            ),
        }
    }

    fn line_expr(&mut self, expr: &Py, what: &str) -> Option<LineExpr> {
        let Py::Call(call) = expr else {
            return self.fail(
                span(expr.range()),
                format!(
                    "{what} must be a line expression: `axis(...)`, `midline(...)`, \
                     `landmark(...)`, or `landmark_of(...)` (bare strings and bare labels are \
                     not allowed in line positions)"
                ),
            );
        };
        match word(call) {
            Some("axis") => {
                const SIG: Sig = sig(&["mirror"], None, &[], false);
                let args = self.bind(call, "axis", &SIG)?;
                let mirror = self.reference(args.positional[0], "`axis`'s `mirror`")?;
                Some(LineExpr::Axis {
                    mirror,
                    range: args.range,
                })
            }
            Some("midline") => {
                const SIG: Sig = Sig {
                    required: 1,
                    ..sig(&["first", "second"], None, &[], false)
                };
                let args = self.bind(call, "midline", &SIG)?;
                let first =
                    self.midline_source(args.positional[0], "`midline`'s first argument")?;
                let second = match args.positional.get(1) {
                    Some(e) => Some(Box::new(
                        self.midline_source(e, "`midline`'s second argument")?,
                    )),
                    None => None,
                };
                Some(LineExpr::Midline {
                    first: Box::new(first),
                    second,
                    range: args.range,
                })
            }
            Some("landmark") => {
                const SIG: Sig = sig(&["name"], None, &[], false);
                let args = self.bind(call, "landmark", &SIG)?;
                let name = self.string(args.positional[0], "`landmark`'s `name`")?;
                if name.value.is_empty() || !file_format::is_identifier(&name.value) {
                    return self.fail(
                        name.range,
                        format!("`landmark` name {:?} is not a valid identifier", name.value),
                    );
                }
                Some(LineExpr::Landmark {
                    name,
                    range: args.range,
                })
            }
            Some("landmark_of") => {
                const SIG: Sig = sig(&["target", "name"], None, &[], false);
                let args = self.bind(call, "landmark_of", &SIG)?;
                let target = match args.positional[0] {
                    Py::Name(n) => {
                        LandmarkTarget::Row(self.reference_named(n.id.as_str(), span(n.range)))
                    }
                    Py::StringLiteral(_) | Py::Call(_) => LandmarkTarget::Instance(self.named(
                        args.positional[0],
                        "`landmark_of`'s `target`",
                        Circuit::Part,
                    )?),
                    other => {
                        return self.fail(
                            span(other.range()),
                            "`landmark_of`'s `target` is a direct child, such as `part(\"XC\")`, \
                             or the label of a row of one cell",
                        );
                    }
                };
                let name = self.string(args.positional[1], "`landmark_of`'s `name`")?;
                if name.value.is_empty() || !file_format::is_identifier(&name.value) {
                    return self.fail(
                        name.range,
                        format!(
                            "`landmark_of` name {:?} is not a valid identifier",
                            name.value
                        ),
                    );
                }
                Some(LineExpr::LandmarkOf {
                    target,
                    name,
                    range: args.range,
                })
            }
            _ => self.fail(
                span(call.range()),
                format!(
                    "{what} must be `axis(...)`, `midline(...)`, `landmark(...)`, or \
                     `landmark_of(...)`"
                ),
            ),
        }
    }

    fn line_at_spec(
        &mut self,
        call: &ExprCall,
        in_guarantees: bool,
    ) -> Option<(LineAtSpec, Entry)> {
        const SIG: Sig = sig(&["line"], None, &[("x", false), ("y", false)], true);
        let args = self.bind(call, "line_at", &SIG)?;
        let line = self.line_expr(args.positional[0], "`line_at`'s `line`")?;
        if in_guarantees && !matches!(line, LineExpr::Landmark { .. }) {
            return self.fail(
                line.range(),
                "`line_at` inside `guarantees` must name a local landmark via \
                 `landmark(\"name\")`: add an entry to `landmarks = { \"name\": ... }` and \
                 reference it with `landmark(\"name\")`",
            );
        }
        let (coord, value_expr) = match (args.keyword("x"), args.keyword("y")) {
            (Some(_), Some(_)) => {
                return self.fail(
                    args.range,
                    "`line_at` takes either `x = ...` or `y = ...`, not both",
                );
            }
            (None, None) => {
                return self.fail(
                    args.range,
                    "`line_at` requires exactly one of `x = ...` or `y = ...`",
                );
            }
            (Some(e), None) => (LineCoord::X, e),
            (None, Some(e)) => (LineCoord::Y, e),
        };
        let value = self.formula(value_expr, &format!("`line_at`'s `{}`", coord.word()))?;
        let entry = self.entry(&args);
        Some((
            LineAtSpec {
                line,
                coord,
                value,
                range: args.range,
            },
            entry,
        ))
    }

    fn guarantee_decl(&mut self, expr: &Py) -> Option<GuaranteeDecl> {
        let (label, call, word) = self.definition(
            expr,
            &["abut", "line_at", "continuable", "reaches"],
            "`interface`'s `guarantees`",
        )?;
        self.unlabelled(&label, word);
        match word {
            "abut" => {
                const SIG: Sig = sig(&[], Some("edges"), &[], true);
                let args = self.bind(call, "abut", &SIG)?;
                if args.rest.is_empty() {
                    return self.fail(args.range, "this `abut` names no edge");
                }
                let mut edges = Vec::with_capacity(args.rest.len());
                for edge in &args.rest {
                    edges.push(self.formula(edge, "`abut`'s `edges`")?);
                }
                let entry = self.entry(&args);
                Some(GuaranteeDecl {
                    kind: GuaranteeKind::Abut { edges },
                    entry,
                    range: args.range,
                })
            }
            "continuable" => {
                const SIG: Sig = sig(
                    &["port"],
                    None,
                    &[("key", false), ("along", false), ("to", false)],
                    true,
                );
                let args = self.bind(call, "continuable", &SIG)?;
                let (of, port) = self.crossing(args.positional[0], "continuable")?;
                let pin_key = match given(args.keyword("key")) {
                    Some(expr) => Some(self.string(expr, "`continuable`'s `key`")?),
                    None => None,
                };
                let along = match given(args.keyword("along")) {
                    Some(expr) => {
                        let access = self.access_expr(expr, "`continuable`'s `along`")?;
                        if matches!(access, AccessExpr::Union { .. }) {
                            return self.fail(
                                access.range(),
                                "`continuable`'s `along` must name a single straight run, piece, \
                                 or placed pin, not `union(...)`",
                            );
                        }
                        Some(Box::new(access))
                    }
                    None => None,
                };
                let to = self.optional(&args, "to");
                let entry = self.entry(&args);
                Some(GuaranteeDecl {
                    kind: GuaranteeKind::Continuable {
                        of,
                        port,
                        pin_key,
                        along,
                        to,
                    },
                    entry,
                    range: args.range,
                })
            }
            "reaches" => {
                const SIG: Sig = sig(
                    &["port"],
                    None,
                    &[("to", true), ("key", false), ("along", false)],
                    true,
                );
                let args = self.bind(call, "reaches", &SIG)?;
                let to = args.keyword("to").expect("required keyword `to`");
                if let Py::Call(named) = args.positional[0]
                    && self::word(named) == Some(Circuit::PortGroup.word())
                {
                    let group =
                        self.named(args.positional[0], "`reaches`'s `port`", Circuit::PortGroup)?;
                    let to = self.formula(to, "`reaches`'s `to`")?;
                    for keyword in ["key", "along"] {
                        if let Some(expr) = args.keyword(keyword) {
                            return self.fail(
                                span(expr.range()),
                                format!(
                                    "`reaches` of a port group takes no `{keyword}`: each of its \
                                     members has one pin"
                                ),
                            );
                        }
                    }
                    let entry = self.entry(&args);
                    return Some(GuaranteeDecl {
                        kind: GuaranteeKind::ReachesGroup { group, to },
                        entry,
                        range: args.range,
                    });
                }
                let (of, port) = self.crossing(args.positional[0], "reaches")?;
                let to = self.formula(to, "`reaches`'s `to`")?;
                let pin_key = match given(args.keyword("key")) {
                    Some(expr) => Some(self.string(expr, "`reaches`'s `key`")?),
                    None => None,
                };
                let along = match given(args.keyword("along")) {
                    Some(expr) => {
                        let access = self.access_expr(expr, "`reaches`'s `along`")?;
                        if matches!(access, AccessExpr::Union { .. }) {
                            return self.fail(
                                access.range(),
                                "`reaches`'s `along` must name a single straight run, piece, or \
                                 placed pin, not `union(...)`",
                            );
                        }
                        Some(Box::new(access))
                    }
                    None => None,
                };
                let entry = self.entry(&args);
                Some(GuaranteeDecl {
                    kind: GuaranteeKind::Reaches {
                        of,
                        port,
                        to,
                        pin_key,
                        along,
                    },
                    entry,
                    range: args.range,
                })
            }
            _ => {
                let (spec, entry) = self.line_at_spec(call, true)?;
                let range = spec.range;
                Some(GuaranteeDecl {
                    kind: GuaranteeKind::LineAt(spec),
                    entry,
                    range,
                })
            }
        }
    }

    fn connect_decl(&mut self, expr: &Py) -> Option<ConnectDecl> {
        const SIG: Sig = sig(
            &["port"],
            None,
            &[("all_of", false), ("any_of", false), ("all_pins", false)],
            true,
        );
        let (label, call, _) =
            self.definition(expr, &["connect"], "`interface`'s `requires_from_parent`")?;
        self.unlabelled(&label, "connect");
        let args = self.bind(call, "connect", &SIG)?;
        let port = self.named(args.positional[0], "`connect`'s `port`", Circuit::OwnPort)?;
        let present = [
            args.keyword("all_of").is_some(),
            args.keyword("any_of").is_some(),
            args.keyword("all_pins").is_some(),
        ]
        .into_iter()
        .filter(|&b| b)
        .count();
        if present != 1 {
            return self.fail(
                args.range,
                "`connect` requires exactly one of `all_of = [...]`, `any_of = [...]`, or \
                 `all_pins = True`",
            );
        }
        let kind = if let Some(e) = args.keyword("all_of") {
            let (pins, range) = self.id_string_list(e, "`connect`'s `all_of`", true)?;
            ConnectKind::AllOf { pins, range }
        } else if let Some(e) = args.keyword("any_of") {
            let (pins, range) = self.id_string_list(e, "`connect`'s `any_of`", true)?;
            ConnectKind::AnyOf { pins, range }
        } else {
            let e = args.keyword("all_pins").expect("checked count == 1");
            match e {
                Py::BooleanLiteral(b) if b.value => ConnectKind::AllPins {
                    range: span(b.range),
                },
                _ => {
                    return self.fail(
                        span(e.range()),
                        "`connect`'s `all_pins` must be the literal `True`",
                    );
                }
            }
        };
        let entry = self.entry(&args);
        Some(ConnectDecl {
            port,
            kind,
            entry,
            range: args.range,
        })
    }

    fn frame(&mut self, expr: &Py) -> Option<Labelled<Frame>> {
        const SIG: Sig = sig(
            &[],
            None,
            &[
                ("columns", true),
                ("rows", true),
                ("straps", false),
                ("symmetry", false),
            ],
            true,
        );
        let (label, call, word) = self.definition(expr, &["frame"], "`frames`")?;
        let label = self.label(label, Kind::Frame);
        let args = self.bind(call, word, &SIG)?;
        let columns = self.each(args.keyword("columns"), "`columns`", |r, e| {
            r.columns_entry(e)
        });
        let rows = self.each(args.keyword("rows"), "`rows`", |r, e| r.rows_entry(e));
        let straps = self.each(args.keyword("straps"), "`straps`", |r, e| r.strap(e));
        let symmetry = self.each(args.keyword("symmetry"), "`symmetry`", |r, e| r.symmetry(e));
        let entry = self.entry(&args);
        Some(Labelled {
            label,
            thing: Frame {
                columns,
                rows,
                straps,
                symmetry,
                entry,
                range: args.range,
            },
            range: span(expr.range()),
        })
    }

    /// A label that a thing of `kind` always has.
    fn always(
        &mut self,
        label: Option<Spanned<String>>,
        kind: Kind,
        range: Span,
    ) -> Option<Spanned<String>> {
        if label.is_none() {
            self.error(
                range,
                format!("a {kind} is always labelled: `name := {kind}(...)`"),
            );
        }
        self.label(label, kind)
    }

    /// A label on a call that makes no thing, which is refused.
    fn unlabelled(&mut self, label: &Option<Spanned<String>>, word: &str) {
        if let Some(label) = label {
            self.error(
                label.range,
                format!("`{word}(...)` makes no thing, so nothing labels it"),
            );
        }
    }

    fn columns_entry(&mut self, expr: &Py) -> Option<ColumnsEntry> {
        let (label, call, word) =
            self.definition(expr, &["column", "left_end", "right_end"], "`columns`")?;
        let range = span(expr.range());
        match word {
            "column" => {
                let label = self.always(label, Kind::Column, range);
                let column = self.column(call)?;
                Some(ColumnsEntry::Column(Labelled {
                    label,
                    thing: column,
                    range,
                }))
            }
            _ => {
                self.unlabelled(&label, word);
                const SIG: Sig = sig(&[], Some("bands"), &[], true);
                let args = self.bind(call, word, &SIG)?;
                let mut bands = Vec::new();
                for band in &args.rest {
                    bands.push(self.reference(band, &format!("`{word}`'s band"))?);
                }
                let entry = self.entry(&args);
                let ends = Ends {
                    bands,
                    entry,
                    range: args.range,
                };
                Some(if word == "left_end" {
                    ColumnsEntry::LeftEnd(ends)
                } else {
                    ColumnsEntry::RightEnd(ends)
                })
            }
        }
    }

    fn column(&mut self, call: &ExprCall) -> Option<Column> {
        const SIG: Sig = sig(
            &["net"],
            None,
            &[
                ("centred_on", false),
                ("layer", false),
                ("min_width", false),
                ("unordered", false),
                ("to", false),
            ],
            true,
        );
        let args = self.bind(call, "column", &SIG)?;
        let net = self.net(args.positional[0], "column");
        let centred_on = match given(args.keyword("centred_on")) {
            Some(set) => Some(self.contact_set(set, "`column`'s `centred_on`")?),
            None => None,
        };
        let layer = self.optional(&args, "layer");
        let width = self.optional(&args, "min_width");
        let unordered = match args.keyword("unordered") {
            Some(bands) => self.unordered(bands)?,
            None => Vec::new(),
        };
        let to = self.optional(&args, "to");
        let entry = self.entry(&args);
        Some(Column {
            net,
            centred_on,
            layer,
            width,
            unordered,
            to,
            entry,
            range: args.range,
        })
    }

    /// A column's `unordered`: a literal list of bands' labels, at least
    /// one, each once (stick_format.md, "Row ends").
    fn unordered(&mut self, bands: &Py) -> Option<Vec<Ref<kinds::Band>>> {
        let what = "`column`'s `unordered`";
        let Py::List(list) = bands else {
            return self.fail(
                span(bands.range()),
                format!("{what} is a list of bands' labels, `[a, b]`"),
            );
        };
        if list.elts.is_empty() {
            return self.fail(
                span(list.range),
                format!(
                    "{what} names no band: leave it out, and `columns` orders the column against \
                     every band whose height it reaches"
                ),
            );
        }
        let mut found: Vec<Ref<kinds::Band>> = Vec::new();
        for elt in &list.elts {
            let band = self.reference(elt, what)?;
            if found.iter().any(|b| b.name == band.name) {
                self.error(
                    band.range,
                    format!(
                        "{what} names `{}` twice, where it names a band once",
                        band.name
                    ),
                );
                continue;
            }
            found.push(band);
        }
        Some(found)
    }

    fn rows_entry(&mut self, expr: &Py) -> Option<RowsEntry> {
        let (label, call, word) = self.definition(
            expr,
            &[
                "row",
                "resistors",
                "capacitors",
                "capacitor_units",
                "diodes",
                "cells",
                "cell",
                "rail",
                "track",
            ],
            "`rows`",
        )?;
        let range = span(expr.range());
        Some(match word {
            "row" => {
                let label = self.always(label, Kind::Row, range);
                RowsEntry::Row(Labelled {
                    label,
                    thing: self.row(call)?,
                    range,
                })
            }
            "resistors" => {
                let label = self.always(label, Kind::Resistors, range);
                RowsEntry::Resistors(Labelled {
                    label,
                    thing: self.resistors(call)?,
                    range,
                })
            }
            "capacitors" => {
                let label = self.always(label, Kind::Capacitors, range);
                RowsEntry::Capacitors(Labelled {
                    label,
                    thing: self.capacitors(call)?,
                    range,
                })
            }
            "capacitor_units" => {
                let label = self.always(label, Kind::CapacitorUnits, range);
                RowsEntry::CapacitorUnits(Labelled {
                    label,
                    thing: self.capacitor_units(call)?,
                    range,
                })
            }
            "diodes" => {
                let label = self.always(label, Kind::Diodes, range);
                RowsEntry::Diodes(Labelled {
                    label,
                    thing: self.diodes(call)?,
                    range,
                })
            }
            "cells" | "cell" => {
                let label = self.always(label, Kind::Cells, range);
                RowsEntry::Cells(Labelled {
                    label,
                    thing: if word == "cells" {
                        self.cells(call)?
                    } else {
                        self.cell(call)?
                    },
                    range,
                })
            }
            "rail" => {
                let label = self.always(label, Kind::Rail, range);
                RowsEntry::Rail(Labelled {
                    label,
                    thing: self.rail(call)?,
                    range,
                })
            }
            _ => {
                let label = self.always(label, Kind::Track, range);
                RowsEntry::Track(Labelled {
                    label,
                    thing: self.track(call)?,
                    range,
                })
            }
        })
    }

    fn tracks(&mut self, expr: Option<&Py>, what: &str) -> Vec<Labelled<Track>> {
        self.each(expr, what, |r, e| {
            let (label, call, _) = r.definition(e, &["track"], what)?;
            let range = span(e.range());
            let label = r.always(label, Kind::Track, range);
            Some(Labelled {
                label,
                thing: r.track(call)?,
                range,
            })
        })
    }

    fn row(&mut self, call: &ExprCall) -> Option<Row> {
        const SIG: Sig = sig(
            &["pattern"],
            None,
            &[
                ("above", false),
                ("below", false),
                ("sd", true),
                ("dummies", false),
                ("butted", false),
            ],
            true,
        );
        let args = self.bind(call, "row", &SIG)?;
        let pattern = self.formula(args.positional[0], "`row`'s `pattern`");
        let above = self.tracks(args.keyword("above"), "`row`'s `above`");
        let below = self.tracks(args.keyword("below"), "`row`'s `below`");
        let sd = self.formula(args.required("sd"), "`row`'s `sd`");
        let dummies = self.optional(&args, "dummies");
        let butted = self.optional(&args, "butted");
        let entry = self.entry(&args);
        Some(Row {
            pattern: pattern?,
            above,
            below,
            sd: sd?,
            dummies,
            butted,
            entry,
            range: args.range,
        })
    }

    fn resistors(&mut self, call: &ExprCall) -> Option<Resistors> {
        const SIG: Sig = sig(
            &["pattern", "body"],
            None,
            &[("tap", true), ("turned", false)],
            true,
        );
        let args = self.bind(call, "resistors", &SIG)?;
        let pattern = self.formula(args.positional[0], "`resistors`' `pattern`");
        let body = self.body(args.positional[1], "resistors");
        let tap = self.formula(args.required("tap"), "`resistors`' `tap`");
        let turned = self.turned(&args);
        let entry = self.entry(&args);
        Some(Resistors {
            pattern: pattern?,
            body: Box::new(body?),
            tap: tap?,
            turned,
            entry,
            range: args.range,
        })
    }

    /// `diodes(...)`: a row of one diode, and its own tap's rail, its body,
    /// as a row of resistors writes it.
    fn diodes(&mut self, call: &ExprCall) -> Option<Diodes> {
        const SIG: Sig = sig(&["pattern", "body"], None, &[], true);
        let args = self.bind(call, "diodes", &SIG)?;
        let pattern = self.formula(args.positional[0], "`diodes`' `pattern`");
        let body = self.body(args.positional[1], "diodes");
        let entry = self.entry(&args);
        Some(Diodes {
            pattern: pattern?,
            body: Box::new(body?),
            entry,
            range: args.range,
        })
    }

    /// `cells(...)`: a row of cells, its instances that it mirrors and
    /// turns, and its own tracks, as a row of transistors has them.
    fn cells(&mut self, call: &ExprCall) -> Option<Cells> {
        const SIG: Sig = sig(
            &["pattern"],
            None,
            &[
                ("mirrored", false),
                ("turned", false),
                ("above", false),
                ("below", false),
            ],
            true,
        );
        let args = self.bind(call, "cells", &SIG)?;
        if let Some(one) = lone_cell(args.positional[0]) {
            let range = span(args.positional[0].range());
            // A subcell's call is one of it all the same.
            if let Py::Call(called) = args.positional[0]
                && subcell_call(called)
            {
                self.call(called);
            }
            return self.fail(
                range,
                format!("one cell alone is `cell({one})`: `cells` takes a pattern"),
            );
        }
        let pattern = self.formula(args.positional[0], "`cells`' `pattern`");
        let mirrored = self.mirrored(&args);
        let turned = self.turned(&args);
        let above = self.tracks(args.keyword("above"), "`cells`' `above`");
        let below = self.tracks(args.keyword("below"), "`cells`' `below`");
        let entry = self.entry(&args);
        Some(Cells {
            of: CellsOf::Pattern {
                pattern: pattern?,
                mirrored,
                turned,
            },
            above,
            below,
            entry,
            range: args.range,
        })
    }

    /// `cell(...)`: a row of one cell, an instance or a subcell, how it
    /// lies, and the row's own tracks.
    fn cell(&mut self, call: &ExprCall) -> Option<Cells> {
        const SIG: Sig = sig(
            &["child"],
            None,
            &[
                ("mirrored", false),
                ("turned", false),
                ("above", false),
                ("below", false),
            ],
            true,
        );
        let args = self.bind(call, "cell", &SIG)?;
        let child = match args.positional[0] {
            Py::Call(called) if subcell_call(called) => self.call(called).map(Child::Subcell),
            Py::Name(name) if self.defs.contains_key(name.id.as_str()) => self.fail(
                span(name.range),
                format!(
                    "a subcell is placed by its call: write `cell({0}())`",
                    name.id
                ),
            ),
            part => self
                .named(part, "`cell`'s `child`", Circuit::Part)
                .map(Child::Part),
        };
        let mirrored = self.optional(&args, "mirrored");
        let turned = self.optional(&args, "turned");
        let above = self.tracks(args.keyword("above"), "`cell`'s `above`");
        let below = self.tracks(args.keyword("below"), "`cell`'s `below`");
        let entry = self.entry(&args);
        Some(Cells {
            of: CellsOf::One {
                child: child?,
                mirrored,
                turned,
            },
            above,
            below,
            entry,
            range: args.range,
        })
    }

    /// `name()`, a subcell's call, in a `cell(...)`: its name, at the call's
    /// place.
    fn call(&mut self, call: &ExprCall) -> Option<Spanned<String>> {
        let name = word(call).expect("a subcell's call names it").to_string();
        let range = span(call.range());
        if !call.arguments.is_empty() {
            return self.fail(
                span(call.arguments.range),
                format!(
                    "`{name}(...)` takes arguments: a subcell takes none, `cell({name}())`; it \
                     reads the file's top-level formulas and its own"
                ),
            );
        }
        self.calls.push(Call {
            caller: self.local.as_ref().map(|local| local.name.clone()),
            name: name.clone(),
            range,
        });
        Some(Spanned { value: name, range })
    }

    /// A row of cells' `mirrored`: a formula of a list of names, a literal
    /// list's each once, as a list in `turned` names each once.
    fn mirrored(&mut self, args: &Args) -> Option<Formula<Option<types::List<types::Part>>>> {
        let expr = args.keyword("mirrored")?;
        let what = format!("`{}`' `mirrored`", args.word);
        self.once(expr, &what, "mirrors");
        self.formula(expr, &what)
    }

    /// Refuses a part that `expr`, a literal list, writes twice, at the
    /// repeat: a computed list's is refused where each variant resolves
    /// it. `what` is the keyword and `verb` what it does to each name.
    fn once(&mut self, expr: &Py, what: &str, verb: &str) {
        let Py::List(list) = expr else {
            return;
        };
        let mut seen: BTreeSet<String> = BTreeSet::new();
        for element in &list.elts {
            if let Shape::Reference(Circuit::Part, Py::StringLiteral(literal)) = shape(element) {
                let name = literal.value.to_str().to_string();
                if !seen.insert(name.clone()) {
                    self.error(
                        span(element.range()),
                        format!("{what} names {name:?} twice: it {verb} each part once"),
                    );
                }
            }
        }
    }

    /// A row's `turned`: a literal dict of parts, each once, and their turns,
    /// formulas of an `Int`, or else a formula of a list of parts, each a half
    /// turn, a literal list's each once.
    fn turned(&mut self, args: &Args) -> Option<Turned> {
        let expr = args.keyword("turned")?;
        let what = format!("`{}`' `turned`", args.word);
        let Py::Dict(dict) = expr else {
            self.once(expr, &what, "turns");
            return self.formula(expr, &what).map(Turned::Halves);
        };
        let mut turns: Vec<(Spanned<String>, Formula<types::Int>)> = Vec::new();
        for item in &dict.items {
            let Some(key) = &item.key else {
                self.error(span(item.value.range()), "`**` is outside the format");
                continue;
            };
            let name = self.named(key, &format!("a key of {what}"), Circuit::Part);
            let angle = self.formula(&item.value, &format!("a turn in {what}"));
            let (Some(name), Some(angle)) = (name, angle) else {
                continue;
            };
            if turns.iter().any(|(n, _)| n.value == name.value) {
                self.error(
                    name.range,
                    format!(
                        "{what} names {:?} twice: it turns each part once",
                        name.value
                    ),
                );
                continue;
            }
            turns.push((name, angle));
        }
        Some(Turned::Angles {
            turns,
            range: span(dict.range),
        })
    }

    /// A passive row's `body`, `rail(...)`, of `word`'s row.
    fn body(&mut self, expr: &Py, word: &str) -> Option<Labelled<Rail>> {
        let what = format!("`{word}`' `body`");
        let (label, call, _) = self.definition(expr, &["rail"], &what)?;
        let range = span(expr.range());
        let label = self.always(label, Kind::Rail, range);
        Some(Labelled {
            label,
            thing: self.rail(call)?,
            range,
        })
    }

    fn capacitors(&mut self, call: &ExprCall) -> Option<Capacitors> {
        const SIG: Sig = sig(
            &["pattern"],
            None,
            &[("contacts", true), ("turned", false)],
            true,
        );
        let args = self.bind(call, "capacitors", &SIG)?;
        let pattern = self.formula(args.positional[0], "`capacitors`' `pattern`");
        let contacts = self.formula(args.required("contacts"), "`capacitors`' `contacts`");
        let turned = self.turned(&args);
        let entry = self.entry(&args);
        Some(Capacitors {
            pattern: pattern?,
            contacts: contacts?,
            turned,
            entry,
            range: args.range,
        })
    }

    /// `capacitor_units(pattern, *, legs, turned = ...)`: its pattern, the
    /// side that its units' legs leave from, which is written, as a row's
    /// `sd` is, and the capacitors that it turns.
    fn capacitor_units(&mut self, call: &ExprCall) -> Option<CapacitorUnits> {
        const SIG: Sig = sig(
            &["pattern"],
            None,
            &[("legs", true), ("turned", false)],
            true,
        );
        let args = self.bind(call, "capacitor_units", &SIG)?;
        let pattern = self.formula(args.positional[0], "`capacitor_units`' `pattern`");
        let legs = self.formula(args.required("legs"), "`capacitor_units`' `legs`");
        let turned = self.turned(&args);
        let entry = self.entry(&args);
        Some(CapacitorUnits {
            pattern: pattern?,
            legs: legs?,
            turned,
            entry,
            range: args.range,
        })
    }

    fn rail(&mut self, call: &ExprCall) -> Option<Rail> {
        const SIG: Sig = sig(
            &["net"],
            Some("joins"),
            &[
                ("contact_rows", false),
                ("width", false),
                ("ring", false),
                ("cuts", false),
                ("to", false),
            ],
            true,
        );
        let args = self.bind(call, "rail", &SIG)?;
        let net = self.net(args.positional[0], "rail");
        let mut joins = Vec::new();
        for join in &args.rest {
            if let Some(join) = self.rail_join(join) {
                joins.push(join);
            }
        }
        let contact_rows = self.optional(&args, "contact_rows");
        let width = self.optional(&args, "width");
        let ring = match given(args.keyword("ring")) {
            Some(ring) => Some(self.reference(ring, "`rail`'s `ring`")?),
            None => None,
        };
        let cuts = self.optional(&args, "cuts");
        let to = self.optional(&args, "to");
        let entry = self.entry(&args);
        Some(Rail {
            net,
            joins,
            contact_rows,
            width,
            ring,
            cuts,
            to,
            entry,
            range: args.range,
        })
    }

    fn rail_join(&mut self, expr: &Py) -> Option<RailJoin> {
        if let Py::Name(name) = expr {
            return Some(RailJoin::Column(
                self.reference_named(name.id.as_str(), span(name.range)),
            ));
        }
        if let Some(word) = group_word(expr) {
            return self.fail(
                span(expr.range()),
                format!("`{word}` among a rail's joins: a rail takes a plain list of them"),
            );
        }
        self.no_part(expr, "a rail")?;
        let (label, call, word) =
            self.definition(expr, &["via", "contacts", "gate"], "a rail's joins")?;
        match word {
            "via" => Some(match self.via(label, call, span(expr.range()))? {
                Ok(via) => RailJoin::Via(via),
                Err(column) => RailJoin::Column(column),
            }),
            "gate" => {
                self.unlabelled(&label, word);
                Some(RailJoin::Gate(self.gate(call)?))
            }
            _ => {
                self.unlabelled(&label, word);
                let (of, cuts, _, _, _, range) = self.contacts_args(call, false)?;
                let of = self.of(of, "`contacts`' `of` on a rail")?;
                Some(RailJoin::Contacts(Contacts {
                    label: None,
                    of,
                    cuts,
                    parts: Vec::new(),
                    pins: None,
                    continues: None,
                    range,
                }))
            }
        }
    }

    /// `via(column, ...)`, or the bare column that a `via` without a
    /// keyword or a label is; where `K` allows a rail, as a strap's joins
    /// do, an unlabelled `via(rail, ...)` too, the strap's landing on it.
    fn via<K: RefKind>(
        &mut self,
        label: Option<Spanned<String>>,
        call: &ExprCall,
        range: Span,
    ) -> Option<Result<Labelled<Via<K>>, Ref<K>>> {
        const SIG: Sig = sig(&["column"], None, &[("cuts", false)], false);
        let args = self.bind(call, "via", &SIG)?;
        let cuts = self.optional(&args, "cuts");
        // A labelled via is a statement's to name: a column's, or in a
        // strap's joins a landing on a rail too, whose via `no_end_pads`'
        // `at` names.
        let column: Ref<K> = self.reference(args.positional[0], "`via`'s `column`")?;
        if label.is_none() && cuts.is_none() {
            return Some(Err(column));
        }
        let label = self.label(label, Kind::Via);
        Some(Ok(Labelled {
            label,
            thing: Via {
                column,
                cuts,
                range: args.range,
            },
            range,
        }))
    }

    #[allow(clippy::type_complexity)]
    fn contacts_args<'e>(
        &mut self,
        call: &'e ExprCall,
        allow_pins: bool,
    ) -> Option<(
        &'e Py,
        Option<Formula<Option<types::Cuts>>>,
        Option<Formula<Option<types::HeadCuts>>>,
        Option<PinFilter>,
        Option<Formula<Option<types::Bool>>>,
        Span,
    )> {
        const SIG: Sig = sig(
            &["of"],
            None,
            &[
                ("only", false),
                ("without", false),
                ("key", false),
                ("cuts", false),
                ("continues", false),
            ],
            false,
        );
        // A gate join lands on heads, whose cuts it may state too.
        const GATE: Sig = sig(
            &["of"],
            None,
            &[("cuts", false), ("head_cuts", false)],
            false,
        );
        let gate = word(call) == Some("gate");
        let args = if gate {
            self.bind(call, "gate", &GATE)?
        } else {
            self.bind(call, "contacts", &SIG)?
        };
        let pins = if gate {
            None
        } else if !allow_pins {
            for kw in ["only", "without", "key"] {
                if let Some(expr) = args.keyword(kw) {
                    return self.fail(
                        span(expr.range()),
                        format!(
                            "`{kw}` on a rail's `contacts`: a rail takes a row's contacts whole"
                        ),
                    );
                }
            }
            if let Some(expr) = args.keyword("continues") {
                return self.fail(
                    span(expr.range()),
                    "`continues` on a rail's `contacts`: a rail takes transistor contacts directly, \
                     not a child continuation",
                );
            }
            None
        } else {
            self.pin_filter(&args, "`contacts`")?
        };
        let cuts = self.optional(&args, "cuts");
        let head_cuts = if gate {
            self.optional(&args, "head_cuts")
        } else {
            None
        };
        let continues = if gate {
            None
        } else {
            self.optional(&args, "continues")
        };
        Some((
            args.positional[0],
            cuts,
            head_cuts,
            pins,
            continues,
            args.range,
        ))
    }

    /// `only = [...]`, `without = [...]` or `key = "..."` on `contacts(...)`
    /// or `contact_set(...)`, one at most: a non-empty list of no duplicate,
    /// or the key of a pin.
    fn pin_filter(&mut self, args: &Args<'_>, what: &str) -> Option<Option<PinFilter>> {
        let candidates = [
            (PinFilterKind::Only, args.keyword("only")),
            (PinFilterKind::Without, args.keyword("without")),
            (PinFilterKind::Key, args.keyword("key")),
        ];
        let present: Vec<(PinFilterKind, &Py)> = candidates
            .into_iter()
            .filter_map(|(k, e)| e.map(|e| (k, e)))
            .collect();
        if present.is_empty() {
            return Some(None);
        }
        if present.len() > 1 {
            let names: Vec<String> = present
                .iter()
                .map(|(k, _)| format!("`{}`", k.word()))
                .collect();
            return self.fail(
                args.range,
                format!(
                    "{what} takes at most one of `only`, `without` and `key`, not {}",
                    names.join(" and ")
                ),
            );
        }
        let (kind, expr) = present[0];
        let keyword = kind.word();
        if kind == PinFilterKind::Key {
            let key = self.pin_key(expr, &format!("`key` of {what}"))?;
            return Some(Some(PinFilter {
                kind,
                pins: Vec::new(),
                range: key.range,
                key: Some(key),
            }));
        }
        let Py::List(list) = expr else {
            return self.fail(
                span(expr.range()),
                format!(
                    "`{keyword}` of {what} is a list of ports, `port(\"X1.y\")`, and of their \
                     pins, `pin(port(\"X1.y\"), key = \"left\")`, or of a passive row's \
                     terminals, `term(\"R1.a\")`"
                ),
            );
        };
        let range = span(list.range);
        if list.elts.is_empty() {
            return self.fail(
                range,
                format!(
                    "`{keyword}` of {what} lists nothing: name one or more, `port(\"X1.y\")`, \
                     `pin(port(\"X1.y\"), key = \"left\")` or `term(\"R1.a\")`"
                ),
            );
        }
        let mut pins = Vec::with_capacity(list.elts.len());
        let mut seen: BTreeSet<(String, String, Option<String>)> = BTreeSet::new();
        let mut failed = false;
        for elt in &list.elts {
            let entry = if let Py::Call(call) = elt
                && word(call) == Some("pin")
            {
                match self.pin_call(call, &format!("`{keyword}` of {what}"), true) {
                    Some(pin) => pin,
                    None => {
                        failed = true;
                        continue;
                    }
                }
            } else {
                let what = format!("an entry of `{keyword}` of {what}");
                let kinds = [Circuit::PartPort, Circuit::Terminal];
                let Some((pin, kind, device, terminal)) = self.connection(elt, &what, &kinds)
                else {
                    failed = true;
                    continue;
                };
                PinEntry {
                    device,
                    terminal,
                    kind,
                    pin_key: None,
                    range: pin.range,
                }
            };
            let triple = (
                entry.device.clone(),
                entry.terminal.clone(),
                entry.pin_key.as_ref().map(|s| s.value.clone()),
            );
            if !seen.insert(triple) {
                self.error(
                    entry.range,
                    format!(
                        "`{keyword}` of {what} names {} twice: name each once",
                        entry.code()
                    ),
                );
                failed = true;
                continue;
            }
            pins.push(entry);
        }
        if failed {
            return None;
        }
        Some(Some(PinFilter {
            kind,
            pins,
            key: None,
            range,
        }))
    }

    fn of(&mut self, expr: &Py, what: &str) -> Option<Of> {
        if let Some(half) = self.half(expr, what)? {
            return Some(Of::Half(half));
        }
        Some(Of::Row(self.reference(expr, what)?))
    }

    fn contacts_of(&mut self, expr: &Py, what: &str) -> Option<ContactsOf> {
        if let Some(half) = self.half(expr, what)? {
            return Some(ContactsOf::Half(half));
        }
        Some(ContactsOf::Whole(self.reference(expr, what)?))
    }

    /// `left(row)` or `right(row)`, if `expr` is a call of either: `Some(None)`
    /// if it isn't, `None` after a diagnostic.
    fn half(&mut self, expr: &Py, what: &str) -> Option<Option<Half>> {
        let Py::Call(call) = expr else {
            return Some(None);
        };
        let side = match word(call) {
            Some("left") => Side::Left,
            Some("right") => Side::Right,
            _ => {
                return self.fail(
                    span(call.range()),
                    format!("{what} is a row's name, `left(row)` or `right(row)`"),
                );
            }
        };
        const SIG: Sig = sig(&["row"], None, &[], false);
        let words = if side == Side::Left { "left" } else { "right" };
        let args = self.bind(call, words, &SIG)?;
        let row = self.reference(args.positional[0], &format!("`{words}`'s `row`"))?;
        Some(Some(Half {
            side,
            row,
            range: args.range,
        }))
    }

    /// A reference to contacts at `what`: `contact_set(of, net)`, or a part
    /// of one, `inner(set, n)` or `outer(set, n)`, whose words nest, each
    /// taking its part of what the one inside it names. The set that a part
    /// is taken of is a half, `left(row)` or `right(row)`, as a part is
    /// counted from the frame's axis, the rows' `|`, which only a half's
    /// contacts all stand on one side of (stick_format.md, "Halves").
    fn contact_set(&mut self, expr: &Py, what: &str) -> Option<ContactSet> {
        let call = match expr {
            Py::Call(call) if contacts_word(call).is_some() => call,
            other => {
                return self.fail(
                    span(other.range()),
                    format!(
                        "{what} is a reference to contacts, `contact_set(of, net)`, or a part \
                         of one, `inner(set, n)` or `outer(set, n)`"
                    ),
                );
            }
        };
        let end = match word(call) {
            Some("inner") => PartEnd::Inner,
            Some("outer") => PartEnd::Outer,
            _ => {
                const SIG: Sig = sig(
                    &["of", "net"],
                    None,
                    &[("only", false), ("without", false), ("key", false)],
                    false,
                );
                let args = self.bind(call, "contact_set", &SIG)?;
                let of = self.contacts_of(args.positional[0], "`contact_set`'s `of`");
                let net = self.named(args.positional[1], "the net of `contact_set`", Circuit::Net);
                let pins = self.pin_filter(&args, "`contact_set`");
                return Some(ContactSet {
                    of: of?,
                    net: net?,
                    parts: Vec::new(),
                    pins: pins?,
                    set: args.range,
                    range: args.range,
                });
            }
        };
        const SIG: Sig = Sig {
            required: 1,
            ..sig(&["set", "n"], None, &[], false)
        };
        let word = end.word();
        let args = self.bind(call, word, &SIG)?;
        let n = match args.positional.get(1) {
            Some(n) => Some(self.formula(n, &format!("`{word}`'s `n`"))?),
            None => None,
        };
        let mut set = self.contact_set(args.positional[0], &format!("`{word}`'s `set`"))?;
        if let Some(filter) = &set.pins {
            return self.fail(
                filter.range,
                format!(
                    "`{word}` can't wrap `contact_set` with `{}`: choose pins by \
                     `inner`/`outer` or by `only`/`without`, not both",
                    filter.kind.word()
                ),
            );
        }
        if set.parts.is_empty() && !matches!(set.of, ContactsOf::Half(_)) {
            return self.fail(
                set.set,
                format!(
                    "`{word}` takes a part of a half's contacts, `contact_set(left(row), net)` \
                     or `right(row)`: a part is counted from the frame's axis, which a whole \
                     row's contacts stand on both sides of"
                ),
            );
        }
        set.parts.push(Part {
            end,
            n,
            range: args.range,
        });
        set.range = args.range;
        Some(set)
    }

    fn track(&mut self, call: &ExprCall) -> Option<Track> {
        const SIG: Sig = sig(&[], Some("wires"), &[], true);
        let args = self.bind(call, "track", &SIG)?;
        let mut wires = Vec::new();
        for wire in &args.rest {
            if let Some(wire) = self.wire(wire) {
                wires.push(wire);
            }
        }
        let entry = self.entry(&args);
        Some(Track {
            wires,
            entry,
            range: args.range,
        })
    }

    fn wire(&mut self, expr: &Py) -> Option<Labelled<Wire>> {
        const SIG: Sig = sig(
            &["net"],
            Some("joins"),
            &[("layer", false), ("cuts", false), ("to", false)],
            true,
        );
        let (label, call, _) = self.definition(expr, &["wire"], "a track's wires")?;
        let label = self.label(label, Kind::Wire);
        let args = self.bind(call, "wire", &SIG)?;
        let net = self.net(args.positional[0], "wire");
        let mut joins = Vec::new();
        let mut free: Vec<Side> = Vec::new();
        for join in &args.rest {
            let Some(join) = self.item(join, "a wire's joins", |r, e| r.join(e)) else {
                continue;
            };
            if let Item::One(Join::End(side, range)) = &join {
                if free.contains(side) {
                    let word = if *side == Side::Left { "left" } else { "right" };
                    self.error(*range, format!("a wire has one {word} end"));
                    continue;
                }
                free.push(*side);
            }
            joins.push(join);
        }
        let layer = self.optional(&args, "layer");
        let cuts = self.optional(&args, "cuts");
        let to = self.optional(&args, "to");
        let entry = self.entry(&args);
        Some(Labelled {
            label,
            thing: Wire {
                net,
                joins,
                layer,
                cuts,
                to,
                entry,
                range: args.range,
            },
            range: span(expr.range()),
        })
    }

    /// What a wire or a strap lists, each join of `what` read by `read`: a join,
    /// an `among` or an `in_order`.
    fn item<J>(
        &mut self,
        expr: &Py,
        what: &str,
        mut read: impl FnMut(&mut Self, &Py) -> Option<J>,
    ) -> Option<Item<J>> {
        match group_word(expr) {
            Some("among") => {
                let group = self.among(expr, what, &mut read)?;
                Some(Item::Among(group))
            }
            Some("in_order") => {
                let (elements, range) = self.group(expr, "in_order", what)?;
                if elements.len() < 2 {
                    self.error(range, "an `in_order` orders two items or more");
                }
                let mut items = Vec::new();
                for element in elements {
                    items.extend(match group_word(element) {
                        Some("among") => {
                            self.among(element, what, &mut read).map(InOrderItem::Among)
                        }
                        Some(_) => self.fail(
                            span(element.range()),
                            "`in_order` inside `in_order`: it takes joins and `among(...)`",
                        ),
                        None => (self.in_group(element, "in_order"))
                            .and_then(|e| read(self, e))
                            .map(InOrderItem::One),
                    });
                }
                Some(Item::InOrder(InOrder { items, range }))
            }
            _ => Some(Item::One(read(self, expr)?)),
        }
    }

    /// `among(...)`, of joins of `what`.
    fn among<J>(
        &mut self,
        expr: &Py,
        what: &str,
        read: &mut impl FnMut(&mut Self, &Py) -> Option<J>,
    ) -> Option<Group<J>> {
        let (elements, range) = self.group(expr, "among", what)?;
        let mut joins = Vec::new();
        for element in elements {
            if let Some(inner) = group_word(element) {
                self.error(
                    span(element.range()),
                    format!("`{inner}` inside `among`: it takes joins alone"),
                );
                continue;
            }
            let join = self.in_group(element, "among").and_then(|e| read(self, e));
            joins.extend(join);
        }
        Some(Group { joins, range })
    }

    /// The arguments of `expr`, a call of `word`, `among` or `in_order`, among
    /// `what`, and its range.
    fn group<'e>(
        &mut self,
        expr: &'e Py,
        word: &'static str,
        what: &str,
    ) -> Option<(Vec<&'e Py>, Span)> {
        let words: &[&str] = &["among", "in_order"];
        let (label, call, _) = self.definition(expr, words, what)?;
        self.unlabelled(&label, word);
        let args = self.bind(call, word, &sig(&[], Some("joins"), &[], false))?;
        Some((args.rest, args.range))
    }

    /// `element`, a join in a call of `word`, unless it is a free end, which it
    /// refuses.
    fn in_group<'e>(&mut self, element: &'e Py, word: &str) -> Option<&'e Py> {
        if let Py::Call(call) = element
            && self::word(call) == Some("free_end")
        {
            return self.fail(
                span(call.range()),
                format!(
                    "`free_end` inside `{word}`: it names its side, so it stands among the wire's \
                     own joins"
                ),
            );
        }
        Some(element)
    }

    fn join(&mut self, expr: &Py) -> Option<Join> {
        if let Py::Name(name) = expr {
            return Some(Join::Column(
                self.reference_named(name.id.as_str(), span(name.range)),
            ));
        }
        let (label, call, word) = self.definition(
            expr,
            &[
                "via", "contacts", "gate", "inner", "outer", "among", "in_order", "free_end",
            ],
            "a wire's joins",
        )?;
        let range = span(expr.range());
        match word {
            "inner" | "outer" => {
                let join = self.part_join(call)?;
                Some(self.join_labelled(label, join))
            }
            "via" => Some(match self.via(label, call, range)? {
                Ok(via) => Join::Via(via),
                Err(column) => Join::Column(column),
            }),
            "contacts" => {
                let join = Join::Contacts(self.contacts(call)?);
                Some(self.join_labelled(label, join))
            }
            "gate" => {
                let join = Join::Gate(self.gate(call)?);
                Some(self.join_labelled(label, join))
            }
            // `item` reads `among` and `in_order`.
            _ => {
                self.unlabelled(&label, word);
                let args = self.bind(call, "free_end", &sig(&["side"], None, &[], false))?;
                let side = self.string(args.positional[0], "`free_end`'s side")?;
                let side = match side.value.as_str() {
                    "left" => Side::Left,
                    "right" => Side::Right,
                    _ => {
                        return self.fail(
                            side.range,
                            "`free_end` takes the side on which the wire ends, `\"left\"` or \
                             `\"right\"`",
                        );
                    }
                };
                Some(Join::End(side, span(call.range())))
            }
        }
    }

    /// `join`, a `contacts` or `gate` join or a part of one, with `label`,
    /// a join's, which a statement names (`no_end_pads`' `at`).
    fn join_labelled(&mut self, label: Option<Spanned<String>>, mut join: Join) -> Join {
        let label = self.label(label, Kind::Join);
        match &mut join {
            Join::Contacts(c) => c.label = label,
            Join::Gate(g) => g.label = label,
            _ => unreachable!("a join on contacts or gate straps"),
        }
        join
    }

    fn contacts(&mut self, call: &ExprCall) -> Option<Contacts> {
        let (of, cuts, _, pins, continues, range) = self.contacts_args(call, true)?;
        let of = self.contacts_of(of, "`contacts`' `of`")?;
        Some(Contacts {
            label: None,
            of,
            cuts,
            parts: Vec::new(),
            pins,
            continues,
            range,
        })
    }

    fn gate(&mut self, call: &ExprCall) -> Option<Gate> {
        let (of, cuts, head_cuts, _, _, range) = self.contacts_args(call, false)?;
        let of = self.of(of, "`gate`'s `of`")?;
        Some(Gate {
            label: None,
            of,
            cuts,
            head_cuts,
            parts: Vec::new(),
            range,
        })
    }

    /// A wire's join on a part of a set, `inner(join, n)` or
    /// `outer(join, n)`, of a `contacts` or `gate` join or of a part of one,
    /// the words nested as a `contact_set`'s are; the set is a half's, as a
    /// part is counted from the frame's axis (stick_format.md, "Halves").
    fn part_join(&mut self, call: &ExprCall) -> Option<Join> {
        const SIG: Sig = Sig {
            required: 1,
            ..sig(&["set", "n"], None, &[], false)
        };
        let end = if word(call) == Some("inner") {
            PartEnd::Inner
        } else {
            PartEnd::Outer
        };
        let word = end.word();
        let args = self.bind(call, word, &SIG)?;
        let n = match args.positional.get(1) {
            Some(n) => Some(self.formula(n, &format!("`{word}`'s `n`"))?),
            None => None,
        };
        let inside = args.positional[0];
        let set = match inside {
            Py::Call(c)
                if matches!(self::word(c), Some("contacts" | "gate" | "inner" | "outer")) =>
            {
                c
            }
            other => {
                return self.fail(
                    span(other.range()),
                    format!(
                        "`{word}`'s `set` among a wire's joins is a join on a set, \
                         `contacts(of)` or `gate(of)`, or a part of one"
                    ),
                );
            }
        };
        let mut join = match self::word(set) {
            Some("contacts") => Join::Contacts(self.contacts(set)?),
            Some("gate") => Join::Gate(self.gate(set)?),
            _ => self.part_join(set)?,
        };
        if let Join::Contacts(c) = &join {
            if let Some(filter) = &c.pins {
                return self.fail(
                    filter.range,
                    format!(
                        "`{word}` can't wrap `contacts` with `{}`: choose pins by `inner`/`outer` \
                         or by `only`/`without`, not both",
                        filter.kind.word()
                    ),
                );
            }
            if c.continues.is_some() {
                return self.fail(
                    c.range,
                    format!("`{word}` can't wrap `contacts` with `continues`"),
                );
            }
        }
        let (half, parts, range) = match &mut join {
            Join::Contacts(c) => (
                matches!(c.of, ContactsOf::Half(_)),
                &mut c.parts,
                &mut c.range,
            ),
            Join::Gate(g) => (matches!(g.of, Of::Half(_)), &mut g.parts, &mut g.range),
            _ => unreachable!("a part is of a `contacts` or a `gate` join"),
        };
        if parts.is_empty() && !half {
            let set = span(set.range());
            return self.fail(
                set,
                format!(
                    "`{word}` takes a part of a half's contacts or gate straps, \
                     `contacts(left(row))` or `gate(right(row))`: a part is counted \
                     from the frame's axis, which a whole row's stand on both sides of"
                ),
            );
        }
        parts.push(Part {
            end,
            n,
            range: args.range,
        });
        *range = args.range;
        Some(join)
    }

    /// Refuses a part of a set, `inner(...)` or `outer(...)`, among the joins
    /// of `whose`, a rail or a strap, which take a set whole.
    fn no_part(&mut self, expr: &Py, whose: &str) -> Option<()> {
        if let Py::Call(call) = expr
            && let Some(w @ ("inner" | "outer")) = word(call)
        {
            return self.fail(
                span(call.range()),
                format!(
                    "`{w}` among {whose}'s joins: a part of a set is a wire's join, and \
                     {whose} takes a set whole"
                ),
            );
        }
        Some(())
    }

    fn strap(&mut self, expr: &Py) -> Option<Strap> {
        const SIG: Sig = sig(
            &["net"],
            Some("joins"),
            &[("layer", false), ("cuts", false), ("min_width", false)],
            true,
        );
        let (label, call, _) = self.definition(expr, &["strap"], "`straps`")?;
        let label = self.label(label, Kind::Strap);
        let args = self.bind(call, "strap", &SIG)?;
        let net = self.net(args.positional[0], "strap");
        let mut joins = Vec::new();
        for join in &args.rest {
            if let Some(join) = self.item(join, "a strap's joins", |r, e| r.strap_join(e)) {
                joins.push(join);
            }
        }
        let layer = self.optional(&args, "layer");
        let cuts = self.optional(&args, "cuts");
        let width = self.optional(&args, "min_width");
        let entry = self.entry(&args);
        Some(Strap {
            label,
            net,
            joins,
            layer,
            cuts,
            width,
            entry,
            range: span(expr.range()),
        })
    }

    fn strap_join(&mut self, expr: &Py) -> Option<StrapJoin> {
        if let Py::Name(name) = expr {
            return Some(StrapJoin::Name(
                self.reference_named(name.id.as_str(), span(name.range)),
            ));
        }
        self.no_part(expr, "a strap")?;
        let (label, call, word) = self.definition(
            expr,
            &["via", "contacts", "gate", "among", "in_order"],
            "a strap's joins",
        )?;
        match word {
            "via" => Some(
                match self.via::<kinds::ColumnOrRail>(label, call, span(expr.range()))? {
                    Ok(via) => StrapJoin::Via(via),
                    Err(column) => StrapJoin::Name(column),
                },
            ),
            "contacts" => {
                let join = Join::Contacts(self.contacts(call)?);
                Some(match self.join_labelled(label, join) {
                    Join::Contacts(c) => StrapJoin::Contacts(c),
                    _ => unreachable!("a `contacts` join"),
                })
            }
            // `item` reads `among` and `in_order`.
            _ => {
                let join = Join::Gate(self.gate(call)?);
                Some(match self.join_labelled(label, join) {
                    Join::Gate(g) => StrapJoin::Gate(g),
                    _ => unreachable!("a `gate` join"),
                })
            }
        }
    }

    // Statements.

    /// `no_end_pads`' `at`, a list of the labels of joins whose vias it
    /// releases, `via(...)` joins or joins on contacts or gate straps; with
    /// `nets` too, `with_nets`, refused, as `at` gives its nets.
    fn released(&mut self, at: &Py, with_nets: bool) -> Option<Vec<Ref<kinds::Released>>> {
        let what = "`no_end_pads`' `at`";
        let Py::List(list) = at else {
            return self.fail(
                span(at.range()),
                format!("{what} is a list of labels of joins, `[a, b]`"),
            );
        };
        if list.elts.is_empty() {
            return self.fail(
                span(list.range),
                format!("{what} names no join: leave it out to release every via of the nets"),
            );
        }
        if with_nets {
            self.error(
                span(list.range),
                "`no_end_pads` with `at` releases the vias of the joins that it names, whose \
                 nets are its: write `nets` or `at`, not both",
            );
        }
        let mut found = Vec::new();
        for elt in &list.elts {
            found.push(self.reference(elt, what)?);
        }
        Some(found)
    }

    /// A symmetry statement's `nets`: a literal dict of partner nets, or
    /// `schematic()`, the images that the schematic's pairs give.
    fn nets(&mut self, expr: Option<&Py>, word: &str) -> Nets {
        let Some(expr) = expr else {
            return Nets::default();
        };
        if let Py::Call(call) = expr
            && self::word(call) == Some("schematic")
        {
            const SIG: Sig = sig(&[], None, &[], false);
            return match self.bind(call, "schematic", &SIG) {
                Some(args) => Nets::Schematic(args.range),
                None => Nets::default(),
            };
        }
        let Py::Dict(dict) = expr else {
            self.error(
                span(expr.range()),
                format!(
                    "`{word}`'s `nets` is a literal dict, `{{net(\"a\"): net(\"b\")}}`, or \
                     `schematic()`, the images that the schematic's pairs give"
                ),
            );
            return Nets::default();
        };
        let mut pairs = Vec::new();
        for item in &dict.items {
            let Some(key) = &item.key else {
                self.error(span(item.value.range()), "`**` is outside the format");
                continue;
            };
            let what = format!("a net in `{word}`'s `nets`");
            let key = self.named(key, &what, Circuit::Net);
            let value = self.named(&item.value, &what, Circuit::Net);
            if let (Some(key), Some(value)) = (key, value) {
                pairs.push((key, value));
            }
        }
        Nets::Pairs(pairs)
    }

    fn column_pairs(
        &mut self,
        expr: Option<&Py>,
        word: &str,
    ) -> Vec<(Ref<kinds::Column>, Ref<kinds::Column>)> {
        let Some(expr) = expr else {
            return Vec::new();
        };
        let Py::Dict(dict) = expr else {
            self.error(
                span(expr.range()),
                format!("`{word}`'s `columns` is a literal dict, `{{a: b}}`"),
            );
            return Vec::new();
        };
        let mut pairs = Vec::new();
        let what = format!("a column in `{word}`'s `columns`");
        for item in &dict.items {
            let Some(key) = &item.key else {
                self.error(span(item.value.range()), "`**` is outside the format");
                continue;
            };
            let key = self.reference(key, &what);
            let value = self.reference(&item.value, &what);
            if let (Some(key), Some(value)) = (key, value) {
                pairs.push((key, value));
            }
        }
        pairs
    }

    fn within(&mut self, expr: Option<&Py>, word: &str) -> Option<Option<Within>> {
        let Some(expr) = expr else {
            return Some(None);
        };
        let what = format!("`{word}`'s `within`");
        let Py::List(list) = expr else {
            return self.fail(
                span(expr.range()),
                format!("{what} is a list of two names, `[first, last]`"),
            );
        };
        let [first, last] = list.elts.as_slice() else {
            return self.fail(
                span(list.range),
                format!("{what} is a list of two names, `[first, last]`"),
            );
        };
        let first = self.reference(first, &what);
        let last = self.reference(last, &what);
        Some(Some(Within {
            first: first?,
            last: last?,
            range: span(list.range),
        }))
    }

    fn symmetry(&mut self, expr: &Py) -> Option<Symmetry> {
        let (label, call, word) =
            self.definition(expr, &["mirror_x", "mirror_y", "half_turn"], "`symmetry`")?;
        let kind = match word {
            "mirror_x" => {
                const SIG: Sig = sig(
                    &[],
                    None,
                    &[("nets", false), ("columns", false), ("within", false)],
                    true,
                );
                let args = self.bind(call, word, &SIG)?;
                let nets = self.nets(args.keyword("nets"), word);
                let columns = self.column_pairs(args.keyword("columns"), word);
                let within = self.within(given(args.keyword("within")), word)?;
                (
                    SymmetryKind::MirrorX {
                        nets,
                        columns,
                        within,
                    },
                    args,
                )
            }
            "mirror_y" => {
                const SIG: Sig = sig(
                    &[],
                    None,
                    &[
                        ("nets", false),
                        ("columns", false),
                        ("within", false),
                        ("about", false),
                        ("axis", false),
                    ],
                    true,
                );
                let args = self.bind(call, word, &SIG)?;
                let nets = self.nets(args.keyword("nets"), word);
                let columns = self.column_pairs(args.keyword("columns"), word);
                let within = self.within(given(args.keyword("within")), word)?;
                let about = match given(args.keyword("about")) {
                    Some(about) => Some(self.reference(about, "`mirror_y`'s `about`")?),
                    None => None,
                };
                let axis = match given(args.keyword("axis")) {
                    Some(axis) => Some(self.reference(axis, "`mirror_y`'s `axis`")?),
                    None => None,
                };
                (
                    SymmetryKind::MirrorY {
                        nets,
                        columns,
                        within,
                        about,
                        axis,
                    },
                    args,
                )
            }
            _ => {
                const SIG: Sig = sig(
                    &[],
                    None,
                    &[
                        ("nets", false),
                        ("columns", false),
                        ("within", false),
                        ("about", false),
                    ],
                    true,
                );
                let args = self.bind(call, word, &SIG)?;
                let nets = self.nets(args.keyword("nets"), word);
                let columns = self.column_pairs(args.keyword("columns"), word);
                let within = self.within(given(args.keyword("within")), word)?;
                let about = match given(args.keyword("about")) {
                    Some(about) => {
                        let what = "`half_turn`'s `about`";
                        let Py::List(list) = about else {
                            return self.fail(
                                span(about.range()),
                                format!("{what} is a list of two `contact_set(...)`"),
                            );
                        };
                        let [a, b] = list.elts.as_slice() else {
                            return self.fail(
                                span(list.range),
                                format!("{what} is a list of two `contact_set(...)`"),
                            );
                        };
                        let a = self.contact_set(a, what);
                        let b = self.contact_set(b, what);
                        Some(Box::new(About {
                            a: a?,
                            b: b?,
                            range: span(list.range),
                        }))
                    }
                    None => None,
                };
                (
                    SymmetryKind::HalfTurn {
                        nets,
                        columns,
                        within,
                        about,
                    },
                    args,
                )
            }
        };
        let (kind, args) = kind;
        let label = match &kind {
            SymmetryKind::MirrorX { within: None, .. }
            | SymmetryKind::MirrorY { within: None, .. } => self.label(label, Kind::Mirror),
            SymmetryKind::MirrorX {
                within: Some(_), ..
            }
            | SymmetryKind::MirrorY {
                within: Some(_), ..
            } => {
                if let Some(l) = &label {
                    self.error(
                        l.range,
                        format!(
                            "`{word}` with `within = ...` cannot be labelled: `axis(...)` binds \
                             only to a whole-frame `mirror_x` or `mirror_y`"
                        ),
                    );
                }
                None
            }
            SymmetryKind::HalfTurn { .. } => {
                if let Some(l) = &label {
                    self.error(
                        l.range,
                        "`half_turn` cannot be labelled: `axis(...)` binds only to a whole-frame \
                         `mirror_x` or `mirror_y`",
                    );
                }
                None
            }
        };
        let entry = self.entry(&args);
        Some(Symmetry {
            label,
            kind,
            entry,
            range: span(expr.range()),
        })
    }

    /// A set of `meet`'s at `what`: `contact_set(of, net)`, whole or narrowed
    /// with `only`/`without`, without `inner` or `outer`, as two sets meet pin
    /// for pin, every pin of one at one of the other's.
    fn met(&mut self, expr: &Py, what: &str) -> Option<ContactSet> {
        let set = self.contact_set(expr, what)?;
        if !set.parts.is_empty() {
            return self.fail(
                set.range,
                format!(
                    "{what} is a set whole, `contact_set(of, net)`: two sets meet pin for pin, \
                     every pin of one at one of the other's"
                ),
            );
        }
        Some(set)
    }

    /// A set of `line_up`'s at `what`: `contact_set(of, net)`, whole or
    /// narrowed with `only`/`without`, without `inner` or `outer`, as a
    /// line-up moves its row by the middle of all of the set's pins.
    fn lined(&mut self, expr: &Py, what: &str) -> Option<ContactSet> {
        let set = self.contact_set(expr, what)?;
        if !set.parts.is_empty() {
            return self.fail(
                set.range,
                format!(
                    "{what} is a set whole, `contact_set(of, net)`: a line-up moves its row by \
                     the middle of all of a set's pins, so write the set without `inner` or \
                     `outer`"
                ),
            );
        }
        Some(set)
    }

    /// `left_to_right(...)` or `top_to_bottom(...)`, `word`: two things or
    /// more, each once, or of a `left_to_right` one column and one set of
    /// contacts.
    fn ordered(&mut self, word: &'static str, args: &Args) -> Option<StatementKind> {
        let across = word == "left_to_right";
        let contacts = |e: &Py| matches!(e, Py::Call(call) if contacts_word(call).is_some());
        let items = &args.rest;
        if items.len() < 2 {
            let named = if items.is_empty() {
                "nothing"
            } else {
                "one thing"
            };
            return self.fail(
                args.range,
                format!("this `{word}` names {named}: an order takes two things or more"),
            );
        }
        let sets: Vec<&Py> = items.iter().copied().filter(|e| contacts(e)).collect();
        if !across && !sets.is_empty() {
            for set in sets {
                self.error(
                    span(set.range()),
                    "`top_to_bottom` orders columns, tracks, wires and vias: contacts stand in \
                     their row, which the rows' order places, and only `left_to_right` takes them",
                );
            }
            return None;
        }
        if sets.len() == items.len() {
            return self.fail(
                args.range,
                "`left_to_right` of sets of contacts alone: the rows place contacts, and \
                 `left_to_right` orders a column against them",
            );
        }
        if let [set, ..] = sets[..]
            && items.len() > 2
        {
            return self.fail(
                span(set.range()),
                format!(
                    "a set of contacts in a `left_to_right` of {}: one that names contacts orders \
                     one column against one set, and names those two alone",
                    items.len()
                ),
            );
        }
        if let [set] = sets[..] {
            if let Some(layers) = args.keyword("layers") {
                self.error(
                    span(layers.range()),
                    "`left_to_right` of a column and contacts takes no `layers`: it orders the \
                     column against each contact's support, which stands for every layer",
                );
            }
            let column_first = !contacts(items[0]);
            let column = if column_first { items[0] } else { items[1] };
            let column = self.reference(column, "the column of `left_to_right`");
            let contacts = self.contact_set(set, "the contacts of `left_to_right`");
            return Some(StatementKind::LeftToRightOfContacts {
                column: column?,
                contacts: contacts?,
                column_first,
            });
        }
        let what = format!("an item of `{word}`");
        let read: Vec<Option<Ref<kinds::Orderable>>> =
            items.iter().map(|e| self.reference(e, &what)).collect();
        let layers = self.optional(args, "layers");
        let items = read.into_iter().collect::<Option<Vec<_>>>()?;
        for (i, item) in items.iter().enumerate() {
            if items[..i].iter().any(|before| before.name == item.name) {
                return self.fail(
                    item.range,
                    format!(
                        "this `{word}` names `{}` twice: an order places each thing once",
                        item.name
                    ),
                );
            }
        }
        Some(if across {
            StatementKind::LeftToRight { items, layers }
        } else {
            StatementKind::TopToBottom { items, layers }
        })
    }

    /// Refuses each ordered list of `statements`, a scope's, that is one
    /// list with an earlier one, split in two: with the same direction,
    /// `when` and `layers` as written, one of them starts with the item, or
    /// the run of items, that the other ends with. A reader would else have
    /// to compare every list's names to find what order they give together.
    fn split_lists(&mut self, statements: &[Statement]) {
        let lists: Vec<(Span, bool, List)> = statements
            .iter()
            .filter_map(|s| List::of(s).map(|list| (s.range, s.entry.why.is_some(), list)))
            .collect();
        for (n, (range, why, later)) in lists.iter().enumerate() {
            for (_, earlier_why, earlier) in &lists[..n] {
                let Some(split) = later.split_from(earlier) else {
                    continue;
                };
                let (this, that) = if split.ends {
                    ("ends with", "starts with")
                } else {
                    ("starts with", "ends with")
                };
                let shared: Vec<String> = split.shared.iter().map(|i| format!("`{i}`")).collect();
                let join = match split.twice() {
                    Some(twice) => format!(
                        "together they stand `{twice}` before itself, so take one of them out"
                    ),
                    None => {
                        let both = *why && *earlier_why;
                        // Whether one of the two is the one list already.
                        let whole = if later.items == split.joined {
                            Some((later, earlier))
                        } else if earlier.items == split.joined {
                            Some((earlier, later))
                        } else {
                            None
                        };
                        match whole {
                            Some((all, part)) => format!(
                                "`{}` says all of it, so take `{}` out{}",
                                all.text(),
                                part.text(),
                                if both {
                                    " and give both reasons in the other's `why`"
                                } else {
                                    ""
                                }
                            ),
                            None => format!(
                                "the two are one list, so write `{}`{}",
                                lists::text(later.word, &split.joined),
                                if both {
                                    ", with both reasons in its `why`"
                                } else {
                                    ""
                                }
                            ),
                        }
                    }
                };
                self.error(
                    *range,
                    format!(
                        "`{}` {this} {}, which `{}` {that}: {join}",
                        later.text(),
                        shared.join(", "),
                        earlier.text()
                    ),
                );
            }
        }
    }

    fn statement(&mut self, expr: &Py) -> Option<Statement> {
        let (label, call, word) = self.definition(expr, STATEMENTS, "`statements`")?;
        self.unlabelled(&label, word);
        let signature = match word {
            "spacing" => sig(&["a", "b"], None, &[("times", true)], true),
            "allow_min_space" | "no_widening" => {
                sig(&[], None, &[("nets", false), ("layers", false)], true)
            }
            "no_end_pads" => sig(
                &[],
                None,
                &[("nets", false), ("layers", false), ("at", false)],
                true,
            ),
            "keep_clear" => sig(&["first"], None, &[("through", false)], true),
            "same_metal" => sig(&["devices"], None, &[("coverage", true)], true),
            "min_width" => sig(&["nets", "value"], None, &[("layers", false)], true),
            "shield" => sig(&["net"], None, &[("by", true)], true),
            "allow_unrelated_conductors" => sig(&["devices"], None, &[], true),
            "require" => sig(&["test"], None, &[], true),
            "single_cuts" => sig(&["nets"], None, &[], true),
            "left_to_right" | "top_to_bottom" => {
                sig(&[], Some("items"), &[("layers", false)], true)
            }
            "least_gap" | "exact_gap" | "max_centre_distance" => {
                sig(&["a", "b", "length"], None, &[], true)
            }
            "meet" | "line_up" => sig(&["a", "b"], None, &[], true),
            "exclude_fill" => sig(&[], Some("rows"), &[], true),
            "align_lines" => sig(&["first", "second"], Some("more"), &[], true),
            "line_at" => {
                let (spec, entry) = self.line_at_spec(call, false)?;
                let range = spec.range;
                return Some(Statement {
                    kind: StatementKind::LineAt(spec),
                    entry,
                    range,
                });
            }
            other => unreachable!("unknown statement {other}"),
        };
        let args = self.bind(call, word, &signature)?;
        if matches!(
            word,
            "allow_min_space"
                | "no_widening"
                | "no_end_pads"
                | "allow_unrelated_conductors"
                | "require"
                | "exclude_fill"
        ) && args.why.is_none()
        {
            self.error(
                args.range,
                format!("`{word}` takes `why = `, which is left out"),
            );
        }
        let what = |name: &str| format!("`{word}`'s `{name}`");
        let p = &args.positional;
        let kind = match word {
            "spacing" => {
                let a = self.formula(p[0], &what("a"));
                let b = self.formula(p[1], &what("b"));
                let times = self.formula(args.required("times"), &what("times"));
                StatementKind::Spacing {
                    a: a?,
                    b: b?,
                    times: times?,
                }
            }
            "allow_min_space" => StatementKind::AllowMinSpace {
                nets: self.optional(&args, "nets"),
                layers: self.optional(&args, "layers"),
            },
            "no_widening" => StatementKind::NoWidening {
                nets: self.optional(&args, "nets"),
                layers: self.optional(&args, "layers"),
            },
            "no_end_pads" => {
                let nets = self.optional(&args, "nets");
                let at = match args.keyword("at") {
                    Some(at) => self.released(at, nets.is_some())?,
                    None => Vec::new(),
                };
                StatementKind::NoEndPads {
                    nets,
                    layers: self.optional(&args, "layers"),
                    at,
                }
            }
            "keep_clear" => {
                let first = self.reference(p[0], &what("first"));
                let through = match given(args.keyword("through")) {
                    Some(through) => Some(self.reference(through, &what("through"))?),
                    None => None,
                };
                StatementKind::KeepClear {
                    first: first?,
                    through,
                }
            }
            "same_metal" => {
                let devices = self.formula(p[0], &what("devices"));
                let coverage = self.formula(args.required("coverage"), &what("coverage"));
                StatementKind::SameMetal {
                    devices: devices?,
                    coverage: coverage?,
                }
            }
            "min_width" => {
                let nets = self.formula(p[0], &what("nets"));
                let value = self.formula(p[1], &what("value"));
                let layers = self.optional(&args, "layers");
                StatementKind::Width {
                    nets: nets?,
                    value: value?,
                    layers,
                }
            }
            "shield" => {
                let net = self.formula(p[0], &what("net"));
                let by = self.formula(args.required("by"), &what("by"));
                StatementKind::Shield { net: net?, by: by? }
            }
            "allow_unrelated_conductors" => StatementKind::AllowUnrelatedConductors {
                devices: self.formula(p[0], &what("devices"))?,
            },
            "require" => StatementKind::Require {
                test: self.formula(p[0], &what("test"))?,
            },
            "single_cuts" => StatementKind::SingleCuts {
                nets: self.formula(p[0], &what("nets"))?,
            },
            "left_to_right" | "top_to_bottom" => self.ordered(word, &args)?,
            "least_gap" | "exact_gap" => {
                let a = self.reference(p[0], &what("a"));
                let b = self.reference(p[1], &what("b"));
                let length = self.formula(p[2], &what("length"));
                if word == "least_gap" {
                    StatementKind::LeastGap {
                        a: a?,
                        b: b?,
                        length: length?,
                    }
                } else {
                    StatementKind::ExactGap {
                        a: a?,
                        b: b?,
                        length: length?,
                    }
                }
            }
            "max_centre_distance" => {
                let a = self.reference(p[0], &what("a"));
                let b = self.reference(p[1], &what("b"));
                let length = self.formula(p[2], &what("length"));
                StatementKind::MaxCentreDistance {
                    a: a?,
                    b: b?,
                    length: length?,
                }
            }
            "meet" => {
                let a = self.met(p[0], &what("a"));
                let b = self.met(p[1], &what("b"));
                StatementKind::Meet { a: a?, b: b? }
            }
            "line_up" => {
                let a = self.lined(p[0], &what("a"));
                let b = self.lined(p[1], &what("b"));
                StatementKind::LineUp { a: a?, b: b? }
            }
            "exclude_fill" => {
                if args.rest.is_empty() {
                    return self.fail(
                        args.range,
                        "this `exclude_fill` names no row of cells, resistors, capacitors or \
                         capacitor units",
                    );
                }
                let mut rows = Vec::new();
                for row in &args.rest {
                    rows.push(self.reference(row, &what("rows"))?);
                }
                StatementKind::ExcludeFill { rows }
            }
            "align_lines" => {
                let mut lines = Vec::with_capacity(2 + args.rest.len());
                lines.push(self.line_expr(p[0], "`align_lines`'s first line")?);
                lines.push(self.line_expr(p[1], "`align_lines`'s second line")?);
                for extra in &args.rest {
                    lines.push(self.line_expr(extra, "a line in `align_lines`")?);
                }
                StatementKind::AlignLines { lines }
            }
            other => unreachable!("unknown statement {other}"),
        };
        let entry = self.entry(&args);
        Some(Statement {
            kind,
            entry,
            range: args.range,
        })
    }
}

/// What of a formula's reading is Stick's: its names' binding, its strings,
/// and the words of what a formula can't be.
impl Host for Reader<'_> {
    fn diagnostic(&mut self, diagnostic: Diagnostic) {
        self.diagnostics.push(diagnostic);
    }

    /// A formula's name in a formula or a `when`: bound above, or the
    /// diagnostic of why not.
    fn formula_name(&mut self, name: &str, range: Span) {
        // In a subcell, the name is resolved once its scope's labels are
        // known too (`resolve_local`).
        if let Some(local) = &mut self.local {
            local.named.push((name.to_string(), range, local.current));
            return;
        }
        // What each top-level formula names, which a subcell that names it
        // reads too, checked or not; and what the block's own layout names.
        if self.top.contains_key(name) {
            match &self.reading {
                Some(reading) => {
                    self.names_of
                        .entry(reading.clone())
                        .or_default()
                        .insert(name.to_string());
                }
                None if self.in_layout => {
                    self.layout_names.insert(name.to_string());
                }
                None => {}
            }
        }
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
                    format!("`{name}` is used above its binding: a formula names formulas bound above it"),
                );
            }
            None if self.defs.contains_key(name) => self.error(range, subcell_named(name)),
            None => self.unbound.push((name.to_string(), range)),
        }
    }

    fn formula_type(&self, name: &str) -> Option<Type> {
        if !self.checking {
            return None;
        }
        self.typer.formula(name).cloned()
    }

    fn references(&self) -> bool {
        true
    }

    fn string_literal(&mut self, expr: &Py, what: &str) -> Option<Spanned<String>> {
        self.string(expr, what)
    }

    fn call_refusal(&self, word: &str) -> String {
        if self.defs.contains_key(word) {
            return format!(
                "`{word}()` in a formula: a subcell is called alone, in a row of one cell, \
                 `cell({word}())`"
            );
        }
        format!(
            "`{word}(...)` in a formula: a formula calls `p()` and `pdk()` only, and a \
             definition stands where its thing does"
        )
    }

    fn label_refusal(&self) -> String {
        "`:=` in a formula: it labels a thing at a definition position, and a formula is \
         bound with `=` at the top of the file"
            .to_string()
    }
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

/// Of each node of the graph whose successors are `edges`, its strongly
/// connected component, by Kosaraju's two passes, each a depth-first search
/// on an explicit stack that visits each node and each edge once.
fn components(edges: &[BTreeSet<usize>]) -> Vec<usize> {
    let n = edges.len();
    let mut reversed: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (from, successors) in edges.iter().enumerate() {
        for &to in successors {
            reversed[to].push(from);
        }
    }
    // The nodes in the order in which the first pass finishes them.
    let mut finished: Vec<usize> = Vec::with_capacity(n);
    let mut visited = vec![false; n];
    for start in 0..n {
        if visited[start] {
            continue;
        }
        visited[start] = true;
        let mut stack: Vec<(usize, Vec<usize>)> =
            vec![(start, edges[start].iter().copied().collect())];
        while let Some((node, pending)) = stack.last_mut() {
            match pending.pop() {
                Some(next) if !visited[next] => {
                    visited[next] = true;
                    let successors = edges[next].iter().copied().collect();
                    stack.push((next, successors));
                }
                Some(_) => {}
                None => {
                    finished.push(*node);
                    stack.pop();
                }
            }
        }
    }
    let mut component = vec![usize::MAX; n];
    for (count, &start) in finished.iter().rev().enumerate() {
        if component[start] != usize::MAX {
            continue;
        }
        component[start] = count;
        let mut stack = vec![start];
        while let Some(node) = stack.pop() {
            for &next in &reversed[node] {
                if component[next] == usize::MAX {
                    component[next] = count;
                    stack.push(next);
                }
            }
        }
    }
    component
}

/// Whether `statement` is a docstring: a string literal standing alone.
fn docstring(statement: &Stmt) -> bool {
    matches!(statement, Stmt::Expr(e) if matches!(&*e.value, Py::StringLiteral(_)))
}

/// The one cell that `expr`, given to `cells`, names, as `cell` takes it: a
/// subcell's call, a part, or a literal pattern of one name.
fn lone_cell(expr: &Py) -> Option<String> {
    match expr {
        Py::Call(called) if subcell_call(called) => Some(format!("{}()", word(called)?)),
        Py::StringLiteral(literal) => {
            let text = literal.value.to_str();
            Circuit::Part.check(text, Reach::Local).ok()?;
            Some(Circuit::Part.written(text))
        }
        _ => match shape(expr) {
            Shape::Reference(Circuit::Part, Py::StringLiteral(literal)) => {
                Some(Circuit::Part.written(literal.value.to_str()))
            }
            _ => None,
        },
    }
}

/// Whether `call`, a row of cells' child, calls a subcell: a name that is no
/// word of the format, as `part(...)` is.
fn subcell_call(call: &ExprCall) -> bool {
    word(call).is_some_and(|name| !WORDS.contains(&name))
}

/// Why a formula, or a `when`, doesn't name the subcell `name`.
fn subcell_named(name: &str) -> String {
    format!(
        "`{name}` is a subcell: a formula names formulas, and a row of cells calls a subcell, \
         `cell({name}())`"
    )
}

/// The layout that stands for a `layout(...)` that doesn't read, so that the
/// reader goes on to say what else doesn't.
fn empty_layout(call: &ExprCall) -> Layout {
    Layout {
        interface: None,
        frames: Vec::new(),
        align: None,
        straps: Vec::new(),
        statements: Vec::new(),
        range: span(call.range()),
    }
}

/// `expr`, unless it is `None`: a reference position of type `Ref<K>? = None`,
/// or `[...]? = None`, takes `None` as if it weren't written.
fn given(expr: Option<&Py>) -> Option<&Py> {
    expr.filter(|expr| !matches!(expr, Py::NoneLiteral(_)))
}

/// The word of a reference to contacts that `call` calls, if it is one:
/// `contact_set`, `inner` or `outer`.
fn contacts_word(call: &ExprCall) -> Option<&str> {
    word(call).filter(|w| matches!(*w, "contact_set" | "inner" | "outer"))
}

/// `among` or `in_order`, where `expr` is a call of it, labelled or not.
fn group_word(expr: &Py) -> Option<&'static str> {
    let call = match expr {
        Py::Named(named) => &*named.value,
        other => other,
    };
    let Py::Call(call) = call else {
        return None;
    };
    ["among", "in_order"]
        .into_iter()
        .find(|w| word(call) == Some(w))
}

/// The word that `call` calls, if its function is a name.
fn word(call: &ExprCall) -> Option<&str> {
    match &*call.func {
        Py::Name(name) => Some(name.id.as_str()),
        _ => None,
    }
}

fn list_words(words: &[&str]) -> String {
    let written: Vec<String> = words.iter().map(|w| format!("`{w}(...)`")).collect();
    match written.as_slice() {
        [one] => one.clone(),
        [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
        [] => String::new(),
    }
}
