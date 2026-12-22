// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests of `interface(...)`, single-use declaration tracking and
//! `statement(line_at(...))`.

use super::super::testing::{checked_dac_inputs, err_text};
use crate::run;
use crate::testing::program;

#[test]
fn single_use_declaration_tracking_and_statement_rules() {
    let dac_rows = "comp = cells(\"comparator\", \"XC\")\n\
        arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
        rvss = rail(\"vss\", \"vss\")\n\
        placed = place_rows([comp, arrays, rvss], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
        xc = placed.instance(\"XC\")\n";

    // 1. Unused `port(...)` diagnosed at construction line.
    let unused_port = program(&format!(
        "{dac_rows}\
         dangling = port(\"vdd\", xc.port(\"vdd\").site(\"left\"))\n\
         return interface(ports = [port(\"vdd\", xc.port(\"vdd\").site(\"right\")), port(\"vss\", rvss)])\n"
    ));
    let err = err_text(&unused_port, &checked_dac_inputs(&unused_port, false));
    assert!(err.contains("unused `port` declaration"), "{err}");

    // 2. Duplicate consumption of `port(...)` diagnosed at both consumer spans.
    let dup_port = program(&format!(
        "{dac_rows}\
         p1 = port(\"vdd\", xc.port(\"vdd\").site(\"left\"))\n\
         return interface(ports = [p1, p1])\n"
    ));
    let err = err_text(&dup_port, &checked_dac_inputs(&dup_port, false));
    assert!(err.contains("duplicate use of `port` declaration"), "{err}");

    // 3. Helper-returned declaration + unevaluated branch + shared line value all succeed!
    let helper_ok = "def make_port(name, src):\n\
         \x20\x20\x20\x20return port(name, src)\n\
         \n\
         def layout():\n\
         \x20\x20\x20\x20comp = cells(\"comparator\", \"XC\")\n\
         \x20\x20\x20\x20arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         \x20\x20\x20\x20rvss = rail(\"vss\", \"vss\")\n\
         \x20\x20\x20\x20placed = place_rows([comp, arrays, rvss], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         \x20\x20\x20\x20xc = placed.instance(\"XC\")\n\
         \x20\x20\x20\x20if False:\n\
         \x20\x20\x20\x20\x20\x20\x20\x20port(\"vss\", rvss)\n\
         \x20\x20\x20\x20m = midline(rvss)\n\
         \x20\x20\x20\x20statement(line_at(m, y = 0))\n\
         \x20\x20\x20\x20return interface(\n\
         \x20\x20\x20\x20\x20\x20\x20\x20ports = [\n\
         \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20make_port(\"vdd\", xc.port(\"vdd\").site(\"left\")),\n\
         \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20make_port(\"vss\", rvss),\n\
         \x20\x20\x20\x20\x20\x20\x20\x20],\n\
         \x20\x20\x20\x20\x20\x20\x20\x20landmarks = {\"vss_y\": m, \"mid_y\": midline(xc.port(\"vdd\").site(\"left\"), rvss)},\n\
         \x20\x20\x20\x20\x20\x20\x20\x20guarantees = [abut(\"left\", \"right\"), line_at(landmark(\"vss_y\"), y = 0)],\n\
         \x20\x20\x20\x20)\n";
    let out = run(&checked_dac_inputs(helper_ok, false))
        .unwrap_or_else(|e| panic!("helper_ok failed: {e:?}"));
    let authored = out
        .expanded
        .authored_interface
        .as_option()
        .expect("authored");
    assert!(authored.explicit_interface);
    assert_eq!(authored.landmarks.len(), 2);
    assert_eq!(authored.abut_edges, vec!["left", "right"]);
    assert_eq!(authored.line_positions.len(), 2);

    // 4. `statement(abut(...))` rejected at call site (`statement` accepts ONLY `line_at`).
    let bad_stmt = program(&format!(
        "{dac_rows}\
         statement(abut(\"left\"))\n\
         return interface(ports = [port(\"vss\", rvss)])\n"
    ));
    let err = err_text(&bad_stmt, &checked_dac_inputs(&bad_stmt, false));
    assert!(
        err.contains("statement") && err.contains("line_at"),
        "{err}"
    );

    // 5. Retired imperative `export(...)` and standalone `abut(...)` are rejected.
    let retired_export = program(&format!(
        "{dac_rows}\
         export(\"vss\", terminal(\"t\", source = \"vss.rail\"))\n\
         return interface(ports = [port(\"vdd\", xc.port(\"vdd\").site(\"left\")), port(\"vss\", rvss)])\n"
    ));
    let err = err_text(&retired_export, &checked_dac_inputs(&retired_export, false));
    assert!(err.contains("export"), "{err}");

    let standalone_abut = program(&format!(
        "{dac_rows}\
         abut(\"left\")\n"
    ));
    let err = err_text(
        &standalone_abut,
        &checked_dac_inputs(&standalone_abut, false),
    );
    assert!(
        err.contains("unused `abut` declaration") && err.contains("interface(guarantees = [...])"),
        "{err}"
    );
}
