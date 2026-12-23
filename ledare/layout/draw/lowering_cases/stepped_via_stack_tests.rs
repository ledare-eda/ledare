// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of a gate strap's join to a wire on m3 that another net's wire on
//! m1 crosses between the strap's row and the wire's track, which the
//! expansion makes a construction of the catalogue's `stepped_via_stack`
//! (stick/expansion/stepped.rs; proposals/done/lowering_construction_choices.md,
//! "Step 5, family 5a"), each diagram placed on real rows, expanded,
//! lowered through production `draw_lowering`, finished and checked by the
//! repository's DRC on each PDK. Held between by `top_to_bottom`, the strap's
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
    finished(label, &mut lowered, &expanded);
    (chosen, expanded, lowered)
}

/// `lowered` finished as the drawing step finishes it, and its shapes
/// checked for opens and shorts directly. The fixtures' block has ports that
/// these diagrams pin nowhere, which `finish` refuses alone, and `finish`
/// runs its own `connectivity` step only once no earlier step has refused.
fn finished(label: &str, lowered: &mut LoweredFixture, expanded: &Expanded) {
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
    joined(label, lowered, expanded);
}

/// That the shapes of `lowered`'s cell short no two nets, that of each net
/// that the routing drew, its routed metal stands in one piece, and that
/// each site of `expanded`'s has metal of its own that touches metal of its
/// net that the rows drew, so that the piece joins the row's metal at each
/// site. The fixtures leave other pieces of their nets open, which a check
/// of the whole cell would report.
fn joined(label: &str, lowered: &LoweredFixture, expanded: &Expanded) {
    let tech = &lowered.inputs.tech;
    let rect = |s: &cell_rust_proto::ledare::Shape| {
        let r = s.rect.as_option().expect("a rect");
        geometry::Rect::new(r.x0, r.y0, r.x1, r.y1)
    };
    let cell: Vec<spacing::Shape<'_>> = lowered
        .drawing
        .cell
        .shapes
        .iter()
        .map(|s| spacing::Shape {
            layer: &s.layer,
            rect: rect(s),
            net: &s.net,
        })
        .collect();
    let shorts: Vec<String> = connectivity::check(&cell, tech, &[])
        .unwrap_or_else(|e| panic!("{label}: connectivity check: {e}"))
        .into_iter()
        .filter(|p| p.kind == "short")
        .map(|p| p.message)
        .collect();
    assert_eq!(shorts, Vec::<String>::new(), "{label}: shorts");
    let routed: Vec<(&str, &str, geometry::Rect)> = lowered
        .drawn
        .shapes
        .iter()
        .filter_map(|o| o.shape.as_option())
        .filter(|s| !s.net.is_empty() && tech.is_conductor(&s.layer))
        .map(|s| (s.net.as_str(), s.layer.as_str(), rect(s)))
        .collect();
    let nets: std::collections::BTreeSet<&str> = routed.iter().map(|(n, _, _)| *n).collect();
    for net in nets {
        let of_net = |cut: bool| -> Vec<spacing::Shape<'_>> {
            cell.iter()
                .filter(|s| s.net == net && tech.is_cut(s.layer) == cut)
                .filter(|s| cut || tech.is_conductor(s.layer))
                .copied()
                .collect()
        };
        let (conductors, cuts) = (of_net(false), of_net(true));
        let parts = connectivity::components(&conductors, &cuts, tech)
            .unwrap_or_else(|e| panic!("{label}: components of {net}: {e}"));
        let is_routed = |c: &spacing::Shape<'_>| {
            routed
                .iter()
                .any(|(n, l, r)| *n == net && *l == c.layer && *r == c.rect)
        };
        let routed_roots: std::collections::BTreeSet<usize> = (0..conductors.len())
            .filter(|&i| is_routed(&conductors[i]))
            .map(|i| parts.root(i))
            .collect();
        assert_eq!(
            routed_roots.len(),
            1,
            "{label}: {net}'s routed metal in {} pieces",
            routed_roots.len()
        );
    }
    let is_routed = |c: &spacing::Shape<'_>| {
        routed
            .iter()
            .any(|(n, l, r)| *n == c.net && *l == c.layer && *r == c.rect)
    };
    for (site, _) in sites(expanded) {
        let own: Vec<&cell_rust_proto::ledare::Shape> = lowered
            .drawn
            .shapes
            .iter()
            .filter(|o| o.owner.starts_with(&format!("{site}.")))
            .filter_map(|o| o.shape.as_option())
            .filter(|s| !s.net.is_empty() && tech.is_conductor(&s.layer))
            .collect();
        assert!(!own.is_empty(), "{label}: no metal of {site}'s");
        assert!(
            own.iter().any(|s| {
                let at = rect(s);
                cell.iter().any(|c| {
                    c.net == s.net && c.layer == s.layer && !is_routed(c) && c.rect.touches(&at)
                })
            }),
            "{label}: {site}'s metal touches none of the rows' metal"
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

/// The columns: "g"'s to the top edge, and "h"'s too.
const COLUMNS: &str = "                c := column(net(\"g\"), to = \"top\"),\n                \
                       hc := column(net(\"h\"), to = \"top\"),\n";

/// Exported ports when both "g" (`c`) and "h" (`w_h`) are present.
const G_AND_H_PORTS: &str = "            expose(port(\"g\"), c),\n            \
                             expose(port(\"h\"), edge_part(w_h, \"right\")),\n";

/// Exported port when only "h" (`w_h`) needs an export.
const H_PORT: &str = "            expose(port(\"h\"), edge_part(w_h, \"right\")),\n";

/// The tracks: "h"'s wire on m1 from edge to edge, where
/// `crossed`, between the upper row and "g"'s wire on m3, which takes the
/// upper row's gate strap.
fn tracks(crossed: bool) -> String {
    let h = if crossed {
        "                h := track(w_h := wire(net(\"h\"), hc, layer = \"m1\", to = [\"left\", \
         \"right\"])),\n"
    } else {
        ""
    };
    format!(
        "{h}                t := track(wire(net(\"g\"), in_order(c, gate(upper)), layer = \"m3\")),\n"
    )
}

/// The statement that holds "h"'s track above "g"'s.
const ABOVE: &str = "        top_to_bottom(h, t),\n";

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
        let text = reaching::diagram_with_interface(
            "MSA MG1",
            "MSB MH0",
            COLUMNS,
            &tracks(true),
            "",
            "",
            G_AND_H_PORTS,
        );
        let placed = place(&tag, pdk, &text, &devices, &[]);
        let (chosen, expanded, lowered) = drawn(&label, placed);
        assert_eq!(sites(&expanded).len(), 1, "{label}: {:?}", sites(&expanded));
        assert_eq!(chosen.len(), 1, "{label}: {chosen:?}");
        assert_eq!(violations(&lowered, &tag), 0, "{label}: DRC");
        // Crossed, `top_to_bottom` holding "h"'s m1 between the row and "g"'s
        // track: the stacked via's escape would cross it, so the lowering
        // lifts the lower via above it and steps over it on m2.
        let label = format!("{pdk} stepped crossed");
        let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        let text = reaching::diagram_with_interface(
            "MSA MG1",
            "MSB MH0",
            COLUMNS,
            &tracks(true),
            "",
            ABOVE,
            G_AND_H_PORTS,
        );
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
    let columns = "                hl := column(net(\"h\"), to = \"top\"),\n                \
                   c := column(net(\"g\"), to = \"top\"),\n                \
                   hr := column(net(\"h\"), to = \"top\"),\n";
    let tracks = "                h := track(wire(net(\"h\"), hl, hr, layer = \"m1\")),\n                \
                  t := track(wire(net(\"g\"), in_order(gate(left(upper)), c, \
                  gate(right(upper))), layer = \"m3\")),\n";
    let symmetry = "                mirror_x(columns = {c: c, hl: hr}),\n";
    let ports = "            expose(port(\"g\"), c),\n            \
                 expose(port(\"h\"), pins = {\"l\": hl, \"r\": hr}),\n";
    for pdk in PDKS {
        let label = format!("{pdk} stepped mirror_x");
        let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        let text = reaching::diagram_with_interface(
            "MG1 MSA | MSB MG2",
            "MSC MH0",
            columns,
            tracks,
            symmetry,
            ABOVE,
            ports,
        )
        .replace(
            "        ],\n    ),\n)",
            "        ],\n        requires_from_parent = [\n            connect(port(\"h\"), all_pins = True),\n        ],\n    ),\n)",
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
        let single_tracks = "                h := track(w_h := wire(net(\"h\"), hc, layer = \"m1\", to = \
                             [\"left\", \"right\"])),\n                \
                             t := track(wire(net(\"g\"), gate(upper), layer = \"m3\")),\n";
        let single_cols = "                hc := column(net(\"h\"), to = \"top\"),\n";
        let text = reaching::diagram_with_interface(
            "MSA MG1",
            "MSB MH0",
            single_cols,
            single_tracks,
            "",
            "",
            H_PORT,
        );
        let placed = place(&tag, pdk, &text, &devices, &[]);
        let (_, expanded, lowered) = drawn(&label, placed);
        assert!(
            sites(&expanded).is_empty(),
            "{label}: single-join wire must not open a stepped site: {:?}",
            sites(&expanded)
        );
        assert_eq!(violations(&lowered, &tag), 0, "{label}: DRC");

        // 1b. Round-2 P2: a wire with one stepped-eligible gate join and a
        // symmetry-paired `free_end` already has a second run stop, so its sites
        // must open and lower cleanly under `mirror_x`.
        let label = format!("{pdk} stepped single join with end");
        let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        let end_devices: Vec<Device> = vec![
            ("MG1", "gl", 500),
            ("MSA", "bias", 500),
            ("MSB", "bias", 500),
            ("MG2", "gr", 500),
            ("MSC", "bias", 500),
            ("MH0", "h", 500),
        ];
        let end_pairs = [("MG1", "MG2"), ("MSA", "MSB")];
        let end_tracks = "                h := track(w_h := wire(net(\"h\"), layer = \"m1\", to = [\"left\", \
                          \"right\"])),\n                \
                          t := track(\n                    \
                          wire(net(\"gl\"), gate(left(upper)), free_end(\"right\"), layer = \"m3\"),\n                    \
                          wire(net(\"gr\"), gate(right(upper)), free_end(\"left\"), layer = \"m3\"),\n                \
                          ),\n";
        let end_sym = "                mirror_x(nets = {net(\"gl\"): net(\"gr\")}),\n";
        let text = reaching::diagram_with_interface(
            "MG1 MSA | MSB MG2",
            "MSC MH0",
            "",
            end_tracks,
            end_sym,
            ABOVE,
            H_PORT,
        );
        let placed = place(&tag, pdk, &text, &end_devices, &end_pairs);
        let (chosen, expanded, lowered) = drawn(&label, placed);
        assert_eq!(sites(&expanded).len(), 2, "{label}: {:?}", sites(&expanded));
        assert_eq!(chosen.len(), 2, "{label}: {chosen:?}");
        assert!(
            chosen.iter().all(|(_, alt)| alt == "lifted_down"),
            "{label}: {chosen:?}"
        );
        assert_eq!(violations(&lowered, &tag), 0, "{label}: DRC");

        // 2a. Round-1 P2: an unlayered horizontal order (`left_to_right(hc, t)`) and
        // an explicit m1-only order (`left_to_right(hc, t, layers = ["m1"])`) must
        // each emit an m1 order on `low_via` rather than silently dropping it,
        // and draw cleanly.
        let cols_left_hc = "                hc := column(net(\"h\"), to = \"top\"),\n\
                            \x20               c := column(net(\"g\"), to = \"top\"),\n";
        for (kind, extra) in [
            ("unlayered left_to_right", "        left_to_right(hc, t),\n"),
            (
                "explicit m1 left_to_right",
                "        left_to_right(hc, t, layers = [\"m1\"]),\n",
            ),
        ] {
            let label = format!("{pdk} stepped {kind}");
            let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
            let stmts = format!("        top_to_bottom(h, t),\n{extra}");
            let text = reaching::diagram_with_interface(
                "MSA MG1",
                "MSB MH0",
                cols_left_hc,
                &tracks(true),
                "",
                &stmts,
                G_AND_H_PORTS,
            );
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
        }
        // 2b. Explicit m1-only vertical order (`top_to_bottom(h, t, layers = ["m1"])`)
        // names `low_via` on m1 rather than dropping the order.
        {
            let label = format!("{pdk} stepped explicit m1 above");
            let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
            let text = reaching::diagram_with_interface(
                "MSA MG1",
                "MSB MH0",
                cols_left_hc,
                &tracks(true),
                "",
                "        top_to_bottom(h, t, layers = [\"m1\"]),\n",
                G_AND_H_PORTS,
            );
            let placed = place(&tag, pdk, &text, &devices, &[]);
            let expanded = reaching::expanded(&placed)
                .unwrap_or_else(|said| panic!("{label}: refused: {said}"));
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
        }

        // 2c. An explicit m2 order (`left_to_right(hc, t, layers = ["m2"])`) names
        // `low_via` on m2 too, the stack's middle metal, where the lower via
        // has a pad as the upper one does.
        {
            let label = format!("{pdk} stepped explicit m2 left_to_right");
            let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
            let stmts =
                "        top_to_bottom(h, t),\n        left_to_right(hc, t, layers = [\"m2\"]),\n";
            let text = reaching::diagram_with_interface(
                "MSA MG1",
                "MSB MH0",
                cols_left_hc,
                &tracks(true),
                "",
                stmts,
                G_AND_H_PORTS,
            );
            let placed = place(&tag, pdk, &text, &devices, &[]);
            let expanded = reaching::expanded(&placed)
                .unwrap_or_else(|said| panic!("{label}: refused: {said}"));
            let found = sites(&expanded);
            let [(site, _)] = found.as_slice() else {
                panic!("{label}: one site: {found:?}");
            };
            let graph = expanded.graph.as_option().expect("a graph");
            for slot in ["low_via", "high_via"] {
                let name = constructions::slot_name(site, slot);
                assert!(
                    graph.orders.iter().any(|o| {
                        o.layers.iter().any(|l| l == "m2") && o.items.iter().any(|i| i == &name)
                    }),
                    "{label}: expected m2 order naming {name} in {:?}",
                    graph.orders
                );
            }
        }

        // 3. Round-1 P2: a resistance-critical gate net must NOT open a
        // stepped site even when `h` is written between `upper` and `t`
        // (`stack_crowded == true`), and draws cleanly when `top_to_bottom(t, h)` keeps
        // the crossing clear of its plain stacked escape.
        let label = format!("{pdk} stepped critical gate");
        let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        let col_g = "                c := column(net(\"g\"), to = \"top\"),\n";
        let crit_tracks = "                h := track(w_h := wire(net(\"h\"), layer = \"m1\", to = [\"left\", \
                           \"right\"])),\n                \
                           t := track(wire(net(\"g\"), in_order(c, gate(upper)), layer = \"m3\")),\n";
        let text = reaching::diagram_with_interface(
            "MSA MG1",
            "MSB MH0",
            col_g,
            crit_tracks,
            "",
            "        top_to_bottom(t, h),\n",
            G_AND_H_PORTS,
        );
        let block = reaching::block(pdk, &devices, &["MG1"], &[]);
        let placed = reaching::placed(&tag, pdk, &text, &block);
        let (_, expanded, lowered) = drawn(&label, placed);
        assert!(
            sites(&expanded).is_empty(),
            "{label}: resistance-critical gate must not open a site: {:?}",
            sites(&expanded)
        );
        assert_eq!(violations(&lowered, &tag), 0, "{label}: DRC");
    }
}

#[test]
fn a_source_drain_contact_and_m1_only_crossing_step_over_on_m2() {
    for pdk in PDKS {
        // Round-2 P1: a non-matched, non-critical source/drain contact sets
        // `own_vias: true` on its native access. `lifted_down` must exclude
        // `v_high` from its access envelope so lowering selects `lifted_down`
        // and passes DRC. Use `sd = "down"` on `upper` so its drains escape
        // downward across `h` to `t`.
        let label = format!("{pdk} stepped sd contact");
        let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        let sd_devices: Vec<Device> = vec![
            ("MSA", "bias", 500),
            ("MG1", "g", 500),
            ("MSB", "bias", 500),
            ("MH0", "h", 500),
        ];
        let block = reaching::block(pdk, &sd_devices, &[], &[]);
        let col_tail = "                c := column(net(\"tail\"), to = \"top\"),\n";
        let sd_tracks = "                h := track(w_h := wire(net(\"h\"), layer = \"m1\", to = [\"left\", \
                         \"right\"])),\n                \
                         t := track(wire(net(\"tail\"), in_order(c, contacts(upper)), \
                         layer = \"m3\")),\n";
        let sd_text = reaching::diagram_with_interface(
            "MSA MG1", "MSB MH0", col_tail, sd_tracks, "", ABOVE, H_PORT,
        )
        .replacen("sd = \"up\"", "sd = \"down\"", 1);
        let placed = reaching::placed(&tag, pdk, &sd_text, &block);
        let (chosen, expanded, lowered) = drawn(&label, placed);
        let found = sites(&expanded);
        assert!(!found.is_empty(), "{label}: expected stepped sd sites");
        for (site, family) in &found {
            assert_eq!(family, constructions::STEPPED_VIA_STACK, "{label}");
            assert!(site.starts_with("t.tail/upper.tail.sd."), "{label}: {site}");
        }
        let graph = expanded.graph.as_option().expect("a graph");
        for site_msg in &graph.sites {
            let lifted_env = &site_msg
                .alternatives
                .iter()
                .find(|a| a.name == "lifted_down")
                .expect("lifted_down")
                .accesses[0]
                .envelope;
            assert_eq!(
                lifted_env,
                &[constructions::item_name(
                    &site_msg.name,
                    "lifted_down",
                    "v_low"
                )],
                "{label}: lifted_down must omit v_high from access envelope"
            );
        }
        assert!(
            chosen.iter().all(|(_, alt)| alt == "lifted_down"),
            "{label}: {chosen:?}"
        );
        assert_eq!(violations(&lowered, &tag), 0, "{label}: DRC");

        // Round-2 P2: an edge-to-edge m1 wire with NO column landing shares no
        // plain metal with an m3 wire whose m1 contact opened a stepped stack.
        // Unlayered `top_to_bottom(h, t)` must preserve the track order against
        // `high_via` while leaving `low_via` free to lift over `h`.
        let label = format!("{pdk} stepped m1 only above");
        let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        let devices: Vec<Device> = vec![
            ("MSA", "bias", 500),
            ("MG1", "g", 500),
            ("MSB", "bias", 500),
            ("MH0", "h", 500),
        ];
        let col_g = "                c := column(net(\"g\"), to = \"top\"),\n";
        let m1_only_tracks = "                h := track(w_h := wire(net(\"h\"), layer = \"m1\", to = \
                              [\"left\", \"right\"])),\n                \
                              t := track(wire(net(\"g\"), in_order(c, gate(upper)), layer = \"m3\")),\n";
        let text = reaching::diagram_with_interface(
            "MSA MG1",
            "MSB MH0",
            col_g,
            m1_only_tracks,
            "",
            ABOVE,
            G_AND_H_PORTS,
        );
        let placed = place(&tag, pdk, &text, &devices, &[]);
        let (chosen, expanded, lowered) = drawn(&label, placed);
        let found = sites(&expanded);
        let [(site, _)] = found.as_slice() else {
            panic!("{label}: one site: {found:?}");
        };
        let high_slot = constructions::slot_name(site, "high_via");
        let low_slot = constructions::slot_name(site, "low_via");
        let graph = expanded.graph.as_option().expect("a graph");
        assert!(
            graph.orders.iter().any(|o| {
                o.label == "top_to_bottom(h, t)"
                    && o.layers.is_empty()
                    && o.items.len() == 2
                    && o.items[1] == high_slot
            }),
            "{label}: expected unlayered top_to_bottom(h, t) naming {high_slot} in {:?}",
            graph.orders
        );
        assert!(
            !graph
                .orders
                .iter()
                .any(|o| o.label == "top_to_bottom(h, t)" && o.items.iter().any(|i| i == &low_slot)),
            "{label}: unlayered top_to_bottom(h, t) must leave {low_slot} free to lift"
        );
        assert_eq!(
            chosen,
            [(site.clone(), "lifted_down".to_string())],
            "{label}"
        );
        let y_of = |prefix: &str, layer: &str| -> (i64, i64) {
            lowered
                .drawn
                .shapes
                .iter()
                .filter(|o| o.owner.starts_with(prefix))
                .filter_map(|o| o.shape.as_option())
                .filter(|s| s.layer == layer)
                .filter_map(|s| s.rect.as_option())
                .map(|r| (r.y0, r.y1))
                .next()
                .unwrap_or_else(|| panic!("{label}: missing {prefix} on {layer}"))
        };
        let (h_y0, _) = y_of("w_h/", "m1");
        let (_, t_y1) = y_of("t.g/", "m3");
        assert!(
            h_y0 > t_y1,
            "{label}: expected h (y0={h_y0}) strictly above t (y1={t_y1})"
        );
        assert_eq!(violations(&lowered, &tag), 0, "{label}: DRC");
    }
}

#[test]
fn two_stacks_that_step_across_one_wire_draw_alike_from_one_list_and_from_its_parts() {
    // "h"'s m1 wire from edge to edge, with no column, between "k"'s track,
    // which takes the lower row's gate strap from below it, and "g"'s, which
    // takes the upper row's from above it: each strap's stack steps across
    // it. The list holds the wire between the two tracks by their upper vias
    // and orders the tracks no further, as its steps do. Its two parts, kept
    // apart by a `when` that holds, draw the same.
    let devices: Vec<Device> = vec![
        ("MSA", "bias", 500),
        ("MG1", "g", 500),
        ("MK1", "k", 500),
        ("MH0", "h", 500),
    ];
    let columns = "                ck := column(net(\"k\"), to = \"top\"),\n                \
                   c := column(net(\"g\"), to = \"top\"),\n";
    let tracks = "                tk := track(wire(net(\"k\"), in_order(ck, gate(lower)), layer = \"m3\")),\n\
                  \x20               h := track(w_h := wire(net(\"h\"), layer = \"m1\", to = \
                  [\"left\", \"right\"])),\n                \
                  tg := track(wire(net(\"g\"), in_order(c, gate(upper)), layer = \"m3\")),\n";
    let ports = "            expose(port(\"g\"), c),\n            expose(port(\"k\"), ck),\n\
                 \x20           expose(port(\"h\"), edge_part(w_h, \"right\")),\n";
    for pdk in PDKS {
        let cell = |kind: &str, statements: &str, stated: &[&str]| {
            let label = format!("{pdk} stepped both ways {kind}");
            let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
            let text = reaching::diagram_with_interface(
                "MSA MG1", "MK1 MH0", columns, tracks, "", statements, ports,
            );
            let text = if statements.contains("when") {
                text.replacen(
                    "layout(",
                    &format!("here = pdk() == \"{pdk}\"\n\nlayout("),
                    1,
                )
            } else {
                text
            };
            let placed = place(&tag, pdk, &text, &devices, &[]);
            let (chosen, expanded, lowered) = drawn(&label, placed);
            assert_eq!(sites(&expanded).len(), 2, "{label}: {:?}", sites(&expanded));
            assert_eq!(chosen.len(), 2, "{label}: {chosen:?}");
            let graph = expanded.graph.as_option().expect("a graph");
            let mut labels: Vec<&str> = graph
                .orders
                .iter()
                .filter(|o| !o.own)
                .map(|o| o.label.as_str())
                .collect();
            labels.dedup();
            assert_eq!(labels, stated, "{label}");
            assert_eq!(violations(&lowered, &tag), 0, "{label}: DRC");
            (
                chosen,
                draw_finishing::cell_message("cell", &lowered.drawing.cell),
            )
        };
        let one = cell(
            "one list",
            "        top_to_bottom(tk, h, tg),\n",
            &[
                "top_to_bottom(tk, h) in top_to_bottom(tk, h, tg)",
                "top_to_bottom(h, tg) in top_to_bottom(tk, h, tg)",
            ],
        );
        let parts = cell(
            "its parts",
            "        top_to_bottom(tk, h),\n        top_to_bottom(h, tg, when = here),\n",
            &["top_to_bottom(tk, h)", "top_to_bottom(h, tg, when = here)"],
        );
        assert!(one == parts, "{pdk}: one list draws another cell");
    }
}
