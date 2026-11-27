//! The report's own reckoning held to matching.py's, on values made up for
//! it; the report as a whole is held to the Python's by every block's
//! report and by matching_test.py's fixtures, run through the program.

use super::*;

#[test]
fn a_group_is_graded_as_intents_py_grades_it() {
    assert_eq!(grade(&[]), "custom");
    assert_eq!(grade(MINIMAL), "minimal");
    assert_eq!(grade(MODERATE), "moderate");
    assert_eq!(grade(PRECISE), "precise");
    // Minimal less the same well, and less two of its intents, named in
    // the intents' order.
    assert_eq!(grade(&[1, 2, 3, 18]), "minimal without same well");
    assert_eq!(
        grade(&[1, 3, 18]),
        "minimal without gate direction and same well"
    );
    // A preset with an intent of a higher one is custom.
    assert_eq!(grade(&[1, 2, 3, 16, 18, 9]), "custom");
    // Of two presets equally near, the smaller, which doesn't hold it.
    let between: Vec<i32> = MINIMAL.iter().copied().chain([4, 5, 6, 7]).collect();
    assert_eq!(grade(&between), "custom");
    let nearer: Vec<i32> = MINIMAL.iter().copied().chain([4, 5, 6, 7, 8]).collect();
    assert_eq!(
        grade(&nearer),
        "moderate without no MIM above, non-minimum size and same wiring"
    );
    // An intent that circuit.proto doesn't number makes it custom.
    assert_eq!(grade(&[1, 99]), "custom");
}

#[test]
fn a_traceback_s_last_line_names_its_class_alone_of_no_words() {
    assert_eq!(line("ValueError", "no"), "ValueError: no");
    assert_eq!(line("AssertionError", ""), "AssertionError");
    assert_eq!(
        measuring(Measuring::Sizes("nfet".to_string(), 1)),
        Fault::Raised("KeyError: ('nfet', 1)".to_string())
    );
    assert_eq!(
        measuring(Measuring::PassiveSizes("resistor", "rp".to_string())),
        Fault::Raised("KeyError: ('resistor', 'rp')".to_string())
    );
    assert_eq!(
        measuring(Measuring::Rule("dummies".to_string())),
        Fault::Raised("KeyError: 'dummies'".to_string())
    );
}

fn parts(of: &[(&str, Part)]) -> Parts {
    of.iter().map(|(n, p)| (n.to_string(), *p)).collect()
}

#[test]
fn a_parent_adds_to_a_shortfall_past_rounding_alone() {
    let alone = parts(&[("value", Part::Float(2.0))]);
    assert!(!adds(&parts(&[("value", Part::Float(2.0 + 1e-9))]), &alone));
    assert!(adds(&parts(&[("value", Part::Float(2.0 + 1e-8))]), &alone));
    // A quantity that the cell by itself hasn't is held against nought.
    assert!(adds(&parts(&[("m1", Part::Float(1e-8))]), &alone));
    assert!(!adds(&parts(&[("m1", Part::Float(1e-10))]), &alone));
    // An int compared exactly with the float bound.
    let big = 1i64 << 60;
    let alone = parts(&[("value", Part::Int(big))]);
    assert!(!adds(&parts(&[("value", Part::Int(big))]), &alone));
    assert!(adds(
        &parts(&[("value", Part::Int(big + (1 << 32)))]),
        &alone
    ));
    // NaN is never larger.
    assert!(!adds(
        &parts(&[("value", Part::Float(f64::NAN))]),
        &parts(&[])
    ));
}

#[test]
fn an_int_is_above_a_float_exactly() {
    assert!(Number::Int(3).above(2.5));
    assert!(!Number::Int(2).above(2.0));
    assert!(Number::Int(-2).above(-2.5));
    assert!(!Number::Int(i64::MAX).above(f64::INFINITY));
    assert!(Number::Int(i64::MIN).above(f64::NEG_INFINITY));
    assert!(!Number::Int(i64::MAX).above(1e300));
    assert!(!Number::Int(0).above(f64::NAN));
    // 2^53 + 1, which no float holds, is above 2^53.
    assert!(Number::Int((1 << 53) + 1).above(9_007_199_254_740_992.0));
}

#[test]
fn a_cell_is_fingerprinted_as_python_wrote_it_again() {
    use cell_rust_proto::ledare::{Geometry, Shape};
    let clean = CellMessage {
        name: "c".to_string(),
        body: Some(cell_body::Body::Geometry(Box::new(Geometry {
            shapes: vec![Shape {
                layer: "m1".to_string(),
                rect: buffa::MessageField::some(CellRect {
                    x0: 0,
                    y0: 0,
                    x1: 10,
                    y1: 10,
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let written = clean.encode_to_vec();
    // Field 100, a varint, which cell.proto doesn't name, on the cell.
    let mut unknown = written.clone();
    unknown.extend([0xa0, 0x06, 0x01]);
    let read: CellMessage = buffa::DecodeOptions::new()
        .with_unknown_field_limit(usize::MAX)
        .decode_from_slice(&unknown)
        .unwrap();
    assert_ne!(read.encode_to_vec(), written);
    assert_eq!(rebuilt(&read), written);
}
