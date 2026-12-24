// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of `lookup.rs` and `results.rs`: the probe walk (including dotted
//! nets and multi-level extracted SPICE blocks, of their text or of their
//! blocks' extractions), ground handling and the fixture's view. The
//! decoding of a stage's plots is stages_tests.rs's.

use buffa::{EnumValue, MessageField};
use circuit_rust_proto::ledare::{
    Connection, CurrentSource, Device, IdealResistor, Instance, Module, Netlist, Package, Port,
    SourceValue, VoltageSource, device, module, port,
};
use extraction_rust_proto::ledare::Extraction;
use extraction_rust_proto::ledare::extraction::{Card, OwnFill, Parasitic, Text, card};

use crate::compile;
use crate::lookup::{
    Lookup, LookupCache, Probed, base_fixture_view, fixture_view, insert_view_probe, probed,
    reading_probe,
};
use crate::protocol;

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
        body: Some(module::Body::Cards(Box::new(circuit_cards_testing::cards(
            spice,
        )))),
        ..Default::default()
    }
}

#[test]
fn ground_has_no_voltage_series_and_lookup_names_ground() {
    let package = bench_with_dut("vss", "halves", vec![schematic_halves()]);
    let fixture = fixture_of(package);
    let lookup = Lookup::for_fixture(&fixture, &[]).expect("lookup");
    assert_eq!(lookup.ground, "vss");
    assert_eq!(lookup.nets, vec!["in", "out"]);
    // Only voltage sources, never current sources.
    assert_eq!(lookup.sources, vec!["IN"]);
    assert!(lookup.probes.is_empty());
}

#[test]
fn probes_inside_extracted_block_at_multiple_levels() {
    let package = bench_with_dut("gnd", "top_extracted", vec![extracted_multilevel()]);

    assert_eq!(
        probed(&package, "DUT/mid").expect("level 1"),
        Probed {
            inside: vec!["DUT".to_string()],
            net: "mid".to_string(),
            vector: "v(xDUT.mid)".to_string(),
        }
    );
    assert_eq!(
        probed(&package, "DUT/X1/mid").expect("level 2"),
        Probed {
            inside: vec!["DUT".to_string(), "X1".to_string()],
            net: "mid".to_string(),
            vector: "v(xDUT.XX1.mid)".to_string(),
        }
    );
    assert_eq!(
        probed(&package, "DUT/X1/X2/tail").expect("level 3"),
        Probed {
            inside: vec!["DUT".to_string(), "X1".to_string(), "X2".to_string()],
            net: "tail".to_string(),
            vector: "v(xDUT.XX1.XX2.tail)".to_string(),
        }
    );
    assert_eq!(
        probed(&package, "DUT/X1/R1.b").expect("dotted net at level 2"),
        Probed {
            inside: vec!["DUT".to_string(), "X1".to_string()],
            net: "R1.b".to_string(),
            vector: "v(xDUT.XX1.R1.b)".to_string(),
        }
    );
    // Refusals matching simulator_test.py.
    assert!(
        probed(&package, "DUT/y")
            .expect_err("port refused")
            .contains("is a port of top_extracted")
    );
    assert!(
        probed(&package, "DUT/R0")
            .expect_err("element name refused")
            .contains("has no net 'R0'")
    );
    assert!(
        probed(&package, "DUT/X1/X2/nope")
            .expect_err("missing deep net refused")
            .contains("has no net 'X1/X2/nope'")
    );
    assert!(
        probed(&package, "out")
            .expect_err("top net refused")
            .contains("not inside an instance")
    );
    assert!(
        probed(&package, "DUT")
            .expect_err("instance refused")
            .contains("is an instance, not a net")
    );

    // Decode all multi-level probes from a raw plot, deduplicating repeats.
    let fixture = fixture_of(package);
    let probes = vec![
        "DUT/mid".to_string(),
        "DUT/X1/mid".to_string(),
        "DUT/X1/X2/tail".to_string(),
        "DUT/X1/R1.b".to_string(),
        "DUT/X1/X2/tail".to_string(),
    ];
    let mut cache = LookupCache::new();
    let lookup = cache
        .lookup("op", "bench", &fixture, &probes)
        .expect("cached lookup");
    assert_eq!(
        lookup
            .probes
            .iter()
            .map(|p| p.vector.as_str())
            .collect::<Vec<_>>(),
        [
            "v(xDUT.mid)",
            "v(xDUT.XX1.mid)",
            "v(xDUT.XX1.XX2.tail)",
            "v(xDUT.XX1.R1.b)"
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

/// A probe inside a module of an extraction's cards, as the block under test
/// writes one (ledare/circuit/cards.rs's `of_extraction`), is found among its
/// cards' nets, as of the same cards of a fixture.
#[test]
fn probes_inside_a_module_of_an_extractions_cards() {
    let mut module = extracted_multilevel();
    module.body = Some(module::Body::Cards(Box::new(
        circuit_cards::of_extraction(&multilevel_extraction()).unwrap(),
    )));
    let fixture = fixture_of(bench_with_dut("gnd", "top_extracted", vec![module]));
    let probes = ["DUT/mid", "DUT/X1/mid", "DUT/X1/X2/tail", "DUT/X1/R1.b"].map(String::from);
    let vectors = [
        "v(xDUT.mid)",
        "v(xDUT.XX1.mid)",
        "v(xDUT.XX1.XX2.tail)",
        "v(xDUT.XX1.R1.b)",
    ];
    let found = Lookup::for_fixture(&fixture, &probes).expect("lookup");
    assert_eq!(
        found
            .probes
            .iter()
            .map(|p| p.vector.as_str())
            .collect::<Vec<_>>(),
        vectors
    );
    let cached = LookupCache::new()
        .lookup("op", "bench", &fixture, &probes)
        .expect("cached lookup");
    assert_eq!(cached, found);
    // Which of its own nets and its schematic's terminals `DUT/X1/R1.b` names
    // only the schematic could tell, which this module of cards has none of:
    // it is the net that the cards hold. The runner's planning refuses a
    // `pin(...)` of it before any type runs (`reading_probe`).
    let view = fixture_view(&fixture, &probes).expect("view");
    assert_eq!(view.probes.len(), 4);
    assert!(view.probes.iter().all(|probe| !probe.reading));
    let unread = reading_probe(&fixture, "DUT/X1/R1.b", |_| Ok(None))
        .expect_err("a connection of no schematic");
    assert!(
        unread.contains("is a module of cards without its schematic"),
        "{unread}"
    );
    assert!(
        Lookup::for_fixture(&fixture, &["DUT/X1/nope".to_string()])
            .expect_err("missing net refused")
            .contains("has no net 'X1/nope'")
    );
    // The fixture's module of the same cards has the same nodes.
    let same = fixture_of(bench_with_dut(
        "gnd",
        "top_extracted",
        vec![extracted_multilevel()],
    ));
    assert_eq!(Lookup::for_fixture(&same, &probes).expect("lookup"), found);
}

#[test]
fn fixture_view_exposes_nets_ground_voltage_sources_and_sorted_probes() {
    let package = bench_with_dut("vss", "top_extracted", vec![extracted_multilevel()]);
    let fixture = fixture_of(package);
    let view = fixture_view(
        &fixture,
        &[
            "DUT/X1/X2/tail".to_string(),
            "DUT/mid".to_string(),
            "DUT/X1/mid".to_string(),
            "DUT/mid".to_string(),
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
            ("DUT/X1/X2/tail", vec!["DUT", "X1", "X2"], "tail"),
            ("DUT/X1/mid", vec!["DUT", "X1"], "mid"),
            ("DUT/mid", vec!["DUT"], "mid"),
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

/// A probe of a connection's form, as an author writes one, names a device's
/// terminal or an instance's port, whose voltage a type's simulations read
/// where it is named: the view marks it a reading, its instances and its
/// leaf whole, and refuses what the reading's walk refuses, before any type
/// runs (proposals/done/names_and_terminals.md, "Only what an author writes is
/// read so"). The net `R1.b`, which R1's terminal `b` names, is read so by its
/// terminal, of the same net before layout.
#[test]
fn fixture_view_marks_a_probe_of_a_connections_form_a_reading() {
    let fixture = fixture_of(bench_with_dut("gnd", "halves", vec![schematic_halves()]));
    let view = fixture_view(&fixture, &["DUT/R1.b".to_string(), "DUT/R1.b".to_string()])
        .expect("fixture view");
    assert_eq!(
        view.probes,
        [protocol::Probe {
            path: "DUT/R1.b".to_string(),
            inside: vec!["DUT".to_string()],
            net: "R1.b".to_string(),
            reading: true,
            ..Default::default()
        }]
    );
    let refused = fixture_view(&fixture, &["DUT/R1.q".to_string()]).expect_err("no terminal q");
    assert_eq!(
        refused,
        "reading 'DUT/R1.q': 'q' isn't a terminal of 'R1', whose terminals are a, b"
    );
    let refused = fixture_view(&fixture, &["DUT/R9.a".to_string()]).expect_err("no device R9");
    assert!(
        refused.starts_with("reading 'DUT/R9.a': halves has no device or instance 'R9'"),
        "{refused}"
    );
}

#[test]
fn fixture_view_refuses_invalid_probe_or_missing_ground() {
    let fixture = fixture_of(bench_with_dut("gnd", "halves", vec![schematic_halves()]));
    let missing = fixture_view(&fixture, &["DUT/nope".to_string()])
        .expect_err("missing probe must be refused");
    assert!(
        missing.contains("has no instance 'nope' or net 'nope'"),
        "{missing}"
    );
    let port =
        fixture_view(&fixture, &["DUT/a".to_string()]).expect_err("port probe must be refused");
    assert!(port.contains("'a' is a port of halves"), "{port}");
    let top_net = fixture_view(&fixture, &["out".to_string()])
        .expect_err("top-level net probe must be refused");
    assert!(top_net.contains("not inside an instance"), "{top_net}");

    let mut no_ground = bench_with_dut("gnd", "halves", vec![schematic_halves()]);
    no_ground.modules.last_mut().expect("top").ports.clear();
    let err = base_fixture_view(&fixture_of(no_ground)).expect_err("no ground");
    assert!(err.contains("must have one GROUND port"), "{err}");
}
