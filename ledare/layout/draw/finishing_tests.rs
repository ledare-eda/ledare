use super::*;

#[test]
fn a_device_draws_its_fingers_times_its_multiplier_or_one() {
    let mosfet = Device {
        name: "m1".into(),
        kind: Some(device::Kind::Mosfet(Box::new(
            circuit_rust_proto::ledare::Mosfet {
                fingers: 3,
                multiplier: 2,
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    assert_eq!(fingers_of(&mosfet), 6);
    let none = Device {
        name: "x".into(),
        ..Default::default()
    };
    assert_eq!(fingers_of(&none), 1);
}

#[test]
fn a_length_in_um_is_written_as_python_writes_it() {
    assert_eq!(um(1500), "1.5");
    assert_eq!(um(-250), "-0.25");
    assert_eq!(um(0), "0");
}

#[test]
fn an_exclusion_is_written_as_fill_exclusion_py_writes_it() {
    let statement = checks::Exclusion {
        members: vec!["R1".into(), "X2".into()],
        why: "it's matched".into(),
    };
    assert_eq!(
        statement.to_string(),
        "exclude_fill(\"R1\", \"X2\", why=\"it's matched\")"
    );
}

#[test]
fn a_space_past_32_bits_is_refused_as_klayout_refuses_it() {
    assert_eq!(checks::klayout_distance(20_000), Ok(20_000));
    assert_eq!(
        checks::klayout_distance(1 << 32),
        Err(
            "Value out of range: 4294967296, max value is 4294967295 for argument #1 ('d') in \
             Region.space_check"
                .to_string()
        )
    );
    // A negative space, its low 64 bits, as KLayout's mask reads it.
    assert!(checks::klayout_distance(-1).is_err());
}

#[test]
fn an_edge_is_measured_along_its_side() {
    use geometry::Side;
    let r = Rect::new(1, 2, 3, 4);
    assert_eq!(techniques_checks::along(&r, Side::Top), (1, 3));
    assert_eq!(techniques_checks::along(&r, Side::Left), (2, 4));
    assert_eq!(techniques_checks::um_wide(1500), "1.5");
    assert_eq!(
        techniques_checks::um_wide(i128::from(i64::MAX) + 1),
        python_format::format_g((i128::from(i64::MAX) + 1) as f64 / 1000.0)
    );
}

#[test]
fn a_rows_declared_values_are_read_as_its_python_held_them() {
    use rows::text::Value;
    assert_eq!(techniques_checks::int_of(&Value::Int(2)), 2);
    assert_eq!(techniques_checks::int_of(&Value::None), 0);
    assert!(techniques_checks::bool_of(&Value::Bool(true)));
    assert!(!techniques_checks::bool_of(&Value::None));
}
