// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn bytes(value: f64) -> [u8; 8] {
    real_of(value).expect("a real").bytes()
}

#[test]
fn reals_are_gdstks() {
    // gdstk's bytes of Ledare's units and of a quarter turn, as gdstk 0.9.62
    // wrote them.
    assert_eq!(
        bytes(1e-3),
        [0x3e, 0x41, 0x89, 0x37, 0x4b, 0xc6, 0xa7, 0xf0]
    );
    assert_eq!(
        bytes(1e-9),
        [0x39, 0x44, 0xb8, 0x2f, 0xa0, 0x9b, 0x5a, 0x54]
    );
    assert_eq!(bytes(90.0), [0x42, 0x5a, 0, 0, 0, 0, 0, 0]);
    // A power of 16 takes the exponent past it.
    assert_eq!(bytes(1.0), [0x41, 0x10, 0, 0, 0, 0, 0, 0]);
    assert_eq!(bytes(-2.5), [0xc1, 0x28, 0, 0, 0, 0, 0, 0]);
    assert_eq!(bytes(-0.0), [0; 8]);
    for value in [1e-3, 1e-9, 90.0, 1.0, -2.5, 270.0] {
        assert_eq!(real(real_of(value).expect("a real")), value);
    }
}

#[test]
fn properties_are_held_as_gdstk_held_them() {
    let given = |attribute: i16, value: &str| Property {
        attribute,
        value: value.to_string(),
    };
    let held = held_properties(&[given(1, "a"), given(61, "X1"), given(1, "b")]);
    assert_eq!(held, [given(61, "X1"), given(1, "b")]);
    assert_eq!(property(&held, 1), Some("b"));
    assert_eq!(property(&held, 2), None);
}

#[test]
fn transforms_are_written_as_gdstk_wrote_them() {
    let degrees = |angle: f64| Transform {
        flags: Transform::ABSOLUTE_ANGLE,
        magnification: None,
        angle: real_of(angle),
    };
    // An angle of -0, or none, and no reflection: no transform.
    assert_eq!(held_transform(&degrees(-0.0)), Ok(None));
    // The absolute bit is dropped, and the angle turned into radians and back.
    let turned = held_transform(&degrees(90.0)).unwrap().expect("a turn");
    assert_eq!(turned.flags, 0);
    assert_eq!(turned.angle, real_of(90.0));
    assert_eq!(radians(Some(&degrees(90.0))), PI / 2.0);
    let reflected = written_transform(true, 1.0, 0.0)
        .unwrap()
        .expect("a reflection");
    assert_eq!(
        (reflected.flags, reflected.magnification, reflected.angle),
        (Transform::REFLECTED, None, None)
    );
    assert_eq!(
        written_transform(false, 2.0, 0.0)
            .unwrap()
            .and_then(|t| t.magnification),
        real_of(2.0)
    );
}

#[test]
fn a_real_past_the_exponents_seven_bits_is_none() {
    // The largest that gdstk's logarithm encodes, of the exponent's byte
    // 127, and 16^63, past it, whose exponent gdstk wrapped to 0x80, a
    // negative real; then 16^-65, of the byte 0, and the next below it,
    // whose exponent gdstk wrapped to 0xFF.
    let largest = 2f64.powi(252) * (1.0 - 1e-13);
    assert_eq!(bytes(largest)[0], 0x7f);
    assert_eq!(real_of(2f64.powi(252)), None);
    assert_eq!(real_of(-2f64.powi(252)), None);
    let smallest = 2f64.powi(-260);
    assert_eq!(bytes(smallest), [0, 0x10, 0, 0, 0, 0, 0, 0]);
    assert_eq!(real(real_of(smallest).expect("a real")), smallest);
    assert_eq!(real_of(smallest * (1.0 - 1e-13)), None);
    // A composed magnification below them, two of 1e-60's (commit f4e047a61's
    // re-check), and an angle past them.
    assert_eq!(
        written_transform(false, 1e-60 * 1e-60, 0.0),
        Err(Unencodable {
            record: "MAG",
            value: 1e-60 * 1e-60
        })
    );
    assert!(matches!(
        written_transform(false, 1.0, 1e80),
        Err(Unencodable {
            record: "ANGLE",
            ..
        })
    ));
}
