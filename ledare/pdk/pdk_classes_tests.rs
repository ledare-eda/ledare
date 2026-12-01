// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use buffa::Message;

/// Each PDK's name.
const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

/// A PDK's descriptor, which the build compiled, by its name.
fn descriptor(name: &str) -> descriptors::Pdk {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(name.to_uppercase()).expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the descriptor's bytes");
    descriptors::Pdk::decode_from_slice(&bytes).expect("the descriptor decodes")
}

/// A PDK of a 5 nm grid with a class of each kind, `core`, `poly`, `mim`
/// and `nd`, and a second resistor class of a width of its own, `fixed`.
fn pdk() -> Pdk {
    let cell = |cell: &str| descriptors::MosfetCell {
        cell: cell.to_string(),
        min_length_nm: 150,
        min_finger_width_nm: 420,
        ..Default::default()
    };
    Pdk::new(descriptors::Pdk {
        name: "test".to_string(),
        grid_nm: 5,
        device_classes: vec![
            descriptors::DeviceClass {
                name: "core".to_string(),
                nmos: buffa::MessageField::some(cell("nfet")),
                pmos: buffa::MessageField::some(cell("pfet")),
                ..Default::default()
            },
            descriptors::DeviceClass {
                name: "wide".to_string(),
                nmos: buffa::MessageField::some(descriptors::MosfetCell {
                    max_finger_width_nm: 1000,
                    ..cell("nfet_w")
                }),
                ..Default::default()
            },
        ],
        resistor_classes: vec![
            descriptors::ResistorClass {
                name: "poly".to_string(),
                cell: "rpoly".to_string(),
                min_width_nm: 400,
                min_length_nm: 1000,
                ..Default::default()
            },
            descriptors::ResistorClass {
                name: "fixed".to_string(),
                cell: "rfixed".to_string(),
                min_width_nm: 350,
                min_length_nm: 510,
                fixed_width_nm: 350,
                ..Default::default()
            },
        ],
        capacitor_classes: vec![descriptors::CapacitorClass {
            name: "mim".to_string(),
            cell: "cmim".to_string(),
            min_width_nm: 2000,
            min_length_nm: 2000,
            max_aspect_ratio: 2.5,
            ..Default::default()
        }],
        diode_classes: vec![descriptors::DiodeClass {
            name: "nd".to_string(),
            cell: "dn".to_string(),
            min_width_nm: 450,
            min_length_nm: 450,
            ..Default::default()
        }],
        ..Default::default()
    })
    .expect("a grid")
}

fn size(width_nm: i128, length_nm: i64, fingers: i32, multiplier: i32) -> MosfetSize {
    MosfetSize {
        width_nm,
        length_nm,
        fingers,
        multiplier,
    }
}

fn refused<T: fmt::Debug>(result: Result<T, PdkError>) -> String {
    result.expect_err("refused").0
}

#[test]
fn a_mosfet_is_split_into_its_fingers() {
    let pdk = pdk();
    let core = pdk.device_class("core").expect("core");
    assert_eq!(core.name(), "core");
    let made = core.pmos(size(2000, 150, 4, 3)).expect("made");
    assert_eq!(
        made,
        device::Kind::from(Mosfet {
            cell: "pfet".to_string(),
            device_class: "core".to_string(),
            polarity: Polarity::PMOS.into(),
            finger_width_nm: 500,
            length_nm: 150,
            fingers: 4,
            multiplier: 3,
            ..Default::default()
        })
    );
}

#[test]
fn a_mosfet_is_refused_at_its_first_failing_check() {
    let pdk = pdk();
    let core = pdk.device_class("core").expect("core");
    for (made, words) in [
        // Every check broken: the first, of the fingers, is the error.
        (
            core.nmos(size(1001, 7, 0, 1)),
            "fingers and multiplier must be at least 1",
        ),
        (
            core.nmos(size(1000, 150, 1, 0)),
            "fingers and multiplier must be at least 1",
        ),
        (
            core.nmos(size(1001, 7, 2, 1)),
            "width 1001 nm cannot be split into 2 fingers",
        ),
        // Python's `%` of a negative width is of its floor.
        (
            core.nmos(size(-1001, 150, 2, 1)),
            "width -1001 nm cannot be split into 2 fingers",
        ),
        (
            core.nmos(size(1002, 7, 2, 1)),
            "nfet finger width of 501 nm is not on the 5 nm grid of test",
        ),
        (
            core.nmos(size(1000, 7, 2, 1)),
            "nfet length of 7 nm is not on the 5 nm grid of test",
        ),
        (
            core.nmos(size(1000, 145, 2, 1)),
            "nfet length 145 nm is below the minimum 150 nm",
        ),
        (
            core.nmos(size(800, 150, 2, 1)),
            "nfet finger width 400 nm is below the minimum 420 nm",
        ),
        (
            core.nmos(size(-1000, 150, 2, 1)),
            "nfet finger width -500 nm is below the minimum 420 nm",
        ),
    ] {
        assert_eq!(refused(made), words);
    }
    let wide = pdk.device_class("wide").expect("wide");
    assert_eq!(
        refused(wide.nmos(size(1005, 150, 1, 1))),
        "nfet_w finger width 1005 nm is above the maximum 1000 nm; use more fingers"
    );
    assert!(wide.nmos(size(1000, 150, 1, 1)).is_ok());
    // Of an unset PMOS, the cell is empty and its least sizes are 0.
    assert_eq!(
        refused(wide.pmos(size(3, 150, 1, 1))),
        " finger width of 3 nm is not on the 5 nm grid of test"
    );
}

#[test]
fn a_whole_width_past_64_bits_is_split() {
    // A finger width near i64's largest, times its fingers, as a device
    // is made again from its finger width.
    let pdk = pdk();
    let core = pdk.device_class("core").expect("core");
    let finger: i64 = 5 * (1 << 60);
    let made = core
        .nmos(size(i128::from(finger) * 4, 150, 4, 1))
        .expect("made");
    let device::Kind::Mosfet(mosfet) = made else {
        panic!("not a MOSFET");
    };
    assert_eq!(mosfet.finger_width_nm, finger);
    assert_eq!(
        refused(core.nmos(size(i128::from(i64::MAX) * 5 + 5, 150, 1, 1))),
        "nfet finger width 46116860184273879040 nm is past 64 bits"
    );
}

#[test]
fn a_class_that_the_pdk_lacks_is_refused_with_those_that_it_has() {
    let pdk = pdk();
    assert_eq!(
        refused(pdk.device_class("thick")),
        "test has no device class 'thick' (it has: core, wide)"
    );
    assert_eq!(
        refused(pdk.resistor_class("it's")),
        "test has no resistor class 'it\\'s' (poly, fixed)"
    );
    assert_eq!(
        refused(pdk.capacitor_class("mom")),
        "test has no capacitor class 'mom' (mim)"
    );
    assert_eq!(
        refused(pdk.diode_class("")),
        "test has no diode class '' (nd)"
    );
}

#[test]
fn a_resistors_width_defaults_to_its_classes() {
    let pdk = pdk();
    let made = |class: &str, width: Option<i64>| {
        let made = pdk
            .resistor_class(class)
            .expect("a class")
            .resistor(1000, width, 2);
        made.map(|kind| match kind {
            device::Kind::PdkResistor(r) => (r.width_nm, r.multiplier, r.cell.clone()),
            other => panic!("not a resistor: {other:?}"),
        })
    };
    assert_eq!(made("poly", None), Ok((400, 2, "rpoly".to_string())));
    assert_eq!(made("fixed", None), Ok((350, 2, "rfixed".to_string())));
    assert_eq!(made("poly", Some(600)), Ok((600, 2, "rpoly".to_string())));
    assert_eq!(
        refused(made("fixed", Some(400))),
        "rfixed must be 350 nm wide"
    );
    assert_eq!(
        refused(made("poly", Some(395))),
        "rpoly must be at least 400 nm wide and 1000 nm long"
    );
    assert_eq!(
        refused(made("poly", Some(401))),
        "rpoly width of 401 nm is not on the 5 nm grid of test"
    );
    let resistors = pdk.resistor_class("poly").expect("poly");
    assert_eq!(
        refused(resistors.resistor(999, None, 1)),
        "rpoly must be at least 400 nm wide and 1000 nm long"
    );
    assert_eq!(
        refused(resistors.resistor(1001, None, 1)),
        "rpoly length of 1001 nm is not on the 5 nm grid of test"
    );
    // Its multiplier is the Python's, unchecked.
    assert!(resistors.resistor(1000, None, 0).is_ok());
}

#[test]
fn a_capacitor_is_held_to_its_aspect_ratio() {
    let pdk = pdk();
    let mim = pdk.capacitor_class("mim").expect("mim");
    assert!(mim.capacitor(5000, 2000, 1).is_ok());
    assert_eq!(
        refused(mim.capacitor(5005, 2000, 1)),
        "cmim must have aspect ratio at most 2.5"
    );
    assert_eq!(
        refused(mim.capacitor(2000, 5005, 1)),
        "cmim must have aspect ratio at most 2.5"
    );
    assert_eq!(
        refused(mim.capacitor(1995, 9000, 1)),
        "cmim must be at least 2000 by 2000 nm"
    );
    assert_eq!(
        refused(mim.capacitor(2001, 2000, 1)),
        "cmim width of 2001 nm is not on the 5 nm grid of test"
    );
    assert_eq!(
        refused(mim.capacitor(2000, 2003, 1)),
        "cmim length of 2003 nm is not on the 5 nm grid of test"
    );
}

#[test]
fn an_int_exceeds_a_float_exactly() {
    assert!(exceeds(3, 2.5));
    assert!(!exceeds(2, 2.5));
    assert!(!exceeds(2, 2.0));
    assert!(exceeds(3, 2.0));
    assert!(exceeds(-2, -2.5));
    assert!(!exceeds(-3, -2.5));
    assert!(!exceeds(i64::MAX, f64::NAN));
    assert!(!exceeds(i64::MAX, f64::INFINITY));
    assert!(exceeds(i64::MIN, f64::NEG_INFINITY));
    // 2^63 is past every i64, where `as f64` would round i64::MAX to it.
    assert!(!exceeds(i64::MAX, 9_223_372_036_854_775_808.0));
    assert!(exceeds(i64::MAX, 9_223_372_036_854_774_784.0));
    assert!(!exceeds(i64::MIN, -9_223_372_036_854_775_808.0));
    assert!(exceeds(i64::MIN + 1, -9_223_372_036_854_775_808.0));
    assert!(exceeds(i64::MIN, -1e19));
    // 2^53 + 1 is greater than the float 2^53, which it rounds to.
    assert!(exceeds((1 << 53) + 1, (1u64 << 53) as f64));
}

#[test]
fn a_diode_is_held_to_its_least_sides_and_the_grid() {
    let pdk = pdk();
    let nd = pdk.diode_class("nd").expect("nd");
    assert!(nd.diode(450, 900).is_ok());
    assert_eq!(
        refused(nd.diode(450, 445)),
        "dn must be at least 450 by 450 nm"
    );
    assert_eq!(
        refused(nd.diode(451, 450)),
        "dn width of 451 nm is not on the 5 nm grid of test"
    );
}

#[test]
fn a_grid_of_0_nm_is_refused() {
    let descriptor = descriptors::Pdk {
        name: "flat".to_string(),
        ..Default::default()
    };
    assert_eq!(
        refused(Pdk::new(descriptor)),
        "flat has a grid of 0 nm, on which no size is"
    );
}

#[test]
fn a_negative_grid_divides_as_the_pythons() {
    let pdk = Pdk::new(descriptors::Pdk {
        name: "negative".to_string(),
        grid_nm: -5,
        diode_classes: vec![descriptors::DiodeClass {
            name: "nd".to_string(),
            cell: "dn".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    })
    .expect("a grid");
    let nd = pdk.diode_class("nd").expect("nd");
    assert!(nd.diode(10, 15).is_ok());
    assert_eq!(
        refused(nd.diode(11, 10)),
        "dn width of 11 nm is not on the -5 nm grid of negative"
    );
}

#[test]
fn a_grid_of_minus_1_nm_divides_the_least_width_without_overflow() {
    // `i128::MIN % -1` overflows; the Python finds the finger below its
    // least, as of any other width.
    let pdk = Pdk::new(descriptors::Pdk {
        name: "unit".to_string(),
        grid_nm: -1,
        device_classes: vec![descriptors::DeviceClass {
            name: "core".to_string(),
            nmos: buffa::MessageField::some(descriptors::MosfetCell {
                cell: "nfet".to_string(),
                min_length_nm: 150,
                min_finger_width_nm: 420,
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    })
    .expect("a grid");
    let core = pdk.device_class("core").expect("core");
    assert_eq!(
        refused(core.nmos(size(i128::MIN, 150, 1, 1))),
        format!(
            "nfet finger width {} nm is below the minimum 420 nm",
            i128::MIN
        )
    );
    assert_eq!(
        refused(core.nmos(size(i128::MIN, 150, 1, -1))),
        "fingers and multiplier must be at least 1"
    );
}

#[test]
fn each_pdk_makes_a_device_of_each_class() {
    for name in PDKS {
        let pdk = Pdk::new(descriptor(name)).expect("a grid");
        assert_eq!(pdk.name(), name);
        assert_eq!(pdk.descriptor().name, name);
        let core = pdk.device_class("core").expect("core");
        for made in [
            core.nmos(size(10_000, 1000, 2, 1)),
            core.pmos(size(10_000, 1000, 2, 1)),
        ] {
            assert!(made.is_ok(), "{name}: {made:?}");
        }
        let descriptor = pdk.descriptor();
        for class in &descriptor.resistor_classes {
            let resistors = pdk.resistor_class(&class.name).expect("listed");
            assert!(resistors.resistor(100_000, None, 1).is_ok(), "{name}");
        }
        for class in &descriptor.capacitor_classes {
            let capacitors = pdk.capacitor_class(&class.name).expect("listed");
            assert!(capacitors.capacitor(10_000, 10_000, 1).is_ok(), "{name}");
        }
        for class in &descriptor.diode_classes {
            let diodes = pdk.diode_class(&class.name).expect("listed");
            assert!(diodes.diode(1000, 1000).is_ok(), "{name}");
        }
    }
}
