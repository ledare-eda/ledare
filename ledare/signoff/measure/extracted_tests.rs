// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! extracted.rs's tests: a drawn block's units, its wiring and each refusal by
//! its words.

use circuit::devices::PassiveKinds;
use circuit_rust_proto::ledare::cards::{Card, card::Element};
use circuit_rust_proto::ledare::{Cards, Package, device, module};
use signoff_readings::{Class, Raised};
use spec_fixtures::compile;

use super::{Extraction, Wire};
use crate::testing::{divided, drawn, unit_card, wire_card};
use crate::transform::flat_devices;

/// The extraction that `fixture` holds, of `circuit`.
fn of(fixture: &compile::Fixture, circuit: &Package) -> Result<Extraction, Raised> {
    Extraction::of(
        fixture,
        circuit,
        &flat_devices(circuit).expect("its devices"),
    )
}

/// The cards of `fixture`'s module.
fn cards(fixture: &mut compile::Fixture) -> &mut Cards {
    let bench = fixture.testbench.as_option_mut().expect("a testbench");
    match &mut bench.modules[0].body {
        Some(module::Body::Cards(cards)) => cards,
        _ => unreachable!("the extraction's cards"),
    }
}

/// The nets of the device's card `card`.
fn nets(card: &mut Card) -> &mut Vec<String> {
    match &mut card.element {
        Some(Element::Device(device)) => &mut device.nets,
        _ => unreachable!("a device's card"),
    }
}

/// `drawn`, changed by `change`, refused.
fn refusal(change: impl FnOnce(&mut compile::Fixture)) -> Raised {
    let mut fixture = drawn();
    change(&mut fixture);
    of(&fixture, &divided()).expect_err("a refusal")
}

fn words(words: &str) -> Raised {
    Raised::new(Class::ValueError, words)
}

/// Each card of a device is a unit of it, its pins the device's terminals at
/// the extraction's nodes, a MOSFET's drain and source and a resistor's ends
/// the other way round where the card's are; the rest is the wiring and the
/// dummy.
#[test]
fn each_card_is_a_unit_of_its_device() {
    let found = of(&drawn(), &divided()).expect("the extraction");
    type Pins<'a> = Vec<(&'a str, &'a str)>;
    let units: Vec<(usize, &str, Pins)> = found
        .units
        .iter()
        .map(|unit| {
            let pins = unit.pins.iter().map(|(t, n)| (t.as_str(), n.as_str()));
            (unit.device, unit.card.name.as_str(), pins.collect())
        })
        .collect();
    assert_eq!(
        units,
        [
            (
                0,
                "X0",
                vec![("d", "iin.d1"), ("g", "iin"), ("s", "mid"), ("b", "vss")]
            ),
            (
                0,
                "X1",
                vec![("s", "mid.s1"), ("g", "iin"), ("d", "iin.d1"), ("b", "vss")]
            ),
            (
                1,
                "X2",
                vec![("b", "vss"), ("a", "mid.r1"), ("body", "vss")]
            ),
        ]
    );
    let Some(module::Body::Cards(rest)) = &found.rest.body else {
        panic!("the rest's cards");
    };
    let rest: Vec<&str> = rest.cards.iter().map(|card| card.name.as_str()).collect();
    assert_eq!(rest, ["X3", "R0", "R1", "R2", "R3", "C0", "C1", "C2"]);
    assert_eq!(found.stress_scale, Some(1.0));
    // Every node that a testbench names: the units', the ports' and the
    // schematic's, and not mid.w1, which only the wiring is on.
    assert_eq!(
        found.nodes().into_iter().collect::<Vec<_>>(),
        ["iin", "iin.d1", "mid", "mid.r1", "mid.s1", "vss"]
    );
}

/// A net's wiring's current is shared by the capacitance nearest each pin, by
/// the resistance to it, that of a node as near two pins halved: of mid's 8 fF,
/// X1's source has C0's 2 fF and half of C2's 5 fF, R1's end C1's 1 fF and the
/// other half, and X0's source, behind 100 ohms, none. iin has no capacitance,
/// and its pins share evenly, and vss's are all at its one node.
#[test]
fn a_nets_wiring_is_shared_by_the_capacitance_nearest_each_pin() {
    let found = of(&drawn(), &divided()).expect("the extraction");
    let quarter = 0.25;
    assert_eq!(
        found.wires,
        [
            Wire {
                port: Some(0),
                pins: vec![
                    (0, 0, quarter),
                    (0, 1, quarter),
                    (1, 1, quarter),
                    (1, 2, quarter)
                ],
            },
            Wire {
                port: None,
                pins: vec![(0, 2, 0.0), (1, 0, 4.5 / 8.0), (2, 1, 3.5 / 8.0)],
            },
            Wire {
                port: Some(1),
                pins: vec![
                    (0, 3, quarter),
                    (1, 3, quarter),
                    (2, 0, quarter),
                    (2, 2, quarter)
                ],
            },
        ]
    );
}

/// The PDK's passives among the cards are those of the devices that they are
/// units of; a dummy of a unit's cell is as the unit, and one of another cell
/// may be either.
#[test]
fn an_extractions_passives_are_its_devices() {
    let resistors = PassiveKinds {
        resistors: true,
        capacitors: false,
    };
    let passives = |fixture: &compile::Fixture, circuit: &Package| {
        of(fixture, circuit).expect("the extraction").passives
    };
    assert_eq!(passives(&drawn(), &divided()), resistors);
    let mut other = drawn();
    cards(&mut other)
        .cards
        .push(unit_card("X4", "cap_mim", &["vss", "vss"]));
    assert_eq!(passives(&other, &divided()), PassiveKinds::ALL);
    // Without the resistor and its card, the wiring's resistors and
    // capacitors are none of the PDK's.
    let mut transistors = divided();
    let Some(module::Body::Netlist(netlist)) = &mut transistors.modules[0].body else {
        panic!("the block's netlist");
    };
    netlist
        .devices
        .retain(|device| matches!(device.kind, Some(device::Kind::Mosfet(_))));
    let mut without = drawn();
    cards(&mut without).cards.retain(|card| card.name != "X2");
    without.annotated[0].pools.clear();
    assert_eq!(passives(&without, &transistors), PassiveKinds::NONE);
}

/// A pool of several devices deals its cards by their places where the
/// extraction found each, and in turn where it didn't.
#[test]
fn a_pools_cards_are_dealt_to_its_devices() {
    let mut circuit = divided();
    let Some(module::Body::Netlist(netlist)) = &mut circuit.modules[0].body else {
        panic!("the block's netlist");
    };
    let mut second = netlist.devices[1].clone();
    second.name = "R2".to_string();
    netlist.devices.push(second);
    let mut fixture = drawn();
    cards(&mut fixture)
        .cards
        .push(unit_card("X4", "ppolyf_u_1k", &["mid.r1", "vss", "vss"]));
    let mut dealt = |placed: &[&str]| {
        fixture.annotated[0].pools[0] = compile::Pool {
            devices: vec!["R1".to_string(), "R2".to_string()],
            cards: vec!["X2".to_string(), "X4".to_string()],
            placed: placed.iter().map(|device| device.to_string()).collect(),
            ..Default::default()
        };
        of(&fixture, &circuit)
            .expect("the extraction")
            .units
            .iter()
            .skip(2)
            .map(|unit| (unit.device, unit.card.name.clone()))
            .collect::<Vec<_>>()
    };
    let (x2, x4) = ("X2".to_string(), "X4".to_string());
    assert_eq!(dealt(&["R2", "R1"]), [(1, x4.clone()), (2, x2.clone())]);
    assert_eq!(dealt(&["R2", ""]), [(1, x2.clone()), (2, x4.clone())]);
    assert_eq!(dealt(&[]), [(1, x2), (2, x4)]);
}

/// What isn't the block's extraction is refused, by its words.
#[test]
fn a_fixture_that_is_no_extraction_of_the_block_is_refused() {
    let schematic = compile::Fixture {
        testbench: buffa::MessageField::some(divided()),
        ..Default::default()
    };
    assert_eq!(
        of(&schematic, &divided()),
        Err(words("divided isn't extracted from a layout"))
    );
    assert_eq!(
        refusal(|fixture| fixture.annotated.clear()),
        words("divided says nothing of its schematic's devices")
    );
    assert_eq!(
        refusal(|fixture| fixture.annotated[0].pools.clear()),
        words("the extraction has no card of R1")
    );
    assert_eq!(
        refusal(|fixture| {
            fixture.annotated[0].pools[0].devices = vec!["R9".to_string()];
        }),
        words("the extraction's card X2 is a unit of R9, which the schematic hasn't")
    );
    assert_eq!(
        refusal(|fixture| {
            fixture.annotated[0].pools[0].cards.push("X0".to_string());
        }),
        words("the extraction's card X0 is a unit of both M1 and R1")
    );
    assert_eq!(
        refusal(|fixture| nets(&mut cards(fixture).cards[0])[1] = "vss".to_string()),
        words("the extraction's card X0 isn't on the nets of M1, which it is a unit of")
    );
    assert_eq!(
        refusal(|fixture| nets(&mut cards(fixture).cards[0]).truncate(3)),
        words("the extraction's card X0 has 3 pins, and M1 has 4 terminals")
    );
    assert_eq!(
        refusal(|fixture| {
            let mut card = wire_card("C9", "mid", "vss", "1f");
            if let Some(Element::Capacitor(ideal)) = &mut card.element {
                ideal.nets.pop();
            }
            cards(fixture).cards.push(card);
        }),
        words("C9 needs two nodes")
    );
}
