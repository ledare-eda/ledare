// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! read.rs's tests: its command line read strictly, and read.py's
//! order of refusals of its files (symmetry_readings_test.py's
//! `NamingErrorTest`): an extracted netlist that doesn't name its nets as
//! the schematic does, a fixture's text or a block's extraction, refused
//! before any other file is read, in the words that the report's program
//! refused it in, and no readings written.

use std::path::PathBuf;

use buffa::MessageField;
use extraction_rust_proto::ledare::Extraction;
use extraction_rust_proto::ledare::extraction::{OwnFill, Text};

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
    "--simulation-manifest=m",
    "--readings=o",
];

#[test]
fn its_command_line_is_read_strictly() {
    let mut words = REQUIRED.to_vec();
    words.extend([
        "--simulation-results=ordinary=r0",
        "--simulation-results=mismatch=m0",
        "--cells=l",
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
                cells: Some(path("l")),
                circuit: path("c"),
                parameters: path("p"),
                results: vec!["ordinary=r0".to_string(), "mismatch=m0".to_string()],
                ..Default::default()
            },
            manifest: path("m"),
            readings: path("o"),
        }
    );
    let refused = arguments(&argv(&REQUIRED[..8])).unwrap_err().printed();
    assert!(
        refused.starts_with("usage: read --block=BLOCK"),
        "{refused}"
    );
    assert_eq!(
        refused.lines().last(),
        Some("read: error: missing --readings")
    );
    // Without its extraction's typed result, refused.
    let refused = arguments(&argv(&[&REQUIRED[..4], &REQUIRED[5..]].concat()))
        .unwrap_err()
        .printed();
    assert_eq!(
        refused.lines().last(),
        Some("read: error: missing --extraction"),
        "{refused}"
    );
}

/// The bytes of the runfile that the environment's `variable` names.
fn runfile(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).expect("the runfile's path");
    std::fs::read(runfiles.rlocation(&path).expect("the runfile")).expect("its bytes")
}

/// A block's extraction of `dut`, of the pins `a` and `b` and no card,
/// whose nets the names check found `problem` of.
fn unnamed(problem: &str) -> Extraction {
    Extraction {
        gds_sha256: "123".to_string(),
        subcircuit: "dut".to_string(),
        ports: vec!["a".to_string(), "b".to_string()],
        naming_problem: problem.to_string(),
        own_fill: MessageField::some(OwnFill::default()),
        text: MessageField::some(Text {
            pins: vec!["a".to_string(), "b".to_string()],
            widths: vec![2],
            ends: vec![".ends".to_string()],
            tail: vec![String::new()],
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Replaces symmetry_readings_test.py's `NamingErrorTest
/// .test_a_netlist_that_isnt_named_as_the_schematic`: the extraction's
/// naming, a fixture's or a block's, is refused after the PDK's descriptor
/// is read and before the circuit, the spec or the pool, none of which
/// exists, in the words that the report's program refused it in; no
/// readings written.
#[test]
fn a_netlist_that_isnt_named_as_the_schematic() {
    let here = std::env::var_os("TEST_TMPDIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join("unnamed");
    std::fs::create_dir_all(&here).unwrap();
    let descriptor = here.join("descriptor.binpb");
    std::fs::write(&descriptor, runfile("GF180MCUD_DESCRIPTOR")).unwrap();
    let facts = here.join("facts.binpb");
    std::fs::write(&facts, runfile("GF180MCUD_FACTS")).unwrap();
    let extraction = here.join("extraction.binpb");
    std::fs::write(&extraction, unnamed("net a is missing").encode_to_vec()).unwrap();
    let unread = here.join("unread.binpb");
    let given = Given {
        files: Files {
            block: "//b:b".to_string(),
            pdk: "gf180mcuD".to_string(),
            descriptor,
            facts,
            extraction,
            circuit: unread.clone(),
            parameters: unread.clone(),
            ..Default::default()
        },
        manifest: unread,
        readings: here.join("readings.binpb"),
    };
    assert_eq!(
        read(&given).unwrap_err(),
        value_error(
            "The extracted netlist doesn't name its nets as the schematic does: net a is \
             missing"
        )
    );
    assert!(!here.join("readings.binpb").exists());
}

/// A block's extraction's naming problem of several lines is refused in
/// its lines, as the marks' reader reads them of its text.
#[test]
fn an_extractions_naming_problem_of_several_lines() {
    let here = std::env::var_os("TEST_TMPDIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join("unnamed_lines");
    std::fs::create_dir_all(&here).unwrap();
    let extraction = here.join("extraction.binpb");
    std::fs::write(
        &extraction,
        unnamed("net a is missing\nnet b is missing\n").encode_to_vec(),
    )
    .unwrap();
    let files = Files {
        extraction,
        ..Default::default()
    };
    let (problem, found, _) = calibration_files::extracted(&files).unwrap();
    assert_eq!(
        problem.as_deref(),
        Some("net a is missing\nnet b is missing")
    );
    assert_eq!(found, unnamed("net a is missing\nnet b is missing\n"));
}
