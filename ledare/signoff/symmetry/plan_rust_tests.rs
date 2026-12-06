// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! plan_rust.rs's tests: its command line read strictly, `--input-paths`
//! refused, and plan.py's
//! order of refusals of its files: an extracted netlist that doesn't name
//! its nets as the schematic does, before the calibration; and, at the
//! last stage, a calibration that isn't done. A block's extraction plans
//! what the SPICE text that the extraction writes of it planned.

use std::path::{Path, PathBuf};

use buffa::{EnumValue, Message, MessageField};
use circuit_rust_proto::ledare::match_group::Electrical;
use circuit_rust_proto::ledare::{
    Device, Intent, MatchGroup, Module, Netlist, Package, PdkCapacitor, Port, device, intent,
    module, port,
};
use extraction_rust_proto::ledare::Extraction;
use extraction_rust_proto::ledare::extraction::{
    Card, Device as ExtractedDevice, OwnFill, Text, card,
};

use super::*;

fn argv(words: &[&str]) -> Vec<OsString> {
    words.iter().map(OsString::from).collect()
}

/// The options that the program requires.
const REQUIRED: [&str; 9] = [
    "--block=//b:b",
    "--pdk=gf180mcuD",
    "--descriptor=d",
    "--facts=n",
    "--extraction=e",
    "--circuit=c",
    "--parameters-file=p",
    "--simulation-plan-out=o",
    "--simulation-simulations-out=r",
];

/// The last line of the refusal of `words`, why it was refused.
fn why(words: &[&str]) -> String {
    let refused = arguments(&argv(words)).unwrap_err().printed();
    assert!(
        refused.starts_with("usage: plan_rust --block=BLOCK"),
        "{refused}"
    );
    refused.lines().last().unwrap().to_string()
}

#[test]
fn its_command_line_is_read_strictly() {
    let mut words = REQUIRED.to_vec();
    words.extend([
        "--spec-file=s",
        "--requirements-file=q",
        "--estimate=x",
        "--estimate=y",
        "--taken-estimates=t",
        "--stress-coefficients=z",
        "--simulation-previous=v",
        "--simulation-compiled=k0",
        "--simulation-simulations=s0",
        "--simulation-results=ordinary=r0",
        "--simulation-results=ordinary=r1",
        "--simulation-results=mismatch=m0",
        "--simulation-stage=1",
        "--simulation-stages=4",
        "--simulation-final",
    ]);
    let path = PathBuf::from;
    assert_eq!(
        arguments(&argv(&words)).unwrap(),
        Given {
            files: Files {
                block: "//b:b".to_string(),
                pdk: "gf180mcuD".to_string(),
                descriptor: path("d"),
                facts: path("n"),
                extraction: path("e"),
                circuit: path("c"),
                parameters: path("p"),
                spec: Some(path("s")),
                requirements: Some(path("q")),
                estimates: vec![path("x"), path("y")],
                taken: vec![path("t")],
                stress: vec![path("z")],
                compiled: vec![path("k0")],
                simulations: vec![path("s0")],
                results: vec![
                    "ordinary=r0".to_string(),
                    "ordinary=r1".to_string(),
                    "mismatch=m0".to_string(),
                ],
            },
            plan: path("o"),
            simulations: path("r"),
            previous: Some(path("v")),
            stage: 1,
            stages: 4,
            last: true,
        }
    );
    // Three stages unless the pool allows another number.
    assert_eq!(arguments(&argv(&REQUIRED)).unwrap().stages, MAX_STAGES);
    // `--input-paths`, which simulation.bzl's `_pool` gave every planner
    // until step 8 of proposals/done/measurement_api.md, is refused as any other
    // option that it doesn't take.
    assert_eq!(
        why(&[&REQUIRED[..], &["--input-paths"]].concat()),
        "plan_rust: error: unexpected option \"--input-paths\""
    );
    assert_eq!(why(&REQUIRED[1..]), "plan_rust: error: missing --block");
    assert_eq!(
        why(&[&REQUIRED[..], &["--spec-file=s"]].concat()),
        "plan_rust: error: --spec-file and --requirements-file go together"
    );
    assert_eq!(
        why(&[&REQUIRED[..], &["--simulation-stages=three"]].concat()),
        "plan_rust: error: --simulation-stages=\"three\" isn't a number of stages"
    );
    assert_eq!(
        why(&[&REQUIRED[..], &["--pdk=sky130A"]].concat()),
        "plan_rust: error: --pdk given twice"
    );
    // plan.py's generator, which the program builds nothing of.
    assert_eq!(
        why(&[&REQUIRED[..], &["--generator=m:f"]].concat()),
        "plan_rust: error: unexpected option \"--generator\""
    );
}

/// The bytes of the runfile that the environment's `variable` names.
fn runfile(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).expect("the runfile's path");
    std::fs::read(runfiles.rlocation(&path).expect("the runfile")).expect("its bytes")
}

/// A directory of the test's own, `name`.
fn directory(name: &str) -> PathBuf {
    let found = std::env::var_os("TEST_TMPDIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join(name);
    std::fs::create_dir_all(&found).unwrap();
    found
}

/// A MIM capacitor of gf180mcuD, `name`, of `multiplier` units, from `a` to
/// `b`.
fn mim(name: &str, a: &str, b: &str, multiplier: i32) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
            a: a.to_string(),
            b: b.to_string(),
            cell: "cap_mim_2f0fF".to_string(),
            device_class: "mim".to_string(),
            width_nm: 5000,
            length_nm: 5000,
            multiplier,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// calibration_test.py's array of gf180mcuD's MIM capacitors, matched for
/// their coupling, whose units the pool samples at once; and its extracted
/// netlist.
fn array() -> (Package, String) {
    let port = |name: &str| Port {
        name: name.to_string(),
        direction: EnumValue::from(port::Direction::INOUT),
        role: EnumValue::from(port::Role::SIGNAL),
        ..Default::default()
    };
    let found = Package {
        top: "array".to_string(),
        modules: vec![Module {
            name: "array".to_string(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![port("top"), port("b1"), port("b2")],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: ["b1", "b2", "top"].map(String::from).to_vec(),
                devices: vec![mim("C1", "top", "b1", 1), mim("C2", "top", "b2", 2)],
                intents: vec![Intent {
                    kind: Some(intent::Kind::Match(Box::new(MatchGroup {
                        members: vec!["C1".to_string(), "C2".to_string()],
                        electrical: vec![EnumValue::from(Electrical::EQUAL_COUPLING_PER_UNIT)],
                        ..Default::default()
                    }))),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let spice = ".subckt array top b1 b2\nXC10 top b1 cap_mim_2f0fF\n\
                 XC20 top b2 cap_mim_2f0fF\nXC21 top b2 cap_mim_2f0fF\n.ends\n";
    (found, spice.to_string())
}

/// The extraction's typed result of `spice`, an extracted netlist on
/// gf180mcuD, by the extraction's own reading (extraction_testing.rs).
fn typed(spice: &str) -> Extraction {
    let descriptor =
        pdk_rust_proto::ledare::Pdk::decode_from_slice(&runfile("GF180MCUD_DESCRIPTOR")).unwrap();
    let simulation = simulation_rust_proto::ledare::Simulation::decode_from_slice(&runfile(
        "GF180MCUD_SIMULATION",
    ))
    .unwrap();
    let vocabulary =
        magic_netlist::vocabulary(Some((&descriptor, &simulation.mosfet_parameters[..]))).unwrap();
    extraction_testing::extraction(spice, &vocabulary, None).unwrap()
}

/// The planning of the array in `here`, its extracted netlist `spice`, at
/// the stage `last` or not.
fn planned(here: &Path, spice: &str, last: bool) -> Given {
    given_of(here, &typed(spice), last)
}

/// The planning of the array in `here`, of its extraction's typed result
/// `message`, at the stage `last` or not.
fn given_of(here: &Path, message: &Extraction, last: bool) -> Given {
    let (array, _) = array();
    let file = |name: &str, bytes: &[u8]| {
        let path = here.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    };
    Given {
        files: Files {
            block: "//tests:array".to_string(),
            pdk: "gf180mcuD".to_string(),
            descriptor: file("descriptor.binpb", &runfile("GF180MCUD_DESCRIPTOR")),
            facts: file("facts.binpb", &runfile("GF180MCUD_FACTS")),
            extraction: file("extraction.binpb", &message.encode_to_vec()),
            circuit: file("circuit.binpb", &array.encode_to_vec()),
            parameters: file("parameters.binpb", b""),
            ..Default::default()
        },
        plan: here.join("plan.binpb"),
        simulations: here.join("simulations.binpb"),
        previous: None,
        stage: 0,
        stages: MAX_STAGES,
        last,
    }
}

/// plan.py's order: an extracted netlist that doesn't name its nets as the
/// schematic does is refused, in the extraction's words, before anything
/// is planned or written; of one that does, the first stage plans the
/// capacitors' unit's samples, and, as the last, refuses them.
#[test]
fn a_netlist_not_named_is_refused_and_the_last_stage_is_done() {
    let (_, spice) = array();
    let here = directory("unnamed");
    // The extraction's marks follow its first line.
    let unnamed = format!(
        "* ledare: extracted from the GDS with sha256 123\n\
         * ledare: not named as the schematic: net top is missing\n{spice}"
    );
    assert_eq!(
        plan(&planned(&here, &unnamed, false)).unwrap_err(),
        value_error("net top is missing")
    );
    assert!(!here.join("plan.binpb").exists());
    let here = directory("first");
    plan(&planned(&here, &spice, false)).unwrap();
    let found =
        Preparation::decode_from_slice(&std::fs::read(here.join("plan.binpb")).unwrap()).unwrap();
    assert_eq!(found.invocations.len(), 1);
    assert_eq!(found.invocations[0].sessions.len(), 100);
    // Four sessions of 32 seeds, each a request.
    assert_eq!(std::fs::read_dir(here.join("requests")).unwrap().count(), 4);
    let here = directory("last");
    assert_eq!(
        plan(&planned(&here, &spice, true)).unwrap_err(),
        value_error("symmetry calibration exceeded its allocated stages")
    );
    assert!(!here.join("plan.binpb").exists());
}

/// The extraction of the array whose text `array` gives, as the extraction
/// writes it, of no mark but the GDS's hash and its own fill.
fn array_extraction() -> Extraction {
    let device = |name: &str, b: &str| Card {
        name: name.to_string(),
        element: Some(card::Element::Device(Box::new(ExtractedDevice {
            cell: "cap_mim_2f0fF".to_string(),
            nets: vec!["top".to_string(), b.to_string()],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let pins = || vec!["top".to_string(), "b1".to_string(), "b2".to_string()];
    Extraction {
        gds_sha256: "123".to_string(),
        subcircuit: "array".to_string(),
        ports: pins(),
        cards: vec![
            device("XC10", "b1"),
            device("XC20", "b2"),
            device("XC21", "b2"),
        ],
        own_fill: MessageField::some(OwnFill::default()),
        text: MessageField::some(Text {
            pins: pins(),
            widths: vec![3],
            ends: vec![".ends".to_string()],
            tail: vec![String::new()],
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// A block's extraction plans what the extraction's typed result of its
/// text plans (extraction_testing.rs), the plan and every request the same
/// bytes, as the pool's identity binds the text's bytes and the readings
/// record its cards: the message that the tests' netlists of text stand
/// for.
#[test]
fn a_blocks_extraction_plans_what_its_text_planned() {
    let (_, spice) = array();
    let marked = format!(
        "* ledare: extracted from the GDS with sha256 123\n\
         * ledare: own fill 0 squares, 0 stated exclusions\n{spice}"
    );
    let message = array_extraction();
    assert_eq!(extraction_cards::text(&message).unwrap(), marked);
    assert_eq!(typed(&marked), message);
    let of_text = directory("of_text");
    plan(&planned(&of_text, &marked, false)).unwrap();
    let of_message = directory("of_message");
    plan(&planned_of(&of_message, &message)).unwrap();
    let read = |here: &Path, name: &str| std::fs::read(here.join(name)).unwrap();
    assert_eq!(
        read(&of_message, "plan.binpb"),
        read(&of_text, "plan.binpb")
    );
    let requests = |here: &Path| {
        let mut found: Vec<(std::ffi::OsString, Vec<u8>)> =
            std::fs::read_dir(here.join("requests"))
                .unwrap()
                .map(|entry| {
                    let entry = entry.unwrap();
                    (entry.file_name(), std::fs::read(entry.path()).unwrap())
                })
                .collect();
        found.sort();
        found
    };
    assert_eq!(requests(&of_message), requests(&of_text));
    assert_eq!(requests(&of_text).len(), 4);
}

/// The planning of the array of its block's extraction, `message`, in
/// `here`, at its first stage.
fn planned_of(here: &Path, message: &Extraction) -> Given {
    given_of(here, message, false)
}

/// The review of 3.3's case: the array's MIMs as comment lines of their
/// words, which the text writes as the MIMs' lines, so that the text and the
/// pool's identity are those of the MIMs, are refused before anything is
/// planned, as the readings would record a netlist of no MIM.
#[test]
fn an_extractions_cards_that_its_text_doesnt_mean_are_refused() {
    let mut message = array_extraction();
    for (found, line) in message.cards.iter_mut().zip([
        "XC10 top b1 cap_mim_2f0fF",
        "XC20 top b2 cap_mim_2f0fF",
        "XC21 top b2 cap_mim_2f0fF",
    ]) {
        *found = Card {
            element: Some(card::Element::Comment(line.to_string())),
            ..Default::default()
        };
    }
    assert_eq!(
        extraction_cards::text(&message).unwrap(),
        extraction_cards::text(&array_extraction()).unwrap()
    );
    let here = directory("commented");
    assert_eq!(
        plan(&planned_of(&here, &message)).unwrap_err(),
        value_error(
            "array: its extraction's cards aren't the cards that the grammar parses of its text"
        )
    );
    assert!(!here.join("plan.binpb").exists());
}

/// The review of 3.3's case: an extraction whose ports and `.subckt` pins
/// name a pin that the schematic hasn't is refused before anything is
/// planned.
#[test]
fn an_extraction_of_other_pins_than_its_schematics_is_refused() {
    let mut message = array_extraction();
    let frame = message.text.as_option_mut().expect("its frame");
    for pin in frame.pins.iter_mut() {
        if pin == "b2" {
            *pin = "ghost_review_probe".to_string();
        }
    }
    for pin in message.ports.iter_mut() {
        if pin == "b2" {
            *pin = "ghost_review_probe".to_string();
        }
    }
    let here = directory("ghost");
    assert_eq!(
        plan(&planned_of(&here, &message)).unwrap_err(),
        value_error(
            "array: its extraction's ports top b1 ghost_review_probe aren't its ports top b1 b2"
        )
    );
    assert!(!here.join("plan.binpb").exists());
}
