// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `ablation.rs`: an ablation's own lists, what it takes out of
//! an extracted block's cards, what the ablated instance's copy of the module
//! carries, and what is refused.

use std::borrow::Cow;

use buffa::MessageField;
use circuit_cards_testing::cards;
use circuit_rust_proto::ledare::{Cards, module};
use compile_rust_proto::ledare::sim::{self as compile, wiring_ablation::Pair};

use crate::ablation::{WiringAblation, ablated};
use crate::adapt::{ExtractedFixture, extract_fixture};
use crate::adapt_tests::{
    extracted_bench, instance_in, instance_of, module_of, plain_port, vsource_device,
};

/// The amplifier's wiring, but for its devices: each of `inp`, `mid` and `vss`
/// with a tap, whose names are of an extraction and of a reduction, and on
/// `sh`, a net inside with no device, capacitors alone.
const WIRING: &str = "R1 inp inp.t1 10
R2 mid mid.z1 20
R3 vss vss.t1 5
C1 mid inp 1f
C2 mid.z1 inp.t1 2f
C3 mid.z1 vss 4f
C4 inp.t1 vdd 8f
C5 mid mid.z1 16f
C6 sh mid 32f
C7 sh out 64f";

const DEVICES: &str = "X1 mid.z1 inp.t1 vss.t1 vss nfet
X3 XX1.out mid vss vss nfet
X4 XX2.out mid.z1 vss vss nfet";

fn wired() -> Cards {
    cards(&format!("{DEVICES}\n{WIRING}"))
}

/// The amplifier's bench of `extracted_bench`, its block of the cards of
/// `wired`, with a net `sh` in its schematic too, and an annotation of each
/// kind.
fn bench() -> compile::Fixture {
    let mut bench = extracted_bench(true);
    let package = bench.testbench.get_or_insert_default();
    let amp = (package.modules.iter_mut())
        .find(|m| m.name == "amp_0123456789ab")
        .expect("the block");
    amp.body = Some(module::Body::from(wired()));
    let own = &mut bench.annotated[0];
    for module in &mut own.schematic.get_or_insert_default().modules {
        if let Some(module::Body::Netlist(netlist)) = &mut module.body
            && module.name == "amp_0123456789ab"
        {
            netlist.nets.push("sh".to_string());
        }
    }
    own.units = MessageField::some(compile::Units {
        units: vec![compile::Unit {
            instance: "X1".to_string(),
            device: "M1".to_string(),
            cell: "nfet".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    });
    own.stress_scale = Some(0.5);
    own.pools = vec![compile::Pool {
        devices: vec!["R1".to_string()],
        ..Default::default()
    }];
    let weighed = |node: &str, weight| compile::NodeWeight {
        node: node.to_string(),
        weight,
        ..Default::default()
    };
    own.pins = vec![compile::PlacedPin {
        instance: "X1".to_string(),
        pin: "a".to_string(),
        points: vec![compile::PinPoint {
            nodes: vec![
                weighed("inp.t1", 0.25),
                weighed("mid", 0.25),
                weighed("mid.z1", 0.5),
            ],
            ..Default::default()
        }],
        ..Default::default()
    }];
    bench
}

fn fixture() -> ExtractedFixture {
    extract_fixture(&bench()).expect("the fixture")
}

fn owned(nets: &[&str]) -> Vec<String> {
    nets.iter().map(|net| (*net).to_string()).collect()
}

fn message(capacitance: &[(&[&str], &[&str])], resistance: &[&str]) -> compile::WiringAblation {
    compile::WiringAblation {
        instance: "DUT".to_string(),
        capacitance: (capacitance.iter())
            .map(|(a, b)| Pair {
                a: owned(a),
                b: owned(b),
                ..Default::default()
            })
            .collect(),
        resistance: owned(resistance),
        ..Default::default()
    }
}

/// `fixture` ablated by `message`, as a simulation at a condition of it is.
fn taken(
    fixture: &ExtractedFixture,
    message: &compile::WiringAblation,
) -> Result<ExtractedFixture, String> {
    let ablation = WiringAblation::from_proto(message)?;
    ablated(fixture, Some(&ablation)).map(Cow::into_owned)
}

/// The cards of the module that the testbench places as `instance`.
fn cards_of<'a>(fixture: &'a ExtractedFixture, instance: &str) -> &'a Cards {
    let package = &fixture.testbench;
    let top = module_of(package, &package.top);
    let module = module_of(package, &instance_in(top, instance).module);
    circuit_cards::body(module).expect("a module of cards")
}

/// The cards of the DUT without what is stated.
fn left(capacitance: &[(&[&str], &[&str])], resistance: &[&str]) -> Cards {
    let found = taken(&fixture(), &message(capacitance, resistance)).expect("ablated");
    cards_of(&found, "DUT").clone()
}

/// `wired`'s cards but those of `gone`.
fn but(gone: &[&str]) -> Cards {
    let mut cards = wired();
    cards
        .cards
        .retain(|card| !gone.contains(&card.name.as_str()));
    cards
}

#[test]
fn a_pairs_capacitors_go_wherever_on_its_nets_they_are() {
    assert_eq!(left(&[(&["mid"], &["inp"])], &[]), but(&["C1", "C2"]));
    assert_eq!(left(&[(&["inp"], &["mid"])], &[]), but(&["C1", "C2"]));
    // Of a net on both sides, its capacitors to itself too.
    let both: &[&str] = &["inp", "mid"];
    assert_eq!(left(&[(both, both)], &[]), but(&["C1", "C2", "C5"]));
    // Several pairs, of which one takes nothing.
    assert_eq!(
        left(
            &[
                (&["mid"], &["vss"]),
                (&["vdd"], &["inp"]),
                (&["vdd"], &["vss"])
            ],
            &[]
        ),
        but(&["C3", "C4"])
    );
}

#[test]
fn a_net_made_one_node_has_no_resistance_and_no_capacitor_within() {
    // `inp` and `vss` keep their taps.
    let joined = "X1 mid inp.t1 vss.t1 vss nfet
X3 XX1.out mid vss vss nfet
X4 XX2.out mid vss vss nfet
R1 inp inp.t1 10
R3 vss vss.t1 5
C1 mid inp 1f
C2 mid inp.t1 2f
C3 mid vss 4f
C4 inp.t1 vdd 8f
C6 sh mid 32f
C7 sh out 64f";
    assert_eq!(left(&[], &["mid"]), cards(joined));
    // One that is a node already is accepted, and stays.
    assert_eq!(left(&[], &["mid", "out"]), cards(joined));
    // Both kinds at once.
    let mut both = cards(joined);
    both.cards
        .retain(|card| !["C1", "C2"].contains(&card.name.as_str()));
    assert_eq!(left(&[(&["mid"], &["inp"])], &["mid"]), both);
}

/// Without a capacitor, a net that no device is on has no card left: it is
/// gone, and every other net is made one node all the same.
#[test]
fn a_net_without_a_device_may_lose_its_last_card() {
    let every: &[&str] = &[
        "XX1.out", "XX2.out", "inp", "mid", "out", "sh", "vdd", "vss",
    ];
    assert_eq!(
        left(&[(every, every)], every),
        cards(
            "X1 mid inp vss vss nfet
X3 XX1.out mid vss vss nfet
X4 XX2.out mid vss vss nfet"
        )
    );
}

/// Where the block is placed again, that instance keeps its wiring. Each of
/// the two modules has what the fixture carries of the one, and the copy's
/// placed pins read the nodes that it has.
#[test]
fn the_ablated_instance_has_a_copy_of_its_own() {
    let mut twice = bench();
    let package = twice.testbench.get_or_insert_default();
    let bench = (package.modules.iter_mut())
        .find(|m| m.name == package.top)
        .expect("the testbench");
    let Some(module::Body::Netlist(netlist)) = &mut bench.body else {
        panic!("a testbench of a netlist");
    };
    let mut again = netlist.instances[0].clone();
    again.name = "AGAIN".to_string();
    netlist.instances.push(again);
    let fixture = extract_fixture(&twice).expect("the fixture");
    let found = taken(&fixture, &message(&[(&["mid"], &["inp"])], &["mid"])).expect("ablated");
    assert_eq!(cards_of(&found, "AGAIN"), &wired());
    assert_ne!(cards_of(&found, "DUT"), &wired());

    let top = module_of(&found.testbench, &found.testbench.top);
    let (old, copy) = (
        &instance_in(top, "AGAIN").module,
        &instance_in(top, "DUT").module,
    );
    assert_eq!(old, "amp_0123456789ab");
    assert!(copy.starts_with("amp_") && copy != old, "{copy}");
    for name in [old, copy] {
        let places = found.places.iter().find(|(module, _)| module == name);
        assert_eq!(places.expect("its places").1, fixture.places[0].1);
        assert_eq!(found.units[name], fixture.units[old]);
        assert_eq!(found.stress_scales[name], 0.5);
        assert_eq!(found.schematics[name], fixture.schematics[old]);
        assert_eq!(found.pools[name], fixture.pools[old]);
    }
    assert_eq!(found.pins[old], fixture.pins[old]);
    let read: Vec<(&str, f64)> = (found.pins[copy][0].points[0].nodes.iter())
        .map(|node| (node.node.as_str(), node.weight))
        .collect();
    assert_eq!(read, [("inp.t1", 0.25), ("mid", 0.75)]);
}

#[test]
fn a_condition_without_an_ablation_leaves_the_fixture_as_it_is() {
    let fixture = fixture();
    assert!(matches!(
        ablated(&fixture, None),
        Ok(Cow::Borrowed(found)) if std::ptr::eq(found, &fixture)
    ));
}

#[test]
fn an_ablations_own_lists_are_held() {
    let refused = |message: &compile::WiringAblation| {
        WiringAblation::from_proto(message).expect_err("refused")
    };
    assert_eq!(
        refused(&message(&[], &[])),
        "a wiring ablation of 'DUT' states nothing to take out"
    );
    for (pair, words) in [
        ((&["mid"][..], &[][..]), "['mid'] with []"),
        ((&[], &["mid", "inp"]), "[] with ['inp', 'mid']"),
    ] {
        assert_eq!(
            refused(&message(&[pair], &[])),
            format!("a wiring ablation of 'DUT' pairs {words}, where each side has a net")
        );
    }
    for repeated in [
        message(&[(&["mid", "inp", "mid"], &["vss"])], &[]),
        message(&[(&["vss"], &["mid", "mid"])], &[]),
        message(&[], &["mid", "inp", "mid"]),
    ] {
        assert_eq!(
            refused(&repeated),
            "a wiring ablation of 'DUT' has the net 'mid' twice"
        );
    }
    // A pair is the same either way round and in any order of its nets.
    let pair: (&[&str], &[&str]) = (&["inp", "mid"], &["vss"]);
    for (again, words) in [
        (pair, "['inp', 'mid'] with ['vss']"),
        ((pair.1, pair.0), "['vss'] with ['inp', 'mid']"),
        ((&["mid", "inp"], &["vss"]), "['inp', 'mid'] with ['vss']"),
    ] {
        assert_eq!(
            refused(&message(&[pair, again], &[])),
            format!("a wiring ablation of 'DUT' pairs {words} twice")
        );
    }
}

#[test]
fn an_instance_without_extracted_wiring_and_a_net_that_it_lacks_are_refused() {
    let mut other = bench();
    let package = other.testbench.get_or_insert_default();
    let top = (package.modules.iter_mut())
        .find(|m| m.name == package.top)
        .expect("the testbench");
    let Some(module::Body::Netlist(netlist)) = &mut top.body else {
        panic!("a testbench of a netlist");
    };
    // An instance of a schematic, beside the extracted block.
    netlist.instances.push(instance_of(
        "DRIVER",
        "driver_0123456789ab",
        &[("a", "inp")],
    ));
    package.modules.push(crate::adapt_tests::module_with(
        "driver_0123456789ab",
        vec![plain_port("a")],
        vec!["a".to_string()],
        vec![vsource_device("V", "a", "a", 0.0)],
    ));
    let fixture = extract_fixture(&other).expect("the fixture");
    let of = |instance: &str| compile::WiringAblation {
        instance: instance.to_string(),
        ..message(&[], &["mid"])
    };
    for instance in ["", "XDUT", "DUT/X1", "VIN"] {
        assert_eq!(
            taken(&fixture, &of(instance)),
            Err(format!(
                "a wiring ablation of '{instance}': the testbench has no such instance"
            ))
        );
    }
    let unwired = |instance: &str| {
        Err(format!(
            "a wiring ablation of '{instance}': it is no block extracted from its layout with its \
             source schematic, so it has no wiring to take out"
        ))
    };
    assert_eq!(taken(&fixture, &of("DRIVER")), unwired("DRIVER"));
    // Without its schematic, an extraction's nets have no names.
    let mut unnamed = bench();
    unnamed.annotated[0].schematic = MessageField::none();
    let unnamed = extract_fixture(&unnamed).expect("the fixture");
    assert_eq!(taken(&unnamed, &of("DUT")), unwired("DUT"));

    // A net by its path, a node of a wire's and a typo are no net's names.
    for net in ["X1/out", "mid.z1", "min"] {
        for message in [
            message(&[], &[net]),
            message(&[(&["mid"], &["inp", net])], &[]),
            message(&[(&[net], &["mid"])], &[]),
        ] {
            assert_eq!(
                taken(&fixture, &message),
                Err(format!(
                    "a wiring ablation of 'DUT' names the net '{net}', which its schematic \
                     doesn't have"
                ))
            );
        }
    }
}

/// A condition's ablation is read with it, refused as it is alone.
#[test]
fn a_condition_carries_an_ablation() {
    let condition = |ablation: compile::WiringAblation| {
        crate::adapt::condition_of(&compile::Condition {
            temperature: MessageField::some(crate::adapt_tests::qty(27.0, "degC")),
            supply_scale: MessageField::some(crate::adapt_tests::qty(1.0, "1")),
            wiring_ablation: MessageField::some(ablation),
            ..Default::default()
        })
    };
    let stated = message(&[(&["mid"], &["inp"])], &["mid"]);
    assert_eq!(
        condition(stated.clone())
            .expect("a condition")
            .wiring_ablation,
        Some(WiringAblation::from_proto(&stated).expect("an ablation"))
    );
    assert_eq!(
        condition(message(&[], &[])).expect_err("refused"),
        "a wiring ablation of 'DUT' states nothing to take out"
    );
}
