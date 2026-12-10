// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The look's program's checks of what reads the block under test: a test's
//! query's `where`, matched against the test's conditions as the runner
//! resolves them on a PDK, and the paths inside the block that a look's
//! columns read, walked on its schematic.

use circuit_rust_proto::ledare::{
    Device, Instance, Module, Mosfet, Netlist, Package, Port, device, module,
};
use pdk_rust_proto::ledare::{DeviceClass, Pdk};
use quantity_rust_proto::ledare::Quantity;
use spec_format::{Formulas, Inside, read_look, read_spec};

use crate::{Fault, chosen, walked};

/// A schematic of a stage whose top places an instance, `X1`, of a module
/// of its own: each its nets, its ports and a MOSFET.
fn schematic() -> Package {
    let mosfet = |name: &str, d: &str| Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.to_string(),
            g: "vin".to_string(),
            s: "vss".to_string(),
            b: "vss".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let port = |name: &str| Port {
        name: name.to_string(),
        ..Default::default()
    };
    Package {
        top: "stage".to_string(),
        modules: vec![
            Module {
                name: "stage".to_string(),
                ports: vec![port("vin"), port("vout"), port("vss")],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: ["mid", "vin", "vout", "vss"].map(String::from).to_vec(),
                    instances: vec![Instance {
                        name: "X1".to_string(),
                        module: "inner".to_string(),
                        ..Default::default()
                    }],
                    devices: vec![mosfet("M1", "mid")],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Module {
                name: "inner".to_string(),
                ports: vec![port("a")],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: ["a", "n1"].map(String::from).to_vec(),
                    devices: vec![mosfet("M2", "n1")],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn inside(word: &'static str, path: &str) -> Inside {
    Inside {
        query: "q".to_string(),
        term: format!("{word}(\"DUT/{path}\")"),
        word,
        element: "DUT".to_string(),
        path: path.to_string(),
        at: None,
    }
}

fn messages(faults: Vec<Fault>) -> Vec<String> {
    faults.into_iter().map(|(_, message)| message).collect()
}

#[test]
fn a_path_inside_the_block_is_walked_on_its_schematic() {
    let schematic = schematic();
    let found = [
        inside("v", "mid"),
        inside("v", "X1/n1"),
        inside("i", "M1.d"),
        inside("i", "X1/M2.g"),
    ];
    assert_eq!(messages(walked(&found, &schematic)), Vec::<String>::new());
    let refused = [
        inside("v", "tail"),
        inside("v", "X1/zz"),
        inside("v", "X1/a"),
        inside("i", "M1.q"),
        inside("i", "M9.d"),
        inside("i", "X9/M1.d"),
    ];
    assert_eq!(
        messages(walked(&refused, &schematic)),
        [
            "v(\"DUT/tail\") names nothing of the block's schematic: probe 'DUT/tail': stage has no instance 'tail' or net 'tail'",
            "v(\"DUT/X1/zz\") names nothing of the block's schematic: probe 'DUT/X1/zz': inner has no instance 'zz' or net 'zz'",
            "v(\"DUT/X1/a\") names nothing of the block's schematic: probe 'DUT/X1/a': 'a' is a port of inner; probe the net that it is connected to",
            "i(\"DUT/M1.q\") names nothing of the block's schematic: M1 has no terminal q: its terminals are d, g, s and b",
            "i(\"DUT/M9.d\") names nothing of the block's schematic: stage has no device M9: its devices are M1",
            "i(\"DUT/X9/M1.d\") names nothing of the block's schematic: stage has no instance X9",
        ]
    );
}

/// A PDK whose core devices' nominal supply is 1.8 V, which caps no supply.
fn pdk() -> Pdk {
    Pdk {
        name: "test".to_string(),
        device_classes: vec![DeviceClass {
            name: "core".to_string(),
            nominal_supply: Quantity {
                value: Some(1.8),
                unit: Some("V".to_string()),
                ..Default::default()
            }
            .into(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

const SPEC: &str = r#"pvt = corners("tt", "ss") * temperatures(27, 125)

spec(
    no_dc_state = "a fixture",
    no_activity = "a fixture",
    tests = {
        "corners": test(
            conditions = pvt,
            expect = [at_least(condition().vdd, q("0 V"), label = "vdd")],
        ),
        "plain": test(expect = [at_least(condition().vdd, q("0 V"), label = "vdd")]),
        "swept": test(
            conditions = sweep("vcm", q("0.4 V"), q("0.6 V")),
            expect = [at_least(condition().vdd, q("0 V"), label = "vdd")],
        ),
    },
)
"#;

/// The faults of each query of a test, `test`, at `where`, a look's.
fn chosen_of(test: &str, written: &str) -> Vec<String> {
    let spec = read_spec(SPEC).expect("the spec reads");
    let formulas = Formulas::of(&spec.formulas, "spec").expect("its formulas");
    let look = read_look(&format!(
        "look(queries = {{\"q\": query(test = \"{test}\", where = {written})}})\n"
    ))
    .expect("the look reads");
    messages(chosen(&look, &spec, &formulas, "spec", &pdk()))
}

#[test]
fn a_tests_query_chooses_among_the_calls_that_its_conditions_resolve_to() {
    assert_eq!(
        chosen_of("corners", "corners(\"ss\") * temperatures(125)"),
        Vec::<String>::new()
    );
    // Of the axes that where names alone.
    assert_eq!(
        chosen_of("corners", "corners(\"ss\")"),
        Vec::<String>::new()
    );
    assert_eq!(
        chosen_of("corners", "temperatures(27, 85)"),
        [
            "query q's where chooses 85 degC, at which test corners has no call: a condition of where's that matches no call is refused, so that a look can't come back empty by a misspelling"
        ]
    );
    assert_eq!(
        chosen_of("corners", "corners(\"ss\") * supplies(1.1)"),
        [
            "query q's where chooses by supply, which test corners's conditions don't state, as where is matched against them: they state corner and temperature"
        ]
    );
    // A test of no conditions has one call, at the nominal condition, which
    // any where misses.
    assert_eq!(
        chosen_of("plain", "corners(\"tt\")"),
        [
            "query q's where chooses by corner, which test plain's conditions don't state, as where is matched against them: they state none, and it has one call, at the nominal condition"
        ]
    );
    // An axis of the block's own, of a value in another unit.
    assert_eq!(
        chosen_of("swept", "sweep(\"vcm\", q(\"600 mV\"))"),
        Vec::<String>::new()
    );
    assert_eq!(
        chosen_of("swept", "sweep(\"vcm\", q(\"0.5 V\"))"),
        [
            "query q's where chooses vcm 0.5 V, at which test swept has no call: a condition of where's that matches no call is refused, so that a look can't come back empty by a misspelling"
        ]
    );
}
