// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::in_child::in_child;
use circuit_rust_proto::ledare::{
    Cards, Connection, Device, DifferentialPair, IdealResistor, Instance, MirroredPair, Mosfet,
    Polarity, Port, Sensitive, SymmetryPair, device, match_group,
};

fn nmos(name: &str, [d, g, s, b]: [&str; 4]) -> Device {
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
            finger_width_nm: 1000,
            length_nm: 500,
            fingers: 1,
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

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

fn symmetric(a: &str, b: &str) -> Intent {
    stated(intent::Kind::from(SymmetryPair {
        a: a.to_string(),
        b: b.to_string(),
        ..Default::default()
    }))
}

fn net_pair(a: &str, b: &str) -> NetPair {
    NetPair {
        a: a.to_string(),
        b: b.to_string(),
        ..Default::default()
    }
}

/// A mirror parasitics declaration of `capacitance` and `resistance`, on
/// `nets`, excluding `exclude`.
fn parasitics(
    [capacitance, resistance]: [bool; 2],
    nets: &[&str],
    exclude: &[(&str, &str)],
) -> MirrorParasitics {
    MirrorParasitics {
        capacitance,
        resistance,
        nets: names(nets),
        exclude_capacitances: exclude.iter().map(|(a, b)| net_pair(a, b)).collect(),
        ..Default::default()
    }
}

fn declared(value: MirrorParasitics) -> Intent {
    stated(intent::Kind::from(value))
}

fn group(members: &[&str], geometry: &[i32], electrical: &[i32]) -> Intent {
    stated(intent::Kind::from(MatchGroup {
        members: names(members),
        geometry: geometry
            .iter()
            .map(|value| EnumValue::from(*value))
            .collect(),
        electrical: electrical
            .iter()
            .map(|value| EnumValue::from(*value))
            .collect(),
        ..Default::default()
    }))
}

fn netlist_module(name: &str, netlist: Netlist) -> Module {
    Module {
        name: name.to_string(),
        body: Some(module::Body::from(netlist)),
        ..Default::default()
    }
}

/// schematic_test.py's differential pair with its tail, M1 and M2 on the
/// sides, M0 on the axis, with `intents`.
fn pair(intents: Vec<Intent>) -> Module {
    let mut intents = intents;
    intents.insert(0, symmetric("M1", "M2"));
    Module {
        name: "pair".to_string(),
        ports: ["i1", "i2", "o1", "o2", "bias", "vss"]
            .iter()
            .map(|net| Port {
                name: net.to_string(),
                ..Default::default()
            })
            .collect(),
        body: Some(module::Body::from(Netlist {
            nets: names(&["i2", "t", "bias", "vss", "o1", "i1", "o2"]),
            devices: vec![
                nmos("M0", ["t", "bias", "vss", "vss"]),
                nmos("M1", ["o1", "i1", "t", "vss"]),
                nmos("M2", ["o2", "i2", "t", "vss"]),
            ],
            intents,
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn package(modules: Vec<Module>) -> Package {
    Package {
        modules,
        ..Default::default()
    }
}

fn netlist_of(module: &Module) -> &Netlist {
    match &module.body {
        Some(module::Body::Netlist(netlist)) => netlist,
        other => panic!("not a netlist: {other:?}"),
    }
}

fn canonical(package: &Package) -> Package {
    canonicalize(package).expect("a package of known kinds")
}

/// The mirror parasitics of the canonical form of the pair of `intents`.
fn united(intents: Vec<Intent>) -> Vec<MirrorParasitics> {
    let canonical = canonical(&package(vec![pair(intents)]));
    netlist_of(&canonical.modules[0])
        .intents
        .iter()
        .filter_map(|intent| match &intent.kind {
            Some(intent::Kind::MirrorParasitics(value)) => Some((**value).clone()),
            _ => None,
        })
        .collect()
}

/// `message`'s encoding with an unknown varint field, 1000, of `value`
/// after its known ones, decoded again.
fn with_unknown<M: Message>(message: &M, value: u8) -> M {
    let mut bytes = message.encode_to_vec();
    bytes.extend([0xc0, 0x3e, value]);
    M::decode_from_slice(&bytes).expect("a message with an unknown field")
}

fn has_unknown<M: Message>(message: &M, value: u8) -> bool {
    message.encode_to_vec().ends_with(&[0xc0, 0x3e, value])
}

#[test]
fn an_empty_packages_hash_is_that_of_no_bytes() {
    assert_eq!(
        content_hash(&Package::default()),
        Ok("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855".to_string())
    );
}

#[test]
fn orders_that_carry_no_meaning_are_sorted() {
    let cell = netlist_module(
        "cell",
        Netlist {
            nets: names(&["b", "a"]),
            instances: vec![
                Instance {
                    name: "X2".to_string(),
                    module: "child".to_string(),
                    connections: vec![
                        Connection {
                            port: "q".to_string(),
                            net: "a".to_string(),
                            ..Default::default()
                        },
                        Connection {
                            port: "p".to_string(),
                            net: "b".to_string(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                },
                Instance {
                    name: "X1".to_string(),
                    module: "child".to_string(),
                    ..Default::default()
                },
            ],
            devices: vec![
                nmos("M2", ["a", "a", "a", "a"]),
                nmos("M1", ["b", "b", "b", "b"]),
            ],
            intents: vec![
                symmetric("X2", "X1"),
                stated(intent::Kind::from(MirroredPair {
                    a: "M2".to_string(),
                    b: "M1".to_string(),
                    ..Default::default()
                })),
            ],
            ..Default::default()
        },
    );
    let mut child = netlist_module("child", Netlist::default());
    child.ports = ["q", "p"]
        .iter()
        .map(|name| Port {
            name: name.to_string(),
            ..Default::default()
        })
        .collect();
    let canonical = canonical(&package(vec![cell, child]));
    let [cell, child] = &canonical.modules[..] else {
        panic!("two modules: {canonical:?}");
    };
    assert_eq!((cell.name.as_str(), child.name.as_str()), ("cell", "child"));
    // A module's ports keep their order, its `.subckt` card's.
    let ports: Vec<&str> = child.ports.iter().map(|port| port.name.as_str()).collect();
    assert_eq!(ports, ["q", "p"]);
    let netlist = netlist_of(cell);
    assert_eq!(netlist.nets, names(&["a", "b"]));
    let instances: Vec<&str> = netlist.instances.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(instances, ["X1", "X2"]);
    let ports: Vec<&str> = netlist.instances[1]
        .connections
        .iter()
        .map(|connection| connection.port.as_str())
        .collect();
    assert_eq!(ports, ["p", "q"]);
    let devices: Vec<&str> = netlist.devices.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(devices, ["M1", "M2"]);
    let pairs: Vec<(&str, &str)> = netlist
        .intents
        .iter()
        .map(|intent| match &intent.kind {
            Some(intent::Kind::Symmetry(pair)) => (pair.a.as_str(), pair.b.as_str()),
            Some(intent::Kind::Mirrored(pair)) => (pair.a.as_str(), pair.b.as_str()),
            other => panic!("not a pair: {other:?}"),
        })
        .collect();
    // Sorted by their encodings: a symmetric pair's field comes first.
    assert_eq!(pairs, [("X1", "X2"), ("M1", "M2")]);
    assert_eq!(canonicalize(&canonical), Ok(canonical.clone()));
}

#[test]
fn matched_groups_of_the_same_members_are_one() {
    let unit = match_group::Geometry::UNIT_DEVICES.to_i32();
    let proximity = match_group::Geometry::PROXIMITY.to_i32();
    let drops = match_group::Electrical::WIRING_DROP_MATCH.to_i32();
    let canonical = canonical(&package(vec![pair(vec![
        group(&["M2", "M1"], &[proximity, unit, 99], &[]),
        group(&["M1", "M2"], &[unit, -1], &[drops, drops]),
        // A group of no property is kept as stated, its members unsorted,
        // once though stated twice.
        group(&["M2", "M1"], &[], &[]),
        group(&["M2", "M1"], &[], &[]),
    ])]));
    let groups: Vec<&MatchGroup> = netlist_of(&canonical.modules[0])
        .intents
        .iter()
        .filter_map(|intent| match &intent.kind {
            Some(intent::Kind::Match(group)) => Some(&**group),
            _ => None,
        })
        .collect();
    let [kept, merged] = groups[..] else {
        panic!("two groups: {groups:?}");
    };
    assert_eq!(kept.members, names(&["M2", "M1"]));
    assert!(kept.geometry.is_empty() && kept.electrical.is_empty());
    assert_eq!(merged.members, names(&["M1", "M2"]));
    let geometry: Vec<i32> = merged.geometry.iter().map(EnumValue::to_i32).collect();
    assert_eq!(geometry, [-1, unit, proximity, 99]);
    let electrical: Vec<i32> = merged.electrical.iter().map(EnumValue::to_i32).collect();
    assert_eq!(electrical, [drops]);
}

#[test]
fn an_intent_stated_twice_is_kept_once() {
    let sensitive = stated(intent::Kind::from(Sensitive {
        net: "i1".to_string(),
        ..Default::default()
    }));
    let canonical = canonical(&package(vec![pair(vec![
        sensitive.clone(),
        symmetric("M2", "M1"),
        sensitive.clone(),
    ])]));
    // Sorted by their encodings: a symmetric pair's field comes first.
    assert_eq!(
        netlist_of(&canonical.modules[0]).intents,
        [symmetric("M1", "M2"), sensitive]
    );
}

#[test]
fn mirror_parasitics_unite_by_property() {
    let both = [true, true];
    // Two scopes are one of their nets.
    assert_eq!(
        united(vec![
            declared(parasitics(both, &["i2"], &[])),
            declared(parasitics(both, &["i1"], &[])),
        ]),
        [parasitics(both, &["i1", "i2"], &[])]
    );
    // A scope of every net covers a narrower one.
    assert_eq!(
        united(vec![
            declared(parasitics(both, &["i1"], &[])),
            declared(parasitics(both, &[], &[])),
        ]),
        [parasitics(both, &[], &[])]
    );
    // A capacitance and a resistance of different scopes stay apart.
    assert_eq!(
        united(vec![
            declared(parasitics([false, true], &["i1"], &[])),
            declared(parasitics([true, false], &[], &[])),
        ]),
        [
            parasitics([true, false], &[], &[]),
            parasitics([false, true], &["i1"], &[]),
        ]
    );
}

#[test]
fn an_exclusion_stays_where_every_declaration_that_covers_it_states_it() {
    let capacitance = [true, false];
    // Named by either side, by the pair that comes first: i1–t is i2–t's
    // mirror image. A resistance has no exclusions, so a declaration of
    // both is two, the shorter's encoding first.
    assert_eq!(
        united(vec![declared(parasitics(
            [true, true],
            &[],
            &[("t", "i2"), ("vss", "o2")]
        ))]),
        [
            parasitics([false, true], &[], &[]),
            parasitics(capacitance, &[], &[("i1", "t"), ("o1", "vss")]),
        ]
    );
    // Another declaration of every net restores the comparison.
    assert_eq!(
        united(vec![
            declared(parasitics(capacitance, &[], &[("o1", "vss")])),
            declared(parasitics(capacitance, &[], &[])),
        ]),
        [parasitics(capacitance, &[], &[])]
    );
    // One that selects no net of the comparison doesn't.
    assert_eq!(
        united(vec![
            declared(parasitics(capacitance, &[], &[("o1", "vss")])),
            declared(parasitics(capacitance, &["i1"], &[])),
        ]),
        [parasitics(capacitance, &[], &[("o1", "vss")])]
    );
    // Scoped exclusions combine by the comparison that they name: vss's
    // declaration covers o1–vss, and o1's not i1–vss.
    assert_eq!(
        united(vec![
            declared(parasitics(capacitance, &["o1"], &[("o1", "vss")])),
            declared(parasitics(capacitance, &["vss"], &[("i1", "vss")])),
        ]),
        [parasitics(capacitance, &["o1", "vss"], &[("i1", "vss")])]
    );
}

#[test]
fn a_declaration_that_doesnt_resolve_is_kept_as_stated_once() {
    let both = [true, true];
    for value in [
        // A net that the module lacks, as stated, its nets unsorted.
        parasitics(both, &["vss", "typo"], &[]),
        // No property.
        parasitics([false, false], &[], &[]),
        // An exclusion that is its own mirror image, or that names a net
        // that the module lacks: ExclusionError.
        parasitics(both, &[], &[("o2", "o1")]),
        parasitics(both, &[], &[("o1", "typo")]),
    ] {
        let found = united(vec![
            declared(value.clone()),
            declared(parasitics(both, &[], &[])),
            declared(value.clone()),
        ]);
        let mut expected = vec![value.clone(), parasitics(both, &[], &[])];
        expected.sort_by_key(|value| declared(value.clone()).encode_to_vec());
        assert_eq!(found, expected, "{value:?}");
    }
    // Pairs that are no symmetry: SymmetryError.
    let mut module = pair(vec![declared(parasitics(both, &[], &[("o1", "vss")]))]);
    if let Some(module::Body::Netlist(netlist)) = &mut module.body {
        netlist.devices[2] = nmos("M2", ["o2", "i2", "vss", "vss"]);
    }
    let canonical = canonical(&package(vec![module]));
    assert_eq!(
        netlist_of(&canonical.modules[0]).intents[1],
        declared(parasitics(both, &[], &[("o1", "vss")]))
    );
}

#[test]
fn a_device_of_no_kind_that_the_exclusions_read_is_unsupported() {
    let mut module = pair(vec![declared(parasitics(
        [true, true],
        &[],
        &[("o1", "vss")],
    ))]);
    if let Some(module::Body::Netlist(netlist)) = &mut module.body {
        netlist.devices.push(Device {
            name: "M3".to_string(),
            ..Default::default()
        });
    }
    let package = package(vec![module]);
    assert!(canonicalize(&package).is_err());
    assert!(content_hash(&package).is_err());
    assert!(matches!(
        module_hash(&package, "pair"),
        Err(Failure::Unsupported(_))
    ));
    // Without exclusions the symmetry isn't read.
    let mut module = pair(vec![declared(parasitics([true, true], &[], &[]))]);
    if let Some(module::Body::Netlist(netlist)) = &mut module.body {
        netlist.devices.push(Device {
            name: "M3".to_string(),
            ..Default::default()
        });
    }
    assert!(canonicalize(&self::package(vec![module])).is_ok());
}

#[test]
fn mirror_parasitics_go_to_the_last_module_of_their_name() {
    let first = netlist_module(
        "cell",
        Netlist {
            nets: names(&["a"]),
            intents: vec![declared(parasitics([true, false], &[], &[]))],
            ..Default::default()
        },
    );
    let second = netlist_module(
        "cell",
        Netlist {
            nets: names(&["c"]),
            intents: vec![declared(parasitics([false, true], &["c"], &[]))],
            ..Default::default()
        },
    );
    let both = canonical(&package(vec![first.clone(), second]));
    assert!(netlist_of(&both.modules[0]).intents.is_empty());
    assert_eq!(
        netlist_of(&both.modules[1]).intents,
        [
            declared(parasitics([true, false], &[], &[])),
            declared(parasitics([false, true], &["c"], &[])),
        ]
    );
    // Where the last is of external SPICE, or of no body, it becomes a
    // netlist of them, as the Python's writing into `module.netlist` sets
    // the oneof's field.
    for body in [Some(module::Body::from(Cards::default())), None] {
        let last = Module {
            name: "cell".to_string(),
            body,
            ..Default::default()
        };
        let canonical = canonical(&package(vec![first.clone(), last]));
        assert_eq!(
            canonical.modules[1].body,
            Some(module::Body::from(Netlist {
                intents: vec![declared(parasitics([true, false], &[], &[]))],
                ..Default::default()
            }))
        );
    }
}

#[test]
fn unknown_fields_stay_where_the_python_copies_and_go_where_it_builds_anew() {
    let both = [true, true];
    let kept = with_unknown(&symmetric("M2", "M1"), 1);
    let group = with_unknown(
        &stated(intent::Kind::from(with_unknown(
            &MatchGroup {
                members: names(&["M1", "M2"]),
                geometry: vec![match_group::Geometry::UNIT_DEVICES.into()],
                ..Default::default()
            },
            2,
        ))),
        3,
    );
    let invalid = with_unknown(
        &declared(with_unknown(&parasitics(both, &["typo"], &[]), 4)),
        5,
    );
    let valid = with_unknown(&declared(with_unknown(&parasitics(both, &[], &[]), 6)), 7);
    let module = with_unknown(&pair(vec![kept, group, invalid, valid]), 8);
    let package = with_unknown(&self::package(vec![module]), 9);
    let canonical = canonical(&package);
    assert!(has_unknown(&canonical, 9));
    assert!(has_unknown(&canonical.modules[0], 8));
    let intents = &netlist_of(&canonical.modules[0]).intents;
    // The symmetric pair is copied, the merged group and the united
    // declaration built anew, and the declaration kept as stated keeps
    // its own unknown field but not its intent's.
    let found: Vec<u8> = (1..=7)
        .filter(|value| {
            intents.iter().any(|intent| {
                has_unknown(intent, *value)
                    || match &intent.kind {
                        Some(intent::Kind::Symmetry(pair)) => has_unknown(&**pair, *value),
                        Some(intent::Kind::Match(group)) => has_unknown(&**group, *value),
                        Some(intent::Kind::MirrorParasitics(parasitics)) => {
                            has_unknown(&**parasitics, *value)
                        }
                        _ => false,
                    }
            })
        })
        .collect();
    assert_eq!(found, [1, 4]);
    // A closure is built anew, but its modules copied.
    let closure = closure(&package, "pair").expect("the module");
    assert!(!has_unknown(&closure, 9));
    assert!(has_unknown(&closure.modules[0], 8));
}

#[test]
fn a_closure_is_the_module_and_what_it_instantiates() {
    let instance = |name: &str, module: &str| Instance {
        name: name.to_string(),
        module: module.to_string(),
        ..Default::default()
    };
    let top = netlist_module(
        "top",
        Netlist {
            instances: vec![instance("X1", "b"), instance("X2", "a")],
            ..Default::default()
        },
    );
    let b = netlist_module(
        "b",
        Netlist {
            instances: vec![instance("X1", "a")],
            ..Default::default()
        },
    );
    let a = Module {
        name: "a".to_string(),
        body: Some(module::Body::from(Cards::default())),
        ..Default::default()
    };
    let unused = netlist_module("unused", Netlist::default());
    let mut last_a = a.clone();
    last_a.ports.push(Port {
        name: "p".to_string(),
        ..Default::default()
    });
    let package = package(vec![top.clone(), unused, a, b.clone(), last_a.clone()]);
    assert_eq!(
        closure(&package, "top"),
        Ok(Package {
            modules: vec![last_a, b.clone(), top],
            top: "top".to_string(),
            ..Default::default()
        })
    );
    assert!(closure(&package, "none").is_err());
    let lacking = self::package(vec![b]);
    assert!(closure(&lacking, "b").is_err());
    assert!(matches!(
        module_hash(&lacking, "b"),
        Err(Failure::Missing(_))
    ));
}

#[test]
fn a_modules_hash_is_not_of_its_own_name() {
    let child = netlist_module("child", Netlist::default());
    let parent = |name: &str| {
        netlist_module(
            name,
            Netlist {
                instances: vec![Instance {
                    name: "X1".to_string(),
                    module: "child".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            },
        )
    };
    let package = |name: &str| Package {
        modules: vec![parent(name), child.clone()],
        top: name.to_string(),
        ..Default::default()
    };
    let hash = module_hash(&package("parent"), "parent").expect("the module");
    assert_eq!(hash.len(), 64);
    assert_eq!(module_hash(&package("other"), "other"), Ok(hash.clone()));
    // It is the content hash of its closure, its name and the top empty.
    assert_eq!(
        content_hash(&Package {
            modules: vec![child.clone(), parent("")],
            ..Default::default()
        }),
        Ok(hash.clone())
    );
    // A child's content is the parent's.
    let mut wider = package("parent");
    wider.modules[1].ports.push(Port {
        name: "p".to_string(),
        ..Default::default()
    });
    assert_ne!(module_hash(&wider, "parent"), Ok(hash));
}

/// Commit 0e6f46d7f's chain: `depth` testbench modules, each with
/// symmetric ideal resistors from `a` and `b` to `vss` and, but the last,
/// the next on its axis; the first excludes the capacitance between `a`
/// and `vss`, whose resolution reads the mirror of every module below it.
fn chain(depth: usize) -> Package {
    let resistor = |name: &str, a: &str| Device {
        name: name.to_string(),
        kind: Some(device::Kind::from(IdealResistor {
            a: a.to_string(),
            b: "vss".to_string(),
            ohms: 1.0,
            ..Default::default()
        })),
        ..Default::default()
    };
    let nets = ["a", "b", "vss"];
    let modules = (0..depth)
        .map(|level| {
            let mut intents = vec![symmetric("R1", "R2")];
            if level == 0 {
                intents.push(declared(parasitics([true, false], &[], &[("a", "vss")])));
            }
            let instances = if level + 1 < depth {
                vec![Instance {
                    name: "X".to_string(),
                    module: format!("m{}", level + 1),
                    connections: nets
                        .iter()
                        .map(|net| Connection {
                            port: net.to_string(),
                            net: net.to_string(),
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                }]
            } else {
                vec![]
            };
            Module {
                name: format!("m{level}"),
                kind: module::Kind::TESTBENCH.into(),
                ports: nets
                    .iter()
                    .map(|net| Port {
                        name: net.to_string(),
                        ..Default::default()
                    })
                    .collect(),
                body: Some(module::Body::from(Netlist {
                    nets: names(&nets),
                    instances,
                    devices: vec![resistor("R1", "a"), resistor("R2", "b")],
                    intents,
                    ..Default::default()
                })),
                ..Default::default()
            }
        })
        .collect();
    Package {
        modules,
        top: "m0".to_string(),
        ..Default::default()
    }
}

#[test]
fn an_exclusion_through_blocks_however_deep_takes_no_stack_by_their_depth() {
    // A thousand blocks deep, each on the axis of the one above: through
    // the exclusion's resolution, the symmetry's first port overflowed a
    // thread of 2 MiB at 250 (commit 0e6f46d7f), where the Python's
    // recursion passes its limit.
    in_child(
        "canonical::tests::an_exclusion_through_blocks_however_deep_takes_no_stack_by_their_depth",
        || {
            let deep = chain(1000);
            let canonical = canonicalize(&deep).expect("a package of known kinds");
            assert_eq!(canonical.modules[0].name, "m0");
            assert_eq!(
                netlist_of(&canonical.modules[0]).intents,
                [
                    symmetric("R1", "R2"),
                    declared(parasitics([true, false], &[], &[("a", "vss")])),
                ]
            );
            let hash = module_hash(&deep, "m0").expect("the module");
            let mut renamed = deep;
            renamed.modules[0].name = "root".to_string();
            assert_eq!(module_hash(&renamed, "root"), Ok(hash));
        },
    );
}

#[test]
fn port_groups_change_canonical_bytes_and_hash_while_ungrouped_stays_unchanged() {
    let base = package(vec![pair(vec![])]);
    let base_bytes = canonical(&base).encode_to_vec();
    let base_hash = module_hash(&base, "pair").expect("base hash");

    // Explicitly setting group to "" is identical byte-for-byte to ungrouped.
    let mut explicit_empty = base.clone();
    for port in &mut explicit_empty.modules[0].ports {
        port.group = String::new();
    }
    assert_eq!(canonical(&explicit_empty).encode_to_vec(), base_bytes);
    assert_eq!(module_hash(&explicit_empty, "pair"), Ok(base_hash.clone()));

    // Adding a group to existing ports changes bytes and hash even with identical flat ports.
    let mut grouped = base.clone();
    grouped.modules[0].ports[0].group = "inputs".to_string();
    grouped.modules[0].ports[1].group = "inputs".to_string();
    let grouped_bytes = canonical(&grouped).encode_to_vec();
    let grouped_hash = module_hash(&grouped, "pair").expect("grouped hash");
    assert_ne!(grouped_bytes, base_bytes);
    assert_ne!(grouped_hash, base_hash);

    // Renaming the group or changing membership changes the hash too.
    let mut renamed_group = grouped.clone();
    renamed_group.modules[0].ports[0].group = "diff_in".to_string();
    renamed_group.modules[0].ports[1].group = "diff_in".to_string();
    assert_ne!(
        module_hash(&renamed_group, "pair").expect("renamed group hash"),
        grouped_hash
    );
}

#[test]
fn differential_pairs_canonicalize_order_deduplicate_and_change_hash() {
    let diff = |a: &str, b: &str| {
        stated(intent::Kind::from(DifferentialPair {
            a: a.to_string(),
            b: b.to_string(),
            ..Default::default()
        }))
    };
    let base = package(vec![pair(vec![])]);
    let forward = package(vec![pair(vec![diff("M1", "M2")])]);
    let reversed = package(vec![pair(vec![diff("M2", "M1"), diff("M1", "M2")])]);

    let canon_forward = canonical(&forward);
    let canon_reversed = canonical(&reversed);
    assert_eq!(canon_forward, canon_reversed);
    assert_eq!(
        crate::intents::differential_pairs(&canon_forward.modules[0]),
        std::collections::BTreeSet::from([("M1", "M2")])
    );
    assert_ne!(
        module_hash(&forward, "pair").expect("forward hash"),
        module_hash(&base, "pair").expect("base hash")
    );
    assert_eq!(
        module_hash(&forward, "pair"),
        module_hash(&reversed, "pair")
    );
}
