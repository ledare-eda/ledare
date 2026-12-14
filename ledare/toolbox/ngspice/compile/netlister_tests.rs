// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeSet, HashMap};

use buffa::Message;
use cell_devices_rust_proto::ledare::{CellDevices, SubcircuitDevices};
use circuit_rust_proto::ledare::{
    Connection, Device, Instance, Module, Mosfet, Netlist, Package, PdkCapacitor, PdkResistor,
    Polarity as CircuitPolarity, Port, SourceValue, VoltageSource, device, module, port,
};
use pdk_rust_proto::ledare::Pdk;
use simulation_rust_proto::ledare::toolbox::ngspice::Simulation;
use simulation_rust_proto::ledare::toolbox::ngspice::mismatch_cell;

use crate::gradient::{Gradient, Parameter, Place, Polarity};
use crate::mask::MismatchMask;
use crate::mismatch::{Dealer, Estimated, Unit};
use crate::netlister::{self, CircuitContext, load_cell_devices};
use crate::process::Process;
use crate::spice_writer::SpiceCache;
use crate::stress::{Mosfets, Stressed};

/// The PDK whose descriptor the variable `env_var` names, `<PDK>_PDK`,
/// with its simulator's configuration, which `<PDK>_SIMULATION` names, and
/// its cards' facts, which `<PDK>_SPICE_CARD_FORMAT` names.
fn load_pdk(env_var: &str) -> Process {
    let simulation = env_var.replace("_PDK", "_SIMULATION");
    let cards = env_var.replace("_PDK", "_SPICE_CARD_FORMAT");
    Process::new(
        load_descriptor(env_var),
        load_simulation(&simulation),
        crate::process::cards_of(&cards),
    )
}

fn load_simulation(env_var: &str) -> Simulation {
    let r = runfiles::Runfiles::create().expect("runfiles");
    let path = runfiles::rlocation!(r, std::env::var(env_var).expect("env")).expect("path");
    Simulation::decode_from_slice(&std::fs::read(path).expect("read simulation"))
        .expect("decode simulation")
}

fn load_descriptor(env_var: &str) -> Pdk {
    let r = runfiles::Runfiles::create().expect("runfiles");
    let path = runfiles::rlocation!(r, std::env::var(env_var).expect("env")).expect("path");
    Pdk::decode_from_slice(&std::fs::read(path).expect("read pdk")).expect("decode pdk")
}

fn load_devices(env_var: &str) -> HashMap<String, Vec<String>> {
    let r = runfiles::Runfiles::create().expect("runfiles");
    let path = runfiles::rlocation!(r, std::env::var(env_var).expect("env")).expect("path");
    let proto = CellDevices::decode_from_slice(&std::fs::read(path).expect("read cell_devices"))
        .expect("decode cell_devices");
    load_cell_devices(&proto)
}

fn port_names(names: &[&str]) -> Vec<Port> {
    names
        .iter()
        .map(|n| Port {
            name: (*n).to_string(),
            ..Default::default()
        })
        .collect()
}

fn conns(pairs: &[(&str, &str)]) -> Vec<Connection> {
    pairs
        .iter()
        .map(|(p, n)| Connection {
            port: (*p).to_string(),
            net: (*n).to_string(),
            ..Default::default()
        })
        .collect()
}

fn inverter_package() -> Package {
    let inverter = Module {
        name: "inverter".into(),
        kind: module::Kind::MANUFACTURABLE.into(),
        ports: port_names(&["a", "y", "vdd", "vss"]),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["a".into(), "y".into(), "vdd".into(), "vss".into()],
            devices: vec![
                Device {
                    name: "MN".into(),
                    kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                        d: "y".into(),
                        g: "a".into(),
                        s: "vss".into(),
                        b: "vss".into(),
                        cell: "sky130_fd_pr__nfet_01v8".into(),
                        finger_width_nm: 420,
                        length_nm: 150,
                        fingers: 1,
                        multiplier: 1,
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Device {
                    name: "MP".into(),
                    kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                        d: "y".into(),
                        g: "a".into(),
                        s: "vdd".into(),
                        b: "vdd".into(),
                        polarity: CircuitPolarity::PMOS.into(),
                        cell: "sky130_fd_pr__pfet_01v8".into(),
                        finger_width_nm: 1260,
                        length_nm: 150,
                        fingers: 1,
                        multiplier: 1,
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let tb = Module {
        name: "inverter_tb".into(),
        kind: module::Kind::TESTBENCH.into(),
        ports: vec![Port {
            name: "gnd".into(),
            role: port::Role::GROUND.into(),
            ..Default::default()
        }],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["gnd".into(), "vdd".into(), "in".into(), "out".into()],
            instances: vec![Instance {
                name: "dut".into(),
                module: "inverter".into(),
                connections: conns(&[("a", "in"), ("y", "out"), ("vdd", "vdd"), ("vss", "gnd")]),
                ..Default::default()
            }],
            devices: vec![
                Device {
                    name: "VDD".into(),
                    kind: Some(device::Kind::VoltageSource(Box::new(VoltageSource {
                        p: "vdd".into(),
                        n: "gnd".into(),
                        value: buffa::MessageField::some(SourceValue {
                            dc: 1.8,
                            ..Default::default()
                        }),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Device {
                    name: "VIN".into(),
                    kind: Some(device::Kind::VoltageSource(Box::new(VoltageSource {
                        p: "in".into(),
                        n: "gnd".into(),
                        value: buffa::MessageField::some(SourceValue {
                            dc: 0.0,
                            ac_magnitude: 1.0,
                            ac_phase_degrees: 0.0,
                            ..Default::default()
                        }),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    Package {
        top: "inverter_tb".into(),
        modules: vec![inverter, tb],
        ..Default::default()
    }
}

fn buffer_of_two_inverters() -> Package {
    let mut pkg = inverter_package();
    let inv_ports = pkg.modules[0].ports.clone();
    let buffer = Module {
        name: "buffer".into(),
        kind: module::Kind::MANUFACTURABLE.into(),
        ports: inv_ports,
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "a".into(),
                "m".into(),
                "y".into(),
                "vdd".into(),
                "vss".into(),
            ],
            instances: vec![
                Instance {
                    name: "X1".into(),
                    module: "inverter".into(),
                    connections: conns(&[("a", "a"), ("y", "m"), ("vdd", "vdd"), ("vss", "vss")]),
                    ..Default::default()
                },
                Instance {
                    name: "X2".into(),
                    module: "inverter".into(),
                    connections: conns(&[("a", "m"), ("y", "y"), ("vdd", "vdd"), ("vss", "vss")]),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    pkg.modules.push(buffer);
    if let Some(module::Body::Netlist(tb)) = &mut pkg.modules[1].body {
        tb.instances[0].module = "buffer".into();
    }
    pkg
}

fn set_external_inverter(pkg: &mut Package, spice: &str) {
    let inv = pkg
        .modules
        .iter_mut()
        .find(|m| m.name == "inverter")
        .expect("inverter");
    inv.body = Some(module::Body::Cards(Box::new(circuit_cards_testing::cards(
        spice,
    ))));
}

fn nmos_grad(size: f64) -> Gradient {
    Gradient {
        parameter: Parameter::Threshold,
        polarity: Polarity::Nmos,
        dx: 1.0,
        dy: 0.0,
        size,
    }
}

fn place(device: &str, polarity: Polarity, x: f64, y: f64, instance: &str) -> Place {
    Place {
        device: device.into(),
        polarity,
        x,
        y,
        instance: instance.into(),
    }
}

#[test]
fn golden_sky130_and_top_validation() {
    let sky = load_pdk("SKY130A_PDK");
    let pkg = inverter_package();
    let expected = concat!(
        ".subckt inverter a y vdd vss\n",
        "XMN y a vss vss sky130_fd_pr__nfet_01v8 w=0.42 l=0.15 nf=1 m=1 ad=0.1113 pd=1.37 as=0.1113 ps=1.37 mult=1\n",
        "XMP y a vdd vdd sky130_fd_pr__pfet_01v8 w=1.26 l=0.15 nf=1 m=1 ad=0.3339 pd=3.05 as=0.3339 ps=3.05 mult=1\n",
        ".ends inverter\n",
        "\n",
        "* testbench inverter_tb\n",
        "Xdut in out vdd 0 inverter\n",
        "VVDD vdd 0 DC 1.8\n",
        "VVIN in 0 DC 0.0 AC 1.0 0.0\n",
    );
    let mut counted = Vec::new();
    let mut ctx = CircuitContext {
        counted: Some(&mut counted),
        ..Default::default()
    };
    let spice = netlister::circuit(&pkg, Some(&sky), &mut ctx).expect("circuit");
    assert_eq!(spice, expected);
    assert_eq!(
        counted,
        vec![Mosfets {
            instances: 2,
            fingers: 0,
        }]
    );

    // Without gradient, places change nothing.
    let places = vec![(
        "inverter".into(),
        vec![
            place("MN", Polarity::Nmos, 1000.0, 0.0, ""),
            place("MP", Polarity::Pmos, 0.0, 0.0, ""),
        ],
    )];
    let mut ctx_places = CircuitContext {
        places: Some(&places),
        ..Default::default()
    };
    assert_eq!(
        netlister::circuit(&pkg, Some(&sky), &mut ctx_places).expect("ignored places"),
        expected
    );

    // Top module must exist and be a testbench.
    let mut bad_top = pkg.clone();
    bad_top.top = "inverter".into();
    assert_eq!(
        netlister::circuit(&bad_top, Some(&sky), &mut CircuitContext::default()).unwrap_err(),
        "top module inverter is not a testbench"
    );
    bad_top.top = "missing".into();
    assert_eq!(
        netlister::circuit(&bad_top, Some(&sky), &mut CircuitContext::default()).unwrap_err(),
        "package has no top module 'missing'"
    );

    // Monte Carlo without PDK is refused.
    let mut dealer = Dealer::default();
    let mut mc_ctx = CircuitContext {
        dealer: Some(&mut dealer),
        ..Default::default()
    };
    assert_eq!(
        netlister::circuit(&pkg, None, &mut mc_ctx).unwrap_err(),
        "a Monte Carlo sample needs a PDK"
    );
}

#[test]
fn placed_blocks_and_gradient_refusals() {
    let sky = load_pdk("SKY130A_PDK");
    let pkg = buffer_of_two_inverters();
    let grad = nmos_grad(10.0);
    let mut places = vec![(
        "buffer".into(),
        vec![
            place("X1/MN", Polarity::Nmos, -1e5, 0.0, ""),
            place("X1/MP", Polarity::Pmos, -1e5, 0.0, ""),
            place("X2/MN", Polarity::Nmos, 1e5, 0.0, ""),
            place("X2/MP", Polarity::Pmos, 1e5, 0.0, ""),
        ],
    )];
    let mut counted = Vec::new();
    let mut ctx = CircuitContext {
        gradient: Some(&grad),
        places: Some(&places),
        counted: Some(&mut counted),
        ..Default::default()
    };
    let spice = netlister::circuit(&pkg, Some(&sky), &mut ctx).expect("placed buffer");
    assert!(spice.contains("XX1 a m vdd vss inverter__X1\n"));
    assert!(spice.contains("XX2 m y vdd vss inverter__X2\n"));
    assert!(spice.contains(".subckt inverter__X1 a y vdd vss\n"));
    assert!(spice.contains("VXMN_f0_gradient a XMN_f0_gradient_gate DC -0.001\n"));
    assert!(spice.contains("VXMN_f0_gradient a XMN_f0_gradient_gate DC 0.001\n"));
    assert_eq!(
        counted,
        vec![Mosfets {
            instances: 4,
            fingers: 0,
        }]
    );

    // Missing finger place fails.
    places[0].1.pop();
    let mut ctx_miss = CircuitContext {
        gradient: Some(&grad),
        places: Some(&places),
        ..Default::default()
    };
    assert_eq!(
        netlister::circuit(&pkg, Some(&sky), &mut ctx_miss).unwrap_err(),
        "MP has 1 fingers in the schematic, but 0 places"
    );

    // Unknown placed module & unknown block path with places fail with exact words.
    let bad_mod_places = vec![("nope".into(), vec![])];
    assert_eq!(
        netlister::circuit(
            &pkg,
            Some(&sky),
            &mut CircuitContext {
                gradient: Some(&grad),
                places: Some(&bad_mod_places),
                ..Default::default()
            },
        )
        .unwrap_err(),
        "the circuit has no module nope, which has places"
    );
    let extra_block_places = vec![(
        "buffer".into(),
        vec![
            place("X1/MN", Polarity::Nmos, 0.0, 0.0, ""),
            place("X1/MP", Polarity::Pmos, 0.0, 0.0, ""),
            place("X2/MN", Polarity::Nmos, 0.0, 0.0, ""),
            place("X2/MP", Polarity::Pmos, 0.0, 0.0, ""),
            place("GHOST/MN", Polarity::Nmos, 0.0, 0.0, ""),
        ],
    )];
    assert_eq!(
        netlister::circuit(
            &pkg,
            Some(&sky),
            &mut CircuitContext {
                gradient: Some(&grad),
                places: Some(&extra_block_places),
                ..Default::default()
            },
        )
        .unwrap_err(),
        "buffer places no block GHOST with MOSFETs, whose fingers have places"
    );

    // Two placed modules sharing `<block>__X1` copy name fail naming both in order.
    let mut shared_pkg = inverter_package();
    let inv_ports = shared_pkg.modules[0].ports.clone();
    let dut_conns = match &shared_pkg.modules[1].body {
        Some(module::Body::Netlist(tb)) => tb.instances[0].connections.clone(),
        _ => unreachable!(),
    };
    let mut shared_places = Vec::new();
    for (name, x) in [("left", -1e5), ("right", 1e5)] {
        shared_pkg.modules.push(Module {
            name: name.into(),
            kind: module::Kind::MANUFACTURABLE.into(),
            ports: inv_ports.clone(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["a".into(), "y".into(), "vdd".into(), "vss".into()],
                instances: vec![Instance {
                    name: "X1".into(),
                    module: "inverter".into(),
                    connections: conns(&[("a", "a"), ("y", "y"), ("vdd", "vdd"), ("vss", "vss")]),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        });
        if let Some(module::Body::Netlist(tb)) = &mut shared_pkg.modules[1].body {
            tb.instances.push(Instance {
                name: format!("{name}_dut"),
                module: name.into(),
                connections: dut_conns.clone(),
                ..Default::default()
            });
        }
        shared_places.push((
            name.into(),
            vec![
                place("X1/MN", Polarity::Nmos, x, 0.0, ""),
                place("X1/MP", Polarity::Pmos, x, 0.0, ""),
            ],
        ));
    }
    assert_eq!(
        netlister::circuit(
            &shared_pkg,
            Some(&sky),
            &mut CircuitContext {
                gradient: Some(&grad),
                places: Some(&shared_places),
                ..Default::default()
            },
        )
        .unwrap_err(),
        "right places inverter as X1, and left as X1: under a gradient both would be inverter__X1"
    );

    // Gradient clone colliding with an existing circuit module fails.
    let mut clash_pkg = buffer_of_two_inverters();
    clash_pkg.modules.push(Module {
        name: "inverter__X1".into(),
        kind: module::Kind::MANUFACTURABLE.into(),
        body: Some(module::Body::Netlist(Box::default())),
        ..Default::default()
    });
    let clash_places = vec![(
        "buffer".into(),
        vec![
            place("X1/MN", Polarity::Nmos, 0.0, 0.0, ""),
            place("X1/MP", Polarity::Pmos, 0.0, 0.0, ""),
            place("X2/MN", Polarity::Nmos, 0.0, 0.0, ""),
            place("X2/MP", Polarity::Pmos, 0.0, 0.0, ""),
        ],
    )];
    assert_eq!(
        netlister::circuit(
            &clash_pkg,
            Some(&sky),
            &mut CircuitContext {
                gradient: Some(&grad),
                places: Some(&clash_places),
                ..Default::default()
            },
        )
        .unwrap_err(),
        "buffer places inverter as X1, which under a gradient would be inverter__X1, a module of the circuit"
    );
}

#[test]
fn monte_carlo_per_instance_and_gradient_combined() {
    let sky = load_pdk("SKY130A_PDK");
    let mut pkg = buffer_of_two_inverters();
    if let Some(module::Body::Netlist(inv)) = &mut pkg.modules[0].body
        && let Some(device::Kind::Mosfet(mn)) = &mut inv.devices[0].kind
    {
        mn.fingers = 2;
        mn.finger_width_nm = 420;
    }
    let mut dealer = Dealer::default();
    let spice = netlister::circuit(
        &pkg,
        Some(&sky),
        &mut CircuitContext {
            dealer: Some(&mut dealer),
            ..Default::default()
        },
    )
    .expect("mc buffer");
    assert!(spice.contains("XX1 a m vdd vss inverter__dut_X1\n"));
    assert!(spice.contains("XX2 m y vdd vss inverter__dut_X2\n"));
    assert!(spice.contains("Xdut in out vdd 0 buffer\n"));
    assert!(!spice.contains(".subckt inverter "));
    assert!(spice.contains(
        "XMN y a vss vss sky130_fd_pr__nfet_01v8 w=0.42 l=0.15 nf=1 m=2 \
         ad=0.0588 pd=0.7 as=0.1113 ps=1.37 mult=2 mm_nfactor={ledare_sign*ledare_mm_0} \
         mm_toxe={ledare_sign*ledare_mm_1} mm_voff={ledare_sign*ledare_mm_2} mm_vth0={ledare_sign*ledare_mm_3}\n"
    ));
    assert_eq!(dealer.draws.len(), 16);
    assert_eq!(
        dealer.draws[3].units,
        vec!["dut/X1/MN#0:vth0", "dut/X1/MN#1:vth0"]
    );
    assert_eq!(dealer.draws[7].units, vec!["dut/X1/MP#0:vth0"]);
    assert_eq!(
        dealer.draws[11].units,
        vec!["dut/X2/MN#0:vth0", "dut/X2/MN#1:vth0"]
    );

    // Gradient + mismatch together: a placed module placed twice keeps its places per copy.
    let mut twin_pkg = inverter_package();
    if let Some(module::Body::Netlist(tb)) = &mut twin_pkg.modules[1].body {
        let dut = tb.instances[0].clone();
        tb.instances.push(Instance {
            name: "twin".into(),
            module: dut.module,
            connections: dut.connections,
            ..Default::default()
        });
    }
    let places = vec![(
        "inverter".into(),
        vec![
            place("MN", Polarity::Nmos, 1e5, 0.0, ""),
            place("MP", Polarity::Pmos, 1e5, 0.0, ""),
        ],
    )];
    let grad = nmos_grad(10.0);
    let mut dealer2 = Dealer::default();
    let spice2 = netlister::circuit(
        &twin_pkg,
        Some(&sky),
        &mut CircuitContext {
            gradient: Some(&grad),
            places: Some(&places),
            dealer: Some(&mut dealer2),
            ..Default::default()
        },
    )
    .expect("twin grad + mc");
    assert!(spice2.contains(".subckt inverter__dut a y vdd vss\n"));
    assert!(spice2.contains(".subckt inverter__twin a y vdd vss\n"));
    assert_eq!(
        spice2
            .matches("VXMN_f0_gradient a XMN_f0_gradient_gate DC 0.001")
            .count(),
        2
    );

    // Passive-only module of cards placed twice under mismatch clones cleanly with no draws.
    set_external_inverter(
        &mut twin_pkg,
        ".subckt inverter a y vdd vss\nR0 a y 1000\n.ends\n",
    );
    let mut passive_dealer = Dealer::default();
    let passive_spice = netlister::circuit(
        &twin_pkg,
        Some(&sky),
        &mut CircuitContext {
            dealer: Some(&mut passive_dealer),
            ..Default::default()
        },
    )
    .expect("passive cards placed twice under mc");
    assert!(
        passive_spice
            .contains(".subckt ledare_cards__inverter__dut a y vdd vss\nR0 a y 1000\n.ends\n")
    );
    assert!(
        passive_spice
            .contains(".subckt ledare_cards__inverter__twin a y vdd vss\nR0 a y 1000\n.ends\n")
    );
    assert!(!passive_spice.contains(".subckt inverter "));
    assert!(passive_spice.contains("Xdut in out vdd 0 ledare_cards__inverter__dut\n"));
    assert!(passive_spice.contains("Xtwin in out vdd 0 ledare_cards__inverter__twin\n"));
    assert!(passive_dealer.draws.is_empty());

    // Per-instance name colliding with an existing circuit module fails.
    let mut name_clash = buffer_of_two_inverters();
    name_clash.modules.push(Module {
        name: "inverter__dut_X1".into(),
        kind: module::Kind::MANUFACTURABLE.into(),
        body: Some(module::Body::Netlist(Box::default())),
        ..Default::default()
    });
    assert_eq!(
        netlister::circuit(
            &name_clash,
            Some(&sky),
            &mut CircuitContext {
                dealer: Some(&mut Dealer::default()),
                ..Default::default()
            },
        )
        .unwrap_err(),
        "inverter at dut/X1 would be inverter__dut_X1, a module of the circuit"
    );
}

#[test]
fn dfs_traversal_order_differs_from_lexical_order_for_per_instance_and_placed() {
    // Build a 2-level hierarchy whose instance names are in REVERSE lexical
    // order (`Z_branch` before `A_branch`, each instantiating `Z_leaf` before
    // `A_leaf`). Any implementation sorting by BTreeMap/HashMap or lexical key
    // will emit subcircuits and sequential `ledare_mm_*` indices in the wrong
    // order.
    let sky = load_pdk("SKY130A_PDK");
    let ports = port_names(&["a", "y", "vdd", "vss"]);
    let leaf = Module {
        name: "leaf".into(),
        kind: module::Kind::MANUFACTURABLE.into(),
        ports: ports.clone(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["a".into(), "y".into(), "vdd".into(), "vss".into()],
            devices: vec![Device {
                name: "MN".into(),
                kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                    d: "y".into(),
                    g: "a".into(),
                    s: "vss".into(),
                    b: "vss".into(),
                    cell: "sky130_fd_pr__nfet_01v8".into(),
                    finger_width_nm: 420,
                    length_nm: 150,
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
    let branch = Module {
        name: "branch".into(),
        kind: module::Kind::MANUFACTURABLE.into(),
        ports: ports.clone(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "a".into(),
                "m".into(),
                "y".into(),
                "vdd".into(),
                "vss".into(),
            ],
            instances: vec![
                Instance {
                    name: "Z_leaf".into(),
                    module: "leaf".into(),
                    connections: conns(&[("a", "a"), ("y", "m"), ("vdd", "vdd"), ("vss", "vss")]),
                    ..Default::default()
                },
                Instance {
                    name: "A_leaf".into(),
                    module: "leaf".into(),
                    connections: conns(&[("a", "m"), ("y", "y"), ("vdd", "vdd"), ("vss", "vss")]),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let root = Module {
        name: "root".into(),
        kind: module::Kind::MANUFACTURABLE.into(),
        ports: ports.clone(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "a".into(),
                "m".into(),
                "y".into(),
                "vdd".into(),
                "vss".into(),
            ],
            instances: vec![
                Instance {
                    name: "Z_branch".into(),
                    module: "branch".into(),
                    connections: conns(&[("a", "a"), ("y", "m"), ("vdd", "vdd"), ("vss", "vss")]),
                    ..Default::default()
                },
                Instance {
                    name: "A_branch".into(),
                    module: "branch".into(),
                    connections: conns(&[("a", "m"), ("y", "y"), ("vdd", "vdd"), ("vss", "vss")]),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let tb = Module {
        name: "tb".into(),
        kind: module::Kind::TESTBENCH.into(),
        ports: vec![Port {
            name: "gnd".into(),
            role: port::Role::GROUND.into(),
            ..Default::default()
        }],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["gnd".into(), "vdd".into(), "in".into(), "out".into()],
            instances: vec![Instance {
                name: "DUT".into(),
                module: "root".into(),
                connections: conns(&[("a", "in"), ("y", "out"), ("vdd", "vdd"), ("vss", "gnd")]),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let pkg = Package {
        top: "tb".into(),
        modules: vec![leaf, branch, root, tb],
        ..Default::default()
    };

    // 1. `_per_instance` post-order DFS emission & sequential `ledare_mm_*` order.
    let mut dealer = Dealer::default();
    let mc_spice = netlister::circuit(
        &pkg,
        Some(&sky),
        &mut CircuitContext {
            dealer: Some(&mut dealer),
            ..Default::default()
        },
    )
    .expect("dfs mc");
    let mc_subckts: Vec<&str> = mc_spice
        .lines()
        .filter_map(|l| {
            l.strip_prefix(".subckt ")
                .map(|r| r.split(' ').next().unwrap())
        })
        .collect();
    // `root` appears first (placed once, replaces its original slot in `package.modules`),
    // followed by post-order DFS clones: Z_branch's leaves -> Z_branch -> A_branch's leaves -> A_branch.
    assert_eq!(
        mc_subckts,
        vec![
            "root",
            "leaf__DUT_Z_branch_Z_leaf",
            "leaf__DUT_Z_branch_A_leaf",
            "branch__DUT_Z_branch",
            "leaf__DUT_A_branch_Z_leaf",
            "leaf__DUT_A_branch_A_leaf",
            "branch__DUT_A_branch",
        ]
    );
    // Draws follow the exact subcircuit emission order above (4 params per SKY130 nfet).
    assert_eq!(dealer.draws.len(), 16);
    assert_eq!(
        dealer.draws[0].units,
        vec!["DUT/Z_branch/Z_leaf/MN#0:nfactor"]
    );
    assert_eq!(
        dealer.draws[4].units,
        vec!["DUT/Z_branch/A_leaf/MN#0:nfactor"]
    );
    assert_eq!(
        dealer.draws[8].units,
        vec!["DUT/A_branch/Z_leaf/MN#0:nfactor"]
    );
    assert_eq!(
        dealer.draws[12].units,
        vec!["DUT/A_branch/A_leaf/MN#0:nfactor"]
    );

    // 2. `_placed` post-order DFS emission order.
    let grad = nmos_grad(10.0);
    let places = vec![(
        "root".into(),
        vec![
            place("Z_branch/Z_leaf/MN", Polarity::Nmos, 1000.0, 0.0, ""),
            place("Z_branch/A_leaf/MN", Polarity::Nmos, 2000.0, 0.0, ""),
            place("A_branch/Z_leaf/MN", Polarity::Nmos, 3000.0, 0.0, ""),
            place("A_branch/A_leaf/MN", Polarity::Nmos, 4000.0, 0.0, ""),
        ],
    )];
    let grad_spice = netlister::circuit(
        &pkg,
        Some(&sky),
        &mut CircuitContext {
            gradient: Some(&grad),
            places: Some(&places),
            ..Default::default()
        },
    )
    .expect("dfs placed");
    let grad_subckts: Vec<&str> = grad_spice
        .lines()
        .filter_map(|l| {
            l.strip_prefix(".subckt ")
                .map(|r| r.split(' ').next().unwrap())
        })
        .collect();
    // Original modules stay in order (`leaf`, `branch`, `root`), followed by
    // post-order DFS gradient clones.
    assert_eq!(
        grad_subckts,
        vec![
            "leaf",
            "branch",
            "root",
            "leaf__Z_branch_Z_leaf",
            "leaf__Z_branch_A_leaf",
            "branch__Z_branch",
            "leaf__A_branch_Z_leaf",
            "leaf__A_branch_A_leaf",
            "branch__A_branch",
        ]
    );
}

#[test]
fn extracted_mc_units_stress_and_extracted_capacitor_cell() {
    let sky = load_pdk("SKY130A_PDK");
    let gf = load_pdk("GF180MCUD_PDK");

    // Extracted SKY130A inverter with dummy MOSFET staying nominal.
    let mut pkg = inverter_package();
    set_external_inverter(
        &mut pkg,
        concat!(
            ".subckt inverter a y vdd vss\n",
            "X0 y a.t1 vss.t0 vss.t3 sky130_fd_pr__nfet_01v8 w=0.42 l=0.15\n",
            "X1 vdd.t2 a.t0 y.t1 vdd.t1 sky130_fd_pr__pfet_01v8 w=1.26 l=0.15\n",
            "X2 vss vss vss vss sky130_fd_pr__nfet_01v8 w=0.42 l=0.15\n",
            "R0 a a.t0 2.0\n",
            ".ends inverter\n",
        ),
    );
    let mut units: HashMap<String, Vec<Unit>> = HashMap::from([(
        "inverter".into(),
        vec![
            Unit {
                instance: "X0".into(),
                device: "MN".into(),
                index: 0,
                cell: "sky130_fd_pr__nfet_01v8".into(),
            },
            Unit {
                instance: "X1".into(),
                device: "MP".into(),
                index: 0,
                cell: "sky130_fd_pr__pfet_01v8".into(),
            },
        ],
    )]);
    let mut dealer = Dealer::default();
    let spice = netlister::circuit(
        &pkg,
        Some(&sky),
        &mut CircuitContext {
            dealer: Some(&mut dealer),
            units: Some(&units),
            ..Default::default()
        },
    )
    .expect("extracted mc");
    assert!(spice.contains(
        "X0 y a.t1 vss.t0 vss.t3 sky130_fd_pr__nfet_01v8 w=0.42 l=0.15 \
         mm_nfactor={ledare_sign*ledare_mm_0} mm_toxe={ledare_sign*ledare_mm_1} \
         mm_voff={ledare_sign*ledare_mm_2} mm_vth0={ledare_sign*ledare_mm_3}\n"
    ));
    assert!(spice.contains("X2 vss vss vss vss sky130_fd_pr__nfet_01v8 w=0.42 l=0.15\n"));
    assert_eq!(dealer.draws[7].units, vec!["dut/MP#0:vth0"]);

    // Missing units refusal.
    assert_eq!(
        netlister::circuit(
            &pkg,
            Some(&sky),
            &mut CircuitContext {
                dealer: Some(&mut Dealer::default()),
                ..Default::default()
            },
        )
        .unwrap_err(),
        "inverter is simulated with mismatch, but without the units of its devices \
         (X0, X1, X2, ...), which a Monte Carlo sample deals its random values by: \
         they come from the block's layout generator (ledare/spec/dut/places/places.rs)"
    );

    // Extra unit for nonexistent device fails.
    units.get_mut("inverter").unwrap().push(Unit {
        instance: "X9".into(),
        device: "MN".into(),
        index: 1,
        cell: "sky130_fd_pr__nfet_01v8".into(),
    });
    assert_eq!(
        netlister::circuit(
            &pkg,
            Some(&sky),
            &mut CircuitContext {
                dealer: Some(&mut Dealer::default()),
                units: Some(&units),
                ..Default::default()
            },
        )
        .unwrap_err(),
        "inverter has no device X9, which have units"
    );

    // Unit cell mismatch fails.
    units.get_mut("inverter").unwrap().truncate(1);
    units.get_mut("inverter").unwrap().push(Unit {
        instance: "X1".into(),
        device: "MP".into(),
        index: 0,
        cell: "sky130_fd_pr__nfet_01v8".into(),
    });
    assert_eq!(
        netlister::circuit(
            &pkg,
            Some(&sky),
            &mut CircuitContext {
                dealer: Some(&mut Dealer::default()),
                units: Some(&units),
                ..Default::default()
            },
        )
        .unwrap_err(),
        "inverter: X1 is sky130_fd_pr__pfet_01v8, but its unit is of MP, sky130_fd_pr__nfet_01v8"
    );

    // GF180MCU extracted MIM capacitor maps `cap_mim_2f0_m4m5_noshield` -> `cap_mim_2f0fF`.
    set_external_inverter(
        &mut pkg,
        concat!(
            ".subckt inverter a y vdd vss\n",
            "X0 y vss cap_mim_2f0_m4m5_noshield c_width=5e-06 c_length=5e-06\n",
            ".ends inverter\n",
        ),
    );
    let cap_units = HashMap::from([(
        "inverter".into(),
        vec![Unit {
            instance: "X0".into(),
            device: "C1".into(),
            index: 0,
            cell: "cap_mim_2f0fF".into(),
        }],
    )]);
    let mut cap_dealer = Dealer::default();
    let cap_spice = netlister::circuit(
        &pkg,
        Some(&gf),
        &mut CircuitContext {
            dealer: Some(&mut cap_dealer),
            units: Some(&cap_units),
            ..Default::default()
        },
    )
    .expect("extracted mim cap");
    assert!(cap_spice.contains("c_length=5e-06 mm_c_c0={ledare_sign*ledare_mm_0} par=1\n"));
    assert_eq!(cap_dealer.draws[0].units, vec!["dut/C1#0:c_c0"]);
    assert_eq!(cap_dealer.added, BTreeSet::from(["cap_mim_2f0fF".into()]));

    // Non-varying unit cell fails.
    let mut quiet = gf.clone();
    quiet
        .simulation
        .mismatch_cells
        .retain(|c| !matches!(c.form, Some(mismatch_cell::Form::Added(_))));
    assert_eq!(
        netlister::circuit(
            &pkg,
            Some(&quiet),
            &mut CircuitContext {
                dealer: Some(&mut Dealer::default()),
                units: Some(&cap_units),
                ..Default::default()
            },
        )
        .unwrap_err(),
        "inverter: X0, a unit of C1, is of cap_mim_2f0fF, which the PDK doesn't list as varying"
    );

    // GF180MCU stress scale + gradient + MC + Stressed + unused stress_scales refusal.
    set_external_inverter(
        &mut pkg,
        concat!(
            ".subckt inverter a y vdd vss\n",
            "X0 y a vss vss nfet_03v3 w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7\n",
            "X1 y a vdd vdd pfet_03v3 w=2e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7\n",
            "R0 a y 2.0\n",
            ".ends inverter\n",
        ),
    );
    let mut stressed = Vec::new();
    let mut counted = Vec::new();
    let mut cache = SpiceCache::new();
    let scales = HashMap::from([("inverter".into(), 0.5)]);
    let stressed_spice = netlister::circuit(
        &pkg,
        Some(&gf),
        &mut CircuitContext {
            stress_scales: Some(&scales),
            stressed: Some(&mut stressed),
            counted: Some(&mut counted),
            cache: Some(&mut cache),
            ..Default::default()
        },
    )
    .expect("stressed");
    assert!(stressed_spice.contains("ledare_stress=0.5\n"));
    assert_eq!(
        stressed,
        vec![Stressed {
            module: "inverter".into(),
            instances: 2,
            scaled: 2,
            scales: vec![0.5],
        }]
    );
    assert_eq!(
        counted,
        vec![Mosfets {
            instances: 2,
            fingers: 2,
        }]
    );
    let extra_scales = HashMap::from([("inverter".into(), 1.0), ("other".into(), 1.0)]);
    assert_eq!(
        netlister::circuit(
            &pkg,
            Some(&gf),
            &mut CircuitContext {
                stress_scales: Some(&extra_scales),
                ..Default::default()
            },
        )
        .unwrap_err(),
        "the circuit has no module of cards other, which has a scale of the estimate of the stress"
    );
}

#[test]
fn multi_placed_cards_under_monte_carlo() {
    let sky = load_pdk("SKY130A_PDK");
    let gf = load_pdk("GF180MCUD_PDK");
    let gf_devs = load_devices("GF180MCUD_CELL_DEVICES");

    // 1. Direct multi-placement on sky130A: each copy gets its own subcircuit,
    // independent draws, and dummy MOSFETs stay nominal in every copy.
    let mut twin_sky = inverter_package();
    if let Some(module::Body::Netlist(tb)) = &mut twin_sky.modules[1].body {
        let dut = tb.instances[0].clone();
        tb.instances.push(Instance {
            name: "twin".into(),
            module: dut.module,
            connections: dut.connections,
            ..Default::default()
        });
    }
    set_external_inverter(
        &mut twin_sky,
        concat!(
            ".subckt inverter a y vdd vss\n",
            "X0 y a.t1 vss.t0 vss.t3 sky130_fd_pr__nfet_01v8 w=0.42 l=0.15\n",
            "X1 vdd.t2 a.t0 y.t1 vdd.t1 sky130_fd_pr__pfet_01v8 w=1.26 l=0.15\n",
            "X2 vss vss vss vss sky130_fd_pr__nfet_01v8 w=0.42 l=0.15\n",
            "R0 a a.t0 2.0\n",
            ".ends inverter\n",
        ),
    );
    let sky_units = HashMap::from([(
        "inverter".into(),
        vec![
            Unit {
                instance: "X0".into(),
                device: "MN".into(),
                index: 0,
                cell: "sky130_fd_pr__nfet_01v8".into(),
            },
            Unit {
                instance: "X1".into(),
                device: "MP".into(),
                index: 0,
                cell: "sky130_fd_pr__pfet_01v8".into(),
            },
        ],
    )]);
    let mut sky_dealer = Dealer::default();
    let sky_spice = netlister::circuit(
        &twin_sky,
        Some(&sky),
        &mut CircuitContext {
            dealer: Some(&mut sky_dealer),
            units: Some(&sky_units),
            ..Default::default()
        },
    )
    .expect("twin cards sky130A mc");
    assert!(sky_spice.contains(".subckt ledare_cards__inverter__dut a y vdd vss\n"));
    assert!(sky_spice.contains(".subckt ledare_cards__inverter__twin a y vdd vss\n"));
    assert!(!sky_spice.contains(".subckt inverter "));
    assert!(sky_spice.contains("Xdut in out vdd 0 ledare_cards__inverter__dut\n"));
    assert!(sky_spice.contains("Xtwin in out vdd 0 ledare_cards__inverter__twin\n"));
    assert_eq!(
        sky_spice
            .matches("X2 vss vss vss vss sky130_fd_pr__nfet_01v8 w=0.42 l=0.15\n")
            .count(),
        2
    );
    // 2 copies * 2 MOSFETs * 4 mismatch params per SKY130 MOSFET = 16 draws.
    assert_eq!(sky_dealer.draws.len(), 16);
    assert_eq!(sky_dealer.draws[3].units, vec!["dut/MN#0:vth0"]);
    assert_eq!(sky_dealer.draws[7].units, vec!["dut/MP#0:vth0"]);
    assert_eq!(sky_dealer.draws[11].units, vec!["twin/MN#0:vth0"]);
    assert_eq!(sky_dealer.draws[15].units, vec!["twin/MP#0:vth0"]);
    assert_ne!(sky_dealer.draws[3].value(1), sky_dealer.draws[11].value(1));
    assert_ne!(sky_dealer.draws[3].value(1), sky_dealer.draws[3].value(2));

    // Missing units on multi-placed Cards module is still refused cleanly.
    assert_eq!(
        netlister::circuit(
            &twin_sky,
            Some(&sky),
            &mut CircuitContext {
                dealer: Some(&mut Dealer::default()),
                ..Default::default()
            },
        )
        .unwrap_err(),
        "ledare_cards__inverter__dut is simulated with mismatch, but without the units of its devices \
         (X0, X1, X2, ...), which a Monte Carlo sample deals its random values by: \
         they come from the block's layout generator (ledare/spec/dut/places/places.rs)"
    );

    // Cloned Cards module name colliding with an existing module is refused cleanly.
    let mut clash_cards = twin_sky.clone();
    clash_cards.modules.push(Module {
        name: "ledare_cards__inverter__dut".into(),
        kind: module::Kind::MANUFACTURABLE.into(),
        body: Some(module::Body::Netlist(Box::default())),
        ..Default::default()
    });
    assert_eq!(
        netlister::circuit(
            &clash_cards,
            Some(&sky),
            &mut CircuitContext {
                dealer: Some(&mut Dealer::default()),
                units: Some(&sky_units),
                ..Default::default()
            },
        )
        .unwrap_err(),
        "inverter at dut would be ledare_cards__inverter__dut, a module of the circuit"
    );

    // 2. Multi-placed Cards on gf180mcuD with stress_scale (direct + nested
    // placement alongside a single-placed Cards module that keeps its name).
    let mut mixed_gf = buffer_of_two_inverters();
    set_external_inverter(
        &mut mixed_gf,
        concat!(
            ".subckt inverter a y vdd vss\n",
            "X0 y a vss vss nfet_03v3 w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7\n",
            "X1 y a vdd vdd pfet_03v3 w=2e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7\n",
            "R0 a y 2.0\n",
            ".ends inverter\n",
        ),
    );
    let stage2 = Module {
        name: "stage2".into(),
        kind: module::Kind::MANUFACTURABLE.into(),
        ports: port_names(&["a", "y", "vdd", "vss"]),
        body: Some(module::Body::Cards(Box::new(circuit_cards_testing::cards(
            concat!(
                ".subckt stage2 a y vdd vss\n",
                "X0 y a vss vss nfet_03v3 w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7\n",
                ".ends stage2\n",
            ),
        )))),
        ..Default::default()
    };
    mixed_gf.modules.push(stage2);
    // Add direct placement of `inverter` at top and single placement of `stage2` in `buffer`.
    if let Some(module::Body::Netlist(tb)) = &mut mixed_gf.modules[1].body {
        tb.instances.push(Instance {
            name: "direct".into(),
            module: "inverter".into(),
            connections: conns(&[("a", "in"), ("y", "out"), ("vdd", "vdd"), ("vss", "gnd")]),
            ..Default::default()
        });
    }
    if let Some(module::Body::Netlist(buf)) = &mut mixed_gf.modules[2].body {
        buf.instances.push(Instance {
            name: "X3".into(),
            module: "stage2".into(),
            connections: conns(&[("a", "m"), ("y", "y"), ("vdd", "vdd"), ("vss", "vss")]),
            ..Default::default()
        });
    }
    let gf_units = HashMap::from([
        (
            "inverter".into(),
            vec![
                Unit {
                    instance: "X0".into(),
                    device: "MN".into(),
                    index: 0,
                    cell: "nfet_03v3".into(),
                },
                Unit {
                    instance: "X1".into(),
                    device: "MP".into(),
                    index: 0,
                    cell: "pfet_03v3".into(),
                },
            ],
        ),
        (
            "stage2".into(),
            vec![Unit {
                instance: "X0".into(),
                device: "MN".into(),
                index: 0,
                cell: "nfet_03v3".into(),
            }],
        ),
    ]);
    let gf_scales = HashMap::from([("inverter".into(), 0.5), ("stage2".into(), 0.5)]);
    let mut gf_dealer = Dealer::default();
    let mut gf_stressed = Vec::new();
    let mut gf_counted = Vec::new();
    let mut gf_devices = Vec::new();
    let mut cache = SpiceCache::new();
    let gf_spice = netlister::circuit(
        &mixed_gf,
        Some(&gf),
        &mut CircuitContext {
            dealer: Some(&mut gf_dealer),
            units: Some(&gf_units),
            stress_scales: Some(&gf_scales),
            stressed: Some(&mut gf_stressed),
            counted: Some(&mut gf_counted),
            devices: Some(&mut gf_devices),
            cell_devices: Some(&gf_devs),
            cache: Some(&mut cache),
            ..Default::default()
        },
    )
    .expect("mixed direct + nested cards with stress under mc");
    // `inverter` was placed 3 times (dut/X1, dut/X2, direct), so all 3 are cloned
    // and original `inverter` is gone; `stage2` was placed once and keeps its name.
    assert!(!gf_spice.contains(".subckt inverter "));
    assert!(gf_spice.contains(".subckt ledare_cards__inverter__dut_X1 a y vdd vss\n"));
    assert!(gf_spice.contains(".subckt ledare_cards__inverter__dut_X2 a y vdd vss\n"));
    assert!(gf_spice.contains(".subckt ledare_cards__inverter__direct a y vdd vss\n"));
    assert!(gf_spice.contains(".subckt stage2 a y vdd vss\n"));
    assert_eq!(gf_spice.matches("ledare_stress=0.5 ").count(), 7);
    assert_eq!(gf_stressed.len(), 4);
    assert_eq!(
        gf_counted,
        vec![Mosfets {
            instances: 7,
            fingers: 7,
        }]
    );
    // 7 MOSFETs * 2 GF180MCU mismatch params (`mis_k`, `mis_vth`) = 14 draws.
    assert_eq!(gf_dealer.draws.len(), 14);
    let draw_units: Vec<&str> = gf_dealer
        .draws
        .iter()
        .map(|d| d.units[0].as_str())
        .collect();
    assert!(draw_units.contains(&"dut/X1/MN#0:mis_vth"));
    assert!(draw_units.contains(&"dut/X2/MN#0:mis_vth"));
    assert!(draw_units.contains(&"direct/MN#0:mis_vth"));
    assert!(draw_units.contains(&"dut/X3/MN#0:mis_vth"));
    assert!(gf_devices.iter().any(|d| d.starts_with("m.xdirect.x0.")));
    assert!(gf_devices.iter().any(|d| d.starts_with("m.xdut.xx1.x0.")));
    assert!(gf_devices.iter().any(|d| d.starts_with("m.xdut.xx2.x0.")));
    assert!(gf_devices.iter().any(|d| d.starts_with("m.xdut.xx3.x0.")));

    // 3. Orphan stress scales are still refused alongside cloned Cards modules,
    // including an orphan key that happens to spell a clone's generated name.
    let mut twin_gf = inverter_package();
    if let Some(module::Body::Netlist(tb)) = &mut twin_gf.modules[1].body {
        let dut = tb.instances[0].clone();
        tb.instances.push(Instance {
            name: "twin".into(),
            module: dut.module,
            connections: dut.connections,
            ..Default::default()
        });
    }
    set_external_inverter(
        &mut twin_gf,
        concat!(
            ".subckt inverter a y vdd vss\n",
            "X0 y a vss vss nfet_03v3 w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7\n",
            "X1 y a vdd vdd pfet_03v3 w=2e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7\n",
            ".ends inverter\n",
        ),
    );
    let twin_units = HashMap::from([("inverter".into(), gf_units["inverter"].clone())]);
    let extra_scales = HashMap::from([("inverter".into(), 0.5), ("other".into(), 1.0)]);
    assert_eq!(
        netlister::circuit(
            &twin_gf,
            Some(&gf),
            &mut CircuitContext {
                dealer: Some(&mut Dealer::default()),
                units: Some(&twin_units),
                stress_scales: Some(&extra_scales),
                ..Default::default()
            },
        )
        .unwrap_err(),
        "the circuit has no module of cards other, which has a scale of the estimate of the stress"
    );
    let clone_named_orphan = HashMap::from([
        ("inverter".into(), 0.5),
        ("ledare_cards__inverter__dut".into(), 1.0),
    ]);
    assert_eq!(
        netlister::circuit(
            &twin_gf,
            Some(&gf),
            &mut CircuitContext {
                dealer: Some(&mut Dealer::default()),
                units: Some(&twin_units),
                stress_scales: Some(&clone_named_orphan),
                ..Default::default()
            },
        )
        .unwrap_err(),
        "the circuit has no module of cards ledare_cards__inverter__dut, which has a scale of the estimate of the stress"
    );
    let only_clone_name = HashMap::from([("ledare_cards__inverter__dut".into(), 1.0)]);
    assert!(
        netlister::circuit(
            &twin_gf,
            Some(&gf),
            &mut CircuitContext {
                dealer: Some(&mut Dealer::default()),
                units: Some(&twin_units),
                stress_scales: Some(&only_clone_name),
                ..Default::default()
            },
        )
        .unwrap_err()
        .contains(
            "ledare_cards__inverter__dut: X0 is an instance of a MOSFET of the PDK's classes without a scale"
        )
    );

    // 4. Gradient + Monte Carlo + stress_scale combined on a multi-placed Cards module:
    // every copy receives its gradient shift, stress scale, and independent draws.
    let grad = nmos_grad(10.0);
    let places = vec![(
        "inverter".into(),
        vec![
            place("MN", Polarity::Nmos, 1000.0, 0.0, "X0"),
            place("MP", Polarity::Pmos, 0.0, 0.0, "X1"),
        ],
    )];
    let half_scale = HashMap::from([("inverter".into(), 0.5)]);
    let mut grad_mc_dealer = Dealer::default();
    let grad_mc_spice = netlister::circuit(
        &twin_gf,
        Some(&gf),
        &mut CircuitContext {
            gradient: Some(&grad),
            places: Some(&places),
            dealer: Some(&mut grad_mc_dealer),
            units: Some(&twin_units),
            stress_scales: Some(&half_scale),
            ..Default::default()
        },
    )
    .expect("twin cards grad + mc + stress");
    assert!(grad_mc_spice.contains(".subckt ledare_cards__inverter__dut a y vdd vss\n"));
    assert!(grad_mc_spice.contains(".subckt ledare_cards__inverter__twin a y vdd vss\n"));
    assert_eq!(
        grad_mc_spice
            .matches("VX0_gradient a X0_gradient_gate DC 1e-05\n")
            .count(),
        2
    );
    assert_eq!(
        grad_mc_spice
            .matches("X0 y X0_gradient_gate vss vss nfet_03v3 w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7 ledare_stress=0.5 mm_mis_k=")
            .count(),
        2
    );
    assert_eq!(grad_mc_dealer.draws.len(), 8);
    assert_eq!(grad_mc_dealer.draws[1].units, vec!["dut/MN#0:mis_vth"]);
    assert_eq!(grad_mc_dealer.draws[5].units, vec!["twin/MN#0:mis_vth"]);

    // 5. Multi-placed Cards module with declined mismatch estimate stays nominal
    // and records the declined estimate.
    let mut twin_res = twin_gf.clone();
    set_external_inverter(
        &mut twin_res,
        concat!(
            ".subckt inverter a y vdd vss\n",
            "XR0 y vss vss ppolyf_u_1k r_width=1e-06 r_length=1e-05\n",
            ".ends\n",
        ),
    );
    let res_units = HashMap::from([(
        "inverter".into(),
        vec![Unit {
            instance: "XR0".into(),
            device: "R".into(),
            index: 0,
            cell: "ppolyf_u_1k".into(),
        }],
    )]);
    let declined = Estimated {
        name: "estimated_resistor_mismatch".into(),
        cell: "ppolyf_u_1k".into(),
        parameter: "r_rsh0".into(),
        parallel: "par".into(),
        scale: None,
    };
    let mut dec_dealer = Dealer::default();
    let dec_spice = netlister::circuit(
        &twin_res,
        Some(&gf),
        &mut CircuitContext {
            dealer: Some(&mut dec_dealer),
            units: Some(&res_units),
            estimated: &[declined],
            ..Default::default()
        },
    )
    .expect("twin cards declined estimate");
    assert_eq!(
        dec_spice
            .matches("XR0 y vss vss ppolyf_u_1k r_width=1e-06 r_length=1e-05\n")
            .count(),
        2
    );
    assert!(dec_dealer.draws.is_empty());
    assert_eq!(
        dec_dealer.estimates,
        BTreeSet::from(["estimated_resistor_mismatch".into()])
    );

    // 6. Generated Cards clones use the `ledare_cards__` prefix so even a Cards
    // module named `sky130_fd_pr` placed at `nfet_01v8` and `nfet_01v8_lvt`
    // (where `<module>__<path>` would shadow an allowlisted PDK cell or a
    // model-only PDK subcircuit) compiles and flattens noise devices cleanly.
    let sky_devs = load_devices("SKY130A_CELL_DEVICES");
    let mut pdk_prefix_cards = inverter_package();
    pdk_prefix_cards.modules[0].name = "sky130_fd_pr".into();
    if let Some(module::Body::Netlist(tb)) = &mut pdk_prefix_cards.modules[1].body {
        tb.instances[0].name = "nfet_01v8".into();
        tb.instances[0].module = "sky130_fd_pr".into();
        let second = Instance {
            name: "nfet_01v8_lvt".into(),
            module: "sky130_fd_pr".into(),
            connections: tb.instances[0].connections.clone(),
            ..Default::default()
        };
        tb.instances.push(second);
    }
    pdk_prefix_cards.modules[0].body = Some(module::Body::Cards(Box::new(
        circuit_cards_testing::cards(concat!(
            ".subckt sky130_fd_pr a y vdd vss\n",
            "X0 y a vss vss sky130_fd_pr__nfet_01v8 w=0.42 l=0.15\n",
            "X1 y a vdd vdd sky130_fd_pr__pfet_01v8 w=1.26 l=0.15\n",
            ".ends sky130_fd_pr\n",
        )),
    )));
    let pdk_prefix_units = HashMap::from([(
        "sky130_fd_pr".into(),
        vec![
            Unit {
                instance: "X0".into(),
                device: "MN".into(),
                index: 0,
                cell: "sky130_fd_pr__nfet_01v8".into(),
            },
            Unit {
                instance: "X1".into(),
                device: "MP".into(),
                index: 0,
                cell: "sky130_fd_pr__pfet_01v8".into(),
            },
        ],
    )]);
    let mut pdk_prefix_dealer = Dealer::default();
    let mut pdk_prefix_devices = Vec::new();
    let pdk_prefix_spice = netlister::circuit(
        &pdk_prefix_cards,
        Some(&sky),
        &mut CircuitContext {
            dealer: Some(&mut pdk_prefix_dealer),
            units: Some(&pdk_prefix_units),
            devices: Some(&mut pdk_prefix_devices),
            cell_devices: Some(&sky_devs),
            ..Default::default()
        },
    )
    .expect("ledare_cards__ prefix avoids PDK subcircuit collisions");
    assert!(
        pdk_prefix_spice.contains(".subckt ledare_cards__sky130_fd_pr__nfet_01v8 a y vdd vss\n")
    );
    assert!(
        pdk_prefix_spice
            .contains(".subckt ledare_cards__sky130_fd_pr__nfet_01v8_lvt a y vdd vss\n")
    );
    assert!(!pdk_prefix_spice.contains(".subckt sky130_fd_pr__nfet_01v8 "));
    assert!(!pdk_prefix_spice.contains(".subckt sky130_fd_pr__nfet_01v8_lvt "));
    assert_eq!(pdk_prefix_dealer.draws.len(), 16);
    assert!(
        pdk_prefix_devices
            .iter()
            .any(|d| d.starts_with("m.xnfet_01v8.x0."))
    );
    assert!(
        pdk_prefix_devices
            .iter()
            .any(|d| d.starts_with("m.xnfet_01v8_lvt.x0."))
    );

    // 7. Generated Netlist clones colliding case-insensitively with a PDK
    // subcircuit in the descriptor/mismatch vocabulary are refused before
    // writing the deck or flattening noise devices.
    for inst_name in ["nfet_01v8", "NFET_01V8"] {
        let mut pdk_clash = inverter_package();
        pdk_clash.modules[0].name = "sky130_fd_pr".into();
        if let Some(module::Body::Netlist(tb)) = &mut pdk_clash.modules[1].body {
            tb.instances[0].name = inst_name.into();
            tb.instances[0].module = "sky130_fd_pr".into();
            let second = Instance {
                name: "twin".into(),
                module: "sky130_fd_pr".into(),
                connections: tb.instances[0].connections.clone(),
                ..Default::default()
            };
            tb.instances.push(second);
        }
        let mut devices_out = Vec::new();
        let err = netlister::circuit(
            &pdk_clash,
            Some(&sky),
            &mut CircuitContext {
                dealer: Some(&mut Dealer::default()),
                devices: Some(&mut devices_out),
                cell_devices: Some(&sky_devs),
                ..Default::default()
            },
        )
        .unwrap_err();
        assert_eq!(
            err,
            format!(
                "sky130_fd_pr at {inst_name} would be sky130_fd_pr__{inst_name}, a subcircuit of the PDK"
            )
        );
    }

    // 8. Direct `flattened` refuses recursive subcircuit instantiation instead
    // of overflowing the stack.
    let cyclic_pkg = Package {
        top: "tb".into(),
        modules: vec![
            Module {
                name: "self_loop".into(),
                ..Default::default()
            },
            Module {
                name: "tb".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let cyclic_written: HashMap<String, Vec<(String, String)>> = HashMap::from([
        (
            "tb".to_string(),
            vec![("XU1".to_string(), "self_loop".to_string())],
        ),
        (
            "self_loop".to_string(),
            vec![("X0".to_string(), "self_loop".to_string())],
        ),
    ]);
    assert_eq!(
        netlister::flattened(&cyclic_pkg, &cyclic_written, &HashMap::new()).unwrap_err(),
        "subcircuit self_loop instantiates itself recursively"
    );
}

#[test]
fn added_and_estimated_and_declined_mismatch() {
    let gf = load_pdk("GF180MCUD_PDK");

    // 1. Added mismatch (`cap_mim_2f0fF`): writes `par=4` only under mismatch.
    let mut cap_pkg = inverter_package();
    if let Some(module::Body::Netlist(inv)) = &mut cap_pkg.modules[0].body {
        inv.devices = vec![Device {
            name: "C".into(),
            kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
                a: "y".into(),
                b: "vss".into(),
                cell: gf.capacitor_classes[0].cell.clone(),
                width_nm: 5000,
                length_nm: 5000,
                multiplier: 4,
                ..Default::default()
            }))),
            ..Default::default()
        }];
    }
    let mut dealer = Dealer::default();
    let cap_mc = netlister::circuit(
        &cap_pkg,
        Some(&gf),
        &mut CircuitContext {
            dealer: Some(&mut dealer),
            ..Default::default()
        },
    )
    .expect("added cap");
    assert!(cap_mc.contains(" m=4 mm_c_c0={ledare_sign*ledare_mm_0} par=4\n"));
    assert_eq!(
        dealer.draws[0].units,
        vec![
            "dut/C#0:c_c0",
            "dut/C#1:c_c0",
            "dut/C#2:c_c0",
            "dut/C#3:c_c0"
        ]
    );
    assert_eq!(dealer.added, BTreeSet::from(["cap_mim_2f0fF".into()]));
    assert!(dealer.estimates.is_empty());
    let cap_nom = netlister::circuit(&cap_pkg, Some(&gf), &mut CircuitContext::default()).unwrap();
    assert!(!cap_nom.contains("par="));

    // 2. Estimated mismatch (`ppolyf_u_1k`), duplicate refusal, and declined handling.
    let mut res_pkg = inverter_package();
    if let Some(module::Body::Netlist(inv)) = &mut res_pkg.modules[0].body {
        inv.devices = vec![Device {
            name: "R".into(),
            kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
                a: "y".into(),
                b: "vss".into(),
                body: "vss".into(),
                cell: "ppolyf_u_1k".into(),
                width_nm: 1000,
                length_nm: 10000,
                multiplier: 3,
                ..Default::default()
            }))),
            ..Default::default()
        }];
    }
    let est = Estimated {
        name: "estimated_resistor_mismatch".into(),
        cell: "ppolyf_u_1k".into(),
        parameter: "r_rsh0".into(),
        parallel: "par".into(),
        scale: Some(3.47e-8),
    };
    let mut res_dealer = Dealer::default();
    let res_mc = netlister::circuit(
        &res_pkg,
        Some(&gf),
        &mut CircuitContext {
            dealer: Some(&mut res_dealer),
            estimated: std::slice::from_ref(&est),
            ..Default::default()
        },
    )
    .expect("estimated res");
    assert!(res_mc.contains(" m=3 mm_r_rsh0={ledare_sign*3.47e-08*ledare_mm_0} par=3\n"));
    assert_eq!(
        res_dealer.estimates,
        BTreeSet::from(["estimated_resistor_mismatch".into()])
    );
    assert!(res_dealer.added.is_empty());

    // Already-varying cell cannot be estimated.
    let dup_est = Estimated {
        name: "estimated_x".into(),
        cell: "nfet_03v3".into(),
        parameter: "mis_vth".into(),
        parallel: "par".into(),
        scale: Some(1e-8),
    };
    assert_eq!(
        netlister::circuit(
            &res_pkg,
            Some(&gf),
            &mut CircuitContext {
                dealer: Some(&mut Dealer::default()),
                estimated: &[dup_est],
                ..Default::default()
            },
        )
        .unwrap_err(),
        "estimated_x estimates the mismatch of nfet_03v3, which another mismatch varies already"
    );

    // Declined schematic estimate: identical netlist to no-estimate, recorded only when placed.
    let declined = Estimated {
        scale: None,
        ..est.clone()
    };
    let mut dec_dealer = Dealer::default();
    let dec_spice = netlister::circuit(
        &res_pkg,
        Some(&gf),
        &mut CircuitContext {
            dealer: Some(&mut dec_dealer),
            estimated: std::slice::from_ref(&declined),
            ..Default::default()
        },
    )
    .expect("declined");
    let plain_spice = netlister::circuit(
        &res_pkg,
        Some(&gf),
        &mut CircuitContext {
            dealer: Some(&mut Dealer::default()),
            ..Default::default()
        },
    )
    .expect("plain");
    assert_eq!(dec_spice, plain_spice);
    assert_eq!(
        dec_dealer.estimates,
        BTreeSet::from(["estimated_resistor_mismatch".into()])
    );
    assert!(dec_dealer.draws.is_empty());

    // Unplaced orphan module with declined cell is NOT noted in `dealer.estimates`.
    let mut orphan_pkg = res_pkg.clone();
    let mut orphan = orphan_pkg.modules[0].clone();
    orphan.name = "unplaced".into();
    orphan_pkg.modules.push(orphan);
    if let Some(module::Body::Netlist(inv)) = &mut orphan_pkg.modules[0].body {
        inv.devices.clear();
    }
    let mut orphan_dealer = Dealer::default();
    netlister::circuit(
        &orphan_pkg,
        Some(&gf),
        &mut CircuitContext {
            dealer: Some(&mut orphan_dealer),
            estimated: std::slice::from_ref(&declined),
            ..Default::default()
        },
    )
    .expect("orphan declined");
    assert!(orphan_dealer.estimates.is_empty());

    // Extracted declined estimate: noted when a unit is present, NOT for dummies alone.
    set_external_inverter(
        &mut res_pkg,
        concat!(
            ".subckt inverter a y vdd vss\n",
            "XR0 y vss vss ppolyf_u_1k r_width=1e-06 r_length=1e-05\n",
            "XR1 vss vss vss ppolyf_u_1k r_width=1e-06 r_length=1e-05\n",
            ".ends\n",
        ),
    );
    let one_unit = HashMap::from([(
        "inverter".into(),
        vec![Unit {
            instance: "XR0".into(),
            device: "R".into(),
            index: 0,
            cell: "ppolyf_u_1k".into(),
        }],
    )]);
    let no_units: HashMap<String, Vec<Unit>> = HashMap::from([("inverter".into(), vec![])]);
    for (u, expected_est) in [
        (
            &one_unit,
            BTreeSet::from(["estimated_resistor_mismatch".into()]),
        ),
        (&no_units, BTreeSet::new()),
    ] {
        let mut d = Dealer::default();
        let s = netlister::circuit(
            &res_pkg,
            Some(&gf),
            &mut CircuitContext {
                dealer: Some(&mut d),
                units: Some(u),
                estimated: std::slice::from_ref(&declined),
                ..Default::default()
            },
        )
        .expect("extracted declined");
        assert_eq!(d.estimates, expected_est);
        assert!(s.contains("XR0 y vss vss ppolyf_u_1k r_width=1e-06 r_length=1e-05\n"));
    }
}

#[test]
fn flattened_noise_devices_schematic_and_extracted() {
    let sky = load_pdk("SKY130A_PDK");
    let sky_devs = load_devices("SKY130A_CELL_DEVICES");
    let gf = load_pdk("GF180MCUD_PDK");
    let gf_devs = load_devices("GF180MCUD_CELL_DEVICES");

    // Hierarchical schematic buffer -> 2 inverters -> SKY130 MOSFETs + top V sources.
    let pkg = buffer_of_two_inverters();
    let mut devices = Vec::new();
    netlister::circuit(
        &pkg,
        Some(&sky),
        &mut CircuitContext {
            devices: Some(&mut devices),
            cell_devices: Some(&sky_devs),
            ..Default::default()
        },
    )
    .expect("flattened schematic");
    assert!(devices.contains(&"m.xdut.xx1.xmn.msky130_fd_pr__nfet_01v8".to_string()));
    assert!(devices.contains(&"m.xdut.xx2.xmp.msky130_fd_pr__pfet_01v8".to_string()));
    assert!(devices.contains(&"vvdd".to_string()));
    assert!(devices.contains(&"vvin".to_string()));

    // Extracted GF180MCU module with a subcircuit name differing from module name,
    // an X MOSFET, a D diode, and parasitic R/C cards (R/C must be excluded!).
    let mut ext_pkg = inverter_package();
    set_external_inverter(
        &mut ext_pkg,
        concat!(
            ".subckt inv_subckt a y vdd vss\n",
            "X0 y a vss vss nfet_03v3 w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7\n",
            "D1 vss y diode_nd2ps_03v3 pj=4u area=1p\n",
            "R0 a y 1000\n",
            "C0 y vss 1f\n",
            ".ends inv_subckt\n",
        ),
    );
    let scales = HashMap::from([("inverter".into(), 1.0)]);
    let mut ext_devices = Vec::new();
    netlister::circuit(
        &ext_pkg,
        Some(&gf),
        &mut CircuitContext {
            stress_scales: Some(&scales),
            devices: Some(&mut ext_devices),
            cell_devices: Some(&gf_devs),
            ..Default::default()
        },
    )
    .expect("flattened extracted");
    assert!(ext_devices.iter().any(|d| d.starts_with("m.xdut.x0.")));
    assert!(ext_devices.contains(&"d.xdut.d1".to_string()));
    assert!(
        !ext_devices
            .iter()
            .any(|d| d.contains("r0") || d.contains("c0"))
    );
    assert!(ext_devices.contains(&"vvdd".to_string()));
    assert!(ext_devices.contains(&"vvin".to_string()));
}

/// Replaces `ledare/sim/compile/compare_test.py::test_mismatch_evaluates_all_fixtures_and_restored_resistor_with_declined_estimate`
/// (line 1339): a GF180MCU `ppolyf_u` resistor with `restored` mismatch still
/// deals a draw for every seed beside a separately declined estimate
/// (`ppolyf_u_1k`), and stays out of `Dealer.added`.
#[test]
fn restored_resistor_mismatch_beside_declined_estimate() {
    let gf = load_pdk("GF180MCUD_PDK");
    let mut pkg = inverter_package();
    if let Some(module::Body::Netlist(inv)) = &mut pkg.modules[0].body {
        inv.devices = vec![
            Device {
                name: "R_DECL".into(),
                kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
                    a: "a".into(),
                    b: "y".into(),
                    body: "vss".into(),
                    cell: "ppolyf_u_1k".into(),
                    width_nm: 1000,
                    length_nm: 5000,
                    multiplier: 1,
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Device {
                name: "R_REST".into(),
                kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
                    a: "y".into(),
                    b: "vss".into(),
                    body: "vss".into(),
                    cell: "ppolyf_u".into(),
                    width_nm: 1000,
                    length_nm: 5000,
                    multiplier: 2,
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ];
    }
    let declined = Estimated {
        name: "estimated_resistor_mismatch".into(),
        cell: "ppolyf_u_1k".into(),
        parameter: "r_rsh0".into(),
        parallel: "par".into(),
        scale: None,
    };

    let mut dealer = Dealer::default();
    let mc_circuit = netlister::circuit(
        &pkg,
        Some(&gf),
        &mut CircuitContext {
            dealer: Some(&mut dealer),
            estimated: std::slice::from_ref(&declined),
            ..Default::default()
        },
    )
    .expect("restored resistor beside declined estimate");
    assert_eq!(
        mc_circuit,
        concat!(
            ".subckt inverter a y vdd vss\n",
            "XR_DECL a y vss ppolyf_u_1k r_width=1u r_length=5u m=1\n",
            "XR_REST y vss vss ppolyf_u r_width=1u r_length=5u m=2 ",
            "mm_mis_r={ledare_sign*ledare_mm_0} par=2\n",
            ".ends inverter\n",
            "\n",
            "* testbench inverter_tb\n",
            "Xdut in out vdd 0 inverter\n",
            "VVDD vdd 0 DC 1.8\n",
            "VVIN in 0 DC 0.0 AC 1.0 0.0\n",
        )
    );
    assert_eq!(
        dealer.draws,
        vec![crate::mismatch::Draw {
            parameter: "ledare_mm_0".into(),
            units: vec!["dut/R_REST#0:mis_r".into(), "dut/R_REST#1:mis_r".into(),],
        }]
    );
    assert_eq!(
        dealer.estimates,
        BTreeSet::from(["estimated_resistor_mismatch".into()])
    );
    assert_eq!(dealer.added, BTreeSet::new());

    // Literal seed-1 and seed-2 draw values recorded from Python's
    // `ledare.sim.netlister` / `ledare.sim.mismatch.Draw.value` at main
    // commit 80b087723fe6608e6b5b79f70e36e302ab79fc0a.
    let v1 = dealer.draws[0].value(1);
    let v2 = dealer.draws[0].value(2);
    assert_eq!(v1.to_bits(), (-1.79855891741_f64).to_bits());
    assert_eq!(v1.to_bits(), 0xbffcc6e5b7234827_u64);
    assert_eq!(v2.to_bits(), (-0.294332839413_f64).to_bits());
    assert_eq!(v2.to_bits(), 0xbfd2d65967dabadb_u64);

    // Without the restored resistor (declined estimate alone), zero draws are
    // dealt and `estimates` still records the declined estimate.
    let mut declined_only_pkg = pkg;
    if let Some(module::Body::Netlist(inv)) = &mut declined_only_pkg.modules[0].body {
        inv.devices.truncate(1);
    }
    let mut declined_dealer = Dealer::default();
    let declined_circuit = netlister::circuit(
        &declined_only_pkg,
        Some(&gf),
        &mut CircuitContext {
            dealer: Some(&mut declined_dealer),
            estimated: std::slice::from_ref(&declined),
            ..Default::default()
        },
    )
    .expect("declined only");
    assert_eq!(
        declined_circuit,
        concat!(
            ".subckt inverter a y vdd vss\n",
            "XR_DECL a y vss ppolyf_u_1k r_width=1u r_length=5u m=1\n",
            ".ends inverter\n",
            "\n",
            "* testbench inverter_tb\n",
            "Xdut in out vdd 0 inverter\n",
            "VVDD vdd 0 DC 1.8\n",
            "VVIN in 0 DC 0.0 AC 1.0 0.0\n",
        )
    );
    assert!(declined_dealer.draws.is_empty());
    assert_eq!(
        declined_dealer.estimates,
        BTreeSet::from(["estimated_resistor_mismatch".into()])
    );
    assert_eq!(declined_dealer.added, BTreeSet::new());
}

/// A finger's name skips an instance's of its module that would be the
/// same in ngspice, which names both in lower case: an instance `mn_f0` of
/// an empty module beside the MOSFET MN, whose first finger would be
/// `XMN_f0`, as netlister.py wrote them on main before step 8 of
/// proposals/done/measurement_api.md deleted it.
#[test]
fn a_fingers_name_skips_an_instances_of_its_module() {
    let sky = load_pdk("SKY130A_PDK");
    let mut pkg = inverter_package();
    pkg.modules.push(Module {
        name: "empty".into(),
        kind: module::Kind::MANUFACTURABLE.into(),
        body: Some(module::Body::Netlist(Box::default())),
        ..Default::default()
    });
    let Some(module::Body::Netlist(netlist)) = &mut pkg.modules[0].body else {
        unreachable!()
    };
    netlist.instances.push(Instance {
        name: "mn_f0".into(),
        module: "empty".into(),
        ..Default::default()
    });
    let places = vec![(
        "inverter".into(),
        vec![
            place("MN", Polarity::Nmos, 1000.0, 0.0, ""),
            place("MP", Polarity::Pmos, 0.0, 0.0, ""),
        ],
    )];
    let grad = nmos_grad(10.0);
    let spice = netlister::circuit(
        &pkg,
        Some(&sky),
        &mut CircuitContext {
            gradient: Some(&grad),
            places: Some(&places),
            ..Default::default()
        },
    )
    .expect("an inverter beside an empty module");
    assert!(spice.contains("Xmn_f0  empty\n"), "{spice}");
    assert!(
        spice.contains("XMN_f0_1 y XMN_f0_1_gradient_gate vss vss "),
        "{spice}"
    );
}

/// ledare/circuit/testdata/inverter.txtpb, field for field: the package of
/// netlister_test.py's cases, whose outputs the tests below hold.
fn recorded_inverter() -> Package {
    let port = |name: &str, direction: port::Direction, role: port::Role| Port {
        name: name.into(),
        direction: direction.into(),
        role: role.into(),
        ..Default::default()
    };
    let mosfet = |name: &str, s: &str, cell: &str, polarity: CircuitPolarity, width: i64| Device {
        name: name.into(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: "y".into(),
            g: "a".into(),
            s: s.into(),
            b: s.into(),
            cell: cell.into(),
            device_class: "core".into(),
            polarity: polarity.into(),
            finger_width_nm: width,
            length_nm: 150,
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let source = |name: &str, p: &str, value: SourceValue| Device {
        name: name.into(),
        kind: Some(device::Kind::VoltageSource(Box::new(VoltageSource {
            p: p.into(),
            n: "gnd".into(),
            value: buffa::MessageField::some(value),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let inverter = Module {
        name: "inverter".into(),
        kind: module::Kind::MANUFACTURABLE.into(),
        ports: vec![
            port("a", port::Direction::INPUT, port::Role::SIGNAL),
            port("y", port::Direction::OUTPUT, port::Role::SIGNAL),
            port("vdd", port::Direction::INOUT, port::Role::SUPPLY),
            port("vss", port::Direction::INOUT, port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["a".into(), "vdd".into(), "vss".into(), "y".into()],
            devices: vec![
                mosfet(
                    "MN",
                    "vss",
                    "sky130_fd_pr__nfet_01v8",
                    CircuitPolarity::NMOS,
                    420,
                ),
                mosfet(
                    "MP",
                    "vdd",
                    "sky130_fd_pr__pfet_01v8",
                    CircuitPolarity::PMOS,
                    1260,
                ),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let bench = Module {
        name: "inverter_tb".into(),
        kind: module::Kind::TESTBENCH.into(),
        ports: vec![port("gnd", port::Direction::INOUT, port::Role::GROUND)],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["gnd".into(), "in".into(), "out".into(), "vdd".into()],
            instances: vec![Instance {
                name: "dut".into(),
                module: "inverter".into(),
                connections: conns(&[("a", "in"), ("vdd", "vdd"), ("vss", "gnd"), ("y", "out")]),
                ..Default::default()
            }],
            devices: vec![
                source(
                    "VDD",
                    "vdd",
                    SourceValue {
                        dc: 1.8,
                        ..Default::default()
                    },
                ),
                source(
                    "VIN",
                    "in",
                    SourceValue {
                        ac_magnitude: 1.0,
                        ..Default::default()
                    },
                ),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    Package {
        top: "inverter_tb".into(),
        modules: vec![inverter, bench],
        ..Default::default()
    }
}

/// What netlister.py wrote of `recorded_inverter()`'s testbench after the
/// inverter's subcircuit, in every case below.
const RECORDED_BENCH: &str = "* testbench inverter_tb\n\
Xdut in out vdd 0 inverter\n\
VVDD vdd 0 DC 1.8\n\
VVIN in 0 DC 0.0 AC 1.0 0.0\n";

/// The draws' units of `dealer`, in their order, by their parameters.
fn draws(dealer: &Dealer) -> Vec<(String, Vec<String>)> {
    dealer
        .draws
        .iter()
        .map(|d| (d.parameter.clone(), d.units.clone()))
        .collect()
}

/// netlister_test.py's four cases that these tests held by behaviour, each
/// on its own inputs and held to the whole text and draws that netlister.py
/// wrote of them on main (`10ba0948a`), before step 8 of
/// proposals/done/measurement_api.md deleted it: an extracted sample's units, an
/// extracted module's scale of the stress (alone, under a gradient, and in
/// a sample), and an estimate's coefficient (Ledare's and the block's own).
#[test]
fn netlister_pys_recorded_cases() {
    let sky = load_pdk("SKY130A_PDK");
    let gf = load_pdk("GF180MCUD_PDK");
    let plain = netlister::circuit(
        &recorded_inverter(),
        Some(&sky),
        &mut CircuitContext::default(),
    )
    .expect("the recorded inverter");
    assert_eq!(
        plain,
        format!(
            ".subckt inverter a y vdd vss\n\
             XMN y a vss vss sky130_fd_pr__nfet_01v8 w=0.42 l=0.15 nf=1 m=1 ad=0.1113 pd=1.37 as=0.1113 ps=1.37 mult=1\n\
             XMP y a vdd vdd sky130_fd_pr__pfet_01v8 w=1.26 l=0.15 nf=1 m=1 ad=0.3339 pd=3.05 as=0.3339 ps=3.05 mult=1\n\
             .ends inverter\n\n{RECORDED_BENCH}"
        )
    );

    // An extracted sample's units.
    let mut units_pkg = recorded_inverter();
    set_external_inverter(
        &mut units_pkg,
        ".subckt inverter a y vdd vss\n\
         X0 y a.t1 vss.t0 vss.t3 sky130_fd_pr__nfet_01v8 w=0.42 l=0.15\n\
         X1 vdd.t2 a.t0 y.t1 vdd.t1 sky130_fd_pr__pfet_01v8 w=1.26 l=0.15\n\
         X2 vss vss vss vss sky130_fd_pr__nfet_01v8 w=0.42 l=0.15\n\
         R0 a a.t0 2.0\n\
         .ends inverter\n",
    );
    let unit = |instance: &str, device: &str, cell: &str| Unit {
        instance: instance.into(),
        device: device.into(),
        index: 0,
        cell: cell.into(),
    };
    let units = HashMap::from([(
        "inverter".to_string(),
        vec![
            unit("X0", "MN", "sky130_fd_pr__nfet_01v8"),
            unit("X1", "MP", "sky130_fd_pr__pfet_01v8"),
        ],
    )]);
    let mut dealer = Dealer::default();
    let spice = netlister::circuit(
        &units_pkg,
        Some(&sky),
        &mut CircuitContext {
            dealer: Some(&mut dealer),
            units: Some(&units),
            ..Default::default()
        },
    )
    .expect("an extracted sample");
    assert_eq!(
        spice,
        format!(
            ".subckt inverter a y vdd vss\n\
             X0 y a.t1 vss.t0 vss.t3 sky130_fd_pr__nfet_01v8 w=0.42 l=0.15 mm_nfactor={{ledare_sign*ledare_mm_0}} mm_toxe={{ledare_sign*ledare_mm_1}} mm_voff={{ledare_sign*ledare_mm_2}} mm_vth0={{ledare_sign*ledare_mm_3}}\n\
             X1 vdd.t2 a.t0 y.t1 vdd.t1 sky130_fd_pr__pfet_01v8 w=1.26 l=0.15 mm_nfactor={{ledare_sign*ledare_mm_4}} mm_toxe={{ledare_sign*ledare_mm_5}} mm_voff={{ledare_sign*ledare_mm_6}} mm_vth0={{ledare_sign*ledare_mm_7}}\n\
             X2 vss vss vss vss sky130_fd_pr__nfet_01v8 w=0.42 l=0.15\n\
             R0 a a.t0 2.0\n\
             .ends\n\n{RECORDED_BENCH}"
        )
    );
    let parameters = ["nfactor", "toxe", "voff", "vth0"];
    let expected: Vec<(String, Vec<String>)> = ["MN", "MP"]
        .iter()
        .flat_map(|device| {
            parameters
                .iter()
                .map(move |p| format!("dut/{device}#0:{p}"))
        })
        .enumerate()
        .map(|(k, unit)| (format!("ledare_mm_{k}"), vec![unit]))
        .collect();
    assert_eq!(draws(&dealer), expected);
    assert!(dealer.estimates.is_empty() && dealer.added.is_empty());

    // An extracted module's scale of the stress.
    let mut stressed_pkg = recorded_inverter();
    set_external_inverter(
        &mut stressed_pkg,
        ".subckt inverter a y vdd vss\n\
         X0 y a vss vss nfet_03v3 w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7\n\
         X1 y a vdd vdd pfet_03v3 w=2e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7\n\
         R0 a y 2.0\n\
         .ends inverter\n",
    );
    let stressed = |x0: &str, scale: &str, gradient: &str| {
        format!(
            ".subckt inverter a y vdd vss\n\
             {x0}{gradient}\n\
             X1 y a vdd vdd pfet_03v3 w=2e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7 ledare_stress={scale}\n\
             R0 a y 2.0\n\
             .ends\n\n{RECORDED_BENCH}"
        )
    };
    let scales = |scale: f64| HashMap::from([("inverter".to_string(), scale)]);
    let half = scales(0.5);
    assert_eq!(
        netlister::circuit(
            &stressed_pkg,
            Some(&gf),
            &mut CircuitContext {
                stress_scales: Some(&half),
                ..Default::default()
            },
        )
        .expect("an extracted module at 0.5"),
        stressed(
            "X0 y a vss vss nfet_03v3 w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7 ledare_stress=0.5",
            "0.5",
            "",
        )
    );
    let none = scales(0.0);
    let grad = nmos_grad(10.0);
    let places = vec![(
        "inverter".to_string(),
        vec![place("MN", Polarity::Nmos, 1000.0, 0.0, "X0")],
    )];
    assert_eq!(
        netlister::circuit(
            &stressed_pkg,
            Some(&gf),
            &mut CircuitContext {
                gradient: Some(&grad),
                places: Some(&places),
                stress_scales: Some(&none),
                ..Default::default()
            },
        )
        .expect("an extracted module under a gradient"),
        stressed(
            "X0 y X0_gradient_gate vss vss nfet_03v3 w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7 ledare_stress=0.0",
            "0.0",
            "\nVX0_gradient a X0_gradient_gate DC 1e-05",
        )
    );
    let whole = scales(1.0);
    let finger = HashMap::from([("inverter".to_string(), vec![unit("X0", "MN", "nfet_03v3")])]);
    let mut dealer = Dealer::default();
    assert_eq!(
        netlister::circuit(
            &stressed_pkg,
            Some(&gf),
            &mut CircuitContext {
                dealer: Some(&mut dealer),
                units: Some(&finger),
                stress_scales: Some(&whole),
                ..Default::default()
            },
        )
        .expect("an extracted module in a sample"),
        stressed(
            "X0 y a vss vss nfet_03v3 w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7 ledare_stress=1.0 mm_mis_k={ledare_sign*ledare_mm_0} mm_mis_vth={ledare_sign*ledare_mm_1}",
            "1.0",
            "",
        )
    );
    assert_eq!(
        draws(&dealer),
        vec![
            (
                "ledare_mm_0".to_string(),
                vec!["dut/MN#0:mis_k".to_string()]
            ),
            (
                "ledare_mm_1".to_string(),
                vec!["dut/MN#0:mis_vth".to_string()]
            ),
        ]
    );

    // An estimate's coefficient, Ledare's and the block's own.
    let mut resistor_pkg = recorded_inverter();
    let Some(module::Body::Netlist(netlist)) = &mut resistor_pkg.modules[0].body else {
        unreachable!()
    };
    netlist.devices = vec![Device {
        name: "R".into(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: "y".into(),
            b: "vss".into(),
            body: "vss".into(),
            cell: "ppolyf_u_1k".into(),
            width_nm: 1000,
            length_nm: 10000,
            multiplier: 3,
            ..Default::default()
        }))),
        ..Default::default()
    }];
    for (scale, written) in [(3.47e-8, "3.47e-08"), (2.5e-8, "2.5e-08")] {
        let estimated = [Estimated {
            name: "estimated_resistor_mismatch".into(),
            cell: "ppolyf_u_1k".into(),
            parameter: "r_rsh0".into(),
            parallel: "par".into(),
            scale: Some(scale),
        }];
        let mut dealer = Dealer::default();
        assert_eq!(
            netlister::circuit(
                &resistor_pkg,
                Some(&gf),
                &mut CircuitContext {
                    dealer: Some(&mut dealer),
                    estimated: &estimated,
                    ..Default::default()
                },
            )
            .expect("an estimated resistor"),
            format!(
                ".subckt inverter a y vdd vss\n\
                 XR y vss vss ppolyf_u_1k r_width=1u r_length=10u m=3 mm_r_rsh0={{ledare_sign*{written}*ledare_mm_0}} par=3\n\
                 .ends inverter\n\n{RECORDED_BENCH}"
            )
        );
        assert_eq!(
            draws(&dealer),
            vec![(
                "ledare_mm_0".to_string(),
                (0..3).map(|i| format!("dut/R#{i}:r_rsh0")).collect()
            )]
        );
        assert_eq!(
            dealer.estimates,
            BTreeSet::from(["estimated_resistor_mismatch".to_string()])
        );
        assert!(dealer.added.is_empty());
    }
}

/// A PDK's cells are named apart in ASCII's case alone, as ngspice folds a
/// name: a cell `leafK` of a Kelvin sign, which Unicode folds to `k`, is
/// another than `leafk`, and each keeps its own devices, which a noise
/// analysis's totals name (`netlister::flattened`).
#[test]
fn a_pdks_cells_differ_in_ascii_case_alone() {
    let kelvin = "leaf\u{212A}";
    let message = CellDevices {
        cells: vec![
            SubcircuitDevices {
                cell: "leafk".to_string(),
                devices: vec!["m0".to_string()],
                ..Default::default()
            },
            SubcircuitDevices {
                cell: kelvin.to_string(),
                devices: vec!["m1".to_string()],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    for map in [
        crate::deck::cell_devices_map(&message),
        load_cell_devices(&message),
    ] {
        assert_eq!(map.len(), 2);
        assert_eq!(map["leafk"], ["m0"]);
        assert_eq!(map[kelvin], ["m1"]);
    }
    let package = Package {
        top: "tb".to_string(),
        modules: vec![Module {
            name: "tb".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let written: HashMap<String, Vec<(String, String)>> = HashMap::from([(
        "tb".to_string(),
        vec![
            ("XU1".to_string(), "leafk".to_string()),
            ("XU2".to_string(), kelvin.to_string()),
        ],
    )]);
    assert_eq!(
        netlister::flattened(&package, &written, &load_cell_devices(&message)).unwrap(),
        ["m.xu1.m0", "m.xu2.m1"]
    );
}

/// `package` netlisted as a Monte Carlo sample on `pdk` under `mask`, with
/// the extracted modules' `units` and the block's `estimated` mismatches: its
/// text, or why not, and its dealer.
fn masked(
    package: &Package,
    pdk: &Process,
    mask: Option<&MismatchMask>,
    units: Option<&HashMap<String, Vec<Unit>>>,
    estimated: &[Estimated],
) -> (Result<String, String>, Dealer) {
    let mut dealer = Dealer::default();
    let text = netlister::circuit(
        package,
        Some(pdk),
        &mut CircuitContext {
            dealer: Some(&mut dealer),
            units,
            estimated,
            mask,
            ..Default::default()
        },
    );
    (text, dealer)
}

/// `text` with each deck parameter of a draw unnumbered, `ledare_mm_#`: a
/// mask that leaves a device out numbers the draws after it otherwise.
fn unnumbered(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("ledare_mm_") {
        out.push_str(&rest[..at]);
        out.push_str("ledare_mm_#");
        rest = rest[at + "ledare_mm_".len()..].trim_start_matches(|c: char| c.is_ascii_digit());
    }
    out.push_str(rest);
    out
}

fn only(paths: &[&str]) -> MismatchMask {
    MismatchMask::Only(paths.iter().map(|path| (*path).to_string()).collect())
}

fn without(paths: &[&str]) -> MismatchMask {
    MismatchMask::Without(paths.iter().map(|path| (*path).to_string()).collect())
}

/// Each device that a mask selects draws what the sample without a mask
/// deals it, unit for unit and so bit for bit at every seed; one that it
/// leaves out draws nothing, and every module placed more than once keeps
/// its copy (proposals/mismatch_budget.md, "Netlister, `par`, provenance, and
/// stress read-back").
#[test]
fn a_mask_deals_its_devices_the_draws_of_the_sample_without_one() {
    let sky = load_pdk("SKY130A_PDK");
    let mut pkg = buffer_of_two_inverters();
    if let Some(module::Body::Netlist(inv)) = &mut pkg.modules[0].body
        && let Some(device::Kind::Mosfet(mn)) = &mut inv.devices[0].kind
    {
        mn.fingers = 2;
    }
    let (full, full_dealer) = masked(&pkg, &sky, None, None, &[]);
    let full = full.expect("no mask");
    assert_eq!(full_dealer.draws.len(), 16);
    let units_of = |dealer: &Dealer| -> Vec<Vec<String>> {
        dealer.draws.iter().map(|draw| draw.units.clone()).collect()
    };
    let full_units = units_of(&full_dealer);
    for (mask, devices) in [
        (only(&["dut/X1"]), vec!["dut/X1/MN", "dut/X1/MP"]),
        (only(&["dut/X2/MP"]), vec!["dut/X2/MP"]),
        (
            without(&["dut/X1/MN"]),
            vec!["dut/X1/MP", "dut/X2/MN", "dut/X2/MP"],
        ),
        (
            without(&["VDD"]),
            vec!["dut/X1/MN", "dut/X1/MP", "dut/X2/MN", "dut/X2/MP"],
        ),
    ] {
        let (text, dealer) = masked(&pkg, &sky, Some(&mask), None, &[]);
        let text = text.unwrap_or_else(|e| panic!("{mask:?}: {e}"));
        // The draws of the devices that it selects, in the order of the
        // unmasked sample's, each its units.
        let expected: Vec<Vec<String>> = full_units
            .iter()
            .filter(|units| {
                devices
                    .iter()
                    .any(|device| units[0].starts_with(&format!("{device}#")))
            })
            .cloned()
            .collect();
        assert_eq!(units_of(&dealer), expected, "{mask:?}");
        for (draw, units) in dealer.draws.iter().zip(&expected) {
            let twin = full_dealer
                .draws
                .iter()
                .find(|found| found.units == *units)
                .expect("the unmasked draw");
            for seed in [1, 2, 17, 4096] {
                assert_eq!(
                    draw.value(seed).to_bits(),
                    twin.value(seed).to_bits(),
                    "{mask:?} seed {seed}"
                );
            }
        }
        // Every copy stays, whether or not it draws.
        assert!(text.contains(".subckt inverter__dut_X1 a y vdd vss\n"));
        assert!(text.contains(".subckt inverter__dut_X2 a y vdd vss\n"));
        assert_eq!(text.matches(" mm_vth0=").count(), devices.len(), "{mask:?}");
    }
    // A copy that the mask leaves out is the nominal inverter's lines.
    let (x2, _) = masked(&pkg, &sky, Some(&only(&["dut/X2"])), None, &[]);
    let x2 = x2.unwrap();
    let copy = |text: &str, name: &str| -> String {
        let start = text.find(&format!(".subckt {name} ")).expect("the copy");
        let end = start + text[start..].find(".ends").expect("its end");
        text[start..end].to_string()
    };
    assert!(!copy(&x2, "inverter__dut_X1").contains("mm_"));
    assert_eq!(
        unnumbered(&copy(&x2, "inverter__dut_X2")),
        unnumbered(&copy(&full, "inverter__dut_X2"))
    );

    // Masks that deal alike write one text: none and without every device,
    // and only of one inverter and without the other.
    let (none, none_dealer) = masked(&pkg, &sky, Some(&MismatchMask::None), None, &[]);
    let none = none.expect("none");
    assert!(none_dealer.draws.is_empty());
    assert!(!none.contains("mm_"));
    assert_eq!(
        masked(&pkg, &sky, Some(&without(&["dut"])), None, &[]).0,
        Ok(none.clone())
    );
    assert_eq!(
        masked(&pkg, &sky, Some(&without(&["dut/X1", "dut/X2"])), None, &[]).0,
        Ok(none)
    );
    assert_eq!(
        masked(&pkg, &sky, Some(&only(&["dut/X2"])), None, &[]).0,
        masked(&pkg, &sky, Some(&without(&["dut/X1"])), None, &[]).0
    );

    // `only` of no device of a cell that varies is refused: it would deal
    // nothing, as none does.
    assert_eq!(
        masked(&pkg, &sky, Some(&only(&["VDD", "VIN"])), None, &[]).0,
        Err(
            "a mismatch mask's only, VDD, VIN, selects no device of a cell that varies: a sample \
             in which no device draws is none"
                .to_string()
        )
    );
}

/// A passive that the mask leaves out keeps its `par` and draws nothing, and
/// the estimates and added mismatches that the sample rests on are those of
/// the devices that it selects, declined ones by the paths of their devices.
#[test]
fn a_masked_passive_keeps_its_par_and_its_cells_provenance_is_the_selected_devices() {
    let gf = load_pdk("GF180MCUD_PDK");
    let mut pkg = inverter_package();
    if let Some(module::Body::Netlist(inv)) = &mut pkg.modules[0].body {
        inv.devices = vec![
            Device {
                name: "C".into(),
                kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
                    a: "y".into(),
                    b: "vss".into(),
                    cell: gf.capacitor_classes[0].cell.clone(),
                    width_nm: 5000,
                    length_nm: 5000,
                    multiplier: 4,
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Device {
                name: "R".into(),
                kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
                    a: "y".into(),
                    b: "vss".into(),
                    body: "vss".into(),
                    cell: "ppolyf_u_1k".into(),
                    width_nm: 1000,
                    length_nm: 10000,
                    multiplier: 3,
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ];
    }
    let estimated = Estimated {
        name: "estimated_resistor_mismatch".into(),
        cell: "ppolyf_u_1k".into(),
        parameter: "r_rsh0".into(),
        parallel: "par".into(),
        scale: Some(3.47e-8),
    };
    let estimate = BTreeSet::from(["estimated_resistor_mismatch".to_string()]);
    let added = BTreeSet::from(["cap_mim_2f0fF".to_string()]);
    let (full, full_dealer) = masked(&pkg, &gf, None, None, std::slice::from_ref(&estimated));
    let full = full.unwrap();
    assert!(full.contains(" m=4 mm_c_c0={ledare_sign*ledare_mm_0} par=4\n"));
    assert!(full.contains(" m=3 mm_r_rsh0={ledare_sign*3.47e-08*ledare_mm_1} par=3\n"));
    assert_eq!(
        (&full_dealer.estimates, &full_dealer.added),
        (&estimate, &added)
    );

    let (left, dealer) = masked(
        &pkg,
        &gf,
        Some(&without(&["dut/C"])),
        None,
        std::slice::from_ref(&estimated),
    );
    let left = left.unwrap();
    assert!(left.contains(" m=4 par=4\n"), "{left}");
    assert!(left.contains(" m=3 mm_r_rsh0={ledare_sign*3.47e-08*ledare_mm_0} par=3\n"));
    assert_eq!(dealer.draws[0].units, full_dealer.draws[1].units);
    assert_eq!(
        (&dealer.estimates, &dealer.added),
        (&estimate, &BTreeSet::new())
    );
    // The masked text differs from the full only where the capacitor drew.
    assert_eq!(
        left,
        full.replace(" m=4 mm_c_c0={ledare_sign*ledare_mm_0} par=4", " m=4 par=4")
            .replace("ledare_mm_1}", "ledare_mm_0}")
    );

    let (none, dealer) = masked(
        &pkg,
        &gf,
        Some(&MismatchMask::None),
        None,
        std::slice::from_ref(&estimated),
    );
    let none = none.unwrap();
    assert!(none.contains(" m=4 par=4\n") && none.contains(" m=3 par=3\n"));
    assert!(dealer.estimates.is_empty() && dealer.added.is_empty());

    // A declined estimate is the sample's where a device that the mask
    // selects is of its cell, at its path; the capacitor varies, so that
    // `only` of the resistor alone would deal nothing.
    let declined = Estimated {
        scale: None,
        ..estimated.clone()
    };
    for (mask, noted) in [
        (None, estimate.clone()),
        (Some(only(&["dut/C"])), BTreeSet::new()),
        (Some(only(&["dut/C", "dut/R"])), estimate.clone()),
        (Some(without(&["dut/R"])), BTreeSet::new()),
        (Some(without(&["VDD"])), estimate.clone()),
        (Some(MismatchMask::None), BTreeSet::new()),
    ] {
        let (text, dealer) = masked(
            &pkg,
            &gf,
            mask.as_ref(),
            None,
            std::slice::from_ref(&declined),
        );
        let text = text.unwrap();
        assert_eq!(dealer.estimates, noted, "{mask:?}");
        assert!(
            text.contains(" m=3\n"),
            "{mask:?}: a declined estimate deals nothing"
        );
    }
}

/// After layout a mask selects a card by its unit's device's path under its
/// module's placement: of a module of cards placed twice, it deals one copy
/// and not the other, keeping both copies, and a unit that it leaves out
/// keeps every check of its card.
#[test]
fn a_mask_selects_an_extracted_modules_units_by_their_devices_paths() {
    let sky = load_pdk("SKY130A_PDK");
    let gf = load_pdk("GF180MCUD_PDK");
    let mut pkg = inverter_package();
    if let Some(module::Body::Netlist(tb)) = &mut pkg.modules[1].body {
        let dut = tb.instances[0].clone();
        tb.instances.push(Instance {
            name: "twin".into(),
            ..dut
        });
    }
    set_external_inverter(
        &mut pkg,
        concat!(
            ".subckt inverter a y vdd vss\n",
            "X0 y a vss vss sky130_fd_pr__nfet_01v8 w=0.42 l=0.15\n",
            "X1 y a vdd vdd sky130_fd_pr__pfet_01v8 w=1.26 l=0.15\n",
            "X2 vss vss vss vss sky130_fd_pr__nfet_01v8 w=0.42 l=0.15\n",
            ".ends inverter\n",
        ),
    );
    let units: HashMap<String, Vec<Unit>> = HashMap::from([(
        "inverter".into(),
        vec![
            Unit {
                instance: "X0".into(),
                device: "MN".into(),
                index: 0,
                cell: "sky130_fd_pr__nfet_01v8".into(),
            },
            Unit {
                instance: "X1".into(),
                device: "MP".into(),
                index: 0,
                cell: "sky130_fd_pr__pfet_01v8".into(),
            },
        ],
    )]);
    let (full, full_dealer) = masked(&pkg, &sky, None, Some(&units), &[]);
    let full = full.unwrap();
    let (twin, dealer) = masked(&pkg, &sky, Some(&only(&["twin/MP"])), Some(&units), &[]);
    let twin = twin.unwrap();
    assert!(twin.contains(".subckt ledare_cards__inverter__dut a y vdd vss\n"));
    assert!(twin.contains(".subckt ledare_cards__inverter__twin a y vdd vss\n"));
    assert_eq!(twin.matches("mm_vth0=").count(), 1);
    assert_eq!(
        dealer
            .draws
            .iter()
            .map(|d| d.units.clone())
            .collect::<Vec<_>>(),
        ["nfactor", "toxe", "voff", "vth0"]
            .map(|p| vec![format!("twin/MP#0:{p}")])
            .to_vec()
    );
    for draw in &dealer.draws {
        let found = full_dealer
            .draws
            .iter()
            .find(|f| f.units == draw.units)
            .expect("the unmasked draw");
        assert_eq!(draw.value(5).to_bits(), found.value(5).to_bits());
    }
    assert_eq!(full.matches("mm_vth0=").count(), 4);
    // Every check of a card holds of one that the mask leaves out.
    let mut wrong = units.clone();
    wrong.get_mut("inverter").unwrap()[0].cell = "sky130_fd_pr__pfet_01v8".into();
    assert_eq!(
        masked(&pkg, &sky, Some(&only(&["twin/MP"])), Some(&wrong), &[]).0,
        Err(
            "ledare_cards__inverter__dut: X0 is sky130_fd_pr__nfet_01v8, but its unit is of MN, \
             sky130_fd_pr__pfet_01v8"
                .to_string()
        )
    );

    // A unit of a cell that the PDK doesn't vary is refused whether or not
    // the mask selects it; one that varies and that it leaves out isn't.
    set_external_inverter(
        &mut pkg,
        concat!(
            ".subckt inverter a y vdd vss\n",
            "X0 y vss cap_mim_2f0_m4m5_noshield c_width=5e-06 c_length=5e-06\n",
            "X1 a vss cap_mim_2f0_m4m5_noshield c_width=5e-06 c_length=6e-06\n",
            ".ends inverter\n",
        ),
    );
    let cap_units = HashMap::from([(
        "inverter".into(),
        vec![
            Unit {
                instance: "X0".into(),
                device: "C1".into(),
                index: 0,
                cell: "cap_mim_2f0fF".into(),
            },
            Unit {
                instance: "X1".into(),
                device: "C2".into(),
                index: 0,
                cell: "cap_mim_2f0fF".into(),
            },
        ],
    )]);
    let (left, _) = masked(
        &pkg,
        &gf,
        Some(&without(&["dut/C1", "twin/C1"])),
        Some(&cap_units),
        &[],
    );
    let left = left.unwrap();
    assert_eq!(
        left.matches("c_length=5e-06 par=1\n").count(),
        2,
        "a capacitor left out keeps its par: {left}"
    );
    assert_eq!(left.matches("c_length=6e-06 mm_c_c0=").count(), 2, "{left}");
    let mut quiet = gf.clone();
    quiet
        .simulation
        .mismatch_cells
        .retain(|c| !matches!(c.form, Some(mismatch_cell::Form::Added(_))));
    assert_eq!(
        masked(
            &pkg,
            &quiet,
            Some(&only(&["dut/C2"])),
            Some(&cap_units),
            &[]
        )
        .0,
        Err(
            "ledare_cards__inverter__dut: X0, a unit of C1, is of cap_mim_2f0fF, which the PDK \
             doesn't list as varying"
                .to_string()
        )
    );
}
