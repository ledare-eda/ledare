// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The schemas that a bench and a spec are checked against: the block's
//! parameters and requirements messages and the condition's, as
//! descriptors; each measurement type's description, its parameters and
//! result with their descriptors, and its roles; and the ports of the block
//! under test.

use std::collections::{BTreeMap, BTreeSet};

use buffa::{ExtensionSet, UnknownFieldData, UnknownFields};
use buffa_descriptor::generated::descriptor::feature_set::FieldPresence;
use buffa_descriptor::generated::descriptor::field_descriptor_proto::Label;
use buffa_descriptor::generated::descriptor::{
    DescriptorProto, FeatureSet, FieldDescriptorProto, FileDescriptorSet,
};
use buffa_descriptor::{
    DescriptorPool, FieldDescriptor, FieldKind, MessageDescriptor, MessageIndex, ScalarType,
    SingularKind,
};
use quantity_rust_proto::ledare::DIMENSION;

use crate::diagnostic::listed;
use crate::expression::{index_of, key_of, slice_of};
use crate::roles::{ROLES, Role, role};

/// A measurement type of the library, as its description gives it
/// (`ledare_measurement`'s `<name>_description`): the name that a bench calls
/// it by, `amplifier_offset`; the full names of its parameters' and its
/// result's messages; the descriptors of both and their imports; its roles;
/// and whether it is a search, and of how many stages at most.
#[derive(Clone, Debug, PartialEq)]
pub struct MeasurementType {
    pub name: String,
    pub parameters: String,
    pub result: String,
    pub descriptors: FileDescriptorSet,
    pub roles: Vec<TypeRole>,
    pub search: bool,
    pub max_stages: u32,
}

impl MeasurementType {
    /// The type whose description `bytes` are, a binary
    /// `ledare.measurements.Description`, as `ledare_measurement`'s
    /// `<name>_description` writes it, under `name`, which a bench calls it
    /// by, its target's. Read by the description's field numbers, as no
    /// crate of description.proto can be built (its files are
    /// descriptor.proto's, which no crate of buffa's names): 2 and 3 its
    /// messages' full names, 4 their FileDescriptorSet, 5 and 6 whether it
    /// searches and over how many stages, 7 each role, a `RoleField` of its
    /// field (1), its message's full name (2) and whether it is repeated
    /// (3). A field of another number, as 1, the type's class's name, is
    /// skipped, as a reader of an older version skips a newer one's.
    pub fn from_description(name: &str, bytes: &[u8]) -> Result<MeasurementType, String> {
        let wrong = |what: &str| format!("{name}'s description: {what}");
        let fields = UnknownFields::decode_from_slice(bytes)
            .map_err(|error| wrong(&format!("it doesn't decode: {error}")))?;
        let text = |bytes: Vec<u8>, what: &str| {
            String::from_utf8(bytes).map_err(|_| wrong(&format!("its {what} isn't UTF-8")))
        };
        let mut described = MeasurementType {
            name: name.to_string(),
            parameters: String::new(),
            result: String::new(),
            descriptors: FileDescriptorSet::default(),
            roles: Vec::new(),
            search: false,
            max_stages: 0,
        };
        for field in fields {
            match (field.number, field.data) {
                (2, UnknownFieldData::LengthDelimited(bytes)) => {
                    described.parameters = text(bytes, "parameters' name")?;
                }
                (3, UnknownFieldData::LengthDelimited(bytes)) => {
                    described.result = text(bytes, "result's name")?;
                }
                (4, UnknownFieldData::LengthDelimited(bytes)) => {
                    let files = build_decode::decode::<FileDescriptorSet>(&bytes)
                        .map_err(|error| wrong(&format!("its files don't decode: {error}")))?;
                    described.descriptors.file.extend(files.file);
                }
                (5, UnknownFieldData::Varint(value)) => described.search = value != 0,
                (6, UnknownFieldData::Varint(value)) => {
                    described.max_stages = u32::try_from(value)
                        .map_err(|_| wrong("its max_stages is past 32 bits"))?;
                }
                (7, UnknownFieldData::LengthDelimited(bytes)) => {
                    described
                        .roles
                        .push(role_field(&bytes).map_err(|why| wrong(&why))?);
                }
                (2..=7, _) => {
                    return Err(wrong(&format!(
                        "its field {} is of another wire type",
                        field.number
                    )));
                }
                _ => {}
            }
        }
        if described.parameters.is_empty() || described.result.is_empty() {
            return Err(wrong("it names no parameters' or result's message"));
        }
        if !described.descriptors.file.is_empty() {
            let pool = DescriptorPool::new(described.descriptors.clone())
                .map_err(|error| wrong(&format!("its descriptors don't link: {error}")))?;
            if let Some(root) = pool.message_index(&described.result) {
                check_result_no_extension_ranges(&pool, root)
                    .and_then(|()| check_result_dimensions(&pool, root))
                    .map_err(|why| wrong(&why))?;
            }
        }
        Ok(described)
    }
}

/// Refuses a measurement type's result message if it or any message reachable
/// through its fields (singular, repeated, or map values) declares an
/// extension range.
pub fn check_result_no_extension_ranges(
    pool: &DescriptorPool,
    root: MessageIndex,
) -> Result<(), String> {
    let mut visited = BTreeSet::new();
    let mut pending = vec![root];
    while let Some(index) = pending.pop() {
        if !visited.insert(index) {
            continue;
        }
        let descriptor = pool.message(index);
        if !descriptor.extension_ranges().is_empty() {
            return Err(format!(
                "{} declares an extension range, which a measurement type's result may not: \
                 state the figure as a field of the result's message",
                descriptor.full_name()
            ));
        }
        for field in descriptor.fields() {
            match field.kind() {
                FieldKind::Singular(SingularKind::Message(child))
                | FieldKind::List(SingularKind::Message(child))
                | FieldKind::Map {
                    value: SingularKind::Message(child),
                    ..
                } => pending.push(child),
                _ => {}
            }
        }
    }
    Ok(())
}

/// Refuses a measurement type's result message if a Quantity field of it, or
/// of any message reachable through its fields (singular, repeated, or map
/// values), states no dimension or a level, alone or of a density
/// (`quantity::check_result_dimension`): a type gives a figure in its linear
/// unit, which a spec holds to a limit in the level. Where a type's
/// description is read, so that such a type plans and simulates nothing; its
/// extraction holds each result again (figures.rs), a replayed one's too.
pub fn check_result_dimensions(pool: &DescriptorPool, root: MessageIndex) -> Result<(), String> {
    let mut visited = BTreeSet::new();
    let mut pending = vec![root];
    while let Some(index) = pending.pop() {
        if !visited.insert(index) {
            continue;
        }
        let descriptor = pool.message(index);
        for field in descriptor.fields() {
            let child = match field.kind() {
                FieldKind::Singular(SingularKind::Message(child))
                | FieldKind::List(SingularKind::Message(child))
                | FieldKind::Map {
                    value: SingularKind::Message(child),
                    ..
                } => child,
                _ => continue,
            };
            if pool.message(child).full_name() != QUANTITY {
                pending.push(child);
                continue;
            }
            let full_name = format!("{}.{}", descriptor.full_name(), field.name());
            let Some(dimension) = field
                .options()
                .and_then(|options| options.extension(&DIMENSION))
            else {
                return Err(format!(
                    "{full_name}: a Quantity field states its dimension, [(ledare.dimension) = \
                     \"V/V\"], or \"any\""
                ));
            };
            quantity::check_result_dimension(&dimension)
                .map_err(|error| format!("{full_name}: {error}"))?;
        }
    }
    Ok(())
}

/// A `RoleField` of a description, by its field numbers.
fn role_field(bytes: &[u8]) -> Result<TypeRole, String> {
    let fields = UnknownFields::decode_from_slice(bytes)
        .map_err(|error| format!("a role doesn't decode: {error}"))?;
    let mut role = TypeRole {
        field: String::new(),
        reference: String::new(),
        repeated: false,
    };
    for field in fields {
        match (field.number, field.data) {
            (1, UnknownFieldData::LengthDelimited(bytes)) => {
                role.field = String::from_utf8(bytes).map_err(|_| "a role's field isn't UTF-8")?;
            }
            (2, UnknownFieldData::LengthDelimited(bytes)) => {
                role.reference =
                    String::from_utf8(bytes).map_err(|_| "a role's type isn't UTF-8")?;
            }
            (3, UnknownFieldData::Varint(value)) => role.repeated = value != 0,
            (1..=3, _) => {
                return Err(format!(
                    "a role's field {} is of another wire type",
                    field.number
                ));
            }
            _ => {}
        }
    }
    if role.field.is_empty() || role.reference.is_empty() {
        return Err("a role names no field or no type".to_string());
    }
    Ok(role)
}

/// A role of a type, as its description gives it: its parameters' field,
/// the full name of the reference that the field is, and whether it is
/// repeated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeRole {
    pub field: String,
    pub reference: String,
    pub repeated: bool,
}

/// A type as the checker reads it, its descriptors in the schema's pool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Typed {
    pub(crate) parameters: String,
    pub(crate) result: String,
}

/// What a bench and a spec are checked against: the descriptors of the
/// block's messages, of the condition and of every type, in one pool.
pub struct Schema {
    pub(crate) pool: DescriptorPool,
    pub(crate) parameters: String,
    pub(crate) requirements: String,
    pub(crate) condition: String,
    pub(crate) types: BTreeMap<String, Typed>,
    pub(crate) ports: Vec<String>,
    /// Each port's direction and role, by its name, where the schema's
    /// maker gives them (`with_port_kinds`).
    pub(crate) port_kinds: BTreeMap<String, (String, String)>,
    /// The block's declared port groups, in declaration order: each
    /// `(group_name, member_port_names)`, where the schema's maker gives them
    /// (`with_port_groups`).
    pub(crate) port_groups: Vec<(String, Vec<String>)>,
    /// The block's children, each its instance's name and its module's
    /// ports, each a port's name, direction and role, where the schema's
    /// maker gives them (`with_children`).
    pub(crate) children: Option<BTreeMap<String, PortKinds>>,
    /// The MOSFETs of the block's source schematic, by name, which
    /// `schematic()` reads, where the schema's maker gives them
    /// (`with_mosfets`).
    pub(crate) mosfets: Option<BTreeSet<String>>,
}

/// A module's ports, each its name, its direction and its role, by
/// circuit.proto's names (`Schema::with_port_kinds`).
pub type PortKinds = Vec<(String, String, String)>;

const QUANTITY: &str = "ledare.Quantity";

impl Schema {
    /// The schema of a block whose parameters and requirements are the
    /// messages `parameters` and `requirements` of `block`, a descriptor set,
    /// by their full names, whose conditions are `condition`'s
    /// (`ledare.Condition`), which `block` holds too, whose benches
    /// instantiate `types`, and whose ports are `ports`, in order; or why it
    /// isn't one: a message that the descriptors lack, two types of one
    /// name, or a type's roles that its description and its parameters
    /// state otherwise.
    pub fn new(
        block: FileDescriptorSet,
        parameters: &str,
        requirements: &str,
        condition: &str,
        types: Vec<MeasurementType>,
        ports: &[String],
    ) -> Result<Schema, String> {
        let mut pool = DescriptorPool::new(block)
            .map_err(|error| format!("the block's descriptors: {error}"))?;
        let mut by_name = BTreeMap::new();
        let mut described = Vec::new();
        for measurement in types {
            // A file that the pool holds already, by its name, is skipped.
            pool.add_file_descriptor_set(measurement.descriptors)
                .map_err(|error| format!("{}'s descriptors: {error}", measurement.name))?;
            let typed = Typed {
                parameters: measurement.parameters,
                result: measurement.result,
            };
            if by_name.insert(measurement.name.clone(), typed).is_some() {
                return Err(format!(
                    "two measurement types are named {}",
                    measurement.name
                ));
            }
            described.push((measurement.name, measurement.roles));
        }
        let mut named = vec![parameters, requirements, condition];
        for typed in by_name.values() {
            named.push(&typed.parameters);
            named.push(&typed.result);
        }
        for name in named {
            if pool.message_by_name(name).is_none() {
                return Err(format!("the descriptors have no message {name}"));
            }
        }
        for (name, roles) in &described {
            roles_agree(&pool, name, &by_name[name].parameters, roles)?;
            keywords_apart(&pool, name, &by_name[name].parameters)?;
            let result_idx = pool
                .message_index(&by_name[name].result)
                .expect("checked above");
            check_result_no_extension_ranges(&pool, result_idx)
                .and_then(|()| check_result_dimensions(&pool, result_idx))
                .map_err(|why| format!("{name}: {why}"))?;
        }
        if ports.is_empty() {
            return Err("the block under test has no ports".to_string());
        }
        Ok(Schema {
            pool,
            parameters: parameters.to_string(),
            requirements: requirements.to_string(),
            condition: condition.to_string(),
            types: by_name,
            ports: ports.to_vec(),
            port_kinds: BTreeMap::new(),
            port_groups: Vec::new(),
            children: None,
            mosfets: None,
        })
    }

    /// This schema with the MOSFETs of the block's source schematic, each by
    /// its device's name, as the circuit that its generator makes of its
    /// parameters on the PDK has them, before and after layout alike, which
    /// `schematic().mosfets["M0"]` reads: the checker refuses a name that
    /// isn't one; without them it leaves a name to the runner, which reads
    /// the same schematic.
    pub fn with_mosfets(mut self, mosfets: impl IntoIterator<Item = String>) -> Schema {
        self.mosfets = Some(mosfets.into_iter().collect());
        self
    }

    /// This schema with the block's children, the instances that its
    /// circuit's top module places, each by its name with its module's
    /// ports, each a port's name, direction and role, as `with_port_kinds`
    /// takes them, of which a driver's gate may be one, `child = part("X1")`: the
    /// checker refuses a child that the block doesn't place, and holds one
    /// to a logic gate's interface; without them it leaves a child to the
    /// runner, which holds it to the same as it builds the chain.
    pub fn with_children(
        mut self,
        children: impl IntoIterator<Item = (String, PortKinds)>,
    ) -> Schema {
        self.children = Some(children.into_iter().collect());
        self
    }

    /// This schema with each port's direction and role, by its name, as
    /// the block's circuit states them, by circuit.proto's names, `INPUT`
    /// and `SIGNAL`, to which the checker holds a driver's gate's ports
    /// (`chained_input`); without them it holds their names alone.
    pub fn with_port_kinds(
        mut self,
        kinds: impl IntoIterator<Item = (String, String, String)>,
    ) -> Schema {
        self.port_kinds = kinds
            .into_iter()
            .map(|(name, direction, role)| (name, (direction, role)))
            .collect();
        self
    }

    /// This schema with the block under test's declared port groups, in
    /// declaration order: each `(group_name, member_port_names)`, against
    /// which `sources_for(...)` checks repeated source role bindings.
    pub fn with_port_groups(
        mut self,
        groups: impl IntoIterator<Item = (String, Vec<String>)>,
    ) -> Schema {
        self.port_groups = groups.into_iter().collect();
        self
    }

    /// The member port names of port group `name` in declaration order, if
    /// declared on the block under test.
    pub fn port_group(&self, name: &str) -> Option<&[String]> {
        self.port_groups
            .iter()
            .find(|(group, _)| group == name)
            .map(|(_, members)| members.as_slice())
    }

    pub(crate) fn message(&self, full_name: &str) -> &MessageDescriptor {
        self.pool
            .message_by_name(full_name)
            .expect("the schema's messages are the pool's")
    }
}

/// That `name`'s parameters, `parameters`, have no field that an instance's
/// call names as the format's keyword (`names::INSTANCE`), which no instance
/// could set and which nothing would refuse.
fn keywords_apart(pool: &DescriptorPool, name: &str, parameters: &str) -> Result<(), String> {
    let message = pool
        .message_by_name(parameters)
        .expect("a type's parameters are the pool's");
    for (keyword, gives) in crate::names::INSTANCE {
        if message.field_by_name(keyword).is_some() {
            return Err(format!(
                "{name}'s parameters, {parameters}, have a field {keyword}, which no instance can set: an instance's {keyword} = ... is the format's keyword, which gives {gives}; name the field otherwise"
            ));
        }
    }
    Ok(())
}

/// That the roles of `name`'s description are the fields of its parameters,
/// `parameters`, that the checker reads as roles, each of its reference and
/// repetition, every reference one that it recognizes (`ROLES`).
fn roles_agree(
    pool: &DescriptorPool,
    name: &str,
    parameters: &str,
    roles: &[TypeRole],
) -> Result<(), String> {
    let message = pool
        .message_by_name(parameters)
        .expect("a type's parameters are the pool's");
    for described in roles {
        let field = &described.field;
        if role(&described.reference).is_none() {
            let known: Vec<&str> = ROLES.iter().map(|role| role.message).collect();
            return Err(format!(
                "{name}'s role {field} is a {}, which the format's checker doesn't recognize: it recognizes {}",
                described.reference,
                listed(&known)
            ));
        }
        let Some(found) = message.field_by_name(field) else {
            return Err(format!(
                "{name}'s description names a role {field}, which its parameters, {parameters}, lack"
            ));
        };
        let agrees = matches!(
            field_type(pool, found),
            FieldType::Role { role, repeated }
                if role.message == described.reference && repeated == described.repeated
        );
        if !agrees {
            return Err(format!(
                "{name}'s description says that its role {field} is {}{}, which its parameters' field isn't",
                if described.repeated {
                    "repeated "
                } else {
                    "a "
                },
                described.reference
            ));
        }
    }
    for field in message.fields() {
        if matches!(field_type(pool, field), FieldType::Role { .. })
            && !roles
                .iter()
                .any(|described| described.field == field.name())
        {
            return Err(format!(
                "{name}'s parameters' field {} is a role, which its description doesn't name",
                field.name()
            ));
        }
    }
    Ok(())
}

/// What a field holds, as the checker reads or sets it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldType {
    /// A `ledare.Quantity` of the dimension that it states, if it does.
    Quantity(Option<String>),
    /// A double or a float.
    Real,
    /// An integer of its width and signedness.
    Integer(Integer),
    Bool,
    String,
    /// A role, singular or repeated.
    Role {
        role: &'static Role,
        repeated: bool,
    },
    /// Another message, by its full name.
    Message(String),
    /// A map from strings to quantities of the dimension that it states.
    QuantityMap(Option<String>),
    /// A repeated `ledare.Quantity` of the dimension that it states, if it
    /// does.
    QuantityList(Option<String>),
    /// A repeated double or float.
    RealList,
    /// A repeated integer, each element of its width and signedness.
    IntegerList(Integer),
    /// A map from strings to messages that aren't quantities, by the
    /// values' full name.
    MessageMap(String),
    /// A repeated message that is no role, by its elements' full name.
    MessageList(String),
    /// Anything else: what it is.
    Other(String),
}

/// An integer field's range: its width and signedness, the type's
/// `int32`, `uint64` and so on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Integer {
    pub signed: bool,
    pub bits: u32,
}

/// The largest integer whose neighbours doubles write exactly too, 2^53 - 1:
/// an expression's value is a double, which beyond it may be another
/// integer than the one that its file writes.
const EXACT: f64 = 9_007_199_254_740_991.0;

impl Integer {
    pub fn new(signed: bool, bits: u32) -> Integer {
        Integer { signed, bits }
    }

    /// Its type's name, with its article: `an int32`, `a uint64`.
    pub fn name(self) -> String {
        let article = if self.signed { "an" } else { "a" };
        format!("{article} {}", self.type_name())
    }

    /// Its type's name: `int32`, `uint64`.
    pub fn type_name(self) -> String {
        if self.signed {
            format!("int{}", self.bits)
        } else {
            format!("uint{}", self.bits)
        }
    }

    /// The least and the most that it holds, of the integers that a double
    /// writes exactly.
    pub fn range(self) -> (f64, f64) {
        let most = if self.signed {
            self.bits - 1
        } else {
            self.bits
        };
        let most = (2f64.powi(i32::try_from(most).unwrap_or(64)) - 1.0).min(EXACT);
        let least = if self.signed { -most - 1.0 } else { 0.0 };
        (least.max(-EXACT), most)
    }

    /// Why `value`, an expression's, can't stand in the field, if it can't,
    /// as "the field is an int32, ..." ends: a value that isn't whole, or
    /// that is out of its range; what the checker refuses of a constant,
    /// and the runner of every value where it binds a parameter.
    pub fn refusal(self, value: f64) -> Option<String> {
        let (least, most) = self.range();
        if value.fract() != 0.0 || !value.is_finite() {
            return Some(format!("a whole number, not {value}"));
        }
        if value < least || value > most {
            return Some(format!("from {least} to {most}, not {value}"));
        }
        None
    }
}

/// What a singular field of `scalar` holds.
fn scalar_type(scalar: ScalarType) -> FieldType {
    match scalar {
        ScalarType::Double | ScalarType::Float => FieldType::Real,
        ScalarType::Bool => FieldType::Bool,
        ScalarType::String => FieldType::String,
        ScalarType::Bytes => FieldType::Other("bytes".to_string()),
        ScalarType::Int32 | ScalarType::Sint32 | ScalarType::Sfixed32 => {
            FieldType::Integer(Integer::new(true, 32))
        }
        ScalarType::Int64 | ScalarType::Sint64 | ScalarType::Sfixed64 => {
            FieldType::Integer(Integer::new(true, 64))
        }
        ScalarType::Uint32 | ScalarType::Fixed32 => FieldType::Integer(Integer::new(false, 32)),
        ScalarType::Uint64 | ScalarType::Fixed64 => FieldType::Integer(Integer::new(false, 64)),
    }
}

/// What `field` of `pool` holds.
pub fn field_type(pool: &DescriptorPool, field: &FieldDescriptor) -> FieldType {
    let dimension = || {
        field
            .options()
            .and_then(|options| options.extension(&DIMENSION))
    };
    let message = |kind: &SingularKind| match kind {
        SingularKind::Message(index) => Some(pool.message(*index).full_name().to_string()),
        _ => None,
    };
    match field.kind() {
        FieldKind::Singular(kind) => match &kind {
            SingularKind::Scalar(scalar) => scalar_type(*scalar),
            SingularKind::Enum(_) => FieldType::Other("an enum".to_string()),
            SingularKind::Message(_) => {
                let name = message(&kind).expect("a message field names its message");
                if name == QUANTITY {
                    FieldType::Quantity(dimension())
                } else if let Some(role) = role(&name) {
                    FieldType::Role {
                        role,
                        repeated: false,
                    }
                } else {
                    FieldType::Message(name)
                }
            }
        },
        FieldKind::List(kind) => match message(&kind) {
            Some(name) => match role(&name) {
                Some(role) => FieldType::Role {
                    role,
                    repeated: true,
                },
                None if name == QUANTITY => FieldType::QuantityList(dimension()),
                None => FieldType::MessageList(name),
            },
            None => match kind {
                SingularKind::Scalar(scalar) => match scalar_type(scalar) {
                    FieldType::Real => FieldType::RealList,
                    FieldType::Integer(integer) => FieldType::IntegerList(integer),
                    _ => FieldType::Other("a repeated field".to_string()),
                },
                _ => FieldType::Other("a repeated field".to_string()),
            },
        },
        FieldKind::Map { key, value } => {
            let string_key = key == ScalarType::String;
            match message(&value) {
                Some(name) if string_key && name == QUANTITY => FieldType::QuantityMap(dimension()),
                Some(name) if string_key => FieldType::MessageMap(name),
                _ => FieldType::Other("a map".to_string()),
            }
        }
    }
}

/// The fields of `message`, by name, in its order, for a message that lists
/// them.
pub fn field_names(message: &MessageDescriptor) -> Vec<String> {
    message
        .fields()
        .iter()
        .map(|field| field.name().to_string())
        .collect()
}

/// `message`'s field `name`, or why it has none: what it has instead.
pub fn field<'m>(
    message: &'m MessageDescriptor,
    name: &str,
    of: &str,
) -> Result<&'m FieldDescriptor, String> {
    message.field_by_name(name).ok_or_else(|| {
        format!(
            "{of} has no field {name}: its fields are {}",
            listed(&field_names(message))
        )
    })
}

/// An exact length, `ledare.Length` (ledare/units.proto), a whole number of
/// nanometres stated in nm or um, which an expression reads as a quantity
/// of length in nm, as `units.length_nm` reads it.
pub const LENGTH: &str = "ledare.Length";

/// The suffix of the name of an integer field of the PDK's descriptor that
/// is a length in whole nanometres, as it states its lengths, `min_width_nm`:
/// read as a quantity of length in nm, as an exact length is (`LENGTH`), by
/// the user's decision of 2026-11-19. Every field of pdk.proto so named is a
/// length; `min_area_nm2`, an area, isn't so named, and reads as a number.
pub const NANOMETRES: &str = "_nm";

/// Whether the field `name` of a message that `root` reads, an integer's, is
/// a length in nm: of the PDK's descriptor, `pdk()`, and named `*_nm`.
pub fn is_nanometres(root: &str, name: &str) -> bool {
    root == crate::expression::PDK && name.ends_with(NANOMETRES)
}

/// The field by which a repeated message's elements are read, as the PDK's
/// descriptor's classes are, `resistor_classes["poly_high"]`: their name,
/// as pdk.py's `resistor_class(name)` finds one.
pub const ELEMENT_NAME: &str = "name";

/// The message of the elements of `field` of `pool`, where it is a repeated
/// message, not a role's, whose elements are named, by a string field
/// `name` (`ELEMENT_NAME`), which an expression reads one of by its name.
pub fn named_elements<'p>(
    pool: &'p DescriptorPool,
    field: &FieldDescriptor,
) -> Option<&'p MessageDescriptor> {
    let FieldKind::List(SingularKind::Message(index)) = field.kind() else {
        return None;
    };
    let element = pool.message(index);
    if role(element.full_name()).is_some() {
        return None;
    }
    let name = element.field_by_name(ELEMENT_NAME)?;
    matches!(
        name.kind(),
        FieldKind::Singular(SingularKind::Scalar(ScalarType::String))
    )
    .then_some(element)
}

/// What a path of fields reads: a quantity's unit, its dimension's; the
/// map field and key that it read, where it read a key of a field of the
/// message itself, which a role of the same name may bind;
/// whether it is a number's field, not a quantity's, as Python reads
/// a float; whether it is an exact length (`ledare.Length`) or a PDK
/// `*_nm` integer, typed here in `m` while the runner reads it in `nm`;
/// and the collection that it reads across, where it reads one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    pub unit: String,
    pub keyed: Option<(String, String)>,
    pub number: bool,
    pub length: bool,
    pub crossed: Option<Crossed>,
    /// Whether it reads a bool, a condition, which only an expectation that
    /// holds conditions true reads (`read_condition`); its unit is none.
    pub condition: bool,
}

/// The collection that a path reads across, every element's figure, which
/// `each(...)` and `worst(...)` take: the index in the path of the part that
/// names its field, and the path to it as an expression writes it,
/// `curves.linearity`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crossed {
    pub at: usize,
    pub named: String,
}

/// Whether a path may read across a collection, every element's figure
/// (`read_path`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Across {
    /// It reads one figure: of the block's parameters, its requirements,
    /// the condition or the PDK's descriptor.
    Never,
    /// It reads one figure of a measure's result, whose collections an
    /// expectation's value of several could read across.
    Outside,
    /// It is a measure's result's, in the value of `each(...)` or
    /// `worst(...)`.
    Allowed,
    /// It is a type's repeated quantity or number parameter's value, a list
    /// of the block's quantities, exact lengths or numbers read whole, its
    /// every element in its order (`read_list`): it crosses that list alone,
    /// at its end.
    Whole,
}

/// What a collection that a path doesn't cross is read by, and, where
/// `across` says, that `each(...)` or `worst(...)` reads every one of, as
/// a refusal says.
fn read_one(named: &str, what: &str, example: &str, across: Across) -> String {
    if across == Across::Whole {
        return format!(
            "{named} is {what}, which a list parameter doesn't take whole: it takes a list of quantities, exact lengths or numbers whole, as r().plates, or a list of expressions"
        );
    }
    let every = if across == Across::Never {
        String::new()
    } else {
        format!(", or, as an expectation's value, every one, each({named}) or worst({named})")
    };
    format!("{named} is {what}, of which an expression reads one, as {named}{example}{every}")
}

/// Across the collection `named`, whose field's part is at `at` of its
/// path, of `what` kind, each element's figure from here on, recorded in
/// `crossed`: where `cross` and no other is crossed; else why not, with
/// how one element is read, `example`.
fn crossing(
    cross: Across,
    crossed: &mut Option<Crossed>,
    at: usize,
    named: &str,
    what: &str,
    example: &str,
) -> Result<(), String> {
    if cross != Across::Allowed {
        return Err(read_one(named, what, example, cross));
    }
    if let Some(other) = crossed {
        return Err(format!(
            "{named} is {what}, and the path reads across {} already: a path reads across one collection, every element's figure, as each(curve.linearity) or each(step.outputs.settling[0])",
            other.named
        ));
    }
    *crossed = Some(Crossed {
        at,
        named: named.to_string(),
    });
    Ok(())
}

/// The unit of the figure that `path` reads of `message`, which `of` names,
/// a quantity in its field's dimension, an exact length (`LENGTH`) in `m`'s,
/// as an integer of the PDK's descriptor named `*_nm` (`is_nanometres`), and
/// a number in `1`; through its messages' fields, its maps' figures by
/// their keys, its lists' by their positions, `error[0]`, from the end
/// where negative, and its repeated named messages' elements by their names
/// (`named_elements`); or why it reads none, and what it may read instead.
/// Where `cross` allows it, it may read across one collection, a map or a
/// list, every element's figure (`Crossed`): a map, or a list or a range of
/// its positions, `cycles[1:]`, where it names no element; and through it
/// to each element's field, `outputs.settling[0]`.
pub fn read_path(
    pool: &DescriptorPool,
    message: &str,
    of: &str,
    path: &[String],
    cross: Across,
) -> Result<Reading, String> {
    walk_path(pool, message, of, path, cross, false)
}

/// The unit of the elements of the list that `path` of `message`, which `of`
/// names, ends at, read whole, as a type's repeated quantity or number
/// parameter takes it, `plates = r().plates`: a list of quantities in its
/// field's dimension, of exact lengths in `m`'s, or of numbers in `1`, as
/// an element of one reads (`walk_fields`), walked to as `read_path` walks a
/// path, through its maps' and its named lists' elements by their keys and
/// its lists' by their positions, with whether it is a list; where it ends
/// at one figure, the figure's unit, and not; or why it reads neither, a map
/// or a range of a list among them.
pub fn read_list(
    pool: &DescriptorPool,
    message: &str,
    of: &str,
    path: &[String],
) -> Result<(String, bool), String> {
    let reading = walk_fields(pool, message, of, path, Across::Whole, false)?;
    Ok((reading.unit, reading.crossed.is_some()))
}

/// The collection that `path`, a path to a bool of `message`, which `of`
/// names, reads across, where `cross` allows it to and it does, as
/// `read_path` walks a path: a condition, or every element's, which an
/// expectation holds true (the Python's `expect_true`), and the map and
/// key that it reads (`Reading`); or why it reads none, a figure that isn't
/// a bool among them.
pub fn read_condition(
    pool: &DescriptorPool,
    message: &str,
    of: &str,
    path: &[String],
    cross: Across,
) -> Result<Reading, String> {
    let reading = walk_path(pool, message, of, path, cross, true)?;
    if !reading.condition {
        let named = std::iter::once(of.to_string())
            .chain(path.iter().cloned())
            .collect::<Vec<_>>();
        return Err(format!(
            "{} is a figure in {}, not a bool, a condition, which is_true holds true",
            crate::expression::shown(&named),
            if reading.number { "1" } else { &reading.unit }
        ));
    }
    Ok(reading)
}

/// `read_path`'s walk, which reads a bool too where `conditions` says
/// (`read_condition`); keyed by the map field of `message` itself and the
/// key that the path reads of it, where it reads one, of quantities, of
/// lengths or of messages, which a repeated role of the same name binds,
/// never by a map further in, nor by a list of named messages.
fn walk_path(
    pool: &DescriptorPool,
    message: &str,
    of: &str,
    path: &[String],
    cross: Across,
    conditions: bool,
) -> Result<Reading, String> {
    // A map's key alone: a key of a list of named messages, which the same
    // brackets read, is no map's.
    let is_map = |field: &str| {
        pool.message_by_name(message)
            .and_then(|descriptor| descriptor.field_by_name(field))
            .is_some_and(|found| matches!(found.kind(), FieldKind::Map { .. }))
    };
    let keyed = match path {
        [field, key, ..] if is_map(field) => {
            key_of(key).map(|key| (field.clone(), key.to_string()))
        }
        _ => None,
    };
    walk_fields(pool, message, of, path, cross, conditions)
        .map(|reading| Reading { keyed, ..reading })
}

/// `walk_path`'s walk of the fields, its reading keyed by nothing.
fn walk_fields(
    pool: &DescriptorPool,
    message: &str,
    of: &str,
    path: &[String],
    cross: Across,
    conditions: bool,
) -> Result<Reading, String> {
    let mut descriptor = pool
        .message_by_name(message)
        .expect("a schema's messages are its pool's");
    let mut named = of.to_string();
    let mut rest = path;
    let mut crossed: Option<Crossed> = None;
    loop {
        let Some((first, after)) = rest.split_first() else {
            return Err(format!(
                "{named} is a message, which an expression reads a figure of: its fields are {}",
                listed(&field_names(descriptor))
            ));
        };
        let at = path.len() - rest.len();
        if key_of(first).is_some() || index_of(first).is_some() || slice_of(first).is_some() {
            return Err(format!(
                "{named} is a message, whose fields an expression reads by name, not by a key or a position: its fields are {}",
                listed(&field_names(descriptor))
            ));
        }
        let found = field(descriptor, first, &named)?;
        named = format!("{named}.{first}");
        let mut across = |what: &str, example: &str, named: &str| {
            crossing(cross, &mut crossed, at, named, what, example)
        };
        let next = after.first();
        let key = next.and_then(|part| key_of(part));
        let index = next.and_then(|part| index_of(part));
        let slice = next.and_then(|part| slice_of(part));
        if let Some(element) = named_elements(pool, found) {
            if let Some(key) = key {
                named = format!("{named}[{}]", crate::print::quote(key));
                descriptor = element;
                rest = &after[1..];
                continue;
            }
            if index.is_some() || slice.is_some() {
                return Err(format!(
                    "{named} is a list of messages each named by its {ELEMENT_NAME}, of which an expression reads one by its name, as {named}[\"...\"], not by its position"
                ));
            }
            across("a list of named messages", "[\"...\"]", &named)?;
            if after.is_empty() {
                return Err(format!(
                    "{named} is a list of messages, whose fields an expression reads, as {named}.{}",
                    field_names(element).first().cloned().unwrap_or_default()
                ));
            }
            descriptor = element;
            rest = after;
            continue;
        }
        let quantity = |dimension: Option<String>, named: &str| match dimension.as_deref() {
            None => Err(format!(
                "{named} states no dimension, (ledare.dimension), which a check reads"
            )),
            Some(quantity::ANY) => Err(format!(
                "{named} is of dimension any, which no check can type: an expression reads a figure of a stated dimension"
            )),
            Some(dimension) => Ok(dimension.to_string()),
        };
        let figure = |unit: Result<String, String>, crossed: Option<Crossed>, length: bool| {
            unit.map(|unit| Reading {
                unit,
                keyed: None,
                number: false,
                length,
                crossed,
                condition: false,
            })
        };
        // What a part after a figure is refused as.
        let ends = |named: &str, what: &str, parts: &[String]| -> Result<(), String> {
            match parts.first() {
                None => Ok(()),
                Some(part)
                    if key_of(part).is_some()
                        || index_of(part).is_some()
                        || slice_of(part).is_some() =>
                {
                    Err(format!(
                        "{named} is {what}, no map or list, of which no element is read"
                    ))
                }
                Some(_) => Err(format!("{named} is {what}, which has no fields")),
            }
        };
        match field_type(pool, found) {
            FieldType::Quantity(dimension) => {
                ends(&named, "a quantity", after)?;
                return figure(quantity(dimension, &named), crossed, false);
            }
            FieldType::Integer(_) if is_nanometres(of, first) => {
                ends(&named, "a length", after)?;
                return figure(Ok("m".to_string()), crossed, true);
            }
            FieldType::Real | FieldType::Integer(_) => {
                ends(&named, "a number", after)?;
                return Ok(Reading {
                    unit: "1".to_string(),
                    keyed: None,
                    number: true,
                    length: false,
                    crossed,
                    condition: false,
                });
            }
            FieldType::QuantityMap(dimension) => {
                if cross == Across::Whole && key.is_none() {
                    return Err(read_one(&named, "a map of quantities", "", cross));
                }
                if index.is_some() || slice.is_some() {
                    return Err(format!(
                        "{named} is a map, which is read by its key, a string, as {named}[\"VDD\"], and has no order of its own to read a position or a range of"
                    ));
                }
                if let Some(key) = key {
                    let keyed = format!("{named}[{}]", crate::print::quote(key));
                    ends(&keyed, "a quantity", &after[1..])?;
                    let unit = quantity(dimension, &named);
                    return figure(unit, crossed, false);
                }
                let example = match next {
                    Some(part) => part.clone(),
                    None => "VDD".to_string(),
                };
                across(
                    "a map of quantities",
                    &format!("[{q_example}]", q_example = crate::print::quote(&example)),
                    &named,
                )?;
                ends(
                    &named,
                    "a map of quantities, each element a quantity",
                    after,
                )?;
                return figure(quantity(dimension, &named), crossed, false);
            }
            FieldType::QuantityList(dimension) => {
                if key.is_some() {
                    return Err(format!(
                        "{named} is a list, which is read by its position, an integer, as {named}[0], not by a key"
                    ));
                }
                if cross == Across::Whole && index.is_none() {
                    return whole(&named, slice.is_some(), after, at)
                        .and_then(|crossed| figure(quantity(dimension, &named), crossed, false));
                }
                let remaining = if index.is_some() {
                    &after[1..]
                } else {
                    if slice.is_some() || after.is_empty() {
                        across("a list of quantities", "[0]", &named)?;
                    }
                    if slice.is_some() { &after[1..] } else { after }
                };
                ends(
                    &named,
                    "a list of quantities, each element a quantity",
                    remaining,
                )?;
                return figure(quantity(dimension, &named), crossed, false);
            }
            FieldType::MessageMap(value) => {
                if cross == Across::Whole && key.is_none() {
                    let what = if value == LENGTH {
                        "a map of lengths"
                    } else {
                        "a map of messages"
                    };
                    return Err(read_one(&named, what, "", cross));
                }
                if index.is_some() || slice.is_some() {
                    return Err(format!(
                        "{named} is a map, which is read by its key, a string, as {named}[\"...\"], and has no order of its own to read a position or a range of"
                    ));
                }
                descriptor = pool
                    .message_by_name(&value)
                    .expect("a map's values' message is its pool's");
                match key {
                    Some(key) => {
                        named = format!("{named}[{}]", crate::print::quote(key));
                        rest = &after[1..];
                    }
                    None => {
                        if value == LENGTH {
                            across("a map of lengths", "[\"...\"]", &named)?;
                        } else {
                            across("a map of messages", "[\"...\"].field", &named)?;
                        }
                        rest = after;
                    }
                }
                if value == LENGTH {
                    return element_length(&named, key.is_some(), rest, crossed);
                }
            }
            FieldType::MessageList(element) => {
                if key.is_some() {
                    return Err(format!(
                        "{named} is a list, which is read by its position, an integer, as {named}[0], not by a key"
                    ));
                }
                descriptor = pool
                    .message_by_name(&element)
                    .expect("a list's elements' message is its pool's");
                if element == LENGTH && cross == Across::Whole && index.is_none() {
                    return whole(&named, slice.is_some(), after, at)
                        .and_then(|crossed| figure(Ok("m".to_string()), crossed, true));
                }
                if let Some(index) = index {
                    named = format!("{named}[{index}]");
                    rest = &after[1..];
                } else {
                    if element == LENGTH {
                        across("a list of lengths", "[0]", &named)?;
                    } else {
                        across("a list of messages", "[0].field", &named)?;
                    }
                    rest = if slice.is_some() { &after[1..] } else { after };
                }
                if element == LENGTH {
                    return element_length(&named, index.is_some(), rest, crossed);
                }
            }
            FieldType::Message(name) if name == LENGTH => {
                if !after.is_empty() {
                    return Err(format!(
                        "{named} is a length, which an expression reads whole, as a quantity of length"
                    ));
                }
                return figure(Ok("m".to_string()), crossed, true);
            }
            FieldType::Message(name) => {
                descriptor = pool
                    .message_by_name(&name)
                    .expect("a message field's message is its pool's");
                rest = after;
            }
            FieldType::Bool if conditions => {
                ends(&named, "a bool", after)?;
                return Ok(Reading {
                    unit: String::new(),
                    keyed: None,
                    number: false,
                    length: false,
                    crossed,
                    condition: true,
                });
            }
            FieldType::Bool => {
                return Err(format!("{named} is a bool, which an expression can't read"));
            }
            FieldType::String => {
                return Err(format!(
                    "{named} is a string, which an expression can't read"
                ));
            }
            FieldType::Role { .. } => {
                return Err(format!("{named} is a role, which an expression can't read"));
            }
            list @ (FieldType::RealList | FieldType::IntegerList(_)) => {
                // Of the block's parameters, requirements and the PDK's
                // descriptor alone: a measure's result's numbers are of no
                // unit that an expression knows, as a step's samples in V
                // are, which its type reads.
                let roots = [
                    crate::expression::PARAMETERS,
                    crate::expression::REQUIREMENTS,
                    crate::expression::PDK,
                ];
                if !roots.contains(&of) {
                    return Err(format!(
                        "{named} is a list of numbers, which an expression can't read of a measure's result, whose unit it doesn't know"
                    ));
                }
                if key.is_some() {
                    return Err(format!(
                        "{named} is a list, which is read by its position, an integer, as {named}[0], not by a key"
                    ));
                }
                // Of integers of the PDK's descriptor named `*_nm`, each a
                // length in whole nanometres, as its singular figure is.
                let length = matches!(list, FieldType::IntegerList(_)) && is_nanometres(of, first);
                let element = |crossed: Option<Crossed>| {
                    if length {
                        figure(Ok("m".to_string()), crossed, true)
                    } else {
                        Ok(Reading {
                            unit: "1".to_string(),
                            keyed: None,
                            number: true,
                            length: false,
                            crossed,
                            condition: false,
                        })
                    }
                };
                if cross == Across::Whole && index.is_none() {
                    return whole(&named, slice.is_some(), after, at).and_then(element);
                }
                let Some(index) = index else {
                    return Err(format!(
                        "{named} is a list of numbers, of which an expression reads one by its position, as {named}[0]"
                    ));
                };
                let what = if length { "a length" } else { "a number" };
                ends(&format!("{named}[{index}]"), what, &after[1..])?;
                return element(crossed);
            }
            FieldType::Other(what) => {
                return Err(format!("{named} is {what}, which an expression can't read"));
            }
        }
    }
}

/// The list `named`, of quantities, exact lengths or numbers, whose field's part
/// is at `at` of its path, read whole as a type's repeated quantity
/// parameter takes it (`Across::Whole`), where its path ends at it: not a
/// range of it, where `slice` says that the path reads one, nor anything
/// after it, `rest`.
fn whole(named: &str, slice: bool, rest: &[String], at: usize) -> Result<Option<Crossed>, String> {
    if slice {
        return Err(format!(
            "{named} is a list, of which a list parameter takes no range: it takes a list of quantities, exact lengths or numbers whole, its path alone, or a list of expressions"
        ));
    }
    if !rest.is_empty() {
        return Err(format!(
            "{named} is a list of figures, which has no fields: a list parameter takes a list of quantities, exact lengths or numbers whole, its path alone, or a list of expressions"
        ));
    }
    Ok(Some(Crossed {
        at,
        named: named.to_string(),
    }))
}

/// An element of a list or a map of exact lengths, read whole as a quantity
/// of length, as a singular exact length is, where nothing of the path is
/// left after it (`rest`): `named` names the element where `one` says that
/// the path reads one, else the collection that it reads across.
fn element_length(
    named: &str,
    one: bool,
    rest: &[String],
    crossed: Option<Crossed>,
) -> Result<Reading, String> {
    if !rest.is_empty() {
        let what = if one {
            "a length, which an expression reads whole"
        } else {
            "a list or a map of lengths, each of which an expression reads whole"
        };
        return Err(format!("{named} is {what}, as a quantity of length"));
    }
    Ok(Reading {
        unit: "m".to_string(),
        keyed: None,
        number: false,
        length: true,
        crossed,
        condition: false,
    })
}

/// Whether `field` of `message` is required: `LEGACY_REQUIRED` by its own
/// features or the nearest that its messages or its file set, or `required`
/// in proto2. Read from the raw descriptors, as buffa reports every singular
/// message field's presence as explicit (proposals/done/stick.md, "The
/// protobuf library").
pub fn is_required(pool: &DescriptorPool, message: &str, field: &FieldDescriptor) -> bool {
    let Some(file) = pool.file_containing_symbol(message) else {
        return false;
    };
    let package = file.package.as_deref().unwrap_or("");
    let relative = if package.is_empty() {
        Some(message)
    } else {
        message
            .strip_prefix(package)
            .and_then(|rest| rest.strip_prefix('.'))
    };
    let Some(relative) = relative else {
        return false;
    };
    let mut chain: Vec<&DescriptorProto> = Vec::new();
    for name in relative.split('.') {
        let candidates = match chain.last() {
            Some(parent) => &parent.nested_type,
            None => &file.message_type,
        };
        match candidates.iter().find(|m| m.name.as_deref() == Some(name)) {
            Some(found) => chain.push(found),
            None => return false,
        }
    }
    let Some(raw) = chain.last().and_then(|m| {
        m.field
            .iter()
            .find(|f| f.number == Some(i32::try_from(field.number()).unwrap_or(-1)))
    }) else {
        return false;
    };
    required(
        file.options
            .as_option()
            .and_then(|o| presence(o.features.as_option())),
        &chain,
        raw,
    )
}

fn presence(features: Option<&FeatureSet>) -> Option<FieldPresence> {
    features.and_then(|f| f.field_presence)
}

fn required(
    file: Option<FieldPresence>,
    chain: &[&DescriptorProto],
    field: &FieldDescriptorProto,
) -> bool {
    if field.label == Some(Label::LABEL_REQUIRED) {
        return true;
    }
    let own = field
        .options
        .as_option()
        .and_then(|options| presence(options.features.as_option()));
    let inherited = || {
        chain
            .iter()
            .rev()
            .find_map(|message| {
                message
                    .options
                    .as_option()
                    .and_then(|options| presence(options.features.as_option()))
            })
            .or(file)
    };
    own.or_else(inherited) == Some(FieldPresence::LEGACY_REQUIRED)
}
