// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! read_rust.rs's tests: its command line read strictly, and read.py's
//! order of refusals of its files (symmetry_readings_test.py's
//! `NamingErrorTest`): an extracted netlist that doesn't name its nets as
//! the schematic does refused before any other file is read, in the words
//! that the report's program refused it in, and no readings written.

use std::path::PathBuf;

use super::*;

fn argv(words: &[&str]) -> Vec<OsString> {
    words.iter().map(OsString::from).collect()
}

/// The options that the program requires.
const REQUIRED: [&str; 8] = [
    "--block=//b:b",
    "--pdk=gf180mcuD",
    "--descriptor=d",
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
                extracted: path("e"),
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
    let refused = arguments(&argv(&REQUIRED[..7])).unwrap_err().printed();
    assert!(
        refused.starts_with("usage: read_rust --block=BLOCK"),
        "{refused}"
    );
    assert_eq!(
        refused.lines().last(),
        Some("read_rust: error: missing --readings")
    );
}

/// The bytes of the runfile that the environment's `variable` names.
fn runfile(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).expect("the runfile's path");
    std::fs::read(runfiles.rlocation(&path).expect("the runfile")).expect("its bytes")
}

/// Replaces symmetry_readings_test.py's `NamingErrorTest
/// .test_a_netlist_that_isnt_named_as_the_schematic`: the extracted
/// netlist's naming is refused after the PDK's descriptor is read and
/// before the circuit, the spec or the pool, none of which exists, in the
/// words that the report's program refused it in; no readings written.
#[test]
fn a_netlist_that_isnt_named_as_the_schematic() {
    let here = std::env::var_os("TEST_TMPDIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join("unnamed");
    std::fs::create_dir_all(&here).unwrap();
    let descriptor = here.join("descriptor.binpb");
    std::fs::write(&descriptor, runfile("GF180MCUD_DESCRIPTOR")).unwrap();
    let extracted = here.join("extracted.spice");
    std::fs::write(
        &extracted,
        "* ledare: extracted from the GDS with sha256 123\n\
         * ledare: not named as the schematic: net a is missing\n\
         .subckt dut a b\n.ends\n",
    )
    .unwrap();
    let unread = here.join("unread.binpb");
    let given = Given {
        files: Files {
            block: "//b:b".to_string(),
            pdk: "gf180mcuD".to_string(),
            descriptor,
            extracted,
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
            "The extracted netlist doesn't name its nets as the schematic does: net a is missing"
        )
    );
    assert!(!here.join("readings.binpb").exists());
}
