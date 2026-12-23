// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use circuit_rust_proto::ledare::{Intent, PdkResistor, Sensitive, intent, port};

fn resistor() -> device::Kind {
    PdkResistor {
        cell: "res".to_string(),
        device_class: "poly".to_string(),
        width_nm: 1000,
        length_nm: 5000,
        multiplier: 1,
        ..Default::default()
    }
    .into()
}

/// Each connection on its net.
fn on(connections: &[(&str, &str)]) -> BTreeMap<String, Connected> {
    connections
        .iter()
        .map(|(connection, net)| (connection.to_string(), Connected::Net(net.to_string())))
        .collect()
}

fn declared(name: &str, role: port::Role, no_connect: bool) -> DeclaredPort {
    DeclaredPort {
        port: buffa::MessageField::some(Port {
            name: name.to_string(),
            direction: port::Direction::INOUT.into(),
            role: role.into(),
            ..Default::default()
        }),
        no_connect,
        ..Default::default()
    }
}

/// Ports `a` and `b`, signals, and `vss`, ground.
fn ports() -> Vec<DeclaredPort> {
    vec![
        declared("a", port::Role::SIGNAL, false),
        declared("b", port::Role::SIGNAL, false),
        declared("vss", port::Role::GROUND, false),
    ]
}

/// A netlist of `R1` from `a` to `b`, its body on `vss`.
fn divider() -> Netlist {
    let mut netlist = Netlist::default();
    netlist
        .place_device(
            "R1",
            resistor(),
            &on(&[("a", "a"), ("b", "b"), ("body", "vss")]),
        )
        .expect("placed");
    netlist
}

/// A child, `leaf_0123456789ab`, of `kind`, with ports `a`, `b` and `vss`.
fn child(kind: module::Kind) -> Package {
    let netlist = divider();
    let module = Module {
        name: "leaf_0123456789ab".to_string(),
        kind: kind.into(),
        ports: ports().iter().map(port_of).collect(),
        body: Some(module::Body::Netlist(Box::new(Body {
            nets: vec!["a".to_string(), "b".to_string(), "vss".to_string()],
            devices: netlist.devices,
            ..Default::default()
        }))),
        ..Default::default()
    };
    Package {
        top: module.name.clone(),
        modules: vec![module],
        ..Default::default()
    }
}

fn script(refused: Result<impl fmt::Debug, Refused>) -> String {
    match refused {
        Err(Refused::Script(words)) => words,
        other => panic!("not a script's error: {other:?}"),
    }
}

#[test]
fn the_module_is_named_by_its_hash_and_the_package_is_canonical() {
    let package = divider().build("divider", &ports()).expect("built");
    let hash = canonical::module_hash(&package, &package.top).expect("hashed");
    assert_eq!(package.top, format!("divider_{}", &hash[..12]));
    assert_eq!(
        canonical::canonicalize(&package).expect("canonical"),
        package
    );
    let [module] = &package.modules[..] else {
        panic!("{package:?}");
    };
    assert_eq!(module.name, package.top);
    assert_eq!(module.kind, module::Kind::MANUFACTURABLE);
    let names: Vec<&str> = module.ports.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["a", "b", "vss"]);
}

#[test]
fn a_childs_modules_and_the_instance() {
    let mut netlist = divider();
    let leaf = child(module::Kind::MANUFACTURABLE);
    let mut connections = on(&[("a", "b"), ("vss", "vss")]);
    connections.insert("b".to_string(), Connected::Open(String::new()));
    netlist
        .place_instance("XL", &leaf, &connections)
        .expect("placed");
    // The same child again, whose module is the same.
    let mut connections = on(&[("a", "a"), ("vss", "vss")]);
    connections.insert("b".to_string(), Connected::Open("spare".to_string()));
    netlist
        .place_instance("XM", &leaf, &connections)
        .expect("placed");
    let package = netlist.build("parent", &ports()).expect("built");
    assert_eq!(package.modules.len(), 2);
    let parent = package
        .modules
        .iter()
        .find(|module| module.name == package.top)
        .expect("the top");
    let Some(module::Body::Netlist(body)) = &parent.body else {
        panic!("{parent:?}");
    };
    assert_eq!(body.nets, ["XL.b", "a", "b", "spare", "vss"]);
    let instance = &body.instances[0];
    assert_eq!(instance.module, "leaf_0123456789ab");
    let connected: Vec<(&str, &str)> = instance
        .connections
        .iter()
        .map(|c| (c.port.as_str(), c.net.as_str()))
        .collect();
    assert_eq!(connected, [("a", "b"), ("b", "XL.b"), ("vss", "vss")]);
}

#[test]
fn the_names_checks() {
    let mut netlist = divider();
    let connections = on(&[("a", "a"), ("b", "b"), ("body", "vss")]);
    assert_eq!(
        script(netlist.place_device("1R", resistor(), &connections)),
        "invalid part name '1R'"
    );
    assert_eq!(
        script(netlist.place_device("R1", resistor(), &connections)),
        "part R1 is placed more than once"
    );
    // `_NAME`'s `$` matches before a final newline, as the Python's does.
    netlist
        .place_device("R2\n", resistor(), &connections)
        .expect("placed");
}

#[test]
fn the_connections_checks_in_their_order() {
    let mut netlist = Netlist::default();
    let connections = on(&[("a", "a"), ("x", "x"), ("c", "c")]);
    assert_eq!(
        script(netlist.place_device("R1", resistor(), &connections)),
        "part R1 has no connection c, x (its connections are a, b, body)"
    );
    let connections = on(&[("a", ""), ("body", "vss")]);
    assert_eq!(
        script(netlist.place_device("R1", resistor(), &connections)),
        "connection a, b of part R1 is not connected"
    );
    let leaf = child(module::Kind::TESTBENCH);
    assert_eq!(
        script(netlist.place_instance("XL", &leaf, &on(&[("a", "a"), ("b", "b"), ("vss", "v")]))),
        "part XL is ideal (a testbench element) but this is a manufacturable block"
    );
    // A connection left open is connected.
    let mut connections = on(&[("a", "a"), ("body", "vss")]);
    connections.insert("b".to_string(), Connected::Open(String::new()));
    netlist
        .place_device("R1", resistor(), &connections)
        .expect("placed");
}

#[test]
fn a_child_without_its_top_is_its_callers() {
    let mut leaf = child(module::Kind::MANUFACTURABLE);
    leaf.top = "other".to_string();
    let refused = Netlist::default().place_instance("XL", &leaf, &on(&[]));
    let Err(Refused::Caller(words)) = refused else {
        panic!("{refused:?}");
    };
    assert!(words.contains("has no module 'other', its top"), "{words}");
    // Its name is checked first, as the Python's.
    assert_eq!(
        script(Netlist::default().place_instance("1X", &leaf, &on(&[]))),
        "invalid part name '1X'"
    );
}

#[test]
fn two_different_modules_of_one_name() {
    let mut netlist = Netlist::default();
    let connections = on(&[("a", "a"), ("b", "b"), ("vss", "vss")]);
    let leaf = child(module::Kind::MANUFACTURABLE);
    netlist
        .place_instance("XL", &leaf, &connections)
        .expect("placed");
    let mut other = leaf.clone();
    other.modules[0].ports[0].complement = "b".to_string();
    assert_eq!(
        script(netlist.place_instance("XM", &other, &connections)),
        "two different modules are named leaf_0123456789ab"
    );
}

#[test]
fn the_nets_rule_each_failure_on_a_line() {
    let mut netlist = Netlist::default();
    let open = |name: &str| {
        let mut connections = on(&[("a", "a"), ("body", "vss")]);
        connections.insert("b".to_string(), Connected::Open(name.to_string()));
        connections
    };
    // Open on a port; two connections on one open net; a no_connect port with a
    // connection; and a net on one connection.
    netlist
        .place_device("R1", resistor(), &open("b"))
        .expect("placed");
    netlist
        .place_device("R2", resistor(), &open("spare"))
        .expect("placed");
    netlist
        .place_device(
            "R3",
            resistor(),
            &on(&[("a", "spare"), ("b", "lone"), ("body", "nc")]),
        )
        .expect("placed");
    let mut stated = ports();
    stated.push(declared("nc", port::Role::SIGNAL, true));
    assert_eq!(
        script(netlist.build("chain", &stated)),
        [
            "connection b of R1 is left open, no_connect(\"b\"), on b, which is a port of chain",
            "connections b of R2 and a of R3 are on spare, which no_connect(\"spare\") states open: each \
             connection left open is on a net of its own",
            "port nc of chain is stated no_connect, but connection body of R3 is on it",
            "connection b of R3 is connected to nothing else: its net, lone, is no port of chain and on \
             no other connection; a connection left open on purpose is on no_connect()",
        ]
        .join("\n")
    );
}

#[test]
fn ports_on_no_connection() {
    let mut stated = ports();
    stated.push(declared("x", port::Role::SIGNAL, false));
    stated.push(declared("y", port::Role::SIGNAL, false));
    assert_eq!(
        script(divider().build("divider", &stated)),
        "port x, y of divider is not connected to anything"
    );
    // A port that nothing connects, stated so, joins the nets.
    let mut stated = ports();
    stated.push(declared("sub", port::Role::GROUND, true));
    let package = divider().build("divider", &stated).expect("built");
    let Some(module::Body::Netlist(body)) = &package.modules[0].body else {
        panic!("{package:?}");
    };
    assert_eq!(body.nets, ["a", "b", "sub", "vss"]);
}

#[test]
fn validation_is_the_scripts_error() {
    let mut netlist = divider();
    netlist.add_intents(&[Sourced {
        source: "Sensitive",
        intent: Intent {
            kind: Some(intent::Kind::Sensitive(Box::new(Sensitive {
                net: "nowhere".to_string(),
                ..Default::default()
            }))),
            ..Default::default()
        },
    }]);
    let words = script(netlist.build("divider", &ports()));
    assert!(words.starts_with("invalid circuit:\n  divider_"), "{words}");
    assert!(words.contains("refers to unknown net 'nowhere'"), "{words}");
}

#[test]
fn a_port_is_built_anew_with_its_declared_fields() {
    use circuit_rust_proto::ledare::port;

    let mut given = declared("a", port::Role::CLOCK, false);
    let stated = given.port.get_or_insert_default();
    stated.complement = "ab".to_string();
    stated.direction = 9.into();
    let built = port_of(&given);
    assert_eq!(built.direction.to_i32(), 9);
    assert_eq!(built.role, port::Role::CLOCK);
    assert_eq!(built.complement, "ab");
}

#[test]
fn port_group_is_preserved_in_built_module_and_changes_module_name() {
    let ungrouped = divider().build("divider", &ports()).expect("ungrouped");
    let mut grouped_ports = ports();
    grouped_ports[0].port.get_or_insert_default().group = "ends".to_string();
    grouped_ports[1].port.get_or_insert_default().group = "ends".to_string();
    let grouped = divider().build("divider", &grouped_ports).expect("grouped");
    assert_ne!(grouped.top, ungrouped.top);
    assert_eq!(grouped.modules[0].ports[0].group, "ends");
    assert_eq!(grouped.modules[0].ports[1].group, "ends");
    assert_eq!(grouped.modules[0].ports[2].group, "");
}
