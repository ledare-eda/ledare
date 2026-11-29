// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Each formula's value in a variant (stick_format.md, "Formulas", and "Each
//! variant checks", its formulas).
//!
//! A variant is its parameters, a decoded message of the block's parameters
//! message, and its PDK. Formulas name no things, so nothing here resolves a
//! reference. Their semantics are Python's where the format keeps Python's
//! syntax: `and`, `or` and `x if c else y` evaluate only what they need, `//`
//! and `%` round towards minus infinity, and `==` of a value with `None` is
//! false. Integers are 64-bit, and a result beyond them fails.

use std::collections::BTreeMap;
use std::fmt;

use buffa_descriptor::reflect::{DynamicMessage, ReflectMessage, Value as Field};
use buffa_descriptor::{FieldKind, SingularKind};
use file_format::LengthError;

use crate::diagnostic::Diagnostic;
use crate::schema::{Pdk, Reading, Schema};
use crate::tree::{ArithOp, Binding, CompareOp, Expr, Formula, LogicOp, Node, Span, Spanned};
use crate::types::FormulaType;

/// A formula's value in a variant, of whatever type the formula has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// `None`: an unset field of a `T?`, or `None` written.
    None,
    /// `True` or `False`.
    Bool(bool),
    /// An integer: a length in nm, or a count.
    Int(i64),
    /// A string: an enum's value in lower case, a PDK's name, a literal.
    Str(String),
    /// A list of strings.
    List(Vec<String>),
    /// The parameters' pin placements.
    Pins(Vec<EdgePin>),
    /// A message of the parameters that is set, which a formula only tests
    /// against `None`: `p().spare != None`. One that is unset is `None`.
    Message,
}

/// A pin's placement, a `ledare.EdgePin` of the parameters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EdgePin {
    /// The port.
    pub port: String,
    /// Where the pin's centre stands along its edge, in nm.
    pub at: i64,
}

impl fmt::Display for Value {
    /// The value as a formula writes it: `None`, `True`, `3`, `"m2"`,
    /// `["a", "b"]`; a message that is set, which no formula writes, as
    /// `set`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::None => f.write_str("None"),
            Value::Bool(true) => f.write_str("True"),
            Value::Bool(false) => f.write_str("False"),
            Value::Int(value) => write!(f, "{value}"),
            Value::Str(value) => write!(f, "{value:?}"),
            Value::List(values) => write!(f, "{values:?}"),
            Value::Pins(pins) => {
                f.write_str("[")?;
                for (index, pin) in pins.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{:?} at {} nm", pin.port, pin.at)?;
                }
                f.write_str("]")
            }
            Value::Message => f.write_str("set"),
        }
    }
}

/// Where a formula's value comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// A literal: `"m2"`, `120`, `-5`, `None`, `["R1"]`.
    Literal,
    /// A parameter, `p().unit.fingers`: the fields' names.
    Parameter(Vec<String>),
    /// `pdk()`.
    Pdk,
    /// A computation: an operator, `if`, or a table.
    Computation,
}

/// A formula's value in a variant, and where it comes from. The name of a
/// formula bound above has that formula's value and source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Evaluated<T = Value> {
    /// The value.
    pub value: T,
    /// Where it comes from.
    pub source: Source,
}

/// Every formula's value in a variant: each named formula's, and each of the
/// formulas at the positions that a front end evaluated there, those of the
/// entries that exist in the variant. A formula that it didn't evaluate, as
/// one of an entry that doesn't exist there, has no value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Values {
    formulas: BTreeMap<String, Evaluated>,
    positions: BTreeMap<Span, Evaluated>,
}

impl Values {
    /// The value of the formula named `name`.
    pub fn formula(&self, name: &str) -> Option<&Evaluated> {
        self.formulas.get(name)
    }

    /// The value of the formula at a position of the file, if it was
    /// evaluated in the variant.
    pub fn get<T: FormulaType>(&self, formula: &Formula<T>) -> Option<Evaluated<T::Value>> {
        let evaluated = self.positions.get(&formula.node.range)?;
        Some(Evaluated {
            value: T::value(&evaluated.value)?,
            source: evaluated.source.clone(),
        })
    }

    /// The value of the formula at a position whose node is `node`, of
    /// whatever type it has.
    pub fn node(&self, node: &Node) -> Option<&Evaluated> {
        self.positions.get(&node.range)
    }

    /// Each named formula's value, by name.
    pub fn formulas(&self) -> impl Iterator<Item = (&str, &Evaluated)> {
        self.formulas
            .iter()
            .map(|(name, value)| (name.as_str(), value))
    }

    /// Each position's value, by the range of its formula, in the order of
    /// the text.
    pub fn positions(&self) -> impl Iterator<Item = (Span, &Evaluated)> {
        self.positions.iter().map(|(range, value)| (*range, value))
    }
}

/// A named formula's value, and the parameters that it read.
#[derive(Clone)]
struct Bound {
    evaluated: Evaluated,
    reads: Vec<(String, Value)>,
}

/// Why a variant isn't one of a schema's block, which [`Evaluator::new`]
/// refuses, and each front end words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mismatch {
    /// Its parameters are a message of another full name.
    Parameters {
        /// The full name of the parameters' message.
        given: String,
    },
    /// Its PDK is none of the block's.
    Pdk {
        /// Its PDK.
        given: Pdk,
    },
}

/// Evaluates a file's formulas in a variant, its parameters and its PDK: the
/// formulas bound at the file's top, each once, where a formula names it, and
/// the formulas at the positions that the front end gives it, of the entries
/// that exist in the variant. A formula that fails is a diagnostic at its
/// place, which [`finish`](Evaluator::finish) gives.
///
/// A file may hold scopes of its own, as a stick diagram's subcells, each
/// with formulas local to it: [`enter`](Evaluator::enter) gives the
/// evaluator a scope's formulas, which its names then name before the
/// file's, by Python's lexical rule. A formula of the file's top that it
/// evaluates names the top's alone, whatever the scope that names it binds.
pub struct Evaluator<'a> {
    bindings: &'a [Binding],
    /// The formulas of the scope entered, if any, which a name in it names
    /// before the file's.
    locals: &'a [Binding],
    /// The scope's formulas evaluated so far; `None` for one that failed.
    local_bound: BTreeMap<String, Option<Bound>>,
    /// Whether a formula of the file's top is being evaluated, whose names
    /// name the top's formulas alone.
    global: bool,
    schema: &'a Schema,
    parameters: &'a DynamicMessage,
    /// The variant's PDK; none for a format that reads no PDK.
    pdk: Option<&'a Pdk>,
    /// The named formulas evaluated so far; `None` for one that failed.
    bound: BTreeMap<String, Option<Bound>>,
    positions: BTreeMap<Span, Evaluated>,
    /// The parameters, and `pdk()`, that the formula being evaluated has
    /// read so far, each once, as `p().field` and its value.
    reads: Vec<(String, Value)>,
    diagnostics: Vec<Diagnostic>,
}

/// A formula failed, and its diagnostic is in the evaluator's.
struct Failed;

/// A formula's value, or its failure.
type Outcome = Result<Evaluated, Failed>;

impl<'a> Evaluator<'a> {
    /// An evaluator of the formulas of a file that `bindings` begins with and
    /// `schema` typed, in the variant of `parameters` on `pdk`. Or why the
    /// variant isn't one of the schema's block: its parameters a message of
    /// another name, or its PDK none of the block's.
    pub fn new(
        bindings: &'a [Binding],
        schema: &'a Schema,
        parameters: &'a DynamicMessage,
        pdk: &'a Pdk,
    ) -> Result<Evaluator<'a>, Mismatch> {
        let full_name = parameters.message_descriptor().full_name();
        if full_name != schema.parameters() {
            return Err(Mismatch::Parameters {
                given: full_name.to_string(),
            });
        }
        if !schema.pdks().contains(pdk) {
            return Err(Mismatch::Pdk { given: pdk.clone() });
        }
        Ok(Evaluator::of(bindings, schema, parameters, Some(pdk)))
    }

    /// An evaluator of the formulas of a file of a format that reads no
    /// PDK, whose front end refuses `pdk()` ([`Schema::without_pdks`]),
    /// that `bindings` begins with and `schema` typed, in the variant of
    /// `parameters`. Or why the variant isn't one of the schema's block:
    /// its parameters a message of another name.
    pub fn without_pdk(
        bindings: &'a [Binding],
        schema: &'a Schema,
        parameters: &'a DynamicMessage,
    ) -> Result<Evaluator<'a>, Mismatch> {
        let full_name = parameters.message_descriptor().full_name();
        if full_name != schema.parameters() {
            return Err(Mismatch::Parameters {
                given: full_name.to_string(),
            });
        }
        Ok(Evaluator::of(bindings, schema, parameters, None))
    }

    fn of(
        bindings: &'a [Binding],
        schema: &'a Schema,
        parameters: &'a DynamicMessage,
        pdk: Option<&'a Pdk>,
    ) -> Evaluator<'a> {
        Evaluator {
            bindings,
            locals: &[],
            local_bound: BTreeMap::new(),
            global: false,
            schema,
            parameters,
            pdk,
            bound: BTreeMap::new(),
            positions: BTreeMap::new(),
            reads: Vec::new(),
            diagnostics: Vec::new(),
        }
    }

    /// Every formula's value in the variant: each named formula's that was
    /// evaluated, and each position's. Or every formula that failed, each a
    /// diagnostic at its place, in the order of the text.
    ///
    /// A diagnostic doesn't know the variant's name, which the caller gives
    /// it: its `variants` are empty.
    pub fn finish(mut self) -> Result<Values, Vec<Diagnostic>> {
        if !self.diagnostics.is_empty() {
            // In the order of the text.
            self.diagnostics
                .sort_by_key(|diagnostic| (diagnostic.range.start, diagnostic.range.end));
            return Err(self.diagnostics);
        }
        let formulas = self
            .bound
            .into_iter()
            .filter_map(|(name, value)| Some((name, value?.evaluated)))
            .collect();
        Ok(Values {
            formulas,
            positions: self.positions,
        })
    }

    fn fail<T>(&mut self, range: Span, message: String) -> Result<T, Failed> {
        self.diagnostics.push(Diagnostic::new(range, message));
        Err(Failed)
    }

    fn read(&mut self, written: String, value: &Value) {
        if !self.reads.iter().any(|(read, _)| *read == written) {
            self.reads.push((written, value.clone()));
        }
    }

    /// Enters a scope whose formulas are `locals`, as a stick diagram's
    /// subcell's, leaving the one entered before: a name in a formula that
    /// it evaluates next names a formula of `locals` where one is bound to
    /// it, else the file's. The file's formulas keep their values; the
    /// scope's are evaluated each once while it is entered, and the
    /// [`Values`] that [`finish`](Evaluator::finish) gives hold the file's
    /// alone, and every position's.
    pub fn enter(&mut self, locals: &'a [Binding]) {
        self.locals = locals;
        self.local_bound.clear();
    }

    /// Leaves the scope entered, if any: names name the file's formulas
    /// alone again.
    pub fn leave(&mut self) {
        self.enter(&[]);
    }

    /// The value of the formula named `name`, evaluated once; `None` if it
    /// failed, or no formula is bound to `name`. In a scope that
    /// [`enter`](Evaluator::enter) entered, a formula of its own named
    /// `name` comes first, but in a formula of the file's top.
    pub fn named(&mut self, name: &str) -> Option<Evaluated> {
        let local = !self.global && self.locals.iter().any(|b| b.name.value == name);
        let cached = if local {
            self.local_bound.get(name)
        } else {
            self.bound.get(name)
        };
        if let Some(bound) = cached {
            let bound = bound.clone()?;
            for (written, value) in &bound.reads {
                self.read(written.clone(), value);
            }
            return Some(bound.evaluated);
        }
        let bindings = if local { self.locals } else { self.bindings };
        let binding = bindings.iter().find(|binding| binding.name.value == name)?;
        let outer = std::mem::take(&mut self.reads);
        let was_global = std::mem::replace(&mut self.global, !local);
        let result = self.node(&binding.value);
        self.global = was_global;
        let reads = std::mem::replace(&mut self.reads, outer);
        let bound = result.ok().map(|evaluated| Bound { evaluated, reads });
        if local {
            self.local_bound.insert(name.to_string(), bound);
        } else {
            self.bound.insert(name.to_string(), bound);
        }
        self.named(name)
    }

    /// The value of a position's formula, `node`, which the values keep;
    /// `None` if it failed.
    pub fn position(&mut self, node: &Node) -> Option<Evaluated> {
        self.reads.clear();
        let evaluated = self.node(node).ok()?;
        self.positions.insert(node.range, evaluated.clone());
        Some(evaluated)
    }

    fn node(&mut self, node: &Node) -> Outcome {
        let literal = |value| {
            Ok(Evaluated {
                value,
                source: Source::Literal,
            })
        };
        let computed = |value: Result<Value, Failed>| {
            Ok(Evaluated {
                value: value?,
                source: Source::Computation,
            })
        };
        match &node.expr {
            Expr::Bool(value) => literal(Value::Bool(*value)),
            Expr::Int(value) => literal(Value::Int(*value)),
            Expr::Str(value) => literal(Value::Str(value.clone())),
            Expr::None => literal(Value::None),
            Expr::List(values) => literal(Value::List(
                values.iter().map(|value| value.value.clone()).collect(),
            )),
            Expr::Neg(operand) if matches!(operand.expr, Expr::Int(_)) => {
                let value = self.int(operand)?;
                literal(self.checked(node, "-", value.checked_neg())?)
            }
            Expr::Name(name) => match self.named(name) {
                Some(evaluated) => Ok(evaluated),
                // Its failure is a diagnostic where it is bound.
                None => Err(Failed),
            },
            Expr::Parameter(path) => {
                let value = self.parameter(node, path)?;
                let written = path
                    .iter()
                    .map(|field| field.value.as_str())
                    .collect::<Vec<_>>();
                self.read(format!("p().{}", written.join(".")), &value);
                Ok(Evaluated {
                    value,
                    source: Source::Parameter(written.iter().map(|s| s.to_string()).collect()),
                })
            }
            Expr::Pdk => {
                let Some(pdk) = self.pdk else {
                    // A format without a PDK refuses `pdk()` where it reads one.
                    return self.fail(
                        node.range,
                        "`pdk()` has no value: the format reads no PDK".to_string(),
                    );
                };
                let value = Value::Str(pdk.as_str().to_string());
                self.read("pdk()".to_string(), &value);
                Ok(Evaluated {
                    value,
                    source: Source::Pdk,
                })
            }
            Expr::If { test, body, orelse } => {
                let chosen = if self.bool(test)? { body } else { orelse };
                computed(Ok(self.node(chosen)?.value))
            }
            Expr::Table { entries, key } => {
                let key_value = self.node(key)?.value;
                let found = entries
                    .iter()
                    .find(|(written, _)| Value::Str(written.value.clone()) == key_value);
                match found {
                    Some((_, value)) => computed(Ok(self.node(value)?.value)),
                    None => computed(self.fail(
                        node.range,
                        format!("the table has no value for its key's {key_value}"),
                    )),
                }
            }
            Expr::Not(operand) => computed(Ok(Value::Bool(!self.bool(operand)?))),
            Expr::Neg(operand) => {
                let value = self.int(operand)?;
                computed(self.checked(node, "-", value.checked_neg()))
            }
            Expr::Arith { op, left, right } => {
                let (a, b) = (self.int(left)?, self.int(right)?);
                computed(self.arith(node, *op, a, b))
            }
            Expr::Compare { op, left, right } => {
                let (a, b) = (self.node(left)?.value, self.node(right)?.value);
                computed(self.compare(node, *op, &a, &b))
            }
            Expr::Logic { op, operands } => {
                // Python's: the first operand that decides, decides.
                let decides = *op == LogicOp::Or;
                for operand in operands {
                    if self.bool(operand)? == decides {
                        return computed(Ok(Value::Bool(decides)));
                    }
                }
                computed(Ok(Value::Bool(!decides)))
            }
        }
    }

    fn bool(&mut self, node: &Node) -> Result<bool, Failed> {
        match self.node(node)?.value {
            Value::Bool(value) => Ok(value),
            other => self.fail(
                node.range,
                format!("a `Bool` is {other}, which typing refuses"),
            ),
        }
    }

    fn int(&mut self, node: &Node) -> Result<i64, Failed> {
        match self.node(node)?.value {
            Value::Int(value) => Ok(value),
            other => self.fail(
                node.range,
                format!("an `Int` is {other}, which typing refuses"),
            ),
        }
    }

    fn checked(&mut self, node: &Node, op: &str, value: Option<i64>) -> Result<Value, Failed> {
        match value {
            Some(value) => Ok(Value::Int(value)),
            None => self.fail(
                node.range,
                format!("`{op}` gives an integer beyond 64 bits"),
            ),
        }
    }

    fn arith(&mut self, node: &Node, op: ArithOp, a: i64, b: i64) -> Result<Value, Failed> {
        if matches!(op, ArithOp::FloorDiv | ArithOp::Mod) && b == 0 {
            return self.fail(
                node.range,
                format!("`{}` by zero: {a} {} 0", op.as_str(), op.as_str()),
            );
        }
        let value = match op {
            ArithOp::Add => a.checked_add(b),
            ArithOp::Sub => a.checked_sub(b),
            ArithOp::Mul => a.checked_mul(b),
            // Python's, which rounds towards minus infinity, and whose
            // remainder takes the divisor's sign.
            ArithOp::FloorDiv => a.checked_div(b).map(|quotient| {
                if a % b != 0 && ((a < 0) != (b < 0)) {
                    quotient - 1
                } else {
                    quotient
                }
            }),
            // Its remainder always fits, and `wrapping_rem` gives it where
            // the quotient wouldn't: the least integer `% -1` is 0. Adding
            // `b` to a remainder of the other sign stays between 0 and `b`.
            ArithOp::Mod => {
                let remainder = a.wrapping_rem(b);
                Some(if remainder != 0 && ((remainder < 0) != (b < 0)) {
                    remainder + b
                } else {
                    remainder
                })
            }
        };
        self.checked(node, op.as_str(), value)
    }

    fn compare(
        &mut self,
        node: &Node,
        op: CompareOp,
        a: &Value,
        b: &Value,
    ) -> Result<Value, Failed> {
        let holds = match op {
            CompareOp::Eq => a == b,
            CompareOp::NotEq => a != b,
            _ => {
                let (Value::Int(a), Value::Int(b)) = (a, b) else {
                    return self.fail(
                        node.range,
                        format!(
                            "`{}` compares {a} with {b}, which typing refuses",
                            op.as_str()
                        ),
                    );
                };
                match op {
                    CompareOp::Lt => a < b,
                    CompareOp::LtE => a <= b,
                    CompareOp::Gt => a > b,
                    _ => a >= b,
                }
            }
        };
        Ok(Value::Bool(holds))
    }

    /// The parameter at `path`: an unset scalar or enum is its default, an
    /// unset `T?` is `None`, and an unset message that is always set is read
    /// as one with every field unset, as Python reads it. A message at its
    /// end, which typing allows only where it is tested against `None`, is
    /// [`Value::Message`] where it is set and `None` where it isn't.
    fn parameter(&mut self, node: &Node, path: &[Spanned<String>]) -> Result<Value, Failed> {
        let schema = self.schema;
        let mut index = schema.root();
        let mut message = Some(self.parameters);
        let mut written = "p()".to_string();
        for (at, field) in path.iter().enumerate() {
            written = format!("{written}.{}", field.value);
            let reading = schema
                .message(index)
                .field(&field.value)
                .expect("a typed formula's parameters are its schema's fields");
            let descriptor = message.and_then(|message| {
                message
                    .message_descriptor()
                    .field_by_name(&field.value)
                    .map(|descriptor| (message, descriptor))
            });
            let set = descriptor
                .and_then(|(message, descriptor)| message.field_by_number(descriptor.number()));
            let last = at + 1 == path.len();
            let value = match (reading, set) {
                (Reading::Int { default }, None) => Value::Int(*default),
                (Reading::Int { .. }, Some(Field::I32(value))) => Value::Int((*value).into()),
                (Reading::Int { .. }, Some(Field::I64(value))) => Value::Int(*value),
                (Reading::Int { .. }, Some(Field::U32(value))) => Value::Int((*value).into()),
                (Reading::Bool { default }, None) => Value::Bool(*default),
                (Reading::Bool { .. }, Some(Field::Bool(value))) => Value::Bool(*value),
                (Reading::Str { default }, None) => Value::Str(default.clone()),
                (Reading::Str { .. }, Some(Field::String(value))) => Value::Str(value.clone()),
                (Reading::Enum { default, .. }, None) => Value::Str(default.clone()),
                (Reading::Enum { .. }, Some(Field::EnumNumber(number))) => {
                    let (message, descriptor) = descriptor.expect("a set field has a descriptor");
                    let FieldKind::Singular(SingularKind::Enum(enum_index)) = descriptor.kind()
                    else {
                        return self.fail(node.range, format!("`{written}` is no enum"));
                    };
                    let enumeration = message.pool().enumeration(enum_index);
                    match enumeration.value(*number) {
                        Some(value) => Value::Str(value.name().to_lowercase()),
                        None => {
                            return self.fail(
                                node.range,
                                format!(
                                    "`{written}` is {number}, which `{}` names no value",
                                    enumeration.full_name()
                                ),
                            );
                        }
                    }
                }
                (Reading::Length { required: false }, None) => Value::None,
                (Reading::Length { required: true }, None) => {
                    return self.fail(
                        node.range,
                        format!("`{written}` is unset, as a length is always set"),
                    );
                }
                (Reading::Length { .. }, Some(Field::Message(length))) => {
                    Value::Int(self.length(node, &format!("`{written}`"), length)?)
                }
                (Reading::Pins, None) => Value::Pins(Vec::new()),
                (Reading::Pins, Some(Field::List(items))) => {
                    let mut pins = Vec::new();
                    for item in items {
                        let Field::Message(pin) = item else {
                            return self.fail(node.range, format!("`{written}` holds no messages"));
                        };
                        pins.push(self.pin(node, &written, pin)?);
                    }
                    Value::Pins(pins)
                }
                (Reading::Message { index: next, .. }, set) if !last => {
                    index = *next;
                    message = match set {
                        Some(Field::Message(inner)) => Some(inner),
                        _ => None,
                    };
                    continue;
                }
                (Reading::Message { .. }, None) => Value::None,
                (Reading::Message { .. }, Some(Field::Message(_))) => Value::Message,
                (_, set) => {
                    return self.fail(
                        node.range,
                        format!("`{written}` reads as {set:?}, which its type doesn't hold"),
                    );
                }
            };
            return Ok(value);
        }
        self.fail(node.range, "`p()` is no value".to_string())
    }

    /// A `ledare.Length` in nm, which a diagnostic calls `what`: one in µm
    /// must be a whole number of nm, as Python's `units.length_nm` holds it.
    fn length(&mut self, node: &Node, what: &str, length: &DynamicMessage) -> Result<i64, Failed> {
        let message = match file_format::length_nm(length) {
            Ok(nm) => return Ok(nm),
            Err(LengthError::NoValue) => format!("{what} is a length with no value"),
            Err(LengthError::NotFinite(um)) => format!("{what} is {um} µm, which is no length"),
            Err(LengthError::NotWhole(um)) => {
                format!("{what} is {um} µm, which is no whole number of nm")
            }
            Err(LengthError::Beyond64Bits(um)) => {
                format!("{what} is {um} µm, a number of nm beyond 64 bits")
            }
        };
        self.fail(node.range, message)
    }

    fn pin(&mut self, node: &Node, written: &str, pin: &DynamicMessage) -> Result<EdgePin, Failed> {
        let field = |name: &str| {
            pin.message_descriptor()
                .field_by_name(name)
                .and_then(|field| pin.field_by_number(field.number()))
        };
        let port = match field("port") {
            Some(Field::String(port)) => port.clone(),
            _ => String::new(),
        };
        let at = match field("at") {
            Some(Field::Message(length)) => {
                self.length(node, &format!("the pin {port:?} of `{written}`"), length)?
            }
            _ => {
                return self.fail(
                    node.range,
                    format!("the pin {port:?} of `{written}` has no `at`, which is always set"),
                );
            }
        };
        Ok(EdgePin { port, at })
    }

    /// `require(test, why = ...)`: `test` evaluated as a position's formula,
    /// and a diagnostic at it where it fails, with its `why` and the
    /// parameters that it read.
    pub fn require(&mut self, test: &Node, why: Option<&Spanned<String>>) {
        let outer = std::mem::take(&mut self.reads);
        let result = self.position(test);
        let reads = std::mem::replace(&mut self.reads, outer);
        if let Some(Evaluated {
            value: Value::Bool(false),
            ..
        }) = result
        {
            let values: Vec<String> = reads
                .iter()
                .map(|(written, value)| match value {
                    Value::Message => format!("{written} is set"),
                    value => format!("{written} = {value}"),
                })
                .collect();
            let given = if values.is_empty() {
                String::new()
            } else {
                format!(", where {}", values.join(" and "))
            };
            let why = why.map_or(String::new(), |why| format!(": {}", why.value));
            self.diagnostics.push(Diagnostic::new(
                test.range,
                format!("this `require` fails{given}{why}"),
            ));
        }
    }
}
