// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! End-to-end test (step 2.5) verifying that a fixture PDK whose `PdkList`
//! leaves out catalogue hazards (`tap_distance` in Rules and
//! `routing_over_resistors` in Guidelines) omits those lines from the
//! rendered sign-off table, the `SignoffTable` protobuf data, and the
//! sign-off view HTML while keeping all listed checks and Ledare invariants.

use std::fs;
use std::process::Command;

use buffa::Message;
use runfiles::{Runfiles, rlocation};
use signoff_table::gate::consistent;
use signoff_table_rust_proto::ledare::signoff::table::SignoffTable;

fn runfile_path(env_var: &str) -> std::path::PathBuf {
    let rlocation_path =
        std::env::var(env_var).unwrap_or_else(|e| panic!("missing {env_var}: {e}"));
    let rf = Runfiles::create().expect("create runfiles");
    rlocation!(rf, &rlocation_path).expect("resolve runfile path")
}

#[test]
fn omitted_hazards_absent_from_table_data_and_view() {
    // 1. Rendered sign-off table markdown omits the left-out hazards.
    let table_bin = runfile_path("SIGNOFF_TABLE_BIN");
    let root = std::env::var("RUNFILES_DIR")
        .or_else(|_| std::env::var("TEST_SRCDIR"))
        .expect("runfiles root");
    let output = Command::new(&table_bin)
        .env("RUNFILES_DIR", &root)
        .output()
        .expect("run signoff table binary");
    assert!(
        output.status.success(),
        "signoff table failed ({}): {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let markdown = String::from_utf8(output.stdout).expect("UTF-8 markdown");
    assert!(
        !markdown.contains("Tap distance"),
        "omitted Rules hazard `tap_distance` appeared in markdown:\n{markdown}"
    );
    assert!(
        !markdown.contains("Routing over resistors"),
        "omitted Guidelines hazard `routing_over_resistors` appeared in markdown:\n{markdown}"
    );
    for expected in [
        "| DRC:",
        "| LVS:",
        "| Matching:",
        "| Symmetry:",
        "| Antenna:",
        "| Contact coverage:",
        "| Spec:",
    ] {
        assert!(
            markdown.contains(expected),
            "expected `{expected}` in markdown:\n{markdown}"
        );
    }
    assert!(
        !markdown.contains("| Aging:"),
        "unimplemented entry must not appear as a row among findings:\n{markdown}"
    );
    assert!(
        markdown
            .contains("\n<details>\n<summary>Unchecked by the PDK</summary>\n\n### sky130A\n\n")
            && markdown.contains("- **Aging**: ")
            && markdown.ends_with("\n\n</details>\n"),
        "expected closed Unchecked by the PDK details section:\n{markdown}"
    );

    // 2. Compiled SignoffTable data omits the left-out hazards, keeps
    // unimplemented entries out of `parts` and in `unimplemented`, and passes gate.
    let data_bytes = fs::read(runfile_path("SIGNOFF_DATA")).expect("read signoff data");
    let table = SignoffTable::decode_from_slice(&data_bytes).expect("decode SignoffTable");
    assert_eq!(consistent(&table), Vec::<String>::new());
    assert_eq!(table.processes.len(), 1);
    let keys: Vec<&str> = table.processes[0]
        .parts
        .iter()
        .flat_map(|part| &part.lines)
        .map(|line| line.key.as_str())
        .collect();
    assert!(
        !keys.contains(&"tap_distance"),
        "omitted `tap_distance` appeared in data keys: {keys:?}"
    );
    assert!(
        !keys.contains(&"routing_over_resistors"),
        "omitted `routing_over_resistors` appeared in data keys: {keys:?}"
    );
    assert!(
        !keys.contains(&"aging"),
        "unimplemented `aging` appeared in findings keys: {keys:?}"
    );
    let unimpl_keys: Vec<&str> = table.processes[0]
        .unimplemented
        .iter()
        .map(|entry| entry.key.as_str())
        .collect();
    assert!(
        unimpl_keys.contains(&"aging") && unimpl_keys.contains(&"butted_taps"),
        "expected unimplemented entries in ProcessTable.unimplemented: {unimpl_keys:?}"
    );
    for expected in [
        "drc",
        "lvs",
        "matching",
        "antenna",
        "contact_coverage",
        "spec",
    ] {
        assert!(
            keys.contains(&expected),
            "expected `{expected}` in data keys: {keys:?}"
        );
    }

    // 3. Sign-off view HTML omits the left-out hazards and places unimplemented
    // entries only in the closed bottom disclosure.
    let html = fs::read_to_string(runfile_path("SIGNOFF_VIEW")).expect("read signoff view HTML");
    assert!(
        !html.contains("Tap distance"),
        "omitted `Tap distance` appeared in sign-off view HTML"
    );
    assert!(
        !html.contains("Routing over resistors"),
        "omitted `Routing over resistors` appeared in sign-off view HTML"
    );
    for expected in ["DRC", "LVS", "Contact coverage"] {
        assert!(
            html.contains(expected),
            "expected `{expected}` in sign-off view HTML"
        );
    }
    let static_start = html
        .find("<div class=\"static\">")
        .expect("static fallback");
    let live_start = html
        .find("<template class=\"live\">")
        .expect("live template");
    let static_part = &html[static_start..live_start];
    let table_end = static_part.find("</table>").expect("table end");
    assert!(
        !static_part[..table_end].contains("Aging"),
        "unimplemented `Aging` appeared in sign-off view findings table"
    );
    let left_out_start = static_part
        .find("<details class=\"left-out inspector\">")
        .expect("closed left-out details");
    let left_out_part = &static_part[left_out_start..];
    assert!(
        left_out_part.contains("<h5>Unchecked by the PDK</h5>")
            && left_out_part.contains("<dt>Aging</dt>"),
        "expected Unchecked by the PDK in sign-off view bottom drawer"
    );
}
