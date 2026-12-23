// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The text format on reports and on every kind of field, each as Python's
//! protobuf writes it, which text_format_python_test holds on random
//! messages too: the texts here are Python's `MessageToString` of the same
//! messages.

use std::sync::{Arc, LazyLock};

use buffa::{EnumValue, MessageField};
use buffa_descriptor::{DescriptorPool, DynamicMessage, MapKey, MapValue, ReflectMessageMut};
use lvs_report_rust_proto::ledare::LvsReport;
use measurement_rust_proto::ledare::__buffa::oneof::limit::Kind;
use measurement_rust_proto::ledare::{
    CollectionReduction, Condition, Every, EveryMember, Limit, Measurement, Range, ReductionKind,
};
use pdk_rust_proto::ledare::voltage_figures;
use quantity_rust_proto::ledare::Quantity;
use spec_report_rust_proto::ledare::spec_report::Netlist;
use spec_report_rust_proto::ledare::{
    CappedMeasurement, CappedTest, ExpectationSummary, SupplyCap, TestError,
};

use super::*;

/// text_format_test.proto's and text_format_editions_test.proto's
/// descriptors.
static TEST_POOL: LazyLock<Arc<DescriptorPool>> = LazyLock::new(|| {
    let files = runfiles::Runfiles::create().expect("the test's runfiles");
    let path =
        std::env::var("TEXT_FORMAT_TEST_DESCRIPTORS").expect("the descriptors' rlocation path");
    let file = files
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the test's descriptors");
    Arc::new(DescriptorPool::decode(&bytes).expect("the test's descriptors decode"))
});

/// An empty message of the tests' `name`, without its package.
fn empty(name: &str) -> DynamicMessage {
    DynamicMessage::new_by_name(
        Arc::clone(&TEST_POOL),
        &format!("ledare.text_format_test.{name}"),
    )
    .expect("a message of the tests' protos")
}

/// `message` with its field `name` set to `value`, or its extension of
/// that full name: the pool's own descriptor of it, which a message tells
/// its own by.
fn with(mut message: DynamicMessage, name: &str, value: Value) -> DynamicMessage {
    let pool: &'static DescriptorPool = &TEST_POOL;
    let field = pool
        .message_by_name(message.message_descriptor().full_name())
        .and_then(|declared| declared.field_by_name(name))
        .or_else(|| {
            pool.extension_by_name(name)
                .map(|extension| extension.field())
        })
        .expect("a field or an extension");
    message.set(field, value);
    message
}

fn quantity(value: f64, unit: &str) -> Quantity {
    Quantity {
        value: Some(value),
        unit: Some(unit.to_owned()),
        ..Default::default()
    }
}

#[test]
fn an_empty_report_is_empty() {
    assert_eq!(spec_report(&SpecReport::default()), "");
}

#[test]
fn a_report_is_its_fields_in_the_order_of_their_numbers() {
    let condition = Condition {
        corner: "ss".to_owned(),
        temperature: MessageField::some(quantity(0.0, "degC")),
        vdd: MessageField::some(quantity(1.8, "V")),
        sample: 3,
        ..Default::default()
    };
    let measurement = Measurement {
        test: "test_offset".to_owned(),
        label: "offset".to_owned(),
        condition: MessageField::some(condition.clone()),
        value: 2.23839e-11,
        unit: "µm".to_owned(),
        limit: MessageField::some(Limit {
            kind: Some(Kind::AtLeast(0.0)),
            ..Default::default()
        }),
        margin: -0.0,
        relative_margin: f64::NAN,
        quantity: true,
        ..Default::default()
    };
    let report = SpecReport {
        block: "//blocks/inverter:inverter".to_owned(),
        pdk: "sky130A".to_owned(),
        module: "inverter_f6005fb69efb".to_owned(),
        netlist: Netlist::EXTRACTED.into(),
        lvs: MessageField::some(LvsReport {
            netlists_match: true,
            ..Default::default()
        }),
        expectations: vec![ExpectationSummary {
            test: "test_offset".to_owned(),
            label: "offset".to_owned(),
            evaluations: 1,
            failures: 1,
            worst: MessageField::some(Measurement {
                limit: MessageField::some(Limit {
                    kind: Some(Kind::Between(Box::new(Range {
                        low: -1.0,
                        high: 0.0,
                        ..Default::default()
                    }))),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        }],
        measurements: vec![measurement],
        errors: vec![TestError {
            test: "test_delay".to_owned(),
            condition: MessageField::some(condition),
            message: "Traceback:\n  File \"spec.py\"\nValueError: 'x' \\ 25 °C".to_owned(),
            ..Default::default()
        }],
        supply_cap: MessageField::some(SupplyCap {
            kind: EnumValue::from(voltage_figures::Kind::MODEL_VALIDITY),
            capped: vec![CappedTest {
                test: "test_delay".to_owned(),
                stated: vec![1.1, 1.2],
                ..Default::default()
            }],
            capped_measurements: vec![CappedMeasurement {
                instance: "gain_high".to_owned(),
                tests: vec!["test_delay".to_owned()],
                stated: 1.25,
                ..Default::default()
            }],
            ..Default::default()
        }),
        resting: vec![String::new()],
        ..Default::default()
    };
    assert_eq!(
        spec_report(&report),
        r#"block: "//blocks/inverter:inverter"
pdk: "sky130A"
module: "inverter_f6005fb69efb"
expectations {
  test: "test_offset"
  label: "offset"
  evaluations: 1
  failures: 1
  worst {
    limit {
      between {
        low: -1.0
      }
    }
  }
}
measurements {
  test: "test_offset"
  label: "offset"
  condition {
    corner: "ss"
    sample: 3
    temperature {
      value: 0.0
      unit: "degC"
    }
    vdd {
      value: 1.8
      unit: "V"
    }
  }
  value: 2.23839e-11
  unit: "µm"
  limit {
    at_least: 0.0
  }
  margin: -0.0
  relative_margin: nan
  quantity: true
}
errors {
  test: "test_delay"
  condition {
    corner: "ss"
    sample: 3
    temperature {
      value: 0.0
      unit: "degC"
    }
    vdd {
      value: 1.8
      unit: "V"
    }
  }
  message: "Traceback:\n  File \"spec.py\"\nValueError: \'x\' \\ 25 °C"
}
netlist: EXTRACTED
lvs {
  netlists_match: true
}
supply_cap {
  kind: MODEL_VALIDITY
  capped {
    test: "test_delay"
    stated: 1.1
    stated: 1.2
  }
  capped_measurements {
    instance: "gain_high"
    tests: "test_delay"
    stated: 1.25
  }
}
resting: ""
"#
    );
}

#[test]
fn every_members_keep_optional_zero_estimates_and_leave_unset_ones_out() {
    let report = SpecReport {
        measurements: vec![Measurement {
            test: "test_mismatch".to_owned(),
            label: "inl_3sigma".to_owned(),
            every: MessageField::some(Every {
                key: "1".to_owned(),
                count: 3,
                members: vec![
                    EveryMember {
                        key: "0".to_owned(),
                        value: 0.0,
                        estimate: Some(0.0),
                        ..Default::default()
                    },
                    EveryMember {
                        key: "1".to_owned(),
                        value: 0.12,
                        estimate: Some(0.1),
                        ..Default::default()
                    },
                    EveryMember {
                        key: "plain".to_owned(),
                        value: -0.0,
                        estimate: None,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        spec_report(&report),
        r#"measurements {
  test: "test_mismatch"
  label: "inl_3sigma"
  every {
    key: "1"
    count: 3
    members {
      key: "0"
      estimate: 0.0
    }
    members {
      key: "1"
      value: 0.12
      estimate: 0.1
    }
    members {
      key: "plain"
      value: -0.0
    }
  }
}
"#
    );
}

#[test]
fn collection_reduction_writes_enum_and_explicit_optional_strings_including_empty_key() {
    let report = SpecReport {
        measurements: vec![
            Measurement {
                test: "test_spread".to_owned(),
                label: "pp".to_owned(),
                collection_reduction: MessageField::some(CollectionReduction {
                    kind: EnumValue::from(ReductionKind::PEAK_TO_PEAK),
                    count: 3,
                    greatest: Some("outb".to_owned()),
                    least: Some(String::new()),
                    nan: None,
                    ..Default::default()
                }),
                ..Default::default()
            },
            Measurement {
                test: "test_spread".to_owned(),
                label: "nan_case".to_owned(),
                collection_reduction: MessageField::some(CollectionReduction {
                    kind: EnumValue::from(ReductionKind::GREATEST),
                    count: 2,
                    greatest: None,
                    least: None,
                    nan: Some("1".to_owned()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            Measurement {
                test: "test_spread".to_owned(),
                label: "ratio".to_owned(),
                collection_reduction: MessageField::some(CollectionReduction {
                    kind: EnumValue::from(ReductionKind::GREATEST_TO_LEAST_RATIO),
                    count: 4,
                    greatest: Some("outc".to_owned()),
                    least: Some("outa".to_owned()),
                    ..Default::default()
                }),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    assert_eq!(
        spec_report(&report),
        r#"measurements {
  test: "test_spread"
  label: "pp"
  collection_reduction {
    kind: PEAK_TO_PEAK
    count: 3
    greatest: "outb"
    least: ""
  }
}
measurements {
  test: "test_spread"
  label: "nan_case"
  collection_reduction {
    kind: GREATEST
    count: 2
    nan: "1"
  }
}
measurements {
  test: "test_spread"
  label: "ratio"
  collection_reduction {
    kind: GREATEST_TO_LEAST_RATIO
    count: 4
    greatest: "outc"
    least: "outa"
  }
}
"#
    );
}

#[test]
fn a_set_message_is_written_though_empty() {
    let report = SpecReport {
        supply_cap: MessageField::some(SupplyCap::default()),
        ..Default::default()
    };
    assert_eq!(spec_report(&report), "supply_cap {\n}\n");
    let message = with(empty("Proto3"), "child", Value::Message(empty("Proto3")));
    let message = with(
        message,
        "children",
        Value::List(vec![
            Value::Message(empty("Proto3")),
            Value::Message(with(empty("Proto3"), "int32_field", Value::I32(-1))),
        ]),
    );
    assert_eq!(
        text(&message),
        "child {\n}\nchildren {\n}\nchildren {\n  int32_field: -1\n}\n"
    );
}

#[test]
fn a_double_is_pythons_repr() {
    let doubles = [
        0.0,
        -0.0,
        1.0,
        0.1,
        0.1 + 0.2,
        1e16,
        1e-5,
        1.5e300,
        5e-324,
        2.225_073_858_507_201e-308,
        f64::MAX,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        -f64::NAN,
        2_227_192_530_308_166.2,
    ];
    let message = with(
        empty("Proto3"),
        "doubles",
        Value::List(doubles.into_iter().map(Value::F64).collect()),
    );
    // Of two shortest decimals that tie, Python's is the even, ...166.2 of
    // ...166.25, where Rust's own shortest form rounds up.
    assert_eq!(
        text(&message),
        "doubles: 0.0\ndoubles: -0.0\ndoubles: 1.0\ndoubles: 0.1\n\
         doubles: 0.30000000000000004\ndoubles: 1e+16\ndoubles: 1e-05\n\
         doubles: 1.5e+300\ndoubles: 5e-324\ndoubles: 2.225073858507201e-308\n\
         doubles: 1.7976931348623157e+308\ndoubles: inf\ndoubles: -inf\n\
         doubles: nan\ndoubles: nan\ndoubles: 2227192530308166.2\n"
    );
}

#[test]
fn a_float_is_the_shortest_of_pythons_g_that_reads_back() {
    let floats = [
        0.1,
        0.3,
        -0.0,
        // The least subnormal.
        f32::from_bits(1),
        f32::MAX,
        16_777_216.0,
        1.0e-5,
        f32::NAN,
        f32::NEG_INFINITY,
        123_456_790.0,
    ];
    let message = with(
        empty("Proto3"),
        "floats",
        Value::List(floats.into_iter().map(Value::F32).collect()),
    );
    assert_eq!(
        text(&message),
        "floats: 0.1\nfloats: 0.3\nfloats: -0.0\nfloats: 1.4013e-45\n\
         floats: 3.4028235e+38\nfloats: 16777216.0\nfloats: 1e-05\nfloats: nan\n\
         floats: -inf\nfloats: 123456790.0\n"
    );
}

#[test]
fn a_string_escapes_quotes_backslashes_and_asciis_controls() {
    let message = with(
        empty("Proto3"),
        "string_field",
        Value::String("a\0\u{1}\u{7f}\u{80}é\u{2028}😀\"'\\\t\n\r ~".to_owned()),
    );
    assert_eq!(
        text(&message),
        "string_field: \"a\\000\\001\\177\u{80}é\u{2028}😀\\\"\\'\\\\\\t\\n\\r ~\"\n"
    );
}

#[test]
fn bytes_escape_every_byte_outside_printable_ascii() {
    let message = with(
        empty("Proto3"),
        "bytes_field",
        Value::Bytes(b"a\0\x80\xff\"'\\\t\n\r ~\x7f".to_vec()),
    );
    assert_eq!(
        text(&message),
        "bytes_field: \"a\\000\\200\\377\\\"\\'\\\\\\t\\n\\r ~\\177\"\n"
    );
}

#[test]
fn integers_and_bools_are_their_decimals_and_words() {
    let mut message = empty("Proto3");
    for (name, value) in [
        ("int32_field", Value::I32(i32::MIN)),
        ("int64_field", Value::I64(i64::MIN)),
        ("uint32_field", Value::U32(u32::MAX)),
        ("uint64_field", Value::U64(u64::MAX)),
        ("sint32_field", Value::I32(-1)),
        ("sint64_field", Value::I64(i64::MAX)),
        ("fixed32_field", Value::U32(7)),
        ("fixed64_field", Value::U64(u64::MAX)),
        ("sfixed32_field", Value::I32(i32::MIN)),
        ("sfixed64_field", Value::I64(-2)),
        ("bool_field", Value::Bool(true)),
    ] {
        message = with(message, name, value);
    }
    assert_eq!(
        text(&message),
        "int32_field: -2147483648\nint64_field: -9223372036854775808\n\
         uint32_field: 4294967295\nuint64_field: 18446744073709551615\n\
         sint32_field: -1\nsint64_field: 9223372036854775807\nfixed32_field: 7\n\
         fixed64_field: 18446744073709551615\nsfixed32_field: -2147483648\n\
         sfixed64_field: -2\nbool_field: true\n"
    );
}

#[test]
fn a_default_is_written_where_its_field_has_presence() {
    // Proto3's implicit presence leaves a default out; `optional` and a
    // oneof's member keep it, as an edition's explicit presence does.
    let mut message = empty("Proto3");
    for (name, value) in [
        ("double_field", Value::F64(0.0)),
        ("string_field", Value::String(String::new())),
        ("kind", Value::EnumNumber(0)),
        ("optional_double", Value::F64(0.0)),
        ("chosen_double", Value::F64(0.0)),
    ] {
        message = with(message, name, value);
    }
    assert_eq!(text(&message), "optional_double: 0.0\nchosen_double: 0.0\n");
    let mut message = empty("Edition");
    for (name, value) in [
        ("double_field", Value::F64(0.0)),
        ("string_field", Value::String(String::new())),
        ("closed", Value::EnumNumber(0)),
        ("open", Value::EnumNumber(0)),
        ("implicit_double", Value::F64(0.0)),
    ] {
        message = with(message, name, value);
    }
    assert_eq!(
        text(&message),
        "double_field: 0.0\nstring_field: \"\"\nclosed: CLOSED_ZERO\nopen: OPEN_ZERO\n"
    );
    // A default of implicit presence that is a negative zero isn't one.
    let message = with(empty("Edition"), "implicit_double", Value::F64(-0.0));
    assert_eq!(text(&message), "implicit_double: -0.0\n");
}

#[test]
fn an_enum_is_its_values_name_or_else_its_number() {
    let message = with(empty("Proto3"), "kind", Value::EnumNumber(7));
    let message = with(
        message,
        "kinds",
        Value::List(vec![
            Value::EnumNumber(0),
            Value::EnumNumber(2),
            Value::EnumNumber(-9),
        ]),
    );
    assert_eq!(
        text(&message),
        "kind: 7\nkinds: KIND_UNSPECIFIED\nkinds: TWO\nkinds: -9\n"
    );
    // A closed enum's unknown number is an unknown field, which is left out.
    let message = DynamicMessage::decode(
        Arc::clone(&TEST_POOL),
        TEST_POOL
            .message_index("ledare.text_format_test.Edition")
            .expect("Edition"),
        &[0x20, 0x05, 0x28, 0x01],
    )
    .expect("an edition's message");
    assert_eq!(text(&message), "open: OPEN_ONE\n");
}

fn map(entries: Vec<(MapKey, Value)>) -> Value {
    Value::Map(MapValue::from_entries(entries))
}

#[test]
fn a_maps_entries_are_in_the_order_of_their_keys() {
    let message = with(
        empty("Proto3"),
        "string_ints",
        map(vec![
            (MapKey::String("b".to_owned()), Value::I32(1)),
            (MapKey::String("é".to_owned()), Value::I32(2)),
            (MapKey::String(String::new()), Value::I32(0)),
            (MapKey::String("B".to_owned()), Value::I32(3)),
        ]),
    );
    let message = with(
        message,
        "int_messages",
        map(vec![
            (
                MapKey::I32(2),
                Value::Message(with(empty("Proto3"), "double_field", Value::F64(1.0))),
            ),
            (MapKey::I32(-1), Value::Message(empty("Proto3"))),
            (MapKey::I32(0), Value::Message(empty("Proto3"))),
        ]),
    );
    let message = with(
        message,
        "bool_strings",
        map(vec![
            (MapKey::Bool(true), Value::String("x".to_owned())),
            (MapKey::Bool(false), Value::String(String::new())),
        ]),
    );
    let message = with(
        message,
        "int_doubles",
        map(vec![(MapKey::I64(-5), Value::F64(-0.0))]),
    );
    let message = with(
        message,
        "uint_kinds",
        map(vec![(MapKey::U32(3), Value::EnumNumber(0))]),
    );
    // Proto3's entries leave out a key or a value that is its default, but
    // a message's, as Python's entry message does.
    assert_eq!(
        text(&message),
        "string_ints {\n}\nstring_ints {\n  key: \"B\"\n  value: 3\n}\n\
         string_ints {\n  key: \"b\"\n  value: 1\n}\n\
         string_ints {\n  key: \"é\"\n  value: 2\n}\n\
         int_messages {\n  key: -1\n  value {\n  }\n}\nint_messages {\n  value {\n  }\n}\n\
         int_messages {\n  key: 2\n  value {\n    double_field: 1.0\n  }\n}\n\
         bool_strings {\n}\nbool_strings {\n  key: true\n  value: \"x\"\n}\n\
         int_doubles {\n  key: -5\n  value: -0.0\n}\nuint_kinds {\n  key: 3\n}\n"
    );
    // An edition's entries hold both, of explicit presence.
    let message = with(
        empty("Edition"),
        "string_ints",
        map(vec![(MapKey::String(String::new()), Value::I32(0))]),
    );
    let message = with(
        message,
        "bool_closeds",
        map(vec![(MapKey::Bool(false), Value::EnumNumber(1))]),
    );
    assert_eq!(
        text(&message),
        "string_ints {\n  key: \"\"\n  value: 0\n}\n\
         bool_closeds {\n  key: false\n  value: CLOSED_ONE\n}\n"
    );
}

#[test]
fn a_map_in_a_message_that_is_not_first_in_its_file_finds_its_entry_type() {
    let nested = with(
        empty("LaterProto3.Nested"),
        "string_ints",
        map(vec![
            (MapKey::String("b".to_owned()), Value::I32(2)),
            (MapKey::String(String::new()), Value::I32(0)),
            (MapKey::String("a".to_owned()), Value::I32(1)),
        ]),
    );
    let message = with(
        empty("LaterProto3"),
        "string_strings",
        map(vec![
            (
                MapKey::String("z".to_owned()),
                Value::String("last".to_owned()),
            ),
            (MapKey::String(String::new()), Value::String(String::new())),
            (
                MapKey::String("a".to_owned()),
                Value::String("first".to_owned()),
            ),
        ]),
    );
    let message = with(message, "nested", Value::Message(nested));
    assert_eq!(
        text(&message),
        "string_strings {\n}\nstring_strings {\n  key: \"a\"\n  value: \"first\"\n}\n\
         string_strings {\n  key: \"z\"\n  value: \"last\"\n}\n\
         nested {\n  string_ints {\n  }\n  string_ints {\n    key: \"a\"\n    value: 1\n  }\n\
         \x20 string_ints {\n    key: \"b\"\n    value: 2\n  }\n}\n"
    );
    // An edition's non-first message still finds its entry message's explicit
    // presence, keeping default keys and values.
    let edition = with(
        empty("LaterEdition"),
        "string_ints",
        map(vec![
            (MapKey::String("k".to_owned()), Value::I32(7)),
            (MapKey::String(String::new()), Value::I32(0)),
        ]),
    );
    assert_eq!(
        text(&edition),
        "string_ints {\n  key: \"\"\n  value: 0\n}\n\
         string_ints {\n  key: \"k\"\n  value: 7\n}\n"
    );
}

#[test]
fn a_group_like_field_is_named_by_its_type_and_an_extension_in_brackets() {
    let group = |x: i32| with(empty("Edition.Group"), "x", Value::I32(x));
    let message = with(empty("Edition"), "group", Value::Message(group(1)));
    let message = with(message, "other", Value::Message(empty("Edition")));
    let message = with(
        message,
        "groups",
        Value::List(vec![Value::Message(group(2))]),
    );
    let message = with(message, "ledare.text_format_test.extra", Value::I32(5));
    let message = with(
        message,
        "ledare.text_format_test.extra_string",
        Value::String("e".to_owned()),
    );
    assert_eq!(
        text(&message),
        "Group {\n  x: 1\n}\nother {\n}\ngroups {\n  x: 2\n}\n\
         [ledare.text_format_test.extra]: 5\n\
         [ledare.text_format_test.extra_string]: \"e\"\n"
    );
}
