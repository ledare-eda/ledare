// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The shortfalls that a sweep counts of each check's report, as the
//! target's `known_violations` keys them, as signoff/shortfalls.py's tests
//! held them, and the mode's files.

use std::ffi::OsString;

use buffa::DecodeOptions;
use diode_bias_report_rust_proto::ledare::DiodeFinding;
use electromigration_report_rust_proto::ledare::{LayerCurrent, NetCurrent, WireCurrent};
use high_voltage_wells_report_rust_proto::ledare::WellFinding;
use hot_carriers_report_rust_proto::ledare::{HotCarrierDevice, HotCarrierFinding};
use poly_currents_report_rust_proto::ledare::PolyNet;
use resistor_currents_report_rust_proto::ledare::ResistorCurrentFinding;
use voltages_report_rust_proto::ledare::{TimePast, VoltageCause, VoltageFinding};

use shortfalls_rust_proto::ledare::BlockTransientFigure;

use super::*;

/// An item at `volts` against `limit` over an activity's period, which each
/// of `nodes`, a node, how far beyond its rail and its voltage, may put
/// there: a forward bias a PMOS's, as a node kicked above vdd puts it there,
/// and any other quantity an NMOS's.
fn kicked(item: &str, volts: f64, limit: f64, nodes: &[(&str, f64, f64)]) -> VoltageFinding {
    let (device, quantity) = item.split_once(": ").unwrap();
    VoltageFinding {
        item: item.into(),
        device: device.into(),
        kind: if quantity.starts_with("forward") {
            "pmos"
        } else {
            "nmos"
        }
        .into(),
        quantity: quantity.into(),
        volts,
        limit_v: limit,
        ratio: volts / limit,
        over: volts > limit,
        state: "cycling".into(),
        condition: "ss, 90 °C, vdd 1.949 V".into(),
        time_s: Some(0.25e-9),
        causes: nodes
            .iter()
            .map(|&(node, beyond_v, volts)| VoltageCause {
                node: node.into(),
                beyond_v,
                volts,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// The block's own figures, by class, of `(class, peak, duty, why)`.
fn figures(given: &[(&str, f64, f64, &str)]) -> Dict<voltages_reading::TransientFigure> {
    let mut found = Dict::new();
    for &(class, peak, duty, why) in given {
        found.set(
            class,
            voltages_reading::TransientFigure {
                peak,
                duty,
                why: why.to_string(),
            },
        );
    }
    found
}

/// No figures, which the checks but the voltages never ask for.
fn none() -> Result<Dict<voltages_reading::TransientFigure>, Raised> {
    Ok(Dict::new())
}

/// Five items over their figures are four entries: `y`'s overshoot, which
/// puts two there, one of them with `x`, as far, a PMOS's forward bias by
/// `y`, `z`'s overshoot, and an item that no node puts there, by its item;
/// an item within its figure is none.
#[test]
fn the_voltages_by_the_node_and_the_cause_as_the_target_lists_them() {
    let report = VoltagesReport {
        cell: "block".into(),
        pdk: "sky130A".into(),
        supply_v: 1.9494,
        transients: vec![
            kicked("M1: V_GS", 2.2, 1.95, &[("y", 0.25, 2.199)]),
            kicked(
                "M1: V_GD",
                2.1,
                1.95,
                &[("x", 0.15, 2.099), ("y", 0.151, 2.099)],
            ),
            kicked("M2: V_DS", 2.0, 1.95, &[("z", 0.3, -0.3)]),
            kicked("M3: forward V_DB", 0.15, 0.1, &[("y", 0.2, 2.149)]),
            kicked("M4: V_GS", 1.0, 1.95, &[]),
            kicked("M5: V_DS", 2.05, 1.95, &[]),
        ],
        ..Default::default()
    };
    assert_eq!(
        voltages(&report, &Dict::new()).unwrap(),
        [
            "y: PMOS forward bias",
            "y: overshoot",
            "z: overshoot",
            "M5: V_DS"
        ]
    );
}

/// An item infinitely over its figure, which no node's entry accepts, and a
/// class's supply over its figure, which no node puts there, each by its
/// item.
#[test]
fn an_item_that_no_entry_accepts_by_its_item() {
    let mut infinite = kicked("M1: forward V_DB", 0.2, 0.1, &[("y", 0.2, 2.2)]);
    infinite.ratio = f64::INFINITY;
    infinite.over = true;
    let report = VoltagesReport {
        cell: "block".into(),
        pdk: "sky130A".into(),
        supply_v: 1.98,
        supplies: vec![VoltageFinding {
            item: "core: supply".into(),
            quantity: "supply".into(),
            volts: 1.98,
            limit_v: 1.95,
            ratio: 1.98 / 1.95,
            over: true,
            ..Default::default()
        }],
        transients: vec![infinite],
        ..Default::default()
    };
    assert_eq!(
        voltages(&report, &Dict::new()).unwrap(),
        ["M1: forward V_DB", "core: supply"]
    );
}

/// An item that the block's own figure for its class's transients on the
/// holds and that meets it counts no entry, as the voltage test needs none
/// for it; a forward bias, which no such figure holds, still counts; a
/// figure of another class holds nothing; and the report is the check's,
/// the figure applied to a copy.
#[test]
fn the_voltages_are_held_to_the_block_s_own_figure_for_its_transients() {
    let mut report = VoltagesReport {
        cell: "block".into(),
        pdk: "sky130A".into(),
        supply_v: 1.9494,
        transients: vec![
            kicked("M1: V_GS", 2.1, 1.95, &[("y", 0.15, 2.099)]),
            kicked("M3: forward V_DB", 0.15, 0.1, &[("y", 0.2, 2.149)]),
        ],
        ..Default::default()
    };
    for finding in &mut report.transients {
        finding.device_class = "core".into();
        finding.beyond_v = finding.volts - 0.004;
        *finding.past.get_or_insert_default() = TimePast {
            fraction: 0.03,
            seconds: 6e-11,
            ..Default::default()
        };
    }
    let both = ["y: PMOS forward bias", "y: overshoot"];
    assert_eq!(voltages(&report, &Dict::new()).unwrap(), both);
    assert_eq!(
        voltages(&report, &figures(&[("core", 1.1, 0.05, "a test's")])).unwrap(),
        ["y: PMOS forward bias"]
    );
    assert_eq!(
        voltages(&report, &figures(&[("io", 1.1, 0.05, "a test's")])).unwrap(),
        both
    );
    assert!(report.transients[0].over);
    assert!(report.transients[0].transient_figure.as_option().is_none());
}

#[test]
fn no_voltage_within_the_figures_counts() {
    let report = VoltagesReport {
        supply_v: 1.8,
        transients: vec![kicked("M4: V_GS", 1.0, 1.95, &[])],
        ..Default::default()
    };
    assert!(voltages(&report, &Dict::new()).unwrap().is_empty());
}

/// Each other check's shortfalls, by its report's items: a net's layers
/// over their limits; a resistor over its figure at a DC state, not its
/// peaks over the activities, which the check leaves unchecked, of both
/// keys; a net whose wells the marker doesn't cover; a net whose poly is
/// over its figure, of both keys; each MOSFET's finding over its figure,
/// a device and a finding; a diode over its junction's figure.
#[test]
fn each_check_s_shortfalls_are_its_items_over_their_figures() {
    let layer = |layer: &str, over: bool| LayerCurrent {
        layer: layer.into(),
        over: if over {
            vec![WireCurrent::default()]
        } else {
            Vec::new()
        },
        ..Default::default()
    };
    let electromigration = ElectromigrationReport {
        nets: vec![
            NetCurrent {
                net: "vdd".into(),
                layers: vec![layer("m3", true), layer("m2", false), layer("via", true)],
                ..Default::default()
            },
            NetCurrent {
                net: "out".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    assert_eq!(
        keys("electromigration", &electromigration.encode_to_vec(), &none).unwrap(),
        ["vdd: m3", "vdd: via"]
    );
    let resistor = |item: &str, over: bool| ResistorCurrentFinding {
        item: item.into(),
        over,
        ..Default::default()
    };
    let resistors = ResistorCurrentsReport {
        resistors: vec![resistor("R1", true), resistor("R2", false)],
        transients: vec![resistor("R2", true)],
        ..Default::default()
    }
    .encode_to_vec();
    for check in ["resistor_currents", "preferred_resistor_currents"] {
        assert_eq!(keys(check, &resistors, &none).unwrap(), ["R1"]);
    }
    let well = |item: &str, high: bool, falls_short: bool| WellFinding {
        item: item.into(),
        high,
        falls_short,
        ..Default::default()
    };
    let wells = HighVoltageWellsReport {
        wells: vec![
            well("vdd", true, true),
            well("vhv", true, false),
            well("vss", false, false),
        ],
        ..Default::default()
    };
    assert_eq!(
        keys("high_voltage_wells", &wells.encode_to_vec(), &none).unwrap(),
        ["vdd"]
    );
    let net = |item: &str, over: bool| PolyNet {
        item: item.into(),
        over,
        ..Default::default()
    };
    let poly = PolyCurrentsReport {
        nets: vec![net("vdd", true), net("vss", false)],
        ..Default::default()
    }
    .encode_to_vec();
    for check in ["poly_currents", "narrow_poly"] {
        assert_eq!(keys(check, &poly, &none).unwrap(), ["vdd"]);
    }
    let finding = |item: &str, over: bool| {
        buffa::MessageField::some(HotCarrierFinding {
            item: item.into(),
            over,
            ..Default::default()
        })
    };
    let hot = HotCarriersReport {
        devices: vec![
            HotCarrierDevice {
                drain: finding("M1: V_DS", true),
                bidirectional: finding("M1: bidirectional", true),
                aging_critical: finding("M1: aging-critical", false),
                ..Default::default()
            },
            // A device of no drain's finding: its drain's none over.
            HotCarrierDevice {
                bidirectional: finding("M2: bidirectional", false),
                aging_critical: finding("M2: aging-critical", true),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    assert_eq!(
        keys("hot_carriers", &hot.encode_to_vec(), &none).unwrap(),
        ["M1: V_DS", "M1: bidirectional", "M2: aging-critical"]
    );
    let diode = |item: &str, over: bool| DiodeFinding {
        item: item.into(),
        over,
        ..Default::default()
    };
    let diodes = DiodeBiasReport {
        findings: vec![diode("X1/D1", true), diode("X1/D2", false)],
        ..Default::default()
    };
    assert_eq!(
        keys("diode_bias", &diodes.encode_to_vec(), &none).unwrap(),
        ["X1/D1"]
    );
}

/// A report read as Python's protobuf reads it: a field of another wire
/// type than its own unknown, bytes that aren't one protobuf's DecodeError;
/// and a check that isn't one refused.
#[test]
fn a_report_is_read_by_its_known_fields() {
    let mut bytes = PolyCurrentsReport {
        nets: vec![PolyNet {
            item: "vdd".into(),
            over: true,
            ..Default::default()
        }],
        ..Default::default()
    }
    .encode_to_vec();
    // A varint under the nets' number, which Python's protobuf leaves
    // unknown.
    let number = bytes[0] >> 3;
    bytes.extend([number << 3, 1]);
    assert_eq!(keys("poly_currents", &bytes, &none).unwrap(), ["vdd"]);
    assert_eq!(
        keys("diode_bias", b"\x0a\x05", &none).unwrap_err(),
        Raised::new(
            "google.protobuf.message.DecodeError",
            "Error parsing message with type 'ledare.DiodeBiasReport'"
        )
    );
    assert_eq!(keys("lvs", b"", &none).unwrap_err().class, "ValueError");
}

/// The voltages' figures of the file that `--figures` names, a
/// `BlockTransientFigures`, a UTF-8 reason of any size (including NUL),
/// non-UTF-8 wire bytes refused with DecodeError; none without it; its
/// OSError or DecodeError where it can't be read; and no other check's
/// count reading it, as the sweep's Python counted each apart.
#[test]
fn the_voltages_figures_are_those_of_their_file() {
    let mut report = VoltagesReport {
        pdk: "sky130A".into(),
        supply_v: 1.9494,
        transients: vec![kicked("M1: V_GS", 2.1, 1.95, &[("y", 0.15, 2.099)])],
        ..Default::default()
    };
    let finding = &mut report.transients[0];
    finding.device_class = "core".into();
    finding.beyond_v = finding.volts - 0.004;
    *finding.past.get_or_insert_default() = TimePast {
        fraction: 0.03,
        seconds: 6e-11,
        ..Default::default()
    };
    let root =
        std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, std::path::PathBuf::from);
    let at = root.join("counts_figures");
    let _ = std::fs::remove_dir_all(&at);
    std::fs::create_dir_all(&at).unwrap();
    std::fs::write(at.join("report.binpb"), report.encode_to_vec()).unwrap();
    let diodes = DiodeBiasReport {
        findings: vec![DiodeFinding {
            item: "X1/D1".into(),
            over: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    std::fs::write(at.join("diodes.binpb"), diodes.encode_to_vec()).unwrap();
    let mut why = "x".repeat(131_072);
    why.push('\0');
    std::fs::write(
        at.join("figures.binpb"),
        BlockTransientFigures {
            figures: vec![
                BlockTransientFigure {
                    device_class: "core".into(),
                    peak: 1.1,
                    duty: 0.05,
                    why,
                    ..Default::default()
                },
                // Another class's, which holds the report's item not.
                BlockTransientFigure {
                    device_class: "io".into(),
                    peak: 0.5,
                    duty: 0.0,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .unwrap();
    std::fs::write(at.join("corrupt.binpb"), b"\x0a\x05").unwrap();
    // Structurally valid BlockTransientFigures wire messages whose `string`
    // fields carry invalid UTF-8 (0xff in `device_class`, or a surrogate's
    // three-byte surrogatepass encoding in `why`).
    let figure_wire = |device_class: &[u8], why: &[u8]| -> Vec<u8> {
        let mut figure = Vec::new();
        // Field 1 (device_class): tag 0x0a.
        figure.push(0x0a);
        figure.push(u8::try_from(device_class.len()).unwrap());
        figure.extend_from_slice(device_class);
        // Field 2 (peak): tag 0x11, 64-bit IEEE-754 little-endian.
        figure.push(0x11);
        figure.extend_from_slice(&1.1_f64.to_le_bytes());
        // Field 3 (duty): tag 0x19, 64-bit IEEE-754 little-endian.
        figure.push(0x19);
        figure.extend_from_slice(&0.05_f64.to_le_bytes());
        // Field 4 (why): tag 0x22.
        figure.push(0x22);
        figure.push(u8::try_from(why.len()).unwrap());
        figure.extend_from_slice(why);
        // Outer field 1 (figures): tag 0x0a.
        let mut wire = vec![0x0a, u8::try_from(figure.len()).unwrap()];
        wire.extend_from_slice(&figure);
        wire
    };
    let valid_wire: BlockTransientFigures = DecodeOptions::new()
        .decode_from_slice(&figure_wire(b"core", b"ok"))
        .unwrap();
    assert_eq!(valid_wire.figures.len(), 1);
    assert_eq!(valid_wire.figures[0].device_class, "core");
    assert_eq!(valid_wire.figures[0].why, "ok");
    std::fs::write(at.join("bad_class.binpb"), figure_wire(b"core\xff", b"ok")).unwrap();
    std::fs::write(
        at.join("surrogate_why.binpb"),
        figure_wire(b"core", b"bad\xed\xa0\x80"),
    )
    .unwrap();
    let run = |check: &str, report: &str, figures: Option<&str>| {
        let mut argv: Vec<OsString> = [
            "counts".to_string(),
            format!("--check={check}"),
            format!("--report={}", at.join(report).display()),
            format!("--out={}", at.join("keys.binpb").display()),
        ]
        .iter()
        .map(OsString::from)
        .collect();
        if let Some(figures) = figures {
            argv.push(format!("--figures={}", at.join(figures).display()).into());
        }
        let ended = crate::run(&argv);
        if ended.status != 0 {
            return Err(String::from_utf8(ended.stderr).unwrap());
        }
        let written = std::fs::read(at.join("keys.binpb")).unwrap();
        let found: Shortfalls = DecodeOptions::new().decode_from_slice(&written).unwrap();
        Ok(found.keys)
    };
    assert_eq!(
        run("voltages", "report.binpb", Some("figures.binpb")),
        Ok(vec![])
    );
    assert_eq!(
        run("voltages", "report.binpb", None),
        Ok(vec!["y: overshoot".to_string()])
    );
    assert_eq!(
        run("voltages", "report.binpb", Some("missing.binpb")),
        Err(format!(
            "FileNotFoundError: {}: No such file or directory (os error 2)\n",
            at.join("missing.binpb").display()
        ))
    );
    for bad in ["corrupt.binpb", "bad_class.binpb", "surrogate_why.binpb"] {
        assert_eq!(
            run("voltages", "report.binpb", Some(bad)),
            Err(
                "google.protobuf.message.DecodeError: Error parsing message with type \
                 'ledare.BlockTransientFigures'\n"
                    .to_string()
            ),
            "{bad}"
        );
    }
    for figures in [
        "figures.binpb",
        "missing.binpb",
        "corrupt.binpb",
        "bad_class.binpb",
        "surrogate_why.binpb",
    ] {
        assert_eq!(
            run("diode_bias", "diodes.binpb", Some(figures)),
            Ok(vec!["X1/D1".to_string()]),
            "{figures}"
        );
    }
}

/// The mode as the sweep runs it: the report by its path, its keys written
/// to `--out`, nothing printed, exit 0; of a report that isn't there, its
/// OSError; of a command line without a check, argparse's refusal of its
/// own parser, which leaves reading.py's alone.
#[test]
fn the_mode_writes_its_keys() {
    let root =
        std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, std::path::PathBuf::from);
    let at = root.join("counts_mode");
    let _ = std::fs::remove_dir_all(&at);
    std::fs::create_dir_all(&at).unwrap();
    let report = DiodeBiasReport {
        findings: vec![DiodeFinding {
            item: "X1/D1".into(),
            over: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    std::fs::write(at.join("report.binpb"), report.encode_to_vec()).unwrap();
    let argv = |args: &[String]| -> Vec<OsString> { args.iter().map(OsString::from).collect() };
    let arguments = |report: &str| {
        vec![
            "counts".to_string(),
            "--check=diode_bias".into(),
            format!("--report={}", at.join(report).display()),
            format!("--out={}", at.join("keys.binpb").display()),
        ]
    };
    let ended = crate::run(&argv(&arguments("report.binpb")));
    assert_eq!(
        (ended.status, ended.stdout.len(), ended.stderr.len()),
        (0, 0, 0)
    );
    let written = std::fs::read(at.join("keys.binpb")).unwrap();
    let found: Shortfalls = DecodeOptions::new().decode_from_slice(&written).unwrap();
    assert_eq!(found.keys, ["X1/D1"]);
    let ended = crate::run(&argv(&arguments("missing.binpb")));
    assert_eq!(ended.status, 1);
    assert_eq!(
        String::from_utf8(ended.stderr).unwrap(),
        format!(
            "FileNotFoundError: {}: No such file or directory (os error 2)\n",
            at.join("missing.binpb").display()
        )
    );
    let ended = crate::run(&argv(&[
        "counts".to_string(),
        "--report=x".into(),
        "--out=y".into(),
    ]));
    assert_eq!(ended.status, 2);
    assert!(
        String::from_utf8(ended.stderr)
            .unwrap()
            .ends_with("reading counts: error: missing --check\n")
    );
    // reading.py's own commands' usage names no `counts`.
    let ended = crate::run(&argv(&["nothing".to_string()]));
    assert!(!String::from_utf8(ended.stderr).unwrap().contains("counts"));
}

/// The symmetry report's rules that the check measured and that fall
/// short, by their groups and rules: none of a group that it didn't check,
/// nor a rule that it didn't; and whether any measured rule compared two
/// members, of those alone.
#[test]
fn the_symmetry_report_s_measured_rules_that_fall_short() {
    use buffa::Message;
    use symmetry_report_rust_proto::ledare::{GroupParasitics, MemberComparison, ParasiticRule};
    let rule = |name: &str, compared: i64, short: usize, not_checked: &str| ParasiticRule {
        rule: name.into(),
        compared,
        shortfalls: vec![MemberComparison::default(); short],
        not_checked: not_checked.into(),
        ..Default::default()
    };
    let report = SymmetryReport {
        cell: "pair".into(),
        groups: vec![
            GroupParasitics {
                group: "M3+M4".into(),
                not_checked: "of resistors".into(),
                rules: vec![rule("equal_coupling_per_unit", 2, 1, "")],
                ..Default::default()
            },
            GroupParasitics {
                group: "M1+M2".into(),
                rules: vec![
                    rule("equal_coupling_per_unit", 2, 1, ""),
                    rule("wiring_drop_match", 2, 1, "no operating point"),
                    rule("equal_wiring", 0, 0, ""),
                ],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let found = counted("symmetry", &report.encode_to_vec(), &none).unwrap();
    assert_eq!(found.keys, ["M1+M2: equal_coupling_per_unit"]);
    assert!(found.compared);
    // Of measured rules that compared none, none compared; a rule that the
    // check didn't measure, which compared two, doesn't count.
    let mut uncompared = report.clone();
    uncompared.groups[1].rules[0] = rule("equal_coupling_per_unit", 0, 0, "");
    let found = counted("symmetry", &uncompared.encode_to_vec(), &none).unwrap();
    assert_eq!((found.keys.len(), found.compared), (0, false));
    // A rule that compared one member is compared, as Python's truth of the
    // count.
    let mut once = uncompared.clone();
    once.groups[1].rules[2] = rule("equal_wiring", 1, 0, "");
    let found = counted("symmetry", &once.encode_to_vec(), &none).unwrap();
    assert_eq!((found.keys.len(), found.compared), (0, true));
    // `keys` alone gives the same keys.
    assert_eq!(
        keys("symmetry", &report.encode_to_vec(), &none).unwrap(),
        ["M1+M2: equal_coupling_per_unit"]
    );
    // A split bit's coupling, short where it compares an electrical element
    // of two members, counts once, by its group's rule.
    let element = MemberComparison {
        member: "{C7_0+C7_2}".into(),
        other: "C6".into(),
        member_devices: vec!["C7_0".into(), "C7_2".into()],
        other_devices: vec!["C6".into()],
        ..Default::default()
    };
    let mut split = report.clone();
    split.groups[1] = GroupParasitics {
        group: "C6+C7_0+C7_2".into(),
        rules: vec![ParasiticRule {
            shortfalls: vec![element.clone(), element],
            ..rule("equal_coupling_per_unit", 2, 0, "")
        }],
        ..Default::default()
    };
    let found = counted("symmetry", &split.encode_to_vec(), &none).unwrap();
    assert_eq!(
        (found.keys, found.compared),
        (
            vec!["C6+C7_0+C7_2: equal_coupling_per_unit".to_string()],
            true
        )
    );
}

/// The matching report's rules that its measured groups fall short of, by
/// their groups and rules: none of a group that it didn't check, nor of a
/// rule that a placed block's own cell falls short of, which its own test
/// reports, nor of a rule that passes.
#[test]
fn the_matching_report_s_shortfalls() {
    use buffa::Message;
    use matching_report_rust_proto::ledare::{MatchingGroup, MatchingRule};
    let rule = |name: &str, passed: bool, inner: bool| MatchingRule {
        rule: name.into(),
        passed,
        inner,
        ..Default::default()
    };
    let report = MatchingReport {
        cell: "pair".into(),
        groups: vec![
            MatchingGroup {
                name: "M5+M6".into(),
                unchecked: "of instances".into(),
                rules: vec![rule("end_dummies", false, false)],
                ..Default::default()
            },
            MatchingGroup {
                name: "M1+M2".into(),
                rules: vec![
                    rule("end_dummies", false, false),
                    rule("unit_devices", true, false),
                    rule("equal_metal_coverage", false, true),
                    rule("compact_placement", false, false),
                ],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let found = counted("matching", &report.encode_to_vec(), &none).unwrap();
    assert_eq!(
        found.keys,
        ["M1+M2: end_dummies", "M1+M2: compact_placement"]
    );
    assert!(!found.compared);
}
