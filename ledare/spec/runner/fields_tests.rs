// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The walk of a result's fields (fields.rs), of the tests' result message,
//! `ledare.runner_test.ProbeResult`: a quantity, a map of quantities by
//! key, a list of messages holding a map, an unset message's leaves, an
//! unset quantity, a boolean and an exact length. The runner's tests share
//! the message, so each test holds the leaves that it sets, in order, and
//! no other set, not every leaf of the message.

use std::sync::Arc;

use buffa::Message;
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::generated::descriptor::FileDescriptorSet;
use buffa_descriptor::reflect::{
    DynamicMessage, MapKey, MapValue, ReflectMessageMut, Value as Field,
};
use spec_fields::{Kind, Leaf, Value, leaves};

/// The runner tests' descriptors' pool.
fn pool() -> Arc<DescriptorPool> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("RUNNER_TEST_DESCRIPTORS").expect("the descriptors' path");
    let found = runfiles
        .rlocation(&path)
        .expect("the descriptors in the runfiles");
    let bytes = std::fs::read(found).expect("the descriptors");
    let set = FileDescriptorSet::decode_from_slice(&bytes).expect("the tests' descriptors");
    Arc::new(DescriptorPool::new(set).expect("a pool"))
}

/// A new message of `name`, in the tests' pool.
fn message(name: &str) -> DynamicMessage {
    DynamicMessage::new_by_name(pool(), name).expect("the tests' message")
}

/// `message` with its field `name` set to `value`.
fn set(message: &mut DynamicMessage, name: &str, value: Field) {
    // The pool's own descriptor, which `set` holds the field to.
    let pool = message.pool().clone();
    let field = pool
        .message(message.message_index())
        .field_by_name(name)
        .expect("the field");
    message.set(field, value);
}

fn quantity(value: f64, unit: &str) -> Field {
    let mut found = message("ledare.Quantity");
    set(&mut found, "value", Field::F64(value));
    set(&mut found, "unit", Field::String(unit.to_string()));
    Field::Message(found)
}

/// That `found` holds each of `expected`, in its order, and sets no leaf
/// but those: a field that the tests' shared messages gain later, unset,
/// changes neither, as the walk gives it beside them.
fn holds_in_order(found: &[Leaf], expected: &[Leaf]) {
    let mut from = 0;
    for leaf in expected {
        let place = found[from..]
            .iter()
            .position(|candidate| candidate == leaf)
            .unwrap_or_else(|| panic!("{leaf:?} after place {from} of {found:#?}"));
        from += place + 1;
    }
    for set in found.iter().filter(|candidate| candidate.set()) {
        assert!(expected.contains(set), "{set:?} is set, and not expected");
    }
}

fn leaf(path: &str, kind: Kind, value: Option<Value>) -> Leaf {
    Leaf {
        path: path.to_string(),
        kind,
        value,
    }
}

#[test]
fn each_leaf_has_its_path_as_a_spec_writes_it_its_kind_and_its_value() {
    let mut result = message("ledare.runner_test.ProbeResult");
    set(&mut result, "gain", quantity(2.5, "V/V"));
    set(
        &mut result,
        "levels",
        Field::Map(MapValue::from_entries(vec![
            (MapKey::String("tail".to_string()), quantity(0.5, "V")),
            (MapKey::String("out".to_string()), quantity(1.25, "V")),
        ])),
    );
    let mut group = message("ledare.runner_test.ProbeGroup");
    set(&mut group, "name", Field::String("bias".to_string()));
    set(
        &mut group,
        "voltages",
        Field::Map(MapValue::from_entries(vec![(
            MapKey::String("x".to_string()),
            quantity(3.0, "V"),
        )])),
    );
    set(
        &mut result,
        "groups",
        Field::List(vec![Field::Message(group)]),
    );
    set(
        &mut result,
        "errors",
        Field::List(vec![quantity(1e-3, "V"), quantity(-2e-3, "V")]),
    );
    let mut length = message("ledare.Length");
    set(&mut length, "nm", Field::I64(180));
    set(&mut result, "channel_length", Field::Message(length));
    let found = leaves(&result, "");
    let quantity = |value: f64, unit: &str| Some(Value::Quantity(value, unit.to_string()));
    holds_in_order(
        &found,
        &[
            leaf("gain", Kind::Quantity, quantity(2.5, "V/V")),
            leaf("fraction", Kind::Quantity, None),
            leaf("levels[\"out\"]", Kind::Quantity, quantity(1.25, "V")),
            leaf("levels[\"tail\"]", Kind::Quantity, quantity(0.5, "V")),
            leaf(
                "groups[0].name",
                Kind::String,
                Some(Value::Text("bias".to_string())),
            ),
            leaf(
                "groups[0].voltages[\"x\"]",
                Kind::Quantity,
                quantity(3.0, "V"),
            ),
            leaf("errors[0]", Kind::Quantity, quantity(1e-3, "V")),
            leaf("errors[1]", Kind::Quantity, quantity(-2e-3, "V")),
            leaf("anything", Kind::Quantity, None),
            // An unset message's leaves, each without its value: its list
            // gives none.
            leaf("step.settled", Kind::Boolean, None),
            leaf("slope", Kind::Quantity, None),
            leaf("channel_length", Kind::Quantity, quantity(180.0, "nm")),
        ],
    );
    let fraction = found
        .iter()
        .find(|candidate| candidate.path == "fraction")
        .expect("an unset quantity's leaf");
    assert!(!fraction.set());
    assert_eq!(found[0].value.as_ref().and_then(Value::number), Some(2.5));
}

#[test]
fn a_boolean_is_0_or_1_and_a_prefix_starts_each_path() {
    let mut step = message("ledare.runner_test.ProbeStep");
    set(&mut step, "settled", Field::Bool(true));
    set(
        &mut step,
        "settling",
        Field::List(vec![quantity(1e-9, "s")]),
    );
    let found = leaves(&step, "steps[2]");
    let settled = leaf(
        "steps[2].settled",
        Kind::Boolean,
        Some(Value::Boolean(true)),
    );
    holds_in_order(
        &found,
        &[
            leaf(
                "steps[2].settling[0]",
                Kind::Quantity,
                Some(Value::Quantity(1e-9, "s".to_string())),
            ),
            settled.clone(),
        ],
    );
    assert_eq!(settled.value.as_ref().and_then(Value::number), Some(1.0));
    assert_eq!(Value::Text("a".to_string()).number(), None);
}
