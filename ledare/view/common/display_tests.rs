// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Numbers and units as the page writes them: prefixes, digits, a unit's
//! words.

use crate::display::{figure, length_nm, number, text, unit};

#[test]
fn a_units_prefix_powers_and_degrees_are_the_readers() {
    assert_eq!(unit("uA"), "µA");
    assert_eq!(unit("um^2"), "µm²");
    assert_eq!(unit("m^3"), "m³");
    assert_eq!(unit("V/us"), "V/µs");
    assert_eq!(unit("1/m^-1"), "1/m⁻¹");
    assert_eq!(unit("deg"), "°");
    assert_eq!(unit("V/Hz^(1/2)"), "V/√Hz");
    assert_eq!(unit("degC"), "°C");
    // A unit whose own name begins with a u is none here; mV stays.
    assert_eq!(unit("mV"), "mV");
    assert_eq!(unit("dB"), "dB");
}

#[test]
fn a_figure_takes_a_true_minus_and_its_units_spacing() {
    assert_eq!(number("-40"), "−40");
    assert_eq!(number("1.5e-5"), "1.5e−5");
    assert_eq!(figure("80.63", "deg"), "80.63°");
    assert_eq!(figure("125", "degC"), "125 °C");
    assert_eq!(figure("-5", "mV"), "−5 mV");
    assert_eq!(figure("277.2", "um^2"), "277.2 µm²");
    assert_eq!(figure("0.5", "1"), "0.5");
}

#[test]
fn a_phrase_of_figures_is_the_readers_and_prose_is_left() {
    assert_eq!(text("24 uA to 36 uA"), "24 µA to 36 µA");
    assert_eq!(text("≥ -5 mV"), "≥ −5 mV");
    assert_eq!(text("fs, -40 °C"), "fs, −40 °C");
    assert_eq!(text("≥ 60 deg"), "≥ 60°");
    assert_eq!(text("+3.353 dB"), "+3.353 dB");
    assert_eq!(
        text("tt, 27 °C, 1.1x supply, iin 5 uA"),
        "tt, 27 °C, 1.1x supply, iin 5 µA"
    );
    assert_eq!(
        text("varies with the condition: 1.8 V at the nominal one"),
        "varies with the condition: 1.8 V at the nominal one"
    );
    assert_eq!(
        text("the 95% bound of 6.618 mV from 50 samples"),
        "the 95% bound of 6.618 mV from 50 samples"
    );
    assert_eq!(text("2 units"), "2 units");
}

#[test]
fn lengths_in_nm_format_with_true_minus_and_compact_units() {
    assert_eq!(length_nm(0, false), "0 µm");
    assert_eq!(length_nm(0, true), "0 nm");
    assert_eq!(length_nm(-650, true), "−650 nm");
    assert_eq!(length_nm(-650, false), "−0.65 µm");
    assert_eq!(length_nm(2000, false), "2 µm");
    assert_eq!(length_nm(2000, true), "2 µm");
    assert_eq!(length_nm(300, false), "0.3 µm");
    assert_eq!(length_nm(1250, true), "1.25 µm");
    assert_eq!(length_nm(i64::MIN, true), "−9223372036854775.808 µm");
}
