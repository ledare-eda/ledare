//! Each variant's values: its switches, and every formula's value
//! (stick_format.md, "Formulas", and "Each variant checks", its formulas).
//!
//! A variant is its parameters, a decoded message of the block's parameters
//! message, and its PDK. Formulas name no things, so nothing here resolves a
//! reference. Their semantics are Python's where the format keeps Python's
//! syntax: `and`, `or` and `x if c else y` evaluate only what they need, `//`
//! and `%` round towards minus infinity, and `==` of a value with `None` is
//! false. Integers are 64-bit, and a result beyond them fails.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use buffa_descriptor::reflect::{DynamicMessage, ReflectMessage, Value as Field};
use buffa_descriptor::{FieldKind, SingularKind};
use file_format::LengthError;

use crate::diagnostic::Diagnostic;
use crate::document::types::FormulaType;
use crate::document::*;
use crate::schema::{Pdk, Reading};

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
    /// `["a", "b"]`.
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
/// formulas that the entries that exist in the variant write. A formula of an
/// entry that doesn't exist there, by its `when` or an enclosing entry's, has
/// no value.
///
/// A keyword's `None` is as if it weren't written, so where a keyword that
/// may be left out (`F<T>? = default`) is `None`, its default holds; and a
/// statement whose `F<T?>` with no default is `None`, a `width`'s value or a
/// gap's length, doesn't exist in the variant (stick_format.md,
/// "Signatures"). The defaults are the reader's of the values.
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

    /// The value of the formula at a position of the document, if its entry
    /// exists in the variant.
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

/// Each switch's value in a variant, and so each entry's presence. A switch
/// is a formula of type `Bool` that a `when` names (stick_format.md,
/// "Switches"). One that fails to evaluate is unknown, and its failure is
/// [`evaluate`]'s diagnostic.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Switches {
    values: BTreeMap<String, Option<bool>>,
}

impl Switches {
    /// The switch `name`'s value: `None` where it is unknown, or isn't a
    /// switch.
    pub fn get(&self, name: &str) -> Option<bool> {
        self.values.get(name).copied().flatten()
    }

    /// Each switch, by name, and its value: `None` where it is unknown.
    pub fn iter(&self) -> impl Iterator<Item = (&str, Option<bool>)> {
        self.values
            .iter()
            .map(|(name, value)| (name.as_str(), *value))
    }

    /// Whether `when` holds: `None` where it is unknown, as a switch that it
    /// needs is.
    pub fn holds(&self, when: &When) -> Option<bool> {
        let mut known = true;
        for term in &when.terms {
            match self.get(&term.switch.value) {
                Some(value) if value == term.negated => return Some(false),
                Some(_) => {}
                None => known = false,
            }
        }
        known.then_some(true)
    }

    /// Whether an entry exists, by its own `when`: `None` where it is
    /// unknown. An entry within another, a wire of a track or a track of a
    /// row, exists only where the other does too.
    pub fn exists(&self, entry: &Entry) -> Option<bool> {
        entry
            .when
            .as_ref()
            .map_or(Some(true), |when| self.holds(when))
    }
}

/// Each switch's value in the variant of `parameters` on `pdk`: what `when`s
/// name, so whether each entry exists. It never fails: a switch that fails to
/// evaluate is unknown, and [`evaluate`] says why.
pub fn switches(document: &Document, parameters: &DynamicMessage, pdk: Pdk) -> Switches {
    let mut names = BTreeSet::new();
    walk_whens(&document.layout, &mut |when| {
        names.extend(when.terms.iter().map(|term| term.switch.value.clone()));
    });
    let mut evaluator = Evaluator::new(document, parameters, &pdk);
    if !evaluator.fits() {
        return Switches {
            values: names.into_iter().map(|name| (name, None)).collect(),
        };
    }
    let values = names
        .into_iter()
        .map(|name| {
            let value = match evaluator.named(&name) {
                Some(Evaluated {
                    value: Value::Bool(value),
                    ..
                }) => Some(value),
                _ => None,
            };
            (name, value)
        })
        .collect();
    Switches { values }
}

/// Every formula's value in the variant of `parameters` on `pdk`: each named
/// formula's, and each formula's of the entries that exist there. Or every
/// formula that fails in it, each a diagnostic at its place: a `require`
/// that doesn't hold, with its `why` and the values of the parameters that
/// it reads; `//` or `%` by zero; a result beyond 64-bit integers; a length
/// that is unset, or in µm not a whole number of nm; an enum's number that
/// its enum doesn't name.
///
/// A diagnostic doesn't know the variant's name, which the caller gives it:
/// its `variants` are empty.
pub fn evaluate(
    document: &Document,
    parameters: &DynamicMessage,
    pdk: Pdk,
) -> Result<Values, Vec<Diagnostic>> {
    let switches = switches(document, parameters, pdk.clone());
    let mut evaluator = Evaluator::new(document, parameters, &pdk);
    if !evaluator.fits() {
        return Err(evaluator.diagnostics);
    }
    for binding in &document.formulas {
        evaluator.named(&binding.name.value);
    }
    let mut walker = Walker {
        evaluator: &mut evaluator,
        switches: &switches,
    };
    walker.layout(&document.layout);
    if !evaluator.diagnostics.is_empty() {
        // In the order of the text.
        evaluator
            .diagnostics
            .sort_by_key(|diagnostic| (diagnostic.range.start, diagnostic.range.end));
        return Err(evaluator.diagnostics);
    }
    let formulas = evaluator
        .bindings
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?.evaluated)))
        .collect();
    Ok(Values {
        formulas,
        positions: evaluator.positions,
    })
}

/// A named formula's value, and the parameters that it read.
#[derive(Clone)]
struct Bound {
    evaluated: Evaluated,
    reads: Vec<(String, Value)>,
}

struct Evaluator<'a> {
    document: &'a Document,
    parameters: &'a DynamicMessage,
    pdk: &'a Pdk,
    /// The named formulas evaluated so far; `None` for one that failed.
    bindings: BTreeMap<String, Option<Bound>>,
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
    fn new(document: &'a Document, parameters: &'a DynamicMessage, pdk: &'a Pdk) -> Evaluator<'a> {
        Evaluator {
            document,
            parameters,
            pdk,
            bindings: BTreeMap::new(),
            positions: BTreeMap::new(),
            reads: Vec::new(),
            diagnostics: Vec::new(),
        }
    }

    /// Whether the variant is one of the document's block: its parameters a
    /// message of the schema's, its PDK one of the block's. A diagnostic of
    /// no place says why not.
    fn fits(&mut self) -> bool {
        let schema = &self.document.schema;
        let full_name = self.parameters.message_descriptor().full_name();
        if full_name != schema.parameters() {
            self.diagnostics.push(Diagnostic::new(
                Span::default(),
                format!(
                    "the parameters are a `{full_name}`, where the diagram's block's are a `{}`",
                    schema.parameters()
                ),
            ));
            return false;
        }
        if !schema.pdks().contains(self.pdk) {
            let pdks: Vec<&str> = schema.pdks().iter().map(Pdk::as_str).collect();
            self.diagnostics.push(Diagnostic::new(
                Span::default(),
                format!(
                    "the diagram's block has no PDK {:?}: its PDKs are {}",
                    self.pdk.as_str(),
                    pdks.join(", ")
                ),
            ));
            return false;
        }
        true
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

    /// The value of the formula named `name`, evaluated once; `None` if it
    /// failed.
    fn named(&mut self, name: &str) -> Option<Evaluated> {
        if let Some(bound) = self.bindings.get(name) {
            let bound = bound.clone()?;
            for (written, value) in &bound.reads {
                self.read(written.clone(), value);
            }
            return Some(bound.evaluated);
        }
        let document = self.document;
        let binding = document
            .formulas
            .iter()
            .find(|binding| binding.name.value == name)?;
        let outer = std::mem::take(&mut self.reads);
        let result = self.node(&binding.value);
        let reads = std::mem::replace(&mut self.reads, outer);
        let bound = result.ok().map(|evaluated| Bound { evaluated, reads });
        self.bindings.insert(name.to_string(), bound);
        self.named(name)
    }

    /// The value of a position's formula, which the values keep.
    fn position(&mut self, node: &Node) -> Outcome {
        self.reads.clear();
        let evaluated = self.node(node)?;
        self.positions.insert(node.range, evaluated.clone());
        Ok(evaluated)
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
                let value = Value::Str(self.pdk.as_str().to_string());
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
    /// as one with every field unset, as Python reads it.
    fn parameter(&mut self, node: &Node, path: &[Spanned<String>]) -> Result<Value, Failed> {
        let schema = &self.document.schema;
        let mut index = schema.root();
        let mut message = Some(self.parameters);
        let mut written = "p()".to_string();
        for (at, field) in path.iter().enumerate() {
            written = format!("{written}.{}", field.value);
            let reading = schema
                .message(index)
                .field(&field.value)
                .expect("a document's parameters are its schema's fields");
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

    /// `require(test, why = ...)`: a diagnostic at the test where it fails,
    /// with its `why` and the parameters that it read.
    fn require(&mut self, test: &Node, why: Option<&Spanned<String>>) {
        let outer = std::mem::take(&mut self.reads);
        let result = self.position(test);
        let reads = std::mem::replace(&mut self.reads, outer);
        if let Ok(Evaluated {
            value: Value::Bool(false),
            ..
        }) = result
        {
            let values: Vec<String> = reads
                .iter()
                .map(|(written, value)| format!("{written} = {value}"))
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

/// Visits each formula of the entries that exist.
struct Walker<'e, 'a> {
    evaluator: &'e mut Evaluator<'a>,
    switches: &'e Switches,
}

impl Walker<'_, '_> {
    fn exists(&self, entry: &Entry) -> bool {
        self.switches.exists(entry) == Some(true)
    }

    fn formula<T>(&mut self, formula: &Formula<T>) {
        let _ = self.evaluator.position(&formula.node);
    }

    fn optional<T>(&mut self, formula: &Option<Formula<T>>) {
        if let Some(formula) = formula {
            self.formula(formula);
        }
    }

    fn pin<T, K>(&mut self, pin: &Option<Pin<T, K>>) {
        if let Some(Pin::Formula(formula)) = pin {
            self.formula(formula);
        }
    }

    fn layout(&mut self, layout: &Layout) {
        self.optional(&layout.align);
        for frame in &layout.frames {
            self.frame(&frame.thing);
        }
        for strap in &layout.straps {
            self.strap(strap);
        }
        for statement in &layout.statements {
            self.statement(statement);
        }
    }

    fn frame(&mut self, frame: &Frame) {
        for entry in &frame.columns {
            if let ColumnsEntry::Column(column) = entry {
                let column = &column.thing;
                if self.exists(&column.entry) {
                    if let Some(over) = &column.over {
                        self.contact_set(over);
                    }
                    self.optional(&column.layer);
                    self.optional(&column.to);
                    self.pin(&column.pin);
                }
            }
        }
        for entry in &frame.rows {
            match entry {
                RowsEntry::Row(row) => {
                    let row = &row.thing;
                    if self.exists(&row.entry) {
                        self.formula(&row.pattern);
                        for track in row.above.iter().chain(&row.below) {
                            self.track(&track.thing);
                        }
                        self.formula(&row.sd);
                        self.optional(&row.dummies);
                        self.optional(&row.butted);
                    }
                }
                RowsEntry::Resistors(row) => {
                    let row = &row.thing;
                    if self.exists(&row.entry) {
                        self.formula(&row.pattern);
                        self.rail(&row.body.thing);
                        self.optional(&row.turned);
                    }
                }
                RowsEntry::Capacitors(row) => {
                    let row = &row.thing;
                    if self.exists(&row.entry) {
                        self.formula(&row.pattern);
                        self.formula(&row.contacts);
                        self.optional(&row.turned);
                    }
                }
                RowsEntry::Rail(rail) => self.rail(&rail.thing),
                RowsEntry::Track(track) => self.track(&track.thing),
            }
        }
        for strap in &frame.straps {
            self.strap(strap);
        }
        for symmetry in &frame.symmetry {
            if let SymmetryKind::HalfTurn {
                about: Some(about), ..
            } = &symmetry.kind
                && self.exists(&symmetry.entry)
            {
                self.contact_set(&about.a);
                self.contact_set(&about.b);
            }
        }
    }

    /// The counts of `set`'s parts.
    fn contact_set(&mut self, set: &ContactSet) {
        self.parts(&set.parts);
    }

    /// The counts of parts of a set.
    fn parts(&mut self, parts: &[Part]) {
        for part in parts {
            self.optional(&part.n);
        }
    }

    fn rail(&mut self, rail: &Rail) {
        if !self.exists(&rail.entry) {
            return;
        }
        for join in &rail.joins {
            match join {
                RailJoin::Column(_) => {}
                RailJoin::Via(via) => self.optional(&via.thing.cuts),
                RailJoin::Contacts(contacts) => self.optional(&contacts.cuts),
            }
        }
        self.optional(&rail.contact_rows);
        self.optional(&rail.width);
        self.optional(&rail.cuts);
        self.optional(&rail.to);
        self.pin(&rail.pin);
    }

    fn track(&mut self, track: &Track) {
        if !self.exists(&track.entry) {
            return;
        }
        for wire in &track.wires {
            let wire = &wire.thing;
            if !self.exists(&wire.entry) {
                continue;
            }
            for item in &wire.joins {
                let joins = match item {
                    Item::One(join) => std::slice::from_ref(join),
                    Item::Group(group) => group.joins.as_slice(),
                };
                for join in joins {
                    match join {
                        Join::Column(_) | Join::End(_) => {}
                        Join::Via(via) => self.optional(&via.thing.cuts),
                        Join::Contacts(contacts) => {
                            self.optional(&contacts.cuts);
                            self.parts(&contacts.parts);
                        }
                        Join::Gate(gate) => {
                            self.optional(&gate.cuts);
                            self.parts(&gate.parts);
                        }
                    }
                }
            }
            self.optional(&wire.layer);
            self.optional(&wire.cuts);
            self.optional(&wire.to);
            self.pin(&wire.pin);
        }
    }

    fn strap(&mut self, strap: &Strap) {
        if !self.exists(&strap.entry) {
            return;
        }
        for item in &strap.joins {
            let joins = match item {
                Item::One(join) => std::slice::from_ref(join),
                Item::Group(group) => group.joins.as_slice(),
            };
            for join in joins {
                match join {
                    StrapJoin::Name(_) => {}
                    StrapJoin::Via(via) => self.optional(&via.thing.cuts),
                    StrapJoin::Contacts(contacts) => self.optional(&contacts.cuts),
                    StrapJoin::Gate(gate) => self.optional(&gate.cuts),
                }
            }
        }
        self.optional(&strap.layer);
        self.optional(&strap.cuts);
    }

    fn statement(&mut self, statement: &Statement) {
        if !self.exists(&statement.entry) {
            return;
        }
        match &statement.kind {
            StatementKind::Spacing { a, b, times } => {
                self.formula(a);
                self.formula(b);
                self.formula(times);
            }
            StatementKind::LeastSpaces { nets, layers } => {
                self.optional(nets);
                self.optional(layers);
            }
            StatementKind::Clear { .. } | StatementKind::CutChoices { .. } => {}
            StatementKind::SameMetal { devices, coverage } => {
                self.formula(devices);
                self.formula(coverage);
            }
            StatementKind::Width {
                nets,
                value,
                layers,
            } => {
                self.formula(nets);
                self.formula(value);
                self.optional(layers);
            }
            StatementKind::Shield { net, by } => {
                self.formula(net);
                self.formula(by);
            }
            StatementKind::AllowUnrelatedConductors { devices } => self.formula(devices),
            StatementKind::Abut { edges } => {
                for edge in edges {
                    self.formula(edge);
                }
            }
            StatementKind::PinsAt { pins } => self.formula(pins),
            StatementKind::Require { test } => {
                self.evaluator
                    .require(&test.node, statement.entry.why.as_ref());
            }
            StatementKind::SingleCuts { nets } => self.formula(nets),
            StatementKind::LeftOf { layers, .. } | StatementKind::Above { layers, .. } => {
                self.optional(layers);
            }
            StatementKind::LeftOfContacts { contacts, .. } => self.contact_set(contacts),
            StatementKind::LeastGap { length, .. } | StatementKind::ExactGap { length, .. } => {
                self.formula(length);
            }
        }
    }
}

/// Calls `visit` on each `when` of the layout.
fn walk_whens(layout: &Layout, visit: &mut impl FnMut(&When)) {
    let mut entry = |entry: &Entry| {
        if let Some(when) = &entry.when {
            visit(when);
        }
    };
    fn track(track: &Track, entry: &mut impl FnMut(&Entry)) {
        entry(&track.entry);
        for wire in &track.wires {
            entry(&wire.thing.entry);
        }
    }
    for frame in &layout.frames {
        for column in &frame.thing.columns {
            if let ColumnsEntry::Column(column) = column {
                entry(&column.thing.entry);
            }
        }
        for row in &frame.thing.rows {
            match row {
                RowsEntry::Row(row) => {
                    entry(&row.thing.entry);
                    for t in row.thing.above.iter().chain(&row.thing.below) {
                        track(&t.thing, &mut entry);
                    }
                }
                RowsEntry::Resistors(row) => {
                    entry(&row.thing.entry);
                    entry(&row.thing.body.thing.entry);
                }
                RowsEntry::Capacitors(row) => entry(&row.thing.entry),
                RowsEntry::Rail(rail) => entry(&rail.thing.entry),
                RowsEntry::Track(t) => track(&t.thing, &mut entry),
            }
        }
        for strap in &frame.thing.straps {
            entry(&strap.entry);
        }
        for symmetry in &frame.thing.symmetry {
            entry(&symmetry.entry);
        }
    }
    for strap in &layout.straps {
        entry(&strap.entry);
    }
    for statement in &layout.statements {
        entry(&statement.entry);
    }
}
