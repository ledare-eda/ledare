// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use circuit_rust_proto::ledare::{
    Device, Instance, Intent, MirrorParasitics, MirroredPair, Mosfet, NetPair, Netlist, Polarity,
    SymmetryPair, device,
};

fn nmos(name: &str, [d, g, s]: [&str; 3]) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::from(Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: "vss".to_string(),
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

fn symmetric(a: &str, b: &str) -> Intent {
    stated(intent::Kind::Symmetry(Box::new(SymmetryPair {
        a: a.to_string(),
        b: b.to_string(),
        ..Default::default()
    })))
}

fn parasitics(nets: &[&str], capacitance: bool, resistance: bool) -> Intent {
    stated(intent::Kind::MirrorParasitics(Box::new(MirrorParasitics {
        nets: nets.iter().map(|n| n.to_string()).collect(),
        capacitance,
        resistance,
        ..Default::default()
    })))
}

/// A pair, M1 and M2, on its tail, M0, with `intents`; `instances` of its
/// netlist.
fn package(intents: Vec<Intent>, instances: Vec<Instance>) -> Package {
    let nets = ["bias", "inn", "inp", "outn", "outp", "tail", "vss"];
    Package {
        top: "cell".to_string(),
        modules: vec![Module {
            name: "cell".to_string(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: nets.iter().map(|n| n.to_string()).collect(),
                devices: vec![
                    nmos("M0", ["tail", "bias", "vss"]),
                    nmos("M1", ["outn", "inp", "tail"]),
                    nmos("M2", ["outp", "inn", "tail"]),
                ],
                instances,
                intents,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn matched(package: &Package, net: &str) -> Result<Matched, String> {
    matched_nets(package, &package.modules[0], net)
}

#[test]
fn a_pair_is_its_net_and_its_image_with_what_selects_it() {
    let both = package(
        vec![
            symmetric("M1", "M2"),
            parasitics(&["outp", "outn"], true, true),
        ],
        Vec::new(),
    );
    assert_eq!(
        matched(&both, "outp"),
        Ok(Matched {
            a: "outp".to_string(),
            b: "outn".to_string(),
            capacitance: true,
            resistance: true,
        })
    );
    // A whole module's resistances alone.
    let resistance = package(
        vec![symmetric("M1", "M2"), parasitics(&[], false, true)],
        Vec::new(),
    );
    let found = matched(&resistance, "inp").expect("a pair");
    assert_eq!(
        (found.b.as_str(), found.capacitance, found.resistance),
        ("inn", false, true)
    );
}

#[test]
fn a_capacitance_that_the_declaration_excludes_selects_no_pair() {
    // Each of outp's comparisons with another net is excluded but the one
    // with its own image, which is no comparison.
    let mut excluded = MirrorParasitics {
        nets: vec!["outp".to_string()],
        capacitance: true,
        ..Default::default()
    };
    for other in ["bias", "inn", "inp", "tail", "vss"] {
        excluded.exclude_capacitances.push(NetPair {
            a: "outp".to_string(),
            b: other.to_string(),
            ..Default::default()
        });
    }
    let package = package(
        vec![
            symmetric("M1", "M2"),
            stated(intent::Kind::MirrorParasitics(Box::new(excluded))),
        ],
        Vec::new(),
    );
    assert_eq!(
        matched(&package, "outp"),
        Err("outp, outn: no parasitic symmetry intent covers pair".to_string())
    );
}

#[test]
fn a_net_that_the_schematic_hasnt_is_refused_before_its_counterpart_is_sought() {
    // A net that the module hasn't is refused in the words of every step
    // that finds one (`statements::net_problem`), before anything else of
    // the query, hierarchy among it; a net of the module's that is its own
    // image has no distinct counterpart.
    let pair = || vec![symmetric("M1", "M2"), parasitics(&[], true, true)];
    let instance = Instance {
        name: "X1".to_string(),
        module: "cell".to_string(),
        ..Default::default()
    };
    for package in [package(pair(), Vec::new()), package(pair(), vec![instance])] {
        assert_eq!(
            matched(&package, "nowhere"),
            Err("cell has no net 'nowhere'".to_string())
        );
    }
    assert_eq!(
        matched(&package(pair(), Vec::new()), "tail"),
        Err("tail: no distinct schematic counterpart".to_string())
    );
}

#[test]
fn what_establishes_no_pair_is_refused_in_matched_nets_words() {
    let pair = || vec![symmetric("M1", "M2"), parasitics(&[], true, true)];
    let instance = Instance {
        name: "X1".to_string(),
        module: "cell".to_string(),
        ..Default::default()
    };
    let mirrored = stated(intent::Kind::Mirrored(Box::new(MirroredPair {
        a: "M1".to_string(),
        b: "M2".to_string(),
        ..Default::default()
    })));
    let unrelated = vec![symmetric("M1", "M2"), parasitics(&["tail"], true, true)];
    for (package, net, words) in [
        (
            package(pair(), vec![instance]),
            "outp",
            "outp: intent assistance does not handle hierarchy (X1)",
        ),
        (
            package(vec![mirrored], Vec::new()),
            "outp",
            "outp: partial mirrored-device intent is unsupported",
        ),
        (
            package(vec![parasitics(&[], true, true)], Vec::new()),
            "outp",
            "outp: no declared full circuit symmetry",
        ),
        (
            package(pair(), Vec::new()),
            "tail",
            "tail: no distinct schematic counterpart",
        ),
        (
            package(unrelated, Vec::new()),
            "outp",
            "outp, outn: no parasitic symmetry intent covers pair",
        ),
    ] {
        assert_eq!(matched(&package, net), Err(words.to_string()), "{words}");
    }
    // A symmetric pair that is no symmetry of the circuit: M0 and M1 don't
    // map the nets onto themselves.
    let invalid = package(vec![symmetric("M0", "M1")], Vec::new());
    let refused = matched(&invalid, "outp").expect_err("no symmetry");
    assert!(
        refused.starts_with("outp: invalid schematic symmetry: "),
        "{refused}"
    );
}
