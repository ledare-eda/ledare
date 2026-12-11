// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The values of the names that a bench's or a spec's expressions read, at
//! a condition: the block's parameters and its use's requirements, `p().x`
//! and `r().x`, each a quantity in the unit that its file states, one of no
//! dimension in its field's declared unit (`declared`), or a number, read
//! from the binary messages that the block's Python writes
//! (ledare/spec/dut); the condition's figures, `condition().vdd`; of a
//! spec's expectations, the framework's figures that its Python wrote of the
//! block, `layout().area`, `layout().width` and `process().threshold_gradient`, and the PDK's
//! descriptor, `pdk().resistor_classes["poly_high"].sheet_resistance`; the
//! block's source schematic's MOSFETs' multipliers, which every expression
//! reads, `schematic().mosfets["M0"].multiplier`; the condition's axes of
//! the block's own, `condition()["iin"]`; a fixture's
//! own parameters; and the file's formulas, each evaluated once a condition,
//! when first read, of these names but a fixture's (spec_format's
//! `Values`), so that every expression that the runner evaluates, the
//! plan's, the hooks', the sweep's and the report's, reads a formula alike.
//! An expression is typed again in the units of its names' values, as the
//! checker typed it in their dimensions' (decisions/specs.md, "A computed
//! value is in the unit that its operators give, ..."), and evaluated by the
//! quantity crate, so that a value is the double that the Python bench
//! computes from the same figures.

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

use buffa::{ExtensionSet, Message};
use buffa_descriptor::generated::descriptor::field_descriptor_proto::Type;
use buffa_descriptor::generated::descriptor::{DescriptorProto, FieldDescriptorProto};
use buffa_descriptor::reflect::{DynamicMessage, MapKey, ReflectMessage, Value as Field};
use buffa_descriptor::{DescriptorPool, FieldDescriptor, FieldKind, ScalarType, SingularKind};
use quantity::evaluator::{Value, check, evaluate};
use quantity_rust_proto::ledare::{DIMENSION, Quantity};
use spec_format::model::Expression;
use spec_format::{
    CONDITION, COUPLING, ELEMENT_NAME, FieldType, LAYOUT, LENGTH, Owned, PARAMETERS, PDK,
    PDK_MESSAGE, PROCESS, REQUIREMENTS, SCHEMATIC, Values, index_of, index_part, is_nanometres,
    key_part, named_elements, slice_of, sliced,
};

use crate::conditions::Condition;
use crate::{BlockUnderTest, Coupling};

const QUANTITY: &str = "ledare.Quantity";

/// The block's parameters and its use's requirements, decoded by their
/// descriptors, the PDK's descriptor, decoded so when an expression first
/// reads it (`pdk`), and its source schematic's MOSFETs' multipliers, by
/// their names, where the block under test carries its schematic
/// (`with_mosfets`).
pub struct Messages {
    pool: Arc<DescriptorPool>,
    parameters: DynamicMessage,
    requirements: DynamicMessage,
    pdk: OnceLock<Result<DynamicMessage, String>>,
    mosfets: Option<BTreeMap<String, i32>>,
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
                .merge_with_options(bytes, &build_decode::options())
                .map_err(|error| format!("the block's {full_name} doesn't decode: {error}"))?;
            Ok::<DynamicMessage, String>(message)
        };
        Ok(Messages {
            parameters: decoded(parameters_type, parameters)?,
            requirements: decoded(requirements_type, requirements)?,
            pool,
            pdk: OnceLock::new(),
            mosfets: None,
        })
    }

    /// These messages with the block's source schematic's MOSFETs, each its
    /// multiplier by its name, which `schematic()` reads.
    pub fn with_mosfets(mut self, mosfets: BTreeMap<String, i32>) -> Messages {
        self.mosfets = Some(mosfets);
        self
    }

    /// The multiplier of the MOSFET `name` of the block's source schematic,
    /// a number (`schematic()`); or why it has none.
    fn multiplier(&self, name: &str) -> Result<(Value, bool), String> {
        let Some(mosfets) = &self.mosfets else {
            return Err(format!(
                "the block under test carries no source schematic, which {SCHEMATIC} reads"
            ));
        };
        let multiplier = mosfets
            .get(name)
            .ok_or_else(|| format!("the block's schematic has no MOSFET {name}"))?;
        Ok((Value::new(f64::from(*multiplier), "1"), true))
    }

    /// The descriptor of the PDK of `block`, the block whose messages these
    /// are, by the descriptors, which hold `ledare.Pdk` where a spec reads
    /// `pdk()`, as the checker holds them to; decoded once.
    fn pdk(&self, block: &BlockUnderTest) -> Result<&DynamicMessage, String> {
        self.pdk
            .get_or_init(|| {
                let mut message = DynamicMessage::new_by_name(self.pool.clone(), PDK_MESSAGE)
                    .ok_or_else(|| {
                        format!(
                            "{PDK} reads the PDK's descriptor, {PDK_MESSAGE}, which the block's descriptors lack"
                        )
                    })?;
                let pdk = block
                    .pdk
                    .as_option()
                    .ok_or_else(|| "the block under test has no PDK's descriptor".to_string())?;
                message
                    .merge_with_options(&pdk.encode_to_vec(), &build_decode::options())
                    .map_err(|error| format!("the PDK's descriptor doesn't decode: {error}"))?;
                Ok(message)
            })
            .as_ref()
            .map_err(Clone::clone)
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

    /// The paths of the elements of the list that `path` reads of `root`,
    /// `p()` or `r()`, read whole, whatever they hold (`list`).
    pub fn list(&self, root: &str, path: &[String]) -> Result<Vec<Vec<String>>, String> {
        let message = match root {
            PARAMETERS => &self.parameters,
            _ => &self.requirements,
        };
        list(&self.pool, message, root, path)
    }
}

/// The figure that `path` reads of `message`, which `root` names: a
/// quantity, its value in its unit; an exact length (`ledare.Length`), its
/// whole nanometres in `nm`, as `units.length_nm` reads it (`length_of`),
/// as an integer of the PDK's descriptor named `*_nm` is, in `nm`
/// (`is_nanometres`); a number, in `1`, an unset one at its declared
/// default, as Python's
/// protobuf reads it; through its messages' fields, its maps' values by
/// their keys, each a part `[key]` of the path (`currents["VDD"]`), and its
/// repeated named messages' elements by their names, the first of the name
/// (`resistor_classes["poly_high"]`, as pdk.py's `resistor_class` finds
/// one). A message, a key or a name that isn't set has no figure, as a
/// Python reader of it raises. With it, whether it is a number's field, not
/// a quantity's, as Python reads a float (spec_format's
/// `estimates`).
pub fn read(
    pool: &DescriptorPool,
    message: &DynamicMessage,
    root: &str,
    path: &[String],
) -> Result<(Value, bool), String> {
    match walk(pool, message, root, path)? {
        Walked::Figure(value, number) => Ok((value, number)),
        Walked::Condition(_, named) => {
            Err(format!("{named} is a bool, which an expression can't read"))
        }
        Walked::Message(named) => Err(format!(
            "{named} is a message, of which an expression reads a figure"
        )),
        Walked::Crossed(_, named) => Err(format!(
            "{named} is a collection, of which an expression reads one element, every one only as each(...)'s or worst(...)'s value"
        )),
    }
}

/// A collection that a path reads across, every element's figure, which
/// `each(...)` and `worst(...)` take (the format's `schema::Crossed`): the
/// index in the path of the part that names its field; whether a slice's
/// part follows it; and each element's key and the part that reads it
/// alone, in their order: a map's keys, sorted by their code points as a
/// Python spec sorted a map's items (decisions/specs.md, "A spec reads a
/// result's map in an order that it states, ..."), each `["key"]`; a
/// list's positions, or a slice's, each `[n]`, keyed by its position in the
/// whole list, from 0, as Python's slice keeps it for `start`; and named
/// elements' names, in their list's order, each `["name"]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crossing {
    pub at: usize,
    pub slice: bool,
    pub keys: Vec<(String, String)>,
    /// Whether it is a list of quantities, exact lengths or numbers, which a
    /// type's repeated quantity or number parameter takes whole (`list`):
    /// not a map, named elements, nor a list of bools, strings or other
    /// messages.
    pub figures: bool,
}

impl Crossing {
    /// `path`, whose crossing this is, read at the element that `part`
    /// reads alone: the part inserted after the crossed field's, in place
    /// of its slice's.
    pub fn element(&self, path: &[String], part: &str) -> Vec<String> {
        let after = self.at + 1 + usize::from(self.slice);
        let mut element = path[..=self.at].to_vec();
        element.push(part.to_string());
        element.extend_from_slice(&path[after..]);
        element
    }
}

/// The paths of the elements of the list that `path` of `message`, which
/// `root` names, ends at, read whole, in its order, as a type's repeated
/// quantity or number parameter takes it, `plates = r().plates`: a list of
/// quantities, exact lengths or numbers, each element's path the one that
/// reads it alone, `plates[0]`, whatever it holds; or why it is none, where
/// the path ends at no such list, a map or a range of a list among them,
/// which the checker refuses, an empty one too, by its field.
pub fn list(
    pool: &DescriptorPool,
    message: &DynamicMessage,
    root: &str,
    path: &[String],
) -> Result<Vec<Vec<String>>, String> {
    let named = spec_format::shown(
        &std::iter::once(root.to_string())
            .chain(path.iter().cloned())
            .collect::<Vec<_>>(),
    );
    let none = || {
        format!(
            "{named} is no list of quantities, exact lengths or numbers, which a list parameter takes whole"
        )
    };
    let crossing = match walk(pool, message, root, path)? {
        Walked::Crossed(crossing, _)
            if crossing.figures && !crossing.slice && crossing.at + 1 == path.len() =>
        {
            crossing
        }
        _ => return Err(none()),
    };
    Ok(crossing
        .keys
        .iter()
        .map(|(_, part)| crossing.element(path, part))
        .collect())
}

/// The collection that `path` reads across of `message`, which `root`
/// names, where it reads across one (`Crossing`), walked to as `read` walks
/// a path; none where it reads one figure.
pub fn crossing(
    pool: &DescriptorPool,
    message: &DynamicMessage,
    root: &str,
    path: &[String],
) -> Result<Option<Crossing>, String> {
    match walk(pool, message, root, path)? {
        Walked::Crossed(crossing, _) => Ok(Some(crossing)),
        Walked::Figure(..) | Walked::Condition(..) | Walked::Message(..) => Ok(None),
    }
}

/// The bool that `path` reads of `message`, which `root` names, walked to
/// as `read` walks a path, a condition that an expectation holds true
/// (`is_true`), unset false, as Python's protobuf reads it; or why it
/// reads none.
pub fn condition(
    pool: &DescriptorPool,
    message: &DynamicMessage,
    root: &str,
    path: &[String],
) -> Result<bool, String> {
    match walk(pool, message, root, path)? {
        Walked::Condition(condition, _) => Ok(condition),
        Walked::Figure(..) => Err(format!(
            "{root}.{} is a figure, not a bool, a condition",
            path.join(".")
        )),
        Walked::Message(named) => Err(format!("{named} is a message, not a bool, a condition")),
        Walked::Crossed(_, named) => Err(format!(
            "{named} is a collection, of which worst(...) reads every element's condition"
        )),
    }
}

/// Where a path leads through a message, as `read` walks it: a figure,
/// whether it is a number's, and its name; a message that isn't a
/// quantity, by its name, where the path ends at one; or a collection that
/// it reads across, its first, by its name (`crossing`).
enum Walked {
    Figure(Value, bool),
    Condition(bool, String),
    Message(String),
    Crossed(Crossing, String),
}

/// The walk of `path` through `message`, which `root` names, that `read`
/// and `entries` share (`Walked`).
fn walk(
    pool: &DescriptorPool,
    message: &DynamicMessage,
    root: &str,
    path: &[String],
) -> Result<Walked, String> {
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
        let at = path.len() - parts.len() - 1;
        // The part after the field's, which reads one element, or a range.
        let next: Option<&String> = parts.peek().copied();
        if let Some(element) = named_elements(pool, field) {
            let Some(key) = next.and_then(|part| key_of(part)) else {
                // Across the list: every element by its name, in its order.
                let by = element
                    .field_by_name(ELEMENT_NAME)
                    .expect("a named element has a name")
                    .number();
                let mut keys = Vec::new();
                if let Some(Field::List(elements)) = set {
                    for found in elements.iter() {
                        if let Field::Message(found) = found
                            && let Some(Field::String(name)) = found.field_by_number(by)
                        {
                            if keys.iter().any(|(seen, _): &(String, String)| seen == name) {
                                return Err(format!(
                                    "{named} has two elements named {q_name}, which its figures across it would name alike",
                                    q_name = spec_format::quote(name)
                                ));
                            }
                            keys.push((name.clone(), key_part(name)));
                        }
                    }
                }
                return Ok(Walked::Crossed(
                    Crossing {
                        at,
                        slice: false,
                        keys,
                        figures: false,
                    },
                    named,
                ));
            };
            parts.next();
            named = format!("{named}[{}]", spec_format::quote(key));
            let by = element
                .field_by_name(ELEMENT_NAME)
                .expect("a named element has a name")
                .number();
            let found = match set {
                Some(Field::List(elements)) => elements.iter().find_map(|found| match found {
                    Field::Message(found)
                        if matches!(found.field_by_number(by), Some(Field::String(name)) if name == key) =>
                    {
                        Some(found)
                    }
                    _ => None,
                }),
                _ => None,
            };
            let Some(found) = found else {
                return Err(format!("{named} isn't set, which an expression reads"));
            };
            current = found;
            continue;
        }
        let (kind, found) = match field.kind() {
            FieldKind::Singular(kind) => (kind, set),
            FieldKind::Map {
                key: ScalarType::String,
                value,
            } => {
                let Some(key) = next.and_then(|part| key_of(part)) else {
                    // Across the map: every key, sorted by its code points.
                    let mut keys: Vec<String> = match set {
                        Some(Field::Map(map)) => map
                            .iter()
                            .filter_map(|(key, _)| match key {
                                MapKey::String(key) => Some(key.clone()),
                                _ => None,
                            })
                            .collect(),
                        _ => Vec::new(),
                    };
                    keys.sort();
                    return Ok(Walked::Crossed(
                        Crossing {
                            at,
                            slice: false,
                            keys: keys
                                .into_iter()
                                .map(|key| {
                                    let part = key_part(&key);
                                    (key, part)
                                })
                                .collect(),
                            figures: false,
                        },
                        named,
                    ));
                };
                parts.next();
                named = format!("{named}[{}]", spec_format::quote(key));
                let entry = match set {
                    Some(Field::Map(map)) => map.get_str(key),
                    _ => None,
                };
                if entry.is_none() {
                    return Err(format!("{named} isn't set, which an expression reads"));
                }
                (value, entry)
            }
            FieldKind::List(kind) => {
                let elements: &[Field] = match set {
                    Some(Field::List(elements)) => elements,
                    _ => &[],
                };
                if let Some(index) = next.and_then(|part| index_of(part)) {
                    parts.next();
                    let length = i64::try_from(elements.len()).unwrap_or(i64::MAX);
                    let position = if index < 0 { length + index } else { index };
                    let Some(element) = usize::try_from(position)
                        .ok()
                        .and_then(|position| elements.get(position))
                    else {
                        return Err(format!(
                            "{named} has no element [{index}]: it has {}",
                            elements.len()
                        ));
                    };
                    named = format!("{named}[{index}]");
                    (kind, Some(element))
                } else {
                    // Across the list, or a range of its positions, each
                    // keyed by its position in the whole list.
                    let (positions, slice) = match next.and_then(|part| slice_of(part)) {
                        Some((start, stop)) => (sliced(start, stop, elements.len()), true),
                        None => (0..elements.len(), false),
                    };
                    let keys = positions
                        .map(|position| {
                            let index = i64::try_from(position).unwrap_or(i64::MAX);
                            (position.to_string(), index_part(index))
                        })
                        .collect();
                    let figures = match kind {
                        SingularKind::Message(inner) => {
                            [QUANTITY, LENGTH].contains(&pool.message(inner).full_name())
                        }
                        SingularKind::Scalar(scalar) => !matches!(
                            scalar,
                            ScalarType::Bool | ScalarType::String | ScalarType::Bytes
                        ),
                        SingularKind::Enum(_) => false,
                    };
                    return Ok(Walked::Crossed(
                        Crossing {
                            at,
                            slice,
                            keys,
                            figures,
                        },
                        named,
                    ));
                }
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
                let full_name = pool.message(inner).full_name();
                let Some(Field::Message(found)) = found else {
                    return Err(format!("{named} isn't set, which an expression reads"));
                };
                if full_name == QUANTITY || full_name == LENGTH {
                    if !last {
                        let what = if full_name == QUANTITY {
                            "a quantity"
                        } else {
                            "a length"
                        };
                        return Err(format!("{named} is {what}, which has no fields"));
                    }
                    let value = if full_name == QUANTITY {
                        quantity_of(found, &named).map(|value| declared(value, field))
                    } else {
                        length_of(found, &named)
                    };
                    return value.map(|value| Walked::Figure(value, false));
                }
                current = found;
            }
            SingularKind::Scalar(ScalarType::Bool) if last => {
                let condition = match found {
                    Some(Field::Bool(condition)) => *condition,
                    None => false,
                    Some(_) => return Err(format!("{named} is no bool")),
                };
                return Ok(Walked::Condition(condition, named));
            }
            SingularKind::Scalar(scalar) if last => {
                let length = is_nanometres(root, part)
                    && matches!(
                        scalar,
                        ScalarType::Int32
                            | ScalarType::Int64
                            | ScalarType::Uint32
                            | ScalarType::Uint64
                            | ScalarType::Sint32
                            | ScalarType::Sint64
                            | ScalarType::Fixed32
                            | ScalarType::Fixed64
                            | ScalarType::Sfixed32
                            | ScalarType::Sfixed64
                    );
                let unit = if length { "nm" } else { "1" };
                let value = number(found, scalar, || default_of(pool, &owner, field), &named)?;
                return Ok(Walked::Figure(Value::new(value, unit), !length));
            }
            _ => {
                return Err(format!(
                    "{named} is no quantity or number, which an expression reads"
                ));
            }
        }
    }
    Ok(Walked::Message(named))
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

/// `value`, a quantity of `field`, in the unit that its field declares
/// where both are of no dimension and its file states another: `0.001` of a
/// field of `%` reads as `0.1 %`, and `500 mV/V` of a field of `V/V` as
/// `0.5 V/V`, as like units cancel. A file chooses among `1`, `%`, `ppm`
/// and the spellings of a ratio of like units, `mV/V` and `A/A`
/// (`quantity::of_dimension`), but an expression's arithmetic tells a
/// number from a fraction by its unit: a slope per % scales by a number,
/// `2 * q("10 dB/%")` is in dB/%, and times its denominator's dimension is a
/// difference, `q("10 dB/%") * q("0.1 %")` is 1 dB. The checker types the
/// field in its declared unit, so read in it, an expression of it computes
/// what the checker typed, whatever its file writes (decisions/specs.md, "A
/// computed value is in the unit that its operators give, ..."). A figure
/// of a dimension reads in the unit that its file states, which changes no
/// kind; and so does one that isn't finite in the declared unit, which its
/// use refuses as it would have.
fn declared(value: Value, field: &FieldDescriptor) -> Value {
    let Some(dimension) = field
        .options()
        .and_then(|options| options.extension(&DIMENSION))
    else {
        return value;
    };
    let number = |unit: &str| {
        quantity::kind(unit) == Ok("linear") && quantity::convert(1.0, unit, "1").is_ok()
    };
    if value.unit == dimension || !number(&dimension) || !number(&value.unit) {
        return value;
    }
    match quantity::convert(value.value, &value.unit, &dimension) {
        Ok(converted) if converted.is_finite() => Value::new(converted, &dimension),
        _ => value,
    }
}

/// The value of `found`, a `ledare.Length`, in `nm`: its whole nanometres,
/// as `units.length_nm` reads them, of `nm` as it is, and of `um` times
/// 1000 rounded to the nearest whole number, ties to even, as Python's
/// `round` rounds, refused where that is more than 1e-6 nm away; refused
/// where neither is set.
fn length_of(found: &DynamicMessage, named: &str) -> Result<Value, String> {
    let field = |name: &str| {
        found
            .message_descriptor()
            .field_by_name(name)
            .and_then(|field| found.field_by_number(field.number()))
    };
    match (field("nm"), field("um")) {
        // A length is within 2^53 nm, where a double holds it exactly.
        (Some(Field::I64(nm)), _) => Ok(Value::new(*nm as f64, "nm")),
        (_, Some(Field::F64(um))) => {
            let scaled = um * 1000.0;
            let rounded = scaled.round_ties_even();
            if (scaled - rounded).abs() > 1e-6 {
                return Err(format!(
                    "{named} is {um} um, which is no whole number of nanometres"
                ));
            }
            Ok(Value::new(rounded, "nm"))
        }
        _ => Err(format!("{named} is a length that isn't set")),
    }
}

/// A scalar field's value as a double, `set` or its declared default, of
/// a number's types, a 64-bit integer's within ±(2^53 - 1), its default's
/// too; else why `named` has none.
fn number(
    set: Option<&Field>,
    scalar: ScalarType,
    default: impl FnOnce() -> Option<String>,
    named: &str,
) -> Result<f64, String> {
    // A 64-bit integer within ±(2^53 - 1), whose neighbours a double holds
    // exactly too, as an expression's value is a double: beyond, two
    // integers would read as one, and their difference as none.
    let exact = |value: i128| {
        const EXACT: i128 = (1 << 53) - 1;
        if (-EXACT..=EXACT).contains(&value) {
            Ok(value as f64)
        } else {
            Err(format!(
                "{named} is {value}, beyond the integers that an expression reads exactly, of at most 2^53 - 1 either way"
            ))
        }
    };
    let none = || format!("{named} is no number, which an expression reads");
    match set {
        Some(Field::F64(value)) => Ok(*value),
        Some(Field::F32(value)) => Ok(f64::from(*value)),
        Some(Field::I32(value)) => Ok(f64::from(*value)),
        Some(Field::U32(value)) => Ok(f64::from(*value)),
        Some(Field::I64(value)) => exact(i128::from(*value)),
        Some(Field::U64(value)) => exact(i128::from(*value)),
        Some(_) => Err(none()),
        None => {
            let numeric = !matches!(
                scalar,
                ScalarType::Bool | ScalarType::String | ScalarType::Bytes
            );
            if !numeric {
                return Err(none());
            }
            let wide = matches!(
                scalar,
                ScalarType::Int64
                    | ScalarType::Sint64
                    | ScalarType::Sfixed64
                    | ScalarType::Uint64
                    | ScalarType::Fixed64
            );
            match default() {
                None => Ok(0.0),
                // A 64-bit integer's default, as its type declares it,
                // held as a set one is.
                Some(text) if wide => text.parse::<i128>().map_err(|_| none()).and_then(exact),
                Some(text) => parsed_default(&text).ok_or_else(none),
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

/// What an expression reads at a condition: the block's messages, the
/// condition, its supply, the fixture's own parameters, where it is a
/// fixture's element's value, the formulas of its file at the condition,
/// and, where it is a spec's expectation's, what the block's Python wrote of
/// the block.
pub struct Scope<'a> {
    pub messages: &'a Messages,
    pub condition: &'a Condition,
    /// The condition's supply, in V.
    pub vdd: f64,
    /// A fixture's own parameters' values, by name.
    pub local: &'a BTreeMap<String, Value>,
    /// The formulas of the file whose expressions it reads, at the
    /// condition: the bench's for a fixture's elements and an instance's
    /// parameters, the spec's for its hooks' and its expectations'.
    pub formulas: &'a Values<'a>,
    /// Of a spec's expectations, the block that the framework's figures are
    /// of, `layout().area`, `process()`'s gradients and `pdk()`'s
    /// descriptor; none elsewhere, where the checker refuses them.
    pub block: Option<&'a BlockUnderTest>,
}

/// Of an instance that a look writes whole or alters, the parts that are
/// the look's (`owned`), and what they read: `scope`, whose formulas are the
/// look's, of its file, `file`; the rest of the instance reads the bench's
/// (proposals/done/looks.md, step 9).
#[derive(Clone, Copy)]
pub struct Owner<'o, 's> {
    pub owned: &'o Owned,
    pub scope: &'o Scope<'s>,
    pub file: &'o str,
}

/// The value of `found`, a quantity of the block's, as an expression reads
/// it; or `missing`, where the block has none.
fn given(found: Option<&Quantity>, missing: &str) -> Result<Value, String> {
    match found {
        Some(Quantity {
            value: Some(value),
            unit: Some(unit),
            ..
        }) => Ok(Value::new(*value, unit)),
        Some(_) => Err(format!(
            "{missing}: a quantity without its value or its unit"
        )),
        None => Err(missing.to_string()),
    }
}

impl Scope<'_> {
    /// The value of the name `path`.
    pub fn value(&self, path: &[String]) -> Result<Value, String> {
        self.named(path).map(|(value, _)| value)
    }

    /// The value of the name `path`, and whether it is a number, not a
    /// quantity, as Python reads a float: a number's field of the
    /// block's messages, the condition's supply scale and sample, and a
    /// formula of numbers; a fixture's own parameter, or a formula, by its
    /// bare name, the formula evaluated here once, when first read, of the
    /// framework's names alone (`framework`).
    pub fn named(&self, path: &[String]) -> Result<(Value, bool), String> {
        let [root, rest @ ..] = path else {
            return Err("a name is empty".to_string());
        };
        match (self.local.get(root.as_str()), rest) {
            (Some(value), []) => return Ok((value.clone(), false)),
            (Some(_), _) => return Err(format!("{root} is a quantity, which has no fields")),
            (None, _) => {}
        }
        if self.formulas.binds(root) {
            // A dict by key, read at one key, as an expectation's value
            // across a collection reads it at each of its keys
            // (`evaluation::crossing_figures`).
            if self.formulas.keys(root).is_some() {
                return match rest {
                    [part] if let Some(key) = spec_format::key_of(part) => self
                        .formulas
                        .keyed(root, key, &|path| self.framework(path))
                        .expect("a dict by key that the file binds"),
                    _ => Err(spec_format::keyed_read(root)),
                };
            }
            if !rest.is_empty() {
                return Err(format!("{root} is a formula, which has no fields"));
            }
            return self
                .formulas
                .get(root, &|path| self.framework(path))
                .expect("a formula that the file binds");
        }
        self.framework(path)
    }

    /// The value of the name `path` of the framework's, a word's field, and
    /// whether it is a number: the block's messages, the condition, and of a
    /// spec's expectations the figures that its Python wrote of the block
    /// and its PDK's descriptor.
    fn framework(&self, path: &[String]) -> Result<(Value, bool), String> {
        let [root, rest @ ..] = path else {
            return Err("a name is empty".to_string());
        };
        let quantity = |found: Result<Value, String>| found.map(|value| (value, false));
        match root.as_str() {
            PARAMETERS | REQUIREMENTS => self.messages.read(root, rest),
            CONDITION => {
                let condition = self.condition;
                if let Some(name) = spec_format::axis_of(path) {
                    // An axis of the block's own, in its sweep's unit, a
                    // quantity, as conditions.py's `condition[name]` is.
                    return match (condition.swept_value(name), &rest[1..]) {
                        (Some((value, unit)), []) => Ok((Value::new(value, unit), false)),
                        (Some(_), _) => Err(format!(
                            "condition()[{q_name}] is a quantity, an axis's value, which has no fields",
                            q_name = spec_format::quote(name)
                        )),
                        (None, _) => Err(format!(
                            "the condition has no axis {name}, which condition()[{q_name}] reads: a test's conditions sweep it, and a DC state's or an activity's, which a check gives, sweep none",
                            q_name = spec_format::quote(name)
                        )),
                    };
                }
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
                        "the runner gives no condition().{}: of the condition an expression reads vdd, temperature, supply_scale and sample, and its axes of the block's own by their names, condition()[\"iin\"]",
                        rest.join(".")
                    )),
                }
            }
            SCHEMATIC => match rest {
                [field, key, attribute] if field == "mosfets" && attribute == "multiplier" => {
                    let name = key_of(key)
                        .ok_or_else(|| format!("{SCHEMATIC}.mosfets is read by a MOSFET's name"))?;
                    self.messages.multiplier(name)
                }
                _ => Err(format!("the framework gives no {}", path.join("."))),
            },
            PDK => {
                let Some(block) = self.block else {
                    return Err(format!(
                        "a spec's expectations alone read {root}: a bench measures what is simulated"
                    ));
                };
                read(&self.messages.pool, self.messages.pdk(block)?, root, rest)
            }
            LAYOUT | PROCESS => {
                let Some(block) = self.block else {
                    return Err(format!(
                        "a spec's expectations alone read {root}: a bench measures what is simulated"
                    ));
                };
                match (root.as_str(), rest) {
                    (LAYOUT, [field, victim, aggressor]) if field == COUPLING => {
                        let into = coupling_into(block, victim)?;
                        let aggressor = key_of(aggressor).ok_or_else(|| {
                            format!("{LAYOUT}.{COUPLING}[...] is read by an aggressor's net")
                        })?;
                        quantity(given(
                            into.aggressors.get(aggressor),
                            &format!(
                                "{aggressor} couples nothing into {}: its aggressors are {}",
                                key_of(victim).unwrap_or(victim),
                                listed(into.aggressors.keys())
                            ),
                        ))
                    }
                    (LAYOUT, [field]) if field == "area" || field == "width" => {
                        let module = block
                            .report
                            .as_option()
                            .map_or("the block", |report| report.module.as_str());
                        let found = if field == "area" {
                            block.area.as_option()
                        } else {
                            block.width.as_option()
                        };
                        quantity(given(
                            found,
                            &format!(
                                "{module} has no layout cells, so its spec can't measure its layout"
                            ),
                        ))
                    }
                    (PROCESS, [field]) if field == "threshold_gradient" => quantity(given(
                        block.threshold_gradient.as_option(),
                        "the check names no gradient of threshold that its spec assumes",
                    )),
                    (PROCESS, [field]) if field == "current_factor_gradient" => quantity(given(
                        block.current_factor_gradient.as_option(),
                        "the check names no gradient of current factor that its spec assumes",
                    )),
                    _ => Err(format!("the framework gives no {}", path.join("."))),
                }
            }
            _ => Err(format!("nothing is named {root} here")),
        }
    }
}

/// What `block`'s wiring couples into `victim`, a part of a path, `[net]`,
/// a sensitive net of its schematic, by aggressor (`layout().coupling`).
fn coupling_into<'a>(block: &'a BlockUnderTest, victim: &str) -> Result<&'a Coupling, String> {
    let net = key_of(victim)
        .ok_or_else(|| format!("{LAYOUT}.{COUPLING} is read by a sensitive net's name"))?;
    block.coupling.get(net).ok_or_else(|| {
        if block.coupling.is_empty() {
            format!(
                "the block under test carries no coupling into {net}, which {LAYOUT}.{COUPLING} reads: its schematic declares no sensitive net"
            )
        } else {
            format!(
                "{net} is no sensitive net of the block's schematic, whose coupling {LAYOUT}.{COUPLING} reads: its sensitive nets are {}",
                listed(block.coupling.keys())
            )
        }
    })
}

/// `names`, sorted, as a message lists them: "a", "a and b", "a, b and c".
fn listed<'a>(names: impl Iterator<Item = &'a String>) -> String {
    let mut names: Vec<&str> = names.map(String::as_str).collect();
    names.sort();
    match names.as_slice() {
        [] => "none".to_string(),
        [one] => (*one).to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

impl Scope<'_> {
    /// The collection that `rest` of `layout()` reads across, a sensitive
    /// net's coupling by aggressor, `layout().coupling["ibias"]`, its
    /// aggressors sorted, as a map's keys are (`Crossing`); none where it
    /// reads none, `rest` another figure of the layout or one aggressor's.
    pub fn layout_crossing(&self, rest: &[String]) -> Result<Option<Crossing>, String> {
        let [field, victim] = rest else {
            return Ok(None);
        };
        if field != COUPLING {
            return Ok(None);
        }
        let Some(block) = self.block else {
            return Err(format!(
                "a spec's expectations alone read {LAYOUT}: a bench measures what is simulated"
            ));
        };
        let into = coupling_into(block, victim)?;
        let mut keys: Vec<(String, String)> = into
            .aggressors
            .keys()
            .map(|aggressor| (aggressor.clone(), key_part(aggressor)))
            .collect();
        keys.sort();
        Ok(Some(Crossing {
            at: 1,
            slice: false,
            keys,
            figures: false,
        }))
    }
}

/// `message` at `location` of `file`, where the model was read from one.
pub use spec_format::placed;

/// The value of `expression`, of `file`, in `scope`: each literal formula
/// that it reads in its literal's place, each other name's value read, the
/// expression typed in their units and evaluated; or why it has none, at its
/// place in the file.
pub fn evaluated(expression: &Expression, scope: &Scope, file: &str) -> Result<Value, String> {
    let mut converted = spec_format::tree(expression, false).map_err(|errors| {
        errors
            .into_iter()
            .map(|(at, message)| match at {
                Some(at) => format!("{file}:{}:{}: {message}", at.line, at.column),
                None => format!("{file}: {message}"),
            })
            .collect::<Vec<_>>()
            .join("\n")
    })?;
    // A literal formula reads as its literal, as the checker typed it.
    scope.formulas.in_place(&mut converted.tree);
    let mut values: BTreeMap<Vec<String>, Value> = BTreeMap::new();
    for (path, location) in spec_format::names(&converted.tree) {
        let value = scope
            .value(path)
            .map_err(|why| placed(file, location, &why))?;
        values.insert(path.to_vec(), value);
    }
    let units: BTreeMap<Vec<String>, String> = values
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

/// The elements of the list that `expression`, of `file`, names whole, a
/// type's repeated quantity or number parameter's value, `plates =
/// r().plates`: a path of `p()` or `r()` alone, read as `list` reads one,
/// which `scope`'s block's messages hold, each element typed and evaluated
/// as the name `r().plates[0]` is, in a unit and of a finite value, and
/// taken by `each`, which a parameter's binding holds it to, before the next
/// is read, so that the first that is refused is, as of a list of them; or
/// why it names none, at its place in the file, an element's refusal by its
/// path.
pub fn evaluated_list<T>(
    expression: &Expression,
    scope: &Scope,
    file: &str,
    mut each: impl FnMut(Value) -> Result<T, String>,
) -> Result<Vec<T>, String> {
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
    let at = &converted.tree.at;
    match &converted.tree.node {
        quantity::evaluator::Node::Name(path)
            if path.len() > 1 && (path[0] == PARAMETERS || path[0] == REQUIREMENTS) =>
        {
            let elements = scope
                .messages
                .list(&path[0], &path[1..])
                .map_err(|why| placed(file, at, &why))?;
            elements
                .into_iter()
                .map(|rest| {
                    let (value, _) = scope
                        .messages
                        .read(&path[0], &rest)
                        .map_err(|why| placed(file, at, &why))?;
                    let element: Vec<String> =
                        std::iter::once(path[0].clone()).chain(rest).collect();
                    let named = spec_format::shown(&element);
                    let tree = quantity::evaluator::Expr {
                        at: *at,
                        node: quantity::evaluator::Node::Name(element.clone()),
                    };
                    let units = BTreeMap::from([(element.clone(), value.unit.clone())]);
                    let values = BTreeMap::from([(element, value)]);
                    let checked = check(&tree, &units).map_err(|errors| {
                        errors
                            .iter()
                            .map(|error| {
                                placed(file, &error.at, &format!("{named}: {}", error.message))
                            })
                            .collect::<Vec<_>>()
                            .join("\n")
                    })?;
                    let value = evaluate(&checked, &values).map_err(|error| {
                        placed(file, &error.at, &format!("{named}: {}", error.message))
                    })?;
                    each(value).map_err(|why| placed(file, at, &format!("{named}: {why}")))
                })
                .collect()
        }
        _ => Err(placed(
            file,
            at,
            "a list parameter is a list of expressions, or a list of the block's parameters or requirements whole, as r().plates",
        )),
    }
}

/// `found` as the value of `field`, of `field_type`, which `name` names: a
/// number in `1`, a float's nearest float, an integer's whole and in its
/// range, a float's finite; or why it is none: the planner's binding of a
/// number, and the bench view's of a list's elements.
pub fn number_of(
    field: &FieldDescriptor,
    field_type: &FieldType,
    found: &Value,
    name: &str,
) -> Result<Field, String> {
    let number = value_in(found, "1", name)?;
    // Finite in `1` too, which a value finite in its own unit may not be,
    // `1e308 1/%`: no field holds an infinity that a bench didn't write.
    if !number.is_finite() {
        return Err(format!(
            "{name} is a number, and this is {} in 1, which isn't finite",
            ledare_literals::float(number)
        ));
    }
    let (FieldType::Integer(integer) | FieldType::IntegerList(integer)) = *field_type else {
        return Ok(match scalar(field) {
            // A float field holds the double's nearest float, as Python's
            // protobuf stores it.
            Some(ScalarType::Float) => {
                let narrowed = number as f32;
                if !narrowed.is_finite() {
                    return Err(format!(
                        "{name} is a float, and {} overflows it, rounding to infinity",
                        ledare_literals::float(number)
                    ));
                }
                Field::F32(narrowed)
            }
            _ => Field::F64(number),
        });
    };
    if let Some(why) = integer.refusal(number) {
        return Err(format!("{name} is {}, {why}", integer.name()));
    }
    // Whole and within its field's range, which `refusal` holds it to.
    Ok(match (integer.signed, integer.bits) {
        (true, 32) => Field::I32(number as i32),
        (true, _) => Field::I64(number as i64),
        (false, 32) => Field::U32(number as u32),
        (false, _) => Field::U64(number as u64),
    })
}

/// A scalar field's type, a repeated one's elements'.
pub fn scalar(field: &FieldDescriptor) -> Option<ScalarType> {
    match field.kind() {
        FieldKind::Singular(SingularKind::Scalar(scalar))
        | FieldKind::List(SingularKind::Scalar(scalar)) => Some(scalar),
        _ => None,
    }
}

/// `value` in `unit`, converted as `value_in` converts, which `what` names.
pub fn value_in(value: &Value, unit: &str, what: &str) -> Result<f64, String> {
    quantity::convert(value.value, &value.unit, unit).map_err(|error| format!("{what}: {error}"))
}
