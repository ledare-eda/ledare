// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The cases of a pair of transistors on two placed halves, each half with a net
//! of its own, extracted with their wiring.

use buffa::{Message, MessageField};
use circuit_rust_proto::ledare::{
    Connection, Device, Intent, MirroredPair, Mosfet, Package, Port, SymmetryPair, device, intent,
};
use dut_rust_proto::ledare::dut::BlockUnderTest;
use spec_format::model::{NetGroup, Reference};
use spec_format::references::held;
use spec_format::{FileDescriptorSet, read_bench, read_look};
use spec_runner::compile::{Annotated, NodeWeight, PinPoint, Place, PlacedPin, Places};

use super::*;

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_string()).collect()
}

fn mosfet(name: &str, d: &str, g: &str, s: &str) -> Device {
    Device {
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
    }
}

fn symmetric(a: &str, b: &str) -> Intent {
    Intent {
        kind: Some(intent::Kind::Symmetry(Box::new(SymmetryPair {
            a: a.into(),
            b: b.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn mirrored(a: &str, b: &str) -> Intent {
    Intent {
        kind: Some(intent::Kind::Mirrored(Box::new(MirroredPair {
            a: a.into(),
            b: b.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn circuit(name: &str, ports: &[&str], inside: &[&str], devices: Vec<Device>) -> Module {
    Module {
        name: name.into(),
        ports: (ports.iter())
            .map(|port| Port {
                name: (*port).into(),
                ..Default::default()
            })
            .collect(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: strings(&[ports, inside].concat()),
            devices,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn netlist(module: &mut Module) -> &mut Netlist {
    match &mut module.body {
        Some(module::Body::Netlist(netlist)) => netlist,
        _ => panic!("a netlist"),
    }
}

/// M1 and M2 on `tail`, and X1 and X2 on their drains, `intents` its pairs. No
/// device is on the net `shield`.
fn schematic(intents: Vec<Intent>) -> Package {
    let mut top = circuit(
        "top",
        &["inp", "inn", "outp", "outn", "vss"],
        &["tail", "shield"],
        vec![
            mosfet("M1", "outn", "inp", "tail"),
            mosfet("M2", "outp", "inn", "tail"),
        ],
    );
    netlist(&mut top).intents = intents;
    netlist(&mut top).instances = [("X1", "outp"), ("X2", "outn")]
        .map(|(name, net)| Instance {
            name: name.into(),
            module: "half".into(),
            connections: [("p", net), ("vss", "vss")]
                .map(|(port, net)| Connection {
                    port: port.into(),
                    net: net.into(),
                    ..Default::default()
                })
                .into(),
            ..Default::default()
        })
        .into();
    let half = circuit(
        "half",
        &["p", "vss"],
        &["mid"],
        vec![mosfet("M1", "p", "mid", "mid")],
    );
    Package {
        top: "top".into(),
        modules: vec![top, half],
        ..Default::default()
    }
}

const DEVICES: &str = "
XM1 outn.t1 inp.t1 tail vss nfet
XM2 outp.t1 inn tail vss nfet
XX1.XM1 outp XX1.mid XX1.mid vss nfet
XX2.XM1 outn XX2.mid XX2.mid vss nfet
";

const RESISTORS: &str = "
R1 outp outp.t1 10
R2 outn outn.t1 10
R3 inp inp.t1 5
";

const CAPACITORS: &str = "
C1 outp outn 1f
C2 outp.t1 vss 2f
C3 vss outn.t1 2f
C4 XX1.mid vss 1.5f
C5 XX2.mid XX1.mid 0.5f
C6 inp outn 3f
C7 inn outp 3f
C8 tail vss 4f
";

/// The devices and the capacitors where no net has resistance, and so no taps.
fn joined() -> String {
    [DEVICES, CAPACITORS].concat().replace(".t1", "")
}

/// The block of `schematic`, extracted as `cards`.
fn extracted(schematic: Package, cards: &str) -> BlockUnderTest {
    let mut module = schematic.modules[0].clone();
    module.body = Some(module::Body::from(circuit_cards_testing::cards(cards)));
    BlockUnderTest {
        dut: MessageField::some(Fixture {
            testbench: MessageField::some(Package {
                top: module.name.clone(),
                modules: vec![module],
                ..Default::default()
            }),
            annotated: vec![Annotated {
                module: "top".into(),
                places: MessageField::some(Places {
                    places: ["M1", "M2"]
                        .map(|device| Place {
                            device: device.into(),
                            instance: format!("X{device}"),
                            polarity: "nmos".into(),
                            ..Default::default()
                        })
                        .into(),
                    ..Default::default()
                }),
                schematic: MessageField::some(schematic),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn symmetrical() -> Vec<Intent> {
    vec![symmetric("M1", "M2"), symmetric("X1", "X2")]
}

/// The cases of `block` of the look's one measure, `wiring_ablation(...)` of a
/// probe with `argument`, `keywords` and `columns` as the look writes them.
fn measured_with(
    block: &BlockUnderTest,
    argument: &str,
    keywords: &str,
    columns: &str,
) -> Result<Measured, String> {
    cases_with(block, argument, keywords, columns)
        .map_err(|refused| refused.into_iter().map(|(_, why)| why).collect())
}

/// As [`measured_with`], with each refusal's place.
fn cases_with(
    block: &BlockUnderTest,
    argument: &str,
    keywords: &str,
    columns: &str,
) -> Result<Measured, Vec<Refusal>> {
    let bench = read_bench(&format!(
        r#"
follower = fixture(ground = net("vss"), elements = {{"DUT": dut(at = (16, 10))}})

bench(measurements = {{"gain": probe(follower, output = net("outp"){argument})}})
"#
    ))
    .expect("the bench reads");
    let look = read_look(&format!(
        r#"look(queries = {{"q": query(simulate = [wiring_ablation(bench().gain{keywords})]{columns})}})"#
    ))
    .expect("the look reads");
    let runfiles = runfiles::Runfiles::create().expect("runfiles");
    let path = std::env::var("RUNNER_TEST_DESCRIPTORS").expect("a path");
    let bytes = std::fs::read(runfiles.rlocation(path).expect("a runfile")).expect("descriptors");
    let descriptors = FileDescriptorSet::decode_from_slice(&bytes).expect("descriptors");
    let types = [MeasurementType {
        name: "probe".into(),
        parameters: "ledare.runner_test.ProbeParameters".into(),
        result: "ledare.runner_test.ProbeResult".into(),
        descriptors: descriptors.clone(),
        roles: Vec::new(),
        search: false,
        max_stages: 1,
    }];
    let pool = DescriptorPool::new(descriptors).expect("a pool");
    let given = Given {
        block,
        types: &types,
        pool: &pool,
    };
    let lowered = spec_lowered::lowered(&look, &bench).expect("lowered");
    let mut found = cases(&lowered, &lowered.bench(&bench), &given)?;
    assert_eq!(found.len(), 1);
    Ok(found
        .remove(&("q".to_string(), "gain".to_string()))
        .expect("the measure's"))
}

fn measured(block: &BlockUnderTest, keywords: &str) -> Measured {
    measured_with(block, "", keywords, "").expect("cases")
}

/// Each case's name, with its capacitance in fF.
fn named(found: &Measured) -> Vec<(&str, Option<f64>)> {
    (found.cases.iter())
        .map(|case| {
            let rounded = case.farads.map(|farads| (farads * 1e18).round() / 1e3);
            (case.name(), rounded)
        })
        .collect()
}

fn case<'a>(found: &'a Measured, name: &str) -> &'a WiringAblation {
    (found.cases.iter())
        .find(|case| case.name() == name)
        .and_then(|case| case.ablation.as_ref())
        .unwrap_or_else(|| panic!("no case {name}"))
}

fn pairs(ablation: &WiringAblation) -> Vec<(Vec<&str>, Vec<&str>)> {
    fn names(nets: &[String]) -> Vec<&str> {
        nets.iter().map(String::as_str).collect()
    }
    (ablation.capacitance.iter())
        .map(|pair| (names(&pair.a), names(&pair.b)))
        .collect()
}

#[test]
fn each_class_and_each_nets_resistance_is_a_case_with_its_image() {
    let block = extracted(
        schematic(symmetrical()),
        &[DEVICES, RESISTORS, CAPACITORS].concat(),
    );
    let found = measured(&block, "");
    assert_eq!(
        named(&found),
        [
            ("all wiring", None),
            ("no wiring", Some(17.0)),
            ("C", Some(17.0)),
            ("R", None),
            ("C inn+inp|outn+outp", Some(6.0)),
            // Two of one size, by their names.
            ("C outn+outp|vss", Some(4.0)),
            ("C tail|vss", Some(4.0)),
            ("C X1/mid+X2/mid|vss", Some(1.5)),
            ("C outn+outp|outn+outp", Some(1.0)),
            ("C X1/mid+X2/mid|X1/mid+X2/mid", Some(0.5)),
            ("R inn+inp", None),
            ("R outn+outp", None),
        ]
    );
    assert_eq!((&found.one_sided, found.kept.len()), (&None, 0));
    // The message has the nets' flat names.
    let inside = case(&found, "C X1/mid+X2/mid|vss");
    assert_eq!(inside.instance, "DUT");
    assert_eq!(pairs(inside), [(vec!["XX1.mid", "XX2.mid"], vec!["vss"])]);
    assert!(inside.resistance.is_empty());
    let every = vec![
        "XX1.mid", "XX2.mid", "inn", "inp", "outn", "outp", "shield", "tail", "vss",
    ];
    let everything = [(every.clone(), every)];
    assert_eq!(pairs(case(&found, "C")), everything);
    // As the nets' own cases name them, inp's image too, which has none.
    let joined = case(&found, "R");
    assert_eq!(joined.resistance, ["inn", "inp", "outn", "outp"]);
    assert!(case(&found, "R").capacitance.is_empty());
    let nothing = case(&found, "no wiring");
    assert_eq!(pairs(nothing), everything);
    assert_eq!(nothing.resistance, case(&found, "R").resistance);
    assert_eq!(case(&found, "R inn+inp").resistance, ["inn", "inp"]);
}

#[test]
fn a_mirrored_pairs_nets_are_images_as_a_symmetric_pairs_are() {
    // M2 drives X2 alone, so that no symmetry of the circuit pairs the two.
    let mut lopsided = schematic(vec![mirrored("M1", "M2")]);
    netlist(&mut lopsided.modules[0]).instances.remove(0);
    let block = extracted(
        lopsided,
        "XM1 outn inp tail vss nfet\nXM2 outp inn tail vss nfet\nXX2.XM1 outn XX2.mid XX2.mid vss nfet\nC1 inp vss 1f\nC2 inn vss 1f",
    );
    let found = measured(&block, "");
    assert_eq!(named(&found)[3], ("C inn+inp|vss", Some(2.0)));
}

/// A top module of the ports `ports` that places an amplifier's input pair with
/// its cascodes at each of `placed`, on nets for `inp`, `inn` and `out`. The
/// amplifier's outputs differ, so that its pairs are only mirrored.
fn amplifiers(ports: &[&str], placed: &[(&str, [&str; 3])], intents: Vec<Intent>) -> Package {
    let mut amplifier = circuit(
        "amplifier",
        &["inp", "inn", "out", "vss"],
        &["f1", "f2", "tail", "x"],
        vec![
            mosfet("M1", "f1", "inp", "tail"),
            mosfet("M2", "f2", "inn", "tail"),
            mosfet("M3", "x", "vss", "f1"),
            mosfet("M4", "out", "vss", "f2"),
            mosfet("M5", "x", "x", "vss"),
        ],
    );
    netlist(&mut amplifier).intents = vec![mirrored("M1", "M2"), mirrored("M3", "M4")];
    let mut top = circuit("top", ports, &[], Vec::new());
    netlist(&mut top).intents = intents;
    netlist(&mut top).instances = (placed.iter())
        .map(|(name, [inp, inn, out])| Instance {
            name: (*name).into(),
            module: "amplifier".into(),
            connections: [("inn", inn), ("inp", inp), ("out", out), ("vss", &"vss")]
                .map(|(port, net)| Connection {
                    port: port.into(),
                    net: (*net).into(),
                    ..Default::default()
                })
                .into(),
            ..Default::default()
        })
        .collect();
    Package {
        top: "top".into(),
        modules: vec![top, amplifier],
        ..Default::default()
    }
}

/// The cards of the amplifier at `name`, with the wiring of its inner nets.
fn amplifier_cards(name: &str, [inp, inn, out]: [&str; 3]) -> String {
    let at = |net: &str| format!("X{name}.{net}");
    let [f1, f2, tail, x] = ["f1", "f2", "tail", "x"].map(at);
    format!(
        "{0} {f1}.t1 {inp} {tail} vss nfet
{1} {f2}.t1 {inn} {tail} vss nfet
{2} {x} vss {f1} vss nfet
{3} {out} vss {f2} vss nfet
{4} {x} {x} vss vss nfet
R{name}1 {f1} {f1}.t1 10
R{name}2 {f2} {f2}.t1 10
C{name}1 {f1} vss 1f
C{name}2 {f2} vss 1f
C{name}3 {x} vss 0.5f
",
        at("XM1"),
        at("XM2"),
        at("XM3"),
        at("XM4"),
        at("XM5"),
    )
}

#[test]
fn a_placed_blocks_mirrored_pairs_pair_its_inner_nets() {
    // The amplifier's inputs are its mirrored pair's gates, and stay two nets of
    // the top module, which pairs nothing.
    let nets = ["p", "n", "o"];
    let block = extracted(
        amplifiers(&["p", "n", "o", "vss"], &[("X1", nets)], Vec::new()),
        &(amplifier_cards("X1", nets) + "C1 p vss 4f\nC2 n vss 3f\n"),
    );
    let found = measured(&block, "");
    assert_eq!(
        named(&found)[4..],
        [
            ("C p|vss", Some(4.0)),
            ("C n|vss", Some(3.0)),
            ("C X1/f1+X1/f2|vss", Some(2.0)),
            // Its image would be a port, `out`.
            ("C X1/x|vss", Some(0.5)),
            ("R X1/f1+X1/f2", None),
        ]
    );
    let paired = case(&found, "C X1/f1+X1/f2|vss");
    assert_eq!(pairs(paired), [(vec!["XX1.f1", "XX1.f2"], vec!["vss"])]);
    let joined = &case(&found, "R X1/f1+X1/f2").resistance;
    assert_eq!(joined, &["XX1.f1", "XX1.f2"]);
}

#[test]
fn a_block_that_mirrors_another_pairs_its_inner_nets_with_the_others() {
    let (first, second) = (["p1", "n1", "o1"], ["p2", "n2", "o2"]);
    let block = extracted(
        amplifiers(
            &["p1", "n1", "o1", "p2", "n2", "o2", "vss"],
            &[("X1", first), ("X2", second)],
            vec![symmetric("X1", "X2")],
        ),
        &(amplifier_cards("X1", first) + &amplifier_cards("X2", second)),
    );
    let found = measured(&block, "");
    assert_eq!(
        named(&found)[4..],
        [
            ("C X1/f1+X2/f1|vss", Some(2.0)),
            ("C X1/f2+X2/f2|vss", Some(2.0)),
            ("C X1/x+X2/x|vss", Some(1.0)),
            ("R X1/f1+X2/f1", None),
            ("R X1/f2+X2/f2", None),
        ]
    );
    assert_eq!(
        pairs(case(&found, "C X1/f1+X2/f1|vss")),
        [(vec!["XX1.f1", "XX2.f1"], vec!["vss"])]
    );
}

#[test]
fn contradicting_pairs_leave_each_net_alone() {
    let mut intents = symmetrical();
    intents.push(symmetric("M1", "M1"));
    let block = extracted(schematic(intents), &joined());
    let found = measured(&block, "");
    assert_eq!(
        found.one_sided.as_deref(),
        Some("top: M1 is paired with itself")
    );
    let names: Vec<&str> = found.cases.iter().map(Case::name).collect();
    assert!(names.contains(&"C inp|outn") && names.contains(&"C inn|outp"));
    // Still by the names that sign-off gives.
    assert!(names.contains(&"C X1/mid|X2/mid"), "{names:?}");
}

#[test]
fn a_net_that_a_loop_break_cuts_and_its_image_keep_their_resistance() {
    let block = extracted(
        schematic(symmetrical()),
        &[DEVICES, RESISTORS, CAPACITORS, "R4 inn inn.t1 5\n"].concat(),
    );
    let found = measured_with(&block, ", terminals = [term(\"DUT/M1.g\")]", "", "").expect("cases");
    assert_eq!(found.kept, ["inn+inp"]);
    // Nor has a case of all resistance one of the two without it, so that it is
    // what the nets' own cases take out.
    for name in ["R", "no wiring", "R outn+outp"] {
        assert_eq!(case(&found, name).resistance, ["outn", "outp"]);
    }
    let joined: Vec<&str> = (found.cases.iter())
        .map(Case::name)
        .filter(|name| name.starts_with("R "))
        .collect();
    assert_eq!(joined, ["R outn+outp"]);
    // Its capacitance has its cases, as it is where the break leaves it.
    assert_eq!(pairs(case(&found, "C inn+inp|outn+outp")).len(), 1);
    // The same where the image alone has resistance.
    let gate = ", terminals = [term(\"DUT/M2.g\")]";
    let block = extracted(
        schematic(symmetrical()),
        &[DEVICES, RESISTORS, CAPACITORS].concat(),
    );
    let found = measured_with(&block, gate, "", "").expect("cases");
    assert_eq!(found.kept, ["inn+inp"]);
    assert_eq!(case(&found, "R").resistance, ["outn", "outp"]);
    assert!(found.cases.iter().all(|case| case.name() != "R inn+inp"));
}

#[test]
fn largest_makes_the_other_classes_one_case() {
    let block = extracted(schematic(symmetrical()), &joined());
    let every = measured(&block, "");
    let found = measured(&block, ", largest = 2");
    assert_eq!(
        named(&found),
        [
            ("all wiring", None),
            ("no wiring", Some(17.0)),
            ("C", Some(17.0)),
            ("C inn+inp|outn+outp", Some(6.0)),
            ("C outn+outp|vss", Some(4.0)),
            ("C rest", Some(7.0)),
        ]
    );
    // The rest is each class that isn't a case, in their order.
    let others: Vec<Pair> = (every.cases[5..].iter())
        .flat_map(|case| case.ablation.clone().expect("a class").capacitance)
        .collect();
    assert_eq!(case(&found, "C rest").capacitance, others);
    assert_eq!(measured(&block, ", largest = 6"), every);
    assert_eq!(measured(&block, ", largest = 1000"), every);
}

/// The block's one schematic, extracted with all of its wiring.
fn wired() -> BlockUnderTest {
    extracted(
        schematic(symmetrical()),
        &[DEVICES, RESISTORS, CAPACITORS].concat(),
    )
}

/// `block` as `<name>_check` reads it, its schematic alone.
fn drawn(mut block: BlockUnderTest) -> BlockUnderTest {
    let dut = block.dut.get_or_insert_default();
    let schematic = std::mem::take(&mut dut.annotated)[0].schematic.clone();
    dut.testbench = schematic;
    block
}

#[test]
fn a_group_of_nets_is_one_net_of_the_classes() {
    let block = wired();
    // A net, the nets on ports of the block and of a placed one, which is on `outp`,
    // and those inside placed blocks.
    let groups = r#", together = {
        "rails": [port("DUT.vss"), net("DUT/tail")],
        "outs": [port("DUT/X1.p"), port("DUT.outn")],
        "halves": [part("DUT/X1"), part("DUT/X2")],
    }"#;
    let found = measured(&block, groups);
    assert_eq!(
        named(&found),
        [
            ("all wiring", None),
            ("no wiring", Some(17.0)),
            ("C", Some(17.0)),
            ("R", None),
            ("C inn+inp|outs", Some(6.0)),
            ("C outs|rails", Some(4.0)),
            ("C rails|rails", Some(4.0)),
            ("C halves|rails", Some(1.5)),
            ("C outs|outs", Some(1.0)),
            ("C halves|halves", Some(0.5)),
            ("R inn+inp", None),
            ("R outs", None),
        ]
    );
    // By their flat names in what each leaves out.
    let inner = vec!["XX1.mid", "XX2.mid"];
    assert_eq!(
        pairs(case(&found, "C halves|rails")),
        [(inner, vec!["tail", "vss"])]
    );
    assert_eq!(case(&found, "R outs").resistance, ["outn", "outp"]);
    // Every part of the wiring is as without the groups.
    let without = measured(&block, "");
    for name in ["C", "no wiring"] {
        assert_eq!(
            case(&found, name).capacitance,
            case(&without, name).capacitance
        );
        assert_eq!(
            case(&found, name).resistance,
            case(&without, name).resistance
        );
    }
    let fewer = measured(&block, &format!("{groups}, largest = 1"));
    assert_eq!(named(&fewer)[5], ("C rest", Some(11.0)));
    // Before layout there is one case, as without them.
    assert_eq!(measured(&drawn(block), groups), Measured::whole());
}

#[test]
fn a_group_joins_two_nets_that_the_pairs_give_no_image() {
    // The inputs of a placed amplifier, whose own mirrored pair swaps them, on two
    // nets that nothing in the block around it pairs.
    let nets = ["a", "b", "o"];
    let mut package = amplifiers(&["o", "vss"], &[("X1", nets)], Vec::new());
    netlist(&mut package.modules[0]).nets = strings(&["o", "vss", "a", "b"]);
    let cards = amplifier_cards("X1", nets) + "C1 a vss 4f\nC2 b vss 3f\n";
    let block = extracted(package, &cards);
    assert_eq!(
        named(&measured(&block, ""))[4..6],
        [("C a|vss", Some(4.0)), ("C b|vss", Some(3.0))]
    );
    for inputs in [
        r#"net("DUT/a"), net("DUT/b")"#,
        r#"port("DUT/X1.inp"), port("DUT/X1.inn")"#,
    ] {
        let found = measured(&block, &format!(r#", together = {{"inputs": [{inputs}]}}"#));
        assert_eq!(named(&found)[4], ("C inputs|vss", Some(7.0)));
        assert_eq!(
            pairs(case(&found, "C inputs|vss")),
            [(vec!["a", "b"], vec!["vss"])]
        );
    }
}

#[test]
fn a_group_of_a_net_that_a_loop_break_cuts_keeps_its_resistance() {
    let cards = [DEVICES, RESISTORS, CAPACITORS, "R5 tail tail.t1 5\n"].concat();
    let block = extracted(schematic(symmetrical()), &cards);
    let gate = ", terminals = [term(\"DUT/M1.g\")]";
    let whole = measured_with(&block, gate, "", "").expect("cases");
    assert_eq!(whole.kept, ["inn+inp"]);
    assert_eq!(case(&whole, "R").resistance, ["outn", "outp", "tail"]);
    let group = r#", together = {"stage": [port("DUT.inp"), port("DUT.inn"), net("DUT/tail")]}"#;
    let found = measured_with(&block, gate, group, "").expect("cases");
    // The tail's too, so that all resistance is still what its cases take out.
    assert_eq!(found.kept, ["stage"]);
    for name in ["R", "no wiring", "R outn+outp"] {
        assert_eq!(case(&found, name).resistance, ["outn", "outp"], "{name}");
    }
    assert!(found.cases.iter().all(|case| case.name() != "R stage"));
}

#[test]
fn a_group_that_cant_be_one_side_is_refused_at_its_place() {
    let block = wired();
    let one =
        "taking the wiring off one of the two alone would measure the imbalance that this makes";
    let outside =
        "is of nothing inside DUT, the fixture's block under test, as net(\"DUT/tail\") is";
    for (together, refusals) in [
        (
            r#"{"a": [port("DUT.outp")]}"#,
            vec![(
                "port(",
                format!("a has port(\"DUT.outp\") without its mirror image, and {one}: add port(\"DUT.outn\") to it"),
            )],
        ),
        (
            r#"{"a": [part("DUT/X1"), net("DUT/tail")]}"#,
            vec![(
                "part(",
                format!("a has part(\"DUT/X1\") without its mirror image, and {one}: add part(\"DUT/X2\") to it"),
            )],
        ),
        (
            r#"{"a": [net("DUT/X1/mid")]}"#,
            vec![(
                "net(",
                format!("a has net(\"DUT/X1/mid\") without its mirror image, and {one}: add net(\"DUT/X2/mid\") to it"),
            )],
        ),
        (
            r#"{"a": [port("DUT.inp")], "b": [port("DUT.inn")]}"#,
            vec![
                (
                    "port(\"DUT.inp",
                    format!("a has port(\"DUT.inp\") without its mirror image, and {one}: add port(\"DUT.inn\") of b to it"),
                ),
                (
                    "port(\"DUT.inn",
                    format!("b has port(\"DUT.inn\") without its mirror image, and {one}: add port(\"DUT.inp\") of a to it"),
                ),
            ],
        ),
        (
            r#"{"a": [net("DUT/X1/mid"), net("DUT/X2/mid")], "b": [part("DUT/X1")]}"#,
            vec![(
                "part(",
                "the net X1/mid is in a by net(\"DUT/X1/mid\") and in b by part(\"DUT/X1\"), and counts once: leave one out".to_string(),
            )],
        ),
        (
            r#"{"a": [port("DUT.vss"), port("DUT/X2.vss")]}"#,
            vec![(
                "port(\"DUT/X2",
                "the net vss is in a by port(\"DUT.vss\") and in a by port(\"DUT/X2.vss\"), and counts once: leave one out".to_string(),
            )],
        ),
        (
            r#"{"tail": [port("DUT.vss")]}"#,
            vec![(
                "\"tail\"",
                "tail is a net of the block, whose cases a group of its name would hide: name the group otherwise".to_string(),
            )],
        ),
        (
            r#"{"a": [part("DUT/M1")], "b": [part("DUT/X9")], "c": [part("DUT/X9/X1")]}"#,
            vec![
                (
                    "part(\"DUT/M1",
                    "part(\"DUT/M1\") is a device, which has no net inside: name the nets that it is on, as net(\"DUT/tail\")".to_string(),
                ),
                (
                    "part(\"DUT/X9\"",
                    "part(\"DUT/X9\") names no part of the block's schematic: those there are X1 and X2".to_string(),
                ),
                (
                    "part(\"DUT/X9/X1",
                    "part(\"DUT/X9/X1\") names no part of the block's schematic".to_string(),
                ),
            ],
        ),
        (
            r#"{"a": [net("DUT/no"), port("DUT.no"), port("DUT/X1.no"), port("DUT/M1.g")]}"#,
            vec![
                (
                    "net(",
                    "net(\"DUT/no\") names no net of the block's schematic: those there are tail and shield".to_string(),
                ),
                (
                    "port(\"DUT.no",
                    "port(\"DUT.no\") names no port of the block's schematic: those there are inp, inn, outp, outn and vss".to_string(),
                ),
                (
                    "port(\"DUT/X1",
                    "port(\"DUT/X1.no\") names no port of the block's schematic: those there are p and vss".to_string(),
                ),
                (
                    "port(\"DUT/M1",
                    "port(\"DUT/M1.g\") names no port of the block's schematic".to_string(),
                ),
            ],
        ),
        (
            r#"{"a": [net("DUT/outp"), net("DUT/X1/p")]}"#,
            vec![
                (
                    "net(\"DUT/outp",
                    "net(\"DUT/outp\") is of a port: write port(\"DUT.outp\")".to_string(),
                ),
                (
                    "net(\"DUT/X1",
                    "net(\"DUT/X1/p\") is of a port: write port(\"DUT/X1.p\")".to_string(),
                ),
            ],
        ),
        (
            r#"{"a": [net("tail"), port("DRV.y"), part("DUT"), net("DRV/tail")]}"#,
            vec![
                ("net(\"tail", format!("net(\"tail\") {outside}")),
                ("port(", format!("port(\"DRV.y\") {outside}")),
                ("part(", format!("part(\"DUT\") {outside}")),
                ("net(\"DRV", format!("net(\"DRV/tail\") {outside}")),
            ],
        ),
    ] {
        let line = format!(
            r#"look(queries = {{"q": query(simulate = [wiring_ablation(bench().gain, together = {together})])}})"#
        );
        let expected: Vec<(usize, String)> = (refusals.into_iter())
            .map(|(at, why)| {
                let from = line.find("together").expect("the groups");
                (from + line[from..].find(at).expect("the place") + 1, why)
            })
            .collect();
        let keywords = format!(", together = {together}");
        // As its check refuses it of the schematic.
        for block in [&block, &drawn(block.clone())] {
            let found: Vec<(usize, String)> = (cases_with(block, "", &keywords, ""))
                .expect_err(together)
                .into_iter()
                .map(|(at, why)| (at.expect("a place").column as usize, why))
                .collect();
            assert_eq!(found, expected);
        }
    }
}

#[test]
fn a_groups_paths_reach_blocks_inside_blocks() {
    // The block of the other tests as Y1 of another, whose port o its outp is on.
    let mut package = schematic(symmetrical());
    let mut outer = circuit("outer", &["o", "vss"], &["i", "n", "q"], Vec::new());
    netlist(&mut outer).instances = vec![Instance {
        name: "Y1".into(),
        module: "top".into(),
        connections: [
            ("inp", "i"),
            ("inn", "n"),
            ("outp", "o"),
            ("outn", "q"),
            ("vss", "vss"),
        ]
        .map(|(port, net)| Connection {
            port: port.into(),
            net: net.into(),
            ..Default::default()
        })
        .into(),
        ..Default::default()
    }];
    package.top = "outer".into();
    package.modules.push(outer);
    let nets = |listed: &[(Kind, &str)]| {
        let group = NetGroup {
            name: "a".into(),
            nets: (listed.iter())
                .map(|(kind, name)| Reference {
                    name: (*name).into(),
                    kind: held(*kind),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let named = Named::of(&package).expect("its names");
        (named.groups(&[group], "DUT"))
            .map(|found| found.into_keys().collect::<Vec<_>>())
            .map_err(|refused| refused.into_iter().map(|(_, why)| why).collect::<Vec<_>>())
    };
    // Each port's net is the outermost block's that has it.
    assert_eq!(
        nets(&[
            (Kind::PartPort, "DUT/Y1/X1.p"),
            (Kind::PartPort, "DUT/Y1/X2.p"),
            (Kind::Net, "DUT/Y1/tail"),
        ]),
        Ok(strings(&["XY1.tail", "o", "q"]))
    );
    // And a part has those of the blocks in it, whose images are in it too.
    assert_eq!(
        nets(&[(Kind::Part, "DUT/Y1")]),
        Ok(strings(&[
            "XY1.XX1.mid",
            "XY1.XX2.mid",
            "XY1.shield",
            "XY1.tail"
        ]))
    );
    let half = nets(&[(Kind::Part, "DUT/Y1/X2")]).expect_err("its image");
    assert!(
        half[0].ends_with(": add part(\"DUT/Y1/X1\") to it"),
        "{half:?}"
    );
}

#[test]
fn a_part_without_a_net_of_its_own_is_refused() {
    let mut package = schematic(Vec::new());
    netlist(&mut package.modules[1]).nets = strings(&["p", "vss"]);
    let block = extracted(
        package,
        &joined()
            .replace("XX1.mid", "outp")
            .replace("XX2.mid", "outn"),
    );
    let refused = measured_with(&block, "", r#", together = {"a": [part("DUT/X1")]}"#, "");
    assert_eq!(
        refused,
        Err("part(\"DUT/X1\") has no net of its own: name those that its ports are on, as port(\"DUT/X1.p\")".to_string())
    );
}

#[test]
fn a_case_that_leaves_nothing_out_is_none() {
    let devices = DEVICES.replace(".t1", "");
    let of = |cards: &str| measured(&extracted(schematic(symmetrical()), cards), "");
    // As pex = "capacitance_only" leaves it: no wiring is C, and there is no R.
    let found = of(&format!("{devices}C1 inp vss 1f"));
    let names: Vec<&str> = found.cases.iter().map(Case::name).collect();
    assert_eq!(names, ["all wiring", "no wiring", "C", "C inn+inp|vss"]);
    let without = |name: &str| WiringAblation {
        case: String::new(),
        ..case(&found, name).clone()
    };
    assert_eq!(without("no wiring"), without("C"));
    assert_eq!(of(&devices), Measured::whole());
    // The schematic, on which the look's check plans, has no wiring.
    let mut drawn = extracted(schematic(symmetrical()), &devices);
    drawn.dut.get_or_insert_default().testbench = MessageField::some(schematic(symmetrical()));
    assert_eq!(measured(&drawn, ""), Measured::whole());
}

#[test]
fn more_cases_than_the_limit_are_refused_unless_largest_bounds_them() {
    // 20 nets and the capacitors between each two: 190 classes, and the three
    // references without resistance beside all of the wiring.
    let nets: Vec<String> = (0..21).map(|k| format!("n{k}")).collect();
    let names: Vec<&str> = nets.iter().map(String::as_str).collect();
    let block = |count: usize| {
        let mut cards = String::new();
        for (i, a) in names[..count].iter().enumerate() {
            for b in &names[..i] {
                cards.push_str(&format!("C{a}{b} {a} {b} 1f\n"));
            }
        }
        let top = circuit("top", &names[..count], &[], Vec::new());
        extracted(
            Package {
                top: "top".into(),
                modules: vec![top],
                ..Default::default()
            },
            &cards,
        )
    };
    assert_eq!(measured(&block(20), "").cases.len(), 193);
    assert_eq!(
        measured_with(&block(21), "", "", "").expect_err("refused"),
        "query q's gain: its wiring makes 213 cases at each condition, 210 of them classes of capacitance, more than 200: state largest = 40, which keeps the 40 classes of most capacitance and takes the others out together, as C rest, or name nets that matter together as one, as together = {\"slices\": [net(\"DUT/mid0\"), net(\"DUT/mid1\")]}"
    );
    assert_eq!(measured(&block(21), ", largest = 205").cases.len(), 209);
}

#[test]
fn a_read_of_a_net_that_a_case_takes_off_the_circuit_is_refused() {
    let mut block = extracted(schematic(symmetrical()), &(joined() + "C9 shield vss 1f\n"));
    let refusal = |read: &str| {
        format!(
            "query q's gain: it reads {read}, on a net without a device, which a case without its wiring doesn't have"
        )
    };
    let why = refusal("net(\"DUT/shield\")");
    let shield = ", columns = [v(net(\"DUT/shield\"))]";
    let refused = |argument: &str, columns: &str| measured_with(&block, argument, "", columns);
    assert_eq!(refused("", shield), Err(why.clone()));
    let captured = format!("{shield}, keep_bias_point = True");
    assert_eq!(refused("", &captured), Err(why.clone()));
    let probed = ", probes = [net(\"DUT/shield\")]";
    assert_eq!(refused(probed, ""), Err(why));
    // A net that a device is on is there in every case.
    let kept = ", columns = [v(net(\"DUT/tail\")), v(net(\"DUT/X1/mid\"))]";
    assert!(refused("", kept).is_ok());
    // A port of a placed block on such a net is read at the net's nodes.
    let pin = |instance: &str, node: &str| PlacedPin {
        instance: instance.into(),
        pin: "p".into(),
        points: vec![PinPoint {
            nodes: vec![NodeWeight {
                node: node.into(),
                weight: 1.0,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    block.dut.get_or_insert_default().annotated[0].pins =
        vec![pin("X1", "shield"), pin("X2", "outn")];
    let refused = |argument: &str, columns: &str| measured_with(&block, argument, "", columns);
    let why = refusal("port(\"DUT/X1.p\")");
    let column = ", columns = [v(port(\"DUT/X1.p\"))]";
    assert_eq!(refused("", column), Err(why.clone()));
    let probed = ", probes = [port(\"DUT/X1.p\")]";
    assert_eq!(refused(probed, ""), Err(why));
    assert!(refused("", ", columns = [v(port(\"DUT/X2.p\"))]").is_ok());
}
