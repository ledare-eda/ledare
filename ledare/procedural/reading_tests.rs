// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use buffa_descriptor::reflect::ReflectMessageMut;

use super::*;
use crate::testing;

/// The tests' parameters with the fields `names` cleared.
fn without(names: &[&str]) -> DynamicMessage {
    let mut parameters = testing::parameters();
    let pool = parameters.pool().clone();
    let message = pool
        .message_by_name("ledare.procedural_host_test.HostTestParameters")
        .expect("the tests' message");
    for name in names {
        let field = message
            .field_by_name(name)
            .expect("a field of the tests' message");
        parameters.clear(field);
    }
    parameters
}

#[test]
fn a_required_message_that_is_unset_reads_as_one_with_no_field_set() {
    let reading = read_parameters(&without(&["always"])).unwrap();
    let Some(Reading::Message(always)) = reading.fields.get("always") else {
        panic!("`always` reads as {:?}", reading.fields.get("always"));
    };
    assert_eq!(always.full_name, "ledare.procedural_host_test.Inner");
    assert_eq!(always.fields["units"], Reading::Int(4));
    assert_eq!(always.fields["width"], Reading::None);
    assert_eq!(always.fields["name"], Reading::Str(String::new()));
    // One that isn't required reads None.
    assert_eq!(reading.fields["absent"], Reading::None);
}

#[test]
fn a_required_quantity_that_is_unset_reads_as_one_with_no_field_set() {
    let reading = read_parameters(&without(&["bias_current", "supply"])).unwrap();
    assert_eq!(
        reading.fields["bias_current"],
        Reading::Quantity(Arc::new(QuantityReading {
            value: None,
            unit: None
        }))
    );
    assert_eq!(reading.fields["supply"], Reading::None);
}

#[test]
fn fields_of_no_reading_are_left_out() {
    let reading = read_parameters(&testing::parameters()).unwrap();
    for name in ["ratio", "named", "single", "signed", "raw", "ratios"] {
        assert!(!reading.fields.contains_key(name), "{name} reads");
    }
    assert_eq!(
        reading.fields["bias_current"],
        Reading::Quantity(Arc::new(QuantityReading {
            value: Some(2.0),
            unit: Some("uA".to_string())
        }))
    );
}

#[test]
fn an_unset_enum_reads_its_default_or_its_first_value() {
    let reading = read_parameters(&without(&["style"])).unwrap();
    assert_eq!(reading.fields["style"], Reading::Str("plain".to_string()));
    assert_eq!(
        reading.fields["style_defaulted"],
        Reading::Str("common_centroid".to_string())
    );
}

#[test]
fn an_unset_repeated_field_reads_an_empty_list() {
    let reading = read_parameters(&without(&["counts", "inners"])).unwrap();
    assert_eq!(reading.fields["counts"], Reading::List(Vec::new()));
    assert_eq!(reading.fields["inners"], Reading::List(Vec::new()));
}

#[test]
fn each_kind_reads_as_its_value() {
    let reading = read_parameters(&testing::parameters()).unwrap();
    assert_eq!(
        reading.full_name,
        "ledare.procedural_host_test.HostTestParameters"
    );
    assert_eq!(reading.fields["count"], Reading::Int(4));
    assert_eq!(
        reading.fields["label"],
        Reading::Str("poly_high".to_string())
    );
    assert_eq!(reading.fields["scale"], Reading::Float(0.25));
    assert_eq!(reading.fields["flag"], Reading::Bool(true));
    assert_eq!(reading.fields["flag_defaulted"], Reading::Bool(true));
    assert_eq!(reading.fields["flag_unset"], Reading::Bool(false));
    assert_eq!(
        reading.fields["style"],
        Reading::Str("interdigitated".to_string())
    );
    assert_eq!(
        reading.fields["style_unset"],
        Reading::Str("plain".to_string())
    );
    assert_eq!(reading.fields["width"], Reading::Int(2500));
    assert_eq!(reading.fields["gap"], Reading::None);
    assert_eq!(
        reading.fields["counts"],
        Reading::List(vec![Reading::Int(1), Reading::Int(2), Reading::Int(3)])
    );
}

#[test]
fn a_length_of_no_whole_number_of_nm_names_its_path() {
    assert_eq!(
        read_parameters(&testing::parameters_of("UNREADABLE")).err(),
        Some("`p().width` is 0.0005 µm, which is no whole number of nm".to_string())
    );
}
