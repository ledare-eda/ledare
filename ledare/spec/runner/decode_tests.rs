// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of `lookup.rs` and `results.rs`: the probe walk (including dotted
//! nets and multi-level extracted SPICE blocks, of their text or of their
//! blocks' extractions), ground handling, missing
//! vector refusal, Noise spectra decoding, complex AC decoding,
//! `StagePlans`, and `Results`' sessions' files, each plot written as the
//! kernel writes it (ledare/sim/session_testing.rs).

use std::os::unix::fs::PermissionsExt;

use buffa::{EnumValue, MessageField};
use circuit_rust_proto::ledare::{
    Connection, CurrentSource, Device, ExternalSpice, IdealResistor, Instance, Module, Netlist,
    Package, Port, SourceValue, VoltageSource, device, module, port,
};
use extraction_rust_proto::ledare::Extraction;
use extraction_rust_proto::ledare::extraction::{Card, OwnFill, Parasitic, Text, card};
use preparation_rust_proto::ledare::spec::PreparedSession;
use session_testing::{plot, write_session};

use crate::compile;
use crate::lookup::{
    Lookup, LookupCache, Probed, StagePlans, base_fixture_view, fixture_view, insert_view_probe,
    probed,
};
use crate::protocol::{self, response::Outcome};
use crate::results::{
    NOISE_PLOT_PREFIX, Opened, SessionFiles, Unread, analysis_outputs, decode_analysis,
    simulation_result,
};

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
    let decoded = decode_analysis("op", "operating point", &plot(&raw), &lookup).expect("decoded");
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
    let err = decode_analysis("op", "operating point", &plot(&missing_net), &lookup)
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
    let err = decode_analysis("op", "operating point", &plot(&missing_current), &lookup)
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
    let err = decode_analysis("op", "operating point", &plot(&missing_probe), &lookup)
        .expect_err("missing probe refused");
    assert!(err.contains("v(xDUT.R1.b)"), "{err}");

    // Wrong plot prefix is refused.
    let wrong_prefix = decode_analysis(
        "op",
        "dc transfer characteristic",
        &plot(&missing_probe),
        &lookup,
    )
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
    let decoded =
        decode_analysis("noise ...", NOISE_PLOT_PREFIX, &plot(&raw), &lookup).expect("noise");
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
    let vss_decoded = decode_analysis("noise ...", NOISE_PLOT_PREFIX, &plot(&raw), &vss_lookup)
        .expect("vss noise");
    assert_eq!(vss_decoded.ground, "vss");

    // A Noise plot missing one spectrum is refused.
    let incomplete = raw_plot_bytes(
        "Noise Spectral Density Curves",
        "real",
        &[("frequency", "frequency"), ("onoise_spectrum", "voltage")],
        &[10.0, 2e-9],
        1,
    );
    let err = decode_analysis("noise ...", NOISE_PLOT_PREFIX, &plot(&incomplete), &lookup)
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
    let directory = scratch("decode_tests_probes").join("abc");
    write_session(&directory, "abc", &[("2_0.raw", &raw)]);
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let result = unsafe { SessionFiles::open(&directory, "abc") }.expect("the session's files");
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

/// The extraction of `extracted_multilevel`'s block: its resistors, by the
/// nets that its text names, and its text's frame.
fn multilevel_extraction() -> Extraction {
    let resistor = |name: &str, a: &str, b: &str, value: &str| Card {
        name: name.to_string(),
        element: Some(card::Element::Resistor(Box::new(Parasitic {
            nets: vec![a.to_string(), b.to_string()],
            value: value.to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    Extraction {
        gds_sha256: "ab12".to_string(),
        subcircuit: "top".to_string(),
        ports: vec!["a".to_string(), "y".to_string()],
        cards: vec![
            resistor("R0", "a", "mid", "100"),
            resistor("R1", "mid", "XX1.mid", "200"),
            resistor("R2", "XX1.mid", "XX1.XX2.tail", "300"),
            resistor("R3", "XX1.XX2.tail", "XX1.R1.b", "400"),
            resistor("R4", "XX1.R1.b", "y", "500"),
        ],
        own_fill: MessageField::some(OwnFill::default()),
        text: MessageField::some(Text {
            pins: vec!["a".to_string(), "y".to_string()],
            widths: vec![2],
            ends: vec![".ends".to_string()],
            tail: vec![String::new()],
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// `extracted_multilevel`'s module with the text that the block under test
/// writes of `multilevel_extraction`, the card writer's, renamed.
fn multilevel_of_its_extraction() -> Module {
    let mut module = extracted_multilevel();
    if let Some(module::Body::ExternalSpice(external)) = &mut module.body {
        external.spice = "\
* ledare: extracted from the GDS with sha256 ab12
* ledare: own fill 0 squares, 0 stated exclusions
.subckt top_extracted a y
R0 a mid 100
R1 mid XX1.mid 200
R2 XX1.mid XX1.XX2.tail 300
R3 XX1.XX2.tail XX1.R1.b 400
R4 XX1.R1.b y 500
.ends
"
        .to_string();
    }
    module
}

/// A probe inside an extracted block whose fixture carries its extraction
/// is found among the nodes of the extraction's cards, which the deck's
/// cards are, where they are the cards that the module's text holds.
#[test]
fn probes_inside_an_extracted_block_of_its_extraction() {
    let package = bench_with_dut("gnd", "top_extracted", vec![multilevel_of_its_extraction()]);
    let fixture = compile::Fixture {
        annotated: vec![compile::Annotated {
            module: "top_extracted".to_string(),
            extraction: MessageField::some(multilevel_extraction()),
            ..Default::default()
        }],
        ..fixture_of(package.clone())
    };
    let probes = ["DUT.mid", "DUT.X1.mid", "DUT.X1.X2.tail", "DUT.X1.R1.b"].map(String::from);
    let vectors = [
        "v(xDUT.mid)",
        "v(xDUT.XX1.mid)",
        "v(xDUT.XX1.XX2.tail)",
        "v(xDUT.XX1.R1.b)",
    ];
    let found = Lookup::for_fixture(&fixture, None, &probes).expect("lookup");
    assert_eq!(
        found
            .probes
            .iter()
            .map(|p| p.vector.as_str())
            .collect::<Vec<_>>(),
        vectors
    );
    let cached = LookupCache::new()
        .lookup("op", "bench", &fixture, None, &probes)
        .expect("cached lookup");
    assert_eq!(cached, found);
    let view = fixture_view(&fixture, None, &probes).expect("view");
    assert_eq!(view.probes.len(), 4);
    assert!(
        Lookup::for_fixture(&fixture, None, &["DUT.X1.nope".to_string()])
            .expect_err("missing net refused")
            .contains("has no net 'X1.nope'")
    );
    // Without the extraction, the module's text is parsed, to the same nodes.
    assert_eq!(
        Lookup::for_fixture(&fixture_of(package), None, &probes).expect("lookup"),
        found
    );
}

/// The review of 3.3's case, of the probe walk: an extraction one of whose
/// cards is a comment line of its words, which the module's text writes as
/// the card's line, is refused, rather than its nodes taken for the deck's.
#[test]
fn an_extractions_cards_that_its_text_doesnt_mean_are_refused() {
    let package = bench_with_dut("gnd", "top_extracted", vec![multilevel_of_its_extraction()]);
    let mut extraction = multilevel_extraction();
    extraction.cards[4] = Card {
        element: Some(card::Element::Comment("R4 XX1.R1.b y 500".to_string())),
        ..Default::default()
    };
    let fixture = compile::Fixture {
        annotated: vec![compile::Annotated {
            module: "top_extracted".to_string(),
            extraction: MessageField::some(extraction),
            ..Default::default()
        }],
        ..fixture_of(package)
    };
    let refused =
        Lookup::for_fixture(&fixture, None, &["DUT.mid".to_string()]).expect_err("refused");
    assert_eq!(
        refused,
        "top_extracted: its extraction's cards aren't the cards that the grammar parses of its text"
    );
}

/// The review of 3.3's case: an extraction whose ports name a pin that its
/// module hasn't is refused, rather than a probe of the pin resolved to a
/// node that no deck holds.
#[test]
fn an_extraction_of_other_pins_than_its_modules_is_refused() {
    let package = bench_with_dut("gnd", "top_extracted", vec![extracted_multilevel()]);
    let mut extraction = multilevel_extraction();
    extraction.ports[1] = "ghost_review_probe".to_string();
    let fixture = compile::Fixture {
        annotated: vec![compile::Annotated {
            module: "top_extracted".to_string(),
            extraction: MessageField::some(extraction),
            ..Default::default()
        }],
        ..fixture_of(package)
    };
    let refused = Lookup::for_fixture(&fixture, None, &["DUT.ghost_review_probe".to_string()])
        .expect_err("refused");
    assert_eq!(
        refused,
        "top_extracted: its extraction's ports a ghost_review_probe aren't its ports a y"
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
    let decoded =
        decode_analysis("ac dec 1 1e3 1e6", "ac analysis", &plot(&raw), &lookup).expect("ac");
    // Complex sweep preserves both real and imaginary components so Python can
    // compute `np.real(real + 1j * imag)`, whose bits decode_test.py holds.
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
fn a_sessions_plots_are_opened_as_their_analyses_are_reached() {
    // The first analysis's plot is of no bytes and the second's corrupt: the
    // first's fault is the one found, in main's words, as main decoded the
    // analyses in order; a plot that isn't there is found before either.
    let fixture = fixture_of(bench_with_dut("gnd", "halves", vec![schematic_halves()]));
    let lookup = Lookup::for_fixture(&fixture, None, &[]).expect("lookup");
    let session = PreparedSession {
        digest: "ordered".to_string(),
        seed: 0,
        commands: vec!["op".to_string(), "op".to_string()],
        plot_prefixes: vec!["operating point".to_string(); 2],
        ..Default::default()
    };
    let directory = scratch("decode_tests_ordered").join("ordered");
    write_session(
        &directory,
        "ordered",
        &[("0_0.raw", b""), ("0_1.raw", b"not a plot")],
    );
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let files = unsafe { SessionFiles::open(&directory, "ordered") }.expect("its files");
    assert_eq!(
        simulation_result(&session, &files, &lookup).map(|_| ()),
        Err(Unread::Data(
            "the result of 'op' isn't one plot of 'operating point'".to_string()
        ))
    );
    let mut three = session.clone();
    three.commands.push("op".to_string());
    three.plot_prefixes.push("operating point".to_string());
    assert_eq!(
        simulation_result(&three, &files, &lookup).map(|_| ()),
        Err(Unread::Data("ordered has no output 0_2.raw".to_string()))
    );
}

#[test]
fn a_directory_of_anyones_is_read_of_copies_in_the_order_read_in_place() {
    // Read of private copies, a session refuses what it refuses in place,
    // in its words: another request's result before any plot is copied,
    // though its plot couldn't be; and its plots alike.
    let fixture = fixture_of(bench_with_dut("gnd", "halves", vec![schematic_halves()]));
    let lookup = Lookup::for_fixture(&fixture, None, &[]).expect("lookup");
    let session = PreparedSession {
        digest: "copied".to_string(),
        seed: 0,
        commands: vec!["op".to_string()],
        plot_prefixes: vec!["operating point".to_string()],
        ..Default::default()
    };
    let directory = scratch("decode_tests_copied").join("copied");
    write_session(&directory, "other", &[("0_0.raw", b"not a plot")]);
    let plot = directory.join("0_0.arrow");
    std::fs::set_permissions(&plot, std::fs::Permissions::from_mode(0o000)).expect("closed");
    let files = SessionFiles::copying(&directory).expect("its files");
    assert_eq!(
        simulation_result(&session, &files, &lookup).map(|_| ()),
        Err(Unread::Data(
            "the result of other, where copied's is expected".to_string()
        ))
    );
    std::fs::set_permissions(&plot, std::fs::Permissions::from_mode(0o644)).expect("opened");
    write_session(&directory, "copied", &[("0_0.raw", b"not a plot")]);
    let files = SessionFiles::copying(&directory).expect("its files");
    assert_eq!(
        simulation_result(&session, &files, &lookup).map(|_| ()),
        Err(Unread::Data(
            "0_0.raw of copied doesn't read as a plot: the file is 10 bytes, too short for an \
             Arrow file: cut short?"
                .to_string()
        ))
    );
    write_session(&directory, "copied", &[("0_0.raw", &point("in", 1.5))]);
    let files = SessionFiles::copying(&directory).expect("its files");
    assert!(matches!(
        files.plot("0_0.raw").expect("its plot"),
        Some(Opened::Plot(_))
    ));
}

#[test]
fn a_private_copy_that_cant_be_unlinked_is_given_to_no_map() {
    // The test refuses the copy's unlink: it fails, in words that say so,
    // having copied nothing into the file that still has a name; one that is
    // unlinked holds the plot.
    use std::io::{Read, Seek};
    let directory = scratch("decode_tests_unlinked");
    std::fs::create_dir_all(&directory).expect("made");
    let source = directory.join("0_0.arrow");
    std::fs::write(&source, b"a plot").expect("written");
    let refused =
        crate::results::private_copy(std::fs::File::open(&source).expect("opened"), |_| {
            Err(std::io::Error::other("refused by the test"))
        })
        .expect_err("a copy that still has a name");
    let (named, why) = refused
        .split_once(": refused by the test")
        .expect("the copy's path");
    assert_eq!(
        why,
        "; a private copy of a plot that can't be unlinked isn't mapped"
    );
    let named = std::path::PathBuf::from(named);
    assert_eq!(std::fs::read(&named).expect("the named copy"), b"");
    std::fs::remove_file(&named).expect("removed");
    std::fs::remove_dir(named.parent().expect("its directory")).expect("removed");

    // The copy unlinked, but its directory not removed, as the test puts a
    // file in it: it fails, in words that say so, having read nothing of the
    // plot, which a handle that shares the source's offset shows.
    let opened = std::fs::File::open(&source).expect("opened");
    let mut offset = opened.try_clone().expect("cloned");
    let kept = std::cell::RefCell::new(None);
    let refused = crate::results::private_copy(opened, |path| {
        std::fs::remove_file(path)?;
        let other = path.with_file_name("other");
        std::fs::write(&other, b"")?;
        *kept.borrow_mut() = Some(other);
        Ok(())
    })
    .expect_err("a copy whose directory is still there");
    let other = kept.into_inner().expect("the file put in its directory");
    let directory_of = other.parent().expect("its directory");
    assert!(
        refused.starts_with(&format!("{}: ", directory_of.display()))
            && refused.ends_with(
                "; a private copy of a plot whose directory can't be removed isn't mapped"
            ),
        "{refused}"
    );
    assert_eq!(offset.stream_position().expect("the offset"), 0);
    std::fs::remove_file(&other).expect("removed");
    std::fs::remove_dir(directory_of).expect("removed");

    let mut copy =
        crate::results::private_copy(std::fs::File::open(&source).expect("opened"), |path| {
            std::fs::remove_file(path)
        })
        .expect("a private copy");
    copy.rewind().expect("rewound");
    let mut held = Vec::new();
    copy.read_to_end(&mut held).expect("read");
    assert_eq!(held, b"a plot");
}

/// A directory of the test's own, `name`, made empty.
fn scratch(name: &str) -> std::path::PathBuf {
    let base: std::path::PathBuf =
        std::env::var("TEST_TMPDIR").map_or_else(|_| std::env::temp_dir(), Into::into);
    let path = base.join(format!("{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("a directory");
    path
}

/// An operating point's raw plot of one vector, `v(<name>)`, of `value`.
fn point(name: &str, value: f64) -> Vec<u8> {
    raw_plot_bytes(
        "Operating Point",
        "real",
        &[(&format!("v({name})"), "voltage")],
        &[value],
        1,
    )
}

#[test]
fn analysis_outputs_match_seed_and_check_digest() {
    let session = PreparedSession {
        digest: "abc".to_string(),
        seed: 3,
        commands: vec!["op".to_string(), "op".to_string()],
        plot_prefixes: vec!["o".to_string(), "a".to_string()],
        ..Default::default()
    };
    let directory = scratch("decode_tests_analyses").join("abc");
    let (first, second, other) = (point("a", 1.0), point("b", 2.0), point("c", 3.0));
    write_session(
        &directory,
        "abc",
        &[
            ("3_1.raw", &second),
            ("4_0.raw", &other),
            ("3_0.raw", &first),
            ("readback_3", b"text"),
        ],
    );
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let files = unsafe { SessionFiles::open(&directory, "abc") }.expect("the session's files");
    let found = analysis_outputs(&session, &files).expect("the analyses' outputs");
    let first_vector = |name: &str| match files.plot(name).expect("its plot") {
        Some(Opened::Plot(plot)) => plot.vectors()[0].name.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        found
            .iter()
            .map(|a| (
                a.command.as_str(),
                a.plot_prefix.as_str(),
                a.name.as_str(),
                first_vector(&a.name)
            ))
            .collect::<Vec<_>>(),
        vec![
            ("op", "o", "3_0.raw", "v(a)".to_string()),
            ("op", "a", "3_1.raw", "v(b)".to_string())
        ]
    );
    let other_request = PreparedSession {
        digest: "abd".to_string(),
        ..session.clone()
    };
    assert_eq!(
        analysis_outputs(&other_request, &files).map(|_| ()),
        Err(crate::results::Unread::Data(
            "the result of abc, where abd's is expected".to_string()
        ))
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
    let decoded =
        decode_analysis("op", "operating point", &plot(&complete), &lookup).expect("decoded");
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
    let err = decode_analysis("op", "operating point", &plot(&missing_long_net), &lookup)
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
    let err = decode_analysis(
        "op",
        "operating point",
        &plot(&missing_long_source),
        &lookup,
    )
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
    let err = decode_analysis("op", "operating point", &plot(&missing_long_probe), &lookup)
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
    // casing; the decoder takes the later columns of a name after
    // lowercasing, and its sweep the last of variable 0's name.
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
    let decoded =
        decode_analysis("ac dec 1 1 2", "ac analysis", &plot(&raw), &lookup).expect("decoded");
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

/// A pool's results, each a session's files, as `Results` gives them: a
/// session's own, of its digest; a member of a session of several, its own
/// outputs under their own names and the shared ones under theirs, of the
/// session's files, which nothing copies; and why one isn't given apart, of
/// the data or of the machine.
#[test]
fn results_give_a_sessions_files_and_a_members_own() {
    use preparation_rust_proto::ledare::spec::CombinedSession;

    use crate::results::{Results, Unread};

    let directory = scratch("decode_tests_results");
    let mismatch = scratch("decode_tests_results_mismatch");
    let (a, b, c) = (point("a", 1.0), point("b", 2.0), point("c", 3.0));
    write_session(
        &directory.join("t"),
        "t",
        &[
            ("0_0.raw", &a),
            ("0_1.raw", &b),
            ("0_devices.show", b"listed"),
        ],
    );
    write_session(
        &directory.join("s"),
        "s",
        &[
            ("m0_0_0.raw", &a),
            ("m1_0_0.raw", &b),
            ("m1_0_devices.show", b"of b"),
            ("0_shared.raw", &c),
            ("stress_0.show", b"shared"),
        ],
    );
    write_session(&mismatch.join("t"), "t", &[("0_0.raw", &c)]);
    write_session(&directory.join("y"), "z", &[]);
    std::fs::create_dir_all(directory.join("x")).expect("a directory");
    std::fs::write(directory.join("x").join("session.binpb"), b"\xff").expect("written");
    std::fs::create_dir_all(directory.join("d").join("session.binpb")).expect("a directory");
    let combined = [CombinedSession {
        digest: "s".to_string(),
        members: vec!["a".to_string(), "b".to_string()],
        shared_outputs: vec!["0_shared.raw".to_string(), "stress_0.show".to_string()],
        ..Default::default()
    }];
    // SAFETY: the test's own directories, which nothing else writes while it reads them.
    let found = unsafe { Results::new(vec![directory.clone()], vec![mismatch.clone()], &combined) };
    let value = |files: &SessionFiles, name: &str| -> Option<f64> {
        let Opened::Plot(plot) = files.plot(name).expect("a plot")? else {
            return None;
        };
        match plot.vector(0).expect("its vector") {
            waveforms_read::Values::Real(series) => Some(series.to_vec()[0]),
            waveforms_read::Values::Complex { .. } => None,
        }
    };

    // A session's own files.
    let own = found.result("t", false).expect("t's files");
    assert_eq!(own.digest(), "t");
    assert_eq!(value(&own, "0_0.raw"), Some(1.0));
    assert_eq!(value(&own, "0_9.raw"), None);
    assert_eq!(own.text("0_devices.show"), Some(&b"listed"[..]));
    assert_eq!(
        own.names(),
        Ok(vec![
            "0_0.raw".to_string(),
            "0_1.raw".to_string(),
            "0_devices.show".to_string()
        ])
    );
    // With the models that deal mismatch, those of their own directories.
    let dealt = found.result("t", true).expect("t's files with mismatch");
    assert_eq!(value(&dealt, "0_0.raw"), Some(3.0));

    // A member's own, without their prefix, and the shared ones.
    let second = found.result("b", false).expect("b's files");
    assert_eq!(second.digest(), "b");
    assert_eq!(second.directory(), directory.join("s"));
    assert_eq!(value(&second, "0_0.raw"), Some(2.0));
    assert_eq!(value(&second, "0_shared.raw"), Some(3.0));
    assert_eq!(second.text("0_devices.show"), Some(&b"of b"[..]));
    assert_eq!(second.text("stress_0.show"), Some(&b"shared"[..]));
    assert_eq!(
        second.names(),
        Ok(vec![
            "0_0.raw".to_string(),
            "0_devices.show".to_string(),
            "0_shared.raw".to_string(),
            "stress_0.show".to_string()
        ])
    );
    let first = found.result("a", false).expect("a's files");
    assert_eq!(value(&first, "0_0.raw"), Some(1.0));
    assert_eq!(first.text("0_devices.show"), None);
    assert_eq!(
        first.texts().into_keys().collect::<Vec<_>>(),
        vec!["stress_0.show".to_string()]
    );

    // Why one isn't given.
    assert_eq!(
        found.result("u", true),
        Err(Unread::Data(
            "missing simulation result u with the models that deal mismatch".to_string()
        ))
    );
    assert_eq!(
        found.result("y", false),
        Err(Unread::Data("result identity mismatch for y".to_string()))
    );
    assert!(matches!(
        found.result("x", false),
        Err(Unread::Data(why)) if why.starts_with(&format!("{}: ", directory.join("x").join("session.binpb").display()))
    ));
    assert!(matches!(found.result("d", false), Err(Unread::Io(_))));
    // A name that isn't one entry's leads out of no directory: the data's.
    for (name, file) in [
        ("../t/0_1.raw", "../t/0_1.arrow"),
        ("x/0_1.raw", "x/0_1.arrow"),
    ] {
        assert_eq!(
            own.plot_path(name).map(|_| ()),
            Err(Unread::Data(format!(
                "{} isn't the name of a plot's file",
                ledare_literals::quoted(file)
            )))
        );
    }
    for digest in ["../t", "..", ".", ""] {
        assert_eq!(
            found.result(digest, false).map(|_| ()),
            Err(Unread::Data(format!(
                "{} isn't a session's digest",
                ledare_literals::quoted(digest)
            )))
        );
    }
    // A plot's file that isn't one that the kernel writes is the data's,
    // in words that name no path.
    std::fs::write(directory.join("t").join("0_1.arrow"), b"ARROW1").expect("written");
    assert_eq!(
        own.plot("0_1.raw").map(|_| ()),
        Err(Unread::Data(
            "0_1.raw of t doesn't read as a plot: the file is 6 bytes, too short for an \
             Arrow file: cut short?"
                .to_string()
        ))
    );

    // Each analysis's output of a planned session, as `analysis_outputs`
    // gives it, and its refusal of a seed that the session didn't save.
    let session = PreparedSession {
        digest: "t".to_string(),
        seed: 3,
        commands: vec!["op".to_string()],
        plot_prefixes: vec!["operating point".to_string()],
        ..Default::default()
    };
    assert_eq!(
        analysis_outputs(&session, &own).map(|_| ()),
        Err(Unread::Data("t has no output 3_0.raw".to_string()))
    );
    std::fs::remove_dir_all(directory).expect("removed");
    std::fs::remove_dir_all(mismatch).expect("removed");
}
