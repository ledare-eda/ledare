// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The cases that a look's `wiring_ablation(...)` makes of real blocks'
//! extractions on gf180mcuD (`spec_wiring_cases`; decisions/specs.md, "A look's
//! wiring ablation is a population of the wiring's parts, ..."): those that this
//! file finds of the names of the cards' nodes and of the images and the groups
//! that it states, each class of the capacitance that the cards have between its nets, and none
//! that the ngspice compile program refuses.
//!
//! Its arguments: `<block>=<path>` of each block under test, and of
//! dac_comparator, which has no spec and so none, `extraction=<path>` and
//! `schematic=<path>`.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use buffa::MessageField;
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::generated::descriptor::{
    DescriptorProto, FileDescriptorProto, FileDescriptorSet,
};
use circuit_rust_proto::ledare::cards::card::Element;
use circuit_rust_proto::ledare::{Instance, Module, Netlist, Package, module};
use compile_rust_proto::ledare::sim::{Annotated, Fixture};
use dut_rust_proto::ledare::dut::BlockUnderTest;
use extraction_rust_proto::ledare::Extraction;
use sim_compile::ablation::{WiringAblation, ablated};
use sim_compile::adapt::extract_fixture;
use spec_format::{MeasurementType, read_bench, read_look};
use spec_wiring_cases::{Case, Given, Measured, cases};

/// A group of nets: its name, what the look lists, and the nets that these are,
/// each by its path or, of all inside a placed block, by the block's and a slash.
type Group<'a> = (&'a str, &'a str, &'a [&'a str]);

/// A block by its name, the nets that are each other's mirror images, and groups of
/// some.
type Cased<'a> = (&'a str, BlockUnderTest, &'a [[&'a str; 2]], &'a [Group<'a>]);

/// The cases of `block` of a measure that reads nothing inside it, with `groups`.
fn measured(block: &BlockUnderTest, groups: &[Group]) -> Measured {
    let bench = read_bench(
        r#"placed = fixture(ground = net("vss"), elements = {"DUT": dut(at = (0, 0))})

bench(measurements = {"m": reading(placed)})
"#,
    )
    .expect("a bench");
    let listed: Vec<String> = (groups.iter())
        .map(|(name, listed, _)| format!(r#""{name}": [{listed}]"#))
        .collect();
    let together = if groups.is_empty() {
        String::new()
    } else {
        format!(", together = {{{}}}", listed.join(", "))
    };
    let look = read_look(&format!(
        r#"look(queries = {{"q": query(simulate = [wiring_ablation(bench().m{together})])}})"#
    ))
    .expect("a look");
    let descriptors = FileDescriptorSet {
        file: vec![FileDescriptorProto {
            name: Some("reading.proto".into()),
            message_type: vec![DescriptorProto {
                name: Some("Parameters".into()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let types = [MeasurementType {
        name: "reading".into(),
        parameters: "Parameters".into(),
        result: "Parameters".into(),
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
    let found = cases(&lowered, &bench, &given).expect("cases");
    found.into_values().next().expect("the measure's")
}

/// The block of `extraction`, of `schematic`, as its block under test holds it.
fn block_of(extraction: &Extraction, schematic: Package) -> BlockUnderTest {
    let top = (schematic.modules.iter())
        .find(|module| module.name == schematic.top)
        .expect("a top module");
    let mut module = top.clone();
    let cards = circuit_cards::of_extraction(extraction).expect("cards");
    module.body = Some(module::Body::from(cards));
    BlockUnderTest {
        dut: MessageField::some(Fixture {
            annotated: vec![Annotated {
                module: module.name.clone(),
                schematic: MessageField::some(schematic),
                ..Default::default()
            }],
            testbench: MessageField::some(Package {
                top: module.name.clone(),
                modules: vec![module],
                ..Default::default()
            }),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Holds that the compile program takes each case out of `block`'s wiring.
fn holds_that_each_case_compiles(name: &str, block: &BlockUnderTest, found: &Measured) {
    let mut fixture = (*block.dut).clone();
    let package = fixture.testbench.get_or_insert_default();
    let testbench = Module {
        name: "testbench".into(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            instances: vec![Instance {
                name: "DUT".into(),
                module: package.top.clone(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    package.top = testbench.name.clone();
    package.modules.push(testbench);
    let fixture = extract_fixture(&fixture).expect("a fixture");
    for case in &found.cases {
        let Some(message) = &case.ablation else {
            continue;
        };
        let taken = WiringAblation::from_proto(message)
            .and_then(|ablation| ablated(&fixture, Some(&ablation)).map(|_| ()));
        assert_eq!(taken, Ok(()), "{name}, {}", case.name());
    }
}

/// A net, by its path as sign-off names it, of `node`, a node of an extraction: a
/// tap is its net's name, a dot, a letter and a number, and a net inside a placed
/// block, `XXC.tail`, is of the instance `XC`.
fn net(node: &str) -> String {
    let net = match node.rsplit_once('.') {
        Some((net, tap))
            if tap.len() > 1
                && tap.starts_with(|c: char| c.is_ascii_lowercase())
                && tap[1..].bytes().all(|b| b.is_ascii_digit()) =>
        {
            net
        }
        _ => node,
    };
    match net.strip_prefix('X').and_then(|rest| rest.split_once('.')) {
        Some((instance, inner)) => format!("{instance}/{inner}"),
        None => net.to_string(),
    }
}

/// Holds `found` to the cases of `block`'s cards by the names of their nodes, of
/// which `images` are each other's mirror images and `groups` one net each: the
/// references, each class with its capacitance, and each net with resistance.
fn holds_the_cases(
    name: &str,
    block: &BlockUnderTest,
    images: &[[&str; 2]],
    groups: &[Group],
    found: &Measured,
) {
    let side = |node: &str| -> String {
        let net = net(node);
        let of = |group: &&Group| {
            let has =
                |given: &&str| *given == net || given.ends_with('/') && net.starts_with(given);
            group.2.iter().any(has)
        };
        if let Some((group, ..)) = groups.iter().find(of) {
            return group.to_string();
        }
        (images.iter())
            .find(|pair| pair.contains(&net.as_str()))
            .map_or(net, |pair| pair.join("+"))
    };
    let mut classes: BTreeMap<String, f64> = BTreeMap::new();
    let mut joined: BTreeSet<String> = BTreeSet::new();
    let cards = circuit_cards::body(&block.dut.testbench.modules[0]).expect("cards");
    for card in &cards.cards {
        match &card.element {
            Some(Element::Capacitor(capacitor)) => {
                let mut sides = [side(&capacitor.nets[0]), side(&capacitor.nets[1])];
                sides.sort();
                let farads = circuit_cards::number(&capacitor.value, 0).expect("a value");
                *classes.entry(format!("C {}", sides.join("|"))).or_default() += farads;
            }
            Some(Element::Resistor(resistor)) => {
                joined.insert(format!("R {}", side(&resistor.nets[0])));
            }
            _ => {}
        }
    }
    assert!(!classes.is_empty() && !joined.is_empty(), "{name}");
    let names: Vec<&str> = found.cases.iter().map(|case| case.name()).collect();
    let mut sorted: Vec<&str> = names.clone();
    sorted.sort_unstable();
    let mut expected: Vec<&str> = (classes.keys().chain(&joined))
        .map(String::as_str)
        .chain(["all wiring", "no wiring", "C", "R"])
        .collect();
    expected.sort_unstable();
    assert_eq!(sorted, expected, "{name}'s cases");
    for case in &found.cases {
        if let Some(farads) = classes.get(case.name()) {
            let listed = case.farads.expect("a class's capacitance");
            let what = format!("{name}, {}", case.name());
            assert!((listed / farads - 1.0).abs() < 1e-9, "{what}");
        }
    }
}

fn main() {
    let runfiles = runfiles::Runfiles::create().expect("runfiles");
    let given: HashMap<String, Vec<u8>> = std::env::args()
        .skip(1)
        .map(|argument| {
            let (name, path) = argument.split_once('=').expect("<name>=<path>");
            let path = runfiles.rlocation(path).expect("a runfile");
            (name.to_string(), std::fs::read(path).expect("a file"))
        })
        .collect();
    let block = |name: &str| -> BlockUnderTest {
        build_decode::decode(&given[name]).expect("a block under test")
    };
    let dac_comparator = block_of(
        &build_decode::decode(&given["extraction"]).expect("an extraction"),
        build_decode::decode(&given["schematic"]).expect("a schematic"),
    );
    // Each block's images, by its schematic's pairs: the current DAC and the CDAC
    // have none, and dac_comparator those of its two arrays, XP and XN, and of
    // the pairs inside its comparator.
    let blocks: [Cased; 5] = [
        (
            "strongarm",
            block("strongarm"),
            &[["M1.d", "M10.d"], ["inn", "inp"], ["outn", "outp"]],
            &[
                (
                    "supplies",
                    r#"port("DUT.vdd"), port("DUT.vss")"#,
                    &["vdd", "vss"],
                ),
                (
                    "inner",
                    r#"net("DUT/M1.d"), net("DUT/M10.d"), net("DUT/tail")"#,
                    &["M1.d", "M10.d", "tail"],
                ),
            ],
        ),
        (
            "folded_cascode",
            block("folded_cascode"),
            &[["f1", "f2"], ["inn", "inp"], ["p1", "p2"]],
            &[],
        ),
        ("current_dac", block("current_dac"), &[], &[]),
        ("cdac", block("cdac"), &[], &[]),
        (
            "dac_comparator",
            dac_comparator,
            &[
                ["XC/M1.d", "XC/M10.d"],
                ["b0n", "b0p"],
                ["b1n", "b1p"],
                ["b2n", "b2p"],
                ["b3n", "b3p"],
                ["b4n", "b4p"],
                ["bdn", "bdp"],
                ["outn", "outp"],
                ["topn", "topp"],
            ],
            // A net on a port of an array, and all inside the comparator.
            &[
                (
                    "tops",
                    r#"port("DUT/XC.inp"), port("DUT/XC.inn")"#,
                    &["topn", "topp"],
                ),
                ("comparator", r#"part("DUT/XC")"#, &["XC/"]),
            ],
        ),
    ];
    for (name, block, images, groups) in blocks {
        let found = measured(&block, &[]);
        assert_eq!(found.one_sided, None, "{name}");
        holds_the_cases(name, &block, images, &[], &found);
        holds_that_each_case_compiles(name, &block, &found);
        if !groups.is_empty() {
            let grouped = measured(&block, groups);
            holds_the_cases(name, &block, images, groups, &grouped);
            holds_that_each_case_compiles(name, &block, &grouped);
            assert!(grouped.cases.len() < found.cases.len(), "{name}");
        }
        if name == "dac_comparator" {
            // A net inside its comparator, by its path.
            let inside = |case: &Case| case.name() == "R XC/M1.d+XC/M10.d";
            assert!(found.cases.iter().any(inside));
        }
    }
}
