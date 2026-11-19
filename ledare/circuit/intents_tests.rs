use super::*;
use circuit_rust_proto::ledare::{
    Aggressor, CurrentSource, ExternalSpice, IdealCapacitor, IdealInductor, IdealResistor, Intent,
    MatchGroup, Mosfet, Netlist, PdkCapacitor, PdkDiode, PdkResistor, Port, ResistanceCritical,
    Sensitive, SpeedCritical, Vccs, Vcvs, VoltageSource, device,
};

fn port(name: &str, role: port::Role, complement: &str) -> Port {
    Port {
        name: name.to_string(),
        role: role.into(),
        complement: complement.to_string(),
        ..Default::default()
    }
}

fn stated(kind: intent::Kind) -> Intent {
    Intent {
        kind: Some(kind),
        ..Default::default()
    }
}

fn sensitive(net: &str) -> Intent {
    stated(
        Sensitive {
            net: net.to_string(),
            ..Default::default()
        }
        .into(),
    )
}

fn aggressor(net: &str) -> Intent {
    stated(
        Aggressor {
            net: net.to_string(),
            ..Default::default()
        }
        .into(),
    )
}

fn module(ports: Vec<Port>, intents: Vec<Intent>) -> Module {
    Module {
        name: "cell".to_string(),
        ports,
        body: Some(
            Netlist {
                intents,
                ..Default::default()
            }
            .into(),
        ),
        ..Default::default()
    }
}

#[test]
fn a_bias_port_is_sensitive_and_a_clock_port_an_aggressor_by_default() {
    let cell = module(
        vec![
            port("vb", port::Role::BIAS, ""),
            port("clk", port::Role::CLOCK, ""),
            port("in", port::Role::SIGNAL, ""),
        ],
        vec![
            sensitive("x"),
            sensitive("vb"),
            aggressor("y"),
            // Neither: another classification, and an intent of no kind.
            stated(
                SpeedCritical {
                    net: "z".to_string(),
                    ..Default::default()
                }
                .into(),
            ),
            Intent::default(),
        ],
    );
    assert_eq!(
        classified_nets(&cell, Classification::Sensitive),
        BTreeSet::from(["vb", "x"])
    );
    assert_eq!(
        classified_nets(&cell, Classification::Aggressor),
        BTreeSet::from(["clk", "y"])
    );
}

#[test]
fn a_port_of_a_role_that_the_enum_doesnt_name_is_neither() {
    let mut unknown = port("p", port::Role::BIAS, "");
    unknown.role = buffa::EnumValue::from(9);
    let cell = module(vec![unknown], vec![]);
    assert!(classified_nets(&cell, Classification::Sensitive).is_empty());
    assert!(classified_nets(&cell, Classification::Aggressor).is_empty());
}

#[test]
fn a_module_of_external_spice_has_its_ports_classified_alone() {
    let cell = Module {
        ports: vec![port("vb", port::Role::BIAS, "")],
        body: Some(ExternalSpice::default().into()),
        ..Default::default()
    };
    assert_eq!(
        classified_nets(&cell, Classification::Sensitive),
        BTreeSet::from(["vb"])
    );
}

fn device(kind: device::Kind) -> Device {
    Device {
        name: "D".to_string(),
        kind: Some(kind),
        ..Default::default()
    }
}

#[test]
fn a_transistor_carries_the_current_of_its_source_and_drain() {
    let mosfet = device(
        Mosfet {
            d: "d".to_string(),
            g: "g".to_string(),
            s: "s".to_string(),
            b: "b".to_string(),
            ..Default::default()
        }
        .into(),
    );
    assert!(carrying(&mosfet, &["d"]));
    assert!(carrying(&mosfet, &["s"]));
    assert!(carrying(&mosfet, &["x", "s"]));
    assert!(!carrying(&mosfet, &["g"]));
    assert!(!carrying(&mosfet, &["b"]));
    assert!(!carrying(&mosfet, &[]));
}

#[test]
fn a_pdk_resistor_carries_the_current_of_its_ends_and_not_its_body() {
    let resistor = device(
        PdkResistor {
            a: "a".to_string(),
            b: "b".to_string(),
            body: "body".to_string(),
            ..Default::default()
        }
        .into(),
    );
    assert!(carrying(&resistor, &["a"]));
    assert!(carrying(&resistor, &["b"]));
    assert!(!carrying(&resistor, &["body"]));
}

#[test]
fn no_other_kind_carries_a_current_through_cuts() {
    let on = |kind: device::Kind| device(kind);
    let net = || "n".to_string();
    let others = [
        on(PdkCapacitor {
            a: net(),
            b: net(),
            ..Default::default()
        }
        .into()),
        on(PdkDiode {
            a: net(),
            c: net(),
            ..Default::default()
        }
        .into()),
        on(IdealResistor {
            a: net(),
            b: net(),
            ..Default::default()
        }
        .into()),
        on(IdealCapacitor {
            a: net(),
            b: net(),
            ..Default::default()
        }
        .into()),
        on(IdealInductor {
            a: net(),
            b: net(),
            ..Default::default()
        }
        .into()),
        on(VoltageSource {
            p: net(),
            n: net(),
            ..Default::default()
        }
        .into()),
        on(CurrentSource {
            p: net(),
            n: net(),
            ..Default::default()
        }
        .into()),
        on(Vcvs {
            p: net(),
            n: net(),
            cp: net(),
            cn: net(),
            ..Default::default()
        }
        .into()),
        on(Vccs {
            p: net(),
            n: net(),
            cp: net(),
            cn: net(),
            ..Default::default()
        }
        .into()),
        Device::default(),
    ];
    for other in &others {
        assert!(!carrying(other, &["n", ""]), "{other:?}");
    }
}

#[test]
fn a_complement_is_by_its_port_and_the_last_of_a_name_holds() {
    let cell = module(
        vec![
            port("clkb", port::Role::CLOCK, "clk"),
            port("clk", port::Role::CLOCK, "clkb"),
            port("in", port::Role::SIGNAL, ""),
            // Not a clock: validation's concern, not the reading's.
            port("x", port::Role::SIGNAL, "y"),
            port("clk", port::Role::CLOCK, "other"),
        ],
        vec![],
    );
    assert_eq!(
        complements(&cell),
        BTreeMap::from([("clk", "other"), ("clkb", "clk"), ("x", "y")])
    );
}

#[test]
fn a_ratio_is_whole_or_a_fraction_as_stated() {
    let of = |numerator: i64, denominator: i64| DummySwitch {
        numerator,
        denominator,
        ..Default::default()
    };
    assert_eq!(ratio(&of(1, 2)), "1/2");
    assert_eq!(ratio(&of(2, 1)), "2");
    assert_eq!(ratio(&of(2, 4)), "2/4");
    assert_eq!(ratio(&of(-1, 2)), "-1/2");
    assert_eq!(ratio(&of(1, -1)), "1/-1");
    assert_eq!(ratio(&of(3, 0)), "3/0");
    assert_eq!(ratio(&of(i64::MIN, 1)), "-9223372036854775808");
}

#[test]
fn each_named_property_but_the_unspecified_is_one() {
    let geometric: Vec<i32> = (-1..=20).filter(|n| is_geometry(*n)).collect();
    assert_eq!(geometric, (1..=18).collect::<Vec<i32>>());
    let electrical: Vec<i32> = (-1..=20).filter(|n| is_electrical(*n)).collect();
    assert_eq!(electrical, [1, 2]);
}

fn matched(members: &[&str], geometry: &[Geometry]) -> Intent {
    stated(
        MatchGroup {
            members: members.iter().map(|m| m.to_string()).collect(),
            geometry: geometry.iter().map(|g| (*g).into()).collect(),
            ..Default::default()
        }
        .into(),
    )
}

fn resistance_critical_net(net: &str) -> Intent {
    stated(
        ResistanceCritical {
            net: net.to_string(),
            ..Default::default()
        }
        .into(),
    )
}

fn named(name: &str, kind: device::Kind) -> Device {
    Device {
        name: name.to_string(),
        ..device(kind)
    }
}

fn mosfet(name: &str, d: &str, g: &str, s: &str) -> Device {
    named(
        name,
        Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: "vss".to_string(),
            ..Default::default()
        }
        .into(),
    )
}

/// A module of `devices` and `intents`.
fn netlist_of(devices: Vec<Device>, intents: Vec<Intent>) -> Module {
    Module {
        name: "cell".to_string(),
        body: Some(
            Netlist {
                devices,
                intents,
                ..Default::default()
            }
            .into(),
        ),
        ..Default::default()
    }
}

#[test]
fn the_matched_members_are_of_every_group_whatever_its_intents() {
    let cell = module(
        vec![],
        vec![
            matched(&["M1", "M2"], &[Geometry::UNIT_DEVICES]),
            matched(&["X1", "M2"], &[]),
            sensitive("M3"),
        ],
    );
    assert_eq!(matched_members(&cell), BTreeSet::from(["M1", "M2", "X1"]));
    assert!(matched_members(&Module::default()).is_empty());
}

#[test]
fn the_resistance_critical_nets_are_those_stated() {
    let cell = module(
        vec![],
        vec![
            resistance_critical_net("out"),
            sensitive("in"),
            resistance_critical_net("vdd"),
            resistance_critical_net("out"),
        ],
    );
    assert_eq!(resistance_critical(&cell), BTreeSet::from(["out", "vdd"]));
}

#[test]
fn a_device_that_carries_a_resistance_critical_current_is_enclosed_as_matched() {
    let resistor = named(
        "R1",
        PdkResistor {
            a: "out".to_string(),
            b: "x".to_string(),
            body: "vss".to_string(),
            ..Default::default()
        }
        .into(),
    );
    let devices = vec![
        mosfet("M1", "out", "in", "vss"),
        mosfet("M2", "y", "out", "vss"),
        mosfet("M3", "a", "b", "c"),
        resistor,
    ];
    let cell = netlist_of(
        devices.clone(),
        vec![
            matched(&["M3", "M4"], &[Geometry::PROXIMITY]),
            resistance_critical_net("out"),
        ],
    );
    // M2's gate carries none of out's current.
    assert_eq!(
        enclosed_as_matched(&cell),
        BTreeSet::from(["M1", "M3", "M4", "R1"])
    );
    // No net stated resistance-critical: the members alone.
    let members = netlist_of(devices, vec![matched(&["M3"], &[])]);
    assert_eq!(enclosed_as_matched(&members), BTreeSet::from(["M3"]));
}

#[test]
fn the_groups_asking_for_a_property_are_in_the_intents_order() {
    let cell = module(
        vec![],
        vec![
            matched(&["M3", "M4"], &[Geometry::CURRENT_DIRECTION]),
            matched(&["M1", "M2"], &[Geometry::UNIT_DEVICES]),
            matched(
                &["M5", "M6", "M5"],
                &[Geometry::UNIT_DEVICES, Geometry::CURRENT_DIRECTION],
            ),
        ],
    );
    assert_eq!(
        asking(&cell, Geometry::CURRENT_DIRECTION),
        [BTreeSet::from(["M3", "M4"]), BTreeSet::from(["M5", "M6"])]
    );
    assert_eq!(
        asking(&cell, Geometry::UNIT_DEVICES),
        [BTreeSet::from(["M1", "M2"]), BTreeSet::from(["M5", "M6"])]
    );
    assert!(asking(&cell, Geometry::COMMON_CENTROID).is_empty());
}
