// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Each call's extraction, as the pool keeps it by its id
//! (`extracted.binpb`, rounds.rs's `collected`): a message of the result type
//! that its call's measurement type declares (`Description.result`), decoded
//! by the types' descriptors and validated so every `ledare.Quantity` field of
//! every visited message (declared fields, including unset fields' and empty
//! collections' `(ledare.dimension)` annotations, plus set registered
//! extensions recursively) has a valid `(ledare.dimension)`, and every present
//! quantity has both `value` and `unit` in the exact unit string stated by its
//! field's `(ledare.dimension)` (unless `"any"`), or why the call has none — a
//! type's error, the runner's refusal, a result of another message type, or a
//! quantity missing its value/unit or in another unit than its field states;
//! and the figures that a spec's expressions read of it, as a Python spec's
//! test read its measurement's result (`scope::read`).

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::sync::Arc;

use buffa::ExtensionSet;
use buffa_descriptor::reflect::{DynamicMessage, MapKey, ReflectMessage, Value as Field};
use buffa_descriptor::{DescriptorPool, FieldDescriptor, FieldKind, MessageIndex, SingularKind};
use quantity::evaluator::Value;
use quantity_rust_proto::ledare::DIMENSION;
use spec_format::MeasurementType;
use spec_format::model::{Bench, Spec};

use crate::load::Loaded;
use crate::protocol;
use crate::protocol::response::Outcome;
use crate::scope::{Crossing, condition, crossing, read};

const QUANTITY: &str = "ledare.Quantity";

/// The measurement type and declared result message (`Description.result`)
/// that a measure of a spec's test is declared to return.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredResult {
    pub type_name: String,
    pub result: String,
}

/// The result message that each call's measure is declared to return, keyed by
/// `(test_name, measure_name)` — the first and third `/`-separated parts of a
/// call id `<test>/<index>/<measure>/<sample>`.
#[derive(Clone, Debug, Default)]
pub struct ExpectedResults {
    by_test: BTreeMap<String, BTreeMap<String, DeclaredResult>>,
}

impl ExpectedResults {
    /// Expected results for every test and measure of `loaded`.
    pub fn from_loaded(loaded: &Loaded) -> ExpectedResults {
        ExpectedResults::new(&loaded.spec, &loaded.bench, &loaded.types)
    }

    /// Expected results for every test and measure of `spec`, resolved through
    /// `bench`'s measurement instances and `types`' descriptions.
    pub fn new(spec: &Spec, bench: &Bench, types: &[MeasurementType]) -> ExpectedResults {
        let types_by_name: HashMap<&str, &MeasurementType> =
            types.iter().map(|t| (t.name.as_str(), t)).collect();
        let instances_by_name: HashMap<&str, &str> = bench
            .measurements
            .iter()
            .map(|i| (i.name.as_str(), i.r#type.name.as_str()))
            .collect();
        let mut expected = ExpectedResults::default();
        for test in &spec.tests {
            for measure in &test.measures {
                let Some(type_name) = instances_by_name.get(measure.instance.name.as_str()) else {
                    continue;
                };
                let Some(measurement) = types_by_name.get(type_name) else {
                    continue;
                };
                expected.insert(
                    test.name.clone(),
                    measure.name.clone(),
                    DeclaredResult {
                        type_name: measurement.name.clone(),
                        result: measurement.result.clone(),
                    },
                );
            }
        }
        expected
    }

    /// Records the declared result for `test`'s measure `measure`.
    pub fn insert(
        &mut self,
        test: impl Into<String>,
        measure: impl Into<String>,
        declared: DeclaredResult,
    ) {
        self.by_test
            .entry(test.into())
            .or_default()
            .insert(measure.into(), declared);
    }

    /// The declared result of `test`'s measure `measure`, if any.
    pub fn get(&self, test: &str, measure: &str) -> Option<&DeclaredResult> {
        self.by_test.get(test)?.get(measure)
    }

    /// The measure name and declared result for a call id
    /// `<test>/<index>/<measure>/<sample>`, if declared.
    pub fn for_call<'a>(&self, id: &'a str) -> Option<(&'a str, &DeclaredResult)> {
        let mut parts = id.split('/');
        let (Some(test), Some(_index), Some(measure), Some(_sample), None) = (
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        ) else {
            return None;
        };
        self.get(test, measure).map(|declared| (measure, declared))
    }
}

/// Caches `ledare.Quantity`'s pool index and each `ledare.Quantity` field's or
/// extension's validated `(ledare.dimension)` option (keyed by
/// `(MessageIndex, field_number)`), so validating a population of many samples
/// parses each field's dimension once.
struct DimensionCache {
    quantity: Option<MessageIndex>,
    fields: HashMap<(MessageIndex, u32), Result<String, String>>,
}

impl DimensionCache {
    fn new(pool: &DescriptorPool) -> Self {
        Self {
            quantity: pool.message_index(QUANTITY),
            fields: HashMap::new(),
        }
    }

    fn is_quantity(&self, index: MessageIndex) -> bool {
        self.quantity == Some(index)
    }

    fn dimension(
        &mut self,
        owner: MessageIndex,
        field: &FieldDescriptor,
        full_name: impl FnOnce() -> String,
    ) -> Result<&str, &str> {
        let key = (owner, field.number());
        let entry = self.fields.entry(key).or_insert_with(|| {
            let Some(dimension) = field
                .options()
                .and_then(|options| options.extension(&DIMENSION))
            else {
                return Err(format!(
                    "{}: a Quantity field states its dimension, [(ledare.dimension) = \"V/V\"], or \"any\"",
                    full_name()
                ));
            };
            if let Err(error) = quantity::check_dimension(&dimension) {
                return Err(format!("{}: {error}", full_name()));
            }
            Ok(dimension)
        });
        entry.as_deref().map_err(String::as_str)
    }
}

/// Stack-allocated path segments built lazily into a field path only on error,
/// keeping the valid fast path allocation-free.
enum PathNode<'a> {
    Root,
    Field {
        parent: &'a PathNode<'a>,
        name: &'a str,
    },
    Index {
        parent: &'a PathNode<'a>,
        index: usize,
    },
    Key {
        parent: &'a PathNode<'a>,
        key: &'a MapKey,
    },
}

impl PathNode<'_> {
    fn format(&self) -> String {
        let mut chain = Vec::new();
        let mut current = self;
        while !matches!(current, PathNode::Root) {
            chain.push(current);
            current = match current {
                PathNode::Root => unreachable!(),
                PathNode::Field { parent, .. }
                | PathNode::Index { parent, .. }
                | PathNode::Key { parent, .. } => parent,
            };
        }
        let mut out = String::new();
        for node in chain.into_iter().rev() {
            match node {
                PathNode::Root => {}
                PathNode::Field { name, .. } => {
                    if !out.is_empty() {
                        out.push('.');
                    }
                    out.push_str(name);
                }
                PathNode::Index { index, .. } => {
                    let _ = write!(out, "[{index}]");
                }
                PathNode::Key { key, .. } => match key {
                    MapKey::String(s) => {
                        let _ = write!(out, "[{}]", spec_format::quote(s));
                    }
                    MapKey::Bool(b) => {
                        let _ = write!(out, "[{b}]");
                    }
                    MapKey::I32(n) => {
                        let _ = write!(out, "[{n}]");
                    }
                    MapKey::I64(n) => {
                        let _ = write!(out, "[{n}]");
                    }
                    MapKey::U32(n) => {
                        let _ = write!(out, "[{n}]");
                    }
                    MapKey::U64(n) => {
                        let _ = write!(out, "[{n}]");
                    }
                },
            }
        }
        out
    }
}

fn cmp_map_key(a: &MapKey, b: &MapKey) -> Ordering {
    match (a, b) {
        (MapKey::String(x), MapKey::String(y)) => x.cmp(y),
        (MapKey::Bool(x), MapKey::Bool(y)) => x.cmp(y),
        (MapKey::I32(x), MapKey::I32(y)) => x.cmp(y),
        (MapKey::I64(x), MapKey::I64(y)) => x.cmp(y),
        (MapKey::U32(x), MapKey::U32(y)) => x.cmp(y),
        (MapKey::U64(x), MapKey::U64(y)) => x.cmp(y),
        _ => Ordering::Equal,
    }
}

fn check_quantity(
    found: &DynamicMessage,
    dimension: &str,
    path: &PathNode<'_>,
    problems: &mut Vec<String>,
) {
    let field = |name: &str| {
        found
            .message_descriptor()
            .field_by_name(name)
            .and_then(|field| found.field_by_number(field.number()))
    };
    let has_value = matches!(field("value"), Some(Field::F64(_)));
    let unit = match field("unit") {
        Some(Field::String(unit)) => Some(unit.as_str()),
        _ => None,
    };
    let Some(unit) = (match (has_value, unit) {
        (true, Some(unit)) => Some(unit),
        (false, None) => {
            problems.push(format!(
                "{} is a quantity without its value and its unit",
                path.format()
            ));
            None
        }
        (false, Some(_)) => {
            problems.push(format!("{} is a quantity without its value", path.format()));
            None
        }
        (true, None) => {
            problems.push(format!("{} is a quantity without its unit", path.format()));
            None
        }
    }) else {
        return;
    };
    if dimension == quantity::ANY {
        if let Err(error) = quantity::check_unit(unit) {
            problems.push(format!("{}: {error}", path.format()));
        }
        return;
    }
    // `dimension` has already passed `quantity::check_dimension`, so plain
    // string equality guarantees the unit is valid and of that dimension.
    if unit == dimension {
        return;
    }
    let where_path = path.format();
    if let Err(error) = quantity::of_dimension(unit, dimension) {
        problems.push(format!("{where_path}: {error}"));
        return;
    }
    if matches!(quantity::kind(unit), Ok("level")) {
        problems.push(format!(
            "{where_path} is in \"{unit}\", a level, where its field states \"{dimension}\": \
             return it in \"{dimension}\", and let the spec state its limit in \"{unit}\""
        ));
    } else {
        problems.push(format!(
            "{where_path} is in \"{unit}\", where its field states \"{dimension}\": \
             return it in \"{dimension}\", or state [(ledare.dimension) = \"{unit}\"] on the field"
        ));
    }
}

struct Validator<'a> {
    pool: &'a DescriptorPool,
    cache: &'a mut DimensionCache,
}

/// Identifies a declared field or registered extension on a visited message.
struct CheckedField<'a> {
    owner: MessageIndex,
    field: &'a FieldDescriptor,
    segment_name: &'a str,
}

impl Validator<'_> {
    fn check_field(
        &mut self,
        target: CheckedField<'_>,
        full_name: impl FnOnce() -> String,
        value: Option<&Field>,
        path: &PathNode<'_>,
        problems: &mut Vec<String>,
    ) {
        let CheckedField {
            owner,
            field,
            segment_name,
        } = target;
        match field.kind() {
            FieldKind::Singular(SingularKind::Message(index)) => {
                if self.cache.is_quantity(index) {
                    // Check the field's `(ledare.dimension)` annotation even
                    // when unset, matching `quantity.py`'s `_problems`.
                    let dimension = match self.cache.dimension(owner, field, full_name) {
                        Ok(dimension) => dimension,
                        Err(error) => {
                            problems.push(error.to_string());
                            return;
                        }
                    };
                    if let Some(Field::Message(inner)) = value {
                        let at = PathNode::Field {
                            parent: path,
                            name: segment_name,
                        };
                        check_quantity(inner, dimension, &at, problems);
                    }
                } else if let Some(Field::Message(inner)) = value {
                    let at = PathNode::Field {
                        parent: path,
                        name: segment_name,
                    };
                    self.check_message(inner, &at, problems);
                }
            }
            FieldKind::List(SingularKind::Message(index)) => {
                if self.cache.is_quantity(index) {
                    // Check the field's `(ledare.dimension)` annotation even
                    // when the repeated field is empty, matching `quantity.py`.
                    let dimension = match self.cache.dimension(owner, field, full_name) {
                        Ok(dimension) => dimension,
                        Err(error) => {
                            problems.push(error.to_string());
                            return;
                        }
                    };
                    if let Some(Field::List(elements)) = value {
                        let field_path = PathNode::Field {
                            parent: path,
                            name: segment_name,
                        };
                        for (i, element) in elements.iter().enumerate() {
                            if let Field::Message(inner) = element {
                                let at = PathNode::Index {
                                    parent: &field_path,
                                    index: i,
                                };
                                check_quantity(inner, dimension, &at, problems);
                            }
                        }
                    }
                } else if let Some(Field::List(elements)) = value {
                    let field_path = PathNode::Field {
                        parent: path,
                        name: segment_name,
                    };
                    for (i, element) in elements.iter().enumerate() {
                        if let Field::Message(inner) = element {
                            let at = PathNode::Index {
                                parent: &field_path,
                                index: i,
                            };
                            self.check_message(inner, &at, problems);
                        }
                    }
                }
            }
            FieldKind::Map {
                value: SingularKind::Message(index),
                ..
            } => {
                if self.cache.is_quantity(index) {
                    // Check the field's `(ledare.dimension)` annotation even
                    // when the map is empty, matching `quantity.py`.
                    let dimension = match self.cache.dimension(owner, field, full_name) {
                        Ok(dimension) => dimension,
                        Err(error) => {
                            problems.push(error.to_string());
                            return;
                        }
                    };
                    if let Some(Field::Map(map)) = value {
                        if map.is_empty() {
                            return;
                        }
                        let field_path = PathNode::Field {
                            parent: path,
                            name: segment_name,
                        };
                        let mut keyed_problems: Vec<(&MapKey, Vec<String>)> = Vec::new();
                        for (key, entry) in map.iter() {
                            if let Field::Message(inner) = entry {
                                let at = PathNode::Key {
                                    parent: &field_path,
                                    key,
                                };
                                let mut entry_problems = Vec::new();
                                check_quantity(inner, dimension, &at, &mut entry_problems);
                                if !entry_problems.is_empty() {
                                    keyed_problems.push((key, entry_problems));
                                }
                            }
                        }
                        if keyed_problems.len() > 1 {
                            keyed_problems.sort_by(|(a, _), (b, _)| cmp_map_key(a, b));
                        }
                        for (_, entry_problems) in keyed_problems {
                            problems.extend(entry_problems);
                        }
                    }
                } else if let Some(Field::Map(map)) = value {
                    if map.is_empty() {
                        return;
                    }
                    let field_path = PathNode::Field {
                        parent: path,
                        name: segment_name,
                    };
                    let mut keyed_problems: Vec<(&MapKey, Vec<String>)> = Vec::new();
                    for (key, entry) in map.iter() {
                        if let Field::Message(inner) = entry {
                            let at = PathNode::Key {
                                parent: &field_path,
                                key,
                            };
                            let mut entry_problems = Vec::new();
                            self.check_message(inner, &at, &mut entry_problems);
                            if !entry_problems.is_empty() {
                                keyed_problems.push((key, entry_problems));
                            }
                        }
                    }
                    if keyed_problems.len() > 1 {
                        keyed_problems.sort_by(|(a, _), (b, _)| cmp_map_key(a, b));
                    }
                    for (_, entry_problems) in keyed_problems {
                        problems.extend(entry_problems);
                    }
                }
            }
            _ => {}
        }
    }

    fn check_message(
        &mut self,
        message: &DynamicMessage,
        path: &PathNode<'_>,
        problems: &mut Vec<String>,
    ) {
        let owner = message.message_index();
        let descriptor = self.pool.message(owner);
        for field in descriptor.fields() {
            self.check_field(
                CheckedField {
                    owner,
                    field,
                    segment_name: field.name(),
                },
                || format!("{}.{}", descriptor.full_name(), field.name()),
                message.field_by_number(field.number()),
                path,
                problems,
            );
        }
        if !descriptor.extension_ranges().is_empty() {
            for extension in self.pool.extensions_of(owner) {
                let field = extension.field();
                let Some(set) = message.field_by_number(field.number()) else {
                    continue;
                };
                // Only set extensions are checked, matching `quantity.py`'s
                // `message.ListFields()` (skip empty repeated lists).
                if matches!(set, Field::List(elements) if elements.is_empty()) {
                    continue;
                }
                self.check_field(
                    CheckedField {
                        owner,
                        field,
                        segment_name: extension.json_key(),
                    },
                    || extension.full_name().to_string(),
                    Some(set),
                    path,
                    problems,
                );
            }
        }
    }
}

/// Decodes and validates one extraction outcome for call `id` against the
/// result type declared in `expected` and every `ledare.Quantity` field's
/// stated `(ledare.dimension)` unit (unless `"any"`), including unset/empty
/// quantity fields' annotations and set registered extensions. Every runner
/// evaluation, verification `Show`-request emission, and spec-view decode
/// passes through this boundary so no custom producer or replayed
/// `--extracted` file can supply a wrong message type or unit.
pub fn decode_result(
    pool: &Arc<DescriptorPool>,
    expected: &ExpectedResults,
    id: &str,
    outcome: Option<&Outcome>,
) -> Result<DynamicMessage, String> {
    let mut cache = DimensionCache::new(pool);
    decode_result_cached(pool, expected, id, outcome, &mut cache)
}

fn decode_result_cached(
    pool: &Arc<DescriptorPool>,
    expected: &ExpectedResults,
    id: &str,
    outcome: Option<&Outcome>,
    cache: &mut DimensionCache,
) -> Result<DynamicMessage, String> {
    match outcome {
        Some(Outcome::Result(packed)) => {
            let Some((measure, declared)) = expected.for_call(id) else {
                return Err(format!("no measure of the spec declares call {id}"));
            };
            if packed.type_name != declared.result {
                let got = if packed.type_name.is_empty() {
                    "message of no type"
                } else {
                    &packed.type_name
                };
                return Err(format!(
                    "{measure} ({}): extracted a {got}, not its declared result {}",
                    declared.type_name, declared.result
                ));
            }
            let Some(msg_idx) = pool.message_index(&declared.result) else {
                return Err(format!(
                    "{measure} ({}): its declared result {} isn't in any type's descriptors",
                    declared.type_name, declared.result
                ));
            };
            let mut message = DynamicMessage::new(pool.clone(), msg_idx);
            message
                .merge_with_options(&packed.payload, &build_decode::options())
                .map_err(|error| {
                    format!(
                        "{measure} ({}): its result doesn't decode as a {}: {error}",
                        declared.type_name, declared.result
                    )
                })?;
            let mut problems = Vec::new();
            let mut validator = Validator { pool, cache };
            validator.check_message(&message, &PathNode::Root, &mut problems);
            if !problems.is_empty() {
                return Err(format!(
                    "{measure} ({}): {}",
                    declared.type_name,
                    problems.join("; ")
                ));
            }
            Ok(message)
        }
        Some(Outcome::Error(why)) => Err(why.clone()),
        _ => Err("its extraction gave no result".to_string()),
    }
}

/// Every call's extraction, by its id.
pub struct Extracted {
    pool: Arc<DescriptorPool>,
    outcomes: BTreeMap<String, Result<DynamicMessage, String>>,
}

impl Extracted {
    /// `responses`' extractions, each result decoded by `pool` and validated
    /// against its call's declared result type in `expected` and every
    /// `ledare.Quantity` field's stated `(ledare.dimension)` unit; a result
    /// violation is stored as that call's refusal (recording a test error at
    /// that condition), while a duplicate call id fails construction.
    pub fn new(
        pool: Arc<DescriptorPool>,
        expected: &ExpectedResults,
        responses: &protocol::Responses,
    ) -> Result<Extracted, String> {
        let mut outcomes = BTreeMap::new();
        let mut cache = DimensionCache::new(&pool);
        for response in &responses.responses {
            let id = &response.id;
            let outcome =
                decode_result_cached(&pool, expected, id, response.outcome.as_ref(), &mut cache);
            if outcomes.insert(id.clone(), outcome).is_some() {
                return Err(format!("{id} is extracted twice"));
            }
        }
        Ok(Extracted { pool, outcomes })
    }

    /// Why the call `id` has no result: its type's error, or the runner's
    /// refusal of its results; none where it has one.
    pub fn refusal(&self, id: &str) -> Option<String> {
        match self.outcomes.get(id) {
            Some(Ok(_)) => None,
            Some(Err(why)) => Some(why.clone()),
            None => Some("the pool extracted no result of it".to_string()),
        }
    }

    /// The figure that `path` reads of the call `id`'s result, whose
    /// measure `measure` names: a quantity in its unit, or a number; and
    /// whether it is a number (`scope::read`).
    pub fn figure(
        &self,
        id: &str,
        measure: &str,
        path: &[String],
    ) -> Result<(Value, bool), String> {
        match self.outcomes.get(id) {
            Some(Ok(message)) => read(&self.pool, message, measure, path),
            Some(Err(why)) => Err(format!("{id}: {why}")),
            None => Err(format!("{id}: the pool extracted no result of it")),
        }
    }

    /// The bool that `path` reads of the call `id`'s result, whose measure
    /// `measure` names, a condition (`scope::condition`).
    pub fn condition(&self, id: &str, measure: &str, path: &[String]) -> Result<bool, String> {
        match self.outcomes.get(id) {
            Some(Ok(message)) => condition(&self.pool, message, measure, path),
            Some(Err(why)) => Err(format!("{id}: {why}")),
            None => Err(format!("{id}: the pool extracted no result of it")),
        }
    }

    /// The collection that `path` reads across of the call `id`'s result,
    /// whose measure `measure` names, where it reads across one, each
    /// element's key and the part that reads it (`scope::crossing`).
    pub fn crossing(
        &self,
        id: &str,
        measure: &str,
        path: &[String],
    ) -> Result<Option<Crossing>, String> {
        match self.outcomes.get(id) {
            Some(Ok(message)) => crossing(&self.pool, message, measure, path),
            Some(Err(why)) => Err(format!("{id}: {why}")),
            None => Err(format!("{id}: the pool extracted no result of it")),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use buffa::{ExtensionSet, MessageField};
    use buffa_descriptor::DescriptorPool;
    use buffa_descriptor::generated::descriptor::{FieldOptions, FileDescriptorSet};
    use buffa_descriptor::reflect::{DynamicMessage, ReflectMessageMut};
    use quantity_rust_proto::ledare::DIMENSION;

    use super::{DeclaredResult, ExpectedResults, decode_result};
    use crate::protocol;
    use crate::protocol::response::Outcome;
    use crate::tests::{descriptors, quantity};

    fn mutate_runner_descriptors(
        edit: impl FnOnce(&mut buffa_descriptor::generated::descriptor::FileDescriptorProto),
    ) -> Arc<DescriptorPool> {
        let mut set: FileDescriptorSet = descriptors();
        let file = set
            .file
            .iter_mut()
            .find(|f| f.package.as_deref() == Some("ledare.runner_test"))
            .expect("runner_test.proto file");
        edit(file);
        Arc::new(DescriptorPool::new(set).expect("mutated descriptor pool"))
    }

    fn expected_probe() -> ExpectedResults {
        let mut expected = ExpectedResults::default();
        expected.insert(
            "check",
            "gain",
            DeclaredResult {
                type_name: "probe".to_string(),
                result: "ledare.runner_test.ProbeResult".to_string(),
            },
        );
        expected
    }

    fn empty_packed() -> Outcome {
        Outcome::Result(Box::new(protocol::Packed {
            type_name: "ledare.runner_test.ProbeResult".to_string(),
            payload: Vec::new(),
            ..Default::default()
        }))
    }

    #[test]
    fn unset_and_empty_quantity_fields_check_dimension_annotations() {
        let expected = expected_probe();
        // Missing `(ledare.dimension)` on unset singular (`gain`), empty
        // repeated (`errors`), and empty map (`levels`) quantity fields are
        // refused, matching `quantity.py`.
        for field_name in ["gain", "errors", "levels"] {
            let pool = mutate_runner_descriptors(|file| {
                let msg = file
                    .message_type
                    .iter_mut()
                    .find(|m| m.name.as_deref() == Some("ProbeResult"))
                    .expect("ProbeResult");
                let field = msg
                    .field
                    .iter_mut()
                    .find(|f| f.name.as_deref() == Some(field_name))
                    .expect("field");
                field.options = MessageField::none();
            });
            let err = decode_result(&pool, &expected, "check/0/gain/0", Some(&empty_packed()))
                .expect_err(field_name);
            assert_eq!(
                err,
                format!(
                    "gain (probe): ledare.runner_test.ProbeResult.{field_name}: a Quantity field \
                     states its dimension, [(ledare.dimension) = \"V/V\"], or \"any\""
                ),
                "{field_name}"
            );
        }

        // A level as `(ledare.dimension)` on an unset quantity field is refused.
        let pool = mutate_runner_descriptors(|file| {
            let msg = file
                .message_type
                .iter_mut()
                .find(|m| m.name.as_deref() == Some("ProbeResult"))
                .expect("ProbeResult");
            let field = msg
                .field
                .iter_mut()
                .find(|f| f.name.as_deref() == Some("gain"))
                .expect("gain");
            let mut options = FieldOptions::default();
            options.set_extension(&DIMENSION, "dBm".to_string());
            field.options = MessageField::some(options);
        });
        let err = decode_result(&pool, &expected, "check/0/gain/0", Some(&empty_packed()))
            .expect_err("level dimension on unset field");
        assert!(
            err.starts_with("gain (probe): ledare.runner_test.ProbeResult.gain:"),
            "got {err:?}"
        );
        assert!(err.contains("level"), "got {err:?}");

        // An extension missing `(ledare.dimension)` is ignored while unset
        // (matching `quantity.py`'s `ListFields`), and refused once set, naming
        // the extension's qualified full name.
        let pool = mutate_runner_descriptors(|file| {
            let ext = file
                .extension
                .iter_mut()
                .find(|e| e.name.as_deref() == Some("load"))
                .expect("load extension");
            ext.options = MessageField::none();
        });
        assert!(decode_result(&pool, &expected, "check/0/gain/0", Some(&empty_packed())).is_ok());

        let mut msg =
            DynamicMessage::new_by_name(pool.clone(), "ledare.runner_test.ProbeResult").unwrap();
        let ext = pool
            .extension_by_name("ledare.runner_test.load")
            .expect("load extension");
        msg.try_set(ext.field(), quantity(&pool, 1.0, "V"))
            .expect("set load");
        let set_packed = Outcome::Result(Box::new(protocol::Packed {
            type_name: "ledare.runner_test.ProbeResult".to_string(),
            payload: msg.encode_to_vec(),
            ..Default::default()
        }));
        let err = decode_result(&pool, &expected, "check/0/gain/0", Some(&set_packed))
            .expect_err("set extension missing dimension");
        assert_eq!(
            err,
            "gain (probe): ledare.runner_test.load: a Quantity field states its dimension, \
             [(ledare.dimension) = \"V/V\"], or \"any\""
        );
    }
}
