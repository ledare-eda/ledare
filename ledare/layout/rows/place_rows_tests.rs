// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use rows_placing::unplaced;

const BLOCK: &str = "//ledare/tests/stick_block_test:drawn";

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|i| i.to_string()).collect()
}

#[test]
fn every_flag_is_given_once() {
    let given = |args: &[&str]| flags(args.iter().map(|a| a.to_string()));
    let all: Vec<String> = FLAGS.iter().map(|f| format!("{f}=x")).collect();
    assert!(flags(all.clone()).is_ok());
    assert_eq!(given(&["--block=x"]), Err("--pdk is required".to_string()));
    assert_eq!(
        given(&["--rows=x"]),
        Err("--rows is no flag of place_rows".to_string())
    );
    assert_eq!(
        given(&["--block=x", "--block=y"]),
        Err("--block is given twice".to_string())
    );
    assert_eq!(
        given(&["block"]),
        Err("block: not --flag=value".to_string())
    );
}

#[test]
fn the_childrens_cells_are_given_once_each_in_order() {
    let mut args: Vec<String> = FLAGS.iter().map(|f| format!("{f}=x")).collect();
    let leaf = flags(args.clone()).expect("a leaf's flags");
    assert!(leaf.cells.is_empty());
    args.insert(2, "--cells=a.binpb".to_string());
    args.push("--cells=b.binpb".to_string());
    let parent = flags(args).expect("a parent's flags");
    assert_eq!(parent.cells, strings(&["a.binpb", "b.binpb"]));
    assert!(!parent.flags.contains_key("--cells"));
}

#[test]
fn a_subcells_callees_are_given_a_part_and_cells_each_with_its_part_alone() {
    // A subcell that calls subcells of its own is given each, its part and
    // its cells, in the order given; the block's subcells come by their
    // directory, which a subcell's part, given its callees apart, is never
    // given with; and a callee without its part, or given to no subcell, is
    // refused.
    let args: Vec<String> = FLAGS.iter().map(|f| format!("{f}=x")).collect();
    let with = |extra: &[&str]| {
        let mut all = args.clone();
        all.extend(extra.iter().map(|a| a.to_string()));
        flags(all)
    };
    let found = with(&[
        "--part=outer.binpb",
        "--callee=b/part.binpb|b/cells.binpb",
        "--callee=a/part.binpb|a/cells.binpb",
    ])
    .expect("a nesting subcell's flags");
    assert_eq!(
        found.callees,
        [
            (
                "b/part.binpb".to_string(),
                "b/cells.binpb".to_string(),
                None
            ),
            (
                "a/part.binpb".to_string(),
                "a/cells.binpb".to_string(),
                None
            ),
        ]
    );
    assert!(!found.flags.contains_key("--callee"));
    assert_eq!(
        with(&["--callee=a/part.binpb|a/cells.binpb"]),
        Err(
            "--callee without --part: a callee's part and cells are given to the subcell that \
             calls it"
                .to_string()
        )
    );
    assert_eq!(
        with(&["--part=outer.binpb", "--callee=a/part.binpb"]),
        Err(
            "--callee=a/part.binpb: give a callee's part and its cells, --callee=<part>|<cells> or \
             --callee=<part>|<cells>|<interface>"
                .to_string()
        )
    );
    let with_iface = with(&[
        "--part=outer.binpb",
        "--callee=a/part.binpb|a/cells.binpb|a/interface.binpb",
    ])
    .expect("three-part callee with interface");
    assert_eq!(
        with_iface.callees,
        [(
            "a/part.binpb".to_string(),
            "a/cells.binpb".to_string(),
            Some("a/interface.binpb".to_string()),
        )]
    );
    assert!(
        with(&["--part=outer.binpb", "--subcells=d", "--subcell-cells=c"])
            .unwrap_err()
            .starts_with("--part and --subcells:")
    );
}

#[test]
fn a_refusal_names_the_block_its_process_and_its_diagram() {
    let flags: BTreeMap<String, String> = [
        ("--block", BLOCK),
        ("--pdk", "gf180mcuD"),
        ("--diagram", "ledare/tests/stick_block_test/drawn.stk"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    assert_eq!(
        refusal(&flags, None, "why"),
        format!(
            "The layout of {BLOCK} on gf180mcuD can't be drawn from its stick diagram, \
             drawn.stk (step rows): nothing that reads the layout can be built until it \
             can.\nwhy"
        )
    );
    // A subcell's rows, by its def's name, never the diagram's file, whose
    // lines its declarations' sources aren't; and so the rows that it
    // can't place, as the drawing step says them (`DiagramError`).
    assert_eq!(
        refusal(&flags, Some("ringed"), "why"),
        format!(
            "The layout of {BLOCK} on gf180mcuD can't be drawn from its stick diagram's \
             subcell ringed (step rows): nothing that reads the layout can be built until \
             it can.\nwhy"
        )
    );
    assert_eq!(
        unplaced(Form::Diagram, BLOCK, Some("ringed"), "why\n"),
        format!(
            "{BLOCK}: the rows that its stick diagram's subcell ringed declares can't be placed:\nwhy"
        )
    );
    assert_eq!(
        unplaced(Form::Diagram, BLOCK, None, "why"),
        format!("{BLOCK}: the rows that its stick diagram declares can't be placed:\nwhy")
    );
}

#[test]
fn child_binding_flags_parse_two_part_and_four_part_and_check_count() {
    let base: Vec<String> = FLAGS.iter().map(|f| format!("{f}=x")).collect();
    let with = |extra: &[&str]| {
        let mut all = base.clone();
        all.extend(extra.iter().map(|a| a.to_string()));
        flags(all)
    };
    let parsed = with(&[
        "--cells=a.binpb",
        "--cells=b.binpb",
        "--child-binding=legacy|first|//pkg:a|pipe",
        "--child-binding=checked|second|b_iface.binpb|b_ident.binpb|//pkg:b|pipe",
    ])
    .expect("legacy and checked bindings");
    assert_eq!(parsed.child_bindings.len(), 2);
    assert_eq!(parsed.child_bindings[0].field, "first");
    assert_eq!(parsed.child_bindings[0].target_label, "//pkg:a|pipe");
    assert_eq!(parsed.child_bindings[0].interface_path, None);
    assert_eq!(parsed.child_bindings[1].target_label, "//pkg:b|pipe");
    assert_eq!(
        parsed.child_bindings[1].interface_path.as_deref(),
        Some("b_iface.binpb")
    );
    assert_eq!(
        parsed.child_bindings[1].expected_identity_path.as_deref(),
        Some("b_ident.binpb")
    );
    // Empty-field checked binding (`checked||interface|expected_identity|target_label`) parses cleanly.
    let unqual = with(&[
        "--cells=a.binpb",
        "--child-binding=checked||a_iface.binpb|a_ident.binpb|//pkg:a",
    ])
    .expect("empty-field checked binding");
    assert_eq!(unqual.child_bindings.len(), 1);
    assert_eq!(unqual.child_bindings[0].field, "");
    assert_eq!(unqual.child_bindings[0].target_label, "//pkg:a");
    assert_eq!(
        unqual.child_bindings[0].interface_path.as_deref(),
        Some("a_iface.binpb")
    );
    assert_eq!(
        unqual.child_bindings[0].expected_identity_path.as_deref(),
        Some("a_ident.binpb")
    );
    // Count mismatch with --cells is refused.
    assert!(
        with(&[
            "--cells=a.binpb",
            "--child-binding=legacy|a|//a",
            "--child-binding=legacy|b|//b"
        ])
        .is_err()
    );
    // Missing tag or empty target_label is refused.
    assert!(with(&["--cells=a.binpb", "--child-binding=a|//a"]).is_err());
    assert!(
        with(&[
            "--cells=a.binpb",
            "--child-binding=checked||a_iface.binpb|a_ident.binpb|"
        ])
        .is_err()
    );
}
