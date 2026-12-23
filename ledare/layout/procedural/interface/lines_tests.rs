// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests of lines: `place_rows(..., align = (...))` with `landmark_of` and
//! `midline`, and the `BoundLine` of a designated strip and of a whole run.

use super::super::testing::{checked_dac_inputs, checked_dac_inputs_with_options, err_text};
use crate::run;
use crate::testing::program;

#[test]
fn place_rows_alignment_tuple_accepts_landmark_of_and_rejects_local_landmark() {
    // 1. Aligning two frames with `(landmark_of(part("XC"), "sig_mid"), landmark_of(part("XP"), "sig_mid"))` succeeds!
    let align_ok = program(
        "comp = cell(\"comparator\", part(\"XC\"))\n\
         arr = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         placed = place_rows(\n\
         \x20\x20\x20\x20[frame(\"f_c\", [comp]), frame(\"f_a\", [arr])],\n\
         \x20\x20\x20\x20align = (landmark_of(part(\"XC\"), \"sig_mid\"), landmark_of(part(\"XP\"), \"sig_mid\")),\n\
         )\n\
         xc = placed.cell(part(\"XC\"))\n\
         return interface(\n\
         \x20\x20\x20\x20exports = [\n\
         \x20\x20\x20\x20\x20\x20\x20\x20expose(port(\"vdd\"), xc.port(\"vdd\").site(\"right\")),\n\
         \x20\x20\x20\x20\x20\x20\x20\x20expose(port(\"vss\"), xc.port(\"vss\").site()),\n\
         \x20\x20\x20\x20],\n\
         )\n",
    );
    let out = run(&checked_dac_inputs(&align_ok, false))
        .unwrap_or_else(|e| panic!("align failed: {e:?}"));
    // Verify XC's and XP's transformed `sig_mid` landmarks now have the exact same y in quarter-nm!
    let mut xc_y = None;
    let mut xp_y = None;
    for r in &out.rows.rows {
        for pi in &r.placed_instances {
            for lm in &pi.landmarks {
                if lm.name == "sig_mid" {
                    if pi.instance == "XC" {
                        xc_y = Some(lm.coordinate_quarter_nm);
                    } else if pi.instance == "XP" {
                        xp_y = Some(lm.coordinate_quarter_nm);
                    }
                }
            }
        }
    }
    assert!(xc_y.is_some() && xc_y == xp_y, "XC={xc_y:?} vs XP={xp_y:?}");

    // 2. Passing local `landmark("mid")` inside `place_rows(..., align = ...)` is rejected!
    let bad_local_lm = program(
        "comp = cell(\"comparator\", part(\"XC\"))\n\
         arr = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         place_rows(\n\
         \x20\x20\x20\x20[frame(\"f_c\", [comp]), frame(\"f_a\", [arr])],\n\
         \x20\x20\x20\x20align = (landmark(mid), landmark_of(part(\"XP\"), \"sig_mid\")),\n\
         )\n",
    );
    let err = err_text(&bad_local_lm, &checked_dac_inputs(&bad_local_lm, false));
    assert!(err.contains("landmark"), "{err}");
}

#[test]
fn designated_conductor_strip_sets_procedural_midline_bound_line() {
    use lowering_rust_proto::ledare::lowering::{bound_line, line_term};

    let with_designated = |text: &str| checked_dac_inputs_with_options(text, true, true);

    for (label, row_stmt, coord_kw) in [
        ("identity", "cell(\"comparator\", part(\"XC\"))", "x"),
        (
            "mirrored",
            "cell(\"comparator\", part(\"XC\"), mirrored = True)",
            "x",
        ),
        (
            "rot90",
            "cell(\"comparator\", part(\"XC\"), turned = 90)",
            "y",
        ),
    ] {
        let src = program(&format!(
            "comp = {row_stmt}\n\
             arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
             placed = place_rows([comp, arrays], gaps = [exact_gap(comp, arrays, 0)])\n\
             xc = placed.cell(part(\"XC\"))\n\
             left_site = xc.port(\"vdd\").site(\"left\")\n\
             statement(line_at(midline(left_site), {coord_kw} = 0))\n\
             return interface(\n\
             \x20\x20\x20\x20exports = [\n\
             \x20\x20\x20\x20\x20\x20\x20\x20expose(port(\"vdd\"), left_site),\n\
             \x20\x20\x20\x20\x20\x20\x20\x20expose(port(\"vss\"), xc.port(\"vss\").site()),\n\
             \x20\x20\x20\x20],\n\
             )\n"
        ));
        let out = run(&with_designated(&src)).unwrap_or_else(|e| panic!("{label} failed: {e:?}"));
        let row = out
            .rows
            .rows
            .iter()
            .find(|r| r.name == "comparator")
            .expect("comparator row");
        let contact = row
            .contacts
            .iter()
            .find(|c| c.device == "XC" && c.terminal == "vdd" && c.site_key == "left")
            .expect("XC.vdd left contact");
        let des_rect = contact
            .site_designated_rect
            .as_option()
            .expect("site_designated_rect set");
        let bbox_rect = contact
            .shape
            .as_option()
            .and_then(|s| s.rect.as_option())
            .expect("bbox rect");
        let expected_q = if coord_kw == "x" {
            2 * (des_rect.x0 + des_rect.x1)
        } else {
            2 * (des_rect.y0 + des_rect.y1) - 4 * row.offset
        };
        let bbox_q = if coord_kw == "x" {
            2 * (bbox_rect.x0 + bbox_rect.x1)
        } else {
            2 * (bbox_rect.y0 + bbox_rect.y1) - 4 * row.offset
        };
        assert_ne!(
            expected_q, bbox_q,
            "{label}: strip midline must differ from L-shape bbox centre"
        );
        assert_eq!(out.expanded.bound_lines.len(), 1);
        let Some(bound_line::Source::Single(term)) = &out.expanded.bound_lines[0].source else {
            panic!("{label}: expected Single bound_line");
        };
        let Some(line_term::Kind::Placed(pl)) = &term.kind else {
            panic!("{label}: expected PlacedLine term");
        };
        assert_eq!(
            pl.local_quarter_nm, expected_q,
            "{label}: BoundLine must use designated strip midline, not bbox"
        );
    }

    // Without DesignatedConductor, the same non-rectangular L-shaped site is rejected by midline().
    let undesignated_src = program(
        "comp = cell(\"comparator\", part(\"XC\"))\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(comp, arrays, 0)])\n\
         xc = placed.cell(part(\"XC\"))\n\
         statement(line_at(midline(xc.port(\"vdd\").site(\"left\")), x = 0))\n",
    );
    let err = err_text(
        &undesignated_src,
        &checked_dac_inputs(&undesignated_src, true),
    );
    assert!(err.contains("undirected or bent"), "{err}");
}

#[test]
fn place_rows_align_allows_midline_across_exact_gaps_and_rejects_free_gaps() {
    let make_src = |gaps_arg: &str| {
        format!(
            "def layout():\n\
             \x20\x20\x20\x20vdd_rail = rail(\"vdd\", net(\"vdd\"))\n\
             \x20\x20\x20\x20pmos_row = row(\"pmos\", \"M3\", sd = \"up\")\n\
             \x20\x20\x20\x20vss_rail = rail(\"vss\", net(\"vss\"))\n\
             \x20\x20\x20\x20nmos_row = row(\"nmos\", \"M1\", sd = \"down\")\n\
             \x20\x20\x20\x20s = rail(\"s\", net(\"vss\"))\n\
             \x20\x20\x20\x20place_rows([\n\
             \x20\x20\x20\x20\x20\x20\x20\x20frame(\"first\", [vdd_rail, pmos_row, vss_rail]{gaps_arg}),\n\
             \x20\x20\x20\x20\x20\x20\x20\x20frame(\"second\", [nmos_row, s]),\n\
             \x20\x20\x20\x20], align = (midline(vdd_rail, vss_rail), midline(s)))\n"
        )
    };

    // Exact gaps between vdd_rail and vss_rail fix their midpoint and align cleanly.
    let pinned_src = make_src(
        ", gaps = [exact_gap(vdd_rail, pmos_row, 2000), exact_gap(pmos_row, vss_rail, 2000)]",
    );
    let out = run(&crate::testing::inputs(&pinned_src))
        .unwrap_or_else(|e| panic!("midline across exact_gaps must succeed: {e:?}"));
    let rail_mid_twice = |name: &str| -> i64 {
        let r = out.rows.rows.iter().find(|r| r.name == name).unwrap();
        let rect = r
            .rail
            .as_option()
            .unwrap()
            .shape
            .as_option()
            .unwrap()
            .rect
            .as_option()
            .unwrap();
        rect.y0 + rect.y1
    };
    assert_eq!(
        rail_mid_twice("vdd") + rail_mid_twice("vss"),
        2 * rail_mid_twice("s"),
        "aligned second-frame rail must sit at exact midpoint of vdd and vss rails"
    );

    // Free gaps (omitted or least_gap) between vdd_rail and vss_rail are refused.
    for (label, gaps_arg) in [
        ("default free gaps", ""),
        (
            "one least_gap",
            ", gaps = [exact_gap(vdd_rail, pmos_row, 2000), least_gap(pmos_row, vss_rail, 2000)]",
        ),
    ] {
        let src = make_src(gaps_arg);
        let err = err_text(&src, &crate::testing::inputs(&src));
        assert!(
            err.contains("depends on a free gap"),
            "{label}: expected free-gap refusal, got:\n{err}"
        );
    }
}

#[test]
fn whole_run_aliases_canonicalize_to_same_bound_line_segment() {
    use lowering_rust_proto::ledare::lowering::{bound_line, line_term};

    // Two consecutive segments (`y_mid` and `y_top`) in one vertical straight
    // run referenced via `midline(run(y_top))` in a guarantee and
    // `midline(run(y_mid))` in a local statement must emit the exact same
    // canonical segment name in `Expanded.bound_lines` so lowering rejects the
    // duplicate position.
    for (desc, guar_expr, stmt_expr) in [
        (
            "run(y_top) vs run(y_mid)",
            "midline(run(y_top))",
            "midline(run(y_mid))",
        ),
        ("y_top vs y_mid", "midline(y_top)", "midline(y_mid)"),
        (
            "run(y_top) vs y_mid",
            "midline(run(y_top))",
            "midline(y_mid)",
        ),
    ] {
        let src = format!(
            "def layout():\n\
             \x20\x20\x20\x20vdd_rail = rail(\"vdd\", net(\"vdd\"))\n\
             \x20\x20\x20\x20pmos_row = row(\"pmos\", \"M3\", sd = \"up\")\n\
             \x20\x20\x20\x20place_rows([vdd_rail, pmos_row])\n\
             \x20\x20\x20\x20v1 = via(\"v1\", bottom = \"m2\", top = \"m3\")\n\
             \x20\x20\x20\x20v2 = via(\"v2\", bottom = \"m2\", top = \"m3\")\n\
             \x20\x20\x20\x20y_mid = segment(\"y_mid\", v1, v2, layer = \"m3\", direction = \"up\")\n\
             \x20\x20\x20\x20y_top = segment(\"y_top\", v2, boundary(\"y_top_b\", layer = \"m3\", side = \"top\"), layer = \"m3\", direction = \"up\")\n\
             \x20\x20\x20\x20statement(line_at({stmt_expr}, x = 0))\n\
             \x20\x20\x20\x20return interface(\n\
             \x20\x20\x20\x20\x20\x20\x20\x20exports = [expose(port(\"vdd\"), vdd_rail)],\n\
             \x20\x20\x20\x20\x20\x20\x20\x20landmarks = {{\"y_col\": {guar_expr}}},\n\
             \x20\x20\x20\x20\x20\x20\x20\x20guarantees = [line_at(landmark(\"y_col\"), x = 0)],\n\
             \x20\x20\x20\x20)\n"
        );
        let out = run(&crate::testing::inputs(&src))
            .unwrap_or_else(|e| panic!("{desc}: script evaluation should succeed: {e:?}"));
        assert_eq!(out.expanded.bound_lines.len(), 2, "{desc}");
        let segs: Vec<&str> = out
            .expanded
            .bound_lines
            .iter()
            .map(|bl| match &bl.source {
                Some(bound_line::Source::Single(t)) => match &t.kind {
                    Some(line_term::Kind::Segment(s)) => s.as_str(),
                    other => panic!("{desc}: expected Segment term, got {other:?}"),
                },
                other => panic!("{desc}: expected Single bound line, got {other:?}"),
            })
            .collect();
        assert_eq!(
            segs[0], segs[1],
            "{desc}: whole-run aliases must canonicalize to the same segment name"
        );
        assert_eq!(segs[0], "y_mid", "{desc}");
    }
}
