// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of a column on rails of several frames that stand at one height.

use crate::tests::fixtures::{capped_facts, resolved_with};
use crate::*;

#[test]
fn column_on_aligned_rails_accepts_opposite_sides_and_refuses_conflicts() {
    let mut facts = capped_facts();
    facts.pdk.layers.insert("m4".to_string());
    facts.pdk.metals.push("m4".to_string());
    let mos = |d: &str, g: &str| Device {
        kind: DeviceKind::Mosfet,
        terminals: [("d", d), ("g", g), ("s", "vss"), ("b", "vss")]
            .map(|(t, n)| (t.to_string(), n.to_string()))
            .into(),
    };
    facts.devices.insert("M0".to_string(), mos("out0", "in0"));
    facts.devices.insert("M3".to_string(), mos("outn", "inp"));
    facts.devices.insert("M4".to_string(), mos("outp", "inn"));

    // 1. Opposite-side rails held level by `align_lines` (by mirrored frames or by rails):
    //    valid without `top_to_bottom`.
    let opposite_axes_bare = "layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1, l1),
                right_end(u1, g1, l1),
                vss_c := column(net(\"vss\"), to = [\"top\", \"bottom\"]),
            ],
            rows = [
                u1 := row(\"M1\", sd = \"down\"),
                g1 := rail(net(\"vss\"), vss_c),
                l1 := row(\"M2\", sd = \"up\"),
            ],
            symmetry = [s1 := mirror_y(nets = schematic())],
        ),
        frame(
            columns = [left_end(u2, g2, l2), right_end(u2, g2, l2)],
            rows = [
                u2 := row(\"M3\", sd = \"down\"),
                g2 := rail(net(\"vss\"), vss_c),
                l2 := row(\"M4\", sd = \"up\"),
            ],
            symmetry = [s2 := mirror_y(nets = schematic())],
        ),
    ],
    statements = [
        align_lines(axis(s1), axis(s2)),
    ],
)
";
    assert!(
        resolved_with(opposite_axes_bare, &facts).is_ok(),
        "opposite-side aligned rails must resolve: {:?}",
        resolved_with(opposite_axes_bare, &facts)
    );

    let opposite_axes = opposite_axes_bare
        .replace(
            "g1 := rail(net(\"vss\"), vss_c),",
            "g1 := rail(net(\"vss\"), v1 := via(vss_c)),",
        )
        .replace(
            "g2 := rail(net(\"vss\"), vss_c),",
            "g2 := rail(net(\"vss\"), v2 := via(vss_c)),",
        );

    // 2. Explicit `top_to_bottom(v1, v2)` on aligned rails is refused directly.
    let bad_above = opposite_axes.replace(
        "align_lines(axis(s1), axis(s2)),",
        "align_lines(axis(s1), axis(s2)),\n        top_to_bottom(v1, v2),",
    );
    let errs = resolved_with(&bad_above, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("stand at one height") && m.contains("`align_lines`")),
        "{errs:?}"
    );

    // 3. Explicit `max_centre_distance(v1, v2, 1000)` on aligned rails is refused as one point.
    let bad_max_centre_distance = opposite_axes.replace(
        "align_lines(axis(s1), axis(s2)),",
        "align_lines(axis(s1), axis(s2)),\n        max_centre_distance(v1, v2, 1000),",
    );
    let errs = resolved_with(&bad_max_centre_distance, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("at one height, so they stand at one point")),
        "{errs:?}"
    );

    // 4. Whole-column port on a column whose only joins are aligned rails (no `to` edges)
    //    and `between_joins(vss_c, g1, g2)` between aligned rails are both refused as zero height.
    let pin_whole = opposite_axes_bare
        .replace(
            "vss_c := column(net(\"vss\"), to = [\"top\", \"bottom\"]),",
            "vss_c := column(net(\"vss\")),",
        )
        .replace(
            "    statements = [",
            "    interface = interface(exports = [expose(port(\"vss\"), vss_c)]),\n    statements = [",
        );
    let errs = resolved_with(&pin_whole, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("has no height: its joins stand at one aligned height")),
        "{errs:?}"
    );
    let pin_between = opposite_axes_bare.replace(
        "    statements = [",
        "    interface = interface(exports = [expose(port(\"vss\"), between_joins(vss_c, g1, g2))]),\n    statements = [",
    );
    let errs = resolved_with(&pin_between, &facts).unwrap_err();
    assert!(
        errs.iter().any(|m| m.contains("has no piece between them")),
        "{errs:?}"
    );

    // 5. Same-side aligned rails (the `charge_pump` pattern: `vss_c < g2 < g3`) are
    //    refused directly rather than asking for an impossible `top_to_bottom`.
    let same_side_right = "layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                right_end(u1, g1),
                vss_c := column(net(\"vss\"), to = [\"top\", \"bottom\"]),
            ],
            rows = [
                u1 := row(\"M1\", sd = \"down\"),
                g1 := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [
                u2 := row(\"M2\", sd = \"down\"),
                g2 := rail(net(\"vss\"), vss_c),
            ],
        ),
        frame(
            columns = [left_end(u3, g3), right_end(u3, g3)],
            rows = [
                u3 := row(\"M0\", sd = \"down\"),
                g3 := rail(net(\"vss\"), vss_c),
            ],
        ),
    ],
    statements = [
        align_lines(midline(g1), midline(g2), midline(g3)),
    ],
)
";
    let errs = resolved_with(same_side_right, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("on the same side of `vss_c`")
                && m.contains("taking `g3`'s m1 on to `vss_c` would run through `g2`")),
        "{errs:?}"
    );

    // 6. Same-side aligned rails on the left (`g1 < g2 < vss_c`).
    let same_side_left = "layout(
    frames = [
        frame(
            columns = [left_end(u1, g1), right_end(u1, g1)],
            rows = [
                u1 := row(\"M1\", sd = \"down\"),
                g1 := rail(net(\"vss\"), vss_c),
            ],
        ),
        frame(
            columns = [
                left_end(u2, g2),
                right_end(u2, g2),
                vss_c := column(net(\"vss\"), to = [\"top\", \"bottom\"]),
            ],
            rows = [
                u2 := row(\"M2\", sd = \"down\"),
                g2 := rail(net(\"vss\"), vss_c),
            ],
        ),
    ],
    statements = [
        align_lines(midline(g1), midline(g2)),
    ],
)
";
    let errs = resolved_with(same_side_left, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("on the same side of `vss_c`")
                && m.contains("taking `g1`'s m1 on to `vss_c` would run through `g2`")),
        "{errs:?}"
    );

    // 7. Column within one rail's ends and also joining another aligned rail is refused.
    let within_and_other = "layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                vss_c := column(net(\"vss\"), to = [\"top\", \"bottom\"]),
                right_end(u1, g1),
            ],
            rows = [
                u1 := row(\"M1\", sd = \"down\"),
                g1 := rail(net(\"vss\"), vss_c),
            ],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [
                u2 := row(\"M2\", sd = \"down\"),
                g2 := rail(net(\"vss\"), vss_c),
            ],
        ),
    ],
    statements = [
        align_lines(midline(g1), midline(g2)),
    ],
)
";
    let errs = resolved_with(within_and_other, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("lands within `g1`'s ends and also joins `g2`")),
        "{errs:?}"
    );

    // 8. Opposite-side aligned rails where the left rail continues past `vss_c`
    //    (via `to = "right"` or another column to the right) are refused.
    let continues_edge = opposite_axes_bare.replace(
        "g1 := rail(net(\"vss\"), vss_c),",
        "g1 := rail(net(\"vss\"), vss_c, to = \"right\"),",
    );
    let errs = resolved_with(&continues_edge, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("`g1` continues past `vss_c` to the right")),
        "{errs:?}"
    );
    let continues_col = opposite_axes_bare
        .replace(
            "vss_c := column(net(\"vss\"), to = [\"top\", \"bottom\"]),",
            "vss_c := column(net(\"vss\"), to = [\"top\", \"bottom\"]),\n                vss_extra := column(net(\"vss\"), to = \"top\"),",
        )
        .replace(
            "g1 := rail(net(\"vss\"), vss_c),",
            "g1 := rail(net(\"vss\"), vss_c, vss_extra),",
        );
    let errs = resolved_with(&continues_col, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("`g1` continues past `vss_c` to the right")),
        "{errs:?}"
    );

    // 9. Direct rail join through an aligned strapped rail is refused, while nearer direct
    //    rail + farther m2 strap is accepted.
    let direct_through_strap = "layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                right_end(u1, g1),
                vss_c := column(net(\"vss\"), to = [\"top\", \"bottom\"]),
            ],
            rows = [u1 := row(\"M1\", sd = \"down\"), g1 := rail(net(\"vss\"))],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [u2 := row(\"M2\", sd = \"down\"), g2 := rail(net(\"vss\"))],
        ),
        frame(
            columns = [left_end(u3, g3), right_end(u3, g3)],
            rows = [u3 := row(\"M0\", sd = \"down\"), g3 := rail(net(\"vss\"), vss_c)],
        ),
    ],
    straps = [strap(net(\"vss\"), vss_c, g2, layer = \"m2\")],
    statements = [align_lines(midline(g1), midline(g2), midline(g3))],
)
";
    let errs = resolved_with(direct_through_strap, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("taking `g3`'s m1 on to `vss_c` would run through `g2`")),
        "{errs:?}"
    );
    let near_direct_far_strap = "layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                right_end(u1, g1),
                vss_c := column(net(\"vss\"), to = [\"top\", \"bottom\"]),
            ],
            rows = [u1 := row(\"M1\", sd = \"down\"), g1 := rail(net(\"vss\"))],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [u2 := row(\"M2\", sd = \"down\"), g2 := rail(net(\"vss\"), vss_c)],
        ),
        frame(
            columns = [left_end(u3, g3), right_end(u3, g3)],
            rows = [u3 := row(\"M0\", sd = \"down\"), g3 := rail(net(\"vss\"))],
        ),
    ],
    straps = [strap(net(\"vss\"), vss_c, g3, layer = \"m2\")],
    statements = [align_lines(midline(g1), midline(g2), midline(g3))],
)
";
    assert!(
        resolved_with(near_direct_far_strap, &facts).is_ok(),
        "{:?}",
        resolved_with(near_direct_far_strap, &facts)
    );

    // 10. Two same-side straps on the same layer are refused; different layers are accepted.
    let same_side_straps = |layer2: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                right_end(u1, g1),
                vss_c := column(net(\"vss\"), to = [\"top\", \"bottom\"]),
            ],
            rows = [u1 := row(\"M1\", sd = \"down\"), g1 := rail(net(\"vss\"))],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [u2 := row(\"M2\", sd = \"down\"), g2 := rail(net(\"vss\"))],
        ),
        frame(
            columns = [left_end(u3, g3), right_end(u3, g3)],
            rows = [u3 := row(\"M0\", sd = \"down\"), g3 := rail(net(\"vss\"))],
        ),
    ],
    straps = [
        strap(net(\"vss\"), vss_c, g2, layer = \"m2\"),
        strap(net(\"vss\"), vss_c, g3, layer = \"{layer2}\"),
    ],
    statements = [align_lines(midline(g1), midline(g2), midline(g3))],
)
"
        )
    };
    let errs = resolved_with(&same_side_straps("m2"), &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("the strap to `g3` would run through the landing on `g2`")),
        "{errs:?}"
    );
    assert!(
        resolved_with(&same_side_straps("m4"), &facts).is_ok(),
        "{:?}",
        resolved_with(&same_side_straps("m4"), &facts)
    );

    // 11. Inter-frame rail strap (without `layout(align = ...)`) also aligns rails, so
    //     explicit `top_to_bottom` between them on one column is refused; with `layout(align = "top")`
    //     rails are not aligned at their middles and `top_to_bottom` stays accepted.
    let strap_aligned_above = "layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                right_end(u1, g1),
                vss_c := column(net(\"vss\"), to = [\"top\", \"bottom\"]),
            ],
            rows = [u1 := row(\"M1\", sd = \"down\"), g1 := rail(net(\"vss\"), v1 := via(vss_c))],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [u2 := row(\"M2\", sd = \"down\"), g2 := rail(net(\"vss\"), v2 := via(vss_c))],
        ),
    ],
    straps = [strap(net(\"vss\"), g1, g2, layer = \"m4\")],
    statements = [top_to_bottom(v1, v2)],
)
";
    let errs = resolved_with(strap_aligned_above, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("stand at one height") && m.contains("inter-frame rail straps")),
        "{errs:?}"
    );
    let align_top_above = strap_aligned_above.replace(
        "straps = [strap(net(\"vss\"), g1, g2, layer = \"m4\")],\n",
        "align = \"top\",\n",
    );
    assert!(
        resolved_with(&align_top_above, &facts).is_ok(),
        "{:?}",
        resolved_with(&align_top_above, &facts)
    );

    // 12. Merged aligned-rail station projects its full layer span (m1..m4) onto the
    //     local landing so an adjacent m2 column spanning that height receives a
    //     `Bound::Columns` order on m2 (and `left_to_right(v1, side_m2, layers = ["m2"])`
    //     recognizes m2 on the merged station's via).
    let merged_m1_m4_order = "layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                right_end(u1, g1),
                vss_c := column(net(\"vss\"), layer = \"m3\", to = [\"top\", \"bottom\"]),
                side_m2 := column(net(\"outn\"), layer = \"m2\", to = \"bottom\"),
            ],
            rows = [
                t_top := track(wire(net(\"outn\"), contacts(u1), side_m2)),
                u1 := row(\"M1\", sd = \"up\"),
                g1 := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [
                u2 := row(\"M2\", sd = \"down\"),
                g2 := rail(net(\"vss\"), vss_c),
            ],
        ),
    ],
    straps = [strap(net(\"vss\"), g1, vss_c, layer = \"m4\")],
    statements = [align_lines(midline(g1), midline(g2))],
)
";
    let variant = resolved_with(merged_m1_m4_order, &facts)
        .expect("merged m1..m4 station beside m2 column resolves");
    let id_of = |label: &str| {
        variant
            .things
            .iter()
            .position(|t| t.label.as_deref() == Some(label))
            .map(|i| variant::Id(i as u32))
            .unwrap()
    };
    let (vss_c_id, side_m2_id) = (id_of("vss_c"), id_of("side_m2"));
    assert!(
        variant.bound.iter().any(|b| matches!(
            b,
            variant::Bound::Columns { left, right, layers }
                if *left == vss_c_id && *right == side_m2_id && layers.iter().any(|l| l == "m2")
        )),
        "expected Bound::Columns on m2 between vss_c and side_m2: {:?}",
        variant.bound
    );

    // 13. A bracketed landing on an m2 strap from one aligned rail cannot merge with
    //     another join on an aligned rail (landing exclusivity holds by station height).
    let bracketed_aligned = "layout(
    frames = [
        frame(
            columns = [
                left_end(g1),
                right_end(g1),
                left_end(u1),
                vss_c := column(net(\"vss\"), layer = \"m3\", to = [\"top\", \"bottom\"]),
                right_end(u1),
            ],
            rows = [
                u1 := row(\"M3\", sd = \"down\"),
                g1 := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [
                u2 := row(\"M4\", sd = \"down\"),
                g2 := rail(net(\"vss\"), vss_c),
            ],
        ),
    ],
    straps = [strap(net(\"vss\"), g1, [contacts(u1), vss_c], layer = \"m2\")],
    statements = [align_lines(midline(g1), midline(g2))],
)
";
    let errs = resolved_with(bracketed_aligned, &facts).unwrap_err();
    assert!(
        errs.iter().any(|m| m.contains(
            "lands here on a run, in brackets with its contacts or gate straps, and is joined at \
             that height by something else too, which a landing can't be"
        )),
        "{errs:?}"
    );

    // 14. `top_to_bottom` on a merged aligned-rail station uses the merged station's full
    //     layer span regardless of which join's label (`local` vs `direct`) is named.
    let above_merged = |use_local: bool| {
        let (strap_join, rail_join, via_label) = if use_local {
            ("local := via(vss_c)", "vss_c", "local")
        } else {
            ("vss_c", "direct := via(vss_c)", "direct")
        };
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                right_end(u1, g1),
                vss_c := column(net(\"vss\"), layer = \"m3\", to = [\"top\", \"bottom\"]),
                side_m2 := column(net(\"outn\"), layer = \"m2\", to = \"top\"),
            ],
            rows = [
                u1 := row(\"M1\", sd = \"down\"),
                g1 := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [
                t_f := track(wire(net(\"outn\"), side := via(side_m2), to = \"right\")),
                u2 := row(\"M2\", sd = \"down\"),
                g2 := rail(net(\"vss\"), {rail_join}),
            ],
        ),
    ],
    straps = [strap(net(\"vss\"), g1, {strap_join}, layer = \"m4\")],
    statements = [
        align_lines(midline(g1), midline(g2)),
        top_to_bottom(side, {via_label}, layers = [\"m2\"]),
        left_to_right(side_m2, vss_c, layers = [\"m2\"]),
    ],
)
"
        )
    };
    assert!(
        resolved_with(&above_merged(false), &facts).is_ok(),
        "above using direct label must allow reversed m2 left_to_right: {:?}",
        resolved_with(&above_merged(false), &facts)
    );
    assert!(
        resolved_with(&above_merged(true), &facts).is_ok(),
        "above using local label must match direct on the same merged m1..m4 via: {:?}",
        resolved_with(&above_merged(true), &facts)
    );

    // 15. `shield` sees the full metal span (m1..m4, including m3) of a merged
    //     aligned-rail via at its local rail, both when crediting a shield column
    //     and when catching an aggressor column.
    let shield_merged = "layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                right_end(u1, g1),
                sh_l := column(net(\"vss\"), layer = \"m3\", to = [\"top\", \"bottom\"]),
                sig := column(net(\"outn\"), layer = \"m3\"),
                sh_r_mid := column(net(\"vss\"), layer = \"m2\", to = [\"top\", \"bottom\"]),
                sh_r_top := column(net(\"vss\"), layer = \"m3\", to = \"top\"),
                sh_r_bot := column(net(\"vss\"), layer = \"m3\", to = \"bottom\"),
            ],
            rows = [
                u1 := row(\"M1\", sd = \"down\"),
                t_top := track(
                    wire(net(\"outn\"), contacts(u1), sig),
                    wire(net(\"vss\"), sh_l, sh_r_top, layer = \"m4\"),
                ),
                g1 := rail(net(\"vss\"), sh_l, sh_r_mid),
                t_bot := track(
                    wire(net(\"outn\"), sig, to = \"left\"),
                    wire(net(\"vss\"), sh_l, sh_r_bot, layer = \"m4\"),
                ),
            ],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [
                u2 := row(\"M2\", sd = \"down\"),
                g2 := rail(net(\"vss\")),
            ],
        ),
    ],
    straps = [strap(net(\"vss\"), sh_r_mid, g2, layer = \"m4\")],
    statements = [
        align_lines(midline(g1), midline(g2)),
        shield(net(\"outn\"), by = net(\"vss\")),
    ],
)
";
    assert!(
        resolved_with(shield_merged, &facts).is_ok(),
        "shield must credit merged m1..m4 ground via on m3 at g1: {:?}",
        resolved_with(shield_merged, &facts)
    );
    // Without the aligned m4 strap, `sh_r_mid` only spans m1..m2 at `g1` so
    // `shield` must still report missing m3 shield at `g1`.
    let shield_unmerged = shield_merged.replace(
        "straps = [strap(net(\"vss\"), sh_r_mid, g2, layer = \"m4\")],\n    ",
        "",
    );
    let errs = resolved_with(&shield_unmerged, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("nothing of \"vss\" stands at its right on m3 at `g1`")),
        "{errs:?}"
    );

    // 16. Two straps on the same layer from opposite aligned rails that continue
    //     past a shared station (overlapping on one side of `c`/`d`) are refused,
    //     while meeting end-to-end at `d` (or using different layers) is accepted.
    let overlapping_past_station = "layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                right_end(u1, g1),
                c := column(net(\"vss\"), layer = \"m3\", to = [\"top\", \"bottom\"]),
                d := column(net(\"vss\"), layer = \"m3\", to = [\"top\", \"bottom\"]),
            ],
            rows = [u1 := row(\"M1\", sd = \"down\"), g1 := rail(net(\"vss\"))],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [u2 := row(\"M2\", sd = \"down\"), g2 := rail(net(\"vss\"))],
        ),
    ],
    straps = [
        strap(net(\"vss\"), g1, c, d, layer = \"m2\"),
        strap(net(\"vss\"), c, d, g2, layer = \"m2\"),
    ],
    statements = [align_lines(midline(g1), midline(g2))],
)
";
    let errs = resolved_with(overlapping_past_station, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("both straps leave `c` to the right"))
            && errs
                .iter()
                .any(|m| m.contains("both straps leave `d` to the left")),
        "{errs:?}"
    );
    let bracketed_overlapping = overlapping_past_station
        .replace(
            "strap(net(\"vss\"), g1, c, d, layer = \"m2\"),",
            "strap(net(\"vss\"), g1, [c, d], layer = \"m2\"),",
        )
        .replace(
            "strap(net(\"vss\"), c, d, g2, layer = \"m2\"),",
            "strap(net(\"vss\"), [c, d], g2, layer = \"m2\"),",
        );
    let errs = resolved_with(&bracketed_overlapping, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("both straps leave `c` to the right"))
            && errs
                .iter()
                .any(|m| m.contains("both straps leave `d` to the left")),
        "{errs:?}"
    );
    let end_to_end = overlapping_past_station.replace(
        "strap(net(\"vss\"), c, d, g2, layer = \"m2\"),",
        "strap(net(\"vss\"), d, g2, layer = \"m2\"),",
    );
    assert!(
        resolved_with(&end_to_end, &facts).is_ok(),
        "end-to-end straps meeting at `d` without overlap must resolve: {:?}",
        resolved_with(&end_to_end, &facts)
    );
    let different_layers = overlapping_past_station.replace(
        "strap(net(\"vss\"), c, d, g2, layer = \"m2\"),",
        "strap(net(\"vss\"), c, d, g2, layer = \"m4\"),",
    );
    assert!(
        resolved_with(&different_layers, &facts).is_ok(),
        "overlapping straps on different layers must resolve: {:?}",
        resolved_with(&different_layers, &facts)
    );
}
