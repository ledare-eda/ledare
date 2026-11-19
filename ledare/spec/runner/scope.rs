//! The values of the names that a bench's expressions read, at a condition:
//! the block's parameters and its use's requirements, `p().x` and `r().x`,
//! each a quantity in the unit that its file states or a number, read from
//! the binary messages that the block's Python writes (ledare/spec/dut); the
//! condition's figures, `condition().vdd`; and a fixture's own parameters.
//! An expression is typed again in the units of its names' values, as the
//! checker typed it in their dimensions' (decisions/specs.md, "A computed
//! value is in the unit that its operators give, ..."), and evaluated by the
//! quantity crate, so that a value is the double that the Python bench
//! computes from the same figures.

use std::collections::BTreeMap;
use std::sync::Arc;

use buffa_descriptor::generated::descriptor::field_descriptor_proto::Type;
use buffa_descriptor::generated::descriptor::{DescriptorProto, FieldDescriptorProto};
use buffa_descriptor::reflect::{DynamicMessage, ReflectMessage, Value as Field};
use buffa_descriptor::{DescriptorPool, FieldDescriptor, FieldKind, ScalarType, SingularKind};
use quantity::evaluator::{Value, check, evaluate};
use quantity_from_python::Location;
use spec_format::model::Expression;
use spec_format::{CONDITION, PARAMETERS, REQUIREMENTS};

use crate::conditions::Condition;

const QUANTITY: &str = "ledare.Quantity";

/// The block's parameters and its use's requirements, decoded by their
/// descriptors.
pub struct Messages {
    pool: Arc<DescriptorPool>,
    parameters: DynamicMessage,
    requirements: DynamicMessage,
}

impl Messages {
    /// The parameters, `parameters`' bytes of the message named
    /// `parameters_type`, and the requirements, likewise, in `pool`.
    pub fn decode(
        pool: Arc<DescriptorPool>,
        parameters_type: &str,
        parameters: &[u8],
        requirements_type: &str,
        requirements: &[u8],
    ) -> Result<Messages, String> {
        let decoded = |full_name: &str, bytes: &[u8]| {
            let mut message = DynamicMessage::new_by_name(pool.clone(), full_name)
                .ok_or_else(|| format!("the descriptors have no message {full_name}"))?;
            message
                .merge(bytes)
                .map_err(|error| format!("the block's {full_name} doesn't decode: {error}"))?;
            Ok::<DynamicMessage, String>(message)
        };
        Ok(Messages {
            parameters: decoded(parameters_type, parameters)?,
            requirements: decoded(requirements_type, requirements)?,
            pool,
        })
    }

    /// The figure that `path` reads of `root`, `p()` or `r()`, and whether
    /// it is a number (`read`).
    fn read(&self, root: &str, path: &[String]) -> Result<(Value, bool), String> {
        let message = match root {
            PARAMETERS => &self.parameters,
            _ => &self.requirements,
        };
        read(&self.pool, message, root, path)
    }
}

/// The figure that `path` reads of `message`, which `root` names: a
/// quantity, its value in its unit; a number, in `1`, an unset one at its
/// declared default, as Python's protobuf reads it; through its messages'
/// fields and its maps' values by their keys, each a part `[key]` of the
/// path (`currents["VDD"]`). A message or a key that isn't set has no
/// figure, as a Python reader of it raises. With it, whether it is a
/// number's field, not a quantity's, as a Python spec reads a float
/// (spec_format's `estimates`).
pub fn read(
    pool: &DescriptorPool,
    message: &DynamicMessage,
    root: &str,
    path: &[String],
) -> Result<(Value, bool), String> {
    let mut current = message;
    let mut named = root.to_string();
    let mut parts = path.iter().peekable();
    while let Some(part) = parts.next() {
        let descriptor = current.message_descriptor();
        let owner = descriptor.full_name().to_string();
        let Some(field) = descriptor.field_by_name(part) else {
            return Err(format!("{named} has no field {part}"));
        };
        named = format!("{named}.{part}");
        let set = current.field_by_number(field.number());
        let (kind, found) = match field.kind() {
            FieldKind::Singular(kind) => (kind, set),
            FieldKind::Map {
                key: ScalarType::String,
                value,
            } => {
                let Some(key) = parts.next().and_then(|part| key_of(part)) else {
                    return Err(format!(
                        "{named} is a map, which an expression reads by its key, as {named}[\"key\"]"
                    ));
                };
                named = format!("{named}[{key:?}]");
                let entry = match set {
                    Some(Field::Map(map)) => map.get_str(key),
                    _ => None,
                };
                if entry.is_none() {
                    return Err(format!("{named} isn't set, which an expression reads"));
                }
                (value, entry)
            }
            _ => {
                return Err(format!(
                    "{named} is no quantity or number, which an expression reads"
                ));
            }
        };
        let last = parts.peek().is_none();
        match kind {
            SingularKind::Message(inner) => {
                let is_quantity = pool.message(inner).full_name() == QUANTITY;
                let Some(Field::Message(found)) = found else {
                    return Err(format!("{named} isn't set, which an expression reads"));
                };
                if is_quantity {
                    if !last {
                        return Err(format!("{named} is a quantity, which has no fields"));
                    }
                    return quantity_of(found, &named).map(|value| (value, false));
                }
                current = found;
            }
            SingularKind::Scalar(scalar) if last => {
                return number(found, scalar, || default_of(pool, &owner, field))
                    .map(|value| (Value::new(value, "1"), true))
                    .ok_or_else(|| format!("{named} is no number, which an expression reads"));
            }
            _ => {
                return Err(format!(
                    "{named} is no quantity or number, which an expression reads"
                ));
            }
        }
    }
    Err(format!(
        "{named} is a message, of which an expression reads a figure"
    ))
}

/// The key that `part`, a path's part, names, `[VDD]` of `currents["VDD"]`
/// (the format's `key_part`).
fn key_of(part: &str) -> Option<&str> {
    part.strip_prefix('[')?.strip_suffix(']')
}

/// The value of `found`, a `ledare.Quantity`, in its unit; its `value` and
/// its `unit` both set, as `value_in` holds them.
fn quantity_of(found: &DynamicMessage, named: &str) -> Result<Value, String> {
    let field = |name: &str| {
        found
            .message_descriptor()
            .field_by_name(name)
            .and_then(|field| found.field_by_number(field.number()))
    };
    match (field("value"), field("unit")) {
        (Some(Field::F64(value)), Some(Field::String(unit))) => Ok(Value::new(*value, unit)),
        _ => Err(format!(
            "{named} is a quantity without its value or its unit"
        )),
    }
}

/// A scalar field's value as a double, `set` or its declared default, of
/// a number's types; none of another.
fn number(
    set: Option<&Field>,
    scalar: ScalarType,
    default: impl FnOnce() -> Option<String>,
) -> Option<f64> {
    match set {
        Some(Field::F64(value)) => Some(*value),
        Some(Field::F32(value)) => Some(f64::from(*value)),
        Some(Field::I32(value)) => Some(f64::from(*value)),
        Some(Field::U32(value)) => Some(f64::from(*value)),
        // A figure is within 2^53, where a double holds an integer exactly.
        Some(Field::I64(value)) => Some(*value as f64),
        Some(Field::U64(value)) => Some(*value as f64),
        Some(_) => None,
        None => {
            let numeric = !matches!(
                scalar,
                ScalarType::Bool | ScalarType::String | ScalarType::Bytes
            );
            if !numeric {
                return None;
            }
            match default() {
                None => Some(0.0),
                Some(text) => parsed_default(&text),
            }
        }
    }
}

/// A number's declared default as its descriptor writes it: an integer, or
/// a double as protoc writes one, "inf", "-inf" and "nan" among them.
fn parsed_default(text: &str) -> Option<f64> {
    match text {
        "inf" => Some(f64::INFINITY),
        "-inf" => Some(f64::NEG_INFINITY),
        "nan" => Some(f64::NAN),
        _ => text.parse().ok(),
    }
}

/// The declared default of `field` of the message `owner`, as its raw
/// descriptor states it, which buffa's reflection doesn't give: it reads an
/// unset scalar as zero (decisions/pdks_and_tools.md, "Ledare's Rust reads
/// and writes protobuf with buffa, ...").
fn default_of(pool: &DescriptorPool, owner: &str, field: &FieldDescriptor) -> Option<String> {
    let file = pool.file_containing_symbol(owner)?;
    let package = file.package.as_deref().unwrap_or("");
    let relative = if package.is_empty() {
        owner
    } else {
        owner.strip_prefix(package)?.strip_prefix('.')?
    };
    let mut chain: Option<&DescriptorProto> = None;
    for name in relative.split('.') {
        let candidates = match chain {
            Some(parent) => &parent.nested_type,
            None => &file.message_type,
        };
        chain = Some(
            candidates
                .iter()
                .find(|m| m.name.as_deref() == Some(name))?,
        );
    }
    let raw: &FieldDescriptorProto = chain?
        .field
        .iter()
        .find(|f| f.number == i32::try_from(field.number()).ok())?;
    if raw.r#type == Some(Type::TYPE_MESSAGE) {
        return None;
    }
    raw.default_value.clone()
}

/// What a bench's expression reads at a condition: the block's messages,
/// the condition, its supply, and the fixture's own parameters, where it is
/// a fixture's element's value.
pub struct Scope<'a> {
    pub messages: &'a Messages,
    pub condition: &'a Condition,
    /// The condition's supply, in V.
    pub vdd: f64,
    /// A fixture's own parameters' values, by name.
    pub local: &'a BTreeMap<String, Value>,
}

impl Scope<'_> {
    /// The value of the name `path`.
    pub fn value(&self, path: &[String]) -> Result<Value, String> {
        self.named(path).map(|(value, _)| value)
    }

    /// The value of the name `path`, and whether it is a number, not a
    /// quantity, as a Python spec reads a float: a number's field of the
    /// block's messages, and the condition's supply scale and sample.
    pub fn named(&self, path: &[String]) -> Result<(Value, bool), String> {
        let [root, rest @ ..] = path else {
            return Err("a name is empty".to_string());
        };
        match root.as_str() {
            PARAMETERS | REQUIREMENTS => self.messages.read(root, rest),
            CONDITION => {
                let condition = self.condition;
                match rest {
                    [name] if name == "vdd" => Ok((Value::new(self.vdd, "V"), false)),
                    [name] if name == "temperature" => {
                        Ok((Value::new(condition.temperature_c, "degC"), false))
                    }
                    [name] if name == "supply_scale" => {
                        Ok((Value::new(condition.supply_scale, "1"), true))
                    }
                    [name] if name == "sample" => {
                        Ok((Value::new(f64::from(condition.sample), "1"), true))
                    }
                    _ => Err(format!(
                        "the runner gives no condition().{}: of the condition an expression reads vdd, temperature, supply_scale and sample",
                        rest.join(".")
                    )),
                }
            }
            _ => match (self.local.get(root.as_str()), rest) {
                (Some(value), []) => Ok((value.clone(), false)),
                (Some(_), _) => Err(format!("{root} is a quantity, which has no fields")),
                (None, _) => Err(format!("nothing is named {root} here")),
            },
        }
    }
}

/// `message` at `location` of `file`, where the model was read from one.
pub fn placed(file: &str, location: &Location, message: &str) -> String {
    if location.line == 0 {
        format!("{file}: {message}")
    } else {
        format!("{file}:{}:{}: {message}", location.line, location.column)
    }
}

/// The value of `expression`, of `file`, in `scope`: each name's value read,
/// the expression typed in their units and evaluated; or why it has none,
/// at its place in the file.
pub fn evaluated(expression: &Expression, scope: &Scope, file: &str) -> Result<Value, String> {
    let converted = spec_format::tree(expression, false).map_err(|errors| {
        errors
            .into_iter()
            .map(|(at, message)| match at {
                Some(at) => format!("{file}:{}:{}: {message}", at.line, at.column),
                None => format!("{file}: {message}"),
            })
            .collect::<Vec<_>>()
            .join("\n")
    })?;
    let mut values: BTreeMap<String, Value> = BTreeMap::new();
    for (path, location) in spec_format::names(&converted.tree) {
        let value = scope
            .value(path)
            .map_err(|why| placed(file, location, &why))?;
        values.insert(path.join("."), value);
    }
    let units: BTreeMap<String, String> = values
        .iter()
        .map(|(name, value)| (name.clone(), value.unit.clone()))
        .collect();
    let checked = check(&converted.tree, &units).map_err(|errors| {
        errors
            .iter()
            .map(|error| placed(file, &error.at, &error.message))
            .collect::<Vec<_>>()
            .join("\n")
    })?;
    evaluate(&checked, &values).map_err(|error| placed(file, &error.at, &error.message))
}

/// `value` in `unit`, converted as `value_in` converts, which `what` names.
pub fn value_in(value: &Value, unit: &str, what: &str) -> Result<f64, String> {
    quantity::convert(value.value, &value.unit, unit).map_err(|error| format!("{what}: {error}"))
}
