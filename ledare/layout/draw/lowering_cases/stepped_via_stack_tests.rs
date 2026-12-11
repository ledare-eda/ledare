// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of a gate strap's join to a wire on m3 that another net's wire on
//! m1 crosses between the strap's row and the wire's track, which the
//! expansion makes a construction of the catalogue's `stepped_via_stack`
//! (stick/expansion/stepped.rs; proposals/lowering_construction_choices.md,
//! "Step 5, family 5a"), each diagram placed on real rows, expanded,
//! lowered through production `draw_lowering`, finished and checked by the
//! repository's DRC on each PDK. Held between by `above`, the strap's
//! escape would cross the other net's m1, so the lowering lifts the lower
//! via above it and steps on m2 over it to the upper via on the track;
//! written between alone, the lowering may stand the m1 track elsewhere, as
//! the written order holds two tracks only on a metal where both have wires,
//! and takes whichever alternative its objective ranks first. One strap
//! alone, and a `mirror_x` of two, each the other's image. Without the other
//! net's wire, the join keeps its stacked via and opens no site.

use std::ffi::OsStr;

use expansion_cases::reaching::{self, diagram};
use expansion_cases::{LoweredFixture, PDKS, PlacedFixture};
use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing::correspondence::Transform;
use lowering_rust_proto::ledare::lowering::Choices;

/// A device of a block: its name, its gate's net and its length in nm.
type Device = (&'static str, &'static str, i64);

/// `text` placed on `pdk` of `devices`, `pairs` of them declared symmetric.
fn place(
    tag: &str,
    pdk: &str,
    text: &str,
    devices: &[Device],
    pairs: &[(&str, &str)],
) -> PlacedFixture {
    let block = reaching::block(pdk, devices, &[], pairs);
    reaching::placed(tag, pdk, text, &block)
}

/// `placed` expanded, lowered and finished, or a panic with what refused it,
/// tagged by `label`: the alternative that the lowering chose of each site,
/// by the site's name, the expansion, and the finished drawing.
fn drawn(label: &str, placed: PlacedFixture) -> (Vec<(String, String)>, Expanded, LoweredFixture) {
    let expanded =
        reaching::expanded(&placed).unwrap_or_else(|said| panic!("{label}: refused: {said}"));
    let mut lowered = reaching::lowered(placed, expanded.clone())
        .unwrap_or_else(|e| panic!("{label}: refused: {}", e.refusal.failure.said()));
    let chosen = lowered
        .drawing
        .choices
        .last()
        .map(|bytes| {
            let choices = <Choices as buffa::Message>::decode_from_slice(bytes)
                .expect("the lowering's choices");
            choices
                .sites
                .iter()
                .map(|s| (s.site.clone(), s.alternative.clone()))
                .collect()
        })
        .unwrap_or_default();
    finished(label, &mut lowered);
    (chosen, expanded, lowered)
}

/// `lowered` finished as the drawing step finishes it, which finds no
/// open or short. The fixtures' block has ports that these diagrams pin
/// nowhere, which `finish` refuses alone.
fn finished(label: &str, lowered: &mut LoweredFixture) {
    let name = format!(
        "{}.stk",
        label.replace(|c: char| !c.is_ascii_alphanumeric(), "_")
    );
    let said = draw_lowering::Said {
        block: "fixture",
        name: &name,
        path: OsStr::new(&name),
        script: false,
    };
    draw_lowering::applied::said(
        &mut lowered.drawing,
        &lowered.inputs,
        &lowered.expanded,
        &said,
    )
    .unwrap_or_else(|r| panic!("{label}: said: {}", r.failure.said()));
    let (checked, failure) = draw_finishing::checked(&mut lowered.drawing, &mut lowered.inputs);
    if let Some(failure) = failure {
        panic!("{label}: finish failed: {}", failure.said());
    }
    if let Some(refusal) = &checked.refusal {
        let words = refusal.to_lowercase();
        assert!(
            !words.contains("short") && !words.contains("open"),
            "{label}: finish found the routing's nets apart or joined: {refusal}"
        );
    }
}

/// The mandatory DRC violations of the cell that `lowered` drew, as the
/// repository's decks find them.
fn violations(lowered: &LoweredFixture, name: &str) -> i64 {
    let tech = &lowered.inputs.tech;
    let library = cell_rust_proto::ledare::Library {
        cells: vec![draw_finishing::cell_message(name, &lowered.drawing.cell)],
        top: name.into(),
        pdk: tech.pdk().name.clone(),
        ..Default::default()
    };
    let report = drc_cases::mandatory(drc_cases::violations(
        tech,
        &library,
        name,
        &drc_cases::program(),
        &drc_cases::outputs(&tech.pdk().name),
    ));
    report.violations
}

/// The sites of `expanded`'s graph, each by its name and family.
fn sites(expanded: &Expanded) -> Vec<(String, String)> {
    expanded
        .graph
        .as_option()
        .map(|g| {
            g.sites
                .iter()
                .map(|s| (s.name.clone(), s.family.clone()))
                .collect()
        })
        .unwrap_or_default()
}

/// The layers of the shapes of "g" that `lowered` drew of `owner`.
fn layers_of(lowered: &LoweredFixture, owner: &str) -> Vec<String> {
    let mut found: Vec<String> = lowered
        .drawn
        .shapes
        .iter()
        .filter(|o| o.owner == owner)
        .filter_map(|o| o.shape.as_option().map(|s| s.layer.clone()))
        .collect();
    found.sort();
    found.dedup();
    found
}

/// The columns: "g"'s to the top edge, its pin, and "h"'s, its pin too.
const COLUMNS: &str = "                c := column(\"g\", to = \"top\", pin = True),\n                \
                       hc := column(\"h\", to = \"top\", pin = True),\n";

/// The tracks: "h"'s wire on m1 from edge to edge, where
/// `crossed`, between the upper row and "g"'s wire on m3, which takes the
/// upper row's gate strap.
fn tracks(crossed: bool) -> String {
    let h = if crossed {
        "                h := track(wire(\"h\", hc, layer = \"m1\", to = [\"left\", \
         \"right\"], pin = \"right\")),\n"
    } else {
        ""
    };
    format!("{h}                t := track(wire(\"g\", c, gate(upper, \"g\"), layer = \"m3\")),\n")
}

/// The statement that holds "h"'s track above "g"'s.
const ABOVE: &str = "        above(h, t),\n";

#[test]
fn a_strap_whose_escape_another_nets_m1_crosses_steps_over_it_on_m2() {
    // MH0 in the lower row gives the block its net "h".
    let devices: Vec<Device> = vec![
        ("MSA", "bias", 500),
        ("MG1", "g", 500),
        ("MSB", "bias", 500),
        ("MH0", "h", 500),
    ];
    for pdk in PDKS {
        // Written between, the m1 track free to stand below the m3 one, as
        // the written order of two tracks holds only on a metal where both
        // have wires: a site, whichever alternative the lowering takes.
        let label = format!("{pdk} stepped written");
        let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        let text = diagram("MSA MG1", "MSB MH0", COLUMNS, &tracks(true), "", "");
        let placed = place(&tag, pdk, &text, &devices, &[]);
        let (chosen, expanded, lowered) = drawn(&label, placed);
        assert_eq!(sites(&expanded).len(), 1, "{label}: {:?}", sites(&expanded));
        assert_eq!(chosen.len(), 1, "{label}: {chosen:?}");
        assert_eq!(violations(&lowered, &tag), 0, "{label}: DRC");
        // Crossed, `above` holding "h"'s m1 between the row and "g"'s
        // track: the stacked via's escape would cross it, so the lowering
        // lifts the lower via above it and steps over it on m2.
        let label = format!("{pdk} stepped crossed");
        let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        let text = diagram("MSA MG1", "MSB MH0", COLUMNS, &tracks(true), "", ABOVE);
        let placed = place(&tag, pdk, &text, &devices, &[]);
        let (chosen, expanded, lowered) = drawn(&label, placed);
        let found = sites(&expanded);
        let [(site, family)] = found.as_slice() else {
            panic!("{label}: one site: {found:?}")
        };
        assert_eq!(family, constructions::STEPPED_VIA_STACK, "{label}");
        assert!(site.starts_with("t.g/upper.g.gate."), "{label}: {site}");
        assert_eq!(
            chosen,
            [(site.clone(), "lifted_down".to_string())],
            "{label}"
        );
        let step = format!("{site}.lifted_down.step");
        assert_eq!(layers_of(&lowered, &step), ["m2"], "{label}");
        assert_eq!(violations(&lowered, &tag), 0, "{label}: DRC");
        // Clear: the join keeps its stacked via, no site.
        let label = format!("{pdk} stepped clear");
        let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        let text = diagram(
            "MSA MG1",
            "MSB MH0",
            &COLUMNS[..COLUMNS.find("                hc").expect("hc")],
            &tracks(false),
            "",
            "",
        );
        let placed = place(&tag, pdk, &text, &devices, &[]);
        let expanded =
            reaching::expanded(&placed).unwrap_or_else(|said| panic!("{label}: refused: {said}"));
        assert!(
            sites(&expanded).is_empty(),
            "{label}: {:?}",
            sites(&expanded)
        );
    }
}

#[test]
fn a_mirror_x_of_two_crossed_straps_steps_each_as_the_others_image() {
    // Two halves of the upper row, each a strap of "g" crossed by "h"'s m1
    // between the row and "g"'s m3 track, the halves each other's images
    // about "g"'s column on the axis; "h"'s columns each other's images.
    let devices: Vec<Device> = vec![
        ("MG1", "g", 500),
        ("MSA", "bias", 500),
        ("MSB", "bias", 500),
        ("MG2", "g", 500),
        ("MSC", "bias", 500),
        ("MH0", "h", 500),
    ];
    let pairs = [("MG1", "MG2"), ("MSA", "MSB")];
    let columns = "                hl := column(\"h\", to = \"top\", pin = True),\n                \
                   c := column(\"g\", to = \"top\", pin = True),\n                \
                   hr := column(\"h\", to = \"top\"),\n";
    let tracks = "                h := track(wire(\"h\", hl, hr, layer = \"m1\")),\n                \
                  t := track(wire(\"g\", gate(left(upper), \"g\"), c, \
                  gate(right(upper), \"g\"), layer = \"m3\")),\n";
    let symmetry = "                mirror_x(columns = {c: c, hl: hr}),\n";
    for pdk in PDKS {
        let label = format!("{pdk} stepped mirror_x");
        let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        let text = diagram(
            "MG1 MSA | MSB MG2",
            "MSC MH0",
            columns,
            tracks,
            symmetry,
            ABOVE,
        );
        let placed = place(&tag, pdk, &text, &devices, &pairs);
        let (chosen, expanded, lowered) = drawn(&label, placed);
        let graph = expanded.graph.as_option().expect("a graph");
        assert_eq!(graph.sites.len(), 2, "{label}: {:?}", sites(&expanded));
        for site in &graph.sites {
            assert_eq!(site.family, constructions::STEPPED_VIA_STACK, "{label}");
            assert_eq!(site.images.len(), 1, "{label}: {}", site.name);
        }
        assert_eq!(chosen.len(), 2, "{label}: {chosen:?}");
        let family = constructions::family(constructions::STEPPED_VIA_STACK).expect("the family");
        let image =
            constructions::mapped(family, Transform::MIRROR_X, &chosen[0].1).expect("an image");
        assert_eq!(image.to, chosen[1].1, "{label}: {chosen:?}");
        assert_eq!(violations(&lowered, &tag), 0, "{label}: DRC");
    }
}

#[test]
fn single_join_wire_resistance_critical_gate_and_bottom_metal_order_hold() {
    let devices: Vec<Device> = vec![
        ("MSA", "bias", 500),
        ("MG1", "g", 500),
        ("MSB", "bias", 500),
        ("MH0", "h", 500),
    ];
    for pdk in PDKS {
        // 1. Round-1 P1: a wire with one stepped-eligible gate join and NO
        // column, boundary or second stop has no track run span; it must keep
        // its stacked via (no zero-length synthetic run) and draw cleanly.
        let label = format!("{pdk} stepped single join");
        let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        let single_tracks = "                h := track(wire(\"h\", hc, layer = \"m1\", to = \
                             [\"left\", \"right\"], pin = \"right\")),\n                \
                             t := track(wire(\"g\", gate(upper, \"g\"), layer = \"m3\")),\n";
        let single_cols = "                hc := column(\"h\", to = \"top\", pin = True),\n";
        let text = diagram("MSA MG1", "MSB MH0", single_cols, single_tracks, "", "");
        let placed = place(&tag, pdk, &text, &devices, &[]);
        let (_, expanded, lowered) = drawn(&label, placed);
        assert!(
            sites(&expanded).is_empty(),
            "{label}: single-join wire must not open a stepped site: {:?}",
            sites(&expanded)
        );
        assert_eq!(violations(&lowered, &tag), 0, "{label}: DRC");

        // 2. Round-1 P2: an explicit m1-only authored order naming the stepped
        // wire (`left_of(hc, t, layers = ["m1"])`) must emit an m1 order on
        // `low_via` rather than silently dropping it, and draw cleanly.
        let label = format!("{pdk} stepped m1 order");
        let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        let cols_left_hc = "                hc := column(\"h\", to = \"top\", pin = True),\n\
                            \x20               c := column(\"g\", to = \"top\", pin = True),\n";
        let stmts = "        above(h, t),\n        left_of(hc, t, layers = [\"m1\"]),\n";
        let text = diagram("MSA MG1", "MSB MH0", cols_left_hc, &tracks(true), "", stmts);
        let placed = place(&tag, pdk, &text, &devices, &[]);
        let (chosen, expanded, lowered) = drawn(&label, placed);
        let found = sites(&expanded);
        let [(site, _)] = found.as_slice() else {
            panic!("{label}: one site: {found:?}");
        };
        let low_slot = constructions::slot_name(site, "low_via");
        let graph = expanded.graph.as_option().expect("a graph");
        assert!(
            graph.orders.iter().any(|o| {
                o.layers.iter().any(|l| l == "m1") && o.items.iter().any(|i| i == &low_slot)
            }),
            "{label}: expected m1 order naming {low_slot} in {:?}",
            graph.orders
        );
        assert_eq!(
            chosen,
            [(site.clone(), "lifted_down".to_string())],
            "{label}"
        );
        assert_eq!(violations(&lowered, &tag), 0, "{label}: DRC");

        // 3. Round-1 P2: a resistance-critical gate net must NOT open a
        // stepped site even when crossed on m1.
        let label = format!("{pdk} stepped critical gate");
        let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        let text = diagram("MSA MG1", "MSB MH0", COLUMNS, &tracks(true), "", "");
        let block = reaching::block(pdk, &devices, &["MG1"], &[]);
        let placed = reaching::placed(&tag, pdk, &text, &block);
        let expanded =
            reaching::expanded(&placed).unwrap_or_else(|said| panic!("{label}: refused: {said}"));
        assert!(
            sites(&expanded).is_empty(),
            "{label}: resistance-critical gate must not open a site: {:?}",
            sites(&expanded)
        );
    }
}
