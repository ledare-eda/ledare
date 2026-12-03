// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! That a sweep's reader, `<name>_table`, run where nothing names its file
//! of arguments, as from `bazel-bin` directly, reads its sweep's own from
//! its runfiles (ledare/sweep/sweep_table.rs, `READER_ARGUMENTS`): its
//! block, its process, `--no-layout` and its manifest, by which it writes
//! the table and the record of an event file of nothing.

use std::path::PathBuf;
use std::process::Command;

#[test]
fn the_reader_reads_its_own_arguments() {
    let files = runfiles::Runfiles::create().expect("the test's runfiles");
    let reader = files
        .rlocation(std::env::var("READER").expect("READER is set"))
        .expect("the reader is in the runfiles");
    let directory = PathBuf::from(std::env::var("TEST_TMPDIR").expect("TEST_TMPDIR is set"));
    let events = directory.join("events.json");
    std::fs::write(&events, "").expect("the event file");
    let table = directory.join("table.txt");
    let record = directory.join("record.txtpb");
    let done = Command::new(&reader)
        .env_remove("LEDARE_SWEEP_TABLE_ARGUMENTS")
        .arg(format!("--events={}", events.display()))
        .arg(format!("--table={}", table.display()))
        .arg(format!("--record={}", record.display()))
        .output()
        .expect("the reader runs");
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let record = std::fs::read_to_string(&record).expect("the record");
    assert!(
        record.starts_with(
            "block: \"//blocks/inverter:inverter\"\npdk: \"gf180mcuD\"\nvariants {\n  name: \"base\"\n"
        ),
        "{record}"
    );
    // `--no-layout`: no column of a layout's checks.
    let table = std::fs::read_to_string(&table).expect("the table");
    assert!(
        table.starts_with("variant  signoff  volts\nbase"),
        "{table}"
    );
}
