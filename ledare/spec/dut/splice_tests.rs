// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `splice`: CLI parsing, instance swapping, unplaced fields,
//! module/annotation collision checks, intents clearing and top re-hashing,
//! stress same-scale checking & multi-placement finger aggregation (including
//! passive-only children ignored), report records and resting words.

use buffa::MessageField;
use circuit_rust_proto::ledare::{
    Cards, Connection, Device, Instance, Intent, Module, Mosfet, Netlist, Package, Port,
    SymmetryPair, cards, device, intent, module,
};
use compile_rust_proto::ledare::sim as compile;
use declarations_rust_proto::ledare::procedural::{
    Declarations, Instance as DeclaredInstance, Part, part,
};
use dut_rust_proto::ledare::dut::{BlockUnderTest, Coupling};
use lvs_report_rust_proto::ledare::LvsReport;
use pdk_rust_proto::ledare::{DeviceClass, MosfetCell, Pdk};
use quantity_rust_proto::ledare::Quantity;
use spec_report_rust_proto::ledare::{ChosenMismatch, ChosenStress, SpecReport, spec_report};

use super::*;

fn test_pdk(pdk: &str) -> Pdk {
    let (nmos, pmos) = match pdk {
        "sky130A" => ("sky130_fd_pr__nfet_01v8", "sky130_fd_pr__pfet_01v8"),
        _ => ("nfet_03v3", "pfet_03v3"),
    };
    Pdk {
        name: pdk.to_owned(),
        device_classes: vec![DeviceClass {
            name: "core".to_owned(),
            nmos: MessageField::some(MosfetCell {
                cell: nmos.to_owned(),
                ..Default::default()
            }),
            pmos: MessageField::some(MosfetCell {
                cell: pmos.to_owned(),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn port(name: &str) -> Port {
    Port {
        name: name.to_owned(),
        ..Default::default()
    }
}

fn conn(port: &str, net: &str) -> Connection {
    Connection {
        port: port.to_owned(),
        net: net.to_owned(),
        ..Default::default()
    }
}

fn mos_device(name: &str, d: &str, g: &str, s: &str, b: &str) -> Device {
    Device {
        name: name.to_owned(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.to_owned(),
            g: g.to_owned(),
            s: s.to_owned(),
            b: b.to_owned(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn schematic_child_module(name: &str, ports: &[&str], with_mos: bool) -> Module {
    let devices = if with_mos {
        vec![mos_device("M1", "y", "a", "gnd", "gnd")]
    } else {
        vec![]
    };
    Module {
        name: name.to_owned(),
        kind: module::Kind::MANUFACTURABLE.into(),
        ports: ports.iter().map(|p| port(p)).collect(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: ports.iter().map(|p| (*p).to_owned()).collect(),
            devices,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn cards_module_with_cell(name: &str, ports: &[&str], card_name: &str, cell: &str) -> Module {
    Module {
        name: name.to_owned(),
        kind: module::Kind::MANUFACTURABLE.into(),
        ports: ports.iter().map(|p| port(p)).collect(),
        body: Some(module::Body::Cards(Box::new(Cards {
            cards: vec![cards::Card {
                name: card_name.to_owned(),
                element: Some(cards::card::Element::Device(Box::new(cards::Device {
                    cell: cell.to_owned(),
                    nets: ports.iter().map(|p| (*p).to_owned()).collect(),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn passive_cards_module(name: &str, ports: &[&str]) -> Module {
    Module {
        name: name.to_owned(),
        kind: module::Kind::MANUFACTURABLE.into(),
        ports: ports.iter().map(|p| port(p)).collect(),
        body: Some(module::Body::Cards(Box::new(Cards {
            cards: vec![
                cards::Card {
                    name: "X0".to_owned(),
                    element: Some(cards::card::Element::Device(Box::new(cards::Device {
                        cell: "cap_mim_2f0fF".to_owned(),
                        nets: vec![ports[0].to_owned(), ports[1].to_owned()],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                cards::Card {
                    name: "C0".to_owned(),
                    element: Some(cards::card::Element::Capacitor(Box::new(cards::Ideal {
                        nets: vec![ports[0].to_owned(), ports[1].to_owned()],
                        value: "10f".to_owned(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn stress_record(fingers: i32, declined: bool, own_scale: f64) -> ChosenStress {
    ChosenStress {
        estimate: "estimated_diffusion_stress".to_owned(),
        phrase: "diffusion's stress".to_owned(),
        firmness: "the PDK package's rough estimate".to_owned(),
        estimated: "the PDK package's roughly estimated".to_owned(),
        basis: "another PDK's figure".to_owned(),
        source: "SKY130's coefficients".to_owned(),
        missing: "gf180mcuD publishes none".to_owned(),
        fingers,
        declined,
        own_scale,
        ..Default::default()
    }
}

#[allow(clippy::too_many_arguments)]
fn make_extracted_child(
    pdk: &str,
    target: &str,
    schematic_top: &str,
    extracted_top: &str,
    ports: &[&str],
    stress_scale: Option<f64>,
    stressed: Vec<ChosenStress>,
    resting: Vec<String>,
    gds_sha: &str,
) -> BlockUnderTest {
    let sch_mod = schematic_child_module(schematic_top, ports, !stressed.is_empty());
    let sch_pkg = Package {
        top: schematic_top.to_owned(),
        modules: vec![sch_mod],
        ..Default::default()
    };
    let cell = if pdk == "sky130A" {
        "sky130_fd_pr__nfet_01v8"
    } else {
        "nfet_03v3"
    };
    let ext_mod = cards_module_with_cell(extracted_top, ports, "X0", cell);
    let dut_pkg = Package {
        top: extracted_top.to_owned(),
        modules: vec![ext_mod],
        ..Default::default()
    };
    let annotated = compile::Annotated {
        module: extracted_top.to_owned(),
        stress_scale,
        schematic: MessageField::some(sch_pkg.clone()),
        places: MessageField::some(compile::Places {
            places: vec![compile::Place {
                device: "X0".to_owned(),
                polarity: "nmos".to_owned(),
                instance: "M1".to_owned(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    BlockUnderTest {
        pdk: MessageField::some(test_pdk(pdk)),
        dut: MessageField::some(compile::Fixture {
            testbench: MessageField::some(dut_pkg),
            annotated: vec![annotated],
            ..Default::default()
        }),
        schematic: MessageField::some(sch_pkg),
        report: MessageField::some(SpecReport {
            block: target.to_owned(),
            pdk: pdk.to_owned(),
            module: extracted_top.to_owned(),
            netlist: spec_report::Netlist::EXTRACTED.into(),
            lvs: MessageField::some(LvsReport {
                cell: schematic_top.to_owned(),
                gds_sha256: gds_sha.to_owned(),
                netlists_match: true,
                properties_match: true,
                ..Default::default()
            }),
            resting,
            stressed,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn make_buffer_parent(pdk: &str, with_own_mos: bool) -> (BlockUnderTest, Declarations) {
    let inv1 = schematic_child_module("inverter_1111", &["a", "y", "vdd", "gnd"], true);
    let inv2 = schematic_child_module("inverter_2222", &["a", "y", "vdd", "gnd"], true);
    let mut devices = Vec::new();
    if with_own_mos {
        devices.push(mos_device("MTOP", "mid", "a", "gnd", "gnd"));
    }
    let top = Module {
        name: "buffer_aaaa".to_owned(),
        kind: module::Kind::MANUFACTURABLE.into(),
        ports: vec![port("a"), port("y"), port("vdd"), port("gnd")],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "a".to_owned(),
                "mid".to_owned(),
                "y".to_owned(),
                "vdd".to_owned(),
                "gnd".to_owned(),
            ],
            devices,
            instances: vec![
                Instance {
                    name: "X1".to_owned(),
                    module: "inverter_1111".to_owned(),
                    connections: vec![
                        conn("a", "a"),
                        conn("y", "mid"),
                        conn("vdd", "vdd"),
                        conn("gnd", "gnd"),
                    ],
                    ..Default::default()
                },
                Instance {
                    name: "X2".to_owned(),
                    module: "inverter_2222".to_owned(),
                    connections: vec![
                        conn("a", "mid"),
                        conn("y", "y"),
                        conn("vdd", "vdd"),
                        conn("gnd", "gnd"),
                    ],
                    ..Default::default()
                },
            ],
            intents: vec![Intent {
                kind: Some(intent::Kind::Symmetry(Box::new(SymmetryPair {
                    a: "X1".to_owned(),
                    b: "X2".to_owned(),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let pkg = Package {
        top: "buffer_aaaa".to_owned(),
        modules: vec![top, inv1, inv2],
        ..Default::default()
    };
    let mut coupling = BTreeMap::new();
    coupling.insert(
        "mid".to_owned(),
        Coupling {
            aggressors: BTreeMap::from([(
                "a".to_owned(),
                Quantity {
                    value: Some(0.0),
                    unit: Some("F".to_owned()),
                    ..Default::default()
                },
            )]),
            ..Default::default()
        },
    );
    let parent = BlockUnderTest {
        pdk: MessageField::some(test_pdk(pdk)),
        dut: MessageField::some(compile::Fixture {
            testbench: MessageField::some(pkg.clone()),
            ..Default::default()
        }),
        parameters: vec![1, 2, 3],
        requirements: vec![4, 5, 6],
        schematic: MessageField::some(pkg),
        coupling,
        mismatches: vec![ChosenMismatch {
            estimate: "estimated_resistor_mismatch".to_owned(),
            ..Default::default()
        }],
        report: MessageField::some(SpecReport {
            block: "//blocks/buffer:buffer_ext".to_owned(),
            pdk: pdk.to_owned(),
            module: "buffer_aaaa".to_owned(),
            netlist: spec_report::Netlist::SCHEMATIC.into(),
            resting: vec![
                "without the PDK package's rough estimate of the diffusion's stress".to_owned(),
            ],
            ..Default::default()
        }),
        ..Default::default()
    };
    let decls = Declarations {
        module: "buffer".to_owned(),
        parts: vec![
            Part {
                name: "X1".to_owned(),
                part: Some(part::Part::Instance(Box::new(DeclaredInstance {
                    child: "first".to_owned(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Part {
                name: "X2".to_owned(),
                part: Some(part::Part::Instance(Box::new(DeclaredInstance {
                    child: "second".to_owned(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    (parent, decls)
}

#[test]
fn parse_args_validates_flags_and_sorts_children() {
    let args = parse_args([
        "--parent=p.binpb".to_owned(),
        "--declarations=d.binpb".to_owned(),
        "--child=second|extracted|//b:inv2|c2.binpb".to_owned(),
        "--child=first|extracted|//b:inv1|c1.binpb".to_owned(),
        "--out=out.binpb".to_owned(),
    ])
    .unwrap();
    assert_eq!(args.children.len(), 2);
    assert_eq!(args.children[0].field, "first");
    assert_eq!(args.children[1].field, "second");

    // Refuses unsupported forms and duplicate fields.
    assert!(
        parse_child_arg("first|reduced|//b:inv|c.binpb")
            .unwrap_err()
            .to_string()
            .contains("unsupported child form")
    );
    assert!(
        parse_args([
            "--parent=p.binpb".to_owned(),
            "--declarations=d.binpb".to_owned(),
            "--child=first|extracted|//b:inv1|c1.binpb".to_owned(),
            "--child=first|extracted|//b:inv1|c1.binpb".to_owned(),
            "--out=out.binpb".to_owned(),
        ])
        .unwrap_err()
        .to_string()
        .contains("more than once")
    );
}

#[test]
fn splices_both_extracted_children_drops_unused_clears_intents_and_aggregates_stress() {
    let (parent, decls) = make_buffer_parent("gf180mcuD", false);
    let c1 = ChildInput {
        field: "first".to_owned(),
        target: "//blocks/inverter:inverter".to_owned(),
        block: make_extracted_child(
            "gf180mcuD",
            "//blocks/inverter:inverter",
            "inverter_1111",
            "inverter_1111_extracted",
            &["a", "y", "vdd", "gnd"],
            Some(1.0),
            vec![stress_record(2, false, 0.0)],
            vec!["with the PDK package's rough estimate of the diffusion's stress".to_owned()],
            "sha111",
        ),
    };
    let c2 = ChildInput {
        field: "second".to_owned(),
        target: "//blocks/buffer:inverter_x3".to_owned(),
        block: make_extracted_child(
            "gf180mcuD",
            "//blocks/buffer:inverter_x3",
            "inverter_2222",
            "inverter_2222_extracted",
            &["a", "y", "vdd", "gnd"],
            Some(1.0),
            vec![stress_record(6, false, 0.0)],
            vec!["with the PDK package's rough estimate of the diffusion's stress".to_owned()],
            "sha222",
        ),
    };

    let out = splice(parent.clone(), &decls, &[c1, c2]).unwrap();
    let pkg = out.dut.testbench.as_option().unwrap();
    // Re-hashed top name starts with "buffer_" and differs from schematic top.
    assert!(pkg.top.starts_with("buffer_"));
    assert_eq!(pkg.top.len(), "buffer_".len() + 12);
    assert_ne!(pkg.top, "buffer_aaaa");

    // Unreachable schematic inverter modules were dropped; extracted modules came along.
    let names: BTreeSet<&str> = pkg.modules.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(
        names,
        BTreeSet::from([
            pkg.top.as_str(),
            "inverter_1111_extracted",
            "inverter_2222_extracted",
        ])
    );

    // Spliced top cleared intents and swapped both instances.
    let top = dut_records::top_module(pkg).unwrap();
    let Some(module::Body::Netlist(netlist)) = &top.body else {
        panic!("expected netlist top");
    };
    assert!(netlist.intents.is_empty());
    let inst_mods: BTreeMap<&str, &str> = netlist
        .instances
        .iter()
        .map(|i| (i.name.as_str(), i.module.as_str()))
        .collect();
    assert_eq!(
        inst_mods,
        BTreeMap::from([
            ("X1", "inverter_1111_extracted"),
            ("X2", "inverter_2222_extracted"),
        ])
    );

    // Annotations preserved whole (including places and schematic).
    assert_eq!(out.dut.annotated.len(), 2);
    assert!(
        out.dut
            .annotated
            .iter()
            .all(|a| a.places.is_set() && a.schematic.is_set())
    );

    // What stays: schematic, parameters, requirements, mismatches, coupling.
    assert_eq!(out.schematic, parent.schematic);
    assert_eq!(out.parameters, parent.parameters);
    assert_eq!(out.requirements, parent.requirements);
    assert_eq!(out.mismatches, parent.mismatches);
    assert_eq!(out.coupling, parent.coupling);
    assert!(!out.area.is_set());
    assert!(!out.width.is_set());

    // Report records.
    let report = out.report.as_option().unwrap();
    assert_eq!(
        report.netlist,
        EnumValue::from(spec_report::Netlist::SCHEMATIC)
    );
    assert_eq!(report.module, pkg.top);
    assert!(!report.lvs.is_set());
    assert_eq!(report.child_forms.len(), 2);
    assert_eq!(report.child_forms[0].field, "first");
    assert_eq!(report.child_forms[0].lvs_gds_sha256, "sha111");
    assert_eq!(report.child_forms[1].field, "second");
    assert_eq!(report.child_forms[1].lvs_gds_sha256, "sha222");

    // No schematic MOSFETs remain, so parent's "without ..." resting is dropped.
    assert_eq!(
        report.resting,
        vec![
            "with first and second as extracted from their layouts; the wiring between buffer's \
             children isn't drawn",
            "first: with the PDK package's rough estimate of the diffusion's stress",
            "second: with the PDK package's rough estimate of the diffusion's stress",
        ]
    );

    // Stress aggregated across both children with sorted targets.
    assert_eq!(report.stressed.len(), 1);
    assert_eq!(report.stressed[0].fingers, 8);
    assert_eq!(
        report.stressed[0].children,
        vec!["//blocks/buffer:inverter_x3", "//blocks/inverter:inverter"]
    );
}

#[test]
fn partial_splice_keeps_unswapped_child_and_parent_schematic_resting() {
    let (parent, decls) = make_buffer_parent("gf180mcuD", false);
    let c1 = ChildInput {
        field: "first".to_owned(),
        target: "//blocks/inverter:inverter".to_owned(),
        block: make_extracted_child(
            "gf180mcuD",
            "//blocks/inverter:inverter",
            "inverter_1111",
            "inverter_1111_extracted",
            &["a", "y", "vdd", "gnd"],
            Some(1.0),
            vec![stress_record(2, false, 0.0)],
            vec!["with the PDK package's rough estimate of the diffusion's stress".to_owned()],
            "sha111",
        ),
    };
    let out = splice(parent, &decls, &[c1]).unwrap();
    let pkg = out.dut.testbench.as_option().unwrap();
    let names: BTreeSet<&str> = pkg.modules.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(
        names,
        BTreeSet::from([pkg.top.as_str(), "inverter_1111_extracted", "inverter_2222",])
    );
    // Unswapped inverter_2222 still has a schematic MOSFET, so parent resting stays.
    let report = out.report.as_option().unwrap();
    assert_eq!(
        report.resting,
        vec![
            "with first as extracted from its layout; the wiring between buffer's children isn't \
             drawn",
            "without the PDK package's rough estimate of the diffusion's stress",
            "first: with the PDK package's rough estimate of the diffusion's stress",
        ]
    );
}

#[test]
fn unplaced_field_swaps_nothing_and_records_unplaced() {
    let (parent, decls) = make_buffer_parent("gf180mcuD", false);
    let unused = ChildInput {
        field: "unused".to_owned(),
        target: "//blocks/other:other".to_owned(),
        block: make_extracted_child(
            "gf180mcuD",
            "//blocks/other:other",
            "other_9999",
            "other_9999_extracted",
            &["a", "y"],
            Some(0.5),
            vec![stress_record(10, false, 0.5)],
            vec!["resting of unused".to_owned()],
            "sha999",
        ),
    };
    let out = splice(parent, &decls, &[unused]).unwrap();
    let pkg = out.dut.testbench.as_option().unwrap();
    assert!(!pkg.modules.iter().any(|m| m.name == "other_9999_extracted"));
    let report = out.report.as_option().unwrap();
    assert!(report.stressed.is_empty());
    assert_eq!(report.child_forms.len(), 1);
    assert!(report.child_forms[0].unplaced);
    assert!(report.child_forms[0].module.is_empty());
    assert_eq!(
        report.resting[0],
        "with unused stated as extracted, not placed; the wiring between buffer's children isn't \
         drawn"
    );
}

#[test]
fn refuses_mismatched_source_schematic_top() {
    let (parent, decls) = make_buffer_parent("sky130A", false);
    let wrong = ChildInput {
        field: "first".to_owned(),
        target: "//blocks/inverter:other".to_owned(),
        block: make_extracted_child(
            "sky130A",
            "//blocks/inverter:other",
            "inverter_wrong",
            "inverter_wrong_extracted",
            &["a", "y", "vdd", "gnd"],
            None,
            vec![],
            vec![],
            "sha",
        ),
    };
    let err = splice(parent, &decls, &[wrong]).unwrap_err().to_string();
    assert!(err.contains("first"), "{err}");
    assert!(err.contains("inverter_1111"), "{err}");
    assert!(err.contains("inverter_wrong"), "{err}");
}

#[test]
fn refuses_port_mismatch_on_swapped_instance() {
    let (parent, decls) = make_buffer_parent("sky130A", false);
    let bad_ports = ChildInput {
        field: "first".to_owned(),
        target: "//blocks/inverter:inverter".to_owned(),
        block: make_extracted_child(
            "sky130A",
            "//blocks/inverter:inverter",
            "inverter_1111",
            "inverter_1111_extracted",
            &["a", "out", "vdd", "gnd"],
            None,
            vec![],
            vec![],
            "sha",
        ),
    };
    let err = splice(parent, &decls, &[bad_ports])
        .unwrap_err()
        .to_string();
    assert!(err.contains("ports do not match"), "{err}");
    assert!(err.contains("out"), "{err}");
    assert!(err.contains("y"), "{err}");
}

#[test]
fn duplicate_module_allowed_when_equal_and_refused_when_different() {
    let (mut parent, decls) = make_buffer_parent("sky130A", false);
    // Point X2 to the same schematic module inverter_1111 too.
    if let Some(module::Body::Netlist(ref mut nl)) = parent
        .dut
        .as_option_mut()
        .unwrap()
        .testbench
        .as_option_mut()
        .unwrap()
        .modules[0]
        .body
    {
        nl.instances[1].module = "inverter_1111".to_owned();
    }
    let ext = make_extracted_child(
        "sky130A",
        "//blocks/inverter:inverter",
        "inverter_1111",
        "inverter_1111_extracted",
        &["a", "y", "vdd", "gnd"],
        Some(1.0),
        vec![stress_record(3, false, 0.0)],
        vec![],
        "sha1",
    );
    let c1 = ChildInput {
        field: "first".to_owned(),
        target: "//blocks/inverter:inverter".to_owned(),
        block: ext.clone(),
    };
    let c2 = ChildInput {
        field: "second".to_owned(),
        target: "//blocks/inverter:inverter".to_owned(),
        block: ext.clone(),
    };
    // Identical module and annotations deduplicate cleanly; fingers sum over both placements
    // and target label is deduplicated.
    let ok = splice(parent.clone(), &decls, &[c1.clone(), c2]).unwrap();
    assert_eq!(ok.dut.annotated.len(), 1);
    let report = ok.report.as_option().unwrap();
    assert_eq!(report.stressed[0].fingers, 6);
    assert_eq!(
        report.stressed[0].children,
        vec!["//blocks/inverter:inverter"]
    );

    // Different Annotated (different places) on same module name is refused.
    let mut diff_ann = ext;
    diff_ann.dut.as_option_mut().unwrap().annotated[0]
        .places
        .as_option_mut()
        .unwrap()
        .places[0]
        .device = "X99".to_owned();
    let c2_diff = ChildInput {
        field: "second".to_owned(),
        target: "//blocks/inverter:other_layout".to_owned(),
        block: diff_ann,
    };
    let err = splice(parent, &decls, &[c1, c2_diff])
        .unwrap_err()
        .to_string();
    assert!(err.contains("inverter_1111_extracted"), "{err}");
    assert!(err.contains("first"), "{err}");
    assert!(err.contains("second"), "{err}");
}

#[test]
fn stress_check_refuses_differing_mosfet_scales_but_ignores_passive_only_child() {
    let (parent, decls) = make_buffer_parent("gf180mcuD", false);
    let mos_half = ChildInput {
        field: "first".to_owned(),
        target: "//blocks/inverter:inv_half".to_owned(),
        block: make_extracted_child(
            "gf180mcuD",
            "//blocks/inverter:inv_half",
            "inverter_1111",
            "inverter_1111_extracted",
            &["a", "y", "vdd", "gnd"],
            Some(0.5),
            vec![stress_record(4, false, 0.5)],
            vec![],
            "sha1",
        ),
    };
    let mos_full = ChildInput {
        field: "second".to_owned(),
        target: "//blocks/buffer:inverter_x3".to_owned(),
        block: make_extracted_child(
            "gf180mcuD",
            "//blocks/buffer:inverter_x3",
            "inverter_2222",
            "inverter_2222_extracted",
            &["a", "y", "vdd", "gnd"],
            Some(1.0),
            vec![stress_record(6, false, 0.0)],
            vec![],
            "sha2",
        ),
    };
    let err = splice(parent.clone(), &decls, &[mos_half.clone(), mos_full])
        .unwrap_err()
        .to_string();
    assert!(err.contains("disagree on stress estimate"), "{err}");
    assert!(err.contains("first"), "{err}");
    assert!(err.contains("second"), "{err}");

    // Passive-only child carries stress_scale = Some(1.0) on Annotated and has
    // only passive cards (no PDK MOSFET X cards): must succeed alongside a 0.5
    // MOSFET child.
    let mut passive_block = make_extracted_child(
        "gf180mcuD",
        "//blocks/cdac:cdac",
        "inverter_2222",
        "cdac_2222_extracted",
        &["a", "y", "vdd", "gnd"],
        Some(1.0),
        vec![],
        vec![],
        "sha_cdac",
    );
    passive_block
        .dut
        .as_option_mut()
        .unwrap()
        .testbench
        .as_option_mut()
        .unwrap()
        .modules = vec![passive_cards_module(
        "cdac_2222_extracted",
        &["a", "y", "vdd", "gnd"],
    )];
    let passive = ChildInput {
        field: "second".to_owned(),
        target: "//blocks/cdac:cdac".to_owned(),
        block: passive_block,
    };
    let ok = splice(parent.clone(), &decls, &[mos_half.clone(), passive]).unwrap();
    let report = ok.report.as_option().unwrap();
    assert_eq!(report.stressed.len(), 1);
    assert_eq!(report.stressed[0].own_scale, 0.5);
    assert_eq!(report.stressed[0].fingers, 4);
    assert_eq!(
        report.stressed[0].children,
        vec!["//blocks/inverter:inv_half"]
    );

    // MOSFET-bearing child with zero stress-eligible fingers (sa=sb=0, so
    // `report.stressed` is empty while `Annotated.stress_scale = Some(1.0)` is
    // still written onto its MOSFET X card) must be REFUSED beside a 0.5 child.
    let mos_zero_fingers_default = ChildInput {
        field: "second".to_owned(),
        target: "//blocks/inverter:inv_zero_fingers".to_owned(),
        block: make_extracted_child(
            "gf180mcuD",
            "//blocks/inverter:inv_zero_fingers",
            "inverter_2222",
            "inverter_2222_extracted",
            &["a", "y", "vdd", "gnd"],
            Some(1.0),
            vec![],
            vec![],
            "sha_zero",
        ),
    };
    let err = splice(
        parent.clone(),
        &decls,
        &[mos_half.clone(), mos_zero_fingers_default.clone()],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("disagree on MOSFET stress scale"), "{err}");
    assert!(err.contains("ledare_stress=0.5"), "{err}");
    assert!(err.contains("ledare_stress=1"), "{err}");

    // Same zero-eligible-finger MOSFET child at scale 1.0 beside a default-1.0
    // MOSFET child with 4 eligible fingers succeeds, preserving fingers = 4.
    let mos_default_four = ChildInput {
        field: "first".to_owned(),
        target: "//blocks/inverter:inv_default".to_owned(),
        block: make_extracted_child(
            "gf180mcuD",
            "//blocks/inverter:inv_default",
            "inverter_1111",
            "inverter_1111_extracted",
            &["a", "y", "vdd", "gnd"],
            Some(1.0),
            vec![stress_record(4, false, 0.0)],
            vec![],
            "sha_def",
        ),
    };
    let ok = splice(
        parent.clone(),
        &decls,
        &[mos_default_four.clone(), mos_zero_fingers_default],
    )
    .unwrap();
    let report = ok.report.as_option().unwrap();
    assert_eq!(report.stressed.len(), 1);
    assert_eq!(report.stressed[0].fingers, 4);
    assert_eq!(report.stressed[0].own_scale, 0.0);

    // Default 1 (`own_scale = 0.0`) beside explicit 1 (`own_scale = 1.0`)
    // write the same numeric scale (`ledare_stress=1`) and must succeed in both
    // field orders, summing fingers and normalizing to default 1.
    let mos_explicit_one = ChildInput {
        field: "second".to_owned(),
        target: "//blocks/inverter:inv_explicit_one".to_owned(),
        block: make_extracted_child(
            "gf180mcuD",
            "//blocks/inverter:inv_explicit_one",
            "inverter_2222",
            "inverter_2222_extracted",
            &["a", "y", "vdd", "gnd"],
            Some(1.0),
            vec![stress_record(6, false, 1.0)],
            vec![],
            "sha_one",
        ),
    };
    let ok = splice(
        parent.clone(),
        &decls,
        &[mos_default_four, mos_explicit_one.clone()],
    )
    .unwrap();
    let report = ok.report.as_option().unwrap();
    assert_eq!(report.stressed.len(), 1);
    assert_eq!(report.stressed[0].fingers, 10);
    assert_eq!(report.stressed[0].own_scale, 0.0);
    assert_eq!(
        report.stressed[0].children,
        vec![
            "//blocks/inverter:inv_default",
            "//blocks/inverter:inv_explicit_one",
        ]
    );

    // Reverse order: explicit 1 in `first`, default 1 in `second`.
    let first_explicit_one = ChildInput {
        field: "first".to_owned(),
        target: "//blocks/inverter:inv_explicit_one".to_owned(),
        block: make_extracted_child(
            "gf180mcuD",
            "//blocks/inverter:inv_explicit_one",
            "inverter_1111",
            "inverter_1111_extracted",
            &["a", "y", "vdd", "gnd"],
            Some(1.0),
            vec![stress_record(6, false, 1.0)],
            vec![],
            "sha_one",
        ),
    };
    let second_default = ChildInput {
        field: "second".to_owned(),
        target: "//blocks/inverter:inv_default".to_owned(),
        block: make_extracted_child(
            "gf180mcuD",
            "//blocks/inverter:inv_default",
            "inverter_2222",
            "inverter_2222_extracted",
            &["a", "y", "vdd", "gnd"],
            Some(1.0),
            vec![stress_record(4, false, 0.0)],
            vec![],
            "sha_def",
        ),
    };
    let ok = splice(
        parent.clone(),
        &decls,
        &[first_explicit_one, second_default],
    )
    .unwrap();
    let report = ok.report.as_option().unwrap();
    assert_eq!(report.stressed.len(), 1);
    assert_eq!(report.stressed[0].fingers, 10);
    assert_eq!(report.stressed[0].own_scale, 0.0);

    // MOSFET child with Annotated.stress_scale = None beside one with Some(0.5)
    // is refused.
    let mos_none_scale = ChildInput {
        field: "second".to_owned(),
        target: "//blocks/inverter:inv_no_scale".to_owned(),
        block: make_extracted_child(
            "gf180mcuD",
            "//blocks/inverter:inv_no_scale",
            "inverter_2222",
            "inverter_2222_extracted",
            &["a", "y", "vdd", "gnd"],
            None,
            vec![],
            vec![],
            "sha_none",
        ),
    };
    let err = splice(parent, &decls, &[mos_half, mos_none_scale])
        .unwrap_err()
        .to_string();
    assert!(err.contains("disagree on MOSFET stress scale"), "{err}");
    assert!(err.contains("no stress scale"), "{err}");
}

#[test]
fn multi_placement_of_one_field_weights_stress_fingers() {
    let (mut parent, mut decls) = make_buffer_parent("gf180mcuD", false);
    // Both X1 and X2 come from field "first".
    if let Some(module::Body::Netlist(ref mut nl)) = parent
        .dut
        .as_option_mut()
        .unwrap()
        .testbench
        .as_option_mut()
        .unwrap()
        .modules[0]
        .body
    {
        nl.instances[1].module = "inverter_1111".to_owned();
    }
    decls.parts[1].part = Some(part::Part::Instance(Box::new(DeclaredInstance {
        child: "first".to_owned(),
        ..Default::default()
    })));
    let c1 = ChildInput {
        field: "first".to_owned(),
        target: "//blocks/inverter:inverter".to_owned(),
        block: make_extracted_child(
            "gf180mcuD",
            "//blocks/inverter:inverter",
            "inverter_1111",
            "inverter_1111_extracted",
            &["a", "y", "vdd", "gnd"],
            Some(1.0),
            vec![stress_record(2, false, 0.0)],
            vec![],
            "sha1",
        ),
    };
    let out = splice(parent, &decls, &[c1]).unwrap();
    let report = out.report.as_option().unwrap();
    assert_eq!(report.stressed[0].fingers, 4);
    assert_eq!(
        report.stressed[0].children,
        vec!["//blocks/inverter:inverter"]
    );
}

#[test]
fn refuses_declined_vs_default_stress_pdk_mismatch_and_failed_lvs() {
    let (parent, decls) = make_buffer_parent("gf180mcuD", false);
    let declined = ChildInput {
        field: "first".to_owned(),
        target: "//blocks/inverter:inv_declined".to_owned(),
        block: make_extracted_child(
            "gf180mcuD",
            "//blocks/inverter:inv_declined",
            "inverter_1111",
            "inverter_1111_extracted",
            &["a", "y", "vdd", "gnd"],
            Some(0.0),
            vec![stress_record(2, true, 0.0)],
            vec![],
            "sha1",
        ),
    };
    let default_stress = ChildInput {
        field: "second".to_owned(),
        target: "//blocks/buffer:inverter_x3".to_owned(),
        block: make_extracted_child(
            "gf180mcuD",
            "//blocks/buffer:inverter_x3",
            "inverter_2222",
            "inverter_2222_extracted",
            &["a", "y", "vdd", "gnd"],
            Some(1.0),
            vec![stress_record(6, false, 0.0)],
            vec![],
            "sha2",
        ),
    };
    let err = splice(parent.clone(), &decls, &[declined, default_stress])
        .unwrap_err()
        .to_string();
    assert!(err.contains("disagree on stress estimate"), "{err}");
    assert!(err.contains("declined"), "{err}");

    let wrong_pdk = ChildInput {
        field: "first".to_owned(),
        target: "//blocks/inverter:inverter".to_owned(),
        block: make_extracted_child(
            "sky130A",
            "//blocks/inverter:inverter",
            "inverter_1111",
            "inverter_1111_extracted",
            &["a", "y", "vdd", "gnd"],
            None,
            vec![],
            vec![],
            "sha1",
        ),
    };
    let err = splice(parent.clone(), &decls, &[wrong_pdk])
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("sky130A") && err.contains("gf180mcuD"),
        "{err}"
    );

    let mut bad_lvs = make_extracted_child(
        "gf180mcuD",
        "//blocks/inverter:inverter",
        "inverter_1111",
        "inverter_1111_extracted",
        &["a", "y", "vdd", "gnd"],
        Some(1.0),
        vec![],
        vec![],
        "sha1",
    );
    bad_lvs
        .report
        .as_option_mut()
        .unwrap()
        .lvs
        .as_option_mut()
        .unwrap()
        .properties_match = false;
    let err = splice(
        parent,
        &decls,
        &[ChildInput {
            field: "first".to_owned(),
            target: "//blocks/inverter:inverter".to_owned(),
            block: bad_lvs,
        }],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("LVS did not pass"), "{err}");
}
