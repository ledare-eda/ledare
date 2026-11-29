// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Formulas' types (stick_format.md, "Typing from the parameters'
//! descriptor"), found at reading without any variant's values.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::diagnostic::Diagnostic;
use crate::schema::{Reading, Schema};
use crate::tree::{CompareOp, Expr, LogicOp, Node, Span, Spanned};
use crate::types::{self, FormulaType};

/// What a position of a string type takes: any string, or fixed values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strings {
    /// Any string, which each variant checks (a net, a device, a pattern).
    Any,
    /// One of these values.
    Of(&'static [&'static str]),
}

/// What a formula position takes, by the kinds of values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Expect {
    /// `Bool`.
    pub bool: bool,
    /// `Int`.
    pub int: bool,
    /// `None`.
    pub none: bool,
    /// `Pins`.
    pub pins: bool,
    /// A string type.
    pub str: Option<Strings>,
    /// A list of a string type.
    pub list: Option<Strings>,
}

/// The strings that a formula of a string type may be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum StrSet {
    /// Any string: a `string` field.
    Any,
    /// One of these: literals, an enum's values, the PDKs.
    Of(BTreeSet<String>),
}

impl StrSet {
    fn union(&self, other: &StrSet) -> StrSet {
        match (self, other) {
            (StrSet::Of(a), StrSet::Of(b)) => StrSet::Of(a.union(b).cloned().collect()),
            _ => StrSet::Any,
        }
    }

    fn within(&self, strings: Strings) -> bool {
        match (self, strings) {
            (_, Strings::Any) => true,
            (StrSet::Any, Strings::Of(_)) => false,
            (StrSet::Of(values), Strings::Of(allowed)) => {
                values.iter().all(|value| allowed.contains(&value.as_str()))
            }
        }
    }

    fn of(value: &str) -> StrSet {
        StrSet::Of(BTreeSet::from([value.to_string()]))
    }
}

/// A formula's type: the kinds of values that it may compute. A union of
/// several, as `x if c else y` has, sets several.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Type {
    pub(crate) bool: bool,
    pub(crate) int: bool,
    pub(crate) none: bool,
    pub(crate) pins: bool,
    pub(crate) str: Option<StrSet>,
    pub(crate) list: Option<StrSet>,
}

impl Type {
    fn bool() -> Type {
        Type {
            bool: true,
            ..Type::default()
        }
    }

    fn int() -> Type {
        Type {
            int: true,
            ..Type::default()
        }
    }

    fn none() -> Type {
        Type {
            none: true,
            ..Type::default()
        }
    }

    fn string(set: StrSet) -> Type {
        Type {
            str: Some(set),
            ..Type::default()
        }
    }

    fn union(&self, other: &Type) -> Type {
        fn either(a: &Option<StrSet>, b: &Option<StrSet>) -> Option<StrSet> {
            match (a, b) {
                (Some(a), Some(b)) => Some(a.union(b)),
                (Some(a), None) | (None, Some(a)) => Some(a.clone()),
                (None, None) => None,
            }
        }
        Type {
            bool: self.bool || other.bool,
            int: self.int || other.int,
            none: self.none || other.none,
            pins: self.pins || other.pins,
            str: either(&self.str, &other.str),
            list: either(&self.list, &other.list),
        }
    }

    /// The type without `None`.
    fn some(&self) -> Type {
        Type {
            none: false,
            ..self.clone()
        }
    }

    /// The kinds of values that it has, `None` aside.
    fn categories(&self) -> usize {
        [
            self.bool,
            self.int,
            self.pins,
            self.str.is_some(),
            self.list.is_some(),
        ]
        .iter()
        .filter(|set| **set)
        .count()
    }

    /// Whether it is `Bool` and nothing else.
    pub fn is_exactly_bool(&self) -> bool {
        *self == Type::bool()
    }

    fn is_exactly_int(&self) -> bool {
        *self == Type::int()
    }

    /// Whether a formula of this type fits a position that takes `expect`.
    pub fn fits(&self, expect: &Expect) -> bool {
        fn strings(set: &Option<StrSet>, expect: Option<Strings>) -> bool {
            match (set, expect) {
                (None, _) => true,
                (Some(_), None) => false,
                (Some(set), Some(strings)) => set.within(strings),
            }
        }
        (!self.bool || expect.bool)
            && (!self.int || expect.int)
            && (!self.none || expect.none)
            && (!self.pins || expect.pins)
            && strings(&self.str, expect.str)
            && strings(&self.list, expect.list)
    }
}

fn write_strings(set: &StrSet, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match set {
        StrSet::Any => f.write_str("Str"),
        StrSet::Of(values) if values.is_empty() => f.write_str("nothing"),
        StrSet::Of(values) => {
            for (index, value) in values.iter().enumerate() {
                if index > 0 {
                    f.write_str(" | ")?;
                }
                write!(f, "{value:?}")?;
            }
            Ok(())
        }
    }
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts: Vec<String> = Vec::new();
        if self.bool {
            parts.push("Bool".to_string());
        }
        if self.int {
            parts.push("Int".to_string());
        }
        if let Some(set) = &self.str {
            parts.push(format!("{}", DisplayStrings(set)));
        }
        if let Some(set) = &self.list {
            parts.push(format!("List[{}]", DisplayStrings(set)));
        }
        if self.pins {
            parts.push("Pins".to_string());
        }
        match (parts.len(), self.none) {
            (0, _) => f.write_str("None"),
            (1, true) if self.str.is_none() => write!(f, "{}?", parts[0]),
            (_, true) => write!(f, "{} | None", parts.join(" | ")),
            (_, false) => f.write_str(&parts.join(" | ")),
        }
    }
}

struct DisplayStrings<'a>(&'a StrSet);

impl fmt::Display for DisplayStrings<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_strings(self.0, f)
    }
}

/// What a test tells of a value that may be `None`: a parameter's path, or a
/// formula's name.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Key {
    Parameter(Vec<String>),
    Name(String),
}

/// What a formula's caller says holds where it is read: the values, a
/// parameter by its path or a formula by its name, that a test there says
/// are not `None` (stick_format.md, "Typing from the parameters'
/// descriptor"). The typing of a position's formula narrows each of them,
/// as the right side of an `and` is narrowed by its left side: a `T?` is its
/// `T`, and a message that may be unset has fields. A stick diagram's front
/// end gives none; a drawn schematic's gives what an entry's `when` says
/// holds (proposals/done/schematic_format.md, "What a file reads").
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Holds {
    keys: Vec<Key>,
}

impl Holds {
    /// What holds where `test`, a formula of `Bool`, is `truth`: that `x`
    /// is not `None` where `x != None` holds or `x == None` fails, through
    /// `not`, `and` where it holds and `or` where it fails.
    pub fn of(test: &Node, truth: bool) -> Holds {
        Holds {
            keys: not_none(test, truth),
        }
    }

    /// What holds where both `self` and `other` do.
    pub fn and(mut self, other: Holds) -> Holds {
        for key in other.keys {
            if !self.keys.contains(&key) {
                self.keys.push(key);
            }
        }
        self
    }

    /// Whether it says that the parameter at `path`, its fields' names from
    /// the parameters message, is set.
    pub fn parameter(&self, path: &[String]) -> bool {
        self.keys
            .iter()
            .any(|key| matches!(key, Key::Parameter(at) if at == path))
    }
}

/// How a parameter's path reads: a value of a type, or a message, which a
/// formula reads a field of, or tests against `None` where it may be unset.
enum Read {
    Value(Type),
    Message { required: bool },
}

/// `p()` and the fields of `path`, as written: `p().unit.fingers`.
fn written(path: &[Spanned<String>]) -> String {
    let mut text = "p()".to_string();
    for field in path {
        text.push('.');
        text.push_str(&field.value);
    }
    text
}

fn key(node: &Node) -> Option<Key> {
    match &node.expr {
        Expr::Parameter(path) => Some(Key::Parameter(
            path.iter().map(|field| field.value.clone()).collect(),
        )),
        Expr::Name(name) => Some(Key::Name(name.clone())),
        _ => None,
    }
}

/// The values that are not `None` where `node` is `truth`: `x != None` where
/// it holds, `x == None` where it fails, through `and`, `or` and `not`.
fn not_none(node: &Node, truth: bool) -> Vec<Key> {
    match &node.expr {
        Expr::Compare { op, left, right } => {
            let tested = match (&left.expr, &right.expr) {
                (_, Expr::None) => key(left),
                (Expr::None, _) => key(right),
                _ => None,
            };
            match (tested, op, truth) {
                (Some(key), CompareOp::NotEq, true) | (Some(key), CompareOp::Eq, false) => {
                    vec![key]
                }
                _ => Vec::new(),
            }
        }
        Expr::Not(operand) => not_none(operand, !truth),
        Expr::Logic { op, operands }
            if (*op == LogicOp::And && truth) || (*op == LogicOp::Or && !truth) =>
        {
            operands
                .iter()
                .flat_map(|operand| not_none(operand, truth))
                .collect()
        }
        _ => Vec::new(),
    }
}

/// Types formulas against a schema and the formulas bound above: a front end
/// gives it each binding at the top of its file, in order, then each formula
/// at a position, and takes the diagnostics of those that don't type. A
/// copy of it types a scope of the file's own, as a stick diagram's
/// subcell, whose formulas' types it binds over the file's.
#[derive(Clone)]
pub struct Typer<'a> {
    schema: &'a Schema,
    /// The types of the formulas bound so far; `None` for one that failed.
    formulas: BTreeMap<String, Option<Type>>,
    /// The values known not to be `None` where the formula being typed is.
    narrowed: Vec<Key>,
    diagnostics: Vec<Diagnostic>,
}

impl<'a> Typer<'a> {
    /// A typer of formulas that read `schema`, with no formula bound yet.
    pub fn new(schema: &'a Schema) -> Typer<'a> {
        Typer {
            schema,
            formulas: BTreeMap::new(),
            narrowed: Vec::new(),
            diagnostics: Vec::new(),
        }
    }

    /// Types `node`, the formula that `name` is bound to, which the formulas
    /// typed after it may name.
    pub fn bind(&mut self, name: &str, node: &Node) {
        let ty = self.type_of(node);
        self.formulas.insert(name.to_string(), ty);
    }

    /// The type of the formula bound to `name`: `None` where none is, or it
    /// has none.
    pub fn formula(&self, name: &str) -> Option<&Type> {
        self.formulas.get(name)?.as_ref()
    }

    /// Types `node`, the formula at a position of type `T` that a diagnostic
    /// calls `what`: a diagnostic of why it has no type, or of the type that
    /// doesn't fit `T`.
    pub fn position<T: FormulaType>(&mut self, node: &Node, what: &str) {
        self.position_where::<T>(node, what, &Holds::default());
    }

    /// Types `node`, the formula at a position of type `T` that a diagnostic
    /// calls `what`, where its caller says that `holds` does: so a value
    /// that it says is not `None` is narrowed there, as on the right side of
    /// an `and` whose left side says so.
    pub fn position_where<T: FormulaType>(&mut self, node: &Node, what: &str, holds: &Holds) {
        let depth = self.narrowed.len();
        self.narrowed.extend(holds.keys.iter().cloned());
        let ty = self.type_of(node);
        self.narrowed.truncate(depth);
        if let Some(ty) = ty
            && !ty.fits(&types::expect::<T>())
        {
            self.diagnostics.push(Diagnostic::new(
                node.range,
                format!(
                    "{what} is of type `{}`, and this formula is of type `{ty}`",
                    types::name::<T>()
                ),
            ));
        }
    }

    /// The diagnostics of the formulas typed since they were last taken.
    pub fn take_diagnostics(&mut self) -> Vec<Diagnostic> {
        std::mem::take(&mut self.diagnostics)
    }

    fn error<T>(&mut self, node: &Node, message: String) -> Option<T> {
        self.diagnostics.push(Diagnostic::new(node.range, message));
        None
    }

    /// Types `node` where `keys` are not `None`.
    fn under(&mut self, keys: Vec<Key>, node: &Node) -> Option<Type> {
        let depth = self.narrowed.len();
        self.narrowed.extend(keys);
        let ty = self.type_of(node);
        self.narrowed.truncate(depth);
        ty
    }

    fn narrow(&self, node: &Node, ty: Type) -> Type {
        match key(node) {
            Some(key) if self.narrowed.contains(&key) => ty.some(),
            _ => ty,
        }
    }

    /// The type of `node`, or `None` after a diagnostic of why it has none.
    pub fn type_of(&mut self, node: &Node) -> Option<Type> {
        match &node.expr {
            Expr::Bool(_) => Some(Type::bool()),
            Expr::Int(_) => Some(Type::int()),
            Expr::Str(value) => Some(Type::string(StrSet::of(value))),
            Expr::None => Some(Type::none()),
            Expr::List(values) => Some(Type {
                list: Some(StrSet::Of(
                    values.iter().map(|value| value.value.clone()).collect(),
                )),
                ..Type::default()
            }),
            // A name that isn't a formula bound above is the reader's diagnostic.
            Expr::Name(name) => {
                let ty = self.formulas.get(name).cloned().flatten()?;
                Some(self.narrow(node, ty))
            }
            Expr::Parameter(path) => match self.parameter(node, path)? {
                Read::Value(ty) => Some(self.narrow(node, ty)),
                Read::Message { required: true } => self.error(
                    node,
                    format!(
                        "`{}` is a message: a formula reads a field of it",
                        written(path)
                    ),
                ),
                Read::Message { required: false } => {
                    let at = written(path);
                    self.error(
                        node,
                        format!(
                            "`{at}` is a message that may be unset: a formula reads a field of \
                             it where a test says that it is set, or tests whether it is, \
                             `{at} != None`"
                        ),
                    )
                }
            },
            Expr::Pdk => Some(Type::string(StrSet::Of(
                self.schema
                    .pdks()
                    .iter()
                    .map(|pdk| pdk.as_str().to_string())
                    .collect(),
            ))),
            Expr::If { test, body, orelse } => {
                let test_type = self.type_of(test)?;
                if !test_type.is_exactly_bool() {
                    return self.error(
                        test,
                        format!("the condition of `if` is a `Bool`, not of type `{test_type}`"),
                    );
                }
                let body = self.under(not_none(test, true), body);
                let orelse = self.under(not_none(test, false), orelse);
                Some(body?.union(&orelse?))
            }
            Expr::Table { entries, key } => self.table(node, entries, key),
            Expr::Not(operand) => {
                let ty = self.type_of(operand)?;
                if !ty.is_exactly_bool() {
                    return self
                        .error(operand, format!("`not` takes a `Bool`, not of type `{ty}`"));
                }
                Some(Type::bool())
            }
            Expr::Neg(operand) => {
                let ty = self.type_of(operand)?;
                if !ty.is_exactly_int() {
                    return self.error(operand, format!("`-` takes an `Int`, not of type `{ty}`"));
                }
                Some(Type::int())
            }
            Expr::Arith { op, left, right } => {
                let (left_type, right_type) = (self.type_of(left), self.type_of(right));
                let (left_type, right_type) = (left_type?, right_type?);
                for (side, ty) in [(left, &left_type), (right, &right_type)] {
                    if !ty.is_exactly_int() {
                        return self.error(
                            side,
                            format!("`{}` takes `Int`s, not of type `{ty}`", op.as_str()),
                        );
                    }
                }
                Some(Type::int())
            }
            Expr::Compare { op, left, right } => self.compare(*op, left, right),
            Expr::Logic { op, operands } => {
                let mut known = Vec::new();
                let mut failed = false;
                for operand in operands {
                    match self.under(known.clone(), operand) {
                        Some(ty) if ty.is_exactly_bool() => {}
                        Some(ty) => {
                            self.error::<Type>(
                                operand,
                                format!("`{}` takes `Bool`s, not of type `{ty}`", op.as_str()),
                            );
                            failed = true;
                        }
                        None => failed = true,
                    }
                    known.extend(not_none(operand, *op == LogicOp::And));
                }
                (!failed).then(Type::bool)
            }
        }
    }

    /// How the parameter at `path`, `node`, reads: a value of its type, or a
    /// message at its end. Each message along it is one that is always set,
    /// or one that what holds where it is read says is set.
    fn parameter(&mut self, node: &Node, path: &[Spanned<String>]) -> Option<Read> {
        let mut message = self.schema.root();
        let mut written = "p()".to_string();
        for (index, field) in path.iter().enumerate() {
            let last = index + 1 == path.len();
            let Some(reading) = self.schema.message(message).field(&field.value) else {
                let full_name = self.schema.message(message).full_name.clone();
                self.diagnostics.push(Diagnostic::new(
                    field.range,
                    format!(
                        "`{written}`, a `{full_name}`, has no field `{}`",
                        field.value
                    ),
                ));
                return None;
            };
            written = format!("{written}.{}", field.value);
            let ty = match reading {
                Reading::Int { .. } => Type::int(),
                Reading::Bool { .. } => Type::bool(),
                Reading::Str { .. } => Type::string(StrSet::Any),
                Reading::Enum { values, .. } => {
                    Type::string(StrSet::Of(values.iter().cloned().collect()))
                }
                Reading::Length { required } => Type {
                    none: !required,
                    ..Type::int()
                },
                Reading::Pins => Type {
                    pins: true,
                    ..Type::default()
                },
                Reading::Message {
                    index: inner,
                    required,
                } => {
                    if last {
                        return Some(Read::Message {
                            required: *required,
                        });
                    }
                    let set = Key::Parameter(
                        path[..=index]
                            .iter()
                            .map(|field| field.value.clone())
                            .collect(),
                    );
                    if !required && !self.narrowed.contains(&set) {
                        return self.error(
                            node,
                            format!(
                                "`{written}` may be unset, and a `T?` has no fields: a formula \
                                 reads a field of it where a test says that it is set, as on the \
                                 right of `{written} != None and ...`"
                            ),
                        );
                    }
                    message = *inner;
                    continue;
                }
                Reading::Unreadable { what } => {
                    return self.error(
                        node,
                        format!("`{written}` is {what}, which a formula can't read"),
                    );
                }
            };
            if !last {
                return self.error(
                    node,
                    format!("`{written}` is of type `{ty}`, which has no fields"),
                );
            }
            return Some(Read::Value(ty));
        }
        self.error(
            node,
            "`p()` is the parameters message: a formula reads a field of it".into(),
        )
    }

    fn table(
        &mut self,
        node: &Node,
        entries: &[(Spanned<String>, Node)],
        key: &Node,
    ) -> Option<Type> {
        let key_type = self.type_of(key)?;
        let values = match &key_type {
            Type {
                str: Some(StrSet::Of(values)),
                ..
            } if key_type.categories() == 1 && !key_type.none => values.clone(),
            _ => {
                return self.error(
                    key,
                    format!(
                        "a table's key is of a string type with fixed values, not of type `{key_type}`: \
                         a `Bool` is `x if c else y`, and an `Int` or a `Str` has no list of \
                         values to cover"
                    ),
                );
            }
        };
        let mut failed = false;
        let mut seen = BTreeSet::new();
        for (written, _) in entries {
            if !seen.insert(written.value.clone()) {
                self.diagnostics.push(Diagnostic::new(
                    written.range,
                    format!("the table names {:?} twice", written.value),
                ));
                failed = true;
            } else if !values.contains(&written.value) {
                self.diagnostics.push(Diagnostic::new(
                    written.range,
                    format!(
                        "the table's key, of type `{key_type}`, can't be {:?}",
                        written.value
                    ),
                ));
                failed = true;
            }
        }
        let missing: Vec<String> = values
            .iter()
            .filter(|value| !seen.contains(*value))
            .map(|value| format!("{value:?}"))
            .collect();
        if !missing.is_empty() {
            self.diagnostics.push(Diagnostic::new(
                node.range,
                format!(
                    "the table leaves out {}, which its key can be: a table names every value \
                     of its key",
                    missing.join(", ")
                ),
            ));
            failed = true;
        }
        let mut ty: Option<Type> = None;
        for (_, value) in entries {
            match self.type_of(value) {
                Some(value_type) => {
                    ty = Some(match ty {
                        Some(ty) => ty.union(&value_type),
                        None => value_type,
                    });
                }
                None => failed = true,
            }
        }
        if failed { None } else { ty }
    }

    fn compare(&mut self, op: CompareOp, left: &Node, right: &Node) -> Option<Type> {
        // A message that may be unset, tested against `None`: whether it is
        // set. One that is always set has nothing to test.
        let tested = match (&left.expr, &right.expr) {
            (Expr::Parameter(path), Expr::None) => Some((left, path)),
            (Expr::None, Expr::Parameter(path)) => Some((right, path)),
            _ => None,
        };
        if matches!(op, CompareOp::Eq | CompareOp::NotEq)
            && let Some((side, path)) = tested
        {
            match self.parameter(side, path)? {
                Read::Message { required: false } => return Some(Type::bool()),
                Read::Message { required: true } => {
                    return self.error(
                        side,
                        format!(
                            "`{}` is a message marked LEGACY_REQUIRED, which is always set: \
                             `{}` tests whether a message that may be unset is set",
                            written(path),
                            op.as_str()
                        ),
                    );
                }
                Read::Value(_) => {}
            }
        }
        let (left_type, right_type) = (self.type_of(left), self.type_of(right));
        let (left_type, right_type) = (left_type?, right_type?);
        if matches!(op, CompareOp::Eq | CompareOp::NotEq) {
            let fits = match (left_type == Type::none(), right_type == Type::none()) {
                (true, true) => false,
                (true, false) => right_type.none,
                (false, true) => left_type.none,
                (false, false) => {
                    let (a, b) = (left_type.some(), right_type.some());
                    a.categories() == 1
                        && b.categories() == 1
                        && !a.pins
                        && match (&a, &b) {
                            (
                                Type {
                                    str: Some(StrSet::Of(x)),
                                    ..
                                },
                                Type {
                                    str: Some(StrSet::Of(y)),
                                    ..
                                },
                            ) => !x.is_disjoint(y),
                            _ => {
                                a.bool == b.bool
                                    && a.int == b.int
                                    && a.str.is_some() == b.str.is_some()
                                    && a.list.is_some() == b.list.is_some()
                            }
                        }
                }
            };
            let range = Span::new(left.range.start, right.range.end);
            if left_type == Type::none() && right_type == Type::none() {
                self.diagnostics.push(Diagnostic::new(
                    range,
                    format!("`{}` compares `None` with `None`", op.as_str()),
                ));
                return None;
            }
            if !fits {
                self.diagnostics.push(Diagnostic::new(
                    range,
                    format!(
                        "`{}` compares two sides of one type, or a `T?` with `None`, and no \
                         value of `{left_type}` is one of `{right_type}`",
                        op.as_str()
                    ),
                ));
                return None;
            }
            return Some(Type::bool());
        }
        for (side, ty) in [(left, &left_type), (right, &right_type)] {
            if !ty.is_exactly_int() {
                return self.error(
                    side,
                    format!("`{}` takes `Int`s, not of type `{ty}`", op.as_str()),
                );
            }
        }
        Some(Type::bool())
    }
}
