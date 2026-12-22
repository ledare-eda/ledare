// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the diagram's other statements as the expansion writes them
//! (written.rs): `keep_clear`, `cuts`, groups of a placed block, and
//! `exclude_fill`.

use std::sync::Arc;

use buffa::Message;
use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::Package;
use expansion_rust_proto::ledare::stick::Expanded;
use pdk_rust_proto::ledare::Pdk as PdkDescriptor;
use stick_frontend::{
    DescriptorPool, DynamicMessage, Facts, Pdk, PdkLayers, Schema, evaluate, read, resolve,
    switches,
};

use crate::expand::fixtures::{MESSAGE, closed, expanded, expanded_with, layout, runfile, stages};

#[test]
fn a_statement_is_the_layouts_and_a_cuts_where_no_via_stands_says_nothing() {
    // A rail's contacts are strapped to it on m1, through no via, so their
    // `cuts` names none.
    let text = layout(
        "tail, ground",
        "                tail := row(\"M0\", sd = \"down\"),
                ground := rail(net(\"vss\"), contacts(tail, cuts = \"one\")),
",
    )
    .replace(
        "    ],\n)",
        "    ],\n    statements = [keep_clear(tail)],\n)",
    );
    let found = expanded(&text).unwrap();
    let said: Vec<String> = found
        .statements
        .iter()
        .map(expanded_text::statement_text)
        .collect();
    assert_eq!(said, ["cleared [tail]"]);
}

#[test]
fn a_placed_blocks_group_named_by_its_members_paths_is_written_as_named() {
    // The front end holds the paths to a group of a block that the
    // diagram places; the expansion writes them unchanged, into the graph's
    // statement of the same metal and the layout's statements, which the
    // lowering reads against the rows' records.
    let text = layout(
        "tail, ground",
        "                tail := row(\"M0\", sd = \"down\"),
                ground := rail(net(\"vss\"), contacts(tail)),
",
    );
    let members = || vec!["XC/M1".to_string(), "XC/M2".to_string()];
    // A group of a block that XC places, two levels down.
    let nested = || vec!["XC/X3/M1".to_string(), "XC/X3/M2".to_string()];
    let found = expanded_with(&text, |variant| {
        use stick_frontend::variant::{Coverage, Statement, StatementKind};
        for (kind, why, written) in [
            (
                StatementKind::SameMetal {
                    devices: members(),
                    coverage: Coverage::None,
                },
                None,
                "same_metal([part(\"XC/M1\"), part(\"XC/M2\")], coverage = \"none\")",
            ),
            (
                StatementKind::AllowUnrelatedConductors { devices: members() },
                Some("the parent's track crosses".to_string()),
                "allow_unrelated_conductors([part(\"XC/M1\"), part(\"XC/M2\")], why = \"...\")",
            ),
            (
                StatementKind::SameMetal {
                    devices: nested(),
                    coverage: Coverage::Equal,
                },
                None,
                "same_metal([part(\"XC/X3/M1\"), part(\"XC/X3/M2\")], coverage = \"equal\")",
            ),
        ] {
            variant.statements.push(Statement {
                kind,
                why,
                range: stick_frontend::Span::new(0, 0),
                text: written.to_string(),
            });
        }
    })
    .unwrap();
    let graph = found.graph.as_option().expect("a graph");
    assert_eq!(
        graph
            .same_metals
            .iter()
            .map(|m| m.members.clone())
            .collect::<Vec<_>>(),
        [members(), nested()]
    );
    use statements_rust_proto::ledare::statement::Kind;
    let stated: Vec<Vec<String>> = found
        .statements
        .iter()
        .filter_map(|s| match &s.kind {
            Some(Kind::SameMetal(m)) => Some(m.members.clone()),
            Some(Kind::AllowUnrelatedConductors(a)) => Some(a.members.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(stated, [members(), members(), nested()]);
}

/// The diagram of a row of the stages with `statements` among its layout's
/// statements, expanded.
fn stated(statements: &str) -> Result<Expanded, Vec<String>> {
    expanded(&stages("").replace(
        "    ],\n)",
        &format!("    ],\n    statements = [{statements}],\n)"),
    ))
}

#[test]
fn an_exclude_fill_names_its_rows_instances_and_its_reason() {
    let found = stated("exclude_fill(stages, why = \"the test's\")").unwrap();
    closed(&found);
    let excluded: Vec<(Vec<&str>, &str)> = found
        .fill_exclusions
        .iter()
        .map(|f| {
            (
                f.members.iter().map(String::as_str).collect(),
                f.why.as_str(),
            )
        })
        .collect();
    assert_eq!(excluded, [(vec!["X1", "X2"], "the test's")]);
}

#[test]
fn exclude_fill_of_passive_rows_and_cells_writes_their_fill_exclusions() {
    let diagram = |statement: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(stages, chain, body, cap),
                right_end(stages, chain, body, cap),
            ],
            rows = [
                stages := cells(\"X1 X2\"),
                chain := resistors(\"R1 R2\", body := rail(net(\"vss\")), tap = \"down\"),
                cap := capacitors(\"C1\", contacts = \"left\"),
            ],
        ),
    ],
    statements = [
        {statement},
    ],
)
"
        )
    };
    let excluded = |found: &Expanded| -> Vec<(Vec<String>, Vec<String>, String)> {
        found
            .fill_exclusions
            .iter()
            .map(|f| (f.members.clone(), f.rows.clone(), f.why.clone()))
            .collect()
    };

    let passives = expanded(&diagram(
        "exclude_fill(chain, cap, why = \"passive rows alone\")",
    ))
    .unwrap();
    closed(&passives);
    assert_eq!(
        excluded(&passives),
        [(
            vec![],
            vec!["chain".into(), "cap".into()],
            "passive rows alone".into()
        )]
    );

    let mixed = expanded(&diagram(
        "exclude_fill(stages, chain, cap, why = \"cells and passives together\")",
    ))
    .unwrap();
    closed(&mixed);
    assert_eq!(
        excluded(&mixed),
        [(
            vec!["X1".into(), "X2".into()],
            vec!["chain".into(), "cap".into()],
            "cells and passives together".into()
        )]
    );
}

#[test]
fn a_subcells_row_in_exclude_fill_keeps_mains_fill_exclusions() {
    // A row of cells whose `subcell` is set has an empty pattern; `exclude_fill`
    // over that row and a row of instances writes only the instances row's
    // members into `Expanded.fill_exclusions`, matching pre-existing behaviour.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(sub, stages),
                right_end(sub, stages),
            ],
            rows = [
                sub := cell(part(\"X3\")),
                stages := cells(\"X1 X2\"),
            ],
        ),
    ],
    statements = [
        exclude_fill(sub, stages, why = \"subcell and instances\"),
    ],
)
";
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let document = read(text, &schema).unwrap();
    let parameters = DynamicMessage::new_by_name(pool, MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let switches = switches(&document, &parameters, pdk);
    let mut variant = resolve(&document, &switches, &values, &facts).unwrap();
    let declarations = crate::declarations(&variant, "test.stk", text).unwrap();
    let rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .unwrap();
    // Shape `sub` as a subcell row (empty pattern, `subcell: Some(...)`) after
    // row placement so `expand` exercises `written.rs` on it directly.
    let sub = variant
        .things
        .iter_mut()
        .find(|t| t.label.as_deref() == Some("sub"))
        .unwrap();
    let stick_frontend::variant::Def::Cells(cells) = &mut sub.def else {
        panic!("expected Cells");
    };
    cells.pattern.text.clear();
    cells.pattern.left.clear();
    cells.pattern.right = None;
    cells.subcell = Some("child".into());
    let found = crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing).unwrap();
    closed(&found);
    let excluded: Vec<(Vec<&str>, &str)> = found
        .fill_exclusions
        .iter()
        .map(|f| {
            (
                f.members.iter().map(String::as_str).collect(),
                f.why.as_str(),
            )
        })
        .collect();
    assert_eq!(excluded, [(vec!["X1", "X2"], "subcell and instances")]);
}

#[test]
fn an_unexpected_row_kind_in_exclude_fill_fails_expansion() {
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(cap, ground),
                right_end(cap, ground),
            ],
            rows = [
                cap := capacitors(\"C1\", contacts = \"left\"),
                ground := rail(net(\"vss\")),
            ],
        ),
    ],
    statements = [
        exclude_fill(cap, why = \"capacitor\"),
    ],
)
";
    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let document = read(text, &schema).unwrap();
    let parameters = DynamicMessage::new_by_name(pool, MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let switches = switches(&document, &parameters, pdk);
    let mut variant = resolve(&document, &switches, &values, &facts).unwrap();
    let declarations = crate::declarations(&variant, "test.stk", text).unwrap();
    let rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .unwrap();
    // Mutate after `declarations` so the failure comes from `written.rs` in `expand`.
    let ground = variant
        .things
        .iter()
        .position(|t| t.label.as_deref() == Some("ground"))
        .unwrap();
    let stick_frontend::variant::StatementKind::ExcludeFill { rows: listed } =
        &mut variant.statements[0].kind
    else {
        panic!("expected ExcludeFill");
    };
    listed.push(stick_frontend::Id(ground as u32));
    assert_eq!(
        crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing).map_err(messages),
        Err(vec![
            "`exclude_fill` names `ground`, a `rail`: the statement takes rows of cells, \
             resistors, capacitors or capacitor units alone, a fault of Ledare's"
                .to_string()
        ])
    );
}
