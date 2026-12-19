// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::in_child::in_child;
use circuit_rust_proto::ledare::{
    Connection, Device, DifferentialPair, DummySwitch, ForwardBiased, Instance, Intent, MatchGroup,
    MirrorParasitics, MirroredPair, Module, Mosfet, NetPair, Netlist, Package, PdkResistor,
    Polarity, Port, Sensitive, Switch, SymmetryPair, device, intent, match_group, module, port,
};

fn mosfet(name: &str, [d, g, s, b]: [&str; 4], polarity: Polarity) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::from(Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: b.to_string(),
            cell: "nfet_03v3".to_string(),
            device_class: "core".to_string(),
            polarity: polarity.into(),
            finger_width_nm: 1000,
            length_nm: 500,
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn nmos(name: &str, terminals: [&str; 4]) -> Device {
    mosfet(name, terminals, Polarity::NMOS)
}

fn resistor(name: &str, a: &str, b: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::from(PdkResistor {
            a: a.to_string(),
            b: b.to_string(),
            body: "vss".to_string(),
            cell: "ppolyf_u".to_string(),
            device_class: "poly".to_string(),
            width_nm: 1000,
            length_nm: 5000,
            multiplier: 1,
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn stated(kind: intent::Kind) -> Intent {
    Intent {
        kind: Some(kind),
        ..Default::default()
    }
}

fn symmetric(a: &str, b: &str) -> Intent {
    stated(intent::Kind::from(SymmetryPair {
        a: a.to_string(),
        b: b.to_string(),
        ..Default::default()
    }))
}

fn group(members: &[&str], geometry: &[i32]) -> Intent {
    stated(intent::Kind::from(MatchGroup {
        members: members.iter().map(|member| member.to_string()).collect(),
        geometry: geometry.iter().map(|value| (*value).into()).collect(),
        ..Default::default()
    }))
}

fn port(name: &str, role: port::Role) -> Port {
    Port {
        name: name.to_string(),
        role: role.into(),
        ..Default::default()
    }
}

/// A manufacturable netlist module of `ports`, whose nets are its ports'
/// and `nets`.
fn module(
    name: &str,
    ports: Vec<Port>,
    nets: &[&str],
    devices: Vec<Device>,
    instances: Vec<Instance>,
    intents: Vec<Intent>,
) -> Module {
    let mut all: Vec<String> = ports.iter().map(|port| port.name.clone()).collect();
    all.extend(nets.iter().map(|net| net.to_string()));
    Module {
        name: name.to_string(),
        kind: module::Kind::MANUFACTURABLE.into(),
        ports,
        body: Some(
            Netlist {
                nets: all,
                devices,
                instances,
                intents,
                ..Default::default()
            }
            .into(),
        ),
        ..Default::default()
    }
}

fn package(modules: Vec<Module>) -> Package {
    Package {
        modules,
        ..Default::default()
    }
}

fn netlist(module: &mut Module) -> &mut Netlist {
    match &mut module.body {
        Some(module::Body::Netlist(netlist)) => netlist,
        _ => panic!("{} has no netlist", module.name),
    }
}

/// A differential pair, M1 and M2, on its tail M0, loaded by R1 and R2,
/// each pair symmetric and M1 and M2 matched: valid.
fn pair() -> Module {
    module(
        "pair",
        vec![
            port("i1", port::Role::SIGNAL),
            port("i2", port::Role::SIGNAL),
            port("o1", port::Role::SIGNAL),
            port("o2", port::Role::SIGNAL),
            port("bias", port::Role::BIAS),
            port("vdd", port::Role::SUPPLY),
            port("vss", port::Role::GROUND),
        ],
        &["t"],
        vec![
            nmos("M0", ["t", "bias", "vss", "vss"]),
            nmos("M1", ["o1", "i1", "t", "vss"]),
            nmos("M2", ["o2", "i2", "t", "vss"]),
            resistor("R1", "o1", "vdd"),
            resistor("R2", "o2", "vdd"),
        ],
        vec![],
        vec![
            symmetric("M1", "M2"),
            symmetric("R1", "R2"),
            group(&["M1", "M2"], &[match_group::Geometry::UNIT_DEVICES as i32]),
        ],
    )
}

fn problems_of(modules: Vec<Module>) -> Vec<String> {
    problems(&package(modules)).expect("supported")
}

#[test]
fn a_valid_package_has_no_problems() {
    let valid = package(vec![pair()]);
    assert_eq!(problems(&valid), Ok(vec![]));
    assert_eq!(validate(&valid), Ok(()));
}

#[test]
fn a_circuit_error_says_each_problem_on_a_line_of_its_own() {
    let mut cell = pair();
    cell.kind = module::Kind::KIND_UNSPECIFIED.into();
    let mut broken = package(vec![cell]);
    broken.top = "gone".to_string();
    let Err(Failure::Circuit(error)) = validate(&broken) else {
        panic!("not a circuit error");
    };
    assert_eq!(
        error.to_string(),
        "invalid circuit:\n  top module 'gone' is not defined\n  pair: kind is unspecified"
    );
    assert_eq!(
        Failure::Circuit(error.clone()).to_string(),
        error.to_string()
    );
}

#[test]
fn the_package_and_each_module_have_their_problems_in_the_pythons_order() {
    let mut first = pair();
    first.name = "_first".to_string();
    first.ports.push(port("i1", port::Role::SIGNAL));
    let spice = Module {
        name: "spice".to_string(),
        kind: module::Kind::MANUFACTURABLE.into(),
        body: Some(circuit_rust_proto::ledare::Cards::default().into()),
        ..Default::default()
    };
    let bodiless = Module {
        name: "spice".to_string(),
        kind: module::Kind::MANUFACTURABLE.into(),
        ..Default::default()
    };
    assert_eq!(
        problems_of(vec![first, spice, bodiless]),
        [
            "module 'spice' is defined more than once",
            "invalid module name '_first' (names start with a letter)",
            "_first: port 'i1' is declared more than once",
            "spice: module has no body",
        ]
    );
}

#[test]
fn the_floating_gates_and_the_pairs_wait_for_every_other_rule() {
    // A floating gate, and a symmetric pair that is no symmetry: M3's gate
    // has no image.
    let mut cell = pair();
    let net = netlist(&mut cell);
    net.nets.push("x".to_string());
    net.devices.push(nmos("M3", ["vss", "x", "vss", "vss"]));
    let floats = "pair: no port reaches net x through MOSFET channels or resistors, so the \
                  gate of M3 on it floats";
    assert_eq!(problems_of(vec![cell.clone()]), [floats]);
    netlist(&mut cell).intents.push(symmetric("M0", "M3"));
    let found = problems_of(vec![cell.clone()]);
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0], floats);
    assert!(found[1].starts_with("pair: "), "{found:?}");
    // Another rule broken: neither is checked.
    cell.kind = module::Kind::KIND_UNSPECIFIED.into();
    assert_eq!(problems_of(vec![cell]), ["pair: kind is unspecified"]);
}

#[test]
fn a_sensitive_nets_image_is_sensitive_too() {
    let mut cell = pair();
    netlist(&mut cell)
        .intents
        .push(stated(intent::Kind::from(Sensitive {
            net: "o1".to_string(),
            ..Default::default()
        })));
    assert_eq!(
        problems_of(vec![cell]),
        ["pair: sensitive net 'o1''s mirror image 'o2' must be sensitive too"]
    );
}

#[test]
fn an_exclusions_error_is_its_modules_problem() {
    let mut cell = pair();
    netlist(&mut cell)
        .intents
        .push(stated(intent::Kind::from(MirrorParasitics {
            capacitance: true,
            exclude_capacitances: vec![NetPair {
                a: "bias".to_string(),
                b: "t".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        })));
    assert_eq!(
        problems_of(vec![cell]),
        ["pair: capacitance exclusion 'bias', 't' is its own mirror image"]
    );
}

#[test]
fn a_groups_kinds_and_units_are_named_by_their_first_members() {
    let mut cell = pair();
    let net = netlist(&mut cell);
    net.devices
        .push(mosfet("M3", ["o1", "i1", "t", "vss"], Polarity::PMOS));
    net.devices.push(nmos("M4", ["o2", "i2", "t", "vss"]));
    if let Some(device::Kind::Mosfet(m)) = &mut net.devices[6].kind {
        m.length_nm = 600;
    }
    net.intents = vec![
        group(&["M1", "M3", "M2", "M4", "M3"], &[1]),
        group(&["R1", "M1", "R2"], &[1]),
    ];
    assert_eq!(
        problems_of(vec![cell]),
        [
            "pair: matched group M1+M3+M2+M4+M3 names M3 more than once",
            "pair: matched group M1+M3+M2+M4+M3 isn't made of one unit: polarity NMOS (M1) \
             and PMOS (M3); length 500 nm (M1) and 600 nm (M4)",
            "pair: matched group R1+M1+R2 has members of 2 kinds: R1 a PDK resistor, M1 a \
             MOSFET; a group's members are of one kind, or instances of one module",
        ]
    );
}

#[test]
fn a_polarity_that_names_none_or_a_switch_of_no_kind_is_unsupported() {
    let unknown = |cell: &mut Module| {
        if let Some(device::Kind::Mosfet(m)) = &mut netlist(cell).devices[2].kind {
            m.polarity = buffa::EnumValue::from(7);
        }
    };
    // In a matched group, M1 and M2.
    let mut cell = pair();
    unknown(&mut cell);
    assert!(problems(&package(vec![cell.clone()])).is_err());
    assert!(matches!(
        validate(&package(vec![cell.clone()])),
        Err(Failure::Unsupported(_))
    ));
    // Not in one, a polarity that names none is no problem of its own.
    netlist(&mut cell).intents.clear();
    assert_eq!(problems(&package(vec![cell.clone()])), Ok(vec![]));
    // A dummy switch's.
    let switch = |dummy: &str, switch: &str| {
        stated(intent::Kind::from(DummySwitch {
            dummy: dummy.to_string(),
            switch: switch.to_string(),
            node: "t".to_string(),
            numerator: 1,
            denominator: 1,
            ..Default::default()
        }))
    };
    netlist(&mut cell).intents.push(switch("M1", "M2"));
    assert!(problems(&package(vec![cell.clone()])).is_err());
    // A dummy of no kind.
    let mut cell = pair();
    let net = netlist(&mut cell);
    net.devices.push(Device {
        name: "M9".to_string(),
        ..Default::default()
    });
    net.intents.push(switch("M9", "M1"));
    assert_eq!(
        problems(&package(vec![cell])),
        Err(Unsupported("device 'M9' has no kind".to_string()))
    );
}

#[test]
fn products_are_exact_at_the_ends_of_the_fields_ranges() {
    // The widest width, of the fields' least values, times the greatest
    // term: 2^125 (2^63 - 1) = 2^188 - 2^125.
    let widest = width(&Mosfet {
        finger_width_nm: i64::MIN,
        fingers: i32::MIN,
        multiplier: i32::MIN,
        ..Default::default()
    });
    assert_eq!(widest, -(1i128 << 125));
    assert_eq!(
        product(widest, i64::MAX),
        Product {
            negative: true,
            high: (1u128 << 60) - 1,
            low: u128::MAX << 125,
        }
    );
    // The least of each: 2^127 2^63, positive.
    assert_eq!(
        product(i128::MIN, i64::MIN),
        Product {
            negative: false,
            high: 1u128 << 62,
            low: 0,
        }
    );
    // Products that differ past 128 bits alone, which 128 bits would
    // both make 0, and equal ones of different factors.
    assert_ne!(product(1 << 100, 1 << 40), product(1 << 101, 1 << 40));
    assert_eq!(product(1 << 100, 1 << 40), product(1 << 120, 1 << 20));
    // Zero has no sign.
    assert_eq!(product(0, -1), product(0, 1));
    assert_eq!(product(-3, -4), product(3, 4));
    assert_ne!(product(-3, 4), product(3, 4));
}

/// A switch S from `in` to `out` of the clock `clk`, and its dummy D on
/// `out`, on `clkb`, `numerator / denominator` as wide, each of
/// `finger_width` nm fingers, `fingers` by `i32::MAX`.
fn switched(
    numerator: i64,
    denominator: i64,
    [dummy_width, switch_width]: [i64; 2],
    fingers: i32,
) -> Module {
    let clock = |name: &str, complement: &str| Port {
        complement: complement.to_string(),
        ..port(name, port::Role::CLOCK)
    };
    let sized = |name: &str, terminals: [&str; 4], finger_width: i64| {
        let mut sized = nmos(name, terminals);
        if let Some(device::Kind::Mosfet(m)) = &mut sized.kind {
            m.finger_width_nm = finger_width;
            m.fingers = fingers;
            m.multiplier = i32::MAX;
        }
        sized
    };
    module(
        "switched",
        vec![
            port("in", port::Role::SIGNAL),
            port("out", port::Role::SIGNAL),
            clock("clk", "clkb"),
            clock("clkb", "clk"),
            port("vss", port::Role::GROUND),
        ],
        &[],
        vec![
            sized("S", ["in", "clk", "out", "vss"], switch_width),
            sized("D", ["out", "clkb", "out", "vss"], dummy_width),
        ],
        vec![],
        vec![stated(intent::Kind::from(DummySwitch {
            dummy: "D".to_string(),
            switch: "S".to_string(),
            node: "out".to_string(),
            numerator,
            denominator,
            ..Default::default()
        }))],
    )
}

#[test]
fn a_dummy_switchs_width_is_compared_exactly() {
    // A ratio of terms near 2^62, (2^62 - 1)/(2^62 + 1), whose widths, near
    // 2^124, times the terms pass 128 bits.
    let (n, d) = ((1i64 << 62) - 1, (1i64 << 62) + 1);
    let fingers = i32::MAX;
    assert_eq!(
        problems_of(vec![switched(n, d, [n, d], fingers)]),
        Vec::<String>::new()
    );
    let wide = i128::from(d) * i128::from(fingers) * i128::from(i32::MAX);
    assert_eq!(
        problems_of(vec![switched(n, d, [d, d], fingers)]),
        [format!(
            "switched: dummy switch D of S on out: the dummy is {wide} nm wide, not {n}/{d} of \
             the switch's {wide} nm"
        )]
    );
}

#[test]
fn a_cycle_is_named_with_the_way_to_it() {
    let placing = |name: &str, child: &str| {
        module(
            name,
            vec![port("p", port::Role::SIGNAL)],
            &[],
            vec![],
            vec![Instance {
                name: "X1".to_string(),
                module: child.to_string(),
                connections: vec![Connection {
                    port: "p".to_string(),
                    net: "p".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            vec![],
        )
    };
    // From `top`, in the modules' order: top -> a -> b -> a, then c -> c.
    assert_eq!(
        problems_of(vec![
            placing("top", "a"),
            placing("a", "b"),
            placing("b", "a"),
            placing("c", "c"),
        ]),
        [
            "instantiation cycle: top -> a -> b -> a",
            "instantiation cycle: c -> c",
        ]
    );
}

/// `depth` modules, each placing the one before it, each a resistor from
/// its input to its output: no gate, whose paths each parent's reach would
/// list again.
fn hierarchy(depth: usize) -> Vec<Module> {
    (0..depth)
        .map(|level| {
            let instances = if level == 0 {
                vec![]
            } else {
                vec![Instance {
                    name: "X".to_string(),
                    module: format!("cell{}", level - 1),
                    connections: ["in", "out", "vss"]
                        .map(|port| Connection {
                            port: port.to_string(),
                            net: port.to_string(),
                            ..Default::default()
                        })
                        .to_vec(),
                    ..Default::default()
                }]
            };
            module(
                &format!("cell{level}"),
                vec![
                    port("in", port::Role::SIGNAL),
                    port("out", port::Role::SIGNAL),
                    port("vss", port::Role::GROUND),
                ],
                &[],
                vec![resistor("R", "in", "out")],
                instances,
                vec![],
            )
        })
        .collect()
}

#[test]
fn a_hierarchy_however_deep_takes_no_stack_by_its_depth() {
    // Five thousand modules deep, where the Python's recursions pass their
    // limit from some thousand: valid, and a cycle from the deepest to the
    // top.
    in_child(
        "validate::tests::a_hierarchy_however_deep_takes_no_stack_by_its_depth",
        || {
            let mut modules = hierarchy(5000);
            assert_eq!(problems(&package(modules.clone())), Ok(vec![]));
            modules[0] = module(
                "cell0",
                vec![port("in", port::Role::SIGNAL)],
                &[],
                vec![],
                vec![Instance {
                    name: "X".to_string(),
                    module: "cell4999".to_string(),
                    ..Default::default()
                }],
                vec![],
            );
            let found = problems(&package(modules)).expect("supported");
            let cycle = found
                .iter()
                .find(|problem| problem.starts_with("instantiation cycle: "))
                .expect("a cycle");
            assert_eq!(cycle.matches(" -> ").count(), 5000);
            assert!(
                cycle.starts_with("instantiation cycle: cell0 -> cell4999 -> cell4998 -> "),
                "{}",
                &cycle[..64]
            );
            assert!(cycle.ends_with(" -> cell2 -> cell1 -> cell0"));
        },
    );
}

#[test]
fn a_forward_bias_of_spaces_alone_gives_no_reason() {
    let bias = |device: &str, why: &str| {
        stated(intent::Kind::from(ForwardBiased {
            device: device.to_string(),
            terminal: "s".to_string(),
            why: why.to_string(),
            ..Default::default()
        }))
    };
    let mut cell = pair();
    netlist(&mut cell).intents = vec![
        // Python's spaces: the file, unit, group and record separators, an
        // ideographic space and a next line.
        bias("M0", "\u{1c}\u{1f} \u{1d}"),
        bias("M1", "\u{3000}\u{85}\u{1e}"),
        bias("M2", ""),
        // A zero width space is none to either, nor is a word with spaces
        // around it.
        bias("R1", "\u{200b}"),
        bias("R2", "\u{1c} reverse \u{a0}"),
    ];
    assert_eq!(
        problems_of(vec![cell]),
        [
            "pair: forward_biased of 'M0' gives no reason; say what forward-biases it",
            "pair: forward_biased of 'M1' gives no reason; say what forward-biases it",
            "pair: forward_biased of 'M2' gives no reason; say what forward-biases it",
            "pair: forward_biased names 'R1', which isn't a MOSFET of the module: a placed \
             block states its own",
            "pair: forward_biased names 'R2', which isn't a MOSFET of the module: a placed \
             block states its own",
        ]
    );
}

#[test]
fn a_complement_names_its_port_back() {
    let mut cell = pair();
    let clock = |name: &str, complement: &str| Port {
        complement: complement.to_string(),
        ..port(name, port::Role::CLOCK)
    };
    cell.ports.extend([
        clock("clk", "clkb"),
        clock("clkb", ""),
        clock("phi", "clkb"),
        // Names a port whose own statement is refused: no problem of its
        // own.
        clock("psi", "rho"),
        clock("rho", "rho"),
        port("sig", port::Role::SIGNAL),
        Port {
            complement: "clk".to_string(),
            ..port("sig2", port::Role::SIGNAL)
        },
    ]);
    netlist(&mut cell)
        .nets
        .extend(["clk", "clkb", "phi", "psi", "rho", "sig", "sig2"].map(str::to_string));
    netlist(&mut cell)
        .devices
        .push(nmos("M5", ["vss", "clk", "vss", "vss"]));
    assert_eq!(
        problems_of(vec![cell]),
        [
            "pair: port rho states rho as its complement: a clock can't be its own complement",
            "pair: port sig2 states clk as its complement, but is no clock port",
            "pair: ports clk and phi state clkb as their complement, but clkb states none; a \
             clock has one complement, stated on both ports, each naming the other",
        ]
    );
}

#[test]
fn duplicates_come_once_each_in_the_order_of_their_second_coming() {
    assert_eq!(duplicates(["a", "b", "b", "a", "b", "c"]), ["b", "a"]);
    assert_eq!(duplicates(["a", "b"]), Vec::<&str>::new());
}

#[test]
fn case_clashes_come_once_each_after_the_first_spelling() {
    assert_eq!(
        case_clashes(["en", "a", "eN", "en", "EN", "eN", "A"]),
        [("en", "eN"), ("en", "EN"), ("a", "A")]
    );
    // A name twice is a duplicate, not a clash; folding is ASCII's alone.
    assert_eq!(
        case_clashes(["a", "a", "\u{fc}", "\u{dc}"]),
        Vec::<(&str, &str)>::new()
    );
}

#[test]
fn nets_and_parts_that_differ_only_in_case_are_problems() {
    let found = problems_of(vec![module(
        "m",
        vec![
            port("en", port::Role::SIGNAL),
            port("a", port::Role::SIGNAL),
            port("vss", port::Role::GROUND),
        ],
        &["eN"],
        vec![
            nmos("M1", ["eN", "en", "vss", "vss"]),
            nmos("m1", ["eN", "a", "vss", "vss"]),
        ],
        vec![],
        vec![],
    )]);
    assert!(
        found.contains(
            &"m: nets 'en' and 'eN' differ only in case, which SPICE does not distinguish"
                .to_string()
        ),
        "{found:?}"
    );
    assert!(
        found.contains(
            &"m: 'M1' and 'm1' differ only in case, which SPICE does not distinguish".to_string()
        ),
        "{found:?}"
    );
}

#[test]
fn a_net_that_begins_with_an_extracted_devices_name_is_a_problem() {
    for (net, first) in [
        ("x2", Some("x2")),
        ("X10.y", Some("X10")),
        ("x2.t0", Some("x2")),
        ("X0", Some("X0")),
    ] {
        assert_eq!(extracted_device_name(net), first, "{net}");
    }
    for net in [
        "x", "xa", "x2a", "xx1", "XX1.mid", "mx", "a.x2", "x2\n", "x01", "X00.y",
    ] {
        assert_eq!(extracted_device_name(net), None, "{net:?}");
    }
    let nand = |kind: module::Kind| {
        let mut nand = module(
            "m",
            vec![
                port("a", port::Role::SIGNAL),
                port("X1", port::Role::SIGNAL),
                port("y", port::Role::SIGNAL),
                port("vss", port::Role::GROUND),
            ],
            &["x2", "mx"],
            vec![
                nmos("M1", ["y", "a", "x2", "vss"]),
                nmos("M2", ["x2", "X1", "mx", "vss"]),
                nmos("M3", ["mx", "a", "vss", "vss"]),
            ],
            vec![],
            vec![],
        );
        nand.kind = kind.into();
        problems_of(vec![nand])
    };
    let refused: Vec<String> = nand(module::Kind::MANUFACTURABLE)
        .into_iter()
        .filter(|problem| problem.contains("the extraction gives a device"))
        .collect();
    assert_eq!(
        refused,
        [
            "m: net 'X1' begins with X1, a name that the extraction gives a device (X0, X1, ...): \
             ngspice would read the net's extracted nodes (X1.t0, ...) as nodes inside that \
             device; rename it",
            "m: net 'x2' begins with x2, a name that the extraction gives a device (X0, X1, ...): \
             ngspice would read the net's extracted nodes (x2.t0, ...) as nodes inside that \
             device; rename it",
        ]
    );
    // A testbench isn't extracted.
    assert!(
        !nand(module::Kind::TESTBENCH)
            .iter()
            .any(|problem| problem.contains("the extraction gives a device"))
    );
}

#[test]
fn a_gcd_of_positive_terms() {
    assert_eq!(gcd(12, 18), 6);
    assert_eq!(gcd(i64::MAX, i64::MAX), i64::MAX as u64);
    assert_eq!(gcd(1, i64::MAX), 1);
}

/// The problems of a switch of these values, `on`, `off`, `threshold`
/// and `width`.
fn switch_problems([on, off, threshold, width]: [f64; 4]) -> Vec<String> {
    let mut problems = Vec::new();
    let switch = Switch {
        on,
        off,
        threshold,
        width,
        ..Default::default()
    };
    check_switch("tb/S1", &switch, &mut problems);
    problems
}

#[test]
fn a_switch_at_its_bounds_has_no_problems() {
    for values in [
        [1e3, 1e12, 1.65, 0.1],
        [1e-6, 2e-6, 0.0, 1e-9],
        [5e14, 1e15, 1e6, 1e6],
        [1.0, 2.0, -1e6, 0.001],
        [1.0, 2.0, 3.3, 3.3e-9],
    ] {
        assert_eq!(switch_problems(values), Vec::<String>::new(), "{values:?}");
    }
}

#[test]
fn a_switch_past_each_bound_is_refused_naming_it() {
    let below = |x: f64| x.next_down();
    let above = |x: f64| x.next_up();
    assert_eq!(
        switch_problems([below(1e-6), 1.0, 0.0, 1.0]),
        ["tb/S1: on resistance must be from 1e-6 ohm to 1e15 ohm, got 9.999999999999997e-07"]
    );
    assert_eq!(
        switch_problems([1.0, above(1e15), 0.0, 1.0]),
        ["tb/S1: off resistance must be from 1e-6 ohm to 1e15 ohm, got 1000000000000000.1"]
    );
    assert_eq!(
        switch_problems([1e3, below(2e3), 0.0, 1.0]),
        [
            "tb/S1: off resistance must be at least twice the on resistance, got \
             1999.9999999999998 and 1000.0"
        ]
    );
    assert_eq!(
        switch_problems([1.0, 2.0, below(-1e6), 1.0]),
        ["tb/S1: threshold must be within 1e6 V of 0, got -1000000.0000000001"]
    );
    assert_eq!(
        switch_problems([1.0, 2.0, 0.0, below(1e-9)]),
        ["tb/S1: width must be from 1e-9 V to 1e6 V, got 9.999999999999999e-10"]
    );
    assert_eq!(
        switch_problems([1.0, 2.0, 1e6, below(0.001)]),
        [
            "tb/S1: width must be at least 1e-9 of the threshold's magnitude, got \
             0.0009999999999999998 for a threshold of 1000000.0"
        ]
    );
}

#[test]
fn a_switchs_values_that_arent_finite_are_refused_before_its_bounds() {
    assert_eq!(
        switch_problems([f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0]),
        [
            "tb/S1: on resistance must be finite, got nan",
            "tb/S1: off resistance must be finite, got inf",
            "tb/S1: threshold must be finite, got -inf",
        ]
    );
}

#[test]
fn a_module_of_a_kind_that_names_none_is_refused() {
    let mut unknown = module(
        "unknown",
        vec![port("a", port::Role::SIGNAL)],
        &[],
        vec![],
        vec![],
        vec![],
    );
    unknown.kind = buffa::EnumValue::from(99);
    assert_eq!(
        problems_of(vec![unknown]),
        ["unknown: kind 99 names no module kind"]
    );
}

#[test]
fn port_groups_must_have_valid_names_and_form_contiguous_runs() {
    let grouped_port = |name: &str, group: &str| Port {
        name: name.to_string(),
        role: port::Role::SIGNAL.into(),
        group: group.to_string(),
        ..Default::default()
    };

    // Contiguous groups, including one sharing a name with a real port/net, are valid.
    let valid = module(
        "valid",
        vec![
            grouped_port("a", "bus"),
            grouped_port("b", "bus"),
            grouped_port("bus", ""),
            grouped_port("c", "one"),
        ],
        &[],
        vec![],
        vec![],
        vec![],
    );
    assert_eq!(problems_of(vec![valid]), Vec::<String>::new());

    // Split run and invalid group names are refused.
    let invalid = module(
        "invalid",
        vec![
            grouped_port("a", "g1"),
            grouped_port("b", ""),
            grouped_port("c", "g1"),
            grouped_port("d", "g2"),
            grouped_port("e", "g1"),
            grouped_port("f", "1bad"),
            grouped_port("g", "1bad"),
            grouped_port("h", "a-b"),
        ],
        &[],
        vec![],
        vec![],
        vec![],
    );
    assert_eq!(
        problems_of(vec![invalid]),
        [
            "invalid: port group 'g1' is not contiguous",
            "invalid: invalid port group name '1bad'",
            "invalid: invalid port group name 'a-b'",
        ]
    );
}

#[test]
fn differential_pairs_validate_topology_and_allow_overlap() {
    let diff = |a: &str, b: &str| {
        stated(intent::Kind::from(DifferentialPair {
            a: a.to_string(),
            b: b.to_string(),
            ..Default::default()
        }))
    };
    let mirrored = |a: &str, b: &str| {
        stated(intent::Kind::from(MirroredPair {
            a: a.to_string(),
            b: b.to_string(),
            ..Default::default()
        }))
    };
    let mut wider = nmos("M1", ["t", "inp", "outn", "vss"]); // swapped d/s + wider + different class
    if let Some(device::Kind::Mosfet(ref mut m)) = wider.kind {
        m.finger_width_nm = 1170;
        m.device_class = "thick_oxide".to_string();
    }
    let m2 = nmos("M2", ["outp", "inn", "t", "vss"]);
    let ports = vec![
        port("inp", port::Role::SIGNAL),
        port("inn", port::Role::SIGNAL),
        port("outp", port::Role::SIGNAL),
        port("outn", port::Role::SIGNAL),
        port("vdd", port::Role::SUPPLY),
        port("vss", port::Role::GROUND),
    ];
    // Unequal width, different device_class, swapped d/s, and no symmetry intent: valid.
    let valid_mismatched = module(
        "mismatched",
        ports.clone(),
        &["t"],
        vec![wider.clone(), m2.clone()],
        vec![],
        vec![diff("M1", "M2")],
    );
    assert_eq!(problems_of(vec![valid_mismatched]), Vec::<String>::new());

    // Overlapping symmetric + differential_pair is allowed.
    let matched_overlap = module(
        "overlap_sym",
        ports.clone(),
        &["t"],
        vec![
            nmos("M1", ["outn", "inp", "t", "vss"]),
            nmos("M2", ["outp", "inn", "t", "vss"]),
        ],
        vec![],
        vec![symmetric("M1", "M2"), diff("M1", "M2")],
    );
    assert_eq!(problems_of(vec![matched_overlap]), Vec::<String>::new());

    // Overlapping mirrored + differential_pair (asymmetric load so mirrored is valid) is allowed.
    let mirrored_overlap = module(
        "overlap_mir",
        ports.clone(),
        &["t"],
        vec![
            nmos("M1", ["outn", "inp", "t", "vss"]),
            nmos("M2", ["outp", "inn", "t", "vss"]),
            resistor("R1", "vdd", "outn"),
        ],
        vec![],
        vec![mirrored("M1", "M2"), diff("M1", "M2")],
    );
    assert_eq!(problems_of(vec![mirrored_overlap]), Vec::<String>::new());

    // Every refusal of differential_pair topology and duplicate membership.
    let child = module(
        "child",
        vec![port("p", port::Role::SIGNAL)],
        &[],
        vec![],
        vec![],
        vec![],
    );
    let bad = module(
        "bad",
        ports.clone(),
        &["t", "t2", "n1", "n2"],
        vec![
            nmos("M1", ["outn", "inp", "t", "vss"]),
            nmos("M2", ["outp", "inn", "t", "vss"]),
            nmos("MDup1", ["outn", "inp", "t2", "vss"]),
            nmos("MDup2", ["outp", "inn", "t2", "vss"]),
            nmos("MDup3", ["n1", "n2", "t2", "vss"]),
            mosfet("MP1", ["outp", "inn", "t", "vdd"], Polarity::PMOS),
            nmos("MSameGate", ["outp", "inp", "t", "vss"]),
            nmos("MNoShare", ["n1", "inn", "n2", "vss"]),
            nmos("MBothShare", ["outn", "inn", "t", "vss"]),
            nmos("MShort", ["t", "inn", "t", "vss"]),
            nmos("MRail1", ["outn", "inp", "vss", "vss"]),
            nmos("MRail2", ["outp", "inn", "vss", "vss"]),
            nmos("MGateTail1", ["outn", "inp", "inn", "vss"]),
            nmos("MGateTail2", ["outp", "inn", "inn", "vss"]),
            resistor("R1", "outn", "t"),
        ],
        vec![Instance {
            name: "X1".to_string(),
            module: "child".to_string(),
            connections: vec![Connection {
                port: "p".to_string(),
                net: "inp".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        vec![
            diff("M1", "M1"),
            diff("M1", "MGhost"),
            diff("R1", "X1"),
            diff("M1", "MP1"),
            diff("M1", "MSameGate"),
            diff("M1", "MNoShare"),
            diff("M1", "MBothShare"),
            diff("M1", "MShort"),
            diff("MShort", "M1"),
            diff("MRail1", "MRail2"),
            diff("MGateTail1", "MGateTail2"),
            diff("MDup1", "MDup2"),
            diff("MDup1", "MDup3"),
        ],
    );
    let found = problems_of(vec![bad, child]);
    for expected in [
        "bad: differential pair M1 and M1: a device can't be paired with itself",
        "bad: intent refers to unknown 'MGhost'",
        "bad: differential pair R1 and X1: R1 is pdk_resistor, not a MOSFET",
        "bad: differential pair R1 and X1: X1 is an instance, not a MOSFET",
        "bad: differential pair M1 and MP1: NMOS (M1) and PMOS (MP1) have different polarities",
        "bad: differential pair M1 and MSameGate: both gates are on 'inp', not distinct nets",
        "bad: differential pair M1 and MNoShare: M1 (outn, t) and MNoShare (n1, n2) share no source or drain net",
        "bad: differential pair M1 and MBothShare: M1 and MBothShare share both source and drain (outn and t), leaving no distinct drains",
        "bad: differential pair M1 and MShort: MShort's drain and source are both on 't', leaving no distinct drain",
        "bad: differential pair MShort and M1: MShort's drain and source are both on 't', leaving no distinct drain",
        "bad: differential pair MRail1 and MRail2: their shared source, 'vss', is a supply or ground",
        "bad: differential pair MGateTail1 and MGateTail2: their shared source, 'inn', is also a gate of the pair",
        "bad: MDup1 is in 2 differential pairs (MDup2, MDup3); a MOSFET belongs to one differential pair",
    ] {
        assert!(
            found.iter().any(|p| p == expected),
            "missing expected problem:\n  {expected}\nin:\n  {found:#?}"
        );
    }

    // A device with no kind raises Unsupported, matching Python's ValueError.
    let kindless = module(
        "kindless",
        ports,
        &["t"],
        vec![
            nmos("M1", ["outn", "inp", "t", "vss"]),
            Device {
                name: "Q1".to_string(),
                ..Default::default()
            },
        ],
        vec![],
        vec![diff("M1", "Q1")],
    );
    assert!(matches!(
        problems(&Package {
            top: "kindless".to_string(),
            modules: vec![kindless],
            ..Default::default()
        }),
        Err(Unsupported(_))
    ));
}
