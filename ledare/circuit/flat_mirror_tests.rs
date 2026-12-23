// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the symmetry check's tests of a pair and of placed halves don't hold
//! of the mirror images (ledare/signoff/symmetry/compare_tests.rs).

use circuit_rust_proto::ledare::{
    Connection, Device, Instance, Intent, MirroredPair, Module, Mosfet, Netlist as Circuit, Port,
    device, intent,
};

use super::*;

/// A chain of `levels` modules, `m0` the top, each instantiating the next.
fn chain(levels: usize) -> Package {
    Package {
        top: "m0".into(),
        modules: (0..levels)
            .map(|k| Module {
                name: format!("m{k}"),
                body: Some(Body::Netlist(Box::new(Circuit {
                    nets: vec!["n".into()],
                    instances: if k + 1 < levels {
                        vec![Instance {
                            name: "0".into(),
                            module: format!("m{}", k + 1),
                            ..Default::default()
                        }]
                    } else {
                        Vec::new()
                    },
                    ..Default::default()
                }))),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn the_mirror_s_walk_is_refused_levels_deep_as_the_names_walk_is() {
    let found = flat_mirror(&chain(LEVELS), Pairs::SymmetricAndTopMirrored).unwrap();
    let deepest = format!("{}n", "X0.".repeat(LEVELS - 1));
    assert_eq!(found.net(&deepest), deepest);
    assert!(found.nets.contains_key(&deepest));
    assert_eq!(
        flat_mirror(&chain(LEVELS + 1), Pairs::SymmetricAndTopMirrored).unwrap_err(),
        Raised::new("RecursionError", "maximum recursion depth exceeded")
    );
}

/// The input pair of an amplifier with its cascodes, whose outputs `x` and `out`
/// differ, so that its pairs are only mirrored; placed by `stage` as X1, which
/// the top module places as X0.
fn placed_amplifier() -> Package {
    let names = |names: &[&str]| -> Vec<String> { names.iter().map(|&n| n.into()).collect() };
    let mosfet = |name: &str, d: &str, g: &str, s: &str| Device {
        name: name.into(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.into(),
            g: g.into(),
            s: s.into(),
            b: "vss".into(),
            cell: "nfet".into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mirrored = |a: &str, b: &str| Intent {
        kind: Some(intent::Kind::Mirrored(Box::new(MirroredPair {
            a: a.into(),
            b: b.into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let ports = ["inn", "inp", "out", "vss"];
    let module = |name: &str, circuit: Circuit| Module {
        name: name.into(),
        ports: (ports.iter())
            .map(|&port| Port {
                name: port.into(),
                ..Default::default()
            })
            .collect(),
        body: Some(Body::from(circuit)),
        ..Default::default()
    };
    let placing = |name: &str, placed: &str| Circuit {
        nets: names(&ports),
        instances: vec![Instance {
            name: name.into(),
            module: placed.into(),
            connections: (ports.iter())
                .map(|&port| Connection {
                    port: port.into(),
                    net: port.into(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let amplifier = Circuit {
        nets: names(&["f1", "f2", "inn", "inp", "out", "tail", "vss", "x"]),
        devices: vec![
            mosfet("M1", "f1", "inp", "tail"),
            mosfet("M2", "f2", "inn", "tail"),
            mosfet("M3", "x", "vss", "f1"),
            mosfet("M4", "out", "vss", "f2"),
            mosfet("M5", "x", "x", "vss"),
        ],
        intents: vec![mirrored("M1", "M2"), mirrored("M3", "M4")],
        ..Default::default()
    };
    Package {
        top: "top".into(),
        modules: vec![
            module("top", placing("X0", "stage")),
            module("stage", placing("X1", "amplifier")),
            module("amplifier", amplifier),
        ],
        ..Default::default()
    }
}

#[test]
fn a_placed_blocks_mirrored_pairs_give_images_where_every_pair_counts() {
    let package = placed_amplifier();
    let found = flat_mirror(&package, Pairs::All).unwrap();
    assert_eq!(found.net("XX0.XX1.f1"), "XX0.XX1.f2");
    assert_eq!(found.net("XX0.XX1.f2"), "XX0.XX1.f1");
    assert_eq!(found.device("XX0.XX1.M3"), "XX0.XX1.M4");
    assert_eq!(found.net_name("XX0.XX1.f1"), "X0/X1/f1");
    // `x` faces a port, `out`, whose image the top module says.
    assert_eq!(found.unmirrored, BTreeSet::from(["XX0.XX1.x".to_string()]));
    for net in ["inp", "inn", "out", "XX0.XX1.tail"] {
        assert_eq!(found.nets[net], net);
    }
    // The symmetry check's images leave them to the block's own check.
    let checked = flat_mirror(&package, Pairs::SymmetricAndTopMirrored).unwrap();
    assert_eq!(checked, flat_mirror(&package, Pairs::Symmetric).unwrap());
    assert!(checked.unmirrored.is_empty());
    assert!(checked.nets.iter().all(|(net, image)| net == image));
}
