// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `adapt.rs` (`condition_of`, `simulator_config`, eager
//! reachability validation + four per-field annotation walks, `driven`, and
//! `simulation_of`).

use std::fs;
use std::path::PathBuf;

use buffa::{EnumValue, Message, MessageField};
use circuit::canonical;
use circuit_rust_proto::ledare::cards::{Card, Device as CardDevice, Ideal, card};
use circuit_rust_proto::ledare::{
    Cards, CurrentSource, Device, IdealResistor, Instance, Module, Netlist, Package,
    PiecewiseLinear, Port, Pulse, SourceValue, Switch, VoltageSource, device, module,
    piecewise_linear, port, source_value,
};
use compile_rust_proto::ledare::sim as compile;
use pdk_rust_proto::ledare::Pdk;
use quantity_rust_proto::ledare::Quantity;
use simulation_rust_proto::ledare::toolbox::ngspice::Simulation as SimulationFile;

use crate::adapt::{
    Analysis, Condition, Drive, IntegrationMethod, MatrixSolver, NOISE_MAX_HZ, NOISE_MIN_HZ,
    Simulation, analysis_of, condition_of, driven, extract_fixture, simulation_of,
};
use crate::gradient::{Gradient, Parameter, Place, Polarity};
use crate::mismatch::{Estimated, Unit};
use crate::process::Process;

/// The PDK whose descriptor the variable `env_var` names, `<PDK>_PDK`,
/// with its simulator's configuration, which `<PDK>_SIMULATION` names, and
/// its cards' facts, which `<PDK>_SPICE_CARD_FORMAT` names.
pub(crate) fn load_pdk(env_var: &str) -> Process {
    let simulation = env_var.replace("_PDK", "_SIMULATION");
    let cards = env_var.replace("_PDK", "_SPICE_CARD_FORMAT");
    Process::new(
        load_descriptor(env_var),
        load_simulation(&simulation),
        crate::process::cards_of(&cards),
    )
}

fn load_simulation(env_var: &str) -> SimulationFile {
    let r = runfiles::Runfiles::create().expect("runfiles");
    let path = runfiles::rlocation!(r, std::env::var(env_var).expect("env")).expect("path");
    SimulationFile::decode_from_slice(&std::fs::read(path).expect("read simulation"))
        .expect("decode simulation")
}

fn load_descriptor(env_var: &str) -> Pdk {
    let r = runfiles::Runfiles::create().expect("runfiles");
    let rlocation = std::env::var(env_var).expect("PDK env var set");
    let path: PathBuf = runfiles::rlocation!(r, rlocation).expect("rlocation");
    let bytes = fs::read(&path).expect("read PDK binpb");
    Pdk::decode_from_slice(&bytes).expect("decode Pdk")
}

pub(crate) fn qty(value: f64, unit: &str) -> Quantity {
    Quantity {
        value: Some(value),
        unit: Some(unit.to_string()),
        ..Default::default()
    }
}

fn nominal_condition_proto() -> compile::Condition {
    compile::Condition {
        corner: "tt".to_string(),
        passive_corner: "tt".to_string(),
        temperature: MessageField::some(qty(27.0, "degC")),
        supply_scale: MessageField::some(qty(1.0, "1")),
        supply_class: "core".to_string(),
        ..Default::default()
    }
}

pub(crate) fn vsource_device(name: &str, p: &str, n: &str, dc: f64) -> Device {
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

fn isource_device(name: &str, p: &str, n: &str, dc: f64) -> Device {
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

fn resistor_device(name: &str, a: &str, b: &str, ohms: f64) -> Device {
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

pub(crate) fn ground_port(name: &str) -> Port {
    Port {
        name: name.to_string(),
        direction: EnumValue::Known(port::Direction::INOUT),
        role: EnumValue::Known(port::Role::GROUND),
        ..Default::default()
    }
}

fn netlist_module(
    name: &str,
    kind: module::Kind,
    ports: Vec<Port>,
    nets: Vec<&str>,
    devices: Vec<Device>,
    instances: Vec<(&str, &str)>,
) -> Module {
    Module {
        name: name.to_string(),
        kind: EnumValue::Known(kind),
        ports,
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: nets.into_iter().map(str::to_string).collect(),
            devices,
            instances: instances
                .into_iter()
                .map(|(iname, mname)| Instance {
                    name: iname.to_string(),
                    module: mname.to_string(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

pub(crate) fn place_proto(
    device: &str,
    polarity: &str,
    x: Quantity,
    y: Quantity,
) -> compile::Place {
    compile::Place {
        device: device.to_string(),
        polarity: polarity.to_string(),
        x: MessageField::some(x),
        y: MessageField::some(y),
        ..Default::default()
    }
}

fn simple_schematic(name: &str) -> Package {
    Package {
        top: name.to_string(),
        modules: vec![netlist_module(
            name,
            module::Kind::MANUFACTURABLE,
            vec![],
            vec!["a", "mid"],
            vec![],
            vec![],
        )],
        ..Default::default()
    }
}

#[test]
fn condition_of_converts_quantities_swept_gradients_and_estimate_presence() {
    let mut msg = nominal_condition_proto();
    msg.corner = "ss".to_string();
    msg.passive_corner = "hl".to_string();
    msg.temperature = MessageField::some(qty(125.0000001, "degC"));
    msg.supply_scale = MessageField::some(qty(90.0, "%"));
    msg.sample = 3;
    msg.mismatch = true;
    msg.process = true;
    msg.swept = vec![
        compile::Swept {
            name: "iin".to_string(),
            quantity: MessageField::some(qty(2e-5, "A")),
            ..Default::default()
        },
        compile::Swept {
            name: "code".to_string(),
            quantity: MessageField::some(qty(7.0, "1")),
            ..Default::default()
        },
    ];
    msg.gradient = MessageField::some(compile::Gradient {
        polarity: "nmos".to_string(),
        dx: 0.6,
        dy: 0.8,
        size: Some(compile::gradient::Size::Threshold(Box::new(qty(
            10_000.0, "mV/m",
        )))),
        ..Default::default()
    });
    let cond = condition_of(&msg).expect("valid condition");
    assert_eq!(cond.corner, "ss");
    assert_eq!(cond.passive_corner, "hl");
    assert_eq!(cond.temperature_c, 125.0000001);
    assert!((cond.supply_scale - 0.9).abs() < 1e-15);
    assert_eq!(cond.sample, 3);
    assert!(cond.mismatch);
    assert!(cond.process);
    assert_eq!(
        cond.values,
        vec![
            ("iin".to_string(), 2e-5, "A".to_string()),
            ("code".to_string(), 7.0, "1".to_string()),
        ]
    );
    let grad = cond.gradient.expect("gradient");
    assert_eq!(grad.parameter, Parameter::Threshold);
    assert_eq!(grad.polarity, Polarity::Nmos);
    assert!((grad.size - 10.0).abs() < 1e-12);

    // A sample's estimates are the batch's to deal, not the condition's.
    assert!(cond.estimated.is_empty());
}

#[test]
fn condition_of_converts_current_factor_gradient_and_refuses_invalid() {
    let mut msg = nominal_condition_proto();
    msg.gradient = MessageField::some(compile::Gradient {
        polarity: "pmos".to_string(),
        dx: -1.0,
        dy: 0.0,
        size: Some(compile::gradient::Size::CurrentFactor(Box::new(qty(
            0.005, "1/mm",
        )))),
        ..Default::default()
    });
    let cond = condition_of(&msg).expect("valid current_factor gradient");
    let grad = cond.gradient.expect("gradient");
    assert_eq!(grad.parameter, Parameter::CurrentFactor);
    assert_eq!(grad.polarity, Polarity::Pmos);
    assert!((grad.size - 5.0).abs() < 1e-12);

    // Missing gradient size.
    let mut no_size = nominal_condition_proto();
    no_size.gradient = MessageField::some(compile::Gradient {
        polarity: "nmos".to_string(),
        dx: 1.0,
        dy: 0.0,
        size: None,
        ..Default::default()
    });
    assert_eq!(
        condition_of(&no_size).unwrap_err(),
        "a gradient without its size"
    );

    // Invalid polarity.
    no_size.gradient.get_or_insert_default().polarity = "cmos".to_string();
    assert_eq!(
        condition_of(&no_size).unwrap_err(),
        "a polarity of 'cmos', neither nmos nor pmos"
    );

    // Wrong temperature unit (K != degC dimension).
    let mut bad_temp = nominal_condition_proto();
    bad_temp.temperature = MessageField::some(qty(300.0, "K"));
    assert_eq!(
        condition_of(&bad_temp).unwrap_err(),
        "\"K\" doesn't convert to \"degC\": degC alone is an absolute temperature, which converts to no other unit; its differences are in K"
    );

    // Wrong supply_scale unit.
    let mut bad_scale = nominal_condition_proto();
    bad_scale.supply_scale = MessageField::some(qty(1.8, "V"));
    assert_eq!(
        condition_of(&bad_scale).unwrap_err(),
        "\"V\" doesn't convert to \"1\": they are of different dimensions"
    );

    // Missing temperature quantity.
    let mut unset_temp = nominal_condition_proto();
    unset_temp.temperature = MessageField::none();
    assert_eq!(
        condition_of(&unset_temp).unwrap_err(),
        "a quantity without its value"
    );
}

#[test]
fn simulator_config_maps_params_and_monte_carlo_sessions_on_both_pdks() {
    for env_var in ["GF180MCUD_PDK", "SKY130A_PDK"] {
        let pdk = load_pdk(env_var);
        let session_size = if pdk.simulation.monte_carlo_session == 0 {
            1u32
        } else {
            pdk.simulation.monte_carlo_session as u32
        };

        // Nominal (sample == 0): mismatch/estimated stay off even if set on condition,
        // while params reflect mismatch/process flags exactly as conditions.py does.
        let nom = Condition {
            corner: "ff".to_string(),
            passive_corner: "hl".to_string(),
            temperature_c: -40.0,
            supply_scale: 1.0,
            supply_class: "core".to_string(),
            sample: 0,
            mismatch: false,
            process: true,
            values: vec![],
            gradient: None,
            estimated: vec![Estimated {
                name: "e".to_string(),
                cell: "c".to_string(),
                parameter: "p".to_string(),
                parallel: "m".to_string(),
                scale: Some(1.0),
            }],
            session_seeds: vec![],
            mismatch_mask: None,
            wiring_ablation: None,
        };
        assert_eq!(nom.monte_carlo_session(&pdk).unwrap(), (0, 0));
        let cfg = nom.simulator_config(&pdk).unwrap();
        assert_eq!(cfg.seed, 0);
        assert!(cfg.session_seeds.is_empty());
        assert_eq!(cfg.seeds().unwrap(), vec![0]);
        assert!(!cfg.mismatch);
        assert!(!cfg.mismatch_models);
        assert!(cfg.estimated.is_empty());
        let expected_proc: Vec<(String, String)> = pdk
            .simulation
            .process_params
            .iter()
            .map(|p| (p.name.clone(), p.value.clone()))
            .collect();
        assert_eq!(cfg.params, expected_proc);

        // Monte Carlo sample in second chunk: sample = session_size + 2.
        let sample = session_size + 2;
        let mc = Condition {
            sample,
            mismatch: true,
            process: true,
            ..nom.clone()
        };
        assert_eq!(mc.monte_carlo_session(&pdk).unwrap(), (1, 1));
        let mc_cfg = mc.simulator_config(&pdk).unwrap();
        assert_eq!(mc_cfg.seed, sample);
        let expected_seeds: Vec<u32> = ((session_size + 1)..=(2 * session_size)).collect();
        assert_eq!(mc_cfg.session_seeds, expected_seeds);
        assert_eq!(mc_cfg.seeds().unwrap(), expected_seeds);
        assert!(mc_cfg.mismatch);
        assert!(mc_cfg.mismatch_models);
        assert_eq!(mc_cfg.estimated, nom.estimated);

        let mut expected_params: Vec<(String, String)> = pdk
            .simulation
            .mismatch_params
            .iter()
            .map(|p| (p.name.clone(), p.value.clone()))
            .collect();
        expected_params.extend(expected_proc);
        assert_eq!(mc_cfg.params, expected_params);

        // Process-only MC sample has mismatch_models == false.
        let proc_mc = Condition {
            sample: 1,
            mismatch: false,
            process: true,
            ..nom.clone()
        };
        let proc_cfg = proc_mc.simulator_config(&pdk).unwrap();
        assert!(!proc_cfg.mismatch_models);
        assert_eq!(proc_cfg.seed, 1);

        // Bad seed not in session_seeds refused.
        let mut bad_cfg = mc_cfg.clone();
        bad_cfg.seed = 99999;
        assert_eq!(
            bad_cfg.seeds().unwrap_err(),
            "seed 99999 is not in its session"
        );
    }

    // Zero monte_carlo_session defaults to 1; negative refused.
    let mut custom_pdk = Process::default();
    custom_pdk.simulation.monte_carlo_session = 0;
    let cond = condition_of(&compile::Condition {
        sample: 4,
        ..nominal_condition_proto()
    })
    .unwrap();
    assert_eq!(cond.monte_carlo_session(&custom_pdk).unwrap(), (3, 0));
    assert_eq!(
        cond.simulator_config(&custom_pdk).unwrap().session_seeds,
        vec![4]
    );
    custom_pdk.simulation.monte_carlo_session = -2;
    assert!(cond.simulator_config(&custom_pdk).is_err());
}

/// A condition's own session seeds, which whoever plans resolves (the
/// symmetry calibration's chunks of 32, symmetry_plan.rs's
/// `session_seeds`), are its sample's session whatever the PDK's
/// size, in their order; unset, the PDK's chunk; and each refusal: seeds
/// without a sample, a sample outside them, a seed twice, a seed 0.
#[test]
fn a_conditions_own_session_seeds_are_its_samples_session() {
    let pdk = load_pdk("GF180MCUD_PDK");
    assert_eq!(pdk.simulation.monte_carlo_session, 8);
    let given: Vec<u32> = (33..=64).rev().collect();
    let cond = condition_of(&compile::Condition {
        sample: 34,
        mismatch: true,
        session_seeds: given.clone(),
        ..nominal_condition_proto()
    })
    .unwrap();
    assert_eq!(cond.session_seeds, given);
    let cfg = cond.simulator_config(&pdk).unwrap();
    assert_eq!(cfg.seed, 34);
    assert_eq!(cfg.session_seeds, given);
    assert_eq!(cfg.seeds().unwrap(), given);
    assert!(cfg.mismatch_models);
    let unset = Condition {
        session_seeds: Vec::new(),
        ..cond.clone()
    };
    assert_eq!(
        unset.simulator_config(&pdk).unwrap(),
        crate::adapt::SimulatorConfig {
            session_seeds: (33..=40).collect(),
            ..cfg.clone()
        }
    );

    let refused = |sample: u32, session_seeds: Vec<u32>| {
        condition_of(&compile::Condition {
            sample,
            mismatch: true,
            session_seeds,
            ..nominal_condition_proto()
        })
        .unwrap()
        .simulator_config(&pdk)
        .unwrap_err()
    };
    assert_eq!(
        refused(0, vec![1, 2]),
        "a condition's session seeds are a Monte Carlo sample's, and it has no sample"
    );
    assert_eq!(refused(2, given.clone()), "seed 2 is not in its session");
    assert_eq!(refused(1, vec![1, 2, 2]), "seed 2 is in its session twice");
    assert_eq!(
        refused(1, vec![0, 1]),
        "a session's seed 0 is no Monte Carlo sample's"
    );
}

#[test]
fn extract_fixture_independent_per_field_pruning_walks() {
    // Hierarchy: tb -> X1(parent) -> Y1(child).
    // Parent carries `places`; child carries `places`, `units`, `stress_scale`, `schematic`.
    // Each of the four walks must prune ONLY on its own field:
    // - `places` stops at `parent` (child's places are masked);
    // - `units`, `stress_scale`, and `schematic` descend through `parent` and collect `child`'s.
    let child_schem = simple_schematic("child_src");
    let fixture = compile::Fixture {
        testbench: MessageField::some(Package {
            top: "tb".to_string(),
            modules: vec![
                netlist_module(
                    "tb",
                    module::Kind::TESTBENCH,
                    vec![ground_port("gnd")],
                    vec!["gnd", "vdd"],
                    vec![vsource_device("VDD", "vdd", "gnd", 1.8)],
                    vec![("X1", "parent")],
                ),
                netlist_module(
                    "parent",
                    module::Kind::MANUFACTURABLE,
                    vec![],
                    vec!["a"],
                    vec![],
                    vec![("Y1", "child")],
                ),
                netlist_module(
                    "child",
                    module::Kind::MANUFACTURABLE,
                    vec![],
                    vec!["b"],
                    vec![],
                    vec![],
                ),
            ],
            ..Default::default()
        }),
        annotated: vec![
            compile::Annotated {
                module: "parent".to_string(),
                places: MessageField::some(compile::Places {
                    places: vec![place_proto("M1", "nmos", qty(1.5, "um"), qty(-250.0, "nm"))],
                    ..Default::default()
                }),
                ..Default::default()
            },
            compile::Annotated {
                module: "child".to_string(),
                places: MessageField::some(compile::Places {
                    places: vec![place_proto(
                        "M2",
                        "pmos",
                        qty(100.0, "nm"),
                        qty(200.0, "nm"),
                    )],
                    ..Default::default()
                }),
                units: MessageField::some(compile::Units {
                    units: vec![compile::Unit {
                        instance: "XM2".to_string(),
                        device: "M2".to_string(),
                        index: 0,
                        cell: "pfet_03v3".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
                stress_scale: Some(0.0),
                schematic: MessageField::some(child_schem.clone()),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let extracted = extract_fixture(&fixture).expect("valid fixture");
    assert_eq!(extracted.places.len(), 1);
    assert_eq!(extracted.places[0].0, "parent");
    assert_eq!(
        extracted.places[0].1,
        vec![Place {
            device: "M1".to_string(),
            polarity: Polarity::Nmos,
            x: 1500.0,
            y: -250.0,
            instance: String::new(),
        }]
    );
    assert_eq!(
        extracted.units.get("child"),
        Some(&vec![Unit {
            instance: "XM2".to_string(),
            device: "M2".to_string(),
            index: 0,
            cell: "pfet_03v3".to_string(),
        }])
    );
    assert_eq!(extracted.stress_scales.get("child"), Some(&0.0));
    assert_eq!(extracted.schematics.get("child"), Some(&child_schem));
    assert!(extracted.places_for_gradient().is_ok());
}

#[test]
fn extract_fixture_eagerly_rejects_invalid_child_beneath_annotated_parent() {
    let base_fixture = |child_ann: compile::Annotated| compile::Fixture {
        testbench: MessageField::some(Package {
            top: "tb".to_string(),
            modules: vec![
                netlist_module(
                    "tb",
                    module::Kind::TESTBENCH,
                    vec![ground_port("gnd")],
                    vec!["gnd"],
                    vec![],
                    vec![("X1", "parent")],
                ),
                netlist_module(
                    "parent",
                    module::Kind::MANUFACTURABLE,
                    vec![],
                    vec![],
                    vec![],
                    vec![("Y1", "child")],
                ),
                netlist_module(
                    "child",
                    module::Kind::MANUFACTURABLE,
                    vec![],
                    vec![],
                    vec![],
                    vec![],
                ),
            ],
            ..Default::default()
        }),
        annotated: vec![
            compile::Annotated {
                module: "parent".to_string(),
                places: MessageField::some(compile::Places {
                    places: vec![place_proto("M1", "nmos", qty(0.0, "nm"), qty(0.0, "nm"))],
                    ..Default::default()
                }),
                ..Default::default()
            },
            child_ann,
        ],
        ..Default::default()
    };

    // 1. Invalid child polarity beneath parent carrying `places`.
    let bad_polarity = base_fixture(compile::Annotated {
        module: "child".to_string(),
        places: MessageField::some(compile::Places {
            places: vec![place_proto("M2", "cmos", qty(0.0, "nm"), qty(0.0, "nm"))],
            ..Default::default()
        }),
        ..Default::default()
    });
    assert_eq!(
        extract_fixture(&bad_polarity).unwrap_err(),
        "a polarity of 'cmos', neither nmos nor pmos"
    );

    // 2. Invalid child length unit beneath parent carrying `places`.
    let bad_unit = base_fixture(compile::Annotated {
        module: "child".to_string(),
        places: MessageField::some(compile::Places {
            places: vec![place_proto("M2", "pmos", qty(1.0, "V"), qty(0.0, "nm"))],
            ..Default::default()
        }),
        ..Default::default()
    });
    assert_eq!(
        extract_fixture(&bad_unit).unwrap_err(),
        "\"V\" doesn't convert to \"nm\": they are of different dimensions"
    );

    // 3. Invalid child schematic (empty top) beneath parent carrying `places`.
    let bad_schem_empty = base_fixture(compile::Annotated {
        module: "child".to_string(),
        schematic: MessageField::some(Package::default()),
        ..Default::default()
    });
    assert_eq!(
        extract_fixture(&bad_schem_empty).unwrap_err(),
        "annotated schematic for module 'child' has no top module"
    );

    // 4. Invalid child schematic (top missing from modules) beneath parent carrying `places`.
    let bad_schem_missing = base_fixture(compile::Annotated {
        module: "child".to_string(),
        schematic: MessageField::some(Package {
            top: "ghost".to_string(),
            modules: vec![],
            ..Default::default()
        }),
        ..Default::default()
    });
    assert_eq!(
        extract_fixture(&bad_schem_missing).unwrap_err(),
        "annotated schematic for module 'child' has no module 'ghost'"
    );

    // 5. Missing child module referenced by an annotated parent carrying `places`.
    let missing_grandchild = compile::Fixture {
        testbench: MessageField::some(Package {
            top: "tb".to_string(),
            modules: vec![
                netlist_module(
                    "tb",
                    module::Kind::TESTBENCH,
                    vec![ground_port("gnd")],
                    vec!["gnd"],
                    vec![],
                    vec![("X1", "parent")],
                ),
                netlist_module(
                    "parent",
                    module::Kind::MANUFACTURABLE,
                    vec![],
                    vec![],
                    vec![],
                    vec![("Y1", "missing_child")],
                ),
            ],
            ..Default::default()
        }),
        annotated: vec![compile::Annotated {
            module: "parent".to_string(),
            places: MessageField::some(compile::Places::default()),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        extract_fixture(&missing_grandchild).unwrap_err(),
        "the testbench has no module 'missing_child'"
    );

    // 6. Refusal order matches Python `protocol.py:257`: a child whose first
    // instance has an invalid `cmos` place and whose second instance references
    // a missing module validates the child's package closure first, reporting
    // the missing module rather than the first instance's polarity.
    let closure_before_annotations = compile::Fixture {
        testbench: MessageField::some(Package {
            top: "tb".to_string(),
            modules: vec![
                netlist_module(
                    "tb",
                    module::Kind::TESTBENCH,
                    vec![ground_port("gnd")],
                    vec!["gnd"],
                    vec![],
                    vec![("X1", "child")],
                ),
                netlist_module(
                    "child",
                    module::Kind::MANUFACTURABLE,
                    vec![],
                    vec![],
                    vec![],
                    vec![("I1", "bad_place_leaf"), ("I2", "missing")],
                ),
                netlist_module(
                    "bad_place_leaf",
                    module::Kind::MANUFACTURABLE,
                    vec![],
                    vec![],
                    vec![],
                    vec![],
                ),
            ],
            ..Default::default()
        }),
        annotated: vec![compile::Annotated {
            module: "bad_place_leaf".to_string(),
            places: MessageField::some(compile::Places {
                places: vec![place_proto("M1", "cmos", qty(0.0, "nm"), qty(0.0, "nm"))],
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        extract_fixture(&closure_before_annotations).unwrap_err(),
        "the testbench has no module 'missing'"
    );

    // 7. An annotated schematic whose `top` is present but references a missing
    // inner child passes adaptation (matching Python `protocol.py:292`); the
    // missing child is deferred until the schematic is actually read.
    let schem_with_missing_child = Package {
        top: "schem_top".to_string(),
        modules: vec![netlist_module(
            "schem_top",
            module::Kind::MANUFACTURABLE,
            vec![],
            vec!["a"],
            vec![],
            vec![("XINNER", "missing_schem_child")],
        )],
        ..Default::default()
    };
    let deferred_schem_fixture = base_fixture(compile::Annotated {
        module: "child".to_string(),
        schematic: MessageField::some(schem_with_missing_child.clone()),
        ..Default::default()
    });
    let extracted_deferred =
        extract_fixture(&deferred_schem_fixture).expect("deferred schematic child passes adapt");
    assert_eq!(
        extracted_deferred.schematics.get("child"),
        Some(&schem_with_missing_child)
    );
}

#[test]
fn extract_fixture_handles_empty_fixture_order_and_unreachable_modules() {
    assert_eq!(
        extract_fixture(&compile::Fixture::default()).unwrap_err(),
        "a fixture without its testbench"
    );

    // Sibling order preserved; diamond deduplicated; unreachable bad annotation ignored.
    let fixture = compile::Fixture {
        testbench: MessageField::some(Package {
            top: "tb".to_string(),
            modules: vec![
                netlist_module(
                    "tb",
                    module::Kind::TESTBENCH,
                    vec![ground_port("gnd")],
                    vec!["gnd"],
                    vec![],
                    vec![("X2", "b_mod"), ("X1", "a_mod"), ("X3", "b_mod")],
                ),
                netlist_module(
                    "a_mod",
                    module::Kind::MANUFACTURABLE,
                    vec![],
                    vec![],
                    vec![],
                    vec![],
                ),
                netlist_module(
                    "b_mod",
                    module::Kind::MANUFACTURABLE,
                    vec![],
                    vec![],
                    vec![],
                    vec![],
                ),
                netlist_module(
                    "unreachable",
                    module::Kind::MANUFACTURABLE,
                    vec![],
                    vec![],
                    vec![],
                    vec![],
                ),
            ],
            ..Default::default()
        }),
        annotated: vec![
            compile::Annotated {
                module: "a_mod".to_string(),
                places: MessageField::some(compile::Places::default()),
                ..Default::default()
            },
            compile::Annotated {
                module: "b_mod".to_string(),
                places: MessageField::some(compile::Places::default()),
                ..Default::default()
            },
            compile::Annotated {
                module: "unreachable".to_string(),
                places: MessageField::some(compile::Places {
                    places: vec![place_proto("M", "invalid", qty(0.0, "V"), qty(0.0, "V"))],
                    ..Default::default()
                }),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let extracted = extract_fixture(&fixture).expect("valid reachable graph");
    let names: Vec<&str> = extracted.places.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, vec!["b_mod", "a_mod"]);

    // Fixture with no places fails `places_for_gradient`.
    let no_places = compile::Fixture {
        testbench: MessageField::some(Package {
            top: "tb_empty".to_string(),
            modules: vec![netlist_module(
                "tb_empty",
                module::Kind::TESTBENCH,
                vec![ground_port("gnd")],
                vec!["gnd"],
                vec![],
                vec![],
            )],
            ..Default::default()
        }),
        ..Default::default()
    };
    let extracted_empty = extract_fixture(&no_places).unwrap();
    assert_eq!(
        extracted_empty.places_for_gradient().unwrap_err(),
        "tb_empty is simulated under a gradient, but no block in it has the places of its fingers: \
         they come from a block's layout generator, before and after layout"
    );
}

#[test]
fn driven_updates_sources_renames_canonicalizes_and_refuses_invalid() {
    let fixture_proto = compile::Fixture {
        testbench: MessageField::some(Package {
            top: "tb_oldhash".to_string(),
            modules: vec![netlist_module(
                "tb_oldhash",
                module::Kind::TESTBENCH,
                vec![ground_port("gnd")],
                vec!["gnd", "in", "vdd"],
                vec![
                    vsource_device("VIN", "in", "gnd", 0.0),
                    isource_device("IB", "vdd", "gnd", 1e-6),
                    resistor_device("R1", "vdd", "in", 1e3),
                    Device {
                        name: "EMPTY".to_string(),
                        kind: None,
                        ..Default::default()
                    },
                ],
                vec![],
            )],
            ..Default::default()
        }),
        annotated: vec![compile::Annotated {
            module: "tb_oldhash".to_string(),
            places: MessageField::some(compile::Places {
                places: vec![place_proto("M1", "nmos", qty(10.0, "nm"), qty(20.0, "nm"))],
                ..Default::default()
            }),
            units: MessageField::some(compile::Units::default()),
            stress_scale: Some(0.5),
            schematic: MessageField::some(simple_schematic("tb_src")),
            ..Default::default()
        }],
        ..Default::default()
    };
    let base = extract_fixture(&fixture_proto).unwrap();

    // Empty drives returns identical fixture (including schematic on top).
    let unchanged = driven(&base, &[]).unwrap();
    assert_eq!(unchanged, base);

    // Valid drives of voltage + current source.
    let new_v = SourceValue {
        dc: 0.75,
        ac_magnitude: 1.0,
        transient: Some(source_value::Transient::Pulse(Box::new(Pulse {
            initial: 0.0,
            pulsed: 1.8,
            rise_s: 1e-9,
            fall_s: 1e-9,
            width_s: 1e-6,
            period_s: 2e-6,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let new_i = SourceValue {
        dc: 2e-5,
        transient: Some(source_value::Transient::Pwl(Box::new(PiecewiseLinear {
            points: vec![
                piecewise_linear::Point {
                    time_s: 0.0,
                    value: 0.0,
                    ..Default::default()
                },
                piecewise_linear::Point {
                    time_s: 1e-9,
                    value: 2e-5,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let updated = driven(
        &base,
        &[
            Drive {
                source: "VIN".to_string(),
                value: new_v.clone(),
            },
            Drive {
                source: "IB".to_string(),
                value: new_i.clone(),
            },
        ],
    )
    .expect("valid drives");

    assert!(updated.testbench.top.starts_with("tb_"));
    assert_ne!(updated.testbench.top, "tb_oldhash");

    // Verify the driven sources' values (DC, AC, and waveforms) directly against literals.
    let updated_top = updated
        .testbench
        .modules
        .iter()
        .find(|m| m.name == updated.testbench.top)
        .expect("top module");
    let Some(module::Body::Netlist(updated_netlist)) = &updated_top.body else {
        panic!("expected netlist top module");
    };
    let updated_vin = updated_netlist
        .devices
        .iter()
        .find(|d| d.name == "VIN")
        .expect("VIN device");
    match &updated_vin.kind {
        Some(device::Kind::VoltageSource(vs)) => {
            let val = vs.value.as_option().expect("VIN value present");
            assert_eq!(val.dc, 0.75);
            assert_eq!(val.ac_magnitude, 1.0);
            match &val.transient {
                Some(source_value::Transient::Pulse(pulse)) => {
                    assert_eq!(pulse.initial, 0.0);
                    assert_eq!(pulse.pulsed, 1.8);
                    assert_eq!(pulse.rise_s, 1e-9);
                    assert_eq!(pulse.fall_s, 1e-9);
                    assert_eq!(pulse.width_s, 1e-6);
                    assert_eq!(pulse.period_s, 2e-6);
                }
                other => panic!("expected Pulse waveform on VIN, got {other:?}"),
            }
        }
        other => panic!("expected VoltageSource VIN, got {other:?}"),
    }
    let updated_ib = updated_netlist
        .devices
        .iter()
        .find(|d| d.name == "IB")
        .expect("IB device");
    match &updated_ib.kind {
        Some(device::Kind::CurrentSource(is)) => {
            let val = is.value.as_option().expect("IB value present");
            assert_eq!(val.dc, 2e-5);
            match &val.transient {
                Some(source_value::Transient::Pwl(pwl)) => {
                    assert_eq!(pwl.points.len(), 2);
                    assert_eq!((pwl.points[0].time_s, pwl.points[0].value), (0.0, 0.0));
                    assert_eq!((pwl.points[1].time_s, pwl.points[1].value), (1e-9, 2e-5));
                }
                other => panic!("expected Pwl waveform on IB, got {other:?}"),
            }
        }
        other => panic!("expected CurrentSource IB, got {other:?}"),
    }
    let updated_r1 = updated_netlist
        .devices
        .iter()
        .find(|d| d.name == "R1")
        .expect("R1 device");
    match &updated_r1.kind {
        Some(device::Kind::IdealResistor(r)) => assert_eq!(r.ohms, 1e3),
        other => panic!("expected IdealResistor R1, got {other:?}"),
    }

    // Build an independent expected Package from literals and verify exact hash
    // and canonicalized package equality.
    let mut expected_pkg = Package {
        top: "tb_oldhash".to_string(),
        modules: vec![netlist_module(
            "tb_oldhash",
            module::Kind::TESTBENCH,
            vec![ground_port("gnd")],
            vec!["gnd", "in", "vdd"],
            vec![
                Device {
                    name: "VIN".to_string(),
                    kind: Some(device::Kind::VoltageSource(Box::new(VoltageSource {
                        p: "in".to_string(),
                        n: "gnd".to_string(),
                        value: MessageField::some(new_v.clone()),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Device {
                    name: "IB".to_string(),
                    kind: Some(device::Kind::CurrentSource(Box::new(CurrentSource {
                        p: "vdd".to_string(),
                        n: "gnd".to_string(),
                        value: MessageField::some(new_i.clone()),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                resistor_device("R1", "vdd", "in", 1e3),
                Device {
                    name: "EMPTY".to_string(),
                    kind: None,
                    ..Default::default()
                },
            ],
            vec![],
        )],
        ..Default::default()
    };
    let expected_hash = canonical::module_hash(&expected_pkg, "tb_oldhash").unwrap();
    let expected_top = format!("tb_{}", &expected_hash[..12]);
    expected_pkg.modules[0].name = expected_top.clone();
    expected_pkg.top = expected_top.clone();
    let expected_pkg = canonical::canonicalize(&expected_pkg).unwrap();
    assert_eq!(updated.testbench.top, expected_top);
    assert_eq!(updated.testbench, expected_pkg);
    // Top annotations remapped to new top name; top schematic dropped (protocol.py:380-386).
    assert_eq!(updated.places[0].0, updated.testbench.top);
    assert!(updated.units.contains_key(&updated.testbench.top));
    assert_eq!(
        updated.stress_scales.get(&updated.testbench.top),
        Some(&0.5)
    );
    assert!(!updated.schematics.contains_key(&updated.testbench.top));

    // Refusals: duplicate, missing, non-independent, unset device kind.
    assert_eq!(
        driven(
            &base,
            &[
                Drive {
                    source: "VIN".to_string(),
                    value: SourceValue::default(),
                },
                Drive {
                    source: "VIN".to_string(),
                    value: SourceValue::default(),
                },
            ]
        )
        .unwrap_err(),
        "a simulation drives VIN twice"
    );
    assert_eq!(
        driven(
            &base,
            &[Drive {
                source: "VNOPE".to_string(),
                value: SourceValue::default(),
            }]
        )
        .unwrap_err(),
        "a simulation drives VNOPE, which the fixture lacks"
    );
    assert_eq!(
        driven(
            &base,
            &[Drive {
                source: "R1".to_string(),
                value: SourceValue::default(),
            }]
        )
        .unwrap_err(),
        "a simulation drives the fixture's R1, a ideal_resistor, which is no independent source"
    );
    // A switch is no independent source either: its control is a net.
    let mut switched = base.clone();
    let Some(module::Body::Netlist(netlist)) = &mut switched.testbench.modules[0].body else {
        panic!("the testbench has a netlist");
    };
    netlist.devices.push(Device {
        name: "S1".to_string(),
        kind: Some(device::Kind::Switch(Box::new(Switch {
            a: "vdd".to_string(),
            b: "in".to_string(),
            cp: "in".to_string(),
            cn: "gnd".to_string(),
            on: 1e3,
            off: 1e12,
            threshold: 0.5,
            width: 0.1,
            ..Default::default()
        }))),
        ..Default::default()
    });
    assert_eq!(
        driven(
            &switched,
            &[Drive {
                source: "S1".to_string(),
                value: SourceValue::default(),
            }]
        )
        .unwrap_err(),
        "a simulation drives the fixture's S1, a switch, which is no independent source"
    );
    assert_eq!(
        driven(
            &base,
            &[Drive {
                source: "EMPTY".to_string(),
                value: SourceValue::default(),
            }]
        )
        .unwrap_err(),
        "a simulation drives the fixture's EMPTY, a None, which is no independent source"
    );
}

#[test]
fn simulation_of_converts_all_analyses_and_refuses_invalid() {
    let sim_proto = compile::Simulation {
        analyses: vec![
            compile::Analysis {
                kind: Some(compile::analysis::Kind::Op(Box::default())),
                ..Default::default()
            },
            compile::Analysis {
                kind: Some(compile::analysis::Kind::Dc(Box::new(compile::Dc {
                    source: "VIN".to_string(),
                    start: MessageField::some(qty(-100.0, "mV")),
                    stop: MessageField::some(qty(1.0, "V")),
                    step: MessageField::some(qty(1.0, "mV")),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            compile::Analysis {
                kind: Some(compile::analysis::Kind::Ac(Box::new(compile::Ac {
                    start: MessageField::some(qty(1.0, "kHz")),
                    stop: MessageField::some(qty(1.0, "GHz")),
                    points_per_decade: 25,
                    ..Default::default()
                }))),
                ..Default::default()
            },
            compile::Analysis {
                kind: Some(compile::analysis::Kind::Tran(Box::new(compile::Tran {
                    step: MessageField::some(qty(1.0, "ns")),
                    stop: MessageField::some(qty(1.0, "us")),
                    max_step: MessageField::none(),
                    method: EnumValue::Known(compile::tran::Method::TRAPEZOIDAL),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            compile::Analysis {
                kind: Some(compile::analysis::Kind::Tran(Box::new(compile::Tran {
                    step: MessageField::some(qty(2.0, "ns")),
                    stop: MessageField::some(qty(5.0, "us")),
                    max_step: MessageField::some(qty(500.0, "ps")),
                    method: EnumValue::Known(compile::tran::Method::GEAR),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            compile::Analysis {
                kind: Some(compile::analysis::Kind::Noise(Box::new(compile::Noise {
                    output: "out".to_string(),
                    source: "VIN".to_string(),
                    start: MessageField::some(qty(10.0, "Hz")),
                    stop: MessageField::some(qty(100.0, "MHz")),
                    points_per_decade: 15,
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        probes: vec!["X1/mid".to_string()],
        drives: vec![compile::Drive {
            source: "VIN".to_string(),
            value: MessageField::some(SourceValue {
                dc: 0.5,
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };

    let sim = simulation_of(&sim_proto).expect("valid simulation");
    assert_eq!(sim.analyses.len(), 6);
    assert_eq!(sim.analyses[0], Analysis::Op);
    match &sim.analyses[1] {
        Analysis::Dc {
            source,
            start,
            stop,
            step,
        } => {
            assert_eq!(source, "VIN");
            assert!((*start - (-0.1)).abs() < 1e-15);
            assert_eq!(*stop, 1.0);
            assert!((*step - 1e-3).abs() < 1e-18);
        }
        other => panic!("unexpected {other:?}"),
    }
    match &sim.analyses[2] {
        Analysis::Ac {
            start_hz,
            stop_hz,
            points_per_decade,
        } => {
            assert_eq!(*start_hz, 1e3);
            assert_eq!(*stop_hz, 1e9);
            assert_eq!(*points_per_decade, 25);
        }
        other => panic!("unexpected {other:?}"),
    }
    match &sim.analyses[3] {
        Analysis::Tran {
            max_step_s,
            method,
            solver,
            ..
        } => {
            assert_eq!(*max_step_s, None);
            assert_eq!(*method, IntegrationMethod::Trapezoidal);
            // A transient that names no solver solves on the deck's.
            assert_eq!(*solver, MatrixSolver::Klu);
        }
        other => panic!("unexpected {other:?}"),
    }
    match &sim.analyses[4] {
        Analysis::Tran {
            max_step_s, method, ..
        } => {
            assert!((max_step_s.unwrap() - 5e-10).abs() < 1e-24);
            assert_eq!(*method, IntegrationMethod::Gear);
        }
        other => panic!("unexpected {other:?}"),
    }
    assert_eq!(sim.probes, vec!["X1/mid"]);
    assert_eq!(sim.drives.len(), 1);
    assert_eq!(sim.drives[0].source, "VIN");
    assert_eq!(sim.drives[0].value.dc, 0.5);
    assert!(!sim.device_currents);

    // A simulation that saves its devices' currents is the same one, saving
    // them.
    let saving = simulation_of(&compile::Simulation {
        kept: vec![Default::default()],
        ..sim_proto.clone()
    })
    .expect("valid simulation saving currents");
    assert_eq!(
        saving,
        Simulation {
            device_currents: true,
            ..sim.clone()
        }
    );

    // A look's saves stand beside the probes, each once and none of them
    // (proposals/done/looks.md, step 9).
    let saved = simulation_of(&compile::Simulation {
        saves: vec!["X1/tail".to_string(), "X1/x".to_string()],
        ..sim_proto.clone()
    })
    .expect("valid simulation saving a look's nets");
    assert_eq!(saved.probes, sim.probes);
    assert_eq!(saved.saves, ["X1/tail", "X1/x"]);
    assert!(sim.saves.is_empty());
    assert_eq!(
        simulation_of(&compile::Simulation {
            saves: vec!["X1/mid".to_string()],
            ..sim_proto.clone()
        })
        .unwrap_err(),
        "a simulation saves 'X1/mid' of a look's, which its type probes: a look saves only what \
         the type doesn't probe"
    );
    assert_eq!(
        simulation_of(&compile::Simulation {
            saves: vec!["X1/tail".to_string(), "X1/tail".to_string()],
            ..sim_proto.clone()
        })
        .unwrap_err(),
        "a simulation saves 'X1/tail' of a look's twice"
    );

    // Its readings, each once, of no probe's or look's save's path
    // (proposals/done/names_and_terminals.md, step 5).
    let read = simulation_of(&compile::Simulation {
        readings: vec!["X1/M1.g".to_string(), "X1/X2.out".to_string()],
        ..sim_proto.clone()
    })
    .expect("valid simulation reading voltages");
    assert_eq!(read.readings, ["X1/M1.g", "X1/X2.out"]);
    assert_eq!(read.probes, sim.probes);
    assert!(sim.readings.is_empty());
    assert_eq!(
        simulation_of(&compile::Simulation {
            readings: vec!["X1/mid".to_string()],
            ..sim_proto.clone()
        })
        .unwrap_err(),
        "a simulation reads the voltage at 'X1/mid' and saves a net of that path too: one path \
         names one place"
    );
    assert_eq!(
        simulation_of(&compile::Simulation {
            readings: vec!["X1/M1.g".to_string(), "X1/M1.g".to_string()],
            ..sim_proto.clone()
        })
        .unwrap_err(),
        "a simulation reads the voltage at 'X1/M1.g' twice"
    );

    // Top-level unsaved_nets round-trip and refuse empty, duplicate, or broken.
    let unsaved = simulation_of(&compile::Simulation {
        unsaved_nets: vec!["metered0_d".to_string(), "metered0_s".to_string()],
        ..sim_proto.clone()
    })
    .expect("valid unsaved_nets");
    assert_eq!(unsaved.unsaved_nets, ["metered0_d", "metered0_s"]);
    assert!(sim.unsaved_nets.is_empty());
    assert_eq!(
        simulation_of(&compile::Simulation {
            unsaved_nets: vec![String::new()],
            ..sim_proto.clone()
        })
        .unwrap_err(),
        "a simulation's unsaved_nets names an empty net"
    );
    assert_eq!(
        simulation_of(&compile::Simulation {
            unsaved_nets: vec!["n1".to_string(), "n1".to_string()],
            ..sim_proto.clone()
        })
        .unwrap_err(),
        "a simulation omits net 'n1' from its saves twice"
    );
    assert_eq!(
        simulation_of(&compile::Simulation {
            analyses: vec![compile::Analysis {
                kind: Some(compile::analysis::Kind::Ac(Box::new(compile::Ac {
                    start: MessageField::some(qty(1.0, "Hz")),
                    stop: MessageField::some(qty(1e6, "Hz")),
                    points_per_decade: 10,
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            broken: vec!["DUT/M1.g".to_string()],
            unsaved_nets: vec!["n1".to_string()],
            ..Default::default()
        })
        .unwrap_err(),
        "a simulation that breaks a loop at 'DUT/M1.g' omits no net from its saves"
    );

    // Refusals.
    assert_eq!(
        simulation_of(&compile::Simulation::default()).unwrap_err(),
        "a simulation needs at least one analysis"
    );
    assert_eq!(
        simulation_of(&compile::Simulation {
            analyses: vec![compile::Analysis::default()],
            ..Default::default()
        })
        .unwrap_err(),
        "an analysis with no kind"
    );
    assert_eq!(
        simulation_of(&compile::Simulation {
            analyses: vec![compile::Analysis {
                kind: Some(compile::analysis::Kind::Dc(Box::new(compile::Dc {
                    source: "VIN".to_string(),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        })
        .unwrap_err(),
        "a DC sweep's start is unset"
    );
    assert_eq!(
        simulation_of(&compile::Simulation {
            analyses: vec![compile::Analysis {
                kind: Some(compile::analysis::Kind::Tran(Box::new(compile::Tran {
                    step: MessageField::some(qty(1e-9, "s")),
                    stop: MessageField::some(qty(1e-6, "s")),
                    method: EnumValue::Known(compile::tran::Method::METHOD_UNSPECIFIED),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        })
        .unwrap_err(),
        "a transient's method 0 is unspecified or unknown"
    );
    assert_eq!(
        simulation_of(&compile::Simulation {
            analyses: vec![compile::Analysis {
                kind: Some(compile::analysis::Kind::Tran(Box::new(compile::Tran {
                    step: MessageField::some(qty(1e-9, "s")),
                    stop: MessageField::some(qty(1e-6, "s")),
                    method: EnumValue::Unknown(99),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        })
        .unwrap_err(),
        "a transient's method 99 is unspecified or unknown"
    );

    // A transient's solver: SPARSE where it names it, the deck's where it
    // names none; refused of a value that the compiler doesn't know.
    let on = |solver: EnumValue<compile::tran::Solver>| {
        simulation_of(&compile::Simulation {
            analyses: vec![compile::Analysis {
                kind: Some(compile::analysis::Kind::Tran(Box::new(compile::Tran {
                    step: MessageField::some(qty(1e-9, "s")),
                    stop: MessageField::some(qty(1e-6, "s")),
                    method: EnumValue::Known(compile::tran::Method::TRAPEZOIDAL),
                    solver,
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        })
    };
    for (named, expected) in [
        (compile::tran::Solver::SOLVER_UNSPECIFIED, MatrixSolver::Klu),
        (compile::tran::Solver::SPARSE, MatrixSolver::Sparse),
    ] {
        match &on(EnumValue::Known(named)).expect("a transient").analyses[0] {
            Analysis::Tran { solver, .. } => assert_eq!(*solver, expected),
            other => panic!("unexpected {other:?}"),
        }
    }
    assert_eq!(
        on(EnumValue::Unknown(99)).unwrap_err(),
        "a transient's solver 99 is unknown"
    );

    // A transient read from a later time: read with it; refused from
    // outside its span.
    let read_from = |from: f64| {
        simulation_of(&compile::Simulation {
            analyses: vec![compile::Analysis {
                kind: Some(compile::analysis::Kind::Tran(Box::new(compile::Tran {
                    step: MessageField::some(qty(1e-9, "s")),
                    stop: MessageField::some(qty(1e-6, "s")),
                    method: EnumValue::Known(compile::tran::Method::TRAPEZOIDAL),
                    read_from: MessageField::some(qty(from, "s")),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        })
    };
    for from in [0.0, 5e-7] {
        match &read_from(from)
            .expect("a transient read from a time")
            .analyses[0]
        {
            Analysis::Tran {
                max_step_s,
                read_from_s,
                ..
            } => {
                assert_eq!(*max_step_s, None);
                assert_eq!(*read_from_s, Some(from));
            }
            other => panic!("unexpected {other:?}"),
        }
    }
    for from in [-1e-9, 1e-6, 2e-6] {
        assert_eq!(
            read_from(from).unwrap_err(),
            format!(
                "a transient is read from a time at or above 0 and below its stop, 1e-06 s, \
                 not {} s",
                ledare_literals::float(from),
            ),
            "{from}"
        );
    }

    // Noise validation edge cases.
    let bad_noise = |output: &str, source: &str, start: f64, stop: f64, ppd: u32| {
        simulation_of(&compile::Simulation {
            analyses: vec![compile::Analysis {
                kind: Some(compile::analysis::Kind::Noise(Box::new(compile::Noise {
                    output: output.to_string(),
                    source: source.to_string(),
                    start: MessageField::some(qty(start, "Hz")),
                    stop: MessageField::some(qty(stop, "Hz")),
                    points_per_decade: ppd,
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        })
        .unwrap_err()
    };
    assert_eq!(
        bad_noise("1bad", "VIN", 1.0, 10.0, 10),
        "invalid noise output net name '1bad'"
    );
    assert_eq!(
        bad_noise("out", "V.IN", 1.0, 10.0, 10),
        "invalid noise source name 'V.IN'"
    );
    assert_eq!(
        bad_noise("out", "VIN", 0.0, 10.0, 10),
        "noise start_hz must be a positive finite real number between 1e-100 and 1e+100 Hz"
    );
    assert_eq!(
        bad_noise("out", "VIN", NOISE_MIN_HZ / 10.0, 10.0, 10),
        "noise start_hz must be a positive finite real number between 1e-100 and 1e+100 Hz"
    );
    assert_eq!(
        bad_noise("out", "VIN", 1.0, NOISE_MAX_HZ * 10.0, 10),
        "noise stop_hz must be a positive finite real number between 1e-100 and 1e+100 Hz"
    );
    assert_eq!(
        bad_noise("out", "VIN", f64::NAN, 10.0, 10),
        "noise start_hz must be a positive finite real number between 1e-100 and 1e+100 Hz"
    );
    assert_eq!(
        bad_noise("out", "VIN", 100.0, 100.0, 10),
        "noise stop_hz (100.0) must exceed start_hz (100.0) by at least a relative span of 1e-12"
    );
    assert_eq!(
        bad_noise("out", "VIN", 1.0, 10.0, 0),
        "noise points_per_decade must be between 1 and 2147483647"
    );
    assert_eq!(
        bad_noise("out", "VIN", 1.0, 10.0, u32::MAX),
        "noise points_per_decade must be between 1 and 2147483647"
    );
    // Gradient struct sanity check imported cleanly.
    assert!(Gradient::new(Parameter::Threshold, Polarity::Nmos, 1.0, 0.0, 1.0).is_ok());
}

#[test]
fn driven_top_schematic_drop_uncovers_child_schematic() {
    let top_schem = simple_schematic("top_src");
    let child_schem = simple_schematic("child_src");
    let fixture_proto = compile::Fixture {
        testbench: MessageField::some(Package {
            top: "tb_old".to_string(),
            modules: vec![
                netlist_module(
                    "tb_old",
                    module::Kind::TESTBENCH,
                    vec![ground_port("gnd")],
                    vec!["gnd", "in"],
                    vec![vsource_device("VIN", "in", "gnd", 0.0)],
                    vec![("X1", "child")],
                ),
                netlist_module(
                    "child",
                    module::Kind::MANUFACTURABLE,
                    vec![],
                    vec!["a"],
                    vec![],
                    vec![],
                ),
            ],
            ..Default::default()
        }),
        annotated: vec![
            compile::Annotated {
                module: "tb_old".to_string(),
                schematic: MessageField::some(top_schem.clone()),
                ..Default::default()
            },
            compile::Annotated {
                module: "child".to_string(),
                schematic: MessageField::some(child_schem.clone()),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let extracted = extract_fixture(&fixture_proto).unwrap();
    assert_eq!(extracted.schematics.len(), 1);
    assert_eq!(extracted.schematics.get("tb_old"), Some(&top_schem));

    let updated = driven(
        &extracted,
        &[Drive {
            source: "VIN".to_string(),
            value: SourceValue {
                dc: 1.0,
                ..Default::default()
            },
        }],
    )
    .unwrap();
    assert_eq!(updated.schematics.len(), 1);
    assert_eq!(updated.schematics.get("child"), Some(&child_schem));
}

/// A DC sweep's source is one that the deck names as it sweeps it
/// (`deck_words::swept`, `is_swept`): a device of the top module's, `VIN`,
/// or the flat name of a source inside instances without its letter, as
/// ngspice names it there, `.xdut.vvin`, in any case; the compiler refuses
/// any other,
/// naming it, so that it writes no sweep that the kernel doesn't run.
#[test]
fn a_dc_sweeps_source_is_a_top_devices_or_one_inside_instances_by_its_flat_name() {
    let dc = |source: &str| compile::Analysis {
        kind: Some(compile::analysis::Kind::Dc(Box::new(compile::Dc {
            source: source.to_string(),
            start: MessageField::some(qty(0.0, "V")),
            stop: MessageField::some(qty(1.0, "V")),
            step: MessageField::some(qty(0.5, "V")),
            ..Default::default()
        }))),
        ..Default::default()
    };
    // In any case, as ngspice folds a name's case.
    for source in [
        "VIN",
        "_in",
        ".xdut.vvin",
        ".xdut.xcore.vvin",
        ".XDUT.VVIN",
        ".xDut.xCore.vVin",
    ] {
        assert!(
            matches!(analysis_of(&dc(source)), Ok(Analysis::Dc { .. })),
            "{source:?}"
        );
    }
    for source in [
        "",
        "VIN extra",
        "VIN;",
        "VIN\n",
        "1VIN",
        ".xdut",
        ".xdut.rr1",
        ".dut.vvin",
        ".DUT.VVIN",
        ".XDUT.RR1",
        // A trailing space, which no name of the circuit's holds, and the
        // Kelvin sign, which Unicode folds to `k` and ngspice doesn't.
        "ViN ",
        ".xDu\u{212A}.VvIn",
    ] {
        assert_eq!(
            analysis_of(&dc(source)).unwrap_err(),
            format!(
                "invalid DC sweep source name {}: a sweep's source is a voltage source of the \
                 top module by its device's name, of the circuit's names (VIN), or one inside \
                 instances by ngspice's flat name of it without its letter (.xdut.vvin)",
                ledare_literals::quoted(source)
            ),
            "{source:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// A break (`broken`) and its simulation (`simulation_of`).
// ---------------------------------------------------------------------------

pub(crate) fn mosfet_device(name: &str, d: &str, g: &str, s: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(
            circuit_rust_proto::ledare::Mosfet {
                d: d.to_string(),
                g: g.to_string(),
                s: s.to_string(),
                b: "vss".to_string(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

/// A module of a netlist of `ports`, `nets`, `devices` and `instances`, of
/// unset kind.
pub(crate) fn module_with(
    name: &str,
    ports: Vec<Port>,
    nets: Vec<String>,
    devices: Vec<Device>,
) -> Module {
    Module {
        name: name.to_string(),
        ports,
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets,
            devices,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

pub(crate) fn plain_port(name: &str) -> Port {
    Port {
        name: name.to_string(),
        ..Default::default()
    }
}

pub(crate) fn instance_of(name: &str, module: &str, connections: &[(&str, &str)]) -> Instance {
    Instance {
        name: name.to_string(),
        module: module.to_string(),
        connections: connections
            .iter()
            .map(|(port, net)| circuit_rust_proto::ledare::Connection {
                port: (*port).to_string(),
                net: (*net).to_string(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// A testbench of a block, `amp_0123456789ab`, whose M1 has its gate on its
/// port `inp` and its drain on its own net `mid`, and whose child `X1`,
/// of `stage_0123456789ab`, has M3 with its gate on `mid`; a second
/// instance of the child, `X2`, which a break of `X1` leaves as it is; the
/// block's places; and VIN driving `inp` at 1 V AC beside a supply.
pub(crate) fn amplifier_bench() -> compile::Fixture {
    let mut stage = module_with(
        "stage_0123456789ab",
        vec![plain_port("a"), plain_port("vss")],
        vec!["a".into(), "out".into(), "vss".into()],
        vec![mosfet_device("M3", "out", "a", "vss")],
    );
    stage.kind = EnumValue::from(module::Kind::MANUFACTURABLE);
    let mut amp = module_with(
        "amp_0123456789ab",
        ["inp", "out", "vdd", "vss"].map(plain_port).to_vec(),
        ["inp", "mid", "out", "vdd", "vss"]
            .map(String::from)
            .to_vec(),
        vec![mosfet_device("M1", "mid", "inp", "vss")],
    );
    amp.kind = EnumValue::from(module::Kind::MANUFACTURABLE);
    let Some(module::Body::Netlist(netlist)) = &mut amp.body else {
        unreachable!("a netlist");
    };
    netlist.instances = vec![
        instance_of("X1", "stage_0123456789ab", &[("a", "mid"), ("vss", "vss")]),
        instance_of("X2", "stage_0123456789ab", &[("a", "mid"), ("vss", "vss")]),
    ];
    let mut vin = vsource_device("VIN", "inp", "vss", 0.9);
    let Some(device::Kind::VoltageSource(source)) = &mut vin.kind else {
        unreachable!("a voltage source");
    };
    source.value.get_or_insert_default().ac_magnitude = 1.0;
    let mut bench = module_with(
        "bench_0123456789ab",
        vec![ground_port("vss")],
        ["inp", "out", "vdd", "vss"].map(String::from).to_vec(),
        vec![
            vin,
            vsource_device("VDD", "vdd", "vss", 1.8),
            isource_device("IB", "vdd", "out", 1e-6),
        ],
    );
    bench.kind = EnumValue::from(module::Kind::TESTBENCH);
    let Some(module::Body::Netlist(netlist)) = &mut bench.body else {
        unreachable!("a netlist");
    };
    netlist.instances = vec![instance_of(
        "DUT",
        "amp_0123456789ab",
        &[
            ("inp", "inp"),
            ("out", "out"),
            ("vdd", "vdd"),
            ("vss", "vss"),
        ],
    )];
    compile::Fixture {
        testbench: MessageField::some(Package {
            modules: vec![amp, bench, stage],
            top: "bench_0123456789ab".to_string(),
            ..Default::default()
        }),
        annotated: vec![compile::Annotated {
            module: "amp_0123456789ab".to_string(),
            places: MessageField::some(compile::Places {
                places: vec![place_proto("M1", "nmos", qty(0.0, "m"), qty(0.0, "m"))],
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    }
}

pub(crate) fn module_of<'a>(package: &'a Package, name: &str) -> &'a Module {
    package
        .modules
        .iter()
        .find(|module| module.name == name)
        .unwrap_or_else(|| panic!("no module {name}"))
}

pub(crate) fn netlist_of(module: &Module) -> &Netlist {
    let Some(module::Body::Netlist(netlist)) = &module.body else {
        panic!("{} has no netlist", module.name);
    };
    netlist
}

pub(crate) fn device_of<'a>(module: &'a Module, name: &str) -> &'a Device {
    netlist_of(module)
        .devices
        .iter()
        .find(|device| device.name == name)
        .unwrap_or_else(|| panic!("{} has no device {name}", module.name))
}

pub(crate) fn instance_in<'a>(module: &'a Module, name: &str) -> &'a Instance {
    netlist_of(module)
        .instances
        .iter()
        .find(|instance| instance.name == name)
        .unwrap_or_else(|| panic!("{} has no instance {name}", module.name))
}

pub(crate) fn connection(instance: &Instance, port: &str) -> String {
    instance
        .connections
        .iter()
        .find(|connection| connection.port == port)
        .map(|connection| connection.net.clone())
        .unwrap_or_else(|| panic!("{} has no connection of {port}", instance.name))
}

#[test]
fn a_break_at_a_gate_on_a_port_moves_the_terminal_and_probes_the_ports_net() {
    let fixture = extract_fixture(&amplifier_bench()).expect("the fixture");
    let (found, probe) = crate::adapt::broken(&fixture, "DUT/M1.g").expect("broken");
    let package = &found.testbench;
    // The testbench, named by its content, holds the probe between the new
    // node and `inp`, M1's gate's net, a port of the block, whose instance's
    // connection serves.
    assert!(package.top.starts_with("bench_") && package.top != "bench_0123456789ab");
    assert_eq!(probe.net, "inp");
    assert_eq!(probe.node, "M1_g");
    assert_eq!(probe.added, vec!["M1_g".to_string()]);
    assert_eq!(
        (probe.series.as_str(), probe.shunt.as_str()),
        ("broken_series", "broken_shunt")
    );
    let top = module_of(package, &package.top);
    let Some(device::Kind::VoltageSource(series)) = &device_of(top, "broken_series").kind else {
        panic!("a voltage source");
    };
    assert_eq!((series.p.as_str(), series.n.as_str()), ("M1_g", "inp"));
    let value = series.value.as_option().expect("its value");
    assert_eq!((value.dc, value.ac_magnitude), (0.0, 1.0));
    let Some(device::Kind::CurrentSource(shunt)) = &device_of(top, "broken_shunt").kind else {
        panic!("a current source");
    };
    assert_eq!((shunt.p.as_str(), shunt.n.as_str()), ("vss", "M1_g"));
    let shunt_value = shunt.value.as_option().expect("its value");
    assert_eq!((shunt_value.dc, shunt_value.ac_magnitude), (0.0, 0.0));
    // Every other source keeps its DC value, its AC value 0.
    let Some(device::Kind::VoltageSource(vin)) = &device_of(top, "VIN").kind else {
        panic!("a voltage source");
    };
    let vin = vin.value.as_option().expect("its value");
    assert_eq!((vin.dc, vin.ac_magnitude), (0.9, 0.0));
    // The block is a copy, named by its content, its new port the node,
    // its gate moved; the original is gone, its places moved to the copy.
    let dut = instance_in(top, "DUT");
    assert!(dut.module.starts_with("amp_") && dut.module != "amp_0123456789ab");
    assert_eq!(connection(dut, "M1_g"), "M1_g");
    assert!(!package.modules.iter().any(|m| m.name == "amp_0123456789ab"));
    let amp = module_of(package, &dut.module);
    assert_eq!(
        amp.ports
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["inp", "out", "vdd", "vss", "M1_g"]
    );
    let Some(device::Kind::Mosfet(m1)) = &device_of(amp, "M1").kind else {
        panic!("a MOSFET");
    };
    assert_eq!((m1.g.as_str(), m1.d.as_str()), ("M1_g", "mid"));
    assert_eq!(
        found
            .places
            .iter()
            .map(|(m, _)| m.as_str())
            .collect::<Vec<_>>(),
        [dut.module.as_str()]
    );
}

#[test]
fn a_break_inside_a_child_copies_each_module_of_its_path_alone() {
    let fixture = extract_fixture(&amplifier_bench()).expect("the fixture");
    let (found, probe) = crate::adapt::broken(&fixture, "DUT/X1/M3.g").expect("broken");
    let package = &found.testbench;
    let top = module_of(package, &package.top);
    let dut = instance_in(top, "DUT");
    let amp = module_of(package, &dut.module);
    // X1's module is a copy whose node and net, `mid`, not a port of the
    // block, become ports up the path: the block's net `mid` reaches the
    // testbench through new ports, `X2` keeps the original child.
    let x1 = instance_in(amp, "X1");
    let x2 = instance_in(amp, "X2");
    assert_eq!(x2.module, "stage_0123456789ab");
    assert!(x1.module.starts_with("stage_") && x1.module != x2.module);
    let stage = module_of(package, &x1.module);
    let Some(device::Kind::Mosfet(m3)) = &device_of(stage, "M3").kind else {
        panic!("a MOSFET");
    };
    assert_eq!(m3.g, "M3_g");
    // `a` is a port of the child already, so X1's connection serves.
    assert_eq!(connection(x1, "M3_g"), "M3_g");
    assert_eq!(connection(x1, "a"), "mid");
    assert!(amp.ports.iter().any(|p| p.name == "M3_g"));
    assert!(amp.ports.iter().any(|p| p.name == "mid"));
    assert_eq!(connection(dut, "M3_g"), "M3_g");
    assert_eq!(connection(dut, "mid"), "mid");
    assert_eq!((probe.node.as_str(), probe.net.as_str()), ("M3_g", "mid"));
    assert_eq!(probe.added, vec!["M3_g".to_string(), "mid".to_string()]);
    assert!(netlist_of(top).nets.contains(&"mid".to_string()));
}

#[test]
fn a_break_refuses_what_it_cant_break() {
    let fixture = extract_fixture(&amplifier_bench()).expect("the fixture");
    for (path, expected) in [
        ("DUT/M9.g", "amp_0123456789ab has no device 'M9'"),
        (
            "DUT/M1.b",
            "'b', a body, isn't a terminal at which a loop breaks",
        ),
        (
            "DUT/X1.g",
            "'X1' is an instance of amp_0123456789ab, not a device",
        ),
        ("VIN.p", "isn't inside an instance of the testbench"),
    ] {
        let refused = crate::adapt::broken(&fixture, path).expect_err(path);
        assert!(refused.contains(expected), "{path}: {refused}");
    }
}

/// An X card of the cell `nfet` on `nets`, drain, gate, source and body.
pub(crate) fn finger_card(name: &str, nets: [&str; 4]) -> Card {
    Card {
        name: name.to_string(),
        element: Some(card::Element::Device(Box::new(CardDevice {
            cell: "nfet".to_string(),
            nets: nets.map(String::from).to_vec(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

pub(crate) fn resistor_card(name: &str, a: &str, b: &str) -> Card {
    Card {
        name: name.to_string(),
        element: Some(card::Element::Resistor(Box::new(Ideal {
            nets: vec![a.to_string(), b.to_string()],
            value: "10".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The amplifier's bench with its block extracted from a layout, a module
/// of cards of its ports, its schematic's annotated: M1's fingers X1 and X2,
/// whose gates R1 and R2 strap to `inp.n1` and R3 joins to `inp`, X2's drain
/// and source swapped; X1's M3 a finger X3, its gate on `mid.t3`, and X2's
/// X4, its gate on `mid`; and the places that name them, where `placed`.
pub(crate) fn extracted_bench(placed: bool) -> compile::Fixture {
    let mut extracted = amplifier_bench();
    let package = extracted.testbench.as_option_mut().expect("a testbench");
    let schematic = Package {
        modules: package
            .modules
            .iter()
            .filter(|m| m.name != "bench_0123456789ab")
            .cloned()
            .collect(),
        top: "amp_0123456789ab".to_string(),
        ..Default::default()
    };
    let amp = package
        .modules
        .iter_mut()
        .find(|m| m.name == "amp_0123456789ab")
        .expect("the block");
    amp.body = Some(module::Body::Cards(Box::new(Cards {
        cards: vec![
            finger_card("X1", ["mid.t1", "inp.t1", "vss", "vss"]),
            finger_card("X2", ["vss", "inp.t2", "mid.t2", "vss"]),
            finger_card("X3", ["XX1.out", "mid.t3", "vss", "vss"]),
            finger_card("X4", ["XX2.out", "mid", "vss", "vss"]),
            resistor_card("R1", "inp.t1", "inp.n1"),
            resistor_card("R2", "inp.t2", "inp.n1"),
            resistor_card("R3", "inp.n1", "inp"),
            resistor_card("R4", "mid.t1", "mid"),
            resistor_card("R5", "mid.t2", "mid"),
            resistor_card("R6", "mid.t3", "mid"),
        ],
        ..Default::default()
    })));
    let annotated = &mut extracted.annotated[0];
    annotated.schematic = MessageField::some(schematic);
    annotated.places = if placed {
        MessageField::some(compile::Places {
            places: [("X1", "M1"), ("X2", "M1"), ("X3", "X1/M3"), ("X4", "X2/M3")]
                .map(|(instance, device)| compile::Place {
                    instance: instance.to_string(),
                    ..place_proto(device, "nmos", qty(0.0, "m"), qty(0.0, "m"))
                })
                .to_vec(),
            ..Default::default()
        })
    } else {
        MessageField::none()
    };
    extracted
}

/// The nets of the card `name` of `module`, a module of cards.
pub(crate) fn card_nets(module: &Module, name: &str) -> Vec<String> {
    let Some(module::Body::Cards(cards)) = &module.body else {
        panic!("{} has no cards", module.name);
    };
    let found = cards
        .cards
        .iter()
        .find(|found| found.name == name)
        .unwrap_or_else(|| panic!("{} has no card {name}", module.name));
    match &found.element {
        Some(card::Element::Device(device)) => device.nets.clone(),
        Some(card::Element::Resistor(ideal) | card::Element::Capacitor(ideal)) => {
            ideal.nets.clone()
        }
        None => Vec::new(),
    }
}

#[test]
fn a_break_after_layout_splits_the_net_at_its_cut() {
    let fixture = extract_fixture(&extracted_bench(true)).expect("the fixture");
    let (found, probe) = crate::adapt::broken(&fixture, "DUT/M1.g").expect("broken");
    let package = &found.testbench;
    // The cut nearest M1's gates is inp.n1, where their strap meets the
    // net: R1's and R2's ends there move onto the break's node, inp.n1 the
    // net's side, a port of the block's copy that the testbench joins.
    assert_eq!(
        (probe.node.as_str(), probe.net.as_str()),
        ("M1_g", "inp.n1")
    );
    assert_eq!(probe.added, ["M1_g", "inp.n1"]);
    let top = module_of(package, &package.top);
    let dut = instance_in(top, "DUT");
    assert!(dut.module.starts_with("amp_") && dut.module != "amp_0123456789ab");
    assert_eq!(connection(dut, "M1_g"), "M1_g");
    assert_eq!(connection(dut, "inp.n1"), "inp.n1");
    let Some(device::Kind::VoltageSource(series)) = &device_of(top, "broken_series").kind else {
        panic!("a voltage source");
    };
    assert_eq!((series.p.as_str(), series.n.as_str()), ("M1_g", "inp.n1"));
    let amp = module_of(package, &dut.module);
    assert_eq!(
        amp.ports
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["inp", "out", "vdd", "vss", "M1_g", "inp.n1"]
    );
    assert_eq!(card_nets(amp, "R1"), ["inp.t1", "M1_g"]);
    assert_eq!(card_nets(amp, "R2"), ["inp.t2", "M1_g"]);
    // Every finger and every other card as the extraction wrote it.
    assert_eq!(card_nets(amp, "X1"), ["mid.t1", "inp.t1", "vss", "vss"]);
    assert_eq!(card_nets(amp, "R3"), ["inp.n1", "inp"]);
    // The block's places and schematic move to its copy.
    assert_eq!(
        found
            .places
            .iter()
            .map(|(m, _)| m.as_str())
            .collect::<Vec<_>>(),
        [dut.module.as_str()]
    );
    assert!(found.schematics.contains_key(&dut.module));

    // A device of a child in the schematic is a finger of its flat path's,
    // X1/M3, alone on its node: the cut splits that node, its gate moving.
    let (found, probe) = crate::adapt::broken(&fixture, "DUT/X1/M3.g").expect("broken");
    let package = &found.testbench;
    let top = module_of(package, &package.top);
    let amp = module_of(package, &instance_in(top, "DUT").module);
    assert_eq!(
        (probe.node.as_str(), probe.net.as_str()),
        ("M3_g", "mid.t3")
    );
    assert_eq!(card_nets(amp, "X3"), ["XX1.out", "M3_g", "vss", "vss"]);
    assert_eq!(card_nets(amp, "R6"), ["mid.t3", "mid"]);

    // X2's drain is its source's place, which the extraction swapped; the
    // cut of M1's drains is mid, which X4's gate holds.
    let (found, probe) = crate::adapt::broken(&fixture, "DUT/M1.d").expect("broken");
    let package = &found.testbench;
    let top = module_of(package, &package.top);
    let amp = module_of(package, &instance_in(top, "DUT").module);
    assert_eq!((probe.node.as_str(), probe.net.as_str()), ("M1_d", "mid"));
    assert_eq!(card_nets(amp, "R4"), ["mid.t1", "M1_d"]);
    assert_eq!(card_nets(amp, "R5"), ["mid.t2", "M1_d"]);
    assert_eq!(card_nets(amp, "X4"), ["XX2.out", "mid", "vss", "vss"]);
}

#[test]
fn a_break_after_layout_refuses_without_its_fingers_places() {
    let fixture = extract_fixture(&extracted_bench(false)).expect("the fixture");
    assert_eq!(
        crate::adapt::broken(&fixture, "DUT/M1.g"),
        Err(
            "terminal 'DUT/M1.g': amp_0123456789ab, a block extracted from its layout, carries \
             no places of its fingers (`Annotated.places`), by which a break after layout finds \
             the cards that are M1's fingers"
                .to_string()
        )
    );
    // A passive's terminal, by the schematic's device, as before layout.
    let fixture = extract_fixture(&extracted_bench(true)).expect("the fixture");
    let refused = crate::adapt::broken(&fixture, "DUT/M1.b").expect_err("a body");
    assert!(refused.contains("'b', a body,"), "{refused}");
}

/// The amplifier's bench with a source in its child's module, as a nested
/// testbench may hold one: `VAC` from `a` to `vss`, 0.25 V at DC and, where
/// `ac`, 1 V AC at 30°.
fn nested_source(ac: bool) -> compile::Fixture {
    let mut nested = amplifier_bench();
    let package = nested.testbench.as_option_mut().expect("a testbench");
    let stage = package
        .modules
        .iter_mut()
        .find(|m| m.name == "stage_0123456789ab")
        .expect("the child");
    let Some(module::Body::Netlist(netlist)) = &mut stage.body else {
        unreachable!("a netlist");
    };
    let mut inner = vsource_device("VAC", "a", "vss", 0.25);
    let Some(device::Kind::VoltageSource(source)) = &mut inner.kind else {
        unreachable!("a voltage source");
    };
    if ac {
        let value = source.value.get_or_insert_default();
        value.ac_magnitude = 1.0;
        value.ac_phase_degrees = 30.0;
    }
    netlist.devices.push(inner);
    nested
}

#[test]
fn a_break_zeroes_the_ac_of_a_source_below_the_testbench_in_its_copy() {
    // VAC's AC value is 0 in the break's copy, its DC value as it was, in a
    // copy of its module named by its content, which X1 and X2 both place;
    // the fixture breaks as it would with VAC's AC zeroed by hand.
    let given = extract_fixture(&nested_source(true)).expect("the fixture");
    let (found, _) = crate::adapt::broken(&given, "DUT/M1.g").expect("broken");
    let package = &found.testbench;
    let top = module_of(package, &package.top);
    let amp = module_of(package, &instance_in(top, "DUT").module);
    let (x1, x2) = (instance_in(amp, "X1"), instance_in(amp, "X2"));
    assert_eq!(x1.module, x2.module);
    assert!(x1.module.starts_with("stage_") && x1.module != "stage_0123456789ab");
    let Some(device::Kind::VoltageSource(vac)) =
        &device_of(module_of(package, &x1.module), "VAC").kind
    else {
        panic!("a voltage source");
    };
    let value = vac.value.as_option().expect("its value");
    assert_eq!(
        (value.dc, value.ac_magnitude, value.ac_phase_degrees),
        (0.25, 0.0, 0.0)
    );
    assert_eq!((vac.p.as_str(), vac.n.as_str()), ("a", "vss"));
    // The fixture as given is as it was.
    let Some(module::Body::Netlist(netlist)) =
        &module_of(&given.testbench, "stage_0123456789ab").body
    else {
        panic!("a netlist");
    };
    let Some(device::Kind::VoltageSource(given_vac)) = &netlist.devices[1].kind else {
        panic!("VAC");
    };
    assert_eq!(
        given_vac.value.as_option().expect("a value").ac_magnitude,
        1.0
    );
    // It breaks as the fixture with VAC's AC zeroed by hand does, each
    // module of the same content, of its own name: a module that the break
    // quiets is named by its content anew, where one edited by hand keeps
    // the name that it had.
    let zeroed = extract_fixture(&nested_source(false)).expect("the fixture");
    for path in ["DUT/M1.g", "DUT/X1/M3.g"] {
        let (quieted, quieted_probe) = crate::adapt::broken(&given, path).expect("broken");
        let (by_hand, by_hand_probe) = crate::adapt::broken(&zeroed, path).expect("broken");
        assert_eq!(quieted_probe, by_hand_probe, "{path}");
        assert_eq!(
            unnamed(&quieted.testbench),
            unnamed(&by_hand.testbench),
            "{path}"
        );
        assert_eq!(quieted.places.len(), by_hand.places.len(), "{path}");
    }
    assert_eq!(found.places.len(), 1);
}

/// `package`'s modules, each without its name, nor the names of the
/// modules that its instances place, in the order of the top's walk,
/// each module once: what they hold, whatever they are named.
fn unnamed(package: &Package) -> Vec<Module> {
    let mut order: Vec<String> = Vec::new();
    fn visit(package: &Package, name: &str, order: &mut Vec<String>) {
        if order.iter().any(|found| found == name) {
            return;
        }
        order.push(name.to_string());
        if let Some(module::Body::Netlist(netlist)) = &module_of(package, name).body {
            for instance in &netlist.instances {
                visit(package, &instance.module, order);
            }
        }
    }
    visit(package, &package.top, &mut order);
    order
        .iter()
        .map(|name| {
            let mut module = module_of(package, name).clone();
            module.name.clear();
            if let Some(module::Body::Netlist(netlist)) = &mut module.body {
                for instance in &mut netlist.instances {
                    instance.module.clear();
                }
            }
            module
        })
        .collect()
}

#[test]
fn a_net_that_a_break_adds_to_the_testbench_is_one_that_a_deck_saves() {
    // The block's own net `mid`, named `all`, reaches the testbench through
    // a new port: there it is named apart from the words that ngspice's
    // `save` reads as its own.
    let mut named = amplifier_bench();
    for module in &mut named
        .testbench
        .as_option_mut()
        .expect("a testbench")
        .modules
    {
        if module.name != "amp_0123456789ab" {
            continue;
        }
        let Some(module::Body::Netlist(netlist)) = &mut module.body else {
            unreachable!("a netlist");
        };
        for net in &mut netlist.nets {
            if net == "mid" {
                *net = "all".to_string();
            }
        }
        for instance in &mut netlist.instances {
            for connection in &mut instance.connections {
                if connection.net == "mid" {
                    connection.net = "all".to_string();
                }
            }
        }
        let Some(device::Kind::Mosfet(m1)) = &mut netlist.devices[0].kind else {
            unreachable!("M1");
        };
        m1.d = "all".to_string();
    }
    let fixture = extract_fixture(&named).expect("the fixture");
    let (found, probe) = crate::adapt::broken(&fixture, "DUT/X1/M3.g").expect("broken");
    assert_eq!(probe.net, "all_1");
    assert_eq!(probe.added, vec!["M3_g".to_string(), "all_1".to_string()]);
    let top = module_of(&found.testbench, &found.testbench.top);
    assert_eq!(connection(instance_in(top, "DUT"), "all"), "all_1");
    let saved: Vec<String> = netlist_of(top)
        .nets
        .iter()
        .map(|net| format!("v({net})"))
        .collect();
    assert_eq!(crate::spice_writer::saved_nets(&top.name, &saved), Ok(()));
}

#[test]
fn a_simulation_breaks_one_loop_of_one_ac_analysis() {
    let ac = compile::Analysis {
        kind: Some(compile::analysis::Kind::Ac(Box::new(compile::Ac {
            start: MessageField::some(qty(1.0, "Hz")),
            stop: MessageField::some(qty(1e9, "Hz")),
            points_per_decade: 10,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let op = compile::Analysis {
        kind: Some(compile::analysis::Kind::Op(Box::default())),
        ..Default::default()
    };
    let planned = |analyses: Vec<compile::Analysis>, broken: &[&str]| compile::Simulation {
        analyses,
        broken: broken.iter().map(|path| (*path).to_string()).collect(),
        ..Default::default()
    };
    let found = simulation_of(&planned(vec![ac.clone()], &["DUT/M1.g"])).expect("planned");
    assert_eq!(found.broken.as_deref(), Some("DUT/M1.g"));
    assert_eq!(
        simulation_of(&planned(vec![ac.clone()], &["DUT/M1.g", "DUT/M2.g"])),
        Err(
            "a simulation breaks a loop at one terminal at most, as T of several breaks at once \
             isn't defined, and this one breaks 'DUT/M1.g', 'DUT/M2.g'"
                .to_string()
        )
    );
    for analyses in [
        vec![op.clone()],
        vec![ac.clone(), ac.clone()],
        vec![op, ac.clone()],
    ] {
        let count = analyses.len();
        assert_eq!(
            simulation_of(&planned(analyses, &["DUT/M1.g"])),
            Err(format!(
                "a simulation that breaks a loop at 'DUT/M1.g' runs one AC analysis, which it \
                 runs twice at the break, and this one plans {count} analyses of other kinds"
            ))
        );
    }
    let mut saving = planned(vec![ac.clone()], &["DUT/M1.g"]);
    saving.saves = vec!["DUT/tail".to_string()];
    assert_eq!(
        simulation_of(&saving),
        Err(
            "a simulation that breaks a loop at 'DUT/M1.g' saves no net of a look's, as its \
             result is the loop gain at the break alone"
                .to_string()
        )
    );
    let mut probed = planned(vec![ac.clone()], &["DUT/M1.g"]);
    probed.probes = vec!["DUT.mid".to_string()];
    assert_eq!(
        simulation_of(&probed),
        Err(
            "a simulation that breaks a loop at 'DUT/M1.g' saves no probe, as its result is the \
             loop gain at the break alone, and this one saves 'DUT.mid'"
                .to_string()
        )
    );
    let mut kept = planned(vec![ac], &["DUT/M1.g"]);
    kept.kept = vec![Default::default()];
    assert_eq!(
        simulation_of(&kept),
        Err("a simulation that breaks a loop at 'DUT/M1.g' keeps no device's quantity".to_string())
    );
}
