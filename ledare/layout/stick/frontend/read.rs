//! Reading: a stick diagram's text to its [`Document`], or its diagnostics
//! (stick_format.md, "Reading refuses"). Ruff's syntax tree stays in this
//! module.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ruff_python_ast::token::TokenKind;
use ruff_python_ast::{
    BoolOp, CmpOp, Expr as Py, ExprCall, Number, Operator, PySourceType, Stmt, StringFlags, UnaryOp,
};
use ruff_python_parser::parse_unchecked_source;
use ruff_text_size::{Ranged, TextRange};

use crate::diagnostic::Diagnostic;
use crate::document::kinds::{self, Kind, RefKind};
use crate::document::types::{self, FormulaType};
use crate::document::*;
use crate::schema::Schema;
use crate::typing::Typer;

/// Reads `text`, a stick diagram, against `schema`: a `Document` whose names
/// all resolve to things of the kinds that their positions allow and whose
/// formulas all type, or every diagnostic of reading, in the order of the
/// text.
pub fn read(text: &str, schema: &Schema) -> Result<Document, Vec<Diagnostic>> {
    Reader::new(text, schema, true).read()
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
    "end",
    "contact_set",
    "inner",
    "outer",
    "strap",
    "mirror_x",
    "mirror_y",
    "half_turn",
    "spacing",
    "least_spaces",
    "clear",
    "same_metal",
    "width",
    "shield",
    "allow_unrelated_conductors",
    "abut",
    "pins_at",
    "require",
    "single_cuts",
    "left_of",
    "above",
    "least_gap",
    "exact_gap",
    "cut_choices",
    "p",
    "pdk",
];

const STATEMENTS: &[&str] = &[
    "spacing",
    "least_spaces",
    "clear",
    "same_metal",
    "width",
    "shield",
    "allow_unrelated_conductors",
    "abut",
    "pins_at",
    "require",
    "single_cuts",
    "left_of",
    "above",
    "least_gap",
    "exact_gap",
    "cut_choices",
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
    /// The index of the binding being read; the number of bindings while the
    /// layout is.
    current: usize,
    /// The formulas that something uses.
    used: BTreeSet<String>,
    /// Each label's definitions: their kinds and places.
    labels: BTreeMap<String, Vec<(Kind, Span)>>,
    /// The references to labels.
    references: Vec<Reference>,
    /// The names that formulas and `when`s use and that no formula binds.
    unbound: Vec<(String, Span)>,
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
            current: 0,
            used: BTreeSet::new(),
            labels: BTreeMap::new(),
            references: Vec::new(),
            unbound: Vec::new(),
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
        let parsed = parse_unchecked_source(self.text, PySourceType::Python);
        for token in parsed.tokens().iter() {
            if token.kind() == TokenKind::Comment {
                self.error(
                    span(token.range()),
                    "a comment: a stick diagram has none, as the formatter couldn't keep it \
                     in place; a note is a `why`, which stays with its entry",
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
            if let Stmt::Assign(assign) = statement
                && let [Py::Name(name)] = assign.targets.as_slice()
            {
                self.top.entry(name.id.to_string()).or_insert(index);
            }
        }
        let mut formulas = Vec::new();
        let mut layout: Option<Layout> = None;
        for (index, statement) in body.iter().enumerate() {
            self.current = index;
            match statement {
                Stmt::Assign(assign) => {
                    if layout.is_some() {
                        self.error(
                            span(assign.range),
                            "`=` binds a formula at the top of the file, above the layout",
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
                    Py::Call(call) if word(call) == Some("layout") => {
                        if layout.is_some() {
                            self.error(span(call.range()), "a file has one `layout(...)`");
                            continue;
                        }
                        if let Some(read) = self.layout(call) {
                            layout = Some(read);
                        } else {
                            layout = Some(Layout {
                                frames: Vec::new(),
                                align: None,
                                straps: Vec::new(),
                                statements: Vec::new(),
                                range: span(call.range()),
                            });
                        }
                    }
                    other => self.error(
                        span(other.range()),
                        "a stick diagram is named formulas, `name = formula`, then \
                         `layout(...)`, and nothing else",
                    ),
                },
                other => self.error(
                    span(other.range()),
                    "a stick diagram is named formulas, `name = formula`, then `layout(...)`, \
                     and nothing else: it has no other Python statement",
                ),
            }
        }
        let end = Span::new(self.text.len() as u32, self.text.len() as u32);
        let Some(layout) = layout else {
            self.error(end, "the file ends in `layout(...)`, which it lacks");
            return Err(self.sorted());
        };
        if self.checking {
            self.check_names(&formulas);
        }
        if self.diagnostics.is_empty() {
            Ok(Document {
                schema: Arc::new(self.schema.clone()),
                formulas,
                layout,
            })
        } else {
            Err(self.sorted())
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
            let ty = self.typer.type_of(&node);
            self.diagnostics.append(&mut self.typer.diagnostics);
            self.typer.formulas.insert(name.value.clone(), ty);
        }
        Some(Binding {
            name,
            value: node,
            range,
        })
    }

    /// A formula's name in a formula or a `when`: bound above, or the
    /// diagnostic of why not.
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
                    format!("`{name}` is used above its binding: a formula names formulas bound above it"),
                );
            }
            None => self.unbound.push((name.to_string(), range)),
        }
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
            });
        }
        Ref::new(name.to_string(), range)
    }

    fn check_names(&mut self, formulas: &[Binding]) {
        let formula_names: BTreeSet<&str> =
            formulas.iter().map(|b| b.name.value.as_str()).collect();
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
                        "`{}` is a {kind}, and this position takes a {}",
                        reference.name, reference.allowed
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
            if !self.used.contains(&binding.name.value) {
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
        if self.checking
            && let Some(ty) = self.typer.type_of(&node)
            && !ty.fits(&types::expect::<T>())
        {
            self.error(
                node.range,
                format!(
                    "{what} is of type `{}`, and this formula is of type `{ty}`",
                    types::name::<T>()
                ),
            );
        }
        self.diagnostics.append(&mut self.typer.diagnostics);
        Some(Formula::new(node))
    }

    fn node(&mut self, expr: &Py) -> Option<Node> {
        let range = span(expr.range());
        let refuse = |what: &str| format!("{what} is outside the format's formulas");
        let expr = match expr {
            Py::BooleanLiteral(literal) => Expr::Bool(literal.value),
            Py::NoneLiteral(_) => Expr::None,
            Py::NumberLiteral(number) => match &number.value {
                Number::Int(int) => match int.as_i64() {
                    Some(value) => Expr::Int(value),
                    None => return self.fail(range, "an integer too large for 64 bits"),
                },
                _ => {
                    return self.fail(
                        range,
                        "a number that isn't an integer: lengths are integers, in nm",
                    );
                }
            },
            Py::StringLiteral(_) => Expr::Str(self.string(expr, "a string")?.value),
            Py::List(list) => {
                let mut values = Vec::new();
                for element in &list.elts {
                    match element {
                        Py::StringLiteral(_) => values.push(self.string(element, "a string")?),
                        other => {
                            return self.fail(
                                span(other.range()),
                                "a list in a formula holds string literals: a list whose members \
                                 differ by variant is `[...] if c else [...]`",
                            );
                        }
                    }
                }
                Expr::List(values)
            }
            Py::Name(name) => {
                self.formula_name(name.id.as_str(), range);
                Expr::Name(name.id.to_string())
            }
            Py::Call(call) => match word(call) {
                Some("pdk") if call.arguments.is_empty() => Expr::Pdk,
                Some("p") if call.arguments.is_empty() => {
                    return self.fail(
                        range,
                        "`p()` is the parameters message: a formula reads a field of it, \
                         `p().field`",
                    );
                }
                Some(name @ ("p" | "pdk")) => {
                    return self.fail(range, format!("`{name}()` takes no arguments"));
                }
                Some(name) => {
                    return self.fail(
                        range,
                        format!(
                            "`{name}(...)` in a formula: a formula calls `p()` and `pdk()` only, \
                             and a definition stands where its thing does"
                        ),
                    );
                }
                None => return self.fail(range, refuse("a call")),
            },
            Py::Attribute(_) => {
                let mut path = Vec::new();
                let mut at = expr;
                while let Py::Attribute(attribute) = at {
                    path.push(Spanned {
                        value: attribute.attr.id.to_string(),
                        range: span(attribute.attr.range),
                    });
                    at = &attribute.value;
                }
                path.reverse();
                match at {
                    Py::Call(call) if word(call) == Some("p") && call.arguments.is_empty() => {
                        Expr::Parameter(path)
                    }
                    _ => {
                        return self.fail(
                            range,
                            "an attribute that isn't a parameter's path, `p().field.field`",
                        );
                    }
                }
            }
            Py::If(conditional) => Expr::If {
                test: Box::new(self.node(&conditional.test)?),
                body: Box::new(self.node(&conditional.body)?),
                orelse: Box::new(self.node(&conditional.orelse)?),
            },
            Py::Subscript(subscript) => {
                let Py::Dict(dict) = &*subscript.value else {
                    return self.fail(
                        range,
                        "a subscript that isn't a table's, `{\"a\": x, \"b\": y}[key]`",
                    );
                };
                let mut entries = Vec::new();
                for item in &dict.items {
                    let Some(key @ Py::StringLiteral(_)) = &item.key else {
                        let at = item
                            .key
                            .as_ref()
                            .map_or(span(item.value.range()), |k| span(k.range()));
                        return self.fail(at, "a table's keys are string literals");
                    };
                    let key = self.string(key, "a table's key")?;
                    entries.push((key, self.node(&item.value)?));
                }
                entries.sort_by(|(a, _), (b, _)| a.value.cmp(&b.value));
                Expr::Table {
                    entries,
                    key: Box::new(self.node(&subscript.slice)?),
                }
            }
            Py::Dict(_) => {
                return self.fail(
                    range,
                    "a dict in a formula is a table, which its key subscripts: \
                     `{\"a\": x, \"b\": y}[key]`",
                );
            }
            Py::UnaryOp(unary) => {
                let operand = Box::new(self.node(&unary.operand)?);
                match unary.op {
                    UnaryOp::Not => Expr::Not(operand),
                    UnaryOp::USub => Expr::Neg(operand),
                    UnaryOp::UAdd => return self.fail(range, refuse("unary `+`")),
                    UnaryOp::Invert => return self.fail(range, refuse("`~`")),
                }
            }
            Py::BinOp(binary) => {
                let op = match binary.op {
                    Operator::Add => ArithOp::Add,
                    Operator::Sub => ArithOp::Sub,
                    Operator::Mult => ArithOp::Mul,
                    Operator::FloorDiv => ArithOp::FloorDiv,
                    Operator::Mod => ArithOp::Mod,
                    Operator::Div => {
                        return self
                            .fail(range, "`/`: lengths are integers, and `//` divides them");
                    }
                    other => return self.fail(range, refuse(&format!("`{}`", other.as_str()))),
                };
                Expr::Arith {
                    op,
                    left: Box::new(self.node(&binary.left)?),
                    right: Box::new(self.node(&binary.right)?),
                }
            }
            Py::Compare(compare) => {
                if compare.ops.len() != 1 {
                    return self.fail(
                        range,
                        "a chained comparison, `a < b < c`: write `a < b and b < c`",
                    );
                }
                let op = match compare.ops[0] {
                    CmpOp::Eq => CompareOp::Eq,
                    CmpOp::NotEq => CompareOp::NotEq,
                    CmpOp::Lt => CompareOp::Lt,
                    CmpOp::LtE => CompareOp::LtE,
                    CmpOp::Gt => CompareOp::Gt,
                    CmpOp::GtE => CompareOp::GtE,
                    other => return self.fail(range, refuse(&format!("`{}`", other.as_str()))),
                };
                Expr::Compare {
                    op,
                    left: Box::new(self.node(&compare.operands[0])?),
                    right: Box::new(self.node(&compare.operands[1])?),
                }
            }
            Py::BoolOp(logic) => {
                let mut operands = Vec::new();
                for value in &logic.values {
                    operands.push(self.node(value)?);
                }
                Expr::Logic {
                    op: match logic.op {
                        BoolOp::And => LogicOp::And,
                        BoolOp::Or => LogicOp::Or,
                    },
                    operands,
                }
            }
            Py::Named(_) => {
                return self.fail(
                    range,
                    "`:=` in a formula: it labels a thing at a definition position, and a \
                     formula is bound with `=` at the top of the file",
                );
            }
            Py::FString(_) | Py::TString(_) => return self.fail(range, refuse("an f-string")),
            Py::BytesLiteral(_) => return self.fail(range, refuse("a bytes literal")),
            Py::Lambda(_) => return self.fail(range, refuse("a lambda")),
            Py::ListComp(_) | Py::SetComp(_) | Py::DictComp(_) | Py::Generator(_) => {
                return self.fail(range, refuse("a comprehension"));
            }
            Py::Tuple(_) => return self.fail(range, refuse("a tuple")),
            Py::Set(_) => return self.fail(range, refuse("a set")),
            Py::Starred(_) => return self.fail(range, refuse("`*`")),
            other => return self.fail(span(other.range()), refuse("this syntax")),
        };
        Some(Node { expr, range })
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

    /// A `why`, prose: a string literal, as `string` reads it, or a block,
    /// `"""..."""`, read as its words (ledare/file_format/prose), which holds no
    /// `\` and isn't raw (stick_format.md, "Formatting").
    fn prose(&mut self, expr: &Py) -> Option<Spanned<String>> {
        const WHAT: &str = "`why`";
        let Py::StringLiteral(literal) = expr else {
            return self.string(expr, WHAT);
        };
        let part = literal.value.iter().next().expect("a string has a part");
        if literal.value.is_implicit_concatenated() || !part.flags.is_triple_quoted() {
            return self.string(expr, WHAT);
        }
        if part.flags.prefix().is_raw() {
            return self.fail(
                span(literal.range),
                format!(
                    "{WHAT} is prose, which r\"\"\"...\"\"\" doesn't write: write \"\"\"...\"\"\", \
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
                     {WHAT} as \"...\", whose escapes are exact"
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

    fn when(&mut self, expr: &Py) -> Option<When> {
        // The terms of `and`s, also of one in parentheses: `(a and b) and c`.
        fn conjuncts<'e>(expr: &'e Py, terms: &mut Vec<&'e Py>) {
            match expr {
                Py::BoolOp(logic) if logic.op == BoolOp::And => {
                    for value in &logic.values {
                        conjuncts(value, terms);
                    }
                }
                other => terms.push(other),
            }
        }
        let mut terms = Vec::new();
        conjuncts(expr, &mut terms);
        let mut read = Vec::new();
        for term in terms {
            let (negated, name) = match term {
                Py::Name(name) => (false, name),
                Py::UnaryOp(unary) if unary.op == UnaryOp::Not => match &*unary.operand {
                    Py::Name(name) => (true, name),
                    _ => {
                        return self.fail(
                            span(term.range()),
                            "a `when` is a conjunction of switches: the names of `Bool` \
                             formulas, each maybe under `not`, joined by `and`",
                        );
                    }
                },
                _ => {
                    return self.fail(
                        span(term.range()),
                        "a `when` is a conjunction of switches: the names of `Bool` formulas, \
                         each maybe under `not`, joined by `and`; bind a condition to a name at \
                         the top of the file",
                    );
                }
            };
            let switch = Spanned {
                value: name.id.to_string(),
                range: span(name.range),
            };
            self.formula_name(&switch.value, switch.range);
            if self.checking
                && let Some(Some(ty)) = self.typer.formulas.get(&switch.value)
                && !ty.is_exactly_bool()
            {
                self.error(
                    switch.range,
                    format!("`when` names switches, formulas of type `Bool`, and `{}` is of type `{ty}`", switch.value),
                );
            }
            read.push(WhenTerm {
                negated,
                switch,
                range: span(term.range()),
            });
        }
        Some(When {
            terms: read,
            range: span(expr.range()),
        })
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
                self.error(
                    span(arg.range()),
                    format!(
                        "`{word}` takes {} positional argument{}",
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
                self.error(
                    range,
                    format!("`{word}` takes `{name} = `, which is left out"),
                );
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
        self.string(expr, &format!("the net of `{word}`"))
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
                ("frames", true),
                ("align", false),
                ("straps", false),
                ("statements", false),
            ],
            false,
        );
        let args = self.bind(call, "layout", &SIG)?;
        let frames = self.each(args.keyword("frames"), "`frames`", |r, e| r.frame(e));
        let align = self.optional(&args, "align");
        let straps = self.each(args.keyword("straps"), "`straps`", |r, e| r.strap(e));
        let statements = self.each(args.keyword("statements"), "`statements`", |r, e| {
            r.statement(e)
        });
        Some(Layout {
            frames,
            align,
            straps,
            statements,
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
            false,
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
        Some(Labelled {
            label,
            thing: Frame {
                columns,
                rows,
                straps,
                symmetry,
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
                const SIG: Sig = sig(&[], Some("bands"), &[], false);
                let args = self.bind(call, word, &SIG)?;
                let mut bands = Vec::new();
                for band in &args.rest {
                    bands.push(self.reference(band, &format!("`{word}`'s band"))?);
                }
                let ends = Ends {
                    bands,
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
                ("over", false),
                ("layer", false),
                ("to", false),
                ("pin", false),
            ],
            true,
        );
        let args = self.bind(call, "column", &SIG)?;
        let net = self.net(args.positional[0], "column");
        let over = match given(args.keyword("over")) {
            Some(over) => Some(self.contact_set(over, "`column`'s `over`")?),
            None => None,
        };
        let layer = self.optional(&args, "layer");
        let to = self.optional(&args, "to");
        let pin = match args.keyword("pin") {
            Some(pin) => Some(self.pin(pin, "column")?),
            None => None,
        };
        let entry = self.entry(&args);
        Some(Column {
            net,
            over,
            layer,
            to,
            pin,
            entry,
            range: args.range,
        })
    }

    /// `pin = ...`: two names, or a formula.
    fn pin<T: FormulaType, K: RefKind>(&mut self, expr: &Py, word: &str) -> Option<Pin<T, K>> {
        if let Py::List(list) = expr
            && list.elts.iter().any(|e| matches!(e, Py::Name(_)))
        {
            let [a, b] = list.elts.as_slice() else {
                return self.fail(
                    span(list.range),
                    format!("`{word}`'s `pin = [a, b]` names two things, the ends of the pin"),
                );
            };
            let what = format!("`{word}`'s `pin`");
            let a = self.reference(a, &what);
            let b = self.reference(b, &what);
            return Some(Pin::Between {
                a: a?,
                b: b?,
                range: span(list.range),
            });
        }
        Some(Pin::Formula(
            self.formula(expr, &format!("`{word}`'s `pin`"))?,
        ))
    }

    fn rows_entry(&mut self, expr: &Py) -> Option<RowsEntry> {
        let (label, call, word) = self.definition(
            expr,
            &["row", "resistors", "capacitors", "rail", "track"],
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
        const SIG: Sig = sig(&["pattern", "body"], None, &[("turned", false)], true);
        let args = self.bind(call, "resistors", &SIG)?;
        let pattern = self.formula(args.positional[0], "`resistors`' `pattern`");
        let body = self.body(args.positional[1]);
        let turned = self.optional(&args, "turned");
        let entry = self.entry(&args);
        Some(Resistors {
            pattern: pattern?,
            body: Box::new(body?),
            turned,
            entry,
            range: args.range,
        })
    }

    fn body(&mut self, expr: &Py) -> Option<Labelled<Rail>> {
        let (label, call, _) = self.definition(expr, &["rail"], "`resistors`' `body`")?;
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
        let turned = self.optional(&args, "turned");
        let entry = self.entry(&args);
        Some(Capacitors {
            pattern: pattern?,
            contacts: contacts?,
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
                ("pin", false),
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
        let pin = match args.keyword("pin") {
            Some(pin) => Some(self.pin(pin, "rail")?),
            None => None,
        };
        let entry = self.entry(&args);
        Some(Rail {
            net,
            joins,
            contact_rows,
            width,
            ring,
            cuts,
            to,
            pin,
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
        if let Py::List(list) = expr {
            return self.fail(
                span(list.range),
                "brackets among a rail's joins: the order of a rail's joins says nothing of \
                 where they stand",
            );
        }
        self.no_part(expr, "a rail")?;
        let (label, call, word) = self.definition(expr, &["via", "contacts"], "a rail's joins")?;
        match word {
            "via" => Some(match self.via(label, call, span(expr.range()))? {
                Ok(via) => RailJoin::Via(via),
                Err(column) => RailJoin::Column(column),
            }),
            _ => {
                self.unlabelled(&label, word);
                let (of, net, cuts, range) = self.contacts_args(call)?;
                let of = self.of(of, "`contacts`' `of` on a rail")?;
                Some(RailJoin::Contacts(Contacts {
                    of,
                    net,
                    cuts,
                    parts: Vec::new(),
                    range,
                }))
            }
        }
    }

    /// `via(column, ...)`, or the bare column that a `via` without a
    /// keyword or a label is.
    fn via<K: RefKind>(
        &mut self,
        label: Option<Spanned<String>>,
        call: &ExprCall,
        range: Span,
    ) -> Option<Result<Labelled<Via>, Ref<K>>> {
        const SIG: Sig = sig(&["column"], None, &[("cuts", false)], false);
        let args = self.bind(call, "via", &SIG)?;
        let cuts = self.optional(&args, "cuts");
        if label.is_none() && cuts.is_none() {
            let Py::Name(name) = args.positional[0] else {
                self.reference::<kinds::Column>(args.positional[0], "`via`'s `column`")?;
                return None;
            };
            if self.checking {
                self.references.push(Reference {
                    name: name.id.to_string(),
                    range: span(name.range),
                    kinds: kinds::Column::KINDS,
                    allowed: kinds::Column::NAME,
                });
            }
            return Some(Err(Ref::new(name.id.to_string(), span(name.range))));
        }
        let label = self.label(label, Kind::Via);
        let column = self.reference(args.positional[0], "`via`'s `column`")?;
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
    ) -> Option<(
        &'e Py,
        Spanned<String>,
        Option<Formula<Option<types::Cuts>>>,
        Span,
    )> {
        const SIG: Sig = sig(&["of", "net"], None, &[("cuts", false)], false);
        let args = self.bind(
            call,
            if word(call) == Some("gate") {
                "gate"
            } else {
                "contacts"
            },
            &SIG,
        )?;
        let net = self.string(args.positional[1], &format!("the net of `{}`", args.word))?;
        let cuts = self.optional(&args, "cuts");
        Some((args.positional[0], net, cuts, args.range))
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
                const SIG: Sig = sig(&["of", "net"], None, &[], false);
                let args = self.bind(call, "contact_set", &SIG)?;
                let of = self.contacts_of(args.positional[0], "`contact_set`'s `of`");
                let net = self.string(args.positional[1], "the net of `contact_set`");
                return Some(ContactSet {
                    of: of?,
                    net: net?,
                    parts: Vec::new(),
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
            &[
                ("layer", false),
                ("cuts", false),
                ("to", false),
                ("pin", false),
            ],
            true,
        );
        let (label, call, _) = self.definition(expr, &["wire"], "a track's wires")?;
        let label = self.label(label, Kind::Wire);
        let args = self.bind(call, "wire", &SIG)?;
        let net = self.net(args.positional[0], "wire");
        let mut joins = Vec::new();
        for join in &args.rest {
            if let Some(join) = self.item(join, "a wire's joins", |r, e| r.join(e)) {
                joins.push(join);
            }
        }
        let layer = self.optional(&args, "layer");
        let cuts = self.optional(&args, "cuts");
        let to = self.optional(&args, "to");
        let pin = match args.keyword("pin") {
            Some(pin) => Some(self.pin(pin, "wire")?),
            None => None,
        };
        let entry = self.entry(&args);
        Some(Labelled {
            label,
            thing: Wire {
                net,
                joins,
                layer,
                cuts,
                to,
                pin,
                entry,
                range: args.range,
            },
            range: span(expr.range()),
        })
    }

    /// A join, or joins in brackets.
    fn item<J>(
        &mut self,
        expr: &Py,
        what: &str,
        mut read: impl FnMut(&mut Self, &Py) -> Option<J>,
    ) -> Option<Item<J>> {
        let Py::List(list) = expr else {
            return Some(Item::One(read(self, expr)?));
        };
        let mut joins = Vec::new();
        for element in &list.elts {
            if let Py::List(inner) = element {
                self.error(
                    span(inner.range),
                    format!("brackets inside brackets among {what}: there is one level"),
                );
                continue;
            }
            if let Py::Call(call) = element
                && word(call) == Some("end")
            {
                self.error(
                    span(call.range()),
                    "`end()` stands outside brackets, first or last among a wire's joins",
                );
                continue;
            }
            if let Some(join) = read(self, element) {
                joins.push(join);
            }
        }
        Some(Item::Group(Group {
            joins,
            range: span(list.range),
        }))
    }

    fn join(&mut self, expr: &Py) -> Option<Join> {
        if let Py::Name(name) = expr {
            return Some(Join::Column(
                self.reference_named(name.id.as_str(), span(name.range)),
            ));
        }
        let (label, call, word) = self.definition(
            expr,
            &["via", "contacts", "gate", "inner", "outer", "end"],
            "a wire's joins",
        )?;
        let range = span(expr.range());
        match word {
            "inner" | "outer" => {
                self.unlabelled(&label, word);
                self.part_join(call)
            }
            "via" => Some(match self.via(label, call, range)? {
                Ok(via) => Join::Via(via),
                Err(column) => Join::Column(column),
            }),
            "contacts" => {
                self.unlabelled(&label, word);
                Some(Join::Contacts(self.contacts(call)?))
            }
            "gate" => {
                self.unlabelled(&label, word);
                Some(Join::Gate(self.gate(call)?))
            }
            _ => {
                self.unlabelled(&label, word);
                self.bind(call, "end", &sig(&[], None, &[], false))?;
                Some(Join::End(span(call.range())))
            }
        }
    }

    fn contacts(&mut self, call: &ExprCall) -> Option<Contacts> {
        let (of, net, cuts, range) = self.contacts_args(call)?;
        let of = self.contacts_of(of, "`contacts`' `of`")?;
        Some(Contacts {
            of,
            net,
            cuts,
            parts: Vec::new(),
            range,
        })
    }

    fn gate(&mut self, call: &ExprCall) -> Option<Gate> {
        let (of, net, cuts, range) = self.contacts_args(call)?;
        let of = self.of(of, "`gate`'s `of`")?;
        Some(Gate {
            of,
            net,
            cuts,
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
                         `contacts(of, net)` or `gate(of, net)`, or a part of one"
                    ),
                );
            }
        };
        let mut join = match self::word(set) {
            Some("contacts") => Join::Contacts(self.contacts(set)?),
            Some("gate") => Join::Gate(self.gate(set)?),
            _ => self.part_join(set)?,
        };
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
                     `contacts(left(row), net)` or `gate(right(row), net)`: a part is counted \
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
            &[("layer", false), ("cuts", false)],
            true,
        );
        let (label, call, _) = self.definition(expr, &["strap"], "`straps`")?;
        self.unlabelled(&label, "strap");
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
        let entry = self.entry(&args);
        Some(Strap {
            net,
            joins,
            layer,
            cuts,
            entry,
            range: args.range,
        })
    }

    fn strap_join(&mut self, expr: &Py) -> Option<StrapJoin> {
        if let Py::Name(name) = expr {
            return Some(StrapJoin::Name(
                self.reference_named(name.id.as_str(), span(name.range)),
            ));
        }
        self.no_part(expr, "a strap")?;
        let (label, call, word) =
            self.definition(expr, &["via", "contacts", "gate"], "a strap's joins")?;
        match word {
            "via" => Some(
                match self.via::<kinds::ColumnOrRail>(label, call, span(expr.range()))? {
                    Ok(via) => StrapJoin::Via(via),
                    Err(column) => StrapJoin::Name(column),
                },
            ),
            "contacts" => {
                self.unlabelled(&label, word);
                Some(StrapJoin::Contacts(self.contacts(call)?))
            }
            _ => {
                self.unlabelled(&label, word);
                Some(StrapJoin::Gate(self.gate(call)?))
            }
        }
    }

    // Statements.

    fn nets(&mut self, expr: Option<&Py>, word: &str) -> Vec<(Spanned<String>, Spanned<String>)> {
        let Some(expr) = expr else {
            return Vec::new();
        };
        let Py::Dict(dict) = expr else {
            self.error(
                span(expr.range()),
                format!("`{word}`'s `nets` is a literal dict, `{{\"a\": \"b\"}}`"),
            );
            return Vec::new();
        };
        let mut pairs = Vec::new();
        for item in &dict.items {
            let Some(key) = &item.key else {
                self.error(span(item.value.range()), "`**` is outside the format");
                continue;
            };
            let key = self.string(key, &format!("a net in `{word}`'s `nets`"));
            let value = self.string(&item.value, &format!("a net in `{word}`'s `nets`"));
            if let (Some(key), Some(value)) = (key, value) {
                pairs.push((key, value));
            }
        }
        pairs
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
        self.unlabelled(&label, word);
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
                    &[("nets", false), ("within", false), ("about", false)],
                    true,
                );
                let args = self.bind(call, word, &SIG)?;
                let nets = self.nets(args.keyword("nets"), word);
                let within = self.within(given(args.keyword("within")), word)?;
                let about = match given(args.keyword("about")) {
                    Some(about) => Some(self.reference(about, "`mirror_y`'s `about`")?),
                    None => None,
                };
                (
                    SymmetryKind::MirrorY {
                        nets,
                        within,
                        about,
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
        let entry = self.entry(&args);
        Some(Symmetry {
            kind,
            entry,
            range: args.range,
        })
    }

    fn statement(&mut self, expr: &Py) -> Option<Statement> {
        let (label, call, word) = self.definition(expr, STATEMENTS, "`statements`")?;
        self.unlabelled(&label, word);
        let signature = match word {
            "spacing" => sig(&["a", "b"], None, &[("times", true)], true),
            "least_spaces" => sig(&[], None, &[("nets", false), ("layers", false)], true),
            "clear" => Sig {
                required: 1,
                ..sig(&["first", "last"], None, &[], true)
            },
            "same_metal" => sig(&["devices"], None, &[("coverage", true)], true),
            "width" => sig(&["nets", "value"], None, &[("layers", false)], true),
            "shield" => sig(&["net"], None, &[("by", true)], true),
            "allow_unrelated_conductors" => sig(&["devices"], None, &[], true),
            "abut" => sig(&[], Some("edges"), &[], true),
            "pins_at" => sig(&["pins"], None, &[], true),
            "require" => sig(&["test"], None, &[], true),
            "single_cuts" => sig(&["nets"], None, &[], true),
            "left_of" | "above" => sig(&["a", "b"], None, &[("layers", false)], true),
            "least_gap" | "exact_gap" => sig(&["a", "b", "length"], None, &[], true),
            _ => sig(&["mode"], None, &[], true),
        };
        let args = self.bind(call, word, &signature)?;
        if matches!(
            word,
            "least_spaces" | "allow_unrelated_conductors" | "require"
        ) && args.why.is_none()
        {
            self.error(
                args.range,
                format!("`{word}` takes `why = `, which is left out"),
            );
        }
        let what = |name: &str| format!("`{word}`'s `{name}`");
        let p = &args.positional;
        let contacts = |e: &Py| matches!(e, Py::Call(call) if contacts_word(call).is_some());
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
            "least_spaces" => StatementKind::LeastSpaces {
                nets: self.optional(&args, "nets"),
                layers: self.optional(&args, "layers"),
            },
            "clear" => {
                let first = self.reference(p[0], &what("first"));
                let last = match given(p.get(1).copied()) {
                    Some(last) => Some(self.reference(last, &what("last"))?),
                    None => None,
                };
                StatementKind::Clear {
                    first: first?,
                    last,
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
            "width" => {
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
            "abut" => {
                let mut edges = Vec::new();
                for edge in &args.rest {
                    edges.push(self.formula(edge, &what("edges"))?);
                }
                StatementKind::Abut { edges }
            }
            "pins_at" => StatementKind::PinsAt {
                pins: self.formula(p[0], &what("pins"))?,
            },
            "require" => StatementKind::Require {
                test: self.formula(p[0], &what("test"))?,
            },
            "single_cuts" => StatementKind::SingleCuts {
                nets: self.formula(p[0], &what("nets"))?,
            },
            "left_of" | "above" if p.iter().any(|e| contacts(e)) => {
                if word == "above" {
                    for e in p.iter().filter(|e| contacts(e)) {
                        self.error(
                            span(e.range()),
                            "`above` orders columns, tracks, wires and vias: contacts stand \
                             in their row, which the rows' order places, and only `left_of` \
                             takes them",
                        );
                    }
                    return None;
                }
                if contacts(p[0]) && contacts(p[1]) {
                    return self.fail(
                        args.range,
                        "`left_of` between two sets of contacts: the rows place contacts, and \
                         `left_of` orders a column against them",
                    );
                }
                if let Some(layers) = args.keyword("layers") {
                    self.error(
                        span(layers.range()),
                        "`left_of` between a column and contacts takes no `layers`: it orders \
                         the column against each contact's support, which stands for every \
                         layer",
                    );
                }
                let column_first = !contacts(p[0]);
                let (column, set, name) = if column_first {
                    (p[0], p[1], "b")
                } else {
                    (p[1], p[0], "a")
                };
                let other = if column_first { "a" } else { "b" };
                let column = self.reference(column, &what(other));
                let contacts = self.contact_set(set, &what(name));
                StatementKind::LeftOfContacts {
                    column: column?,
                    contacts: contacts?,
                    column_first,
                }
            }
            "left_of" | "above" => {
                let a = self.reference(p[0], &what("a"));
                let b = self.reference(p[1], &what("b"));
                let layers = self.optional(&args, "layers");
                if word == "left_of" {
                    StatementKind::LeftOf {
                        a: a?,
                        b: b?,
                        layers,
                    }
                } else {
                    StatementKind::Above {
                        a: a?,
                        b: b?,
                        layers,
                    }
                }
            }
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
            _ => {
                let mode = self.string(p[0], "`cut_choices`' mode")?;
                if mode.value != "heuristic" {
                    return self.fail(mode.range, "`cut_choices`' mode is \"heuristic\"");
                }
                StatementKind::CutChoices { mode }
            }
        };
        let entry = self.entry(&args);
        Some(Statement {
            kind,
            entry,
            range: args.range,
        })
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
