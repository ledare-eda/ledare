// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The readings in Rust, held to readings.py's view of them: Python's dict
//! of a later key, the words of a condition and of conditions, the pool's
//! part refused as the Python refused it, and each state's voltages.

use super::*;
use readings_rust_proto::ledare::pool_readings::{HeldDevice, Reading};

#[test]
fn a_dict_keeps_the_first_place_and_the_last_value() {
    let found: Dict<String, i32> = [("b", 1), ("a", 2), ("b", 3)]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
    let items: Vec<(&String, &i32)> = found.iter().collect();
    assert_eq!(items, vec![(&"b".to_string(), &3), (&"a".to_string(), &2)]);
}

#[test]
fn conditions_in_words() {
    let condition = |corner: &str, passives: &str, t: f64, vdd: f64| Condition {
        corner: corner.to_string(),
        passive_corner: passives.to_string(),
        temperature_c: t,
        supply_scale: 1.0,
        vdd,
        described: describe(corner, passives, t, vdd),
    };
    assert_eq!(describe("ss", "tt", 125.0, 1.62), "ss, 125 °C, vdd 1.62 V");
    assert_eq!(
        describe("ss", "hl", 125.0, 1.62),
        "ss, passives hl, 125 °C, vdd 1.62 V"
    );
    assert_eq!(
        described(&[
            condition("tt", "tt", 125.0, 2.97),
            condition("ff", "ll", 125.0, 3.3),
            condition("ss", "hh", 125.0, 3.63),
        ]),
        "tt, ff and ss, passives tt, ll and hh, 125 °C, vdd 2.97, 3.3 and 3.63 V"
    );
    assert_eq!(described(&[]), ", passives , , vdd  V");
}

#[test]
fn the_pool_refused_as_the_python_refused_it() {
    // Readings built in process are read where the check reads them: a
    // part that says it read nothing is as read, as readings.py's
    // `_pool_part` holds a file's alone to it.
    let mut found = PoolPart::default();
    assert_eq!(pool_part(&found), Ok(&found.clone()));
    found.file = true;
    assert_eq!(
        pool_part(&found),
        Err(Failure::Raised(Raised::new(
            Class::ValueError,
            "the check reads the pool, which its planning found nothing to simulate in"
        )))
    );
    found.read = true;
    found.failure = "'M1'".to_string();
    found.failure_type = "KeyError".to_string();
    assert_eq!(
        pool_part(&found),
        Err(Failure::Raised(Raised::new(Class::KeyError, "'M1'")))
    );
    found.failure_type = "OSError".to_string();
    assert_eq!(
        pool_part(&found),
        Err(Failure::Raised(Raised::new(
            Class::ValueError,
            "the readings record a failure of an unknown class, 'OSError': 'M1'"
        )))
    );
    found.failure.clear();
    found.error = "no limits".to_string();
    assert_eq!(
        pool_part(&found),
        Err(Failure::Reported("no limits".to_string()))
    );
}

#[test]
fn a_states_voltages_as_a_dict_of_dicts() {
    let device = |name: &str, terminals: &[&str], values: &[f64]| HeldDevice {
        name: name.to_string(),
        terminals: terminals.iter().map(|t| t.to_string()).collect(),
        values: values.to_vec(),
        ..Default::default()
    };
    // Twelve terminals, more than are found in turn, of which the first
    // comes again last.
    let many: Vec<String> = (0..11).map(|k| format!("t{k}")).collect();
    let mut names: Vec<&str> = many.iter().map(String::as_str).collect();
    names.push("t0");
    let values: Vec<f64> = (0..12).map(f64::from).collect();
    let held = Held {
        devices: vec![
            device("M2", &["d", "g", "d"], &[1.0, 2.0, 3.0]),
            device("M1", &["s"], &[4.0]),
            device("M2", &["g", "b"], &[5.0, 6.0]),
            device("X", &names, &values),
        ],
        ..Default::default()
    };
    let found = Voltages::of(&held).expect("voltages");
    let items: Vec<(&str, Vec<(&str, f64)>)> = found
        .iter()
        .map(|(name, volts)| (name, volts.iter().collect()))
        .collect();
    let mut x: Vec<(&str, f64)> = many
        .iter()
        .map(String::as_str)
        .zip(0..)
        .map(|(t, k)| (t, f64::from(k)))
        .collect();
    x[0].1 = 11.0;
    assert_eq!(
        items,
        vec![
            ("M2", vec![("g", 5.0), ("b", 6.0)]),
            ("M1", vec![("s", 4.0)]),
            ("X", x),
        ]
    );
    assert_eq!(found.get("M1").and_then(|m| m.get("s")), Some(4.0));
    assert_eq!(found.get("M2").and_then(|m| m.get("d")), None);
    assert!(found.get("M3").is_none());
    assert_eq!(found.len(), 3);
    let longer = Held {
        devices: vec![device("M1", &["d"], &[1.0, 2.0])],
        ..Default::default()
    };
    assert_eq!(
        Voltages::of(&longer),
        Err(Raised::new(
            Class::ValueError,
            "zip() argument 2 is longer than argument 1"
        ))
    );
}

#[test]
fn a_states_voltages_zipped_strictly() {
    let mut part = PoolReadings::default();
    part.voltages.push(Reading {
        state: "fed".to_string(),
        condition: "tt".to_string(),
        measured: Some(Measured::Held(Box::new(Held {
            devices: vec![HeldDevice {
                name: "M1".to_string(),
                terminals: vec!["d".to_string(), "g".to_string()],
                values: vec![1.0],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    });
    assert_eq!(
        voltages(PoolPart::of(&part)),
        Err(Raised::new(
            Class::ValueError,
            "zip() argument 2 is shorter than argument 1"
        ))
    );
}

fn package(modules: &[(&str, &[&str], &[&str])]) -> Package {
    use circuit_rust_proto::ledare::module::Body;
    use circuit_rust_proto::ledare::{Device, Instance, Module, Netlist};
    Package {
        top: modules[0].0.to_string(),
        modules: modules
            .iter()
            .map(|(name, devices, instances)| Module {
                name: name.to_string(),
                body: Some(Body::Netlist(Box::new(Netlist {
                    devices: devices
                        .iter()
                        .map(|d| Device {
                            name: d.to_string(),
                            kind: Some(circuit_rust_proto::ledare::device::Kind::Mosfet(
                                Box::default(),
                            )),
                            ..Default::default()
                        })
                        .collect(),
                    instances: instances
                        .iter()
                        .enumerate()
                        .map(|(k, m)| Instance {
                            name: format!("X{k}"),
                            module: m.to_string(),
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                }))),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn devices_counted_at_every_level() {
    use circuit::devices::Kind;
    // A module that two instances place counts twice, as the Python's
    // recursion counted it, its count kept once.
    let found = package(&[
        ("top", &["M1"], &["leaf", "mid", "leaf"]),
        ("mid", &["M2"], &["leaf"]),
        ("leaf", &["M3", "M4"], &[]),
    ]);
    assert_eq!(
        pool_measuring::count(&found, &[Kind::Mosfet]),
        Ok(pool_measuring::Count::of(1 + 2 + (1 + 2) + 2))
    );
    assert_eq!(
        pool_measuring::count(&found, &[Kind::PdkDiode]),
        Ok(pool_measuring::Count::of(0))
    );
    // A module that the package lacks, the first walked, as dict's KeyError.
    let missing = package(&[("top", &[], &["mid", "gone"]), ("mid", &[], &["lost"])]);
    assert_eq!(
        pool_measuring::count(&missing, &[Kind::Mosfet]),
        Err(Raised::key("lost"))
    );
    // A cycle, on which the Python recursed past its limit.
    let cycle = package(&[
        ("top", &[], &["a"]),
        ("a", &["M1"], &["b"]),
        ("b", &[], &["a"]),
    ]);
    assert_eq!(
        pool_measuring::count(&cycle, &[Kind::Mosfet]),
        Err(Raised::recursion())
    );
}

#[test]
fn counts_past_any_machine_integer() {
    use circuit::devices::Kind;
    // `levels` levels of two instances each, three devices at the last:
    // 3 * 2**levels, each module's count kept once.
    let doubling = |levels: usize| {
        let names: Vec<String> = (0..=levels).map(|k| format!("level{k}")).collect();
        let pairs: Vec<[&str; 2]> = names[1..]
            .iter()
            .map(|n| [n.as_str(), n.as_str()])
            .collect();
        let mut modules: Vec<(&str, &[&str], &[&str])> = (0..levels)
            .map(|k| (names[k].as_str(), &[][..], &pairs[k][..]))
            .collect();
        modules.push((names[levels].as_str(), &["M1", "M2", "M3"], &[]));
        pool_measuring::count(&package(&modules), &[Kind::Mosfet]).expect("a count")
    };
    let count = |levels: usize| {
        let found = doubling(levels);
        (found.to_string(), found.int32())
    };
    assert_eq!(count(0), ("3".to_string(), Ok(3)));
    // 3 * 2**29 = 1,610,612,736 fits; 3 * 2**30 doesn't, as protobuf's
    // Python refused it.
    assert_eq!(count(29), ("1610612736".to_string(), Ok(1_610_612_736)));
    let past = Raised::new(Class::ValueError, "Value out of range: 3221225472");
    assert_eq!(count(30), ("3221225472".to_string(), Err(past)));
    // Past u64 and on to u128's bounds and beyond, in decimal.
    assert_eq!(doubling(64).to_string(), "55340232221128654848");
    assert_eq!(
        doubling(130).to_string(),
        "4083388403051261561560495289181218537472"
    );
    assert!(doubling(130).int32().is_err());
}

#[test]
fn why_nothing_is_measured() {
    let declared = pool_measuring::Declared {
        declared: vec![],
        no_operating_point: "none at rest".to_string(),
        no_activity: "nothing switches".to_string(),
    };
    let why = |given, answer, held| {
        pool_measuring::unchecked(&declared, given, "toy", answer, "a reason", "//t:b", held)
    };
    assert_eq!(
        why(false, Some("limits"), true),
        (false, "//t:b has no spec".to_string())
    );
    assert_eq!(
        why(true, Some("limits"), true),
        (
            false,
            "its spec declares no DC state and no activity: none at rest; nothing switches"
                .to_string()
        )
    );
    assert_eq!(
        why(true, Some("unchecked"), false),
        (true, "toy answers it unchecked: a reason".to_string())
    );
    assert_eq!(why(false, Some("limits"), false), (false, String::new()));
}

/// A reading of `state` at `condition` of `measured`.
fn reading(state: &str, condition: &str, measured: Measured) -> Reading {
    Reading {
        state: state.to_string(),
        condition: condition.to_string(),
        measured: Some(measured),
        ..Default::default()
    }
}

/// A period of one device, M1, whose terminal d is `values` at 0 and 1 s.
fn period(values: [f64; 2]) -> Measured {
    use readings_rust_proto::ledare::pool_readings::{Cycled, CycledDevice, CycledTerminal};
    Measured::Cycled(Box::new(Cycled {
        times: vec![0.0, 1.0],
        devices: vec![CycledDevice {
            name: "M1".to_string(),
            terminals: vec![CycledTerminal {
                name: "d".to_string(),
                values: values.to_vec(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    }))
}

/// A DC state's values of one device, M1, its terminal d at `value`.
fn state(value: f64) -> Measured {
    Measured::Held(Box::new(Held {
        devices: vec![HeldDevice {
            name: "M1".to_string(),
            terminals: vec!["d".to_string()],
            values: vec![value],
            ..Default::default()
        }],
        ..Default::default()
    }))
}

/// A reading that shares an earlier one's values (`same_as`), as a later
/// logical entry of a pool's group does, is read as that one's, in both of
/// the decoder's paths: of the readings' part, a DC state's values and a
/// period's times and devices, keeping its own state and condition; and
/// of the fetch of a device's waveforms, by its own index, of the voltages
/// and the currents alike. So a check's readings give what they gave when
/// each reading held its own values. Positions past the DC states', as the
/// voltages hold the activities' after them.
#[test]
fn a_reading_that_shares_an_earlier_ones_values_is_read_as_that_one() {
    let shared = vec![
        reading("rest", "tt", state(1.5)),
        reading("rest", "tt, passives ll", Measured::SameAs(0)),
        reading("cycling", "tt", period([2.0, 3.0])),
        reading("cycling", "tt, passives ll", Measured::SameAs(2)),
    ];
    let whole = vec![
        reading("rest", "tt", state(1.5)),
        reading("rest", "tt, passives ll", state(1.5)),
        reading("cycling", "tt", period([2.0, 3.0])),
        reading("cycling", "tt, passives ll", period([2.0, 3.0])),
    ];
    let of = |readings: &[Reading]| PoolReadings {
        read: true,
        voltages: readings.to_vec(),
        currents: readings.to_vec(),
        ..Default::default()
    };
    let (shared, whole) = (of(&shared), of(&whole));
    assert_eq!(
        (0..4)
            .map(|k| holder(&shared.voltages, k))
            .collect::<Vec<_>>(),
        [Ok(0), Ok(0), Ok(2), Ok(2)]
    );
    assert_eq!(PoolPart::of(&shared), PoolPart::of(&whole));
    assert_eq!(
        voltages(PoolPart::of(&shared)),
        voltages(PoolPart::of(&whole))
    );
    assert_eq!(
        currents(PoolPart::of(&shared)),
        currents(PoolPart::of(&whole))
    );
    let none = Plots::none();
    for k in [2, 3] {
        assert_eq!(device(&shared, &none, k, 0), device(&whole, &none, k, 0));
        assert_eq!(
            current_device(&shared, &none, k, 0),
            current_device(&whole, &none, k, 0)
        );
    }
    assert_eq!(
        device(&shared, &none, 3, 0),
        Ok([("d".to_string(), vec![2.0, 3.0])].into_iter().collect())
    );
}

/// A period that names its plot's rows (readings.proto's `Stored`) is read
/// as the period that it names, and so is a later reading that shares its
/// values (`same_as`), as a pool's group's do: the part keeps its devices'
/// names alone, whose times `PoolPart::timed` reads of its plot, which then
/// is the part of the same readings with the `Cycled` that it names in its
/// place; each device's waveforms are read of the plot, by both readings;
/// and a period whose times aren't read is refused where they are held.
#[test]
fn a_reading_that_shares_a_stored_ones_values_is_read_as_that_one() {
    use readings_rust_proto::ledare::pool_readings::{
        Cycled, CycledDevice, CycledTerminal, StoredDevice, StoredTerminal,
    };
    let directory = plots::tests::scratch("shared_stored");
    plots::tests::written(
        &directory,
        "s",
        "0_0.arrow",
        &["time", "v(d)"],
        3,
        |c, p| (if c == 0 { 0.0 } else { 5.0 }) + p as f64,
    );
    let stored = plots::tests::bound(
        &directory,
        Stored {
            session: "s".to_string(),
            plot: "0_0.arrow".to_string(),
            row: 1,
            start: 0.5,
            devices: vec![StoredDevice {
                name: "M1".to_string(),
                terminals: vec![StoredTerminal {
                    name: "d".to_string(),
                    column: 1,
                    first: 5.5,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let cycled = Measured::Cycled(Box::new(Cycled {
        times: vec![0.5, 1.0, 2.0],
        devices: vec![CycledDevice {
            name: "M1".to_string(),
            terminals: vec![CycledTerminal {
                name: "d".to_string(),
                values: vec![5.5, 6.0, 7.0],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    }));
    let of = |measured: Vec<Measured>| {
        let readings: Vec<Reading> = ["rest", "cycling", "cycling"]
            .into_iter()
            .zip(["tt", "tt", "tt, passives ll"])
            .zip(measured)
            .map(|((state, condition), measured)| reading(state, condition, measured))
            .collect();
        PoolReadings {
            read: true,
            voltages: readings.clone(),
            currents: readings,
            ..Default::default()
        }
    };
    let shared = of(vec![
        state(1.5),
        Measured::Stored(Box::new(stored.clone())),
        Measured::SameAs(1),
    ]);
    let whole = of(vec![state(1.5), cycled.clone(), cycled]);
    // The results directory as Bazel gives a check's action it, by its set
    // (`result_directories` in ledare/spec/simulation.bzl).
    let given = [format!("ordinary={}", directory.display())];
    let named = set_directories("simulation-results", &given).expect("Bazel's argument");
    assert_eq!(named, [("ordinary".to_string(), directory.clone())]);
    // SAFETY: the test's own directory, which nothing else writes while it
    // reads it.
    let plots = unsafe { Plots::new(named, Vec::new()) };
    let part = PoolPart::of(&shared);
    for k in [1, 2] {
        assert_eq!(
            part.voltages[k].measured,
            PartMeasured::Stored {
                devices: vec!["M1".to_string()]
            }
        );
        assert_eq!(stored_of(&shared, k), Ok(&stored));
    }
    let timed = part.clone().timed(&shared, &plots);
    assert_eq!(timed, Ok(PoolPart::of(&whole)));
    assert_eq!(
        voltages(timed.clone().expect("timed")),
        voltages(PoolPart::of(&whole))
    );
    assert_eq!(
        currents(timed.expect("timed")),
        currents(PoolPart::of(&whole))
    );
    let none = Plots::none();
    for k in [1, 2] {
        assert_eq!(device(&shared, &plots, k, 0), device(&whole, &none, k, 0));
        assert_eq!(
            current_device(&shared, &plots, k, 0),
            current_device(&whole, &none, k, 0)
        );
    }
    let refused = Raised::new(
        Class::ValueError,
        "reading 1 names its plot's rows, whose times the check reads before it holds them \
         (PoolPart::timed)",
    );
    assert_eq!(voltages(part.clone()), Err(refused.clone()));
    assert_eq!(currents(part), Err(refused));
    // Without its results, a check can't read it, which fails its action.
    assert!(device(&shared, &none, 2, 0).is_err_and(|e| e.class == Class::ValueError));
    let _ = std::fs::remove_dir_all(&directory);
}

/// The `Stored` of `found`'s voltages' `index`th reading.
fn stored_of(found: &PoolReadings, index: usize) -> Result<&Stored, Raised> {
    super::stored(&found.voltages, index)
}

/// A reading that names no earlier reading of values, which no readings
/// action writes, is a ValueError where the check reads it: one that names
/// itself, a later one, one past the field's end, or one that names
/// another in turn.
#[test]
fn a_reading_that_shares_no_earlier_ones_values_is_refused() {
    for (readings, index, position) in [
        (vec![Measured::SameAs(0)], 0, 0),
        (vec![Measured::SameAs(1), state(1.0)], 0, 1),
        (vec![state(1.0), Measured::SameAs(7)], 1, 7),
        (
            vec![state(1.0), Measured::SameAs(0), Measured::SameAs(1)],
            2,
            1,
        ),
    ] {
        let readings: Vec<Reading> = readings
            .into_iter()
            .map(|measured| reading("rest", "tt", measured))
            .collect();
        let refused = Raised::new(
            Class::ValueError,
            format!(
                "reading {index} of the readings is the same as reading {position}, which isn't \
                 an earlier reading of values"
            ),
        );
        assert_eq!(holder(&readings, index), Err(refused.clone()));
        let part = PoolReadings {
            read: true,
            voltages: readings,
            ..Default::default()
        };
        assert_eq!(voltages(PoolPart::of(&part)), Err(refused));
    }
}
