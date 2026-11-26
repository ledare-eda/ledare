//! The resistor currents' Rust, of what resistor_currents_test.py, which
//! holds the check through its extension, reaches only with care: a width
//! that two roundings would change, Python's `max` of a NaN, a resistor of
//! no width, a period's NaN, equal peaks the first's, and the refusals'
//! words.

use super::*;

use signoff_readings::Dict;

fn resistor(width_nm: i64, multiplier: i32) -> PdkResistor {
    PdkResistor {
        width_nm,
        multiplier,
        device_class: "poly".to_string(),
        ..Default::default()
    }
}

fn placed(flat: &str, width_nm: i64) -> Placed {
    Placed {
        flat: flat.to_string(),
        instances: Vec::new(),
        device: circuit_rust_proto::ledare::Device {
            name: flat.to_string(),
            kind: Some(device::Kind::PdkResistor(Box::new(resistor(width_nm, 1)))),
            ..Default::default()
        },
        nets: Dict::new(),
    }
}

#[test]
fn a_width_rounded_once() {
    // 2**53 + 3 nm, which a double rounds before the division.
    let found = width_um(&resistor((1 << 53) + 3, 1));
    assert_eq!(found.to_bits(), 0x42a0624dd2f1a9fd);
    assert_ne!(found, ((1u64 << 53) + 3) as f64 / 1000.0);
    // A multiplier below 1 counts as 1, and the product is exact.
    assert_eq!(width_um(&resistor(1000, 0)), 1.0);
    assert_eq!(
        width_um(&resistor(i64::MAX, i32::MAX)),
        python_int::true_division(i128::from(i64::MAX) * i128::from(i32::MAX), 1000)
    );
}

#[test]
fn the_larger_end_as_max_compares_them() {
    assert_eq!(larger(1.0, 2.0), 2.0);
    assert_eq!(larger(2.0, 2.0), 2.0);
    // A NaN first is kept; a NaN second isn't larger.
    assert!(larger(f64::NAN, 1.0).is_nan());
    assert_eq!(larger(1.0, f64::NAN), 1.0);
}

#[test]
fn a_figure_that_the_answer_gives_none_of() {
    let limits = ResistorCurrentFigures {
        resistors: vec![ResistorCurrentFigure {
            device_class: "poly".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        figure(&limits, "poly", RESISTOR_CURRENTS).unwrap_err(),
        "the PDK gives no figure of resistor class poly, nor why (signoff.resistor_currents)"
    );
    assert_eq!(
        figure(&limits, "rhigh", PREFERRED_RESISTOR_CURRENTS).unwrap_err(),
        "the PDK gives no figure of resistor class rhigh, nor why \
         (signoff.preferred_resistor_currents)"
    );
}

#[test]
fn a_resistor_of_no_width() {
    let at = At {
        state: "held".to_string(),
        condition: "tt".to_string(),
    };
    let none = placed("R1", 0);
    let Some(device::Kind::PdkResistor(r)) = &none.device.kind else {
        unreachable!()
    };
    assert_eq!(
        finding(&none, r, 1e-3, &at).unwrap_err(),
        Raised::new(Class::ZeroDivisionError, "float division by zero")
    );
}

#[test]
fn a_periods_nan_is_its_peak() {
    let at = At {
        state: "cycling".to_string(),
        condition: "tt".to_string(),
    };
    let mut terminals = Dict::new();
    terminals.insert("a".to_string(), vec![1e-4, f64::NAN, -2e-4]);
    terminals.insert("b".to_string(), vec![1e-4, 1e-4, 1e-4]);
    let mut volts = Dict::new();
    volts.insert("R1".to_string(), Source::Owned(terminals));
    let period = VoltageWaveforms {
        times: vec![0.0, 1e-9, 2e-9],
        volts,
    };
    let none = |_: usize, _: usize| -> Result<Terminals, Fault> { Ok(Dict::new()) };
    let found = transient_findings(&[placed("R1", 1000)], &[(&at, &period)], &none).unwrap();
    assert!(found[0].ma.is_nan());
    assert_eq!(found[0].unchecked, TRANSIENTS_UNCHECKED);
    // An end without currents, as NumPy's max of none refused.
    let mut terminals = Dict::new();
    terminals.insert("a".to_string(), Vec::new());
    terminals.insert("b".to_string(), vec![1e-4]);
    let mut volts = Dict::new();
    volts.insert("R1".to_string(), Source::Owned(terminals));
    let empty = VoltageWaveforms {
        times: Vec::new(),
        volts,
    };
    let refused = transient_findings(&[placed("R1", 1000)], &[(&at, &empty)], &none).unwrap_err();
    assert!(matches!(
        refused,
        Fault::Raised(r) if r.words == "zero-size array to reduction operation maximum which has no identity"
    ));
}

#[test]
fn held_at_its_limit_holds() {
    let mut found = ResistorCurrentFinding {
        ma_per_um: 1.0,
        ..Default::default()
    };
    let figure = ResistorCurrentFigure {
        device_class: "poly".to_string(),
        figure: Some(Figure::AtMost(Box::new(
            quantity_rust_proto::ledare::Quantity {
                value: Some(1.0),
                unit: Some("mA/um".to_string()),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    held(&mut found, &figure).unwrap();
    assert!(!found.over);
    assert_eq!((found.limit_ma_per_um, found.ratio), (1.0, 1.0));
}

#[test]
fn of_equal_peaks_the_first_periods() {
    // Python's `>` of the worst so far: a later period's peak as high is
    // not the worst.
    let period = |condition: &str| {
        let mut terminals = Dict::new();
        terminals.insert("a".to_string(), vec![1e-4, -3e-4]);
        terminals.insert("b".to_string(), vec![1e-4, 3e-4]);
        let mut volts = Dict::new();
        volts.insert("R1".to_string(), Source::Owned(terminals));
        (
            At {
                state: "cycling".to_string(),
                condition: condition.to_string(),
            },
            VoltageWaveforms {
                times: vec![0.0, 1e-9],
                volts,
            },
        )
    };
    let (first, early) = period("ff");
    let (second, late) = period("ss");
    let none = |_: usize, _: usize| -> Result<Terminals, Fault> { Ok(Dict::new()) };
    let found = transient_findings(
        &[placed("R1", 1000)],
        &[(&first, &early), (&second, &late)],
        &none,
    )
    .unwrap();
    assert_eq!(found[0].condition, "ff");
}
