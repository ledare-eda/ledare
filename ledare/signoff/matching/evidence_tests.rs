// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use circuit_rust_proto::ledare::{
    Connection, Device, Instance, Intent, MatchGroup, Mosfet, Netlist, intent, match_group,
};
use matching_measures::Parts;
use matching_report_rust_proto::ledare::MatchingCrossing;

use super::*;
use crate::RuleResult;

fn mosfet(name: &str, s: &str, d: &str, class: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(circuit_rust_proto::ledare::device::Kind::Mosfet(Box::new(
            Mosfet {
                d: d.to_string(),
                g: "g".to_string(),
                s: s.to_string(),
                b: "b".to_string(),
                device_class: class.to_string(),
                finger_width_nm: 1000,
                length_nm: 280,
                fingers: 1,
                multiplier: 1,
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

fn netlist(devices: Vec<Device>, instances: &[(&str, &str)], matched: &[&str]) -> Netlist {
    Netlist {
        nets: ["b", "d", "g", "s"].map(String::from).to_vec(),
        devices,
        instances: (instances.iter())
            .map(|(name, module)| Instance {
                name: name.to_string(),
                module: module.to_string(),
                connections: vec![Connection {
                    port: "s".to_string(),
                    net: "s".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            })
            .collect(),
        intents: if matched.is_empty() {
            Vec::new()
        } else {
            vec![Intent {
                kind: Some(intent::Kind::Match(Box::new(MatchGroup {
                    members: matched.iter().map(|m| m.to_string()).collect(),
                    geometry: vec![match_group::Geometry::COMMON_CENTROID.into()],
                    ..Default::default()
                }))),
                ..Default::default()
            }]
        },
        ..Default::default()
    }
}

fn module_of(name: &str, body: Netlist) -> Module {
    Module {
        name: name.to_string(),
        body: Some(module::Body::Netlist(Box::new(body))),
        ..Default::default()
    }
}

/// A pair `g`, a block `h` that places it beside a transistor of its own,
/// and a parent `p` that places `h` twice and `g` once, with `x`, a
/// module that none places, among them.
fn hierarchy() -> Vec<Module> {
    let pair = vec![
        mosfet("M1", "s", "d", "core"),
        mosfet("M2", "s", "d", "core"),
    ];
    vec![
        module_of("g", netlist(pair, &[], &["M1", "M2"])),
        module_of(
            "h",
            netlist(vec![mosfet("M3", "s", "d", "core")], &[("X1", "g")], &[]),
        ),
        module_of("x", netlist(Vec::new(), &[], &[])),
        module_of(
            "p",
            netlist(Vec::new(), &[("A", "h"), ("B", "h"), ("C", "g")], &[]),
        ),
    ]
}

fn package(modules: Vec<Module>, top: &str) -> Package {
    Package {
        modules,
        top: top.to_string(),
        ..Default::default()
    }
}

/// `modules`' `name`, changed by `change`.
fn changed(mut modules: Vec<Module>, name: &str, change: impl Fn(&mut Netlist)) -> Vec<Module> {
    for module in &mut modules {
        if module.name == name
            && let Some(module::Body::Netlist(netlist)) = &mut module.body
        {
            change(netlist);
        }
    }
    modules
}

fn mosfet_of<'n>(netlist: &'n mut Netlist, name: &str) -> &'n mut Mosfet {
    let device = (netlist.devices.iter_mut())
        .find(|d| d.name == name)
        .expect("the device");
    match &mut device.kind {
        Some(circuit_rust_proto::ledare::device::Kind::Mosfet(m)) => m,
        _ => panic!("a MOSFET"),
    }
}

#[test]
fn a_module_tree_is_digested_alike_in_any_package_that_holds_it() {
    let whole = package(hierarchy(), "p");
    // The block's own circuit holds its tree alone, in another order.
    let own = {
        let mut modules = hierarchy();
        modules.retain(|m| m.name == "g" || m.name == "h");
        modules.reverse();
        package(modules, "h")
    };
    let h = circuit(&whole, "h").unwrap();
    assert_eq!(h, circuit(&own, "h").unwrap());
    assert_eq!(h.len(), 64);
    assert!(
        h.chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    );
    assert_ne!(h, circuit(&whole, "g").unwrap());
    assert_ne!(h, circuit(&whole, "p").unwrap());
    // A module that no module of the tree places changes nothing of it.
    let unplaced = changed(hierarchy(), "x", |n| n.nets.push("other".to_string()));
    assert_eq!(
        circuit(&whole, "p").unwrap(),
        circuit(&package(unplaced, "p"), "p").unwrap()
    );
}

/// Each module below changes the digests of the modules above it, and
/// of none beside it: a source and drain's nets, a device's class and an
/// intent.
#[test]
fn a_change_below_changes_each_digest_above_it() {
    let digests = |modules: Vec<Module>| {
        let found = package(modules, "p");
        ["g", "h", "p"].map(|name| circuit(&found, name).unwrap())
    };
    let before = digests(hierarchy());
    type Change = Box<dyn Fn(&mut Netlist)>;
    let changes: [(&str, Change); 4] = [
        (
            "g",
            Box::new(|n| {
                let m = mosfet_of(n, "M1");
                (m.s, m.d) = (m.d.clone(), m.s.clone());
            }),
        ),
        (
            "g",
            Box::new(|n| mosfet_of(n, "M2").device_class = "other".to_string()),
        ),
        ("g", Box::new(|n| n.intents.clear())),
        (
            "h",
            Box::new(|n| n.instances[0].connections[0].net = "d".to_string()),
        ),
    ];
    for (name, change) in changes {
        let after = digests(changed(hierarchy(), name, change));
        let at = ["g", "h", "p"].iter().position(|m| *m == name).unwrap();
        for k in 0..3 {
            assert_eq!(before[k] == after[k], k < at, "{name}: {k}");
        }
    }
}

#[test]
fn a_module_that_the_package_lacks_is_digested_by_its_name() {
    let lacking = |name: &str| {
        let modules = vec![module_of("p", netlist(Vec::new(), &[("A", name)], &[]))];
        circuit(&package(modules, "p"), "p").unwrap()
    };
    assert_eq!(lacking("y"), lacking("y"));
    assert_ne!(lacking("y"), lacking("z"));
}

#[test]
fn a_module_below_itself_is_refused() {
    let modules = vec![
        module_of("p", netlist(Vec::new(), &[("A", "q")], &[])),
        module_of("q", netlist(Vec::new(), &[("B", "p")], &[])),
    ];
    assert_eq!(
        circuit(&package(modules, "p"), "p"),
        Err("the module p is placed below itself".to_string())
    );
}

#[test]
fn a_file_s_digest_is_of_its_kind_and_bytes() {
    assert_eq!(digest(DESCRIPTOR, b"x"), digest(DESCRIPTOR, b"x"));
    assert_ne!(digest(DESCRIPTOR, b"x"), digest(CONFIGURATION, b"x"));
    assert_ne!(digest(CONFIGURATION, b""), digest(CONFIGURATION, b"x"));
}

fn measured_rule(rule: &str, passed: bool, parts: Parts) -> MeasuredRule {
    MeasuredRule {
        rule: rule.to_string(),
        value: 2.5,
        limit: 1.0,
        unit: "um".to_string(),
        passed,
        detail: "centroids 2.5 um apart along x".to_string(),
        namespace: String::new(),
        inapplicable: String::new(),
        crossings: vec![("X1".to_string(), 12.5)],
        estimate: "estimated_matched_sizes".to_string(),
        parts,
    }
}

fn measurement(error: &str) -> Measurement {
    let rules = vec![
        RuleResult {
            measured: measured_rule(
                "common_centroid",
                false,
                vec![("value".to_string(), Part::Float(2.5))],
            ),
            inner: true,
            axes: String::new(),
        },
        RuleResult {
            measured: measured_rule(
                "same_contact_positions",
                true,
                vec![
                    ("value".to_string(), Part::Float(0.0)),
                    ("count".to_string(), Part::Int(3)),
                ],
            ),
            inner: false,
            axes: String::new(),
        },
    ];
    Measurement {
        cell: "p".to_string(),
        pdk: "gf180mcuD".to_string(),
        groups: vec![
            GroupResult {
                path: "X1/X3".to_string(),
                module: "g".to_string(),
                level: "precise".to_string(),
                members: vec!["M2".to_string(), "M10".to_string()],
                unchecked: String::new(),
                frame: String::new(),
                rules,
                waivers: vec![("X1".to_string(), "why".to_string())],
                meets: "minimal".to_string(),
            },
            GroupResult {
                path: String::new(),
                module: "p".to_string(),
                level: "minimal".to_string(),
                members: vec!["X1".to_string(), "X2".to_string()],
                unchecked: "its members are instances, which have no rules yet".to_string(),
                frame: String::new(),
                rules: Vec::new(),
                waivers: Vec::new(),
                meets: String::new(),
            },
        ],
        error: error.to_string(),
        untested: vec!["X9, made by elsewhere".to_string()],
        estimated: Vec::new(),
    }
}

fn identity() -> Identity {
    Identity {
        target: "@@//b:p".to_string(),
        fingerprint: "f0".to_string(),
        provenance: Provenance {
            circuit: "c".to_string(),
            descriptor: "d".to_string(),
            configuration: "k".to_string(),
            coverage: "v".to_string(),
        },
    }
}

/// The evidence and the report are of one measurement: each says what the
/// other does of a group and its rules, the evidence with the parts beside
/// and the report with its judgments, which the evidence leaves out.
#[test]
fn the_evidence_and_the_report_are_of_one_measurement() {
    let found = measurement("");
    let evidence = found.evidence(&identity());
    let report = found.report();
    assert_eq!(evidence.format, FORMAT);
    assert_eq!(
        (evidence.target.as_str(), evidence.pdk.as_str()),
        ("@@//b:p", "gf180mcuD")
    );
    assert_eq!(
        (evidence.cell.as_str(), evidence.fingerprint.as_str()),
        ("p", "f0")
    );
    let provenance = evidence.provenance.as_option().unwrap();
    assert_eq!(
        [
            &provenance.circuit,
            &provenance.descriptor,
            &provenance.configuration,
            &provenance.coverage,
        ],
        ["c", "d", "k", "v"]
    );
    assert_eq!(
        evidence.outcome,
        EnumValue::from(matching_evidence::Outcome::MEASURED)
    );
    assert_eq!(evidence.groups.len(), report.groups.len());
    for (group, reported) in evidence.groups.iter().zip(&report.groups) {
        let named: Vec<&str> = group.members.iter().map(String::as_str).collect();
        assert_eq!(
            matching_rules::group_name(&group.path, &named),
            reported.name
        );
        assert_eq!(group.module, reported.module);
        assert_eq!(group.level, reported.level);
        assert_eq!(group.unchecked, reported.unchecked);
        assert_eq!(group.frame, "");
        assert_eq!(group.rules.len(), reported.rules.len());
        for (rule, reported) in group.rules.iter().zip(&reported.rules) {
            assert_eq!(rule.rule, reported.rule);
            assert_eq!(rule.value, reported.value);
            assert_eq!(rule.limit, reported.limit);
            assert_eq!(rule.unit, reported.unit);
            assert_eq!(rule.passed, reported.passed);
            assert_eq!(rule.detail, reported.detail);
            assert_eq!(rule.namespace, "");
            assert_eq!(rule.estimate, reported.estimate);
            assert_eq!(rule.inapplicable, reported.inapplicable);
            let crossings: Vec<MatchingCrossing> = (rule.crossings.iter())
                .map(|c| MatchingCrossing {
                    drawing: c.drawing.clone(),
                    percent: c.percent,
                    ..Default::default()
                })
                .collect();
            assert_eq!(crossings, reported.crossings);
        }
    }
    let group = &evidence.groups[0];
    assert_eq!(group.path, "X1/X3");
    assert_eq!(group.members, ["M2", "M10"]);
    assert_eq!(report.groups[0].members, ["X1/X3/M2", "X1/X3/M10"]);
    let parts: Vec<(&str, Option<&matching_part::Amount>)> = (group.rules[1].parts.iter())
        .map(|p| (p.name.as_str(), p.amount.as_ref()))
        .collect();
    assert_eq!(
        parts,
        [
            ("value", Some(&matching_part::Amount::FloatValue(0.0))),
            ("count", Some(&matching_part::Amount::IntValue(3))),
        ]
    );
    // The judgments are the report's alone.
    assert!(report.groups[0].rules[0].inner);
    assert_eq!(report.groups[0].meets, "minimal");
    assert_eq!(report.groups[0].waivers.len(), 1);
    assert_eq!(report.untested.len(), 1);
    let mut judged = found.clone();
    judged.groups[0].rules[0].inner = false;
    judged.groups[0].waivers.clear();
    judged.groups[0].meets = "none".to_string();
    judged.untested.clear();
    assert_eq!(judged.evidence(&identity()), evidence);
    assert_ne!(judged.report(), report);
}

/// A measurement that stopped is evidence of the failure, with the groups
/// up to the one that it stopped at, as the report has them.
#[test]
fn a_measurement_that_stopped_is_evidence_of_it() {
    let mut found = measurement("a net's network that can't be built");
    found.groups[0].rules.clear();
    found.groups[0].meets.clear();
    found.groups.truncate(1);
    let evidence = found.evidence(&identity());
    assert_eq!(
        evidence.outcome,
        EnumValue::from(matching_evidence::Outcome::FAILED)
    );
    assert_eq!(evidence.error, found.report().error);
    assert_eq!(evidence.groups.len(), 1);
    assert!(evidence.groups[0].rules.is_empty());
}
