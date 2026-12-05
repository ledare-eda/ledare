// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! read_rust.rs's tests: its command line read strictly, and read.py's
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
use crate::calibration_files::Extracted;

fn argv(words: &[&str]) -> Vec<OsString> {
    words.iter().map(OsString::from).collect()
}

/// The options that the program requires.
const REQUIRED: [&str; 9] = [
    "--block=//b:b",
    "--pdk=gf180mcuD",
    "--descriptor=d",
    "--simulation=n",
    "--extracted=e",
    "--circuit=c",
    "--parameters-file=p",
    "--simulation-manifest=m",
    "--readings=o",
];

#[test]
fn its_command_line_is_read_strictly() {
    let mut words = REQUIRED.to_vec();
    words.extend([
        "--simulation-results=r0",
        "--simulation-mismatch-results=m0",
    ]);
    let path = PathBuf::from;
    assert_eq!(
        arguments(&argv(&words)).unwrap(),
        Given {
            files: Files {
                block: "//b:b".to_string(),
                pdk: "gf180mcuD".to_string(),
                descriptor: path("d"),
                simulation: path("n"),
                extracted: Extracted::Text(path("e")),
                circuit: path("c"),
                parameters: path("p"),
                results: vec![path("r0")],
                mismatch_results: vec![path("m0")],
                ..Default::default()
            },
            manifest: path("m"),
            readings: path("o"),
        }
    );
    let refused = arguments(&argv(&REQUIRED[..8])).unwrap_err().printed();
    assert!(
        refused.starts_with("usage: read_rust --block=BLOCK"),
        "{refused}"
    );
    assert_eq!(
        refused.lines().last(),
        Some("read_rust: error: missing --readings")
    );
    // A block's extraction in place of a fixture's text, and one of them.
    let mut words = REQUIRED.to_vec();
    words[4] = "--extraction=x";
    let found = arguments(&argv(&words)).unwrap();
    assert_eq!(found.files.extracted, Extracted::Extraction(path("x")));
    for (words, refusal) in [
        (
            [&REQUIRED[..], &["--extraction=x"]].concat(),
            "read_rust: error: give one of --extraction and --extracted, not both",
        ),
        (
            [&REQUIRED[..4], &REQUIRED[5..]].concat(),
            "read_rust: error: missing --extraction or --extracted",
        ),
    ] {
        let refused = arguments(&argv(&words)).unwrap_err().printed();
        assert_eq!(refused.lines().last(), Some(refusal), "{refused}");
    }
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
/// .test_a_netlist_that_isnt_named_as_the_schematic`: the extracted
/// netlist's naming, a fixture's text's or a block's extraction's, is
/// refused after the PDK's descriptor is read and before the circuit, the
/// spec or the pool, none of which exists, in the words that the report's
/// program refused it in; no readings written.
#[test]
fn a_netlist_that_isnt_named_as_the_schematic() {
    let here = std::env::var_os("TEST_TMPDIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join("unnamed");
    std::fs::create_dir_all(&here).unwrap();
    let descriptor = here.join("descriptor.binpb");
    std::fs::write(&descriptor, runfile("GF180MCUD_DESCRIPTOR")).unwrap();
    let simulation = here.join("simulation.binpb");
    std::fs::write(&simulation, runfile("GF180MCUD_SIMULATION")).unwrap();
    let text = here.join("extracted.spice");
    std::fs::write(
        &text,
        "* ledare: extracted from the GDS with sha256 123\n\
         * ledare: not named as the schematic: net a is missing\n\
         .subckt dut a b\n.ends\n",
    )
    .unwrap();
    let extraction = here.join("extraction.binpb");
    std::fs::write(&extraction, unnamed("net a is missing").encode_to_vec()).unwrap();
    let unread = here.join("unread.binpb");
    for extracted in [Extracted::Text(text), Extracted::Extraction(extraction)] {
        let given = Given {
            files: Files {
                block: "//b:b".to_string(),
                pdk: "gf180mcuD".to_string(),
                descriptor: descriptor.clone(),
                simulation: simulation.clone(),
                extracted,
                circuit: unread.clone(),
                parameters: unread.clone(),
                ..Default::default()
            },
            manifest: unread.clone(),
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
        extracted: Extracted::Extraction(extraction),
        ..Default::default()
    };
    let (text, problem, found) = calibration_files::extracted(&files).unwrap();
    assert_eq!(
        problem.as_deref(),
        Some("net a is missing\nnet b is missing")
    );
    assert_eq!(
        calibration_files::naming_error(&text).as_deref(),
        problem.as_deref()
    );
    assert_eq!(found, Some(unnamed("net a is missing\nnet b is missing\n")));
}

/// Replaces extracted_marks_test.py's
/// `test_naming_problem_keeps_all_its_lines`, of a fixture's text: every
/// line of the problem, in order, without its mark, whatever marks lie
/// between; a mark on the first line is the GDS's line's place, not the
/// problem's.
#[test]
fn a_naming_problem_keeps_all_its_lines() {
    assert_eq!(
        calibration_files::naming_error(
            "* ledare: extracted from the GDS with sha256 123\n\
             * ledare: not named as the schematic: net a is missing\n\
             * ledare: device X4 at -9820 17420\n\
             * ledare: not named as the schematic: net b is missing\n\
             .subckt cell a b\n"
        ),
        Some("net a is missing\nnet b is missing".to_string())
    );
    assert_eq!(
        calibration_files::naming_error(
            "* ledare: not named as the schematic: on the first line\r\n\
             * ledare: not named as the schematic: after a CRLF\r\n\
             * ledare: not named as the schematic: \n"
        ),
        Some("after a CRLF\n".to_string())
    );
}

/// Replaces extracted_marks_test.py's `test_unmarked_netlists`, of the
/// naming problem: none where no line after the first is marked.
#[test]
fn an_unmarked_netlist_has_no_naming_problem() {
    for spice in [
        "",
        ".subckt cell a y\nR0 a y 1k\n.ends\n",
        "* ledare: not named as the schematic: net a is missing\n.subckt cell a\n",
        "* ledare: extracted\n  * ledare: not named as the schematic: indented\n",
    ] {
        assert_eq!(calibration_files::naming_error(spice), None, "{spice:?}");
    }
}
