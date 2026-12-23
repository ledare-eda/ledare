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
        "--child=second|schematic|//b:buf|c2.binpb".to_owned(),
        "--child=first|extracted|//b:inv1|c1.binpb".to_owned(),
        "--out=out.binpb".to_owned(),
    ])
    .unwrap();
    assert_eq!(args.children.len(), 2);
    assert_eq!(args.children[0].field, "first");
    assert_eq!(args.children[0].form, FormKind::Extracted);
    assert_eq!(args.children[1].field, "second");
    assert_eq!(args.children[1].form, FormKind::Schematic);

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

fn extracted_child(field: &str, target: &str, block: BlockUnderTest) -> ChildInput {
    ChildInput {
        field: field.to_owned(),
        form: FormKind::Extracted,
        target: target.to_owned(),
        block,
    }
}

fn schematic_child(field: &str, target: &str, block: BlockUnderTest) -> ChildInput {
    ChildInput {
        field: field.to_owned(),
        form: FormKind::Schematic,
        target: target.to_owned(),
        block,
    }
}

/// Two targets whose circuits are one, a block and a variant of it, each keep
/// a module of their own, alike or not, and one target has one wherever it
/// stands.
#[test]
fn each_target_of_one_circuit_has_a_module_of_its_own() {
    let child = |field: &str, target: &str| {
        let mut block = make_extracted_child(
            "gf180mcuD",
            target,
            "inverter_1111",
            "inverter_extracted",
            &["a", "y", "vdd", "gnd"],
            Some(1.0),
            vec![],
            vec![],
            "sha",
        );
        own_module(&mut block, target);
        extracted_child(field, target, block)
    };
    let modules = |second: &str| {
        let (mut parent, decls) = make_buffer_parent("gf180mcuD", false);
        let package = parent
            .dut
            .get_or_insert_default()
            .testbench
            .get_or_insert_default();
        for module in &mut package.modules {
            if let Some(module::Body::Netlist(netlist)) = &mut module.body {
                for instance in &mut netlist.instances {
                    instance.module = "inverter_1111".to_owned();
                }
            }
        }
        let children = [
            child("first", "//blocks/inverter:inverter"),
            child("second", second),
        ];
        let out = splice(parent, &decls, &children).unwrap();
        let forms = &out.report.child_forms;
        for form in forms {
            assert!(form.module.starts_with("inverter_extracted_"));
            assert!(out.dut.annotated.iter().any(|a| a.module == form.module));
        }
        // The top, and the extracted modules that the two places have.
        assert_eq!(
            out.dut.testbench.modules.len(),
            1 + forms
                .iter()
                .map(|form| form.module.as_str())
                .collect::<BTreeSet<_>>()
                .len()
        );
        forms
            .iter()
            .map(|form| form.module.clone())
            .collect::<Vec<_>>()
    };
    let two = modules("//blocks/inverter:inverter_same");
    assert_ne!(two[0], two[1]);
    let one = modules("//blocks/inverter:inverter");
    assert_eq!(one[0], one[1]);
    assert_eq!(one[0], two[0]);
}

#[test]
fn splices_both_extracted_children_drops_unused_clears_intents_and_aggregates_stress() {
    let (parent, decls) = make_buffer_parent("gf180mcuD", false);
    let c1 = extracted_child(
        "first",
        "//blocks/inverter:inverter",
        make_extracted_child(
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
    );
    let c2 = extracted_child(
        "second",
        "//blocks/buffer:inverter_x3",
        make_extracted_child(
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
    );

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
    let c1 = extracted_child(
        "first",
        "//blocks/inverter:inverter",
        make_extracted_child(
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
    );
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
    let unused = extracted_child(
        "unused",
        "//blocks/other:other",
        make_extracted_child(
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
    );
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
    let wrong = extracted_child(
        "first",
        "//blocks/inverter:other",
        make_extracted_child(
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
    );
    let err = splice(parent, &decls, &[wrong]).unwrap_err().to_string();
    assert!(err.contains("first"), "{err}");
    assert!(err.contains("inverter_1111"), "{err}");
    assert!(err.contains("inverter_wrong"), "{err}");
}

#[test]
fn refuses_port_mismatch_on_swapped_instance() {
    let (parent, decls) = make_buffer_parent("sky130A", false);
    let bad_ports = extracted_child(
        "first",
        "//blocks/inverter:inverter",
        make_extracted_child(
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
    );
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
    let c1 = extracted_child("first", "//blocks/inverter:inverter", ext.clone());
    let c2 = extracted_child("second", "//blocks/inverter:inverter", ext.clone());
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
    let c2_diff = extracted_child("second", "//blocks/inverter:other_layout", diff_ann);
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
    let mos_half = extracted_child(
        "first",
        "//blocks/inverter:inv_half",
        make_extracted_child(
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
    );
    let mos_full = extracted_child(
        "second",
        "//blocks/buffer:inverter_x3",
        make_extracted_child(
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
    );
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
    let passive = extracted_child("second", "//blocks/cdac:cdac", passive_block);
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
    let mos_zero_fingers_default = extracted_child(
        "second",
        "//blocks/inverter:inv_zero_fingers",
        make_extracted_child(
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
    );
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
    let mos_default_four = extracted_child(
        "first",
        "//blocks/inverter:inv_default",
        make_extracted_child(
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
    );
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
    let mos_explicit_one = extracted_child(
        "second",
        "//blocks/inverter:inv_explicit_one",
        make_extracted_child(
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
    );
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
    let first_explicit_one = extracted_child(
        "first",
        "//blocks/inverter:inv_explicit_one",
        make_extracted_child(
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
    );
    let second_default = extracted_child(
        "second",
        "//blocks/inverter:inv_default",
        make_extracted_child(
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
    );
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
    let mos_none_scale = extracted_child(
        "second",
        "//blocks/inverter:inv_no_scale",
        make_extracted_child(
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
    );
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
    let c1 = extracted_child(
        "first",
        "//blocks/inverter:inverter",
        make_extracted_child(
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
    );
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
    let declined = extracted_child(
        "first",
        "//blocks/inverter:inv_declined",
        make_extracted_child(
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
    );
    let default_stress = extracted_child(
        "second",
        "//blocks/buffer:inverter_x3",
        make_extracted_child(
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
    );
    let err = splice(parent.clone(), &decls, &[declined, default_stress])
        .unwrap_err()
        .to_string();
    assert!(err.contains("disagree on stress estimate"), "{err}");
    assert!(err.contains("declined"), "{err}");

    let wrong_pdk = extracted_child(
        "first",
        "//blocks/inverter:inverter",
        make_extracted_child(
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
    );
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
        &[extracted_child(
            "first",
            "//blocks/inverter:inverter",
            bad_lvs,
        )],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("LVS did not pass"), "{err}");
}

/// Builds a 3-level parent schematic placing `buffer_aaaa` (field `"buffer"`)
/// and `inverter_1111` (field `"inverter"`). When `two_buffers` is true, places
/// two instances (`XBUF1`, `XBUF2`) of field `"buffer"`.
fn make_depth_parent(pdk: &str, two_buffers: bool) -> (BlockUnderTest, Declarations) {
    let (buf_plain, _) = make_buffer_parent(pdk, false);
    let buf_pkg = buf_plain.schematic.as_option().unwrap().clone();
    let mut instances = vec![
        Instance {
            name: "XBUF1".to_owned(),
            module: "buffer_aaaa".to_owned(),
            connections: vec![
                conn("a", "a"),
                conn("y", "n1"),
                conn("vdd", "vdd"),
                conn("gnd", "gnd"),
            ],
            ..Default::default()
        },
        Instance {
            name: "XINV".to_owned(),
            module: "inverter_1111".to_owned(),
            connections: vec![
                conn("a", "n1"),
                conn("y", "y"),
                conn("vdd", "vdd"),
                conn("gnd", "gnd"),
            ],
            ..Default::default()
        },
    ];
    let mut decl_parts = vec![
        Part {
            name: "XBUF1".to_owned(),
            part: Some(part::Part::Instance(Box::new(DeclaredInstance {
                child: "buffer".to_owned(),
                ..Default::default()
            }))),
            ..Default::default()
        },
        Part {
            name: "XINV".to_owned(),
            part: Some(part::Part::Instance(Box::new(DeclaredInstance {
                child: "inverter".to_owned(),
                ..Default::default()
            }))),
            ..Default::default()
        },
    ];
    let mut nets = vec![
        "a".to_owned(),
        "n1".to_owned(),
        "y".to_owned(),
        "vdd".to_owned(),
        "gnd".to_owned(),
    ];
    if two_buffers {
        nets.push("n2".to_owned());
        instances.push(Instance {
            name: "XBUF2".to_owned(),
            module: "buffer_aaaa".to_owned(),
            connections: vec![
                conn("a", "n1"),
                conn("y", "n2"),
                conn("vdd", "vdd"),
                conn("gnd", "gnd"),
            ],
            ..Default::default()
        });
        decl_parts.push(Part {
            name: "XBUF2".to_owned(),
            part: Some(part::Part::Instance(Box::new(DeclaredInstance {
                child: "buffer".to_owned(),
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    let top = Module {
        name: "top_cccc".to_owned(),
        kind: module::Kind::MANUFACTURABLE.into(),
        ports: vec![port("a"), port("y"), port("vdd"), port("gnd")],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets,
            instances,
            intents: vec![Intent {
                kind: Some(intent::Kind::Symmetry(Box::new(SymmetryPair {
                    a: "XBUF1".to_owned(),
                    b: "XINV".to_owned(),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mut modules = vec![top];
    modules.extend(buf_pkg.modules);
    let pkg = Package {
        top: "top_cccc".to_owned(),
        modules,
        ..Default::default()
    };
    let parent = BlockUnderTest {
        pdk: MessageField::some(test_pdk(pdk)),
        dut: MessageField::some(compile::Fixture {
            testbench: MessageField::some(pkg.clone()),
            ..Default::default()
        }),
        schematic: MessageField::some(pkg),
        report: MessageField::some(SpecReport {
            block: "//top:top_spliced".to_owned(),
            pdk: pdk.to_owned(),
            module: "top_cccc".to_owned(),
            netlist: spec_report::Netlist::SCHEMATIC.into(),
            resting: vec![
                "without the PDK package's rough estimate of the diffusion's stress".to_owned(),
            ],
            ..Default::default()
        }),
        ..Default::default()
    };
    let decls = Declarations {
        module: "top".to_owned(),
        parts: decl_parts,
        ..Default::default()
    };
    (parent, decls)
}

/// Builds a spliced 2-level `buffer` `BlockUnderTest` with both stages
/// extracted at `scale` (`own_scale` = 0.0 for default 1.0, else `scale`).
fn make_spliced_buffer(
    pdk: &str,
    stress_scale: Option<f64>,
    inv1_stressed: Vec<ChosenStress>,
    inv2_stressed: Vec<ChosenStress>,
) -> (BlockUnderTest, BlockUnderTest) {
    let (buf_parent, buf_decls) = make_buffer_parent(pdk, false);
    let inv1_but = make_extracted_child(
        pdk,
        "//blocks/inverter:inverter",
        "inverter_1111",
        "inverter_1111_extracted",
        &["a", "y", "vdd", "gnd"],
        stress_scale,
        inv1_stressed,
        vec!["with the PDK package's rough estimate of the diffusion's stress".to_owned()],
        "sha111",
    );
    let inv2_but = make_extracted_child(
        pdk,
        "//blocks/buffer:inverter_x3",
        "inverter_2222",
        "inverter_2222_extracted",
        &["a", "y", "vdd", "gnd"],
        stress_scale,
        inv2_stressed,
        vec!["with the PDK package's rough estimate of the diffusion's stress".to_owned()],
        "sha222",
    );
    let buf_spliced = splice(
        buf_parent,
        &buf_decls,
        &[
            extracted_child("first", "//blocks/inverter:inverter", inv1_but.clone()),
            extracted_child("second", "//blocks/buffer:inverter_x3", inv2_but),
        ],
    )
    .unwrap();
    (buf_spliced, inv1_but)
}

#[test]
fn three_level_splice_deduplicates_shared_extracted_module_and_preserves_leaf_stress_targets() {
    let (buf_spliced, inv1_but) = make_spliced_buffer(
        "gf180mcuD",
        Some(1.0),
        vec![stress_record(2, false, 0.0)],
        vec![stress_record(6, false, 0.0)],
    );
    let buf_spliced_top = buf_spliced.dut.testbench.as_option().unwrap().top.clone();
    let (top_parent, top_decls) = make_depth_parent("gf180mcuD", false);

    let out = splice(
        top_parent,
        &top_decls,
        &[
            schematic_child("buffer", "//blocks/buffer:buffer_ext", buf_spliced),
            extracted_child("inverter", "//blocks/inverter:inverter", inv1_but),
        ],
    )
    .unwrap();

    let pkg = out.dut.testbench.as_option().unwrap();
    assert!(pkg.top.starts_with("top_"));
    assert_eq!(pkg.top.len(), "top_".len() + 12);
    assert_ne!(pkg.top, "top_cccc");

    // Shared `inverter_1111_extracted` deduplicated cleanly across `buffer` and `inverter`;
    // unused schematic modules dropped.
    let names: BTreeSet<&str> = pkg.modules.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(
        names,
        BTreeSet::from([
            pkg.top.as_str(),
            buf_spliced_top.as_str(),
            "inverter_1111_extracted",
            "inverter_2222_extracted",
        ])
    );
    assert_eq!(out.dut.annotated.len(), 2);

    let top = dut_records::top_module(pkg).unwrap();
    let Some(module::Body::Netlist(nl)) = &top.body else {
        panic!("expected netlist top");
    };
    assert!(nl.intents.is_empty());
    let inst_mods: BTreeMap<&str, &str> = nl
        .instances
        .iter()
        .map(|i| (i.name.as_str(), i.module.as_str()))
        .collect();
    assert_eq!(
        inst_mods,
        BTreeMap::from([
            ("XBUF1", buf_spliced_top.as_str()),
            ("XINV", "inverter_1111_extracted"),
        ])
    );

    // Report records nested ChildForm tree, no own LVS, leaf stress targets, and clear resting lines.
    let report = out.report.as_option().unwrap();
    assert_eq!(
        report.netlist,
        EnumValue::from(spec_report::Netlist::SCHEMATIC)
    );
    assert!(!report.lvs.is_set());
    assert_eq!(report.child_forms.len(), 2);

    let buf_cf = &report.child_forms[0];
    assert_eq!(buf_cf.field, "buffer");
    assert_eq!(buf_cf.target, "//blocks/buffer:buffer_ext");
    assert_eq!(buf_cf.form, EnumValue::from(child_form::Form::SCHEMATIC));
    assert_eq!(buf_cf.module, buf_spliced_top);
    assert!(buf_cf.lvs_cell.is_empty());
    assert!(buf_cf.lvs_gds_sha256.is_empty());
    assert!(!buf_cf.unplaced);
    assert_eq!(buf_cf.children.len(), 2);
    assert_eq!(buf_cf.children[0].field, "first");
    assert_eq!(buf_cf.children[0].lvs_gds_sha256, "sha111");
    assert_eq!(buf_cf.children[1].field, "second");
    assert_eq!(buf_cf.children[1].lvs_gds_sha256, "sha222");

    let inv_cf = &report.child_forms[1];
    assert_eq!(inv_cf.field, "inverter");
    assert_eq!(inv_cf.target, "//blocks/inverter:inverter");
    assert_eq!(inv_cf.form, EnumValue::from(child_form::Form::EXTRACTED));
    assert_eq!(inv_cf.module, "inverter_1111_extracted");
    assert_eq!(inv_cf.lvs_gds_sha256, "sha111");
    assert!(inv_cf.children.is_empty());

    assert_eq!(
        report.resting,
        vec![
            "with inverter as extracted from its layout, and buffer as its schematic with blocks below it extracted; the wiring between top's children isn't drawn",
            "buffer: with first and second as extracted from their layouts; the wiring between \
             buffer's children isn't drawn",
            "buffer: first: with the PDK package's rough estimate of the diffusion's stress",
            "buffer: second: with the PDK package's rough estimate of the diffusion's stress",
            "inverter: with the PDK package's rough estimate of the diffusion's stress",
        ]
    );

    // Leaf extracted targets preserved (NOT intermediate `//blocks/buffer:buffer_ext`) and
    // fingers summed across both children (8 + 2 = 10).
    assert_eq!(report.stressed.len(), 1);
    assert_eq!(report.stressed[0].fingers, 10);
    assert_eq!(
        report.stressed[0].children,
        vec!["//blocks/buffer:inverter_x3", "//blocks/inverter:inverter"]
    );
}

#[test]
fn three_level_splice_weights_grandchild_fingers_and_words_schematic_only_parents() {
    let (buf_spliced, inv1_but) = make_spliced_buffer(
        "gf180mcuD",
        Some(1.0),
        vec![stress_record(2, false, 0.0)],
        vec![stress_record(6, false, 0.0)],
    );
    // Two placements of `buffer` (2 * 8 = 16) + one placement of `inverter` (2) = 18.
    let (top_parent, top_decls) = make_depth_parent("gf180mcuD", true);
    let out = splice(
        top_parent,
        &top_decls,
        &[
            schematic_child("buffer", "//blocks/buffer:buffer_ext", buf_spliced.clone()),
            extracted_child("inverter", "//blocks/inverter:inverter", inv1_but),
        ],
    )
    .unwrap();
    let report = out.report.as_option().unwrap();
    assert_eq!(report.stressed.len(), 1);
    assert_eq!(report.stressed[0].fingers, 18);
    assert_eq!(
        report.stressed[0].children,
        vec!["//blocks/buffer:inverter_x3", "//blocks/inverter:inverter"]
    );

    // Schematic-only parent (leaving `inverter` as plain schematic): keeps parent schematic
    // resting because unswapped `inverter_1111` still has schematic MOSFETs, and lead line
    // names only `buffer` as schematic.
    let (top_single, decls_single) = make_depth_parent("gf180mcuD", false);
    let sch_only = splice(
        top_single,
        &decls_single,
        &[schematic_child(
            "buffer",
            "//blocks/buffer:buffer_ext",
            buf_spliced,
        )],
    )
    .unwrap();
    let report = sch_only.report.as_option().unwrap();
    assert_eq!(
        report.resting[0],
        "with buffer as its schematic with blocks below it extracted; the wiring between top's \
         children isn't drawn"
    );
    assert_eq!(
        report.resting[1],
        "without the PDK package's rough estimate of the diffusion's stress"
    );
    assert_eq!(report.stressed[0].fingers, 8);

    // Plural schematic lead line check.
    let plural_lead = child_forms_resting_lead(
        "top",
        &[
            ChildForm {
                field: "a".to_owned(),
                form: child_form::Form::SCHEMATIC.into(),
                ..Default::default()
            },
            ChildForm {
                field: "b".to_owned(),
                form: child_form::Form::SCHEMATIC.into(),
                ..Default::default()
            },
        ],
    );
    assert_eq!(
        plural_lead,
        "with a and b as their schematics with blocks below them extracted; the wiring between top's \
         children isn't drawn"
    );
}

#[test]
fn three_level_splice_refuses_conflicting_module_or_annotation_across_children() {
    let (buf_spliced, inv1_but) = make_spliced_buffer("sky130A", None, vec![], vec![]);
    let (top_parent, top_decls) = make_depth_parent("sky130A", false);

    // Differing Annotated on shared extracted module `inverter_1111_extracted`.
    let mut diff_ann = inv1_but.clone();
    diff_ann.dut.as_option_mut().unwrap().annotated[0]
        .places
        .as_option_mut()
        .unwrap()
        .places[0]
        .device = "X99".to_owned();
    let err = splice(
        top_parent.clone(),
        &top_decls,
        &[
            schematic_child("buffer", "//blocks/buffer:buffer_ext", buf_spliced.clone()),
            extracted_child("inverter", "//blocks/inverter:other_layout", diff_ann),
        ],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("inverter_1111_extracted"), "{err}");
    assert!(err.contains("buffer"), "{err}");
    assert!(err.contains("inverter"), "{err}");

    // Differing Module body (extra card) on shared extracted module `inverter_1111_extracted`.
    let mut diff_mod = inv1_but;
    if let Some(module::Body::Cards(ref mut cards)) = diff_mod
        .dut
        .as_option_mut()
        .unwrap()
        .testbench
        .as_option_mut()
        .unwrap()
        .modules[0]
        .body
    {
        cards.cards.push(cards::Card {
            name: "C_EXTRA".to_owned(),
            element: Some(cards::card::Element::Capacitor(Box::new(cards::Ideal {
                nets: vec!["a".to_owned(), "gnd".to_owned()],
                value: "1f".to_owned(),
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    let err = splice(
        top_parent,
        &top_decls,
        &[
            schematic_child("buffer", "//blocks/buffer:buffer_ext", buf_spliced),
            extracted_child("inverter", "//blocks/inverter:other_layout", diff_mod),
        ],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("inverter_1111_extracted"), "{err}");
    assert!(err.contains("buffer"), "{err}");
    assert!(err.contains("inverter"), "{err}");
}

#[test]
fn three_level_splice_enforces_stress_scale_across_grandchildren_and_siblings() {
    let (top_parent, top_decls) = make_depth_parent("gf180mcuD", false);

    // Case 1: grandchild inside `buffer` chooses scale 0.5 while sibling `inverter` chooses default 1.
    let (buf_half, _) = make_spliced_buffer(
        "gf180mcuD",
        Some(0.5),
        vec![stress_record(2, false, 0.5)],
        vec![stress_record(6, false, 0.5)],
    );
    let inv_default = make_extracted_child(
        "gf180mcuD",
        "//blocks/inverter:inverter",
        "inverter_1111",
        "inverter_1111_extracted",
        &["a", "y", "vdd", "gnd"],
        Some(1.0),
        vec![stress_record(2, false, 0.0)],
        vec![],
        "sha111",
    );
    // Avoid module-name collision on `inverter_1111_extracted` by letting the
    // sibling carry a distinct extracted module name while still checking stress.
    let mut inv_default_distinct = inv_default.clone();
    {
        let pkg = inv_default_distinct
            .dut
            .as_option_mut()
            .unwrap()
            .testbench
            .as_option_mut()
            .unwrap();
        pkg.top = "inverter_sib_extracted".to_owned();
        pkg.modules[0].name = "inverter_sib_extracted".to_owned();
        inv_default_distinct.dut.as_option_mut().unwrap().annotated[0].module =
            "inverter_sib_extracted".to_owned();
    }
    let err = splice(
        top_parent.clone(),
        &top_decls,
        &[
            schematic_child("buffer", "//blocks/buffer:buffer_half", buf_half),
            extracted_child(
                "inverter",
                "//blocks/inverter:inverter",
                inv_default_distinct.clone(),
            ),
        ],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("disagree on stress estimate"), "{err}");
    assert!(err.contains("buffer"), "{err}");
    assert!(err.contains("inverter"), "{err}");

    // Case 2: grandchild inside `buffer` has zero stress-eligible fingers
    // (`report.stressed` empty) but carries `Annotated.stress_scale = Some(1.0)` on
    // MOSFET cards; sibling `inverter` carries scale 0.5 -> refused.
    let (buf_zero_fingers, _) = make_spliced_buffer("gf180mcuD", Some(1.0), vec![], vec![]);
    let mut inv_half_distinct = make_extracted_child(
        "gf180mcuD",
        "//blocks/inverter:inv_half",
        "inverter_1111",
        "inverter_sib_half_extracted",
        &["a", "y", "vdd", "gnd"],
        Some(0.5),
        vec![stress_record(2, false, 0.5)],
        vec![],
        "sha_half",
    );
    let err = splice(
        top_parent.clone(),
        &top_decls,
        &[
            schematic_child("buffer", "//blocks/buffer:buffer_zero", buf_zero_fingers),
            extracted_child(
                "inverter",
                "//blocks/inverter:inv_half",
                inv_half_distinct.clone(),
            ),
        ],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("disagree on MOSFET stress scale"), "{err}");
    assert!(err.contains("ledare_stress=1"), "{err}");
    assert!(err.contains("ledare_stress=0.5"), "{err}");

    // Case 3: `buffer` carries ONLY a passive-only extracted grandchild (no MOSFET
    // X cards, even with `stress_scale = Some(1.0)`); sibling `inverter` at scale 0.5
    // must succeed cleanly.
    let (buf_plain, buf_decls) = make_buffer_parent("gf180mcuD", false);
    let mut passive_gc = make_extracted_child(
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
    passive_gc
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
    let buf_passive = splice(
        buf_plain,
        &buf_decls,
        &[extracted_child("second", "//blocks/cdac:cdac", passive_gc)],
    )
    .unwrap();
    // Keep `inv_half_distinct` distinct from `buffer`'s unswapped schematic `inverter_1111`.
    inv_half_distinct.report.as_option_mut().unwrap().block =
        "//blocks/inverter:inv_half".to_owned();
    let ok = splice(
        top_parent,
        &top_decls,
        &[
            schematic_child("buffer", "//blocks/buffer:buffer_passive", buf_passive),
            extracted_child("inverter", "//blocks/inverter:inv_half", inv_half_distinct),
        ],
    )
    .unwrap();
    let report = ok.report.as_option().unwrap();
    assert_eq!(report.stressed.len(), 1);
    assert_eq!(report.stressed[0].own_scale, 0.5);
    assert_eq!(report.stressed[0].fingers, 2);
    assert_eq!(
        report.stressed[0].children,
        vec!["//blocks/inverter:inv_half"]
    );
}

#[test]
fn unplaced_schematic_child_and_mixed_unplaced_resting_lines() {
    let (buf_spliced, _) = make_spliced_buffer(
        "gf180mcuD",
        Some(1.0),
        vec![stress_record(2, false, 0.0)],
        vec![stress_record(6, false, 0.0)],
    );
    let (top_parent, top_decls) = make_depth_parent("gf180mcuD", false);

    // Unplaced schematic child alone.
    let out = splice(
        top_parent.clone(),
        &top_decls,
        &[schematic_child(
            "unused",
            "//blocks/buffer:buffer_ext",
            buf_spliced.clone(),
        )],
    )
    .unwrap();
    let report = out.report.as_option().unwrap();
    assert!(report.stressed.is_empty());
    assert_eq!(report.child_forms.len(), 1);
    assert_eq!(
        report.child_forms[0].form,
        EnumValue::from(child_form::Form::SCHEMATIC)
    );
    assert!(report.child_forms[0].unplaced);
    assert!(report.child_forms[0].module.is_empty());
    assert!(report.child_forms[0].children.is_empty());
    assert_eq!(
        report.resting[0],
        "with unused stated as schematic, not placed; the wiring between top's children isn't \
         drawn"
    );

    // Placed schematic child + unplaced schematic child keeps the unplaced form.
    let placed_plus_unplaced = splice(
        top_parent,
        &top_decls,
        &[
            schematic_child("buffer", "//blocks/buffer:buffer_ext", buf_spliced.clone()),
            schematic_child("unused", "//blocks/buffer:buffer_ext", buf_spliced),
        ],
    )
    .unwrap();
    assert_eq!(
        placed_plus_unplaced.report.as_option().unwrap().resting[0],
        "with buffer as its schematic with blocks below it extracted (unused stated as schematic, not \
         placed); the wiring between top's children isn't drawn"
    );

    // Placed extracted child + mixed unplaced extracted and schematic children.
    let placed_plus_mixed_unplaced = child_forms_resting_lead(
        "top",
        &[
            ChildForm {
                field: "main".to_owned(),
                form: child_form::Form::EXTRACTED.into(),
                unplaced: false,
                ..Default::default()
            },
            ChildForm {
                field: "a".to_owned(),
                form: child_form::Form::EXTRACTED.into(),
                unplaced: true,
                ..Default::default()
            },
            ChildForm {
                field: "b".to_owned(),
                form: child_form::Form::SCHEMATIC.into(),
                unplaced: true,
                ..Default::default()
            },
        ],
    );
    assert_eq!(
        placed_plus_mixed_unplaced,
        "with main as extracted from its layout (a stated as extracted and b stated as schematic, \
         not placed); the wiring between top's children isn't drawn"
    );

    // Mixed unplaced extracted + unplaced schematic lead line.
    let mixed_unplaced = child_forms_resting_lead(
        "top",
        &[
            ChildForm {
                field: "a".to_owned(),
                form: child_form::Form::EXTRACTED.into(),
                unplaced: true,
                ..Default::default()
            },
            ChildForm {
                field: "b".to_owned(),
                form: child_form::Form::SCHEMATIC.into(),
                unplaced: true,
                ..Default::default()
            },
        ],
    );
    assert_eq!(
        mixed_unplaced,
        "with a stated as extracted and b stated as schematic, not placed; the wiring between \
         top's children isn't drawn"
    );
}

#[test]
fn refuses_invalid_schematic_child_inputs() {
    let (top_parent, top_decls) = make_depth_parent("gf180mcuD", false);

    // Plain schematic child carrying no `child_forms` is refused.
    let (plain_buf, _) = make_buffer_parent("gf180mcuD", false);
    let err = splice(
        top_parent.clone(),
        &top_decls,
        &[schematic_child(
            "buffer",
            "//blocks/buffer:buffer",
            plain_buf,
        )],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("has nothing extracted below it"), "{err}");

    // Extracted child passed with form = Schematic is refused.
    let ext_buf = make_extracted_child(
        "gf180mcuD",
        "//blocks/buffer:buffer",
        "buffer_aaaa",
        "buffer_aaaa_extracted",
        &["a", "y", "vdd", "gnd"],
        Some(1.0),
        vec![],
        vec![],
        "sha_buf",
    );
    let err = splice(
        top_parent,
        &top_decls,
        &[schematic_child("buffer", "//blocks/buffer:buffer", ext_buf)],
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("must have a SCHEMATIC netlist"), "{err}");
}

#[test]
fn schematic_child_own_mosfets_not_duplicated_as_unprefixed_parent_resting() {
    let parent_resting_line = "without the PDK package's rough estimate of the diffusion's stress";
    let child_prefixed_line = format!("buffer: {parent_resting_line}");

    // `buffer` splices only `first` as extracted and leaves `second` as plain
    // schematic (containing schematic MOSFETs), so `buffer`'s own resting
    // carries `parent_resting_line`.
    let (buf_plain, buf_decls) = make_buffer_parent("gf180mcuD", false);
    let inv1_ext = make_extracted_child(
        "gf180mcuD",
        "//blocks/inverter:inverter",
        "inverter_1111",
        "inverter_1111_extracted",
        &["a", "y", "vdd", "gnd"],
        Some(1.0),
        vec![stress_record(2, false, 0.0)],
        vec![],
        "sha111",
    );
    let buf_partial = splice(
        buf_plain,
        &buf_decls,
        &[extracted_child(
            "first",
            "//blocks/inverter:inverter",
            inv1_ext.clone(),
        )],
    )
    .unwrap();
    let buf_resting = &buf_partial.report.as_option().unwrap().resting;
    assert!(
        buf_resting.iter().any(|l| l == parent_resting_line),
        "partial buffer must keep its own schematic MOSFET resting line: {buf_resting:#?}"
    );

    // Grandparent places `buffer` as `"schematic"` AND `inverter` as `"extracted"`:
    // the grandparent itself has NO unswapped schematic MOSFETs, so the unprefixed
    // `without ...` line must NOT be duplicated above `buffer: without ...`.
    let (top_parent, top_decls) = make_depth_parent("gf180mcuD", false);
    let all_swapped = splice(
        top_parent.clone(),
        &top_decls,
        &[
            schematic_child(
                "buffer",
                "//blocks/buffer:buffer_partial",
                buf_partial.clone(),
            ),
            extracted_child("inverter", "//blocks/inverter:inverter", inv1_ext),
        ],
    )
    .unwrap();
    let resting_all = &all_swapped.report.as_option().unwrap().resting;
    assert!(
        !resting_all.iter().any(|l| l == parent_resting_line),
        "grandparent without own schematic MOSFETs must not duplicate unprefixed resting line: \
         {resting_all:#?}"
    );
    assert!(
        resting_all.iter().any(|l| l == &child_prefixed_line),
        "grandparent must retain child-prefixed resting line: {resting_all:#?}"
    );

    // Grandparent places ONLY `buffer` as `"schematic"`, leaving `inverter` as an
    // unswapped plain schematic child with MOSFETs: BOTH unprefixed and
    // `buffer:`-prefixed resting lines must appear.
    let kept_plain = splice(
        top_parent,
        &top_decls,
        &[schematic_child(
            "buffer",
            "//blocks/buffer:buffer_partial",
            buf_partial,
        )],
    )
    .unwrap();
    let resting_kept = &kept_plain.report.as_option().unwrap().resting;
    assert!(
        resting_kept.iter().any(|l| l == parent_resting_line),
        "grandparent with unswapped schematic MOSFET child must keep unprefixed resting line: \
         {resting_kept:#?}"
    );
    assert!(
        resting_kept.iter().any(|l| l == &child_prefixed_line),
        "grandparent must also keep child-prefixed resting line: {resting_kept:#?}"
    );
}

#[test]
fn two_distinct_placed_schematic_fields_deduplicate_shared_grandchild() {
    let (buf_a, inv1_but) = make_spliced_buffer(
        "gf180mcuD",
        Some(1.0),
        vec![stress_record(2, false, 0.0)],
        vec![stress_record(6, false, 0.0)],
    );
    // Build a second spliced schematic child sharing `inv1_but` (`//blocks/inverter:inverter`)
    // alongside a distinct second extracted grandchild (`inverter_3333_extracted`).
    let (mut buf_b_parent, buf_b_decls) = make_buffer_parent("gf180mcuD", false);
    let rename_buf_b = |pkg: &mut Package| {
        pkg.top = "buffer_b_aaaa".to_owned();
        for m in &mut pkg.modules {
            if m.name == "buffer_aaaa" {
                m.name = "buffer_b_aaaa".to_owned();
                if let Some(module::Body::Netlist(nl)) = m.body.as_mut() {
                    for inst in &mut nl.instances {
                        if inst.name == "X2" {
                            inst.module = "inverter_3333".to_owned();
                        }
                    }
                }
            } else if m.name == "inverter_2222" {
                m.name = "inverter_3333".to_owned();
            }
        }
    };
    if let Some(pkg) = buf_b_parent
        .dut
        .as_option_mut()
        .and_then(|dut| dut.testbench.as_option_mut())
    {
        rename_buf_b(pkg);
    }
    if let Some(pkg) = buf_b_parent.schematic.as_option_mut() {
        rename_buf_b(pkg);
    }
    if let Some(rep) = buf_b_parent.report.as_option_mut() {
        rep.block = "//blocks/buffer:buffer_b_ext".to_owned();
        rep.module = "buffer_b_aaaa".to_owned();
    }
    let inv3_but = make_extracted_child(
        "gf180mcuD",
        "//blocks/buffer:inverter_x5",
        "inverter_3333",
        "inverter_3333_extracted",
        &["a", "y", "vdd", "gnd"],
        Some(1.0),
        vec![stress_record(10, false, 0.0)],
        vec!["with the PDK package's rough estimate of the diffusion's stress".to_owned()],
        "sha333",
    );
    let buf_b = splice(
        buf_b_parent,
        &buf_b_decls,
        &[
            extracted_child("first", "//blocks/inverter:inverter", inv1_but),
            extracted_child("second", "//blocks/buffer:inverter_x5", inv3_but),
        ],
    )
    .unwrap();
    let buf_a_top = buf_a.dut.testbench.as_option().unwrap().top.clone();
    let buf_b_top = buf_b.dut.testbench.as_option().unwrap().top.clone();
    assert_ne!(buf_a_top, buf_b_top);

    // Grandparent places two distinct schematic child fields (`left` and `right`).
    let (mut top_parent, mut top_decls) = make_depth_parent("gf180mcuD", true);
    let wire_right = |pkg: &mut Package| {
        if let Some(module::Body::Netlist(nl)) = pkg.modules[0].body.as_mut() {
            for inst in &mut nl.instances {
                if inst.name == "XBUF2" {
                    inst.module = "buffer_b_aaaa".to_owned();
                }
            }
        }
    };
    if let Some(pkg) = top_parent
        .dut
        .as_option_mut()
        .and_then(|dut| dut.testbench.as_option_mut())
    {
        wire_right(pkg);
    }
    if let Some(pkg) = top_parent.schematic.as_option_mut() {
        wire_right(pkg);
    }
    for p in &mut top_decls.parts {
        if let Some(part::Part::Instance(inst)) = p.part.as_mut() {
            if p.name == "XBUF1" {
                inst.child = "left".to_owned();
            } else if p.name == "XBUF2" {
                inst.child = "right".to_owned();
            }
        }
    }

    let out = splice(
        top_parent,
        &top_decls,
        &[
            schematic_child("left", "//blocks/buffer:buffer_a_ext", buf_a),
            schematic_child("right", "//blocks/buffer:buffer_b_ext", buf_b),
        ],
    )
    .unwrap();

    let pkg = out.dut.testbench.as_option().unwrap();
    let names: BTreeSet<&str> = pkg.modules.iter().map(|m| m.name.as_str()).collect();
    // Shared `inverter_1111_extracted` is deduplicated across `left` and `right`,
    // while `inverter_2222_extracted`, `inverter_3333_extracted`, and unswapped
    // schematic `inverter_1111` (for `XINV`) each remain once.
    assert_eq!(
        names,
        BTreeSet::from([
            pkg.top.as_str(),
            buf_a_top.as_str(),
            buf_b_top.as_str(),
            "inverter_1111_extracted",
            "inverter_2222_extracted",
            "inverter_3333_extracted",
            "inverter_1111",
        ])
    );
    assert_eq!(out.dut.annotated.len(), 3);

    let report = out.report.as_option().unwrap();
    assert_eq!(report.child_forms.len(), 2);
    assert_eq!(report.child_forms[0].field, "left");
    assert_eq!(report.child_forms[1].field, "right");
    assert_eq!(report.child_forms[0].children.len(), 2);
    assert_eq!(report.child_forms[1].children.len(), 2);
    assert_eq!(
        report.resting[0],
        "with left and right as their schematics with blocks below them extracted; the wiring between \
         top's children isn't drawn"
    );
    assert!(
        report
            .resting
            .iter()
            .any(|l| l.starts_with("left: first: ")),
        "{:?}",
        report.resting
    );
    assert!(
        report
            .resting
            .iter()
            .any(|l| l.starts_with("right: first: ")),
        "{:?}",
        report.resting
    );
    assert!(
        report
            .resting
            .iter()
            .any(|l| l.starts_with("right: second: ")),
        "{:?}",
        report.resting
    );

    // Placement-weighted stress fingers sum across both schematic fields:
    // left (2 + 6) + right (2 + 10) = 20; shared leaf target deduplicated.
    assert_eq!(report.stressed.len(), 1);
    assert_eq!(report.stressed[0].fingers, 20);
    assert_eq!(
        report.stressed[0].children,
        vec![
            "//blocks/buffer:inverter_x3",
            "//blocks/buffer:inverter_x5",
            "//blocks/inverter:inverter",
        ]
    );
}
