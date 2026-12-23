// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests of the exports of a port's access expressions: rails and their
//! continuations, `run(piece)`, and `union(...)`, whose operands may not overlap.

use expansion_rust_proto::ledare::stick::authored_access_leaf;

use super::super::testing::{checked_dac_inputs, checked_dac_inputs_with_options, err_text};
use crate::run;
use crate::testing::program;

#[test]
fn rail_export_avoids_colliding_segment_name() {
    // Naming an unrelated M3 segment `vdd.rail.pin` must not hijack `expose(port("vdd"), vdd_rail)`:
    // the physical export must allocate a fresh M1 rail-pin route point node on `vdd.rail`.
    let src = "def layout():\n\
        \x20\x20\x20\x20vdd_rail = rail(\"vdd\", net(\"vdd\"))\n\
        \x20\x20\x20\x20pmos_row = row(\"pmos\", \"M3\", sd = \"up\")\n\
        \x20\x20\x20\x20place_rows([vdd_rail, pmos_row])\n\
        \x20\x20\x20\x20b_top = boundary(\"b_top\", layer = \"m3\", side = \"top\")\n\
        \x20\x20\x20\x20b_bot = boundary(\"b_bot\", layer = \"m3\", side = \"bottom\")\n\
        \x20\x20\x20\x20segment(\"vdd.rail.pin\", b_bot, b_top, layer = \"m3\", direction = \"up\")\n\
        \x20\x20\x20\x20return interface(\n\
        \x20\x20\x20\x20\x20\x20\x20\x20exports = [\n\
        \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20expose(port(\"vdd\"), vdd_rail),\n\
        \x20\x20\x20\x20\x20\x20\x20\x20],\n\
        \x20\x20\x20\x20)\n";
    let expanded = run(&crate::testing::inputs(src))
        .unwrap_or_else(|e| panic!("rail export with colliding segment name must succeed: {e:?}"));
    let graph = expanded.expanded.graph.as_option().expect("graph");
    let vdd_exp = graph
        .exports
        .iter()
        .find(|e| e.net == "vdd")
        .expect("vdd export");
    assert_ne!(
        vdd_exp.segment, "vdd.rail.pin",
        "rail export must not reuse the unrelated M3 segment named `vdd.rail.pin`"
    );
    let pin_node = graph.nodes.iter().find_map(|n| match &n.kind {
        Some(graph_rust_proto::ledare::routing::node::Kind::Pin(p))
            if p.name == vdd_exp.segment =>
        {
            Some(p)
        }
        _ => None,
    });
    let pin_node = pin_node.expect("exported rail pin must be a Pin node in graph.nodes");
    assert_eq!(pin_node.source, "vdd.rail");
}

#[test]
fn rail_export_includes_continuation_segments_in_export_parts() {
    let src = "def layout():\n\
        \x20\x20\x20\x20vdd_rail = rail(\"vdd\", net(\"vdd\"))\n\
        \x20\x20\x20\x20pmos_row = row(\"pmos\", \"M3\", sd = \"up\")\n\
        \x20\x20\x20\x20place_rows([vdd_rail, pmos_row])\n\
        \x20\x20\x20\x20vdd_via = via(\"vdd_via\", bottom = \"m1\", top = \"m3\")\n\
        \x20\x20\x20\x20segment(\"vdd_ext_l\", route_point(\"vdd_el\", source = \"vdd.rail\"), vdd_via, layer = \"m1\", direction = \"left\", continues = True)\n\
        \x20\x20\x20\x20segment(\"vdd_to_l\", vdd_via, boundary(\"vdd_bl\", layer = \"m1\", side = \"left\"), layer = \"m1\", direction = \"left\", continues = True)\n\
        \x20\x20\x20\x20segment(\"vdd_to_r\", route_point(\"vdd_er\", source = \"vdd.rail\"), boundary(\"vdd_br\", layer = \"m1\", side = \"right\"), layer = \"m1\", direction = \"right\", continues = True)\n\
        \x20\x20\x20\x20return interface(exports = [expose(port(\"vdd\"), vdd_rail)])\n";
    let out = run(&crate::testing::inputs(src))
        .unwrap_or_else(|e| panic!("rail export with extensions must succeed: {e:?}"));
    let graph = out.expanded.graph.as_option().expect("graph");
    let vdd_exports: Vec<_> = graph.exports.iter().filter(|e| e.net == "vdd").collect();
    assert_eq!(vdd_exports.len(), 1, "must emit one combined rail export");
    let mut members = vec![vdd_exports[0].segment.as_str()];
    members.extend(vdd_exports[0].parts.iter().map(String::as_str));
    for expected in ["vdd_ext_l", "vdd_to_l", "vdd_to_r"] {
        assert!(
            members.contains(&expected),
            "combined rail export must include continuation `{expected}`: {members:?}"
        );
    }
    assert!(
        members.iter().any(|m| {
            graph.nodes.iter().any(|n| {
                matches!(
                    &n.kind,
                    Some(graph_rust_proto::ledare::routing::node::Kind::Pin(p))
                        if p.name == *m && p.source == "vdd.rail"
                )
            })
        }),
        "combined rail export must include a Pin node for vdd.rail: {members:?}"
    );
}

#[test]
fn duplicate_and_overlapping_union_operands_are_rejected() {
    let make_src = |extra_decl: &str, iface_body: &str| {
        format!(
            "def layout():\n\
             \x20\x20\x20\x20vdd_rail = rail(\"vdd\", net(\"vdd\"))\n\
             \x20\x20\x20\x20pmos_row = row(\"pmos\", \"M3\", sd = \"up\")\n\
             \x20\x20\x20\x20place_rows([vdd_rail, pmos_row])\n\
             \x20\x20\x20\x20j_bot = boundary(\"j_bot\", layer = \"m3\", side = \"bottom\")\n\
             \x20\x20\x20\x20j_mid = junction(\"j_mid\", layer = \"m3\")\n\
             \x20\x20\x20\x20j_top = boundary(\"j_top\", layer = \"m3\", side = \"top\")\n\
             \x20\x20\x20\x20y_mid = segment(\"y_mid\", j_bot, j_mid, layer = \"m3\", direction = \"up\")\n\
             \x20\x20\x20\x20y_top = segment(\"y_top\", j_mid, j_top, layer = \"m3\", direction = \"up\")\n\
             \x20\x20\x20\x20vdd_ext = segment(\"vdd_ext\", route_point(\"vdd_el\", source = \"vdd.rail\"), boundary(\"vdd_bl\", layer = \"m1\", side = \"left\"), layer = \"m1\", direction = \"left\", continues = True)\n\
             {extra_decl}\
             \x20\x20\x20\x20return interface({iface_body})\n"
        )
    };

    // Disjoint segments in union succeed with 2 exports.
    let ok = make_src("", "exports = [expose(port(\"vdd\"), union(y_mid, y_top))]");
    let out = run(&crate::testing::inputs(&ok))
        .unwrap_or_else(|e| panic!("disjoint union must succeed: {e:?}"));
    let graph = out.expanded.graph.as_option().expect("graph");
    assert_eq!(graph.exports.len(), 2);

    // Repeated segment, run+member, member+run, rail+extension, rail+route point, and overlapping sites fail.
    for (label, extra_decl, iface_body) in [
        (
            "repeated segment",
            "",
            "exports = [expose(port(\"vdd\"), union(y_mid, y_top, y_mid))]",
        ),
        (
            "run then member",
            "",
            "exports = [expose(port(\"vdd\"), union(run(y_top), y_mid))]",
        ),
        (
            "member then run",
            "",
            "exports = [expose(port(\"vdd\"), union(y_mid, run(y_top)))]",
        ),
        (
            "rail then extension",
            "",
            "exports = [expose(port(\"vdd\"), union(vdd_rail, vdd_ext))]",
        ),
        (
            "extension then rail",
            "",
            "exports = [expose(port(\"vdd\"), union(vdd_ext, vdd_rail))]",
        ),
        (
            "rail then route point",
            "    vdd_t = route_point(\"vdd_t\", source = \"vdd.rail\")\n",
            "exports = [expose(port(\"vdd\"), union(vdd_rail, vdd_t))]",
        ),
        (
            "overlapping named sites",
            "",
            "exports = [expose(port(\"vdd\"), sites = {\"a\": y_mid, \"b\": run(y_top)})], requires_from_parent = [connect(port(\"vdd\"), all_sites = True)]",
        ),
    ] {
        let src = make_src(extra_decl, iface_body);
        let err = err_text(&src, &crate::testing::inputs(&src));
        assert!(
            err.contains("overlaps earlier") || err.contains("more than once"),
            "{label}: expected duplicate-source error, got:\n{err}"
        );
    }

    // Repeated child site in union is also rejected.
    let dup_site = program(
        "comp = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(comp, arrays, 0)])\n\
         xc = placed.cell(part(\"XC\"))\n\
         return interface(exports = [expose(port(\"vdd\"), union(xc.port(\"vdd\").site(\"left\"), xc.port(\"vdd\").site(\"left\")))])\n",
    );
    let err = err_text(&dup_site, &checked_dac_inputs(&dup_site, false));
    assert!(
        err.contains("more than once"),
        "duplicate child site must fail:\n{err}"
    );

    // Chained `continues` segment with implicit width followed by a segment with
    // explicit `min_width` matching the rail height belong to the same lowered
    // straight run, so exporting both `run(near)` and `run(far)` must fail.
    let rail_height = out
        .rows
        .rows
        .iter()
        .find(|r| r.name == "vdd")
        .and_then(|r| r.rail.as_option())
        .and_then(|rc| rc.shape.as_option())
        .and_then(|s| s.rect.as_option())
        .map(|r| r.y1 - r.y0)
        .expect("vdd rail height");
    for (label, far_continues) in [
        ("both continues, far explicit rail height", true),
        (
            "near continues implicit, far non-continues explicit rail height",
            false,
        ),
    ] {
        let far_flag = if far_continues {
            ", continues = True"
        } else {
            ""
        };
        let src = format!(
            "def layout():\n\
             \x20\x20\x20\x20vdd_rail = rail(\"vdd\", net(\"vdd\"))\n\
             \x20\x20\x20\x20pmos_row = row(\"pmos\", \"M3\", sd = \"up\")\n\
             \x20\x20\x20\x20place_rows([vdd_rail, pmos_row])\n\
             \x20\x20\x20\x20j_l = junction(\"j_l\", layer = \"m1\")\n\
             \x20\x20\x20\x20vdd_ext_l = segment(\"vdd_ext_l\", route_point(\"vdd_el\", source = \"vdd.rail\"), j_l, layer = \"m1\", direction = \"left\", continues = True)\n\
             \x20\x20\x20\x20vdd_to_l = segment(\"vdd_to_l\", j_l, boundary(\"vdd_bl\", layer = \"m1\", side = \"left\"), layer = \"m1\", direction = \"left\", min_width = {rail_height}{far_flag})\n\
             \x20\x20\x20\x20return interface(exports = [expose(port(\"vdd\"), union(run(vdd_ext_l), run(vdd_to_l)))])\n"
        );
        let err = err_text(&src, &crate::testing::inputs(&src));
        assert!(
            err.contains("overlaps earlier") || err.contains("more than once"),
            "{label}: expected overlapping-run rejection, got:\n{err}"
        );
    }
}

#[test]
fn tap_rail_via_aliased_continuation_tail_tracks_extra_segments_and_contributes() {
    let src = program(
        "comp = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         rvss = rail(\"vss\", net(\"vss\"))\n\
         placed = place_rows([comp, arrays, rvss], gaps = [exact_gap(comp, arrays, 0)])\n\
         xc = placed.cell(part(\"XC\"))\n\
         t_vss = route_point(\"vss_l\", source = \"vss.rail\", continues = True)\n\
         j = junction(\"vss_j\", layer = \"m1\")\n\
         lift = via(\"vss_lift\", bottom = \"m1\", top = \"m2\", at = j)\n\
         head = segment(\"vss_head\", t_vss, j, layer = \"m1\", direction = \"left\")\n\
         tail = segment(\"vss_tail\", lift, boundary(\"west\", layer = \"m1\", side = \"left\"), layer = \"m1\", direction = \"left\")\n\
         return interface(\n\
             exports = [\n\
                 expose(port(\"vdd\"), xc.port(\"vdd\").site(\"right\")),\n\
                 expose(port(\"vss\"), rvss),\n\
             ],\n\
             guarantees = [\n\
                 continuable(port(\"vss\"), to = \"left\", along = tail),\n\
             ],\n\
         )\n",
    );
    let out = run(&checked_dac_inputs_with_options(&src, false, false))
        .unwrap_or_else(|e| panic!("via-aliased tap-rail continuation tail must succeed: {e:?}"));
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
            assert_eq!(
                r.extra_segments,
                vec!["vss_head".to_string(), "vss_tail".to_string()],
                "rail extra_segments must include both head and via-aliased tail"
            );
        }
        other => panic!("expected Rail leaf, got {other:?}"),
    }
    let graph = out.expanded.graph.as_option().expect("graph");
    let vss_exp = graph
        .exports
        .iter()
        .find(|e| e.net == "vss")
        .expect("vss export");
    let mut members = vec![vss_exp.segment.as_str()];
    members.extend(vss_exp.parts.iter().map(String::as_str));
    assert!(
        members.contains(&"vss_head") && members.contains(&"vss_tail"),
        "vss rail export members must include both vss_head and vss_tail: {members:?}"
    );
}

#[test]
fn procedural_run_separates_uncontinued_segment_from_continued_bridge_at_ordinary_terminal() {
    let make_src = |extra_width: &str| {
        program(&format!(
            "comp = cell(\"comparator\", part(\"XC\"))\n\
             arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
             placed = place_rows([comp, arrays], gaps = [exact_gap(comp, arrays, 0)])\n\
             xc = placed.cell(part(\"XC\"))\n\
             s_left = xc.port(\"vdd\").site(\"left\")\n\
             s_right = xc.port(\"vdd\").site(\"right\")\n\
             t_cont = route_point(\"t_cont\", source = s_left, continues = True)\n\
             t_ord = route_point(\"t_ord\", source = s_right)\n\
             bridge = segment(\"vdd_bridge\", t_cont, t_ord, layer = \"m1\", direction = \"up\")\n\
             tail = segment(\"vdd_up\", t_ord, boundary(\"north\", layer = \"m1\", side = \"top\"), layer = \"m1\", direction = \"up\"{extra_width})\n\
             return interface(\n\
                 exports = [\n\
                     expose(port(\"vdd\"), union(s_left, s_right, tail, run(bridge))),\n\
                     expose(port(\"vss\"), xc.port(\"vss\").site()),\n\
                 ],\n\
             )\n"
        ))
    };

    // Without redundant `min_width` on `bridge`, continuation width propagation
    // separates `bridge` (strip width 60 nm) from uncontinued `tail` (width 0),
    // so `union(..., tail, run(bridge))` does NOT falsely report a duplicate.
    let ok_src = make_src("");
    let out = run(&checked_dac_inputs_with_options(&ok_src, true, true)).unwrap_or_else(|e| {
        panic!(
            "uncontinued segment and continued run meeting at ordinary route point must succeed: {e:?}"
        )
    });
    let graph = out.expanded.graph.as_option().expect("graph");
    assert!(
        graph
            .exports
            .iter()
            .any(|e| e.net == "vdd" && e.segment == "vdd_up" && !e.run)
            && graph
                .exports
                .iter()
                .any(|e| e.net == "vdd" && e.segment == "vdd_bridge" && e.run),
        "expected distinct exports for vdd_up and run(vdd_bridge): {:?}",
        graph.exports
    );

    // When `tail` explicitly matches the continued strip's 60 nm width, both
    // segments genuinely belong to one straight run, so duplicate detection
    // still rejects `union(..., tail, run(bridge))`.
    let dup_src = make_src(", min_width = 60");
    let err = err_text(
        &dup_src,
        &checked_dac_inputs_with_options(&dup_src, true, true),
    );
    assert!(
        err.contains("overlaps earlier") || err.contains("more than once"),
        "same-width segments in one run must still reject overlap:\n{err}"
    );
}
