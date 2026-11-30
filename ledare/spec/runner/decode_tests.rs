// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of `lookup.rs` and `results.rs`: the probe walk (including dotted
//! nets and multi-level extracted SPICE blocks), ground handling, missing
//! vector refusal, Noise spectra decoding, complex AC decoding,
//! `StagePlans`, and `Results`' uncached reader.

use buffa::{EnumValue, MessageField};
use circuit_rust_proto::ledare::{
    Connection, CurrentSource, Device, ExternalSpice, IdealResistor, Instance, Module, Netlist,
    Package, Port, SourceValue, VoltageSource, device, module, port,
};
use preparation_rust_proto::ledare::spec::PreparedSession;
use session_buffa_proto::ledare::sim::{SessionResult, Waveform};

use crate::compile;
use crate::lookup::{
    Lookup, LookupCache, Probed, StagePlans, base_fixture_view, fixture_view, insert_view_probe,
    probed,
};
use crate::protocol::{self, response::Outcome};
use crate::results::{NOISE_PLOT_PREFIX, decode_analysis, raw_analyses, simulation_result};

/// Builds a binary ngspice raw plot with `variables` (`(name, kind)`) and
/// `values` (point-major f64s, 2 per variable when `flags` contains "complex").
fn raw_plot_bytes(
    name: &str,
    flags: &str,
    variables: &[(&str, &str)],
    values: &[f64],
    points: usize,
) -> Vec<u8> {
    let mut header = format!(
        "Title: * test\nDate: now\nPlotname: {name}\nFlags: {flags}\nNo. Variables: {}\nNo. Points: {points}\nVariables:\n",
        variables.len()
    );
    for (i, (var, kind)) in variables.iter().enumerate() {
        header.push_str(&format!("\t{i}\t{var}\t{kind}\n"));
    }
    header.push_str("Binary:\n");
    let mut out = header.into_bytes();
    for value in values {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

fn port_of(name: &str, role: port::Role) -> Port {
    Port {
        name: name.to_string(),
        direction: EnumValue::from(port::Direction::INOUT),
        role: EnumValue::from(role),
        ..Default::default()
    }
}

fn vsource(name: &str, p: &str, n: &str, dc: f64) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::VoltageSource(Box::new(VoltageSource {
            p: p.to_string(),
            n: n.to_string(),
            value: MessageField::some(SourceValue {
                dc,
                ..Default::default()
            }),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn isource(name: &str, p: &str, n: &str, dc: f64) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::CurrentSource(Box::new(CurrentSource {
            p: p.to_string(),
            n: n.to_string(),
            value: MessageField::some(SourceValue {
                dc,
                ..Default::default()
            }),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn resistor(name: &str, a: &str, b: &str, ohms: f64) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::IdealResistor(Box::new(IdealResistor {
            a: a.to_string(),
            b: b.to_string(),
            ohms,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// Builds a testbench package placing `dut_modules` (with top `dut_top` having
/// ports `a` and `y`) between `VIN` (`in`..`ground_name`) and `out`, plus an
/// independent current source `IB` (`in`..`ground_name`) that is NOT a voltage
/// source.
fn bench_with_dut(ground_name: &str, dut_top: &str, mut dut_modules: Vec<Module>) -> Package {
    let top = Module {
        name: "bench".to_string(),
        kind: EnumValue::from(module::Kind::TESTBENCH),
        ports: vec![port_of(ground_name, port::Role::GROUND)],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![ground_name.to_string(), "in".to_string(), "out".to_string()],
            devices: vec![
                vsource("IN", "in", ground_name, 1.0),
                isource("B", "in", ground_name, 1e-6),
            ],
            instances: vec![Instance {
                name: "DUT".to_string(),
                module: dut_top.to_string(),
                connections: vec![
                    Connection {
                        port: "a".to_string(),
                        net: "in".to_string(),
                        ..Default::default()
                    },
                    Connection {
                        port: "y".to_string(),
                        net: "out".to_string(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    dut_modules.push(top);
    Package {
        top: "bench".to_string(),
        modules: dut_modules,
        ..Default::default()
    }
}

fn fixture_of(package: Package) -> compile::Fixture {
    compile::Fixture {
        testbench: MessageField::some(package),
        ..Default::default()
    }
}

/// Schematic divider with dotted net `R1.b` (matching `simulator_test.py`).
fn schematic_halves() -> Module {
    Module {
        name: "halves".to_string(),
        kind: EnumValue::from(module::Kind::TESTBENCH),
        ports: vec![
            port_of("a", port::Role::SIGNAL),
            port_of("y", port::Role::SIGNAL),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["a".to_string(), "R1.b".to_string(), "y".to_string()],
            devices: vec![
                resistor("R1", "a", "R1.b", 1e3),
                resistor("R2", "R1.b", "y", 2e3),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// Extracted block whose flat SPICE text keeps schematic net names across
/// multiple hierarchy levels (`mid`, `XX1.mid`, `XX1.XX2.tail`, `XX1.R1.b`).
fn extracted_multilevel() -> Module {
    let spice = "\
.subckt top_extracted a y
R0 a mid 100
R1 mid XX1.mid 200
R2 XX1.mid XX1.XX2.tail 300
R3 XX1.XX2.tail XX1.R1.b 400
R4 XX1.R1.b y 500
.ends
";
    Module {
        name: "top_extracted".to_string(),
        kind: EnumValue::from(module::Kind::TESTBENCH),
        ports: vec![
            port_of("a", port::Role::SIGNAL),
            port_of("y", port::Role::SIGNAL),
        ],
        body: Some(module::Body::ExternalSpice(Box::new(ExternalSpice {
            subckt: "top_extracted".to_string(),
            spice: spice.to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

#[test]
fn ground_has_no_voltage_series_and_lookup_names_ground() {
    let package = bench_with_dut("vss", "halves", vec![schematic_halves()]);
    let fixture = fixture_of(package);
    let lookup = Lookup::for_fixture(&fixture, None, &[]).expect("lookup");
    assert_eq!(lookup.ground, "vss");
    assert_eq!(lookup.nets, vec!["in", "out"]);
    // Only voltage sources, never current sources.
    assert_eq!(lookup.sources, vec!["IN"]);
    assert!(lookup.probes.is_empty());

    let raw = raw_plot_bytes(
        "Operating Point",
        "real",
        &[
            ("v(in)", "voltage"),
            ("v(out)", "voltage"),
            ("i(vin)", "current"),
            ("v(extra)", "voltage"),
        ],
        &[1.0, 0.5, -1e-3, 42.0],
        1,
    );
    let decoded = decode_analysis("op", "operating point", &raw, &lookup).expect("decoded");
    assert_eq!(decoded.ground, "vss");
    assert_eq!(decoded.sweep.real, vec![1.0]);
    assert!(decoded.sweep.imaginary.is_empty());
    assert_eq!(
        decoded
            .voltages
            .iter()
            .map(|n| (n.name.as_str(), n.values.real.as_slice()))
            .collect::<Vec<_>>(),
        vec![("in", &[1.0][..]), ("out", &[0.5][..])]
    );
    assert!(decoded.voltages.iter().all(|n| n.name != "vss"));
    assert!(decoded.voltages.iter().all(|n| n.name != "extra"));
    assert_eq!(
        decoded
            .currents
            .iter()
            .map(|n| (n.name.as_str(), n.values.real.as_slice()))
            .collect::<Vec<_>>(),
        vec![("IN", &[-1e-3][..])]
    );
    assert!(decoded.probes.is_empty());
    assert!(!decoded.output_noise.is_set());
    assert!(!decoded.input_noise.is_set());
}

#[test]
fn missing_expected_vector_is_refused() {
    let package = bench_with_dut("gnd", "halves", vec![schematic_halves()]);
    let fixture = fixture_of(package);
    let lookup = Lookup::for_fixture(&fixture, None, &["DUT.R1.b".to_string()]).expect("lookup");

    // Missing net v(out).
    let missing_net = raw_plot_bytes(
        "Operating Point",
        "real",
        &[
            ("v(in)", "voltage"),
            ("i(vin)", "current"),
            ("v(xdut.r1.b)", "voltage"),
        ],
        &[1.0, -1e-3, 0.6],
        1,
    );
    let err = decode_analysis("op", "operating point", &missing_net, &lookup)
        .expect_err("missing net refused");
    assert!(err.contains("v(out)"), "{err}");

    // Missing source current i(vin).
    let missing_current = raw_plot_bytes(
        "Operating Point",
        "real",
        &[
            ("v(in)", "voltage"),
            ("v(out)", "voltage"),
            ("v(xdut.r1.b)", "voltage"),
        ],
        &[1.0, 0.5, 0.6],
        1,
    );
    let err = decode_analysis("op", "operating point", &missing_current, &lookup)
        .expect_err("missing current refused");
    assert!(err.contains("i(vIN)"), "{err}");

    // Missing probe vector.
    let missing_probe = raw_plot_bytes(
        "Operating Point",
        "real",
        &[
            ("v(in)", "voltage"),
            ("v(out)", "voltage"),
            ("i(vin)", "current"),
        ],
        &[1.0, 0.5, -1e-3],
        1,
    );
    let err = decode_analysis("op", "operating point", &missing_probe, &lookup)
        .expect_err("missing probe refused");
    assert!(err.contains("v(xDUT.R1.b)"), "{err}");

    // Wrong plot prefix is refused.
    let wrong_prefix = decode_analysis("op", "dc transfer characteristic", &missing_probe, &lookup)
        .expect_err("wrong prefix refused");
    assert!(wrong_prefix.contains("isn't one plot of"), "{wrong_prefix}");
}

#[test]
fn noise_analysis_decodes_spectra_without_expecting_fixture_vectors() {
    let package = bench_with_dut("gnd", "halves", vec![schematic_halves()]);
    let fixture = fixture_of(package);
    // Even with nets, sources, and probes in the lookup, a Noise plot only has
    // frequency and its two spectra.
    let lookup = Lookup::for_fixture(&fixture, None, &["DUT.R1.b".to_string()]).expect("lookup");

    let raw = raw_plot_bytes(
        "Noise Spectral Density Curves - (V^2 or A^2)/Hz",
        "real",
        &[
            ("frequency", "frequency"),
            ("inoise_spectrum", "voltage"),
            ("onoise_spectrum", "voltage"),
        ],
        &[10.0, 1e-9, 2e-9, 100.0, 3e-9, 4e-9],
        2,
    );
    let decoded = decode_analysis("noise ...", NOISE_PLOT_PREFIX, &raw, &lookup).expect("noise");
    assert_eq!(decoded.sweep.real, vec![10.0, 100.0]);
    assert!(decoded.sweep.imaginary.is_empty());
    assert_eq!(decoded.output_noise.real, vec![2e-9, 4e-9]);
    assert_eq!(decoded.input_noise.real, vec![1e-9, 3e-9]);
    assert!(decoded.voltages.is_empty());
    assert!(decoded.currents.is_empty());
    assert!(decoded.probes.is_empty());
    assert_eq!(decoded.ground, "gnd");

    // A custom ground name is also preserved on a Noise analysis.
    let vss_fixture = fixture_of(bench_with_dut("vss", "halves", vec![schematic_halves()]));
    let vss_lookup = Lookup::for_fixture(&vss_fixture, None, &[]).expect("vss lookup");
    let vss_decoded =
        decode_analysis("noise ...", NOISE_PLOT_PREFIX, &raw, &vss_lookup).expect("vss noise");
    assert_eq!(vss_decoded.ground, "vss");

    // A Noise plot missing one spectrum is refused.
    let incomplete = raw_plot_bytes(
        "Noise Spectral Density Curves",
        "real",
        &[("frequency", "frequency"), ("onoise_spectrum", "voltage")],
        &[10.0, 2e-9],
        1,
    );
    let err = decode_analysis("noise ...", NOISE_PLOT_PREFIX, &incomplete, &lookup)
        .expect_err("missing inoise refused");
    assert!(err.contains("inoise_spectrum"), "{err}");
}

#[test]
fn probes_inside_extracted_block_at_multiple_levels() {
    let package = bench_with_dut("gnd", "top_extracted", vec![extracted_multilevel()]);

    assert_eq!(
        probed(&package, "DUT.mid", None).expect("level 1"),
        Probed {
            inside: vec!["DUT".to_string()],
            net: "mid".to_string(),
            vector: "v(xDUT.mid)".to_string(),
        }
    );
    assert_eq!(
        probed(&package, "DUT.X1.mid", None).expect("level 2"),
        Probed {
            inside: vec!["DUT".to_string(), "X1".to_string()],
            net: "mid".to_string(),
            vector: "v(xDUT.XX1.mid)".to_string(),
        }
    );
    assert_eq!(
        probed(&package, "DUT.X1.X2.tail", None).expect("level 3"),
        Probed {
            inside: vec!["DUT".to_string(), "X1".to_string(), "X2".to_string()],
            net: "tail".to_string(),
            vector: "v(xDUT.XX1.XX2.tail)".to_string(),
        }
    );
    assert_eq!(
        probed(&package, "DUT.X1.R1.b", None).expect("dotted net at level 2"),
        Probed {
            inside: vec!["DUT".to_string(), "X1".to_string()],
            net: "R1.b".to_string(),
            vector: "v(xDUT.XX1.R1.b)".to_string(),
        }
    );
    // Refusals matching simulator_test.py.
    assert!(
        probed(&package, "DUT.y", None)
            .expect_err("port refused")
            .contains("is a port of top_extracted")
    );
    assert!(
        probed(&package, "DUT.R0", None)
            .expect_err("element name refused")
            .contains("has no net 'R0'")
    );
    assert!(
        probed(&package, "DUT.X1.X2.nope", None)
            .expect_err("missing deep net refused")
            .contains("has no net 'X1.X2.nope'")
    );
    assert!(
        probed(&package, "out", None)
            .expect_err("top net refused")
            .contains("not inside an instance")
    );
    assert!(
        probed(&package, "DUT", None)
            .expect_err("instance refused")
            .contains("is an instance, not a net")
    );

    // Decode all multi-level probes from a raw plot, deduplicating repeats.
    let fixture = fixture_of(package);
    let probes = vec![
        "DUT.mid".to_string(),
        "DUT.X1.mid".to_string(),
        "DUT.X1.X2.tail".to_string(),
        "DUT.X1.R1.b".to_string(),
        "DUT.X1.X2.tail".to_string(),
    ];
    let mut cache = LookupCache::new();
    let lookup = cache
        .lookup("op", "bench", &fixture, None, &probes)
        .expect("cached lookup");
    assert_eq!(lookup.probes.len(), 4);

    let raw = raw_plot_bytes(
        "Operating Point",
        "real",
        &[
            ("v(in)", "voltage"),
            ("v(out)", "voltage"),
            ("i(vin)", "current"),
            ("v(xdut.mid)", "voltage"),
            ("v(xdut.xx1.mid)", "voltage"),
            ("v(xdut.xx1.xx2.tail)", "voltage"),
            ("v(xdut.xx1.r1.b)", "voltage"),
        ],
        &[1.0, 0.1, -1e-3, 0.9, 0.7, 0.4, 0.2],
        1,
    );
    let session = PreparedSession {
        digest: "abc".to_string(),
        seed: 2,
        commands: vec!["op".to_string()],
        plot_prefixes: vec!["operating point".to_string()],
        ..Default::default()
    };
    let result = SessionResult {
        request_digest: "abc".to_string(),
        waveforms: vec![Waveform {
            name: "2_0.raw".to_string(),
            raw,
            ..Default::default()
        }],
        ..Default::default()
    };
    let sim = simulation_result(&session, &result, &lookup).expect("decoded simulation");
    assert_eq!(sim.analyses.len(), 1);
    let analysis = &sim.analyses[0];
    assert_eq!(
        analysis
            .probes
            .iter()
            .map(|p| (
                p.inside.iter().map(String::as_str).collect::<Vec<_>>(),
                p.net.as_str(),
                p.values.real.as_slice()
            ))
            .collect::<Vec<_>>(),
        vec![
            (vec!["DUT"], "mid", &[0.9][..]),
            (vec!["DUT", "X1"], "mid", &[0.7][..]),
            (vec!["DUT", "X1", "X2"], "tail", &[0.4][..]),
            (vec!["DUT", "X1"], "R1.b", &[0.2][..]),
        ]
    );
}

#[test]
fn complex_ac_plot_preserves_exact_real_and_imaginary_bits() {
    let package = bench_with_dut("gnd", "halves", vec![schematic_halves()]);
    let fixture = fixture_of(package);
    let lookup = Lookup::for_fixture(&fixture, None, &[]).expect("lookup");

    let raw = raw_plot_bytes(
        "AC Analysis",
        "complex",
        &[
            ("frequency", "frequency"),
            ("v(in)", "voltage"),
            ("v(out)", "voltage"),
            ("i(vin)", "current"),
        ],
        &[
            -0.0,
            0.0,
            1.0,
            0.0,
            0.5,
            -0.25,
            -1e-3,
            2e-4,
            42.0,
            f64::NAN,
            1.0,
            -0.0,
            -0.0,
            0.125,
            -5e-4,
            1e-4,
        ],
        2,
    );
    let decoded = decode_analysis("ac dec 1 1e3 1e6", "ac analysis", &raw, &lookup).expect("ac");
    // Complex sweep preserves both real and imaginary components so Python can
    // compute `np.real(real + 1j * imag)` bit-for-bit as rawfile.py did.
    assert_eq!(decoded.sweep.real.len(), 2);
    assert_eq!(decoded.sweep.imaginary.len(), 2);
    assert_eq!(decoded.sweep.real[0].to_bits(), (-0.0_f64).to_bits());
    assert_eq!(decoded.sweep.imaginary[0].to_bits(), 0.0_f64.to_bits());
    assert_eq!(decoded.sweep.real[1], 42.0);
    assert!(decoded.sweep.imaginary[1].is_nan());
    let v_out = &decoded.voltages[1].values;
    assert_eq!(v_out.real.len(), 2);
    assert_eq!(v_out.imaginary.len(), 2);
    assert_eq!(v_out.real[0].to_bits(), 0.5_f64.to_bits());
    assert_eq!(v_out.imaginary[0].to_bits(), (-0.25_f64).to_bits());
    assert_eq!(v_out.real[1].to_bits(), (-0.0_f64).to_bits());
    assert_eq!(v_out.imaginary[1].to_bits(), 0.125_f64.to_bits());
}

#[test]
fn raw_analyses_matches_seed_and_checks_digest() {
    let session = PreparedSession {
        digest: "abc".to_string(),
        seed: 3,
        commands: vec!["op".to_string(), "ac".to_string()],
        plot_prefixes: vec!["o".to_string(), "a".to_string()],
        ..Default::default()
    };
    let result = SessionResult {
        request_digest: "abc".to_string(),
        waveforms: ["3_1.raw", "4_0.raw", "3_0.raw", "readback_3"]
            .into_iter()
            .map(|name| Waveform {
                name: name.to_string(),
                raw: name.as_bytes().to_vec(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let found = raw_analyses(&session, &result).expect("raw analyses");
    assert_eq!(
        found
            .iter()
            .map(|a| (a.command.as_str(), a.plot_prefix.as_str(), a.raw.as_slice()))
            .collect::<Vec<_>>(),
        vec![("op", "o", &b"3_0.raw"[..]), ("ac", "a", &b"3_1.raw"[..])]
    );
}

#[test]
fn stage_plans_tracks_probes_per_stage_and_skips_done() {
    let mut plans = StagePlans::new();
    let stage1 = protocol::Responses {
        responses: vec![protocol::Response {
            id: "t/0/s/0".to_string(),
            outcome: Some(Outcome::Planned(Box::new(protocol::Planned {
                plans: vec![compile::Simulation {
                    probes: vec!["DUT.mid".to_string()],
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let stage2 = protocol::Responses {
        responses: vec![protocol::Response {
            id: "t/0/s/0".to_string(),
            outcome: Some(Outcome::Done(Box::default())),
            ..Default::default()
        }],
        ..Default::default()
    };
    plans.add(1, &stage1).expect("stage 1");
    plans.add(2, &stage2).expect("stage 2 done skipped");
    assert_eq!(
        plans.probes_for("t/0/s/0", 1, 1).expect("found"),
        &[vec!["DUT.mid".to_string()]]
    );
    assert!(plans.probes_for("t/0/s/0", 1, 2).is_err());
    assert!(plans.probes_for("t/0/s/0", 2, 1).is_err());
    assert!(plans.add(1, &stage1).is_err());
}

#[test]
fn long_main_line_vectors_are_required_and_extra_vectors_omitted() {
    // The deck compiler writes `_saved(...)` straight onto the main `save` line
    // with no 500-character filter (`_saves` only filters extra noise-total and
    // operating-point capture vectors). Every vector in `Lookup` is therefore
    // required regardless of length, and any extra vector in the plot (such as
    // a capture extra) is omitted.
    let long_net = "b".repeat(500);
    let long_source = "S".repeat(498);
    let long_probe_net = "p".repeat(495);
    let long_probe_vec = format!("v(xDUT.{long_probe_net})");
    let extra_capture_vec = format!("v(xDUT.{})", "e".repeat(500));
    assert!(format!("v({long_net})").len() > 500);
    assert!(format!("i(v{long_source})").len() > 500);
    assert!(long_probe_vec.len() > 500);
    assert!(extra_capture_vec.len() > 500);

    let lookup = Lookup {
        nets: vec!["out".to_string(), long_net.clone()],
        ground: "gnd".to_string(),
        sources: vec!["IN".to_string(), long_source.clone()],
        probes: vec![crate::lookup::ResolvedProbe {
            path: format!("DUT.{long_probe_net}"),
            inside: vec!["DUT".to_string()],
            net: long_probe_net.clone(),
            vector: long_probe_vec.clone(),
        }],
    };
    let long_net_vec = format!("v({long_net})");
    let long_source_vec = format!("i(v{long_source})");

    // When every >500-char main-line vector is present, all are decoded and
    // extra vectors not in `Lookup` (whether short or >500 chars) are omitted.
    let complete = raw_plot_bytes(
        "Operating Point",
        "real",
        &[
            ("v(out)", "voltage"),
            (&long_net_vec, "voltage"),
            ("i(vin)", "current"),
            (&long_source_vec, "current"),
            (&long_probe_vec, "voltage"),
            ("v(xdut.unprobed)", "voltage"),
            (&extra_capture_vec, "voltage"),
        ],
        &[1.0, 0.5, -1e-3, -2e-3, 0.25, 0.1, 0.9],
        1,
    );
    let decoded = decode_analysis("op", "operating point", &complete, &lookup).expect("decoded");
    assert_eq!(
        decoded
            .voltages
            .iter()
            .map(|n| (n.name.as_str(), n.values.real.as_slice()))
            .collect::<Vec<_>>(),
        vec![("out", &[1.0][..]), (long_net.as_str(), &[0.5][..])]
    );
    assert_eq!(
        decoded
            .currents
            .iter()
            .map(|n| (n.name.as_str(), n.values.real.as_slice()))
            .collect::<Vec<_>>(),
        vec![("IN", &[-1e-3][..]), (long_source.as_str(), &[-2e-3][..])]
    );
    assert_eq!(decoded.probes.len(), 1);
    assert_eq!(decoded.probes[0].inside, vec!["DUT"]);
    assert_eq!(decoded.probes[0].net, long_probe_net);
    assert_eq!(decoded.probes[0].values.real, vec![0.25]);

    // A missing >500-char main-line vector is refused for each of nets,
    // sources, and probes.
    let missing_long_net = raw_plot_bytes(
        "Operating Point",
        "real",
        &[
            ("v(out)", "voltage"),
            ("i(vin)", "current"),
            (&long_source_vec, "current"),
            (&long_probe_vec, "voltage"),
        ],
        &[1.0, -1e-3, -2e-3, 0.25],
        1,
    );
    let err = decode_analysis("op", "operating point", &missing_long_net, &lookup)
        .expect_err("missing >500-char net must be refused");
    assert!(err.contains(&long_net), "{err}");

    let missing_long_source = raw_plot_bytes(
        "Operating Point",
        "real",
        &[
            ("v(out)", "voltage"),
            (&long_net_vec, "voltage"),
            ("i(vin)", "current"),
            (&long_probe_vec, "voltage"),
        ],
        &[1.0, 0.5, -1e-3, 0.25],
        1,
    );
    let err = decode_analysis("op", "operating point", &missing_long_source, &lookup)
        .expect_err("missing >500-char source must be refused");
    assert!(err.contains(&long_source), "{err}");

    let missing_long_probe = raw_plot_bytes(
        "Operating Point",
        "real",
        &[
            ("v(out)", "voltage"),
            (&long_net_vec, "voltage"),
            ("i(vin)", "current"),
            (&long_source_vec, "current"),
        ],
        &[1.0, 0.5, -1e-3, -2e-3],
        1,
    );
    let err = decode_analysis("op", "operating point", &missing_long_probe, &lookup)
        .expect_err("missing >500-char probe must be refused");
    assert!(err.contains(&long_probe_vec), "{err}");
}

#[test]
fn duplicate_raw_vectors_and_sweep_pick_last_column() {
    let lookup = Lookup {
        nets: vec!["out".to_string()],
        ground: "gnd".to_string(),
        sources: vec!["IN".to_string()],
        probes: Vec::new(),
    };
    // Both variable 0 (`frequency`) and `v(out)` appear twice with different
    // casing; rawfile.py overwrites earlier columns with later ones after
    // lowercasing, and Result.x reads `vectors[variables[0]]`.
    let raw = raw_plot_bytes(
        "AC Analysis",
        "real",
        &[
            ("frequency", "frequency"),
            ("v(out)", "voltage"),
            ("i(vin)", "current"),
            ("V(OUT)", "voltage"),
            ("FREQUENCY", "frequency"),
        ],
        &[
            1.0, 10.0, -1e-3, 20.0, 100.0, // point 0
            2.0, 11.0, -2e-3, 21.0, 200.0, // point 1
        ],
        2,
    );
    let decoded = decode_analysis("ac dec 1 1 2", "ac analysis", &raw, &lookup).expect("decoded");
    assert_eq!(decoded.sweep.real, vec![100.0, 200.0]);
    assert_eq!(decoded.voltages[0].values.real, vec![20.0, 21.0]);
    assert_eq!(decoded.currents[0].values.real, vec![-1e-3, -2e-3]);
}

#[test]
fn fixture_view_exposes_nets_ground_voltage_sources_and_sorted_probes() {
    let package = bench_with_dut("vss", "top_extracted", vec![extracted_multilevel()]);
    let fixture = fixture_of(package);
    let view = fixture_view(
        &fixture,
        None,
        &[
            "DUT.X1.X2.tail".to_string(),
            "DUT.mid".to_string(),
            "DUT.X1.R1.b".to_string(),
            "DUT.mid".to_string(),
        ],
    )
    .expect("fixture view");
    assert_eq!(view.nets, vec!["vss", "in", "out"]);
    assert_eq!(view.ground, "vss");
    // Only voltage sources, never current sources.
    assert_eq!(view.sources.len(), 1);
    assert_eq!(view.sources[0].name, "IN");
    assert_eq!(view.sources[0].p, "in");
    assert_eq!(view.sources[0].n, "vss");
    assert_eq!(view.sources[0].value.dc, 1.0);
    // Deduplicated and sorted by path.
    let probes: Vec<(&str, Vec<&str>, &str)> = view
        .probes
        .iter()
        .map(|p| {
            (
                p.path.as_str(),
                p.inside.iter().map(String::as_str).collect(),
                p.net.as_str(),
            )
        })
        .collect();
    assert_eq!(
        probes,
        vec![
            ("DUT.X1.R1.b", vec!["DUT", "X1"], "R1.b"),
            ("DUT.X1.X2.tail", vec!["DUT", "X1", "X2"], "tail"),
            ("DUT.mid", vec!["DUT"], "mid"),
        ]
    );

    // Incremental insertion preserves sorted uniqueness.
    let mut incremental = base_fixture_view(&fixture).expect("base view");
    assert!(incremental.probes.is_empty());
    for probe in view.probes.iter().rev().cloned() {
        insert_view_probe(&mut incremental, probe);
    }
    insert_view_probe(&mut incremental, view.probes[0].clone());
    assert_eq!(incremental, view);
}

#[test]
fn fixture_view_refuses_invalid_probe_or_missing_ground() {
    let fixture = fixture_of(bench_with_dut("gnd", "halves", vec![schematic_halves()]));
    let missing = fixture_view(&fixture, None, &["DUT.nope".to_string()])
        .expect_err("missing probe must be refused");
    assert!(
        missing.contains("has no instance 'nope' or net 'nope'"),
        "{missing}"
    );
    let port = fixture_view(&fixture, None, &["DUT.a".to_string()])
        .expect_err("port probe must be refused");
    assert!(port.contains("'a' is a port of halves"), "{port}");
    let top_net = fixture_view(&fixture, None, &["out".to_string()])
        .expect_err("top-level net probe must be refused");
    assert!(top_net.contains("not inside an instance"), "{top_net}");

    let mut no_ground = bench_with_dut("gnd", "halves", vec![schematic_halves()]);
    no_ground.modules.last_mut().expect("top").ports.clear();
    let err = base_fixture_view(&fixture_of(no_ground)).expect_err("no ground");
    assert!(err.contains("must have one GROUND port"), "{err}");
}

fn session_result(digest: &str, outputs: &[&str]) -> SessionResult {
    SessionResult {
        request_digest: digest.to_string(),
        waveforms: outputs
            .iter()
            .map(|name| Waveform {
                name: (*name).to_string(),
                raw: format!("{digest}:{name}").into_bytes(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// The uncached reader of a pool's results, as sign-off's readers of long
/// transients read them: a session's own result kept by no read, and of
/// sessions of several, the last alone, which any other read drops first;
/// each as `result` gives it, and why one isn't given apart, of the data or
/// of the machine.
#[test]
fn uncached_reads_keep_no_result_but_the_last_session_of_severals() {
    use buffa::Message;
    use preparation_rust_proto::ledare::spec::CombinedSession;

    use crate::results::{RawAnalysis, Results, Unread, member_result};

    let directory =
        std::env::temp_dir().join(format!("decode_tests_uncached_{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("a directory");
    let write = |result: &SessionResult, name: &str| {
        std::fs::write(
            directory.join(format!("{name}.binpb")),
            result.encode_to_vec(),
        )
        .expect("written");
    };
    let own = session_result("t", &["0_0.raw", "0_1.raw"]);
    let several = session_result("s", &["m0_0_0.raw", "m1_0_0.raw", "shared.show"]);
    let other = session_result("u", &["m0_0_0.raw"]);
    write(&own, "t");
    write(&several, "s");
    write(&other, "u");
    write(&session_result("z", &[]), "y");
    std::fs::write(directory.join("x.binpb"), b"\xff").expect("written");
    std::fs::create_dir_all(directory.join("d.binpb")).expect("a directory in its place");
    let combined = [
        CombinedSession {
            digest: "s".to_string(),
            members: vec!["a".to_string(), "b".to_string()],
            shared_outputs: vec!["shared.show".to_string()],
            ..Default::default()
        },
        CombinedSession {
            digest: "u".to_string(),
            members: vec!["c".to_string()],
            ..Default::default()
        },
    ];
    let mut found = Results::new(vec![directory.clone()], Vec::new(), &combined);
    let shared = ["shared.show".to_string()];

    // A session's own result, kept nowhere.
    assert_eq!(found.result_uncached("t", false), Ok(own.clone()));
    assert_eq!(found.kept(), (true, 0));
    // A member of a session of several, whose session is kept, and read
    // once for its members: gone from the disk, its other member is given.
    assert_eq!(
        found.result_uncached("a", false),
        Ok(member_result(&several, 0, "a", &shared))
    );
    assert_eq!(found.kept(), (true, 1));
    std::fs::remove_file(directory.join("s.binpb")).expect("removed");
    assert_eq!(
        found.result_uncached("b", false),
        Ok(member_result(&several, 1, "b", &shared))
    );
    assert_eq!(found.kept(), (true, 1));
    // Another session of several drops it first, so that it is read again.
    assert_eq!(
        found.result_uncached("c", false),
        Ok(member_result(&other, 0, "c", &[]))
    );
    assert_eq!(found.kept(), (true, 1));
    assert_eq!(
        found.result_uncached("a", false),
        Err(Unread::Data("missing simulation result s".to_string()))
    );
    assert_eq!(found.kept(), (true, 0));
    // As does a session's own.
    found.result_uncached("c", false).expect("read again");
    assert_eq!(found.kept(), (true, 1));
    assert_eq!(found.result_uncached("t", false), Ok(own.clone()));
    assert_eq!(found.kept(), (true, 0));

    // Why one isn't given, as `result` says it.
    assert_eq!(
        found.result_uncached("t", true),
        Err(Unread::Data(
            "missing simulation result t with the models that deal mismatch".to_string()
        ))
    );
    assert_eq!(
        found.result_uncached("y", false),
        Err(Unread::Data("result identity mismatch for y".to_string()))
    );
    assert!(matches!(
        found.result_uncached("x", false),
        Err(Unread::Data(why)) if why.starts_with(&format!("{}: ", directory.join("x.binpb").display()))
    ));
    assert!(matches!(
        found.result_uncached("d", false),
        Err(Unread::Io(_))
    ));
    assert_eq!(found.kept(), (true, 0));

    // Each analysis's raw plot of a planned session, as `raw_analyses`
    // gives it.
    let session = PreparedSession {
        digest: "t".to_string(),
        seed: 0,
        commands: vec!["op".to_string(), "ac dec 1 1 10".to_string()],
        plot_prefixes: vec!["operating point".to_string(), "ac analysis".to_string()],
        ..Default::default()
    };
    assert_eq!(
        found.raw_analyses_uncached(&session),
        Ok(vec![
            RawAnalysis {
                command: "op".to_string(),
                plot_prefix: "operating point".to_string(),
                raw: b"t:0_0.raw".to_vec(),
            },
            RawAnalysis {
                command: "ac dec 1 1 10".to_string(),
                plot_prefix: "ac analysis".to_string(),
                raw: b"t:0_1.raw".to_vec(),
            },
        ])
    );
    let unsaved = PreparedSession {
        seed: 3,
        ..session.clone()
    };
    assert_eq!(
        found.raw_analyses_uncached(&unsaved),
        Err(Unread::Data("t has no output 3_0.raw".to_string()))
    );
    assert_eq!(found.kept(), (true, 0));

    // `result` keeps what it reads, as before.
    assert_eq!(found.result("t", false), Ok(own));
    assert_eq!(found.kept(), (false, 0));
    std::fs::remove_dir_all(directory).expect("removed");
}
