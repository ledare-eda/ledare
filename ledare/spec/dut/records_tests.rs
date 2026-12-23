// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `dut_records`, porting the relevant cases of
//! `extracted_test.py`, `resting_test.py`, `coupling_test.py`, `dut_test.py`
//! and `block_test.py` (with direct Python parity tested in
//! `records_parity_test.rs`).

use std::collections::{BTreeMap, BTreeSet, HashSet};

use buffa::{EnumValue, Message, MessageField};
use cell_rust_proto::ledare::{
    Cell, ExternalGds, Geometry, Library, Pin, Placement, Rect as ProtoRect, Shape, cell,
};
use circuit_rust_proto::ledare::cards::{self, Card, Ideal, Parameter, card};
use circuit_rust_proto::ledare::{
    Aggressor, Cards, Connection, Device, Instance, Intent, Module, Mosfet, Netlist, Package,
    PdkResistor, Polarity, Port, Sensitive, SymmetryPair, device, intent, module, port,
};
use dut_rust_proto::ledare::dut::{BlockUnderTest, Coupling};
use estimate_part_rust_proto::ledare::{
    Basis, ClassStress, DiffusionStress, EstimatePart, Firmness, MismatchEstimate, estimate_part,
};
use extraction_rust_proto::ledare::{Extraction, extraction};
use lvs_report_rust_proto::ledare::LvsReport;
use pdk_rust_proto::ledare::{DeviceClass, Fill, LayoutRules, MosfetCell, Pdk, Verification};
use quantity_rust_proto::ledare::Quantity;
use spec_report_rust_proto::ledare::{ChosenMismatch, ChosenStress, SpecReport, spec_report};

use crate::block::{
    LayoutSize, WITHOUT_STRESS, check_library_top, chosen_mismatch, chosen_mismatches,
    chosen_stress, estimated_squares, layout_size, mismatch_choices, nm_to_m, ohms, own_fill,
    record_resting, record_stressed, stress_coefficients, stress_fingers, stress_scale,
    stress_uses, stress_words, taken_mismatches, with_stress,
};
use crate::coupling::{self, coupling, coupling_field_bytes, wiring_coupling};
use crate::extracted::{self, EstimatedSquares, Extracted, OwnFill, of_extraction, require_lvs};
use upb_maps::upb_order;

fn qty(value: f64, unit: &str) -> Quantity {
    Quantity {
        value: Some(value),
        unit: Some(unit.to_string()),
        ..Default::default()
    }
}

fn port_msg(name: &str, direction: port::Direction, role: port::Role) -> Port {
    Port {
        name: name.to_string(),
        direction: EnumValue::from(direction),
        role: EnumValue::from(role),
        ..Default::default()
    }
}

fn pdk_fixture(name: &str, diffusion_stress: bool, stated_reading: &str) -> Pdk {
    Pdk {
        name: name.to_string(),
        diffusion_stress,
        device_classes: vec![DeviceClass {
            name: "core".to_string(),
            nmos: MessageField::some(MosfetCell {
                cell: "nfet_03v3".to_string(),
                ..Default::default()
            }),
            pmos: MessageField::some(MosfetCell {
                cell: "pfet_03v3".to_string(),
                ..Default::default()
            }),
            ..Default::default()
        }],
        verification: MessageField::some(Verification {
            fill: MessageField::some(Fill {
                reading: format!("{name}'s fill scripts"),
                ..Default::default()
            }),
            ..Default::default()
        }),
        layout: MessageField::some(LayoutRules {
            stated_fill_exclusions_reading: stated_reading.to_string(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn stress_estimate() -> EstimatePart {
    EstimatePart {
        name: "estimated_diffusion_stress".to_string(),
        phrase: "diffusion's stress".to_string(),
        firmness: EnumValue::from(Firmness::ROUGH),
        basis: EnumValue::from(Basis::OTHER_PDK_FIGURE),
        source: "SKY130's coefficients".to_string(),
        missing: "the PDK's cards leave it out".to_string(),
        fills: Some(estimate_part::Fills::Stress(Box::new(DiffusionStress {
            classes: vec![ClassStress {
                device_class: "core".to_string(),
                polarity: "nmos".to_string(),
                kvth0: MessageField::some(qty(9.8e-9, "V*m")),
                ku0: MessageField::some(qty(-2.7e-8, "m")),
                wkvth0: MessageField::some(qty(2e-7, "m")),
                wku0: MessageField::some(qty(0.0, "m")),
                reference: MessageField::some(qty(4.4e-7, "m")),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn resistor_schematic() -> Package {
    let device = Device {
        name: "R1".to_string(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            cell: "res_high_po".to_string(),
            a: "a".to_string(),
            b: "y".to_string(),
            body: "vss".to_string(),
            width_nm: 350,
            length_nm: 10_000,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let module = Module {
        name: "cell".to_string(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_msg("y", port::Direction::OUTPUT, port::Role::SIGNAL),
            port_msg("a", port::Direction::INPUT, port::Role::SIGNAL),
            port_msg("vdd", port::Direction::INOUT, port::Role::SUPPLY),
            port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "a".to_string(),
                "vdd".to_string(),
                "vss".to_string(),
                "y".to_string(),
            ],
            devices: vec![device],
            ..Default::default()
        }))),
        ..Default::default()
    };
    Package {
        top: "cell".to_string(),
        modules: vec![module],
        ..Default::default()
    }
}

fn mosfet_schematic(has_mosfet: bool) -> Package {
    let device = if has_mosfet {
        Device {
            name: "M1".to_string(),
            kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                cell: "nfet_03v3".to_string(),
                polarity: EnumValue::from(Polarity::NMOS),
                d: "a".to_string(),
                g: "a".to_string(),
                s: "b".to_string(),
                b: "b".to_string(),
                finger_width_nm: 1000,
                length_nm: 280,
                fingers: 1,
                multiplier: 1,
                ..Default::default()
            }))),
            ..Default::default()
        }
    } else {
        Device {
            name: "R1".to_string(),
            kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
                cell: "ppolyf_u_1k".to_string(),
                a: "a".to_string(),
                b: "b".to_string(),
                body: "b".to_string(),
                width_nm: 1000,
                length_nm: 10_000,
                multiplier: 1,
                ..Default::default()
            }))),
            ..Default::default()
        }
    };
    Package {
        top: "dut".to_string(),
        modules: vec![Module {
            name: "dut".to_string(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                port_msg("a", port::Direction::INOUT, port::Role::SIGNAL),
                port_msg("b", port::Direction::INOUT, port::Role::GROUND),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["a".to_string(), "b".to_string()],
                devices: vec![device],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn sample_extraction(subcircuit: &str) -> Extraction {
    Extraction {
        gds_sha256: "5c1e".to_string(),
        subcircuit: subcircuit.to_string(),
        ports: vec![
            "a".to_string(),
            "y".to_string(),
            "vss".to_string(),
            "vdd".to_string(),
        ],
        own_fill: MessageField::some(extraction::OwnFill::default()),
        cards: vec![
            extraction::Card {
                element: Some(extraction::card::Element::Comment(
                    "* extracted".to_string(),
                )),
                ..Default::default()
            },
            extraction::Card {
                name: "R0".to_string(),
                element: Some(extraction::card::Element::Resistor(Box::new(
                    extraction::Parasitic {
                        nets: vec!["a".to_string(), "y".to_string()],
                        value: "1000".to_string(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
            extraction::Card {
                name: "C0".to_string(),
                element: Some(extraction::card::Element::Capacitor(Box::new(
                    extraction::Parasitic {
                        nets: vec!["y".to_string(), "vss".to_string()],
                        value: "1f".to_string(),
                        ..Default::default()
                    },
                ))),
                end_comment: " ; **FLOATING".to_string(),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn passing_lvs(cell: &str, sha256: &str) -> LvsReport {
    LvsReport {
        cell: cell.to_string(),
        netlists_match: true,
        properties_match: true,
        result: "Circuits match uniquely.".to_string(),
        gds_sha256: sha256.to_string(),
        ..Default::default()
    }
}

fn finger_card(name: &str, cell: &str, sa: &str, sb: &str) -> Card {
    Card {
        name: name.to_string(),
        element: Some(card::Element::Device(Box::new(cards::Device {
            cell: cell.to_string(),
            nets: vec![
                "a".to_string(),
                "a".to_string(),
                "b".to_string(),
                "b".to_string(),
            ],
            parameters: vec![
                Parameter {
                    name: "w".to_string(),
                    value: "1e-06".to_string(),
                    ..Default::default()
                },
                Parameter {
                    name: "l".to_string(),
                    value: "2.8e-07".to_string(),
                    ..Default::default()
                },
                Parameter {
                    name: "sa".to_string(),
                    value: sa.to_string(),
                    ..Default::default()
                },
                Parameter {
                    name: "sb".to_string(),
                    value: sb.to_string(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn extracted_of_cards(schematic: &Package, card_list: Vec<Card>) -> Package {
    let top = schematic
        .modules
        .iter()
        .find(|m| m.name == schematic.top)
        .expect("top");
    let name = format!("{}_extracted", schematic.top);
    Package {
        top: name.clone(),
        modules: vec![Module {
            name,
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: top.ports.clone(),
            body: Some(module::Body::Cards(Box::new(Cards {
                cards: card_list,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

// --- extracted.rs tests ---

#[test]
fn extracted_ports_follow_schematic_order_and_module_is_cards() {
    let schematic = resistor_schematic();
    let extraction = sample_extraction(&schematic.top);
    let lvs = passing_lvs(&schematic.top, "5c1e");
    let made = of_extraction(&schematic, &extraction, &lvs).expect("valid extraction");
    assert_eq!(made.package.top, "cell_extracted");
    assert_eq!(made.package.modules.len(), 1);
    let module = &made.package.modules[0];
    assert_eq!(module.name, "cell_extracted");
    assert_eq!(module.kind, EnumValue::from(module::Kind::MANUFACTURABLE));
    let pins: Vec<&str> = module.ports.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(pins, ["y", "a", "vdd", "vss"]);
    assert_eq!(module.ports, schematic.modules[0].ports);

    // Port groups declared on the schematic survive extraction unchanged.
    let mut grouped_schematic = resistor_schematic();
    grouped_schematic.modules[0].ports[0].group = "io".to_string();
    grouped_schematic.modules[0].ports[1].group = "io".to_string();
    let grouped_made =
        of_extraction(&grouped_schematic, &extraction, &lvs).expect("grouped schematic extraction");
    assert_eq!(
        grouped_made.package.modules[0].ports,
        grouped_schematic.modules[0].ports
    );
    assert_eq!(
        grouped_made.package.modules[0]
            .ports
            .iter()
            .map(|p| (p.name.as_str(), p.group.as_str()))
            .collect::<Vec<_>>(),
        [("y", "io"), ("a", "io"), ("vdd", ""), ("vss", "")]
    );
    assert_eq!(
        module.body,
        Some(module::Body::Cards(Box::new(Cards {
            cards: vec![
                Card {
                    name: "R0".to_string(),
                    element: Some(card::Element::Resistor(Box::new(Ideal {
                        nets: vec!["a".to_string(), "y".to_string()],
                        value: "1000".to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Card {
                    name: "C0".to_string(),
                    element: Some(card::Element::Capacitor(Box::new(Ideal {
                        nets: vec!["y".to_string(), "vss".to_string()],
                        value: "1f".to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        })))
    );
}

#[test]
fn extracted_refuses_card_with_no_element() {
    let schematic = resistor_schematic();
    let mut extraction = sample_extraction(&schematic.top);
    extraction.cards.push(extraction::Card {
        name: "X0".to_string(),
        ..Default::default()
    });
    let lvs = passing_lvs(&schematic.top, "5c1e");
    let err = of_extraction(&schematic, &extraction, &lvs).unwrap_err();
    assert_eq!(
        err,
        extracted::Error::Cards("card 'X0': has no element".to_string())
    );
}

#[test]
fn extracted_refuses_lvs_mismatches_and_formats_not_simulated() {
    let schematic = resistor_schematic();
    let extraction = sample_extraction(&schematic.top);

    for (netlists_match, properties_match) in [(false, true), (true, false)] {
        let mut lvs = passing_lvs(&schematic.top, "5c1e");
        lvs.netlists_match = netlists_match;
        lvs.properties_match = properties_match;
        lvs.result = "Netlists do not match.".to_string();
        assert!(require_lvs(&lvs).is_err());
        let err = of_extraction(&schematic, &extraction, &lvs).unwrap_err();
        assert_eq!(
            err.to_string(),
            "the layout of cell doesn't pass LVS (Netlists do not match.), so its extracted \
             netlist doesn't describe the block"
        );
        assert_eq!(
            err.not_simulated_message("//blocks/cell:cell", "sky130A"),
            Some(
                "Not simulated: the layout of cell doesn't pass LVS (Netlists do not match.), so \
                 its extracted netlist doesn't describe the block. See \
                 //blocks/cell:cell_sky130A_lvs for netgen's report."
                    .to_string()
            )
        );
    }

    // netgen matches, but the extraction warns: the refusal names the
    // warning, not netgen's result.
    let mut warned = passing_lvs(&schematic.top, "5c1e");
    warned.netlists_match = false;
    warned.result = "Circuits match uniquely.".to_string();
    warned.warnings = vec![
        lvs_report_rust_proto::ledare::ExtractionWarning {
            text: "device missing 1 terminal".to_string(),
            ..Default::default()
        };
        2
    ];
    assert_eq!(
        require_lvs(&warned).unwrap_err().to_string(),
        "the layout of cell doesn't pass LVS (Magic's extraction warns: device missing 1 \
         terminal (and 1 more)), so its extracted netlist doesn't describe the block"
    );

    // Wrong LVS cell.
    let wrong_cell = passing_lvs("other", "5c1e");
    let err = of_extraction(&schematic, &extraction, &wrong_cell).unwrap_err();
    assert_eq!(err.to_string(), "the LVS report is of other, not cell");
    assert!(err.not_simulated_message("//b:b", "sky130A").is_some());

    // Extraction without GDS sha256.
    let mut no_hash = extraction.clone();
    no_hash.gds_sha256.clear();
    let err = of_extraction(&schematic, &no_hash, &passing_lvs("cell", "5c1e")).unwrap_err();
    assert_eq!(
        err.to_string(),
        "the extraction doesn't say which GDS it is of; extract it with the PDK's extraction tool"
    );

    // Different GDS sha256, and LVS with empty ("not recorded") sha256.
    let err = of_extraction(&schematic, &extraction, &passing_lvs("cell", "9a0b")).unwrap_err();
    assert_eq!(
        err.to_string(),
        "the LVS report of cell is of another GDS (sha256 9a0b) than the extracted netlist (5c1e)"
    );
    let err = of_extraction(&schematic, &extraction, &passing_lvs("cell", "")).unwrap_err();
    assert_eq!(
        err.to_string(),
        "the LVS report of cell is of another GDS (sha256 not recorded) than the extracted \
         netlist (5c1e)"
    );
}

#[test]
fn extracted_refuses_naming_problem_subcircuit_and_ports() {
    let schematic = resistor_schematic();
    let lvs = passing_lvs(&schematic.top, "5c1e");

    // naming_problem checked after LVS; trailing newline stripped via splitlines.
    let mut unnamed = sample_extraction(&schematic.top);
    unnamed.naming_problem = "two nets are labelled y\nand more\n".to_string();
    let err = of_extraction(&schematic, &unnamed, &lvs).unwrap_err();
    assert_eq!(
        err,
        extracted::Error::Extracted(
            "the extracted netlist doesn't name its nets as the schematic does: two nets are \
             labelled y\nand more"
                .to_string()
        )
    );
    assert_eq!(err.not_simulated_message("//b:b", "sky130A"), None);

    // LVS failure takes precedence over naming_problem.
    let mut bad_lvs = lvs.clone();
    bad_lvs.netlists_match = false;
    let err = of_extraction(&schematic, &unnamed, &bad_lvs).unwrap_err();
    assert!(matches!(err, extracted::Error::Unverified { .. }));

    // Subcircuit mismatch.
    let mut wrong_subckt = sample_extraction("other");
    wrong_subckt.gds_sha256 = "5c1e".to_string();
    let err = of_extraction(&schematic, &wrong_subckt, &lvs).unwrap_err();
    assert_eq!(
        err,
        extracted::Error::Extracted("the extracted subcircuit is other, not cell".to_string())
    );

    // Ports mismatch.
    let mut extra_pin = sample_extraction(&schematic.top);
    extra_pin.ports.push("VSUBS".to_string());
    let err = of_extraction(&schematic, &extra_pin, &lvs).unwrap_err();
    assert_eq!(
        err,
        extracted::Error::Extracted(
            "cell has pins a y vss vdd VSUBS, but the schematic has ports y a vdd vss".to_string()
        )
    );
}

#[test]
fn extracted_reads_points_sizes_estimated_squares_and_own_fill() {
    let schematic = resistor_schematic();
    let lvs = passing_lvs(&schematic.top, "5c1e");
    let mut extraction = sample_extraction(&schematic.top);
    extraction.points = vec![
        extraction::Point {
            device: "R0".to_string(),
            x_nm: -120,
            y_nm: 3400,
            ..Default::default()
        },
        extraction::Point {
            device: "C0".to_string(),
            x_nm: 5,
            y_nm: 0,
            ..Default::default()
        },
    ];
    extraction.cards.push(extraction::Card {
        name: "XR1".to_string(),
        element: Some(extraction::card::Element::Device(Box::new(
            extraction::Device {
                cell: "res_high_po".to_string(),
                nets: vec!["a".to_string(), "y".to_string(), "vss".to_string()],
                size: MessageField::some(extraction::Size {
                    width_nm: 350,
                    length_nm: 10_000,
                    ..Default::default()
                }),
                ..Default::default()
            },
        ))),
        ..Default::default()
    });
    extraction.own_fill = MessageField::some(extraction::OwnFill {
        squares: 4,
        stated_exclusions: 2,
        ..Default::default()
    });

    for (raw_ohms, rounded) in [(52.25, 52.25), (0.05250001, 0.0525)] {
        extraction.estimated_squares = MessageField::some(extraction::EstimatedSquares {
            estimated: 1,
            transistors: 3,
            ohms: raw_ohms,
            ..Default::default()
        });
        let made = of_extraction(&schematic, &extraction, &lvs).expect("valid");
        assert_eq!(
            made.points,
            BTreeMap::from([("C0".to_string(), (5, 0)), ("R0".to_string(), (-120, 3400)),])
        );
        assert_eq!(
            made.sizes,
            BTreeMap::from([("XR1".to_string(), (350, 10_000))])
        );
        assert_eq!(
            made.estimated_squares,
            Some(EstimatedSquares {
                estimated: 1,
                total: 3,
                ohms: rounded,
            })
        );
        assert_eq!(
            made.own_fill,
            OwnFill {
                squares: 4,
                stated: 2
            }
        );
    }

    extraction.estimated_squares = MessageField::none();
    let made = of_extraction(&schematic, &extraction, &lvs).expect("valid");
    assert_eq!(made.estimated_squares, None);
}

// --- block.rs tests ---

#[test]
fn ohms_and_estimated_squares_words() {
    assert_eq!(
        estimated_squares(EstimatedSquares {
            estimated: 2,
            total: 6,
            ohms: 0.0523416,
        }),
        "with Ledare's rough estimate of the diffusion's resistance where a source's or a drain's \
         contacts don't span its width, in 2 of its 6 transistors, adding at most 52 mΩ a terminal"
    );
    assert!(
        estimated_squares(EstimatedSquares {
            estimated: 1,
            total: 1,
            ohms: 0.004,
        })
        .contains(", in its transistor, adding")
    );
    for (value, expected) in [
        (0.0041234, "4.1 mΩ"),
        (0.0523416, "52 mΩ"),
        (0.0525, "52 mΩ"),
        (0.58, "580 mΩ"),
        (0.9996, "1.0 Ω"),
        (7.24, "7.2 Ω"),
        (1234.0, "1.2 kΩ"),
        (0.00004, "40 µΩ"),
    ] {
        assert_eq!(ohms(value), expected, "ohms({value})");
    }
}

#[test]
fn own_fill_words_singular_plural_and_reading_gate() {
    let sky = pdk_fixture("sky130A", true, "SkyWater's waffle drops");
    let gf = pdk_fixture("gf180mcuD", false, "");
    assert_eq!(
        own_fill(
            &sky,
            OwnFill {
                squares: 1,
                stated: 1
            }
        ),
        vec![
            "with its own fill, 1 square of sky130A's fill scripts, extracted as floating metal \
             and taken out exactly as the couplings that it adds",
            "its fill kept out of 1 stated area by SkyWater's waffle drops",
        ]
    );
    assert_eq!(
        own_fill(
            &gf,
            OwnFill {
                squares: 120,
                stated: 2
            }
        ),
        vec![
            "with its own fill, 120 squares of gf180mcuD's fill scripts, extracted as floating \
             metal and taken out exactly as the couplings that they add",
        ]
    );
    assert_eq!(
        own_fill(
            &sky,
            OwnFill {
                squares: 0,
                stated: 0
            }
        ),
        Vec::<String>::new()
    );
}

#[test]
fn stress_fingers_counts_typed_cards_and_refuses_missing_lengths() {
    let cells = HashSet::from(["nfet_03v3".to_string()]);
    let module = Module {
        name: "dut_extracted".to_string(),
        body: Some(module::Body::Cards(Box::new(Cards {
            cards: vec![
                finger_card("X0", "nfet_03v3", "4.4e-07", "1e-06"),
                // Zero sa is not shifted.
                finger_card("X1", "nfet_03v3", "0", "1e-06"),
                // Wrong cell is ignored.
                finger_card("X2", "pfet_03v3", "4.4e-07", "1e-06"),
                // Non-X card is ignored.
                finger_card("D0", "nfet_03v3", "4.4e-07", "1e-06"),
                // Duplicate sa parameter: last wins (positive).
                Card {
                    name: "X3".to_string(),
                    element: Some(card::Element::Device(Box::new(cards::Device {
                        cell: "nfet_03v3".to_string(),
                        nets: vec![
                            "a".to_string(),
                            "a".to_string(),
                            "b".to_string(),
                            "b".to_string(),
                        ],
                        parameters: vec![
                            Parameter {
                                name: "sa".to_string(),
                                value: "0".to_string(),
                                ..Default::default()
                            },
                            Parameter {
                                name: "sa".to_string(),
                                value: "0.5u".to_string(),
                                ..Default::default()
                            },
                            Parameter {
                                name: "sb".to_string(),
                                value: "0.5u".to_string(),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    assert_eq!(stress_fingers(&module, &cells).unwrap(), 2);

    // Missing sb is refused with Python's KeyError words.
    let missing = Module {
        name: "dut_extracted".to_string(),
        body: Some(module::Body::Cards(Box::new(Cards {
            cards: vec![Card {
                name: "X9".to_string(),
                element: Some(card::Element::Device(Box::new(cards::Device {
                    cell: "nfet_03v3".to_string(),
                    nets: vec![
                        "a".to_string(),
                        "a".to_string(),
                        "b".to_string(),
                        "b".to_string(),
                    ],
                    parameters: vec![Parameter {
                        name: "sa".to_string(),
                        value: "1u".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let err = stress_fingers(&missing, &cells).unwrap_err();
    assert_eq!(err.to_string(), "dut_extracted: X9 has no 'sb'");
}

#[test]
fn resting_and_stressed_cover_schematic_and_extracted_cases() {
    let gf = pdk_fixture("gf180mcuD", false, "");
    let sky = pdk_fixture("sky130A", true, "SkyWater's waffle drops");
    let mos_sch = mosfet_schematic(true);
    let res_sch = mosfet_schematic(false);
    let stress = stress_estimate();
    let stressed = vec![stress.clone()];
    let empty_declined = BTreeSet::new();
    let empty_overrides = BTreeMap::new();

    // Schematic: sky130A has WITHOUT_STRESS for MOSFETs, not resistors.
    let mut r_sky = SpecReport {
        pdk: "sky130A".to_string(),
        netlist: EnumValue::from(spec_report::Netlist::SCHEMATIC),
        ..Default::default()
    };
    record_resting(
        &mos_sch,
        None,
        &sky,
        &mut r_sky,
        &[],
        &empty_declined,
        &empty_overrides,
        None,
    )
    .unwrap();
    assert_eq!(r_sky.resting, vec![WITHOUT_STRESS]);

    record_resting(
        &res_sch,
        None,
        &sky,
        &mut r_sky,
        &[],
        &empty_declined,
        &empty_overrides,
        None,
    )
    .unwrap();
    assert!(r_sky.resting.is_empty());

    // Extracted with two NMOS fingers on gf180mcuD: default, declined, overridden.
    let dut = extracted_of_cards(
        &mos_sch,
        vec![
            finger_card("X0", "nfet_03v3", "4.4e-07", "1e-06"),
            finger_card("X1", "nfet_03v3", "4.4e-07", "1e-06"),
        ],
    );
    let declined = BTreeSet::from([stress.name.clone()]);
    let overrides = BTreeMap::from([(stress.name.clone(), 0.5)]);

    assert_eq!(
        with_stress(&dut, &gf, &stressed, &empty_declined, &empty_overrides).unwrap(),
        Some(1.0)
    );
    assert_eq!(
        with_stress(&dut, &gf, &stressed, &declined, &empty_overrides).unwrap(),
        Some(0.0)
    );
    assert_eq!(
        with_stress(&dut, &gf, &stressed, &empty_declined, &overrides).unwrap(),
        Some(0.5)
    );
    assert_eq!(
        with_stress(&mos_sch, &gf, &stressed, &empty_declined, &empty_overrides).unwrap(),
        None
    );
    assert_eq!(
        with_stress(
            &dut,
            &gf,
            &[stress.clone(), stress.clone()],
            &empty_declined,
            &empty_overrides
        )
        .unwrap_err()
        .to_string(),
        "gf180mcuD has 2 estimates of a finger's stress, but its subcircuits take one scale"
    );

    assert_eq!(
        stress_words(&stress, &empty_declined, &empty_overrides).unwrap(),
        "with Ledare's rough estimate of the diffusion's stress, from SKY130's coefficients"
    );
    assert_eq!(
        stress_words(&stress, &declined, &empty_overrides).unwrap(),
        "without Ledare's roughly estimated diffusion's stress"
    );
    assert_eq!(
        stress_words(&stress, &empty_declined, &overrides).unwrap(),
        "with the block's own diffusion's stress, 0.5 times the coefficients, in place of \
         Ledare's estimate"
    );

    let mut report = SpecReport {
        pdk: "gf180mcuD".to_string(),
        netlist: EnumValue::from(spec_report::Netlist::EXTRACTED),
        ..Default::default()
    };
    record_stressed(
        &dut,
        &gf,
        &mut report,
        &stressed,
        &empty_declined,
        &empty_overrides,
    )
    .unwrap();
    assert_eq!(
        report.stressed,
        vec![ChosenStress {
            estimate: "estimated_diffusion_stress".to_string(),
            phrase: "diffusion's stress".to_string(),
            firmness: "Ledare's rough estimate".to_string(),
            estimated: "Ledare's roughly estimated".to_string(),
            basis: "another PDK's figure".to_string(),
            source: "SKY130's coefficients".to_string(),
            missing: "the PDK's cards leave it out".to_string(),
            fingers: 2,
            declined: false,
            own_scale: 0.0,
            ..Default::default()
        }]
    );
    assert_eq!(stress_scale(&report.stressed[0]), 1.0);

    // PMOS-only extracted netlist: 0 fingers, included only when declined or overridden.
    let pmos_dut = extracted_of_cards(
        &mos_sch,
        vec![finger_card("X0", "pfet_03v3", "4.4e-07", "1e-06")],
    );
    assert!(
        stress_uses(&pmos_dut, &gf, &stressed, &empty_declined, &empty_overrides)
            .unwrap()
            .is_empty()
    );
    let declined_uses =
        stress_uses(&pmos_dut, &gf, &stressed, &declined, &empty_overrides).unwrap();
    assert_eq!(declined_uses.len(), 1);
    assert_eq!(declined_uses[0].1, 0);

    // Full extracted with 0.05250001 ohms rounded to 0.0525 -> "52 mΩ".
    let ext = Extracted {
        package: dut.clone(),
        points: BTreeMap::new(),
        sizes: BTreeMap::new(),
        junctions: BTreeMap::new(),
        passives: BTreeMap::new(),
        pins: Vec::new(),
        estimated_squares: Some(EstimatedSquares {
            estimated: 2,
            total: 6,
            ohms: 0.0525,
        }),
        own_fill: OwnFill {
            squares: 120,
            stated: 2,
        },
    };
    record_resting(
        &dut,
        Some(&mos_sch),
        &gf,
        &mut report,
        &stressed,
        &empty_declined,
        &empty_overrides,
        Some(&ext),
    )
    .unwrap();
    assert_eq!(report.resting.len(), 3);
    assert!(report.resting[0].contains("adding at most 52 mΩ a terminal"));
}

#[test]
fn chosen_mismatch_taken_and_stress_coefficients() {
    let mismatch = EstimatePart {
        name: "estimated_resistor_mismatch".to_string(),
        phrase: "resistor mismatch".to_string(),
        firmness: EnumValue::from(Firmness::MEASURED),
        basis: EnumValue::from(Basis::OTHER_PDK_FIGURE),
        source: "SKY130's res_high_po and res_xhigh_po".to_string(),
        missing: "GF's model document gives ppolyf_u_1k no local statistical model".to_string(),
        fills: Some(estimate_part::Fills::Mismatch(Box::new(MismatchEstimate {
            cell: "ppolyf_u_1k".to_string(),
            parameter: "r_rsh0".to_string(),
            area: vec!["r_l".to_string(), "r_w".to_string()],
            parallel: "par".to_string(),
            coefficient: MessageField::some(qty(3.47, "%*um")),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let declined = BTreeSet::from(["estimated_diffusion_stress".to_string()]);
    let overrides = BTreeMap::from([
        ("estimated_resistor_mismatch".to_string(), 2.5),
        ("estimated_diffusion_stress".to_string(), 0.5),
    ]);
    let (m_declined, m_overrides) =
        mismatch_choices(std::slice::from_ref(&mismatch), &declined, &overrides);
    assert!(m_declined.is_empty());
    assert_eq!(
        m_overrides,
        BTreeMap::from([("estimated_resistor_mismatch".to_string(), 2.5)])
    );

    let record = chosen_mismatch(&mismatch, &declined, &overrides).unwrap();
    assert_eq!(
        record,
        ChosenMismatch {
            estimate: "estimated_resistor_mismatch".to_string(),
            phrase: "resistor mismatch".to_string(),
            firmness: "Ledare's estimate".to_string(),
            estimated: "Ledare's estimated".to_string(),
            basis: "another PDK's figure".to_string(),
            source: "SKY130's res_high_po and res_xhigh_po".to_string(),
            missing: "GF's model document gives ppolyf_u_1k no local statistical model".to_string(),
            cell: "ppolyf_u_1k".to_string(),
            coefficient_percent_um: 3.47,
            declined: false,
            own_percent_um: 2.5,
            ..Default::default()
        }
    );
    assert_eq!(
        chosen_mismatches(std::slice::from_ref(&mismatch), &declined, &overrides).unwrap(),
        vec![record]
    );
    let taken = taken_mismatches(std::slice::from_ref(&mismatch), &declined, &overrides);
    assert_eq!(taken.len(), 1);
    assert_eq!(taken[0].name, "estimated_resistor_mismatch");
    assert!(!taken[0].declined);
    assert_eq!(taken[0].figure.as_option(), Some(&qty(2.5, "%*um")));

    // Stress coefficients sorted by cell name.
    let gf = pdk_fixture("gf180mcuD", false, "");
    let coeffs = stress_coefficients(&gf, &[stress_estimate()]).unwrap();
    assert_eq!(coeffs.len(), 1);
    assert_eq!(coeffs[0].cell, "nfet_03v3");
    assert_eq!(coeffs[0].kvth0, 9.8e-9);
    assert_eq!(coeffs[0].ku0, -2.7e-8);
    assert_eq!(coeffs[0].wkvth0, 2e-7);
    assert_eq!(coeffs[0].wku0, 0.0);
    assert_eq!(coeffs[0].reference, 4.4e-7);
}

#[test]
fn layout_size_computes_exact_nm_to_m_and_handles_hierarchy_and_errors() {
    // 37575 nm must match the literal 37.575e-6, not 37575 * 1e-9.
    assert_eq!(nm_to_m(37_575).to_bits(), 37.575e-6_f64.to_bits());

    let rect = |x0, y0, x1, y1| {
        MessageField::some(ProtoRect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        })
    };

    // Single cell matching block_test.py's _CountingLayout: (0,0)-(2000,3000).
    let single = Library {
        top: "inv".to_string(),
        cells: vec![Cell {
            name: "inv".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![Shape {
                    layer: "m1".to_string(),
                    net: "y".to_string(),
                    rect: rect(0, 0, 2000, 3000),
                    ..Default::default()
                }],
                pins: vec![Pin {
                    net: "a".to_string(),
                    layer: "m1".to_string(),
                    rect: rect(0, 0, 500, 500),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let size = layout_size(&single).unwrap();
    assert_eq!(
        size,
        LayoutSize {
            width: qty(2000.0 / 1e9, "m"),
            height: qty(3000.0 / 1e9, "m"),
        }
    );
    assert_eq!(size.area(), qty((2000.0 / 1e9) * (3000.0 / 1e9), "m^2"));

    assert!(check_library_top("cells.binpb", &single, "inv").is_ok());
    assert_eq!(
        check_library_top("cells.binpb", &single, "other")
            .unwrap_err()
            .to_string(),
        "cells.binpb has the cells of inv, not of the block's schematic, other"
    );

    // Placed child rotated 90 degrees and mirrored, plus ExternalGds pins.
    let hierarchical = Library {
        top: "top".to_string(),
        cells: vec![
            Cell {
                name: "ext".to_string(),
                body: Some(cell::Body::ExternalGds(Box::new(ExternalGds {
                    cell: "ext".to_string(),
                    pins: vec![Pin {
                        net: "p".to_string(),
                        layer: "m1".to_string(),
                        rect: rect(0, 0, 1000, 4000),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Cell {
                name: "top".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    placements: vec![Placement {
                        name: "X1".to_string(),
                        cell: "ext".to_string(),
                        x: 500,
                        y: -100,
                        rotation: 90,
                        mirror: true,
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    // ext (0,0)-(1000,4000) -> mirror y: (0,-4000)-(1000,0)
    // -> rot90 (-y, x): (0,0)-(4000,1000) -> +(500,-100): (500,-100)-(4500,900)
    // width = 4000 nm, height = 1000 nm.
    let h_size = layout_size(&hierarchical).unwrap();
    assert_eq!(h_size.width, qty(4000.0 / 1e9, "m"));
    assert_eq!(h_size.height, qty(1000.0 / 1e9, "m"));

    // Empty cell refused.
    let empty = Library {
        top: "empty".to_string(),
        cells: vec![Cell {
            name: "empty".to_string(),
            body: Some(cell::Body::Geometry(Box::default())),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        layout_size(&empty).unwrap_err().to_string(),
        "empty is empty"
    );
}

// --- coupling.rs tests ---

fn cap_card(name: &str, a: &str, b: &str, value: &str) -> Card {
    Card {
        name: name.to_string(),
        element: Some(card::Element::Capacitor(Box::new(Ideal {
            nets: vec![a.to_string(), b.to_string()],
            value: value.to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn single_coupling_schematic() -> Package {
    Package {
        top: "single".to_string(),
        modules: vec![Module {
            name: "single".to_string(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                port_msg("ibias", port::Direction::INPUT, port::Role::BIAS),
                port_msg("clk", port::Direction::INPUT, port::Role::CLOCK),
                port_msg("outd.n1", port::Direction::OUTPUT, port::Role::SIGNAL),
                port_msg("missing", port::Direction::OUTPUT, port::Role::SIGNAL),
                port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec![
                    "clk".to_string(),
                    "ibias".to_string(),
                    "missing".to_string(),
                    "outd.n1".to_string(),
                    "vss".to_string(),
                ],
                intents: vec![
                    Intent {
                        kind: Some(intent::Kind::Aggressor(Box::new(Aggressor {
                            net: "outd.n1".to_string(),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    Intent {
                        kind: Some(intent::Kind::Aggressor(Box::new(Aggressor {
                            net: "missing".to_string(),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    Intent {
                        kind: Some(intent::Kind::Aggressor(Box::new(Aggressor {
                            net: "ibias".to_string(),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn pair_coupling_schematic() -> Package {
    let mos = |name: &str, d: &str, g: &str| Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            cell: "nfet_03v3".to_string(),
            polarity: EnumValue::from(Polarity::NMOS),
            d: d.to_string(),
            g: g.to_string(),
            s: "vss".to_string(),
            b: "vss".to_string(),
            finger_width_nm: 1000,
            length_nm: 500,
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let sens = |net: &str| Intent {
        kind: Some(intent::Kind::Sensitive(Box::new(Sensitive {
            net: net.to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let aggr = |net: &str| Intent {
        kind: Some(intent::Kind::Aggressor(Box::new(Aggressor {
            net: net.to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    Package {
        top: "pair".to_string(),
        modules: vec![Module {
            name: "pair".to_string(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                port_msg("inp", port::Direction::INPUT, port::Role::SIGNAL),
                port_msg("inn", port::Direction::INPUT, port::Role::SIGNAL),
                port_msg("clk", port::Direction::INPUT, port::Role::CLOCK),
                port_msg("outp", port::Direction::OUTPUT, port::Role::SIGNAL),
                port_msg("outn", port::Direction::OUTPUT, port::Role::SIGNAL),
                port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec![
                    "clk".to_string(),
                    "inn".to_string(),
                    "inp".to_string(),
                    "outn".to_string(),
                    "outp".to_string(),
                    "vss".to_string(),
                ],
                devices: vec![mos("M1", "outp", "inp"), mos("M2", "outn", "inn")],
                intents: vec![
                    Intent {
                        kind: Some(intent::Kind::Symmetry(Box::new(SymmetryPair {
                            a: "M1".to_string(),
                            b: "M2".to_string(),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    sens("inp"),
                    sens("inn"),
                    aggr("inp"),
                    aggr("inn"),
                    aggr("outp"),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn coupling_absolute_differential_schematic_and_wiring() {
    let single = single_coupling_schematic();
    let single_dut = extracted_of_cards(
        &single,
        vec![
            cap_card("C1", "outd.n1", "ibias.t0", "2f"),
            cap_card("C2", "outd.n1.t2", "ibias.n1", "0.5f"),
            cap_card("C3", "clk.n0", "ibias", "3f"),
            cap_card("C4", "ibias.n1", "ibias.t0", "100f"),
            cap_card("C5", "vss", "ibias", "10p"),
            finger_card("Xmos", "nfet_03v3", "1u", "1u"),
        ],
    );
    let values = coupling(&single_dut, Some(&single), "ibias", true).unwrap();
    assert_eq!(
        values.keys().map(String::as_str).collect::<Vec<_>>(),
        vec!["clk", "missing", "outd.n1"]
    );
    assert_eq!(values["outd.n1"], 2.5 * 1e-15);
    assert_eq!(values["clk"], 3.0 * 1e-15);
    assert_eq!(values["missing"], 0.0);

    // Bare extracted block without source schematic fails.
    let err = coupling(&single_dut, None, "ibias", true).unwrap_err();
    assert_eq!(
        err,
        coupling::Error::Coupling(
            "coupling needs the extracted block's source schematic".to_string()
        )
    );

    // Pair: differential and absolute modes, and bad net refusal.
    let pair = pair_coupling_schematic();
    let pair_dut = extracted_of_cards(
        &pair,
        vec![
            cap_card("C1", "clk", "inp.n0", "2f"),
            cap_card("C2", "clk", "inn.n1", "5f"),
            cap_card("C3", "outp.t0", "inp", "4f"),
            cap_card("C4", "outp.n1", "inn", "1f"),
            cap_card("C5", "inp", "inn", "99p"),
        ],
    );
    let pos = coupling(&pair_dut, Some(&pair), "inp", true).unwrap();
    let neg = coupling(&pair_dut, Some(&pair), "inn", true).unwrap();
    assert_eq!(pos["clk"], 2.0 * 1e-15 - 5.0 * 1e-15);
    assert_eq!(pos["outp"], 4.0 * 1e-15 - 1.0 * 1e-15);
    assert_eq!(neg["clk"], -pos["clk"]);
    assert_eq!(neg["outp"], -pos["outp"]);

    let abs_pos = coupling(&pair_dut, Some(&pair), "inp", false).unwrap();
    assert_eq!(abs_pos["clk"], 2.0 * 1e-15);
    assert_eq!(abs_pos["outp"], 4.0 * 1e-15);

    // Schematic returns 0.0 for all aggressors and refuses non-sensitive nets.
    let sch_vals = coupling(&pair, None, "inp", true).unwrap();
    assert_eq!(sch_vals["clk"], 0.0);
    assert_eq!(sch_vals["outp"], 0.0);
    let err = coupling(&pair, None, "clk", true).unwrap_err();
    assert_eq!(
        err,
        coupling::Error::Coupling("pair: 'clk' is not a sensitive net".to_string())
    );

    // wiring_coupling wraps each sensitive net's aggressors as Quantity in "F".
    let wired = wiring_coupling(&pair_dut, Some(&pair)).unwrap();
    assert_eq!(
        wired.keys().map(String::as_str).collect::<Vec<_>>(),
        vec!["inn", "inp"]
    );
    assert_eq!(wired["inp"].aggressors["clk"], qty(pos["clk"], "F"));
    assert_eq!(wired["inp"].aggressors["outp"], qty(pos["outp"], "F"));

    // Hierarchical schematic with child MOSFET counts for has_mosfets and flat_nets.
    let child = Module {
        name: "child".to_string(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_msg("d", port::Direction::INOUT, port::Role::SIGNAL),
            port_msg("g", port::Direction::INPUT, port::Role::SIGNAL),
            port_msg("s", port::Direction::INOUT, port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["d".to_string(), "g".to_string(), "s".to_string()],
            devices: vec![Device {
                name: "M1".to_string(),
                kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                    cell: "nfet_03v3".to_string(),
                    polarity: EnumValue::from(Polarity::NMOS),
                    d: "d".to_string(),
                    g: "g".to_string(),
                    s: "s".to_string(),
                    b: "s".to_string(),
                    finger_width_nm: 1000,
                    length_nm: 280,
                    fingers: 1,
                    multiplier: 1,
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let parent = Package {
        top: "parent".to_string(),
        modules: vec![
            child,
            Module {
                name: "parent".to_string(),
                kind: EnumValue::from(module::Kind::MANUFACTURABLE),
                ports: vec![
                    port_msg("ibias", port::Direction::INPUT, port::Role::BIAS),
                    port_msg("clk", port::Direction::INPUT, port::Role::CLOCK),
                    port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
                ],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["clk".to_string(), "ibias".to_string(), "vss".to_string()],
                    instances: vec![Instance {
                        name: "X1".to_string(),
                        module: "child".to_string(),
                        connections: vec![
                            Connection {
                                port: "d".to_string(),
                                net: "clk".to_string(),
                                ..Default::default()
                            },
                            Connection {
                                port: "g".to_string(),
                                net: "ibias".to_string(),
                                ..Default::default()
                            },
                            Connection {
                                port: "s".to_string(),
                                net: "vss".to_string(),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let parent_dut =
        extracted_of_cards(&parent, vec![cap_card("C1", "clk.n0", "ibias.t1", "1.5f")]);
    let p_wired = wiring_coupling(&parent_dut, Some(&parent)).unwrap();
    assert_eq!(p_wired["ibias"].aggressors["clk"], qty(1.5 * 1e-15, "F"));
    let sky = pdk_fixture("sky130A", true, "");
    let mut parent_report = SpecReport {
        pdk: "sky130A".to_string(),
        netlist: EnumValue::from(spec_report::Netlist::SCHEMATIC),
        ..Default::default()
    };
    record_resting(
        &parent,
        None,
        &sky,
        &mut parent_report,
        &[],
        &BTreeSet::new(),
        &BTreeMap::new(),
        None,
    )
    .unwrap();
    assert_eq!(parent_report.resting, vec![WITHOUT_STRESS]);

    // Check chosen_stress with every Basis variant.
    for (basis, expected) in [
        (Basis::SAME_PDK_FIGURE, "the same PDK's figure"),
        (Basis::OTHER_PDK_FIGURE, "another PDK's figure"),
        (Basis::OTHER_PDK_RULE, "another PDK's rule"),
        (Basis::OTHER_PDK_MODEL_RANGE, "another PDK's model range"),
        (Basis::OTHER_PDK_FORMULA, "another PDK's formula"),
        (Basis::MEASUREMENT, "a published measurement"),
        (Basis::RULE_OF_THUMB, "a rule of thumb"),
    ] {
        let mut est = stress_estimate();
        est.basis = EnumValue::from(basis);
        let chosen = chosen_stress(&est, 1, &BTreeSet::new(), &BTreeMap::new()).unwrap();
        assert_eq!(chosen.basis, expected);
    }
}

#[test]
fn coupling_field_bytes_writes_both_map_levels_in_upb_order() {
    let mut keys = vec!["clk", "clkb", "clk_b", "bias", "bias_ref", ""];
    keys.sort_by(|a, b| upb_order(a, b));
    assert_eq!(keys, ["bias_ref", "bias", "clk_b", "clkb", "clk", ""]);

    let mut bias_aggrs = BTreeMap::new();
    bias_aggrs.insert("clk".to_string(), qty(1e-15, "F"));
    bias_aggrs.insert("clk_b".to_string(), qty(2e-15, "F"));
    bias_aggrs.insert("clkb".to_string(), qty(0.0, "F"));
    let mut bias_ref_aggrs = BTreeMap::new();
    bias_ref_aggrs.insert("clk".to_string(), qty(3e-15, "F"));
    bias_ref_aggrs.insert("clk_b".to_string(), qty(4e-15, "F"));

    let mut map = BTreeMap::new();
    map.insert(
        "bias".to_string(),
        Coupling {
            aggressors: bias_aggrs,
            ..Default::default()
        },
    );
    map.insert(
        "bias_ref".to_string(),
        Coupling {
            aggressors: bias_ref_aggrs,
            ..Default::default()
        },
    );

    let bytes = coupling_field_bytes(&map);
    // Decodes cleanly back into BlockUnderTest with identical typed maps.
    let decoded = BlockUnderTest::decode_from_slice(&bytes).unwrap();
    assert_eq!(decoded.coupling, map);

    // Buffa's lexicographical BTreeMap encoding differs on prefix keys.
    let buffa_bytes = BlockUnderTest {
        coupling: map.clone(),
        ..Default::default()
    }
    .encode_to_vec();
    assert_ne!(bytes, buffa_bytes);

    // First entry on the wire must be "bias_ref", with "clk_b" before "clk".
    let pos_bias_ref = bytes
        .windows(b"bias_ref".len())
        .position(|w| w == b"bias_ref")
        .unwrap();
    let pos_bias_only = bytes
        .windows(b"\x04bias\x12".len())
        .position(|w| w == b"\x04bias\x12")
        .unwrap();
    assert!(pos_bias_ref < pos_bias_only);
    let first_section = &bytes[pos_bias_ref..pos_bias_only];
    let pos_clk_b = first_section
        .windows(b"clk_b".len())
        .position(|w| w == b"clk_b")
        .unwrap();
    let pos_clk = first_section
        .windows(b"\x03clk\x12".len())
        .position(|w| w == b"\x03clk\x12")
        .unwrap();
    assert!(pos_clk_b < pos_clk);

    // Empty coupling produces empty wire bytes; empty Coupling entry writes field 2 length 0.
    assert!(coupling_field_bytes(&BTreeMap::new()).is_empty());
    let mut empty_aggr = BTreeMap::new();
    empty_aggr.insert("ibias".to_string(), Coupling::default());
    assert_eq!(
        coupling_field_bytes(&empty_aggr),
        [0x7a, 9, 0x0a, 5, b'i', b'b', b'i', b'a', b's', 0x12, 0x00]
    );
}
