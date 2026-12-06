// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the operating point's join to the schematic, on a session's
//! real outputs, the OTA's noise fixture before layout
//! (ledare/sim/testdata/ota_noise_0_*), and on hand-made ones of both
//! stages.

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;

use spec_runner::{compile, protocol};

use super::*;

// The session's outputs of ledare/sim's testdata, by their paths from the
// test's build (BUILD.bazel), as the crate's sources are copied with its
// bundled script.
const SHOW: &[u8] = include_bytes!(env!("OP_POINT_SHOW"));
const OP: &[u8] = include_bytes!(env!("OP_POINT_OP"));
const NOISE: &[u8] = include_bytes!(env!("OP_POINT_NOISE"));

/// The join of SKY130's cards, every device's and instance's `x<part>`
/// (its MOSFETs, resistors and diodes being subcircuits), of no net list.
fn sky130(parts: &[&str]) -> Join {
    let cards: Vec<(String, &str)> = parts.iter().map(|p| (format!("x{p}"), *p)).collect();
    Join::schematic(cards.iter().map(|(c, p)| (c.as_str(), *p)), [])
}

/// A plot of the raw format of one point, its real vectors `values`.
fn raw(plot: &str, values: &[(&str, f64)]) -> Vec<u8> {
    let mut out = format!(
        "Title: * a test\nPlotname: {plot}\nFlags: real\nNo. Variables: {}\nNo. Points: 1\nVariables:\n",
        values.len()
    );
    for (i, (name, _)) in values.iter().enumerate() {
        out.push_str(&format!("\t{i}\t{name}\tvoltage\n"));
    }
    out.push_str("Binary:\n");
    let mut bytes = out.into_bytes();
    for (_, value) in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

fn outputs(files: &[(&str, Vec<u8>)]) -> SessionFiles {
    static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let base: std::path::PathBuf =
        std::env::var("TEST_TMPDIR").map_or_else(|_| std::env::temp_dir(), Into::into);
    let directory = base.join(format!(
        "op_tests_{}_{}",
        std::process::id(),
        COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let given: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(name, bytes)| (*name, bytes.as_slice()))
        .collect();
    session_testing::write_session(&directory, "d", &given);
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    unsafe { SessionFiles::open(&directory, "d") }.expect("a session's files")
}

/// A listing block of MOSFETs, each `(name, id, vds, vdsat)`.
fn mosfets(devices: &[(&str, f64, f64, f64)]) -> String {
    let row = |name: &str, values: Vec<String>| format!("{name} {}\n", values.join(" "));
    let names: Vec<String> = devices.iter().map(|d| d.0.to_string()).collect();
    let mut out = String::from(" BSIM4v5: Berkeley Short Channel IGFET Model-4\n");
    out.push_str(&row("device", names.clone()));
    out.push_str(&row(
        "model",
        names.iter().map(|_| "nfet.1".to_string()).collect(),
    ));
    out.push_str(&row(
        "id",
        devices.iter().map(|d| d.1.to_string()).collect(),
    ));
    out.push_str(&row(
        "vgs",
        devices.iter().map(|_| "0.7".to_string()).collect(),
    ));
    out.push_str(&row(
        "vds",
        devices.iter().map(|d| d.2.to_string()).collect(),
    ));
    out.push_str(&row(
        "vdsat",
        devices.iter().map(|d| d.3.to_string()).collect(),
    ));
    out.push_str(&row(
        "vth",
        devices.iter().map(|_| "0.5".to_string()).collect(),
    ));
    out.push_str(&row(
        "gm",
        devices.iter().map(|_| "1e-4".to_string()).collect(),
    ));
    out.push_str(&row(
        "gds",
        devices.iter().map(|_| "1e-6".to_string()).collect(),
    ));
    out.push('\n');
    out
}

#[test]
fn before_layout_a_card_is_its_schematic_device() {
    let join = sky130(&["M6", "R1", "X1"]);
    let dut = "xdut";
    assert_eq!(
        join.part_of("m.xdut.xm6.msky130_fd_pr__nfet_01v8", dut),
        Some(Ok(("M6", true)))
    );
    assert_eq!(
        join.part_of("b.xdut.xr1.brend", dut),
        Some(Ok(("R1", true)))
    );
    // A PDK resistor's card is `xr1`, never `r1` as well.
    assert_eq!(join.part_of("r.xdut.r1", dut), Some(Err(())));
    // A device inside a child block's instance counts toward the instance.
    assert_eq!(
        join.part_of("m.xdut.xx1.xmp.m0", dut),
        Some(Ok(("X1", false)))
    );
    // The testbench's own and those of no schematic device.
    assert_eq!(join.part_of("vvdd", dut), None);
    assert_eq!(join.part_of("b.xr2.brend", dut), None);
    assert_eq!(join.part_of("m.xdut.xm9.m0", dut), Some(Err(())));
}

/// The cards of a buffer, `X1` and `X2` instances of `inv`, whose
/// devices are `MP` and `MN`, on SKY130's subcircuit MOSFETs.
fn buffer_modules() -> BTreeMap<String, ModuleCards> {
    let inv = ModuleCards {
        instances: BTreeMap::new(),
        devices: [("xmp", "MP"), ("xmn", "MN")]
            .map(|(c, d)| (c.to_string(), d.to_string()))
            .into(),
        nets: ["a", "y", "vdd", "vss"].map(String::from).into(),
    };
    let buffer = ModuleCards {
        instances: [("xx1", "X1"), ("xx2", "X2")]
            .map(|(c, i)| (c.to_string(), (i.to_string(), "inv".to_string())))
            .into(),
        devices: BTreeMap::new(),
        nets: ["a", "mid", "y", "vdd", "vss"].map(String::from).into(),
    };
    [("buffer".to_string(), buffer), ("inv".to_string(), inv)].into()
}

#[test]
fn before_layout_a_device_or_net_inside_an_instance_is_kept_by_its_path() {
    let join = Join::schematic(
        [("xx1", "X1"), ("xx2", "X2")],
        ["a", "mid", "y", "vdd", "vss"],
    )
    .with_modules("buffer", buffer_modules());
    let dut = "xdut";
    // The instance's still, at the block's level, and by its path inside.
    assert_eq!(
        join.part_of("m.xdut.xx1.xmn.msky130_fd_pr__nfet_01v8", dut),
        Some(Ok(("X1", false)))
    );
    assert_eq!(
        join.nested_of("m.xdut.xx1.xmn.msky130_fd_pr__nfet_01v8", dut),
        Some("X1/MN".to_string())
    );
    assert_eq!(
        join.nested_of("m.xdut.xx2.xmp.m0", dut),
        Some("X2/MP".into())
    );
    // Deeper than its cell's device, none of the block's own, and none of
    // a card that the child has no device of.
    assert_eq!(join.nested_of("m.xdut.xx1.xmn.m0.m1", dut), None);
    assert_eq!(join.nested_of("m.xdut.xx9.xmn.m0", dut), None);
    assert_eq!(join.nested_of("m.xdut.xx1.xq.m0", dut), None);
    assert_eq!(join.nested_net("xx1.y", dut), Some("xdut.x1/y".into()));
    assert_eq!(join.nested_net("mid", dut), None);
    assert_eq!(join.nested_net("xx1.nowhere", dut), None);
    // In a snapshot: the instance listed by neither, its devices and its
    // own nets by their paths, the block's as before.
    let listing = mosfets(&[
        ("m.xdut.xx1.xmn.msky130_fd_pr__nfet_01v8", 1e-6, 0.3, 0.1),
        ("m.xdut.xx2.xmn.msky130_fd_pr__nfet_01v8", 2e-6, 0.4, 0.1),
    ]);
    let found = snapshot(
        &outputs(&[
            (
                "0_op.raw",
                raw(
                    "Operating Point",
                    &[("v(xdut.mid)", 0.9), ("v(xdut.xx1.y)", 0.7), ("v(a)", 0.1)],
                ),
            ),
            ("0_devices.show", listing.into_bytes()),
        ]),
        0,
        dut,
        &join,
    )
    .unwrap();
    assert_eq!(found.nets, ["a", "xdut.mid", "xdut.x1/y"]);
    let parts: Vec<&str> = found.devices.iter().map(|d| d.part.as_str()).collect();
    assert_eq!(parts, ["X1/MN", "X2/MN"]);
    assert!((found.devices[1].id - 2e-6).abs() < 1e-12);
}

#[test]
fn after_layout_a_device_inside_an_instance_is_kept_by_its_places_path() {
    let fixture = compile::Fixture {
        annotated: vec![compile::Annotated {
            module: "buffer_extracted".into(),
            places: buffa::MessageField::some(compile::Places {
                places: vec![compile::Place {
                    device: "X1.MN".into(),
                    instance: "X7".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    let join = Join::extracted(&fixture);
    assert_eq!(
        join.part_of("m.xdut.x7.m0", "xdut"),
        Some(Ok(("X1", false)))
    );
    assert_eq!(join.nested_of("m.xdut.x7.m0", "xdut"), Some("X1/MN".into()));
    // No net inside an instance has a name after layout.
    assert_eq!(join.nested_net("x7.y", "xdut"), None);
}

#[test]
fn after_layout_a_card_is_the_device_that_its_places_or_units_name() {
    let fixture = compile::Fixture {
        annotated: vec![compile::Annotated {
            module: "ota_extracted".into(),
            places: buffa::MessageField::some(compile::Places {
                places: vec![
                    compile::Place {
                        device: "M6".into(),
                        instance: "X7".into(),
                        ..Default::default()
                    },
                    compile::Place {
                        device: "M6".into(),
                        instance: "X0".into(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
            units: buffa::MessageField::some(compile::Units {
                units: vec![compile::Unit {
                    instance: "X12".into(),
                    device: "RZ".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    let join = Join::extracted(&fixture);
    assert_eq!(join.part_of("m.xdut.x7.m0", "xdut"), Some(Ok(("M6", true))));
    assert_eq!(join.part_of("m.xdut.x0.m0", "xdut"), Some(Ok(("M6", true))));
    assert_eq!(
        join.part_of("b.xdut.x12.brend", "xdut"),
        Some(Ok(("RZ", true)))
    );
    assert_eq!(join.part_of("m.xdut.x3.m0", "xdut"), Some(Err(())));
}

#[test]
fn a_real_snapshot_joins_each_mosfet_and_the_noise_sums_to_the_total() {
    let files = outputs(&[
        ("0_op.raw", OP.to_vec()),
        ("0_devices.show", SHOW.to_vec()),
        ("0_0_noise.raw", NOISE.to_vec()),
        ("0_0.raw", b"the analysis's own".to_vec()),
    ]);
    let join = sky130(&["M1", "M2", "M3", "M4", "M5", "M6"]);
    let snap = snapshot(&files, 0, "xdut", &join).unwrap();
    assert_eq!(snap.error, "");
    let parts: Vec<&str> = snap.devices.iter().map(|d| d.part.as_str()).collect();
    assert_eq!(parts, ["M1", "M2", "M3", "M4", "M5", "M6"]);
    assert!(snap.devices.iter().all(|d| d.mosfet && d.pieces == 1));
    assert!(snap.unjoined.is_empty());
    // The testbench's nets and the DUT's inner ones, its sources' currents.
    for net in ["out", "vdd", "xdut.tail", "xdut.x"] {
        assert!(snap.nets.iter().any(|n| n == net), "{net}");
    }
    let vdd = snap.sources.iter().position(|s| s == "vvdd").unwrap();
    assert!(snap.amps[vdd] < 0.0);
    // The tail's current, M5's, is the pair's.
    let id = |part: &str| snap.devices.iter().find(|d| d.part == part).unwrap().id;
    // Within what the gates leak.
    assert!(
        (id("M5") - id("M1") - id("M2")).abs() < 1e-4 * id("M5"),
        "{}",
        id("M5")
    );
    let noise = snap.noise.as_option().unwrap();
    let summed: f64 = noise.devices.iter().map(|d| d.power).sum();
    assert!((summed / noise.output - 1.0).abs() < 1e-6, "{summed}");
    assert!(noise.rest.abs() < 1e-6 * noise.output);
    // The largest share first.
    assert!(noise.devices.windows(2).all(|w| w[0].power >= w[1].power));
}

#[test]
fn a_devices_fingers_sum_their_currents_and_show_the_least_margin() {
    let listing = mosfets(&[
        ("m.xdut.x0.m0", 1e-5, 0.30, 0.10),
        ("m.xdut.x7.m0", 2e-5, 0.25, 0.12),
        ("m.xdut.x9.m0", 4e-5, 0.4, 0.1),
    ]);
    let files = outputs(&[
        ("0_op.raw", raw("Operating Point", &[("v(out)", 0.9)])),
        ("0_devices.show", listing.into_bytes()),
    ]);
    let fixture = compile::Fixture {
        annotated: vec![compile::Annotated {
            places: buffa::MessageField::some(compile::Places {
                places: ["X0", "X7"]
                    .iter()
                    .map(|card| compile::Place {
                        device: "M6".into(),
                        instance: card.to_string(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    let snap = snapshot(&files, 0, "xdut", &Join::extracted(&fixture)).unwrap();
    let [m6] = snap.devices.as_slice() else {
        panic!("{:?}", snap.devices)
    };
    assert_eq!((m6.part.as_str(), m6.pieces), ("M6", 2));
    assert!((m6.id - 3e-5).abs() < 1e-12);
    assert!((m6.gm - 2e-4).abs() < 1e-12);
    // Of the finger of least margin, 0.25 - 0.12.
    assert_eq!((m6.vds, m6.vdsat), (0.25, 0.12));
    assert!((m6.vds_spread - 0.05).abs() < 1e-12);
    // A card that no device is known of is said.
    assert_eq!(snap.unjoined, ["m.xdut.x9.m0"]);
}

#[test]
fn a_resistors_current_is_its_one_cards_and_unknown_of_several() {
    let listing = " B: Behavioral voltage source\n device b.xdut.xr1.brend b.xdut.xr1.brhrpoly_0p35 b.xdut.xr2.brend\n i 1e-6 1e-6 2e-6\n v 0.1 0.2 0.3\n\n";
    let files = outputs(&[
        ("0_op.raw", raw("Operating Point", &[("v(out)", 0.9)])),
        ("0_devices.show", listing.as_bytes().to_vec()),
    ]);
    let before = snapshot(&files, 0, "xdut", &sky130(&["R1"])).unwrap();
    assert_eq!(before.devices[0].id, 1e-6);
    assert!(!before.devices[0].no_current && !before.devices[0].mosfet);
    let fixture = compile::Fixture {
        annotated: vec![compile::Annotated {
            units: buffa::MessageField::some(compile::Units {
                units: ["XR1", "XR2"]
                    .iter()
                    .map(|card| compile::Unit {
                        instance: card.to_string(),
                        device: "R1".into(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    let after = snapshot(&files, 0, "xdut", &Join::extracted(&fixture)).unwrap();
    assert!(after.devices[0].no_current);
}

#[test]
fn a_switchs_current_is_the_fixtures_by_its_behavioural_sources_name() {
    // The listing as the pinned ngspice writes it of a fixture's switch S1
    // and of a PDK resistor's behavioural source inside the DUT, which is
    // no switch.
    let listing = " ASRC: Arbitrary Source \n     device bs1 b.xdut.xr1.brend\n          i  3.1622776600271391e-08 1e-6\n          v                     1 0.1\n\n Vsource: Independent voltage source\n     device va\n          i -3.1622776600272212e-08\n\n";
    let files = outputs(&[
        (
            "0_op.raw",
            raw(
                "Operating Point",
                &[("v(a)", 1.0), ("i(va)", -3.162277660027221e-08)],
            ),
        ),
        ("0_devices.show", listing.as_bytes().to_vec()),
    ]);
    let snap = snapshot(&files, 0, "xdut", &sky130(&["R1"])).unwrap();
    assert_eq!(snap.error, "");
    assert_eq!(snap.sources, ["va", "bs1"]);
    assert_eq!(snap.amps, [-3.162277660027221e-08, 3.162277660027139e-08]);
    // The resistor's piece is its device's, not the fixture's.
    assert_eq!(snap.devices.len(), 1);
    assert_eq!(snap.devices[0].part, "R1");
    let listed = |name: &str, kind: &str| Device {
        name: name.into(),
        kind: kind.into(),
        model: None,
        values: vec![("i".into(), Some(2.0)), ("v".into(), Some(1.0))],
    };
    assert_eq!(switch_current(&listed("bs1", "ASRC")), Some(2.0));
    assert_eq!(switch_current(&listed("b.xdut.xr1.brend", "ASRC")), None);
    assert_eq!(switch_current(&listed("e1", "VCVS")), None);
    assert_eq!(switch_current(&listed("gs1#control", "VCCS")), None);
}

#[test]
fn a_switchs_control_is_none_of_the_fixtures_nets_or_currents() {
    // A deck whose every pin is its ground saves no vector of its own, so
    // that ngspice saves all of them: a switch's control's node among them,
    // as the pinned ngspice names it, which no net of the fixture is; and
    // the listing lists its control's source, which no source of the
    // fixture is.
    let listing = " ASRC: Arbitrary Source \n     device bs1\n          i 0\n          v 0\n\n VCCS: Voltage controlled current source\n     device gs1#control\n          i 0\n          v -0\n\n";
    let files = outputs(&[
        (
            "0_op.raw",
            raw(
                "Operating Point",
                &[("v(s1#control)", 0.0), ("v(out)", 0.5), ("i(vvdd)", -1e-3)],
            ),
        ),
        ("0_devices.show", listing.as_bytes().to_vec()),
    ]);
    let snap = snapshot(&files, 0, "xdut", &sky130(&[])).unwrap();
    assert_eq!(snap.error, "");
    assert_eq!(snap.nets, ["out"]);
    assert_eq!(snap.sources, ["vvdd", "bs1"]);
    assert_eq!(snap.amps, [-1e-3, 0.0]);
}

#[test]
fn ngspices_twin_of_a_plots_one_vector_is_no_net() {
    // ngspice's `write <file> all` of a plot of one vector writes it again as
    // `v(all)`: a deck whose every pin is its ground saves a switch's
    // control's node alone, and a deck of one net its net alone. A net named
    // `all` beside others is the fixture's.
    let listing = " ASRC: Arbitrary Source \n     device bs1\n          i 0\n          v 0\n\n";
    for (vectors, nets) in [
        (vec![("v(s1#control)", 0.0), ("v(all)", 0.0)], vec![]),
        (vec![("v(out)", 0.5), ("v(all)", 0.5)], vec!["out"]),
        (
            vec![("v(all)", 0.2), ("v(out)", 0.5), ("i(vvdd)", -1e-3)],
            vec!["all", "out"],
        ),
    ] {
        let files = outputs(&[
            ("0_op.raw", raw("Operating Point", &vectors)),
            ("0_devices.show", listing.as_bytes().to_vec()),
        ]);
        let snap = snapshot(&files, 0, "xdut", &sky130(&[])).unwrap();
        assert_eq!(snap.error, "", "{vectors:?}");
        assert_eq!(snap.nets, nets, "{vectors:?}");
    }
}

#[test]
fn a_failed_solve_and_a_session_of_no_capture_are_told_apart() {
    let failed = outputs(&[
        (
            "0_op.raw",
            raw("Operating Point", &[(op_point::NO_OPERATING_POINT, 1.0)]),
        ),
        ("0_devices.show", b"no operating point\n".to_vec()),
    ]);
    let snap = snapshot(&failed, 0, "xdut", &Join::default()).unwrap();
    assert_eq!(snap.error, "no operating point");
    assert!(snap.nets.is_empty());
    let none = outputs(&[("0_0.raw", b"an analysis".to_vec())]);
    assert_eq!(snapshot(&none, 0, "xdut", &Join::default()), None);
    // Another seed's.
    assert_eq!(snapshot(&failed, 1, "xdut", &Join::default()), None);
}

#[test]
fn a_listing_that_says_no_operating_point_is_read_before_the_plot() {
    // Whatever the plot's file, a corrupt one, one of no bytes or one that
    // can't be opened, a session whose listing marks its capture's solve
    // failed shows that mark: the plot isn't opened.
    for (plot, closed) in [
        (b"not a plot".to_vec(), false),
        (Vec::new(), false),
        (OP.to_vec(), true),
    ] {
        let files = outputs(&[
            ("0_op.raw", plot),
            ("0_devices.show", b"no operating point\n".to_vec()),
        ]);
        let path = files.directory().join("0_op.arrow");
        if closed {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000))
                .expect("closed");
        }
        let snap = snapshot(&files, 0, "xdut", &Join::default()).unwrap();
        assert_eq!(snap.error, "no operating point");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).expect("opened");
    }
    // Without the mark, a file of no bytes holds no plot, as a raw file of
    // none, and a corrupt one is the reader's refusal.
    let empty = outputs(&[("0_op.raw", Vec::new())]);
    assert_eq!(
        snapshot(&empty, 0, "xdut", &Join::default()).unwrap().error,
        "0_op.raw: 0 plots, where an operating point is one"
    );
    let corrupt = outputs(&[("0_op.raw", b"not a plot".to_vec())]);
    let error = snapshot(&corrupt, 0, "xdut", &Join::default())
        .unwrap()
        .error;
    assert!(
        error.starts_with("0_op.raw: 0_op.raw of d doesn't read as a plot: "),
        "{error}"
    );
    // A noise analysis's totals of no bytes, likewise.
    let files = outputs(&[
        ("0_op.raw", OP.to_vec()),
        ("0_devices.show", SHOW.to_vec()),
        ("0_0_noise.raw", Vec::new()),
    ]);
    let join = sky130(&["M1", "M2", "M3", "M4", "M5", "M6"]);
    assert_eq!(
        snapshot(&files, 0, "xdut", &join).unwrap().error,
        "the noise totals: 0 plots, where the totals are one"
    );
}

#[test]
fn the_pages_data_writes_each_snapshot_once_and_each_calls_index() {
    let files = outputs(&[
        ("0_op.raw", OP.to_vec()),
        ("0_devices.show", SHOW.to_vec()),
        ("0_0_noise.raw", NOISE.to_vec()),
    ]);
    let join = sky130(&["M1", "M2", "M3", "M4", "M5", "M6"]);
    let points = proto::OperatingPoints {
        snapshots: vec![
            snapshot(&files, 0, "xdut", &join).unwrap(),
            proto::Snapshot {
                error: "no operating point".into(),
                ..Default::default()
            },
        ],
        calls: vec![proto::CallSnapshot {
            test: "noise".into(),
            condition: 2,
            measure: "n".into(),
            snapshot: 0,
            noise: 0,
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut out = String::new();
    json(&points, &mut out);
    // The names once, each snapshot's values in their order.
    assert!(out.starts_with(",\"op\":{\"k\":[\"ibias\","), "{out}");
    assert!(out.contains("\"xdut.tail\""), "{out}");
    assert!(
        out.contains("\"p\":[\"M1\",\"M2\",\"M3\",\"M4\",\"M5\",\"M6\"]"),
        "{out}"
    );
    assert!(out.contains("\"d\":[[1,1,"), "{out}");
    // The noise's devices by their index in "p", M1 the largest.
    assert!(out.contains("\"z\":["), "{out}");
    assert!(out.contains(",[[0,"), "{out}");
    assert!(out.contains("{\"e\":\"no operating point\"}"), "{out}");
    assert!(
        out.ends_with("\"c\":{\"noise/2/n\":[0,0,\"\",\"\"]},\"note\":\"\"}"),
        "{out}"
    );
    // Five significant digits.
    assert_eq!(short(1.234_567_8), "1.2346");
    assert_eq!(short(-2.705_123e-5), "-2.7051e-5");
    assert_eq!(short(0.5), "0.5");
    assert_eq!(short(1e-6), "1e-6");
    assert_eq!(short(f64::NAN), "null");
}

#[test]
fn a_finger_listed_turned_round_counts_as_it_conducts() {
    assert_eq!(as_conducting(0.5, -0.2), (0.7, 0.2));
    assert_eq!(as_conducting(0.5, 0.2), (0.5, 0.2));
    // Of a device whose every other finger is listed turned round, the
    // margins and the spread are of the fingers as they conduct.
    let listing = mosfets(&[
        ("m.xdut.xm1.m0", 1e-5, 0.3, 0.1),
        ("m.xdut.xm1.m1", 1e-5, -0.3, 0.1),
    ]);
    let files = outputs(&[
        ("0_op.raw", raw("Operating Point", &[("v(out)", 0.9)])),
        ("0_devices.show", listing.into_bytes()),
    ]);
    let snap = snapshot(&files, 0, "xdut", &sky130(&["M1"])).unwrap();
    let m1 = &snap.devices[0];
    assert_eq!((m1.pieces, m1.vds), (2, 0.3));
    assert!(m1.vds_spread.abs() < 1e-12);
}

/// A view of one test, `t`, whose line `t/l` measures `m`, at two
/// conditions, its worst the second; and its check's results, the call at
/// that condition kept `snapshots[0]`, its noise `noise`.
fn summarized(snapshots: Vec<proto::Snapshot>, noise: i32) -> Option<String> {
    let view = proto::BenchView {
        tests: vec![proto::Test {
            name: "t".into(),
            conditions: buffa::MessageField::some(proto::Conditions {
                conditions: vec![at("tt", 27.0), at("ss", 125.0)],
                ..Default::default()
            }),
            expectations: vec![proto::Expectation {
                label: "l".into(),
                measures: vec!["m".into()],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let line = proto::Line {
        test: "t".into(),
        label: "l".into(),
        expectation: "l".into(),
        worst: 1,
        cells: vec![
            proto::Cell {
                condition: 0,
                ..Default::default()
            },
            proto::Cell {
                condition: 1,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let results = proto::Results {
        operating_points: buffa::MessageField::some(proto::OperatingPoints {
            snapshots,
            calls: vec![proto::CallSnapshot {
                test: "t".into(),
                condition: 1,
                measure: "m".into(),
                snapshot: 0,
                noise,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    summary_line(&view, &results, &line)
}

/// A test's condition at `corner` and `temperature`, of the nominal supply.
fn at(corner: &str, temperature: f64) -> proto::Condition {
    proto::Condition {
        corner: corner.into(),
        temperature_c: temperature,
        supply_scale: 1.0,
        ..Default::default()
    }
}

fn mosfet(part: &str, vds: f64, vdsat: f64) -> proto::DevicePoint {
    proto::DevicePoint {
        part: part.into(),
        mosfet: true,
        vds,
        vdsat,
        ..Default::default()
    }
}

#[test]
fn the_summary_names_the_mosfets_closest_to_leaving_saturation_in_words() {
    // Least margin first, three of four, past saturation in words and in
    // saturation signed; a resistor isn't named.
    let snap = proto::Snapshot {
        devices: vec![
            mosfet("M1", 0.5, 0.2),
            mosfet("M2", 0.1, 0.15),
            proto::DevicePoint {
                part: "R1".into(),
                ..Default::default()
            },
            mosfet("M3", 0.3, 0.29),
            mosfet("M4", 0.9, 0.1),
        ],
        ..Default::default()
    };
    assert_eq!(
        summarized(vec![snap], -1).as_deref(),
        Some(
            "at ss, 125 °C, of the call of m: closest to leaving saturation M2 50 mV past saturation, M3 +10 mV, M1 +300 mV"
        )
    );
}

#[test]
fn the_summary_names_the_largest_noise_shares_where_the_call_kept_them() {
    let snap = proto::Snapshot {
        devices: vec![mosfet("M1", 0.5, 0.2)],
        noise: buffa::MessageField::some(proto::NoiseShares {
            output: 4.0,
            devices: vec![
                proto::NoiseShare {
                    part: "M5".into(),
                    power: 2.0,
                    ..Default::default()
                },
                proto::NoiseShare {
                    part: "M1".into(),
                    power: 1.0,
                    ..Default::default()
                },
                proto::NoiseShare {
                    part: "M2".into(),
                    power: 0.5,
                    ..Default::default()
                },
                proto::NoiseShare {
                    part: "M3".into(),
                    power: 0.25,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        ..Default::default()
    };
    assert_eq!(
        summarized(vec![snap], 0).as_deref(),
        Some("at ss, 125 °C, of the call of m: largest noise shares M5 50.0%, M1 25.0%, M2 12.5%")
    );
}

#[test]
fn the_summary_says_a_failed_solve_and_nothing_where_no_mosfet_or_point_is() {
    let failed = proto::Snapshot {
        error: "no operating point".into(),
        ..Default::default()
    };
    assert_eq!(
        summarized(vec![failed], -1).as_deref(),
        Some("at ss, 125 °C, of the call of m: no operating point")
    );
    let passive = proto::Snapshot {
        devices: vec![proto::DevicePoint {
            part: "R1".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(summarized(vec![passive], -1), None);
    // A call whose snapshot the check doesn't hold.
    assert_eq!(summarized(vec![], -1), None);
}

#[test]
fn a_snapshots_size_counts_its_numbers_and_its_noise_shares() {
    let snap = proto::Snapshot {
        nets: vec!["out".into(), "xdut.tail".into()],
        sources: vec!["vvdd".into()],
        devices: vec![mosfet("M1", 0.5, 0.2)],
        ..Default::default()
    };
    // 3 values and 9 of a device, 9 bytes each, and the snapshot's own 24.
    assert_eq!(size(&snap), 12 * 9 + 24);
    let noisy = proto::Snapshot {
        noise: buffa::MessageField::some(proto::NoiseShares {
            devices: vec![proto::NoiseShare::default(); 2],
            ..Default::default()
        }),
        ..snap
    };
    assert_eq!(size(&noisy), 12 * 9 + 30 + 2 * 30 + 24);
}

#[test]
fn the_summary_prefers_a_measures_solved_snapshot_and_names_its_call() {
    // Two measures at the worst condition: the first's solve failed.
    let view = proto::BenchView {
        tests: vec![proto::Test {
            name: "t".into(),
            conditions: buffa::MessageField::some(proto::Conditions {
                conditions: vec![at("ss", -40.0)],
                ..Default::default()
            }),
            expectations: vec![proto::Expectation {
                label: "l".into(),
                measures: vec!["offset".into(), "nominal_offset".into()],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let line = proto::Line {
        test: "t".into(),
        label: "l".into(),
        expectation: "l".into(),
        worst: 0,
        cells: vec![proto::Cell::default()],
        ..Default::default()
    };
    let call = |measure: &str, snapshot: i32| proto::CallSnapshot {
        test: "t".into(),
        condition: 0,
        measure: measure.into(),
        snapshot,
        noise: -1,
        ..Default::default()
    };
    let results = proto::Results {
        operating_points: buffa::MessageField::some(proto::OperatingPoints {
            snapshots: vec![
                proto::Snapshot {
                    error: "no operating point".into(),
                    ..Default::default()
                },
                proto::Snapshot {
                    devices: vec![mosfet("M1", 0.5, 0.2)],
                    ..Default::default()
                },
            ],
            calls: vec![call("offset", 0), call("nominal_offset", 1)],
            ..Default::default()
        }),
        ..Default::default()
    };
    // It names the call's own condition, in full as its record holds it,
    // and that the line has another call there.
    let mut results = results;
    let points = results.operating_points.as_option_mut().expect("points");
    points.calls[1].ran = "tt, 27 °C".into();
    assert_eq!(
        summary_line(&view, &results, &line).as_deref(),
        Some(
            "at tt, 27 °C, of the call of nominal_offset, one of 2 calls: closest to leaving saturation M1 +300 mV"
        )
    );
}

/// The first round's compile inputs of `calls`, each by its id at its
/// condition, as the runner's plan writes them (plan.rs, `call`).
fn first_round(calls: Vec<(&str, compile::Condition)>) -> protocol::CompileInputs {
    protocol::CompileInputs {
        calls: calls
            .into_iter()
            .map(|(id, condition)| protocol::CompileCall {
                id: id.into(),
                condition: buffa::MessageField::some(condition),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn quantity(value: f64, unit: &str) -> quantity_rust_proto::ledare::Quantity {
    quantity_rust_proto::ledare::Quantity {
        value: Some(value),
        unit: Some(unit.into()),
        ..Default::default()
    }
}

/// A condition as a call's request records it (the runner's
/// `Condition::proto`).
fn recorded(corner: &str, passive: &str, temperature: f64, supply: f64) -> compile::Condition {
    compile::Condition {
        corner: corner.into(),
        passive_corner: passive.into(),
        temperature: buffa::MessageField::some(quantity(temperature, "degC")),
        supply_scale: buffa::MessageField::some(quantity(supply, "1")),
        supply_class: "core".into(),
        ..Default::default()
    }
}

#[test]
fn a_calls_condition_is_the_one_its_own_request_ran_at_in_full() {
    // A measurement that sets its temperature alone, 125 °C, of a test at
    // ss with fast passives and 1.1x supply: its request holds the whole
    // condition that it ran at; the typical passive corner goes unsaid, as
    // in a condition's name. A call that no request records has none.
    let mut own = recorded("ss", "ff", 125.0, 1.1);
    own.swept.push(compile::Swept {
        name: "iin".into(),
        quantity: buffa::MessageField::some(quantity(5e-6, "A")),
        ..Default::default()
    });
    let pool = Pool {
        plan: buffa::Message::encode_to_vec(&Preparation::default()),
        results: Vec::new(),
        compile_inputs: vec![
            first_round(vec![
                ("t/1/m/0", own),
                ("t/1/m/1", recorded("ff", "tt", 27.0, 1.0)),
            ]),
            first_round(vec![("t/2/n/0", recorded("ff", "tt", -40.0, 1.0))]),
        ],
    };
    let call = |condition: u32, measure: &str| Call {
        test: "t".into(),
        condition,
        measure: measure.into(),
        index: condition,
    };
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let points = unsafe {
        read(
            &pool,
            &[call(1, "m"), call(2, "n"), call(0, "m")],
            &BTreeSet::new(),
            usize::MAX,
            &Devices::Schematic {
                cards: Vec::new(),
                nets: Vec::new(),
                modules: (String::new(), BTreeMap::new()),
            },
            &|_| None,
        )
    };
    let ran = |condition: u32| {
        points
            .calls
            .iter()
            .find(|c| c.condition == condition)
            .map(|c| c.ran.clone())
    };
    assert_eq!(
        ran(1).as_deref(),
        Some("ss, passives ff, 125 °C, 1.1x supply, iin 5 uA")
    );
    assert_eq!(ran(2).as_deref(), Some("ff, -40 °C"));
    assert_eq!(ran(0).as_deref(), Some(""));
    // The page writes it as a condition's name: a true minus sign, µ.
    let mut out = String::new();
    json(&points, &mut out);
    assert!(
        out.contains(
            "\"t/2/n\":[-1,-1,\"the pool's plan has no such call\",\"ff, \u{2212}40 °C\"]"
        ),
        "{out}"
    );
}

#[test]
fn a_native_devices_card_is_the_netlisters_and_joins_its_device() {
    // A GF180MCU primitive diode, `D1`, is the netlister's `dD1`; a SKY130
    // one, a subcircuit, `xD1`; the join takes the card that it is given.
    let join = Join::schematic([("dd1", "D1"), ("xm1", "M1"), ("r1", "R1")], ["out"]);
    assert_eq!(join.part_of("d.xdut.dd1", "xdut"), Some(Ok(("D1", true))));
    assert_eq!(
        join.part_of("m.xdut.xm1.msky130_fd_pr__nfet_01v8", "xdut"),
        Some(Ok(("M1", true)))
    );
    // Not a guess of another form of the name.
    assert_eq!(join.part_of("d.xdut.d1", "xdut"), Some(Err(())));
    assert_eq!(join.part_of("d.xdut.xd1", "xdut"), Some(Err(())));
}

#[test]
fn a_dotted_net_of_the_block_is_kept_and_a_childs_net_is_not() {
    let plot = raw(
        "Operating Point",
        &[
            ("v(out)", 0.9),
            ("v(xdut.m1.d)", 0.4),
            ("v(xdut.tail)", 0.3),
            ("v(xdut.xc.n)", 0.2),
        ],
    );
    let listing = " B: Behavioral voltage source\n device b.xdut.xr1.brend\n i 1e-6\n v 0.1\n\n";
    let files = outputs(&[
        ("0_op.raw", plot),
        ("0_devices.show", listing.as_bytes().to_vec()),
    ]);
    let join = Join::schematic([("xm1", "M1")], ["M1.d", "tail", "OUT"]);
    let found = snapshot(&files, 0, "xdut", &join).expect("a snapshot");
    assert_eq!(found.nets, ["out", "xdut.m1.d", "xdut.tail"]);
}

/// The cards of `halves`, whose `X1` is an instance of `pair`, two
/// resistors and their own net `mid` (ledare/sim/capture_test.py, "an
/// extracted module keeps its schematic's nets").
fn halves_modules() -> BTreeMap<String, ModuleCards> {
    let pair = ModuleCards {
        instances: BTreeMap::new(),
        devices: [("r1", "R1"), ("r2", "R2")]
            .map(|(c, d)| (c.to_string(), d.to_string()))
            .into(),
        nets: ["a", "mid", "y"].map(String::from).into(),
    };
    let halves = ModuleCards {
        instances: [("xx1".to_string(), ("X1".to_string(), "pair".to_string()))].into(),
        devices: BTreeMap::new(),
        nets: ["a", "y"].map(String::from).into(),
    };
    [("halves".to_string(), halves), ("pair".to_string(), pair)].into()
}

#[test]
fn after_layout_a_net_inside_an_instance_is_kept_by_its_path_as_the_capture_names_it() {
    let join =
        Join::extracted(&compile::Fixture::default()).with_modules("halves", halves_modules());
    let dut = "xdut";
    // The capture's node of X1's own net, the extraction's `XX1.mid`, by
    // the instance's path; a piece of wire between nets, never.
    assert_eq!(join.nested_net("xx1.mid", dut), Some("xdut.x1/mid".into()));
    assert_eq!(join.nested_net("xx1.mid.n0", dut), None);
    let found = snapshot(
        &outputs(&[
            (
                "0_op.raw",
                raw(
                    "Operating Point",
                    &[
                        ("v(in)", 1.0),
                        ("v(out)", 1.0 / 3.0),
                        ("v(xdut.xx1.mid)", 2.0 / 3.0),
                    ],
                ),
            ),
            ("0_devices.show", Vec::new()),
        ]),
        0,
        dut,
        &join,
    )
    .unwrap();
    assert_eq!(found.nets, ["in", "out", "xdut.x1/mid"]);
    assert!((found.volts[2] - 2.0 / 3.0).abs() < 1e-12);
}

/// A capture's noise totals of the buffer's devices inside its instances,
/// by their listed paths, and of a load outside it (testdata,
/// BUILD.bazel), beside the crate's sources as the build copies them.
const BUFFER_NOISE: &[u8] = include_bytes!("testdata/buffer_noise_0_0_noise.raw");

#[test]
fn inside_an_instance_its_devices_noise_shares_by_their_paths() {
    let join = Join::schematic(
        [("xx1", "X1"), ("xx2", "X2")],
        ["a", "mid", "y", "vdd", "vss"],
    )
    .with_modules("buffer", buffer_modules());
    let totals = op_point::noise_totals(Some(&session_testing::plot(BUFFER_NOISE))).unwrap();
    let shares = noise_shares(&totals, "xdut", &join);
    let power = |part: &str| {
        shares
            .devices
            .iter()
            .find(|d| d.part == part)
            .map(|d| (d.power, d.thermal, d.flicker))
    };
    let close = |a: f64, b: f64| (a - b).abs() < 1e-15;
    // The block's own: each instance its devices' sum, as before.
    let (x1, _, _) = power("X1").unwrap();
    assert!(close(x1, 3.6e-9 + 1.6e-9), "{x1}");
    assert!(close(power("X2").unwrap().0, 0.9e-9));
    // Inside each instance, each device by its path, with its parts.
    let (mn, thermal, flicker) = power("X1/MN").unwrap();
    assert!(close(mn, 3.6e-9) && close(thermal, 2.5e-9) && close(flicker, 0.9e-9));
    assert!(close(power("X1/MP").unwrap().0, 1.6e-9));
    assert!(close(power("X2/MN").unwrap().0, 0.9e-9));
    // The rest, "wiring and other", the block's: of the total less its own
    // instances' shares, which count their devices once; the load's among
    // it, outside the block.
    assert!(close(shares.output, 1e-8));
    assert!(
        close(shares.rest, 1e-8 - 5.2e-9 - 0.9e-9),
        "{}",
        shares.rest
    );
    assert!(power("RL").is_none());
}
