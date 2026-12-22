// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests of an interface's guarantees: `continuable`, with the terminals
//! that continue, `reaches`, `reaches_group`, `abut` and `line_at`.

use expansion_rust_proto::ledare::stick::authored_access_leaf;

use super::super::testing::{
    checked_dac_inputs, checked_dac_inputs_on, checked_dac_inputs_with_options, err_text,
};
use crate::run;
use crate::testing::program;

#[test]
fn procedural_continuable_and_terminal_continues_semantics_and_diagnostics() {
    let dac_rows = "comp = cells(\"comparator\", \"XC\")\n\
        arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
        rvss = rail(\"vss\", \"vss\")\n\
        placed = place_rows([comp, arrays, rvss], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
        xc = placed.instance(\"XC\")\n";

    // `statement(continuable(...))` is refused cleanly.
    let bad_stmt = program(&format!(
        "{dac_rows}\
         statement(continuable(\"vdd\"))\n"
    ));
    let err = err_text(&bad_stmt, &checked_dac_inputs(&bad_stmt, false));
    assert!(
        err.contains("`statement` accepts only `line_at(...)`"),
        "{err}"
    );

    // `continuable(..., along = union(...))` is refused cleanly.
    let bad_union = program(&format!(
        "{dac_rows}\
         b1 = boundary(\"b1\", layer = \"m2\", side = \"left\")\n\
         b2 = boundary(\"b2\", layer = \"m2\", side = \"right\")\n\
         s1 = segment(\"s1\", b1, b2, layer = \"m2\", direction = \"right\")\n\
         b3 = boundary(\"b3\", layer = \"m2\", side = \"left\")\n\
         b4 = boundary(\"b4\", layer = \"m2\", side = \"right\")\n\
         s2 = segment(\"s2\", b3, b4, layer = \"m2\", direction = \"right\")\n\
         return interface(\n\
             ports = [port(\"vdd\", union(s1, s2)), port(\"vss\", rvss)],\n\
             guarantees = [continuable(\"vdd\", along = union(s1, s2))],\n\
         )\n"
    ));
    let err = err_text(&bad_union, &checked_dac_inputs(&bad_union, false));
    assert!(err.contains("cannot be a `union(...)`"), "{err}");

    // Checked DAC inputs with L-shaped continuable `vdd` site `"left"` on `XC` plus
    // tap rail `rvss` extended via `terminal(..., source = "vss.rail", continues = True)`:
    // - `terminal(..., source = s_left, continues = True)` succeeds on the L site
    // - `terminal(..., source = "vss.rail", continues = True)` collects `extra_segments` on `rvss`
    // - `terminal(..., source = s_left, continues = False)` still refuses the non-rectangular L site
    let cont_l_src = program(&format!(
        "{dac_rows}\
         s_left = xc.port(\"vdd\").site(\"left\")\n\
         t_top = terminal(\"vdd_top\", source = s_left, continues = True)\n\
         north = boundary(\"north\", layer = \"m1\", side = \"top\")\n\
         ext = segment(\"ext\", t_top, north, layer = \"m1\", direction = \"up\")\n\
         t_vss = terminal(\"vss_r\", source = \"vss.rail\", continues = True)\n\
         east = boundary(\"east\", layer = \"m1\", side = \"right\")\n\
         vss_ext = segment(\"vss_ext\", t_vss, east, layer = \"m1\", direction = \"right\")\n\
         return interface(\n\
             ports = [\n\
                 port(\"vdd\", union(s_left, ext)),\n\
                 port(\"vss\", rvss),\n\
             ],\n\
             guarantees = [\n\
                 continuable(\"vdd\", along = s_left, to = \"top\"),\n\
                 continuable(\"vss\", to = \"right\"),\n\
             ],\n\
         )\n"
    ));
    let out = run(&checked_dac_inputs_with_options(&cont_l_src, true, true)).unwrap_or_else(|e| {
        panic!("terminal(..., continues = True) on L site & tap rail must succeed: {e:?}")
    });
    let graph = out.expanded.graph.as_option().expect("graph");
    assert!(
        graph.nodes.iter().any(|n| matches!(
            &n.kind,
            Some(graph_rust_proto::ledare::routing::node::Kind::Pin(p))
                if p.name == "vdd_top" && p.continues
        )),
        "expected Pin `vdd_top` with continues = true"
    );
    assert!(
        graph.nodes.iter().any(|n| matches!(
            &n.kind,
            Some(graph_rust_proto::ledare::routing::node::Kind::Pin(p))
                if p.name == "vss_r" && p.continues
        )),
        "expected Pin `vss_r` with continues = true"
    );
    let authored = out
        .expanded
        .authored_interface
        .as_option()
        .expect("authored");
    let vss_port = authored
        .ports
        .iter()
        .find(|p| p.name == "vss")
        .expect("vss");
    match &vss_port.sites[0].leaves[0].kind {
        Some(authored_access_leaf::Kind::Rail(r)) => {
            assert!(
                r.extra_segments.iter().any(|s| s == "vss_ext"),
                "expected tap rail `rvss` to collect continued extension `vss_ext`: {:?}",
                r.extra_segments
            );
        }
        other => panic!("expected Rail leaf for vss, got {other:?}"),
    }
    assert_eq!(authored.continuables.len(), 2);
    assert_eq!(authored.continuables[0].port, "vdd");
    assert_eq!(authored.continuables[0].to_edge, "top");
    assert_eq!(authored.continuables[1].port, "vss");
    assert_eq!(authored.continuables[1].to_edge, "right");

    // Ordinary landing (`continues = False`) on the non-rectangular L site now succeeds
    // and emits a Pin with `continues = false`.
    let ord_l_src = cont_l_src.replace(
        "source = s_left, continues = True",
        "source = s_left, continues = False",
    );
    let ord_out =
        run(&checked_dac_inputs_with_options(&ord_l_src, true, true)).unwrap_or_else(|e| {
            panic!("ordinary landing on nonrectangular L site must succeed: {e:?}")
        });
    let ord_graph = ord_out.expanded.graph.as_option().expect("graph");
    assert!(
        ord_graph.nodes.iter().any(|n| matches!(
            &n.kind,
            Some(graph_rust_proto::ledare::routing::node::Kind::Pin(p))
                if p.name == "vdd_top" && !p.continues
        )),
        "expected Pin `vdd_top` with continues = false"
    );

    // `continues = True` on a site WITHOUT a continuable offer (`XC.vss`) must fail!
    let no_offer_src = program(&format!(
        "{dac_rows}\
         s_vss = xc.port(\"vss\").site()\n\
         terminal(\"xc_vss_r\", source = s_vss, continues = True)\n"
    ));
    let err = err_text(
        &no_offer_src,
        &checked_dac_inputs_with_options(&no_offer_src, true, true),
    );
    assert!(
        err.contains("does not offer a `continuable` strip"),
        "{err}"
    );

    // Duplicate active `continuable` on the same site must fail!
    let dup_cont_src = cont_l_src.replace(
        "continuable(\"vdd\", along = s_left, to = \"top\"),",
        "continuable(\"vdd\", along = s_left, to = \"top\"), continuable(\"vdd\", along = ext, to = \"bottom\"),",
    );
    let err = err_text(
        &dup_cont_src,
        &checked_dac_inputs_with_options(&dup_cont_src, true, true),
    );
    assert!(err.contains("duplicate active `continuable`"), "{err}");
}

#[test]
fn procedural_reaches_reaches_group_abut_segment_alias_and_line_at_parity() {
    use lowering_rust_proto::ledare::lowering::{bound_line, line_term};

    let dac_rows = "comp = cells(\"comparator\", \"XC\")\n\
        arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
        rvss = rail(\"vss\", \"vss\")\n\
        placed = place_rows([comp, arrays, rvss], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
        xc = placed.instance(\"XC\")\n";

    // 1. `statement(abut(...))`, `statement(reaches(...))`, `statement(reaches_group(...))`,
    //    and standalone `abut(...)` with returned `interface(...)` are all refused.
    for bad_call in [
        "statement(abut(\"top\"))",
        "statement(reaches(\"vdd\", to = \"top\"))",
        "statement(reaches_group(\"sig\", to = \"top\"))",
    ] {
        let src = program(&format!("{dac_rows}{bad_call}\n"));
        let err = err_text(&src, &checked_dac_inputs(&src, false));
        assert!(
            err.contains("`statement` accepts only `line_at(...)`"),
            "{bad_call}: {err}"
        );
    }

    let standalone_abut = program(&format!(
        "{dac_rows}\
         abut(\"top\")\n\
         return interface(\n\
             ports = [port(\"vdd\", xc.port(\"vdd\").site(\"left\")), port(\"vss\", rvss)],\n\
         )\n"
    ));
    let err = err_text(
        &standalone_abut,
        &checked_dac_inputs(&standalone_abut, false),
    );
    assert!(
        err.contains("unused `abut`") && err.contains("guarantees"),
        "{err}"
    );

    // 2. Valid `reaches` (str, list, tuple `to`), `reaches_group` on grouped
    //    ports in declaration order, `line_at` `None`/`0`, and moving
    //    `line_at(landmark(...), ...)` between `statement(...)` and `guarantees`.
    let make_grouped_inputs = |src: &str| {
        let mut pkg = crate::testing::dac();
        for m in &mut pkg.modules {
            if m.name == pkg.top {
                for p in &mut m.ports {
                    if p.name == "vdd" || p.name == "vss" {
                        p.group = "supplies".into();
                    }
                }
            }
        }
        let base = crate::testing::dac_inputs_of(src, pkg);
        checked_dac_inputs_on(base, true, true)
    };

    let valid_src = program(&format!(
        "{dac_rows}\
         s_left = xc.port(\"vdd\").site(\"left\")\n\
         b1 = boundary(\"b1\", layer = \"m2\", side = \"left\")\n\
         j1 = junction(\"j1\", layer = \"m2\")\n\
         b2 = boundary(\"b2\", layer = \"m2\", side = \"right\")\n\
         seg_b = segment(\"seg_b\", b1, j1, layer = \"m2\", direction = \"right\")\n\
         seg_a = segment(\"seg_a\", j1, b2, layer = \"m2\", direction = \"right\")\n\
         return interface(\n\
             ports = [\n\
                 port(\"vdd\", union(seg_b, seg_a)),\n\
                 port(\"vss\", rvss),\n\
             ],\n\
             landmarks = {{\n\
                 \"l_arm\": midline(s_left),\n\
                 \"vdd_y\": midline(seg_b),\n\
             }},\n\
             guarantees = [\n\
                 abut(\"left\", \"right\"),\n\
                 reaches_group(\"supplies\", to = (\"left\", \"right\")),\n\
                 line_at(landmark(\"l_arm\"), x = None),\n\
                 line_at(landmark(\"vdd_y\"), y = 0),\n\
             ],\n\
         )\n"
    ));
    let out = run(&make_grouped_inputs(&valid_src))
        .unwrap_or_else(|e| panic!("valid procedural reaches/reaches_group must succeed: {e:?}"));
    let authored = out
        .expanded
        .authored_interface
        .as_option()
        .expect("authored");
    assert_eq!(authored.reaches.len(), 2);
    assert_eq!(authored.reaches[0].port, "vdd");
    assert_eq!(authored.reaches[0].to_edges, vec!["left", "right"]);
    assert_eq!(authored.reaches[1].port, "vss");
    assert_eq!(authored.reaches[1].to_edges, vec!["left", "right"]);
    // Landmark `l_arm` stays published even though its `line_at` was `x = None`.
    assert!(authored.landmarks.iter().any(|l| l.name == "l_arm"));
    // Straight-run segment alias canonicalization: `seg_b` chained with `seg_a` canonicalizes to `seg_a`!
    assert_eq!(out.expanded.bound_lines.len(), 1);
    match &out.expanded.bound_lines[0].source {
        Some(bound_line::Source::Single(term)) => match &term.kind {
            Some(line_term::Kind::Segment(seg)) => {
                assert_eq!(
                    seg, "seg_a",
                    "BoundLine for seg_b must canonicalize to deterministic min segment `seg_a`"
                );
            }
            other => panic!("expected Segment LineTerm, got {other:?}"),
        },
        other => panic!("expected Single bound_line source, got {other:?}"),
    }

    // Moving `line_at(landmark("vdd_y"), y = 0)` from `guarantees` to `statement(...)`
    // emits the exact same `BoundLine`!
    let moved_src = valid_src
        .replace("line_at(landmark(\"vdd_y\"), y = 0),\n", "")
        .replace(
            "    return interface(",
            "    statement(line_at(landmark(\"vdd_y\"), y = 0))\n    return interface(",
        );
    let out_moved = run(&make_grouped_inputs(&moved_src))
        .unwrap_or_else(|e| panic!("moved statement(line_at(landmark)) must succeed: {e:?}"));
    assert_eq!(out.expanded.bound_lines, out_moved.expanded.bound_lines);

    // 2b. `when` is reserved for declarative Stick and refused on all four procedural
    //     guarantee/position constructors; every evaluated declaration (including
    //     `line_at(..., x = None)`) must be consumed exactly once.
    for (label, call_line) in [
        ("reaches", "reaches(\"vdd\", to = \"left\", when = False)"),
        (
            "reaches_true",
            "reaches(\"vdd\", to = \"left\", when = True)",
        ),
        (
            "reaches_group",
            "reaches_group(\"supplies\", to = \"left\", when = False)",
        ),
        ("continuable", "continuable(\"vdd\", when = False)"),
        (
            "line_at",
            "line_at(landmark(\"l_arm\"), x = 0, when = False)",
        ),
    ] {
        let with_when = valid_src.replace(
            "    return interface(",
            &format!("    {call_line}\n    return interface("),
        );
        let err = err_text(&with_when, &make_grouped_inputs(&with_when));
        assert!(
            err.contains("when"),
            "{label}: expected unknown `when` keyword refusal, got: {err}"
        );
    }

    let unused_none_line_at = valid_src.replace(
        "    return interface(",
        "    line_at(landmark(\"l_arm\"), x = None)\n    return interface(",
    );
    let err = err_text(
        &unused_none_line_at,
        &make_grouped_inputs(&unused_none_line_at),
    );
    assert!(
        err.contains("unused `line_at`"),
        "standalone `line_at(..., x = None)` must fail single-use tracking: {err}"
    );

    let duplicate_none_line_at = valid_src
        .replace(
            "    return interface(",
            "    unconstrained = line_at(landmark(\"l_arm\"), x = None)\n    \
             statement(unconstrained)\n    \
             return interface(",
        )
        .replace("line_at(landmark(\"l_arm\"), x = None),", "unconstrained,");
    let err = err_text(
        &duplicate_none_line_at,
        &make_grouped_inputs(&duplicate_none_line_at),
    );
    assert!(
        err.contains("duplicate use of `line_at`"),
        "duplicate use of `line_at(..., x = None)` must fail single-use tracking: {err}"
    );

    // 3. Duplicate explicit `reaches` vs `reaches_group` fails naming BOTH declarations!
    let dup_reaches = valid_src.replace(
        "reaches_group(\"supplies\", to = (\"left\", \"right\")),",
        "reaches_group(\"supplies\", to = (\"left\", \"right\")),\n\
         reaches(\"vdd\", to = \"left\"),",
    );
    let err = err_text(&dup_reaches, &make_grouped_inputs(&dup_reaches));
    assert!(
        err.contains("reaches_group(\"supplies\")") && err.contains("reaches(\"vdd\")"),
        "{err}"
    );

    // 4. `reaches_group` on multi-site member fails naming group AND member!
    let multi_member = valid_src
        .replace(
            "port(\"vdd\", union(seg_b, seg_a)),",
            "port(\"vdd\", sites = {\"a\": seg_b, \"b\": seg_a}),",
        )
        .replace(
            "guarantees = [",
            "requires_from_parent = [connect(\"vdd\", all_sites = True)],\n        guarantees = [",
        );
    let err = err_text(&multi_member, &make_grouped_inputs(&multi_member));
    assert!(
        err.contains("reaches_group(\"supplies\")") && err.contains("\"vdd\""),
        "{err}"
    );

    // 5. `reaches_group` in private subcell is refused!
    let priv_sub = "\
def sub():
    comp = cells(\"comparator\", \"XC\")
    arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])
    rvss = rail(\"vss\", \"vss\")
    placed = place_rows([comp, arrays, rvss], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])
    xc = placed.instance(\"XC\")
    return interface(
        ports = [port(\"vdd\", xc.port(\"vdd\").site(\"left\")), port(\"vss\", rvss)],
        guarantees = [reaches_group(\"supplies\", to = \"left\")],
    )

def layout():
    sub_r = cells(\"sub_r\", subcell(sub))
    place_rows([sub_r])
";
    let plan = crate::plan(&make_grouped_inputs(priv_sub)).expect("subcell plan");
    let (_, sub_part) = plan
        .subcells
        .iter()
        .find(|(_, p)| p.name == "sub")
        .expect("planned subcell part");
    let err = err_text(
        priv_sub,
        &make_grouped_inputs(priv_sub).of_subcell(sub_part.clone()),
    );
    assert!(err.contains("private subcell"), "{err}");

    // Private subcell allows both `statement(line_at(...))` and
    // `guarantees = [line_at(landmark(...), ...)]`.
    for (label, sub_src) in [
        (
            "local statement(line_at(...))",
            priv_sub.replace(
                "    return interface(\n        ports = [port(\"vdd\", xc.port(\"vdd\").site(\"left\")), port(\"vss\", rvss)],\n        guarantees = [reaches_group(\"supplies\", to = \"left\")],\n    )",
                "    statement(line_at(midline(rvss), y = 0))\n    return interface(\n        ports = [\n            port(\"vdd\", xc.port(\"vdd\").site(\"left\")),\n            port(\"vss\", rvss),\n            port(\"topp\", xc.port(\"inp\").site()),\n            port(\"topn\", xc.port(\"inn\").site()),\n        ],\n    )",
            ),
        ),
        (
            "guaranteed line_at(landmark(...))",
            priv_sub.replace(
                "    return interface(\n        ports = [port(\"vdd\", xc.port(\"vdd\").site(\"left\")), port(\"vss\", rvss)],\n        guarantees = [reaches_group(\"supplies\", to = \"left\")],\n    )",
                "    return interface(\n        ports = [\n            port(\"vdd\", xc.port(\"vdd\").site(\"left\")),\n            port(\"vss\", rvss),\n            port(\"topp\", xc.port(\"inp\").site()),\n            port(\"topn\", xc.port(\"inn\").site()),\n        ],\n        landmarks = {\"vss_y\": midline(rvss)},\n        guarantees = [line_at(landmark(\"vss_y\"), y = 0)],\n    )",
            ),
        ),
    ] {
        let p = crate::plan(&make_grouped_inputs(&sub_src)).expect(label);
        let (_, part) = p
            .subcells
            .iter()
            .find(|(_, pt)| pt.name == "sub")
            .expect("planned subcell part");
        let run = crate::run(&make_grouped_inputs(&sub_src).of_subcell(part.clone()))
            .unwrap_or_else(|e| panic!("{label} must pass in private subcell: {e:?}"));
        assert_eq!(
            run.expanded.bound_lines.len(),
            1,
            "{label}: expected 1 BoundLine in private subcell"
        );
    }
}
