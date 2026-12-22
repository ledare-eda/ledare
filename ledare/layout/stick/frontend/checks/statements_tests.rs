// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the sets that several `meet`s name.

use crate::tests::fixtures::{resolve_text, simple_facts};

#[test]
fn stick_frontend_allows_disjoint_private_site_meets_and_rejects_duplicate_meet() {
    let facts = simple_facts(
        &["vdd", "vss"],
        &[
            ("X1", &[("vdd", "vdd"), ("vss", "vss")]),
            ("X2", &[("vdd", "vdd"), ("vss", "vss")]),
        ],
    );

    let make_doc = |meets_block: &str| {
        format!(
            r#"def cut_top():
    return layout(
        interface = interface(
            ports = [
                expose(port("vdd"), sites = {{"pos": vdd_pos, "neg": vdd_neg}}),
                expose(port("vss"), vss_col),
            ],
        ),
        frames = [
            frame(
                columns = [
                    left_end(r_x1),
                    vdd_pos := column(net("vdd"), layer = "m3", to = "bottom"),
                    vdd_neg := column(net("vdd"), layer = "m3", to = "bottom"),
                    vss_col := column(net("vss"), layer = "m3", to = "top"),
                    right_end(r_x1),
                ],
                rows = [
                    r_x1 := cell(
                        part("X1"),
                        above = [
                            t1 := track(wire(net("vdd"), contacts(r_x1), vdd_pos, vdd_neg, layer = "m4")),
                            t2 := track(wire(net("vss"), contacts(r_x1), vss_col, layer = "m4")),
                        ],
                    ),
                ],
            ),
        ],
    )

def cut_bot():
    return layout(
        interface = interface(
            ports = [
                expose(port("vdd"), sites = {{"pos": vdd_pos, "neg": vdd_neg}}),
                expose(port("vss"), vss_col),
            ],
        ),
        frames = [
            frame(
                columns = [
                    left_end(r_x2),
                    vdd_pos := column(net("vdd"), layer = "m3", to = "top"),
                    vdd_neg := column(net("vdd"), layer = "m3", to = "top"),
                    vss_col := column(net("vss"), layer = "m3", to = "bottom"),
                    right_end(r_x2),
                ],
                rows = [
                    r_x2 := cell(
                        part("X2"),
                        above = [
                            t1 := track(wire(net("vdd"), contacts(r_x2), vdd_pos, vdd_neg, layer = "m4")),
                            t2 := track(wire(net("vss"), contacts(r_x2), vss_col, layer = "m4")),
                        ],
                    ),
                ],
            ),
        ],
    )

layout(
    interface = interface(
        ports = [
            expose(port("vdd"), contact_set(r_top, net("vdd"), only_sites = ["pos"])),
            expose(port("vss"), contact_set(r_top, net("vss"))),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(r_top, r_bot),
                right_end(r_top, r_bot),
            ],
            rows = [
                r_top := cell(cut_top()),
                r_bot := cell(cut_bot()),
            ],
        ),
    ],
    statements = [
        exact_gap(r_top, r_bot, 0),
{meets_block}    ],
)
"#
        )
    };

    // 1. Separate `meet` calls on the same private subcell row & net with disjoint `only_sites` pass planning.
    let disjoint_only = make_doc(
        r#"        meet(contact_set(r_top, net("vdd"), only_sites = ["pos"]), contact_set(r_bot, net("vdd"), only_sites = ["pos"])),
        meet(contact_set(r_top, net("vdd"), only_sites = ["neg"]), contact_set(r_bot, net("vdd"), only_sites = ["neg"])),
"#,
    );
    resolve_text(&disjoint_only, &facts)
        .unwrap_or_else(|e| panic!("disjoint private-site meets must pass Stick frontend: {e:?}"));

    // 2. Disjoint `only_sites` and `without_sites` on the same private row & net pass planning.
    let disjoint_without = make_doc(
        r#"        meet(contact_set(r_top, net("vdd"), only_sites = ["pos"]), contact_set(r_bot, net("vdd"), only_sites = ["pos"])),
        meet(contact_set(r_top, net("vdd"), without_sites = ["pos"]), contact_set(r_bot, net("vdd"), without_sites = ["pos"])),
"#,
    );
    resolve_text(&disjoint_without, &facts).unwrap_or_else(|e| {
        panic!("disjoint only_sites/without_sites private meets must pass Stick frontend: {e:?}")
    });

    // 3. Exact duplicate private-site `meet` is still rejected immediately at frontend planning.
    let duplicate = make_doc(
        r#"        meet(contact_set(r_top, net("vdd"), only_sites = ["pos"]), contact_set(r_bot, net("vdd"), only_sites = ["pos"])),
        meet(contact_set(r_top, net("vdd"), only_sites = ["pos"]), contact_set(r_bot, net("vdd"), only_sites = ["pos"])),
"#,
    );
    let errs = resolve_text(&duplicate, &facts)
        .expect_err("identical duplicate private-site meet must be rejected")
        .join("\n");
    assert!(errs.contains("meet others already"), "{errs}");
}
