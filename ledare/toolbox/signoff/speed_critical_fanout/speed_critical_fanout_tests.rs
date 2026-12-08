// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The fanout's walk on circuits made up for it, its words, its errors in
//! the Python's order, the work that a net's walk costs, and a deep
//! hierarchy on a small stack. speed_critical_fanout_fixtures_test holds the
//! rest, on circuits that the schematic API builds.

use circuit_rust_proto::ledare::{
    Connection, Device, Instance, Intent, Module, Mosfet, Netlist, Package, SpeedCritical, device,
    intent, module,
};
use signoff_rust_proto::ledare::FanoutLimit;

use super::*;

fn mosfet(name: &str, g: &str) -> Device {
    Device {
        name: name.to_owned(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: "d".to_owned(),
            g: g.to_owned(),
            s: "s".to_owned(),
            b: "b".to_owned(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn placed(name: &str, module: &str, connections: &[(&str, &str)]) -> Instance {
    Instance {
        name: name.to_owned(),
        module: module.to_owned(),
        connections: connections
            .iter()
            .map(|(port, net)| Connection {
                port: (*port).to_owned(),
                net: (*net).to_owned(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn stated(net: &str) -> Intent {
    Intent {
        kind: Some(intent::Kind::SpeedCritical(Box::new(SpeedCritical {
            net: net.to_owned(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn netlist(
    name: &str,
    devices: Vec<Device>,
    instances: Vec<Instance>,
    intents: Vec<Intent>,
) -> Module {
    Module {
        name: name.to_owned(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            devices,
            instances,
            intents,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn spice(name: &str) -> Module {
    Module {
        name: name.to_owned(),
        body: Some(module::Body::Cards(Box::default())),
        ..Default::default()
    }
}

fn package(top: &str, modules: Vec<Module>) -> Package {
    Package {
        top: top.to_owned(),
        modules,
        ..Default::default()
    }
}

fn limit(at_most: i32) -> SpeedCriticalFanout {
    SpeedCriticalFanout {
        answer: Some(Answer::Limits(Box::new(FanoutLimit {
            at_most,
            ..Default::default()
        }))),
        source: "src".to_owned(),
        guideline: true,
        ..Default::default()
    }
}

/// A block whose `clk` drives M1 and M3, and, through X1's `ck`, the
/// inverter's M1 twice (two ports on it), and X2, which states its own.
fn block() -> Package {
    let inverter = netlist(
        "inv",
        vec![mosfet("M1", "a"), mosfet("M2", "b")],
        vec![],
        vec![stated("b")],
    );
    let top = netlist(
        "top",
        vec![mosfet("M3", "clk"), mosfet("M10", "x"), mosfet("M1", "clk")],
        vec![
            placed("X1", "inv", &[("a", "clk"), ("b", "y")]),
            placed("X2", "inv", &[("a", "clk"), ("a", "clk")]),
        ],
        vec![stated("clk"), stated("clk")],
    );
    package("top", vec![inverter, top])
}

#[test]
fn a_nets_gates_through_the_hierarchy_each_once() {
    let found = nets(&block()).unwrap();
    assert_eq!(
        found,
        [
            Net {
                item: "X1/b".to_owned(),
                net: "y".to_owned(),
                devices: vec!["X1:M2".to_owned()],
            },
            Net {
                item: "X2/b".to_owned(),
                net: "X2:b".to_owned(),
                devices: vec!["X2:M2".to_owned()],
            },
            Net {
                item: "clk".to_owned(),
                net: "clk".to_owned(),
                devices: ["M1", "M3", "X1:M1", "X2:M1"].map(str::to_owned).to_vec(),
            },
        ]
    );
    assert_eq!(held(&block()), Ok(3));
}

#[test]
fn the_findings_against_the_figure() {
    let found = findings(&block(), &limit(2)).unwrap();
    let clk = found.iter().find(|f| f.item == "clk").unwrap();
    assert_eq!((clk.value, clk.limit, clk.ratio), (4.0, 2.0, 2.0));
    assert_eq!(clk.context, "M1, M3, X1:M1 and X2:M1");
    assert_eq!((clk.unit.as_str(), clk.source.as_str()), ("devices", "src"));
    assert!(clk.guideline);
    // Of the net and each device that it drives, all of them; a placed
    // block's net by the outermost module that has it, the block's own
    // where a port carries it out, and by its path where none does.
    assert_eq!(
        (clk.nets.as_slice(), clk.devices.as_slice()),
        (
            &["clk".to_owned()][..],
            &["M1", "M3", "X1:M1", "X2:M1"].map(str::to_owned)[..]
        )
    );
    let nets: Vec<(&str, &[String])> = found
        .iter()
        .map(|f| (f.item.as_str(), f.nets.as_slice()))
        .collect();
    assert_eq!(
        nets,
        [
            ("X1/b", &["y".to_owned()][..]),
            ("X2/b", &["X2:b".to_owned()][..]),
            ("clk", &["clk".to_owned()][..]),
        ]
    );
    assert!(found.iter().all(|f| f.x_um.is_none()));
    assert_eq!(
        findings(&block(), &SpeedCriticalFanout::default()),
        Ok(vec![])
    );
    assert_eq!(findings(&block(), &limit(0)), Err(Error::ZeroDivision));
    // No net, no finding, and no division.
    let quiet = package("top", vec![netlist("top", vec![], vec![], vec![])]);
    assert_eq!(findings(&quiet, &limit(0)), Ok(vec![]));
}

#[test]
fn the_named_devices() {
    let names = |n: usize| (1..=n).map(|i| format!("M{i}")).collect::<Vec<_>>();
    assert_eq!(named(&[]), "No device's gate");
    assert_eq!(named(&names(1)), "M1");
    assert_eq!(named(&names(2)), "M1 and M2");
    assert_eq!(named(&names(4)), "M1, M2, M3 and M4");
    assert_eq!(named(&names(5)), "M1, M2, M3 and 2 more");
}

#[test]
fn names_alike_in_the_natural_order_come_by_their_names() {
    let top = netlist(
        "top",
        vec![
            mosfet("M01", "clk"),
            mosfet("M1", "clk"),
            mosfet("M001", "clk"),
        ],
        vec![],
        vec![stated("clk")],
    );
    let found = nets(&package("top", vec![top])).unwrap();
    assert_eq!(found[0].devices, ["M001", "M01", "M1"]);
}

/// The first error in the Python's walk: of the top, of a module that a
/// stated net reaches through a port, before one that a later instance
/// places, and a module that isn't there.
#[test]
fn errors_in_the_walks_order() {
    let missing = package("nowhere", vec![]);
    assert_eq!(nets(&missing), Err(Error::Missing("nowhere".to_owned())));
    assert_eq!(
        nets(&package("top", vec![spice("top")])),
        Err(Error::Spice(
            "the block is SPICE text (top), whose devices the check can't see".to_owned()
        ))
    );
    let top = netlist(
        "top",
        vec![],
        vec![
            placed("X1", "gone", &[]),
            placed("X2", "ext", &[("p", "clk")]),
        ],
        vec![stated("clk")],
    );
    // The stated net reaches X2's SPICE text before X1's module is looked
    // up.
    assert_eq!(
        nets(&package("top", vec![top.clone(), spice("ext")])),
        Err(Error::Spice(
            "X2, a module of SPICE text (ext), whose devices the check can't see".to_owned()
        ))
    );
    // Without the net's port, X1's missing module comes first.
    let mut unstated = top;
    if let Some(module::Body::Netlist(netlist)) = &mut unstated.body {
        netlist.instances[1].connections.clear();
    }
    assert_eq!(
        nets(&package("top", vec![unstated, spice("ext")])),
        Err(Error::Missing("gone".to_owned()))
    );
}

/// A module that states a thousand nets, each the gate of one of its
/// thousand devices, and a placed module's port on each: each device and
/// connection is read once to index them, and once where its net is
/// walked, where comparing each stated net with each device read a million.
#[test]
fn each_gate_is_compared_once() {
    let n = 1000;
    let inner = netlist(
        "inner",
        (0..n)
            .map(|i| mosfet(&format!("M{i}"), &format!("p{i}")))
            .collect(),
        vec![],
        vec![],
    );
    let connections: Vec<(String, String)> =
        (0..n).map(|i| (format!("p{i}"), format!("n{i}"))).collect();
    let pairs: Vec<(&str, &str)> = connections
        .iter()
        .map(|(p, n)| (p.as_str(), n.as_str()))
        .collect();
    let top = netlist(
        "top",
        (0..n)
            .map(|i| mosfet(&format!("M{i}"), &format!("n{i}")))
            .collect(),
        vec![placed("X1", "inner", &pairs)],
        (0..n).map(|i| stated(&format!("n{i}"))).collect(),
    );
    COUNT.with(|c| c.set(0));
    let found = nets(&package("top", vec![inner, top])).unwrap();
    assert_eq!(found.len(), n);
    assert!(found.iter().all(|net| net.devices.len() == 2));
    let read = COUNT.with(std::cell::Cell::get);
    // The top's devices and connections and the inner's devices, indexed,
    // and each net's gate, port and inner gate.
    assert!(read <= 6 * n, "read {read}");
}

/// A module placing itself, at the top and through a child, and a stated
/// net that reaches itself through a placed module's port: cycles, which
/// the Python's recursion met until it raised a `RecursionError`, after the
/// errors of what it walked before them.
#[test]
fn cycles_as_the_pythons_recursion_raised_them() {
    let selfish = netlist("top", vec![], vec![placed("X1", "top", &[])], vec![]);
    assert_eq!(nets(&package("top", vec![selfish])), Err(Error::Recursion));
    let child = netlist("child", vec![], vec![placed("X2", "top", &[])], vec![]);
    let top = netlist("top", vec![], vec![placed("X1", "child", &[])], vec![]);
    assert_eq!(
        nets(&package("top", vec![top, child])),
        Err(Error::Recursion)
    );
    // A net that reaches itself: the stated net clk on X1's port p, which
    // the child joins to its own port p on X1 again.
    let looping = netlist(
        "child",
        vec![],
        vec![placed("X1", "child", &[("p", "p")])],
        vec![],
    );
    let top = netlist(
        "top",
        vec![],
        vec![placed("X1", "child", &[("p", "clk")])],
        vec![stated("clk")],
    );
    assert_eq!(
        nets(&package("top", vec![top, looping])),
        Err(Error::Recursion)
    );
    // An earlier sibling's error first, as the Python's walk met it.
    let top = netlist(
        "top",
        vec![],
        vec![placed("X0", "gone", &[]), placed("X1", "top", &[])],
        vec![],
    );
    assert_eq!(
        nets(&package("top", vec![top])),
        Err(Error::Missing("gone".to_owned()))
    );
}

/// A circuit that states no net: no device or connection is read, where an
/// index of every module's was made.
#[test]
fn no_stated_net_reads_no_gate() {
    let n = 1000;
    let top = netlist(
        "top",
        (0..n).map(|i| mosfet(&format!("M{i}"), "a")).collect(),
        vec![placed("X1", "inner", &[("a", "a")])],
        vec![],
    );
    let inner = netlist(
        "inner",
        (0..n).map(|i| mosfet(&format!("M{i}"), "a")).collect(),
        vec![],
        vec![],
    );
    COUNT.with(|c| c.set(0));
    assert_eq!(nets(&package("top", vec![top, inner])), Ok(vec![]));
    assert_eq!(COUNT.with(std::cell::Cell::get), 0);
}

/// Long digit runs and non-ASCII digits/superscripts order in ASCII natural
/// order without failing.
#[test]
fn long_digits_and_non_ascii_names_succeed() {
    let long = format!("M{}", "1".repeat(4301));
    let top = netlist(
        "top",
        vec![
            mosfet(&long, "clk"),
            mosfet("M1\u{b2}", "clk"),
            mosfet("M\u{b2}", "clk"),
            mosfet("M\u{663}", "clk"),
            mosfet("M9", "clk"),
        ],
        vec![],
        vec![stated("clk")],
    );
    let found = nets(&package("top", vec![top])).unwrap();
    assert_eq!(
        found[0].devices,
        vec![
            "M1\u{b2}".to_owned(),
            "M9".to_owned(),
            long,
            "M\u{b2}".to_owned(),
            "M\u{663}".to_owned(),
        ]
    );
}

/// A valid circuit of 21 levels, each module placing its child twice, two
/// million placements in all: the walk holds those of its branch and their
/// pending siblings alone.
#[test]
fn the_walk_holds_its_branch_alone() {
    let depth = 21;
    let modules: Vec<Module> = (0..depth)
        .map(|i| {
            let instances = if i + 1 < depth {
                let child = format!("m{}", i + 1);
                vec![placed("XA", &child, &[]), placed("XB", &child, &[])]
            } else {
                vec![]
            };
            netlist(&format!("m{i}"), vec![], instances, vec![])
        })
        .collect();
    let held = peak(&package("m0", modules));
    assert!(held <= 2 * depth + 1, "held {held}");
}

/// A chain of 3,000 modules, each placing the next on its stated net, on a
/// thread with a 128 KiB stack, which as many native frames would overflow.
/// Deeper chains cost their items' paths, of the chain's length each.
#[test]
fn a_deep_hierarchy_on_a_small_stack() {
    let depth = 3_000;
    let modules: Vec<Module> = (0..depth)
        .map(|i| {
            let instances = if i + 1 < depth {
                vec![placed("X", &format!("m{}", i + 1), &[("clk", "clk")])]
            } else {
                vec![]
            };
            netlist(
                &format!("m{i}"),
                vec![mosfet("M", "clk")],
                instances,
                vec![],
            )
        })
        .collect();
    let mut circuit = package("m0", modules);
    if let Some(module::Body::Netlist(netlist)) = &mut circuit.modules[0].body {
        netlist.intents.push(stated("clk"));
    }
    let fanout = std::thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(move || nets(&circuit).map(|found| found[0].devices.len()))
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(fanout, Ok(depth));
}

#[test]
fn an_unused_spice_module_is_no_error() {
    let top = netlist(
        "top",
        vec![mosfet("M1", "clk")],
        vec![],
        vec![stated("clk")],
    );
    let found = nets(&package("top", vec![top, spice("elsewhere")])).unwrap();
    assert_eq!(found[0].devices, ["M1"]);
}

/// Speed-critical fanout provenance: a net declared inside a direct child
/// carries that level-1 instance, holder-frame `local_item`, natural-sorted
/// holder-frame `devices`, and exact `fanout`/`limit`, while a parent-declared
/// net keeps empty `instance` and flat paths.
#[test]
fn provenance_part_child_declared_vs_parent_declared() {
    let limit = SpeedCriticalFanout {
        answer: Some(
            signoff_rust_proto::ledare::speed_critical_fanout::Answer::Limits(Box::new(
                FanoutLimit {
                    at_most: 2,
                    ..Default::default()
                },
            )),
        ),
        ..Default::default()
    };
    let leaf = netlist(
        "leaf",
        vec![mosfet("M10", "c"), mosfet("M2", "c"), mosfet("M1", "c")],
        vec![],
        vec![stated("c")],
    );
    let child = netlist(
        "child",
        vec![],
        vec![placed("X2", "leaf", &[("c", "c")])],
        vec![],
    );
    let top = netlist(
        "top",
        vec![mosfet("M0", "p_clk")],
        vec![placed("X1", "child", &[("c", "p_clk")])],
        vec![stated("p_clk")],
    );
    let found = findings(&package("top", vec![top, child, leaf]), &limit).unwrap();
    assert_eq!(found.len(), 2);

    let by_item: std::collections::BTreeMap<&str, &FindingPart> = found
        .iter()
        .map(|f| {
            assert_eq!(f.parts.len(), 1);
            (f.item.as_str(), &f.parts[0])
        })
        .collect();

    // Parent-declared net `p_clk` reaches into X1/X2 -> parent owns it (`instance = ""`).
    let p_parent = by_item["p_clk"];
    assert_eq!(
        (p_parent.instance.as_str(), p_parent.local_item.as_str()),
        ("", "p_clk")
    );
    let Some(finding_part::Detail::SpeedCriticalFanout(fp)) = &p_parent.detail else {
        panic!("expected SpeedCriticalFanout detail");
    };
    assert_eq!((fp.fanout, fp.limit), (4, 2));
    assert_eq!(fp.devices, ["M0", "X1/X2:M1", "X1/X2:M2", "X1/X2:M10"]);

    // Child-declared net `X1/X2/c` -> direct holder "X1", holder-frame local_item "X2/c" and devices.
    let p_child = by_item["X1/X2/c"];
    assert_eq!(
        (p_child.instance.as_str(), p_child.local_item.as_str()),
        ("X1", "X2/c")
    );
    let Some(finding_part::Detail::SpeedCriticalFanout(fc)) = &p_child.detail else {
        panic!("expected SpeedCriticalFanout detail");
    };
    assert_eq!((fc.fanout, fc.limit), (3, 2));
    assert_eq!(fc.devices, ["X2:M1", "X2:M2", "X2:M10"]);
}
