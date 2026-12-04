// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! End-to-end test (decisions 27 and 28) verifying that a fixture PDK whose
//! name contains a hyphen (`ihp-sg13g2`) builds cleanly through `ledare_pdk`,
//! `validate_pdk_name`, `exceptions_extract`, schematic elaboration, the
//! sign-off table, `SignoffTable` protobuf data, and the sign-off view HTML,
//! and that its unimplemented check entry renders only in the closed bottom
//! section and never as a row among findings.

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
fn hyphenated_pdk_builds_through_table_data_and_view_with_folded_unimplemented() {
    // 1. Rendered sign-off table markdown names `ihp-sg13g2` and places its
    // unimplemented check only in the closed `<details>` at the bottom.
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
        markdown.contains("## ihp-sg13g2 rules:"),
        "missing hyphenated PDK heading:\n{markdown}"
    );
    assert!(
        !markdown.contains("| ESD clamps:"),
        "unimplemented check must not appear as a row among findings:\n{markdown}"
    );
    let expected_details = "\n<details>\n<summary>Unchecked by the PDK</summary>\n\n\
        ### ihp-sg13g2\n\n\
        - **ESD clamps**: Checked at chip pad-ring assembly\n\n\
        </details>\n";
    assert!(
        markdown.ends_with(expected_details),
        "expected closed details section at bottom:\n{markdown}"
    );

    // 2. Compiled SignoffTable data carries `pdk == "ihp-sg13g2"`, passes
    // `gate::consistent`, keeps `esd_clamps` out of `parts`, and records it in
    // `ProcessTable.unimplemented`.
    let data_bytes = fs::read(runfile_path("SIGNOFF_DATA")).expect("read signoff data");
    let table = SignoffTable::decode_from_slice(&data_bytes).expect("decode SignoffTable");
    assert_eq!(consistent(&table), Vec::<String>::new());
    assert_eq!(table.processes.len(), 1);
    let process = &table.processes[0];
    assert_eq!(process.pdk, "ihp-sg13g2");
    assert!(
        !process
            .parts
            .iter()
            .flat_map(|p| &p.lines)
            .any(|l| l.key == "esd_clamps"),
        "unimplemented entry must not appear in Part.lines"
    );
    assert_eq!(process.unimplemented.len(), 1);
    assert_eq!(process.unimplemented[0].key, "esd_clamps");
    assert_eq!(process.unimplemented[0].check, "ESD clamps");
    assert_eq!(
        process.unimplemented[0].reason,
        "Checked at chip pad-ring assembly"
    );

    // 3. Sign-off view HTML renders badge, probe group, and closed bottom
    // "Unchecked by the PDK" section for `ihp-sg13g2`.
    let html = fs::read_to_string(runfile_path("SIGNOFF_VIEW")).expect("read signoff view HTML");
    assert!(
        html.contains(
            "data-probe-group=\"//ledare/tests/pdk_packages_test:hyphen_pdk_block@ihp-sg13g2\""
        ),
        "missing probe group for hyphenated PDK"
    );
    assert!(
        html.contains("hyphen_pdk_block \u{b7} ihp-sg13g2"),
        "missing badge for hyphenated PDK"
    );
    let static_start = html
        .find("<div class=\"static\">")
        .expect("static fallback");
    let live_start = html
        .find("<template class=\"live\">")
        .expect("live template");
    let static_part = &html[static_start..live_start];
    let table_end = static_part.find("</table>").expect("table end");
    assert!(
        !static_part[..table_end].contains("ESD clamps"),
        "unimplemented entry must not appear in the view's findings table"
    );
    let left_out_start = static_part
        .find("<details class=\"left-out inspector\">")
        .expect("closed left-out details");
    let left_out_part = &static_part[left_out_start..];
    assert!(
        left_out_part.contains("<h5>Unchecked by the PDK</h5>"),
        "{left_out_part}"
    );
    assert!(
        left_out_part.contains("<dt>ESD clamps</dt><dd>Checked at chip pad-ring assembly</dd>"),
        "{left_out_part}"
    );
}
