// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::in_child::in_child;
use circuit_rust_proto::ledare::{
    Connection, Device, ExternalSpice, Instance, Intent, MirroredPair, Mosfet, Netlist, Package,
    PdkCapacitor, PdkResistor, Polarity, Port, SymmetryPair, device, module,
};

fn mos(name: &str, [d, g, s, b]: [&str; 4], width: i64) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::from(Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: b.to_string(),
            cell: "nfet_03v3".to_string(),
            device_class: "core".to_string(),
            polarity: Polarity::NMOS.into(),
            finger_width_nm: width,
            length_nm: 500,
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn nmos(name: &str, terminals: [&str; 4]) -> Device {
    mos(name, terminals, 1000)
}

fn res(name: &str, a: &str, b: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::from(PdkResistor {
            a: a.to_string(),
            b: b.to_string(),
            body: "vss".to_string(),
            cell: "ppolyf_u_1k".to_string(),
            device_class: "poly_high".to_string(),
            width_nm: 1000,
            length_nm: 5000,
            multiplier: 1,
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn cap(name: &str, a: &str, b: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::from(PdkCapacitor {
            a: a.to_string(),
            b: b.to_string(),
            cell: "cap_mim_2f0fF".to_string(),
            device_class: "mim".to_string(),
            width_nm: 5000,
            length_nm: 5000,
            multiplier: 1,
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn inst(name: &str, module: &str, connections: &[(&str, &str)]) -> Instance {
    Instance {
        name: name.to_string(),
        module: module.to_string(),
        connections: connections
            .iter()
            .map(|(port, net)| Connection {
                port: port.to_string(),
                net: net.to_string(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn sym(a: &str, b: &str) -> Intent {
    Intent {
        kind: Some(intent::Kind::from(SymmetryPair {
            a: a.to_string(),
            b: b.to_string(),
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn mir(a: &str, b: &str) -> Intent {
    Intent {
        kind: Some(intent::Kind::from(MirroredPair {
            a: a.to_string(),
            b: b.to_string(),
            ..Default::default()
        })),
        ..Default::default()
    }
}

/// A netlist module: its ports by name, and its nets those of its ports
/// and its parts, in the order of their first use, as the parity's cases
/// are written.
fn module(
    name: &str,
    ports: &[&str],
    devices: Vec<Device>,
    instances: Vec<Instance>,
    intents: Vec<Intent>,
) -> Module {
    let mut nets: Vec<String> = Vec::new();
    let mut add = |net: &str| {
        if !net.is_empty() && !nets.iter().any(|known| known == net) {
            nets.push(net.to_string());
        }
    };
    for port in ports {
        add(port);
    }
    for instance in &instances {
        for connection in &instance.connections {
            add(&connection.net);
        }
    }
    for device in &devices {
        for (_, net) in devices::terminals(device).unwrap_or_default() {
            add(net);
        }
    }
    Module {
        name: name.to_string(),
        ports: ports
            .iter()
            .map(|port| Port {
                name: port.to_string(),
                ..Default::default()
            })
            .collect(),
        body: Some(
            Netlist {
                nets,
                instances,
                devices,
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

fn map(pairs: &[(&str, &str)]) -> Map {
    pairs
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

/// The pairs of `found` whose two names differ.
fn moved(found: &Map) -> Map {
    found
        .iter()
        .filter(|(net, image)| net != image)
        .map(|(net, image)| (net.clone(), image.clone()))
        .collect()
}

const PAIR_PORTS: [&str; 6] = ["i1", "i2", "o1", "o2", "bias", "vss"];

/// A differential pair with its tail: M1 and M2 on the sides, M0 on the
/// axis, M2's gate on `gate2`.
fn diff_pair(name: &str, gate2: &str, extra: Vec<Device>, intents: Vec<Intent>) -> Module {
    let mut devices = vec![
        nmos("M0", ["t", "bias", "vss", "vss"]),
        nmos("M1", ["o1", "i1", "t", "vss"]),
        nmos("M2", ["o2", gate2, "t", "vss"]),
    ];
    devices.extend(extra);
    module(name, &PAIR_PORTS, devices, vec![], intents)
}

const OTA_PORTS: [&str; 6] = ["inp", "inn", "out", "ibias", "vdd", "vss"];

/// A five-transistor OTA: input pair M1, M2, current-mirror load M3, M4
/// (M3 its diode), tail M5 and bias M6.
fn ota(name: &str, width: i64, intents: Vec<Intent>) -> Module {
    module(
        name,
        &OTA_PORTS,
        vec![
            nmos("M1", ["x", "inp", "tail", "vss"]),
            mos("M2", ["out", "inn", "tail", "vss"], width),
            nmos("M3", ["x", "x", "vdd", "vdd"]),
            nmos("M4", ["out", "x", "vdd", "vdd"]),
            nmos("M5", ["tail", "ibias", "vss", "vss"]),
            nmos("M6", ["ibias", "ibias", "vss", "vss"]),
        ],
        vec![],
        intents,
    )
}

fn symmetry_error(found: Result<Map, Failure>) -> String {
    match found {
        Err(Failure::Symmetry(words)) => words,
        other => panic!("not a SymmetryError: {other:?}"),
    }
}

#[test]
fn pairs_map_each_part_to_the_other() {
    let pair = diff_pair("pair", "i2", vec![], vec![sym("M1", "M2")]);
    assert_eq!(pairs(&pair), Ok(map(&[("M1", "M2"), ("M2", "M1")])));
    assert_eq!(mirrored(&pair), Ok(Map::new()));
}

#[test]
fn pairs_that_are_no_pairs_are_refused_in_the_pythons_words() {
    let refused = |intents: Vec<Intent>| {
        let module = diff_pair("cell", "i2", vec![], intents);
        (pairs(&module), mirrored(&module))
    };
    let (paired, mirroring) = refused(vec![sym("M1", "M1")]);
    assert_eq!(
        paired,
        Err(Failure::Symmetry(
            "cell: M1 is paired with itself".to_string()
        ))
    );
    // The mirrored pairs read the symmetric ones first.
    assert_eq!(mirroring, paired);
    let (paired, _) = refused(vec![sym("M1", "M2"), sym("M2", "M0")]);
    assert_eq!(
        paired,
        Err(Failure::Symmetry(
            "cell: M2 is in two symmetric pairs".to_string()
        ))
    );
    let (_, mirroring) = refused(vec![mir("M1", "M1")]);
    assert_eq!(
        mirroring,
        Err(Failure::Symmetry(
            "cell: M1 is mirrored with itself".to_string()
        ))
    );
    let (_, mirroring) = refused(vec![sym("M1", "M2"), mir("M1", "M0")]);
    assert_eq!(
        mirroring,
        Err(Failure::Symmetry(
            "cell: M1 is in a symmetric pair and a mirrored pair".to_string()
        ))
    );
    let (_, mirroring) = refused(vec![mir("M1", "M2"), mir("M2", "M0")]);
    assert_eq!(
        mirroring,
        Err(Failure::Symmetry(
            "cell: M2 is in two mirrored pairs".to_string()
        ))
    );
}

#[test]
fn pairs_map_nets_to_their_mirror_images() {
    let pair = package(vec![diff_pair("pair", "i2", vec![], vec![sym("M1", "M2")])]);
    let modules = Modules::of(&pair);
    let images = mirror(&modules, "pair").unwrap();
    assert_eq!(
        moved(&images),
        map(&[("i1", "i2"), ("i2", "i1"), ("o1", "o2"), ("o2", "o1")])
    );
    assert_eq!(images.get("t").map(String::as_str), Some("t"));
    // Without mirrored pairs, the partial map is the same.
    assert_eq!(partial(&modules, "pair"), Ok(images));
}

#[test]
fn a_module_without_pairs_maps_each_net_to_itself() {
    let loose = package(vec![diff_pair("loose", "i2", vec![], vec![])]);
    let modules = Modules::of(&loose);
    let images = mirror(&modules, "loose").unwrap();
    assert!(moved(&images).is_empty());
    assert_eq!(images.len(), 7);
}

#[test]
fn ends_either_way_round() {
    let ends = package(vec![module(
        "ends",
        &["i1", "i2", "o1", "o2", "vss"],
        vec![
            nmos("M1", ["o1", "i1", "vss", "vss"]),
            nmos("M2", ["vss", "i2", "o2", "vss"]),
        ],
        vec![],
        vec![sym("M1", "M2")],
    )]);
    let images = mirror(&Modules::of(&ends), "ends").unwrap();
    assert_eq!(images["o1"], "o2");
    assert_eq!(images["vss"], "vss");
}

#[test]
fn parts_across_the_axis_are_their_own_mirror_images() {
    let across = package(vec![diff_pair(
        "across",
        "i2",
        vec![
            nmos("M3", ["o1", "bias", "o2", "vss"]),
            cap("C1", "o2", "o1"),
        ],
        vec![sym("M1", "M2")],
    )]);
    let images = mirror(&Modules::of(&across), "across").unwrap();
    assert_eq!((images["o1"].as_str(), images["t"].as_str()), ("o2", "t"));
}

#[test]
fn pairs_that_are_no_symmetry_say_why() {
    // M2's gate on o2, o1's mirror image.
    let mut broken = diff_pair("broken", "o2", vec![], vec![sym("M1", "M2")]);
    broken.ports.retain(|port| port.name != "i2");
    let broken = package(vec![broken]);
    assert_eq!(
        symmetry_error(mirror(&Modules::of(&broken), "broken")),
        "broken: the symmetric pairs are not a symmetry of the circuit: M1 and M2 makes o1 the \
         mirror image of o2, whose mirror image is already i1; M2 and M1 makes o1 the mirror \
         image of o2, whose mirror image is already i1"
    );
    let differ = package(vec![module(
        "differ",
        &["i1", "i2", "o1", "o2", "vss"],
        vec![
            nmos("M1", ["o1", "i1", "vss", "vss"]),
            mos("M2", ["o2", "i2", "vss", "vss"], 2000),
        ],
        vec![],
        vec![sym("M1", "M2")],
    )]);
    assert_eq!(
        symmetry_error(mirror(&Modules::of(&differ), "differ")),
        "differ: the symmetric pairs are not a symmetry of the circuit: M1 and M2 differ, so \
         are no mirror images; M2 and M1 differ, so are no mirror images"
    );
    let outside = package(vec![diff_pair(
        "outside",
        "i2",
        vec![],
        vec![sym("M1", "M9")],
    )]);
    assert_eq!(
        symmetry_error(mirror(&Modules::of(&outside), "outside")),
        "outside: the symmetric pairs are not a symmetry of the circuit: M1 is paired with M9, \
         which is not in outside"
    );
}

#[test]
fn ends_that_nothing_decides_go_as_written_but_for_a_second_image() {
    // Neither way round of the resistors' ends is a symmetry, as x is a
    // port and z isn't: the first undecided pair goes as written, but for
    // the net that it would give two images.
    let swapped = package(vec![module(
        "swapped_ends",
        &["x", "y", "vss"],
        vec![
            res("R1", "x", "y"),
            res("R2", "y", "z"),
            res("R3", "z", "vss"),
        ],
        vec![],
        vec![sym("R1", "R2")],
    )]);
    assert_eq!(
        symmetry_error(mirror(&Modules::of(&swapped), "swapped_ends")),
        "swapped_ends: the symmetric pairs are not a symmetry of the circuit: R1 and R2 makes y \
         the mirror image of z, whose mirror image is already z; R1 and R2 makes z the mirror \
         image of y, whose mirror image is already x; R2 and R1 makes y the mirror image of z, \
         whose mirror image is already z; R2 and R1 makes z the mirror image of y, whose mirror \
         image is already x"
    );
}

#[test]
fn straight_reads_the_first_known_image() {
    let images = map(&[("b", "c")]);
    assert_eq!(straight(&images, ("a", "a"), ("c", "d")), Some(true));
    assert_eq!(straight(&images, ("a", "b"), ("c", "c")), Some(true));
    // b's image, c, isn't d, which crossed would give it: straight.
    assert_eq!(straight(&images, ("a", "b"), ("d", "c")), Some(true));
    assert_eq!(straight(&images, ("a", "b"), ("c", "d")), Some(false));
    assert_eq!(straight(&images, ("a", "e"), ("c", "d")), None);
}

fn on_axis(child: Module, connections: &[(&str, &str)], intents: Vec<Intent>) -> Package {
    package(vec![
        child,
        module(
            "outer",
            &["a", "b", "ya", "yb", "bias", "vss"],
            vec![
                nmos("M3", ["ya", "bias", "vss", "vss"]),
                nmos("M4", ["yb", "bias", "vss", "vss"]),
            ],
            vec![inst("X1", "pair", connections)],
            intents,
        ),
    ])
}

const PAIR_ON_AXIS: [(&str, &str); 6] = [
    ("i1", "a"),
    ("i2", "b"),
    ("o1", "ya"),
    ("o2", "yb"),
    ("bias", "bias"),
    ("vss", "vss"),
];

#[test]
fn a_block_on_the_axis_maps_its_ports_by_its_own_pairs() {
    let pair = diff_pair("pair", "i2", vec![], vec![sym("M1", "M2")]);
    let outer = on_axis(pair, &PAIR_ON_AXIS, vec![sym("M3", "M4")]);
    let images = mirror(&Modules::of(&outer), "outer").unwrap();
    assert_eq!(
        moved(&images),
        map(&[("a", "b"), ("b", "a"), ("ya", "yb"), ("yb", "ya")])
    );
}

#[test]
fn a_block_on_the_axis_fails_as_its_symmetry_fails() {
    let mut broken = diff_pair("pair", "o2", vec![], vec![sym("M1", "M2")]);
    broken.ports.retain(|port| port.name != "i2");
    let outer = on_axis(broken, &PAIR_ON_AXIS[..1], vec![sym("M3", "M4")]);
    assert!(
        symmetry_error(mirror(&Modules::of(&outer), "outer"))
            .starts_with("pair: the symmetric pairs are not a symmetry of the circuit: ")
    );
}

#[test]
fn a_lookup_that_fails_is_missing() {
    // A block on the axis of a module that the package lacks.
    let lacking = on_axis(
        diff_pair("other", "i2", vec![], vec![]),
        &PAIR_ON_AXIS,
        vec![sym("M3", "M4")],
    );
    let modules = Modules::of(&lacking);
    assert!(matches!(
        mirror(&modules, "outer"),
        Err(Failure::Missing(_))
    ));
    assert!(matches!(
        mirror(&modules, "nowhere"),
        Err(Failure::Missing(_))
    ));
    // A block on the axis whose o2, o1's mirror image, is on no net.
    let pair = diff_pair("pair", "i2", vec![], vec![sym("M1", "M2")]);
    let without_o2: Vec<(&str, &str)> = PAIR_ON_AXIS
        .iter()
        .copied()
        .filter(|(port, _)| *port != "o2")
        .collect();
    let unconnected = on_axis(pair, &without_o2, vec![sym("M3", "M4")]);
    let modules = Modules::of(&unconnected);
    assert!(matches!(
        mirror(&modules, "outer"),
        Err(Failure::Missing(_))
    ));
    // A mirrored pair with a part that the module lacks.
    let outside = package(vec![ota(
        "ota",
        1000,
        vec![mir("M1", "M2"), mir("M3", "M9")],
    )]);
    let modules = Modules::of(&outside);
    assert!(mirror(&modules, "ota").is_ok());
    assert!(matches!(partial(&modules, "ota"), Err(Failure::Missing(_))));
}

#[test]
fn a_device_of_no_kind_is_unsupported() {
    let mut cell = diff_pair("cell", "i2", vec![], vec![sym("M1", "M2")]);
    if let Some(module::Body::Netlist(netlist)) = &mut cell.body {
        netlist.devices.push(Device {
            name: "D1".to_string(),
            ..Default::default()
        });
    }
    let cell = package(vec![cell]);
    assert!(matches!(
        mirror(&Modules::of(&cell), "cell"),
        Err(Failure::Unsupported(_))
    ));
}

#[test]
fn a_module_on_its_own_axis_within_itself_is_unsupported() {
    // The Python recurses until it raises a RecursionError; validation
    // refuses the cycle first.
    let cell = package(vec![module(
        "cell",
        &["a", "b", "vss"],
        vec![
            nmos("M1", ["a", "a", "vss", "vss"]),
            nmos("M2", ["b", "b", "vss", "vss"]),
        ],
        vec![inst(
            "X1",
            "cell",
            &[("a", "a"), ("b", "b"), ("vss", "vss")],
        )],
        vec![sym("M1", "M2")],
    )]);
    let modules = Modules::of(&cell);
    assert!(matches!(
        mirror(&modules, "cell"),
        Err(Failure::Unsupported(_))
    ));
    assert!(matches!(
        partial(&modules, "cell"),
        Err(Failure::Unsupported(_))
    ));
}

#[test]
fn a_block_of_external_spice_on_the_axis_maps_each_port_to_itself() {
    let cell = package(vec![
        Module {
            name: "ext".to_string(),
            body: Some(ExternalSpice::default().into()),
            ..Default::default()
        },
        module(
            "cell",
            &["a", "b", "y", "vss"],
            vec![
                nmos("M3", ["y", "a", "vss", "vss"]),
                nmos("M4", ["y", "b", "vss", "vss"]),
            ],
            vec![inst("X1", "ext", &[("p", "y"), ("q", "vss")])],
            vec![sym("M3", "M4")],
        ),
    ]);
    let images = mirror(&Modules::of(&cell), "cell").unwrap();
    assert_eq!(moved(&images), map(&[("a", "b"), ("b", "a")]));
}

#[test]
fn mirrored_pairs_give_the_nets_that_have_one_an_image() {
    let ota = package(vec![ota(
        "ota",
        1000,
        vec![mir("M1", "M2"), mir("M3", "M4")],
    )]);
    let modules = Modules::of(&ota);
    assert!(moved(&mirror(&modules, "ota").unwrap()).is_empty());
    // The pair maps x to out, but the load's gates map it to itself, so x
    // has no mirror image, and neither has out.
    assert_eq!(
        partial(&modules, "ota"),
        Ok(map(&[
            ("ibias", "ibias"),
            ("inn", "inp"),
            ("inp", "inn"),
            ("tail", "tail"),
            ("vdd", "vdd"),
            ("vss", "vss"),
        ]))
    );
}

#[test]
fn mirrored_pairs_that_are_no_pairs_are_refused() {
    let differ = package(vec![ota(
        "ota",
        2000,
        vec![mir("M1", "M2"), mir("M3", "M4")],
    )]);
    assert_eq!(
        symmetry_error(partial(&Modules::of(&differ), "ota")),
        "ota: M1 and M2 are mirrored, but differ, so are no mirror images"
    );
}

#[test]
fn mirrored_pairs_that_are_a_symmetry_are_to_be_declared_symmetric() {
    let pair = package(vec![diff_pair("pair", "i2", vec![], vec![mir("M1", "M2")])]);
    assert_eq!(
        symmetry_error(partial(&Modules::of(&pair), "pair")),
        "pair: the mirrored pairs (M1, M2) are a symmetry of the circuit: declare them as \
         symmetric pairs, which validation checks"
    );
    let loaded = package(vec![diff_pair(
        "loaded",
        "i2",
        vec![res("RA", "vdd", "o1"), res("RB", "vdd", "o2")],
        vec![mir("M1", "M2")],
    )]);
    assert_eq!(
        symmetry_error(partial(&Modules::of(&loaded), "loaded")),
        "loaded: the mirrored pairs (M1, M2), with (RA, RB), are a symmetry of the circuit: \
         declare them as symmetric pairs, which validation checks"
    );
}

#[test]
fn a_ports_mirror_image_is_a_port() {
    let mut cell = ota(
        "ota",
        1000,
        vec![mir("M1", "M2"), mir("M3", "M4"), mir("M7", "M8")],
    );
    cell.ports.retain(|port| port.name != "inn");
    if let Some(module::Body::Netlist(netlist)) = &mut cell.body {
        netlist
            .devices
            .push(nmos("M7", ["vdd", "inp", "vss", "vss"]));
        netlist
            .devices
            .push(nmos("M8", ["vdd", "inn", "vss", "vss"]));
    }
    let cell = package(vec![cell]);
    assert_eq!(
        symmetry_error(partial(&Modules::of(&cell), "ota")),
        "ota: with the mirrored pairs, inn is inp's mirror image, but only one is a port; inp is \
         inn's mirror image, but only one is a port"
    );
}

fn loaded(loads: usize) -> Package {
    let mut extra = Vec::new();
    for k in 0..loads {
        extra.push(res(&format!("R{k}a"), "vdd", "o1"));
        extra.push(res(&format!("R{k}b"), "o2", "vdd"));
    }
    let mut cell = diff_pair("loaded2", "i2", extra, vec![]);
    cell.ports.push(Port {
        name: "vdd".to_string(),
        ..Default::default()
    });
    package(vec![cell])
}

fn choices(given: &[(&str, &[&str])]) -> Choices {
    given
        .iter()
        .map(|(part, options)| {
            (
                part.to_string(),
                options.iter().map(|o| o.to_string()).collect(),
            )
        })
        .collect()
}

#[test]
fn completing_a_symmetry_pairs_what_it_needs() {
    let one = loaded(1);
    let seed = choices(&[("M1", &["M2"]), ("M2", &["M1"])]);
    assert_eq!(
        complete(&Modules::of(&one), "loaded2", &seed),
        Ok(Some(map(&[
            ("M1", "M2"),
            ("M2", "M1"),
            ("R0a", "R0b"),
            ("R0b", "R0a"),
        ])))
    );
    // A load that must stay where it is can't be paired.
    let fixed = choices(&[("M1", &["M2"]), ("M2", &["M1"]), ("R0a", &["R0a"])]);
    assert_eq!(complete(&Modules::of(&one), "loaded2", &fixed), Ok(None));
}

#[test]
fn the_search_for_a_symmetry_gives_up_as_the_pythons_does() {
    // The Python's `complete` finds these from `_MAX_TRIES` 2 and 3: the
    // second after a way that fails.
    let two = loaded(2);
    let seed = choices(&[("M1", &["M2"]), ("M2", &["M1"])]);
    let modules = Modules::of(&two);
    assert_eq!(
        run(&modules, |mirrors| search(
            mirrors, "loaded2", &seed, true, 1
        )),
        Ok(None)
    );
    assert_eq!(
        run(&modules, |mirrors| search(
            mirrors, "loaded2", &seed, true, 2
        ))
        .map(|found| found.map(|(pairing, _)| moved(&pairing))),
        Ok(Some(map(&[
            ("M1", "M2"),
            ("M2", "M1"),
            ("R0a", "R0b"),
            ("R0b", "R0a"),
            ("R1a", "R1b"),
            ("R1b", "R1a"),
        ])))
    );
    let sampled = package(vec![module(
        "sampled",
        &PAIR_PORTS,
        vec![
            nmos("M1", ["o1", "bias", "i1", "vss"]),
            nmos("M2", ["i2", "bias", "o2", "vss"]),
            res("R1", "o1", "vss"),
            res("R2", "o2", "vss"),
            nmos("M9", ["o1", "bias", "o2", "vss"]),
        ],
        vec![],
        vec![],
    )]);
    let modules = Modules::of(&sampled);
    assert_eq!(
        run(&modules, |mirrors| search(
            mirrors, "sampled", &seed, true, 2
        )),
        Ok(None)
    );
    assert_eq!(
        run(&modules, |mirrors| search(
            mirrors, "sampled", &seed, true, 3
        ))
        .map(|found| found.map(|(pairing, _)| moved(&pairing))),
        Ok(Some(map(&[
            ("M1", "M2"),
            ("M2", "M1"),
            ("R1", "R2"),
            ("R2", "R1")
        ])))
    );
}

#[test]
fn a_failed_guess_leaves_none_of_what_it_paired() {
    // Every part has two mirror images at first, so the search guesses A0,
    // the first: A1 first, which pairs x0 with x1 and so leaves B0 one
    // image, B1, which the call pairs in place, with u0 and u1; then B2 has
    // none, itself (x0 to x0) nor B0. Its next guess, A0 on the axis, pairs
    // B0 with B2, and u0 with u2: neither map keeps the first guess's
    // pairs.
    let parts = package(vec![module(
        "guessed",
        &["vss"],
        vec![
            nmos("A0", ["x0", "ga", "vss", "vss"]),
            nmos("A1", ["x1", "ga", "vss", "vss"]),
            nmos("B0", ["u0", "x0", "vss", "vss"]),
            nmos("B1", ["u1", "x1", "vss", "vss"]),
            nmos("B2", ["u2", "x0", "vss", "vss"]),
        ],
        vec![],
        vec![],
    )]);
    let modules = Modules::of(&parts);
    let options = choices(&[
        ("A0", &["A1", "A0"]),
        ("A1", &["A1", "A0"]),
        ("B0", &["B1", "B2"]),
        ("B1", &["B1", "B0"]),
        ("B2", &["B2", "B0"]),
    ]);
    // Three calls: the first, which guesses; the first guess's, which
    // fails; the second's, which succeeds.
    assert_eq!(
        run(&modules, |mirrors| search(
            mirrors, "guessed", &options, false, 2
        )),
        Ok(None)
    );
    assert_eq!(
        run(&modules, |mirrors| search(
            mirrors, "guessed", &options, false, 3
        )),
        Ok(Some((
            map(&[
                ("A0", "A0"),
                ("A1", "A1"),
                ("B0", "B2"),
                ("B1", "B1"),
                ("B2", "B0"),
            ]),
            map(&[
                ("ga", "ga"),
                ("u0", "u2"),
                ("u1", "u1"),
                ("u2", "u0"),
                ("vss", "vss"),
                ("x0", "x0"),
                ("x1", "x1"),
            ]),
        )))
    );
}

#[test]
fn the_search_for_a_symmetry_gives_up_at_its_budget_as_the_pythons_does() {
    // The parity's `unpaired`, the review's case: MA's ends go from l to r
    // and from r to l, so either way round fits. Straight, tried first,
    // maps l to r among 7 resistors from l and 6 from r, which no symmetry
    // pairs; crossed is a symmetry, which the Python's `complete` finds from
    // `_MAX_TRIES` 1250, and so, at 1000, `partial` doesn't refuse the pair.
    let mut devices = vec![
        nmos("MA", ["l", "ga", "r", "vss"]),
        nmos("MB", ["r", "gb", "l", "vss"]),
    ];
    for i in 0..7 {
        devices.push(res(&format!("RL{i}"), "l", &format!("L{i}")));
    }
    for j in 0..6 {
        devices.push(res(&format!("RR{j}"), "r", &format!("R{j}")));
    }
    let unpaired = package(vec![module(
        "unpaired",
        &["ga", "gb", "l", "r", "vss"],
        devices,
        vec![],
        vec![mir("MA", "MB")],
    )]);
    let modules = Modules::of(&unpaired);
    let seed = choices(&[("MA", &["MB"]), ("MB", &["MA"])]);
    assert_eq!(
        run(&modules, |mirrors| search(
            mirrors, "unpaired", &seed, true, 1249
        )),
        Ok(None)
    );
    assert_eq!(
        run(&modules, |mirrors| search(
            mirrors, "unpaired", &seed, true, 1250
        ))
        .map(|found| found.map(|(pairing, _)| moved(&pairing))),
        Ok(Some(map(&[("MA", "MB"), ("MB", "MA")])))
    );
    assert_eq!(complete(&modules, "unpaired", &seed), Ok(None));
    assert_eq!(
        partial(&modules, "unpaired").map(|found| moved(&found)),
        Ok(map(&[("ga", "gb"), ("gb", "ga")]))
    );
}

/// The parity's tries case: a current mirror load, diode on one side; a
/// mirrored pair YA, YB whose ends lose v and z unless C00 goes crossed;
/// and `free` capacitors between them in the search's order.
fn tries(free: usize) -> Package {
    let mut devices = vec![
        nmos("M3", ["x", "x", "vdd", "vdd"]),
        nmos("M4", ["out", "x", "vdd", "vdd"]),
        nmos("M5", ["x", "inp", "vss", "vss"]),
        nmos("M6", ["out", "inn", "vss", "vss"]),
        cap("C00", "v", "z"),
    ];
    for k in 1..=free {
        devices.push(cap(&format!("C{k:02}"), &format!("c{k}"), &format!("d{k}")));
    }
    devices.push(nmos("YA", ["v", "x", "p", "vss"]));
    devices.push(nmos("YB", ["z", "out", "q", "vss"]));
    package(vec![module(
        "tries",
        &["inp", "inn", "out", "vdd", "vss"],
        devices,
        vec![],
        vec![mir("M3", "M4"), mir("M5", "M6"), mir("YA", "YB")],
    )])
}

#[test]
fn the_search_for_the_most_mirrored_gives_up_as_the_pythons_does() {
    // The Python's `_most_mirrored` finds that v and z can keep their
    // images from `_MAX_TRIES` 1035, and with 1000 gives the best before.
    let seven = tries(7);
    let modules = Modules::of(&seven);
    let paired = map(&[
        ("M3", "M4"),
        ("M4", "M3"),
        ("M5", "M6"),
        ("M6", "M5"),
        ("YA", "YB"),
        ("YB", "YA"),
    ]);
    let before = run(&modules, |mirrors| {
        most_mirrored(mirrors, "tries", &paired, 1034)
    })
    .unwrap();
    assert!(!before.contains_key("v"));
    let found = run(&modules, |mirrors| {
        most_mirrored(mirrors, "tries", &paired, 1035)
    })
    .unwrap();
    assert_eq!(found.get("v").map(String::as_str), Some("z"));
    assert_eq!(partial(&modules, "tries"), Ok(before));
}

#[test]
fn errors_read_as_the_pythons() {
    assert_eq!(
        Failure::Symmetry("cell: words".to_string()).to_string(),
        "cell: words"
    );
    assert_eq!(
        Failure::from(Missing("part 'M1'".to_string())).to_string(),
        "missing: part 'M1'"
    );
}

#[test]
fn a_search_past_its_tries_says_no_way_round_of_the_ends_is() {
    // Each capacitor's ends go either way round, so each guess goes a level
    // deeper: the search gives up at its 1000th, where the Python's raises a
    // RecursionError first, from about 990 parts.
    in_child(
        "symmetry::tests::a_search_past_its_tries_says_no_way_round_of_the_ends_is",
        || {
            let mut devices = vec![
                nmos("M1", ["vss", "i1", "vss", "vss"]),
                nmos("M2", ["vss", "i2", "vss", "vss"]),
            ];
            for k in 0..1100 {
                devices.push(cap(&format!("C{k:04}"), &format!("a{k}"), &format!("b{k}")));
            }
            let deep = package(vec![module(
                "deep",
                &["i1", "i2", "vss"],
                devices,
                vec![],
                vec![sym("M1", "M2")],
            )]);
            assert_eq!(
                symmetry_error(mirror(&Modules::of(&deep), "deep")),
                "deep: the symmetric pairs are not a symmetry of the circuit: no way round of \
                 the parts' ends is"
            );
        },
    );
}

/// The reviewer's hierarchy: `depth` modules, each with symmetric
/// capacitors from `a` and `b` to `vss`, and, but the first, the one before
/// it on its axis.
fn hierarchy(depth: usize) -> Package {
    package(
        (0..depth)
            .map(|level| {
                let instances = if level == 0 {
                    vec![]
                } else {
                    let below = format!("cell{}", level - 1);
                    vec![inst("X", &below, &[("a", "a"), ("b", "b"), ("vss", "vss")])]
                };
                module(
                    &format!("cell{level}"),
                    &["a", "b", "vss"],
                    vec![cap("CA", "a", "vss"), cap("CB", "b", "vss")],
                    instances,
                    vec![sym("CA", "CB")],
                )
            })
            .collect(),
    )
}

#[test]
fn a_block_on_an_axis_however_deep_takes_no_stack_by_its_depth() {
    // A thousand blocks deep, each on the axis of the next: the Python's
    // recursion passes its limit from some 140 deep, where the Rust's
    // overflowed a thread of 2 MiB from 250.
    in_child(
        "symmetry::tests::a_block_on_an_axis_however_deep_takes_no_stack_by_its_depth",
        || {
            let deep = hierarchy(1000);
            let modules = Modules::of(&deep);
            let expected = map(&[("a", "b"), ("b", "a"), ("vss", "vss")]);
            assert_eq!(mirror(&modules, "cell999"), Ok(expected.clone()));
            assert_eq!(partial(&modules, "cell999"), Ok(expected));
        },
    );
}

#[test]
fn the_most_mirrored_search_takes_no_stack_by_its_parts() {
    // A current mirror's diode on one side, mirrored, beside 1100
    // capacitors of sizes of their own, each its own mirror image either
    // way round: the search's first descent takes a step for each, where
    // the Python's recursion passes its limit from some 990.
    in_child(
        "symmetry::tests::the_most_mirrored_search_takes_no_stack_by_its_parts",
        || {
            let mut devices = vec![
                nmos("M1", ["x", "x", "vss", "vss"]),
                nmos("M2", ["out", "x", "vss", "vss"]),
            ];
            for k in 0..1100 {
                let mut each = cap(&format!("C{k:04}"), &format!("a{k}"), &format!("b{k}"));
                if let Some(device::Kind::PdkCapacitor(value)) = &mut each.kind {
                    value.width_nm = 1000 + k as i64;
                }
                devices.push(each);
            }
            let deep = package(vec![module(
                "deep",
                &["out", "vss"],
                devices,
                vec![],
                vec![mir("M1", "M2")],
            )]);
            let found = partial(&Modules::of(&deep), "deep").unwrap();
            // x and out have no image; every capacitor's nets are their own.
            assert!(!found.contains_key("x") && !found.contains_key("out"));
            assert_eq!(found.len(), 2 * 1100 + 1);
        },
    );
}

#[test]
fn a_cycle_of_blocks_on_their_axes_is_unsupported() {
    // A, on B's axis, has B on its own: each is its own mirror image within
    // itself.
    let cycle = package(vec![
        module(
            "a",
            &["p", "q", "vss"],
            vec![cap("C1", "p", "vss"), cap("C2", "q", "vss")],
            vec![inst("X", "b", &[("p", "p"), ("q", "q"), ("vss", "vss")])],
            vec![sym("C1", "C2")],
        ),
        module(
            "b",
            &["p", "q", "vss"],
            vec![cap("C1", "p", "vss"), cap("C2", "q", "vss")],
            vec![inst("X", "a", &[("p", "p"), ("q", "q"), ("vss", "vss")])],
            vec![sym("C1", "C2")],
        ),
    ]);
    let modules = Modules::of(&cycle);
    for name in ["a", "b"] {
        assert!(matches!(
            mirror(&modules, name),
            Err(Failure::Unsupported(_))
        ));
    }
}

#[test]
fn many_pairs_each_of_one_mirror_image_are_mapped_in_one_pass() {
    // 1,000 disjoint pairs, each part's one mirror image forced, set in the
    // search's own maps and the paired parts skipped: each net to its
    // image, as a pair of each gives it (commit 1364fac89 measured 3,000 at
    // 1.71 s, where the search copied its maps for each pair).
    let count = 1000;
    let mut devices = Vec::new();
    let mut intents = Vec::new();
    for k in 0..count {
        devices.push(nmos(
            &format!("Ma{k}"),
            [
                &format!("xa{k}"),
                &format!("ga{k}"),
                &format!("s{k}"),
                "vss",
            ],
        ));
        devices.push(nmos(
            &format!("Mb{k}"),
            [
                &format!("xb{k}"),
                &format!("gb{k}"),
                &format!("s{k}"),
                "vss",
            ],
        ));
        intents.push(sym(&format!("Ma{k}"), &format!("Mb{k}")));
    }
    let found = mirror(
        &Modules::of(&package(vec![module(
            "top",
            &[],
            devices,
            Vec::new(),
            intents,
        )])),
        "top",
    )
    .unwrap();
    for k in 0..count {
        assert_eq!(found[&format!("xa{k}")], format!("xb{k}"));
        assert_eq!(found[&format!("gb{k}")], format!("ga{k}"));
        assert_eq!(found[&format!("s{k}")], format!("s{k}"));
    }
}
