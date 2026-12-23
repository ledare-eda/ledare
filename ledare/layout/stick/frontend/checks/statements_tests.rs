// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the sets that several `meet`s name.

use crate::tests::fixtures::{resolve_text, simple_facts};

#[test]
fn stick_frontend_allows_disjoint_private_pin_meets_and_rejects_duplicate_meet() {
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
            exports = [
                expose(net("vdd"), pins = {{"pos": vdd_pos, "neg": vdd_neg}}),
                expose(net("vss"), vss_col),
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
                            t1 := track(wire(net("vdd"), in_order(contacts(r_x1), vdd_pos, vdd_neg), layer = "m4")),
                            t2 := track(wire(net("vss"), in_order(contacts(r_x1), vss_col), layer = "m4")),
                        ],
                    ),
                ],
            ),
        ],
    )

def cut_bot():
    return layout(
        interface = interface(
            exports = [
                expose(net("vdd"), pins = {{"pos": vdd_pos, "neg": vdd_neg}}),
                expose(net("vss"), vss_col),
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
                            t1 := track(wire(net("vdd"), in_order(contacts(r_x2), vdd_pos, vdd_neg), layer = "m4")),
                            t2 := track(wire(net("vss"), in_order(contacts(r_x2), vss_col), layer = "m4")),
                        ],
                    ),
                ],
            ),
        ],
    )

layout(
    interface = interface(
        exports = [
            expose(port("vdd"), contact_set(r_top, net("vdd"), key = "pos")),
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

    // 1. Separate `meet` calls on the same private subcell row & net with distinct `key`s pass planning.
    let disjoint_only = make_doc(
        r#"        meet(contact_set(r_top, net("vdd"), key = "pos"), contact_set(r_bot, net("vdd"), key = "pos")),
        meet(contact_set(r_top, net("vdd"), key = "neg"), contact_set(r_bot, net("vdd"), key = "neg")),
"#,
    );
    resolve_text(&disjoint_only, &facts)
        .unwrap_or_else(|e| panic!("disjoint private-pin meets must pass Stick frontend: {e:?}"));

    // 2. Exact duplicate private-pin `meet` is still rejected immediately at frontend planning.
    let duplicate = make_doc(
        r#"        meet(contact_set(r_top, net("vdd"), key = "pos"), contact_set(r_bot, net("vdd"), key = "pos")),
        meet(contact_set(r_top, net("vdd"), key = "pos"), contact_set(r_bot, net("vdd"), key = "pos")),
"#,
    );
    let errs = resolve_text(&duplicate, &facts)
        .expect_err("identical duplicate private-pin meet must be rejected")
        .join("\n");
    assert!(errs.contains("meet others already"), "{errs}");
}
