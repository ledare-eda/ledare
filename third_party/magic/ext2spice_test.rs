// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: Apache-2.0

//! The port of how Magic reads and prints a device's junction, held to what
//! pinned Magic wrote (ledare/toolbox/extraction/extract_tests.rs holds the
//! cards that it prints).

use magic_ext2spice::{
    Scaling, declared, device_value, es_scale, factored_area, factored_perimeter, si_area,
    si_perimeter, si_value,
};

#[test]
fn a_declared_parameter_is_its_name_and_its_factor_or_offset() {
    assert_eq!(
        declared("area*1e+12"),
        Some(("area", Scaling::Factor(1e12)))
    );
    assert_eq!(declared("pj"), Some(("pj", Scaling::Offset(0))));
    assert_eq!(declared("pj+10"), Some(("pj", Scaling::Offset(10))));
    assert_eq!(declared("pj-10"), Some(("pj", Scaling::Offset(-10))));
    assert_eq!(declared("area*x"), None);
}

#[test]
fn a_records_value_is_read_through_a_float() {
    assert_eq!(device_value(40401), Some(40401));
    // SKY130's 21.505 by 26.205 um diode, 4301 by 5241 units.
    assert_eq!(device_value(22_541_541), Some(22_541_540));
    assert_eq!(device_value(i64::from(i32::MAX) + 1), None);
}

#[test]
fn the_scale_is_the_records_units_per_lambda_over_100_as_a_float() {
    assert_eq!(es_scale("500000"), Some(5000.0));
    assert_eq!(es_scale("0.5"), Some(0.005_f32));
    assert_eq!(es_scale("x"), None);
}

/// Pinned Magic's cards: SKY130's 21.505 by 26.205 um diode, `perim=9.542e+07
/// area=5.63538e+14`, of its factors, whose `%g` the extraction writes; and
/// GF180MCU's two diodes in parallel, `pj=14.3u area=12.7806p` and
/// `area=12.78062p`.
#[test]
fn a_junction_is_multiplied_as_magic_multiplies_it() {
    let sky = es_scale("500000").unwrap();
    assert_eq!(
        format!("{:.5e}", factored_area(22_541_540, sky, 1e12)),
        "5.63538e14"
    );
    assert_eq!(
        format!("{:.5e}", factored_perimeter(19084, sky, 1e6)),
        "9.54200e7"
    );
    let gf = es_scale("0.5").unwrap();
    assert_eq!(si_area(511_224, 0, gf), "12.7806p");
    assert_eq!(si_area(511_225, 0, gf), "12.78062p");
    assert_eq!(si_perimeter(2860, 0, gf), "14.3u");
}

#[test]
fn a_value_is_written_with_its_si_suffix_and_five_decimals_or_six_digits() {
    for (value, written) in [
        (0.0_f32, "0"),
        (12.7806e-12, "12.7806p"),
        (1.43e-5, "14.3u"),
        (5.05516e-18, "0.00505516f"),
        (2e9, "2G"),
        (1500.0, "1.5k"),
        (0.5, "0.5"),
    ] {
        assert_eq!(si_value(value), written, "{value}");
    }
}
