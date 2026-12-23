// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of a subcell that is its own image top to bottom under a
//! whole-frame `mirror_y`, and of what may place it so.

use crate::tests::fixtures::{capped_facts, pair_facts, resolved_with, schematic};
use crate::*;

/// A subcell, holding a row with a `|` between two rows of a capacitor,
/// under `symmetry`, which its block calls alone.
fn capped_subcell(symmetry: &str) -> String {
    format!(
        "def half():
    return layout(
        frames = [
            frame(
                columns = [
                    left_end(c1, row_m, low, c2),
                    right_end(c1, row_m, low, c2),
                ],
                rows = [
                    c1 := capacitors(\"C1\", contacts = \"right\"),
                    row_m := row(
                        \"M1 | M2\",
                        below = [t := track(wire(net(\"tail\"), contacts(row_m)))],
                        sd = \"up\",
                    ),
                    low := rail(net(\"vss\")),
                    c2 := capacitors(\"C2\", contacts = \"right\"),
                ],
{symmetry}            ),
        ],
        interface = interface(
            ports = [
                expose(port(\"vss\"), low),
            ],
        ),
    )


layout(
    frames = [
        frame(
            columns = [
                left_end(s),
                right_end(s),
            ],
            rows = [
                s := cell(half()),
            ],
        ),
    ],
)
"
    )
}

#[test]
fn a_subcell_pictures_rows_of_a_capacitor_only_under_whole_frame_mirror_y() {
    // Under a whole-frame `mirror_y`, the subcell carries `top_to_bottom = true`
    // and records its top-to-bottom paired capacitors in `top_to_bottom_devices`.
    let whole = "                symmetry = [mirror_y(nets = schematic())],\n";
    let ok = resolved_with(&capped_subcell(whole), &capped_facts()).unwrap();
    let half = ok.subcells.iter().find(|s| s.name == "half").expect("half");
    assert!(half.part.top_to_bottom);
    assert_eq!(half.part.top_to_bottom_devices, ["C1", "C2"]);

    // Scoped `mirror_y(within = ...)` and `half_turn` without a whole-frame
    // `mirror_y` are still refused in a subcell.
    for (stmt, kind) in [
        (
            "                symmetry = [mirror_y(nets = schematic(), within = [c1, c2])],\n",
            "mirror_y",
        ),
        (
            "                symmetry = [half_turn(nets = schematic())],\n",
            "half_turn",
        ),
    ] {
        let refused = resolved_with(&capped_subcell(stmt), &capped_facts()).unwrap_err();
        let expected = format!(
            "this `{kind}` makes the rows of a capacitor `c1` and `c2` each other's images in a \
             subcell without a whole-frame `mirror_y`"
        );
        assert!(
            refused.iter().any(|m| m.contains(&expected)),
            "{stmt}: {refused:?}"
        );
    }

    // A half turn about two contacts pictures no pair, nor does the
    // subcell without a statement: neither is refused so.
    for symmetry in [
        "",
        "                symmetry = [half_turn(nets = schematic(), about = [contact_set(c1, net(\"outn\")), contact_set(c2, net(\"outp\"))])],\n",
    ] {
        let found = resolved_with(&capped_subcell(symmetry), &capped_facts());
        if let Err(messages) = &found {
            assert!(
                !messages
                    .iter()
                    .any(|m| m.contains("in a subcell without a whole-frame")),
                "{messages:?}"
            );
        }
    }
    let plain = resolved_with(&capped_subcell(""), &capped_facts());
    assert!(
        plain.is_ok(),
        "a subcell of the same rows and no statement resolves as before: {plain:?}"
    );
}

#[test]
fn top_to_bottom_only_subcell_sets_part_fields_and_composes_across_levels() {
    // A `mirror_y`-only transistor-pair subcell (no `|`) carries `axis = false`,
    // `top_to_bottom = true`, and passes `cuts::Tree::check`, while a quarter
    // turn is still refused; and an outer subcell calling it inherits
    // `top_to_bottom = true` (and carries its devices in `top_to_bottom_devices`
    // so a vertical `M0 | M0` in `outer` doesn't conflate axes).
    let mut facts = pair_facts();
    facts.module = schematic(&["outn", "outp", "inp", "inn", "tail", "bias", "vss"]);
    for port in ["outn", "outp", "inp", "inn", "bias"] {
        facts
            .ports
            .insert(port.to_string(), Port { role: Role::Signal });
    }
    facts.pairs.push(("M1".to_string(), "M2".to_string()));
    facts.images = [
        ("inp", "inn"),
        ("inn", "inp"),
        ("outn", "outp"),
        ("outp", "outn"),
    ]
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .into();
    facts.devices.insert(
        "M0".to_string(),
        Device {
            kind: DeviceKind::Mosfet,
            terminals: [("d", "tail"), ("g", "bias"), ("s", "vss"), ("b", "vss")]
                .map(|(t, n)| (t.to_string(), n.to_string()))
                .into(),
        },
    );
    let diagram = "def core():
    return layout(
        frames = [
            frame(
                columns = [left_end(upper, tie, lower), right_end(upper, tie, lower)],
                rows = [
                    upper := row(
                        \"M1\",
                        above = [t_outn := track(w_outn := wire(net(\"outn\"), contacts(upper)))],
                        below = [t_inp := track(w_inp := wire(net(\"inp\"), gate(upper)))],
                        sd = \"up\",
                    ),
                    tie := rail(net(\"vss\")),
                    lower := row(
                        \"M2\",
                        above = [t_inn := track(w_inn := wire(net(\"inn\"), gate(lower)))],
                        below = [t_outp := track(w_outp := wire(net(\"outp\"), contacts(lower)))],
                        sd = \"down\",
                    ),
                ],
                straps = [
                    s_tail := strap(net(\"tail\"), contacts(upper), contacts(lower)),
                ],
                symmetry = [mirror_y(nets = schematic())],
            ),
        ],
        interface = interface(
            ports = [
                expose(port(\"outn\"), w_outn),
                expose(port(\"inp\"), w_inp),
                expose(port(\"vss\"), tie),
                expose(port(\"inn\"), w_inn),
                expose(port(\"outp\"), w_outp),
                expose(port(\"tail\"), s_tail),
            ],
        ),
    )


def stage():
    return layout(
        frames = [
            frame(
                columns = [left_end(s, tail_m), right_end(s, tail_m)],
                rows = [
                    s := cell(core()),
                    tail_m := row(
                        \"M0 | M0\",
                        below = [t_bias := track(w_bias := wire(net(\"bias\"), gate(tail_m)))],
                        sd = \"down\",
                    ),
                ],
            ),
        ],
        interface = interface(
            ports = [
                expose(port(\"bias\"), w_bias),
                expose(port(\"outn\"), contact_set(s, net(\"outn\"))),
                expose(port(\"inp\"), contact_set(s, net(\"inp\"))),
                expose(port(\"vss\"), contact_set(s, net(\"vss\"))),
                expose(port(\"inn\"), contact_set(s, net(\"inn\"))),
                expose(port(\"outp\"), contact_set(s, net(\"outp\"))),
            ],
        ),
    )


layout(
    frames = [
        frame(
            columns = [left_end(o), right_end(o)],
            rows = [o := cell(stage())],
        ),
    ],
    interface = interface(
        ports = [
            expose(port(\"bias\"), contact_set(o, net(\"bias\"))),
            expose(port(\"outn\"), contact_set(o, net(\"outn\"))),
            expose(port(\"inp\"), contact_set(o, net(\"inp\"))),
            expose(port(\"vss\"), contact_set(o, net(\"vss\"))),
            expose(port(\"inn\"), contact_set(o, net(\"inn\"))),
            expose(port(\"outp\"), contact_set(o, net(\"outp\"))),
        ],
    ),
)
";
    let variant = resolved_with(diagram, &facts).unwrap();
    let core = variant
        .subcells
        .iter()
        .find(|s| s.name == "core")
        .expect("core");
    let stage = variant
        .subcells
        .iter()
        .find(|s| s.name == "stage")
        .expect("stage");
    assert!(!core.part.axis);
    assert!(core.part.top_to_bottom);
    assert_eq!(core.part.top_to_bottom_devices, ["M1", "M2"]);
    assert!(stage.part.axis);
    assert!(!stage.part.top_to_bottom);
    assert_eq!(stage.part.top_to_bottom_devices, ["M1", "M2"]);

    // Turning the `mirror_y`-only paired subcell a quarter is still refused.
    let turned = diagram.replace("s := cell(core()),", "s := cell(core(), turned = 90),");
    let errs = resolved_with(&turned, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("the subcell `core` is turned 90, but draws a pair")),
        "{errs:?}"
    );
}

#[test]
fn top_to_bottom_refuses_unmirrored_mos_borrowed_flag_and_wrapper_without_own_axis() {
    let mut facts = pair_facts();
    facts.module = schematic(&["outn", "outp", "inp", "inn", "tail", "bias", "vss"]);
    for port in ["outn", "outp", "inp", "inn", "bias"] {
        facts
            .ports
            .insert(port.to_string(), Port { role: Role::Signal });
    }
    facts.pairs.push(("M1".to_string(), "M2".to_string()));
    facts.images = [
        ("inp", "inn"),
        ("inn", "inp"),
        ("outn", "outp"),
        ("outp", "outn"),
    ]
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .into();
    facts.devices.insert(
        "M0".to_string(),
        Device {
            kind: DeviceKind::Mosfet,
            terminals: [("d", "tail"), ("g", "bias"), ("s", "vss"), ("b", "vss")]
                .map(|(t, n)| (t.to_string(), n.to_string()))
                .into(),
        },
    );

    // 1. A Stick subcell with `M1 / M2` side by side in one row under a
    //    whole-frame `mirror_y` (not pairing two distinct rows) gets no credit
    //    in `top_to_bottom_devices` and is refused.
    let side_by_side = "def core():
    return layout(
        frames = [
            frame(
                columns = [left_end(top, pair, bottom), right_end(top, pair, bottom)],
                rows = [
                    top := rail(net(\"vss\")),
                    pair := row(
                        \"M1 / M2\",
                        above = [t_out := track(w_outn := wire(net(\"outn\"), contacts(pair)), w_outp := wire(net(\"outp\"), contacts(pair)))],
                        below = [t_in := track(w_inp := wire(net(\"inp\"), gate(pair)), w_inn := wire(net(\"inn\"), gate(pair)))],
                        sd = \"up\",
                    ),
                    bottom := rail(net(\"vss\")),
                ],
                straps = [
                    s_tail := strap(net(\"tail\"), contacts(pair)),
                ],
                symmetry = [mirror_y()],
            ),
        ],
        interface = interface(
            ports = [
                expose(port(\"vss\"), top),
                expose(port(\"outn\"), w_outn),
                expose(port(\"outp\"), w_outp),
                expose(port(\"inp\"), w_inp),
                expose(port(\"inn\"), w_inn),
                expose(port(\"tail\"), s_tail),
            ],
        ),
    )


layout(
    frames = [
        frame(
            columns = [left_end(s, tail_m), right_end(s, tail_m)],
            rows = [
                s := cell(core()),
                tail_m := row(\"M0\", below = [t_bias := track(w_bias := wire(net(\"bias\"), gate(tail_m)))], sd = \"down\"),
            ],
        ),
    ],
    interface = interface(
        ports = [
            expose(port(\"bias\"), w_bias),
            expose(port(\"vss\"), contact_set(s, net(\"vss\"))),
            expose(port(\"outn\"), contact_set(s, net(\"outn\"))),
            expose(port(\"outp\"), contact_set(s, net(\"outp\"))),
            expose(port(\"inp\"), contact_set(s, net(\"inp\"))),
            expose(port(\"inn\"), contact_set(s, net(\"inn\"))),
        ],
    ),
)
";
    let errs = resolved_with(side_by_side, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m
                .contains("the subcell `core` draws the pair \"M1\" and \"M2\", but has no axis")),
        "{errs:?}"
    );

    // 2. A wrapper placing a rail-only `mirror_y` subcell alongside an
    //    unmirrored `M1 / M2` row inherits neither `top_to_bottom` nor pair
    //    credit and is refused.
    let borrowed = "def tie():
    return layout(
        frames = [
            frame(
                columns = [left_end(ground), right_end(ground)],
                rows = [ground := rail(net(\"vss\"))],
                symmetry = [mirror_y()],
            ),
        ],
        interface = interface(
            ports = [
                expose(port(\"vss\"), ground),
            ],
        ),
    )


def core():
    return layout(
        frames = [
            frame(
                columns = [left_end(b, pair), right_end(b, pair)],
                rows = [
                    b := cell(tie()),
                    pair := row(
                        \"M1 / M2\",
                        above = [t_out := track(w_outn := wire(net(\"outn\"), contacts(pair)), w_outp := wire(net(\"outp\"), contacts(pair)))],
                        below = [t_in := track(w_inp := wire(net(\"inp\"), gate(pair)), w_inn := wire(net(\"inn\"), gate(pair)))],
                        sd = \"up\",
                    ),
                ],
                straps = [
                    s_tail := strap(net(\"tail\"), contacts(pair)),
                ],
            ),
        ],
        interface = interface(
            ports = [
                expose(port(\"vss\"), contact_set(b, net(\"vss\"))),
                expose(port(\"outn\"), w_outn),
                expose(port(\"outp\"), w_outp),
                expose(port(\"inp\"), w_inp),
                expose(port(\"inn\"), w_inn),
                expose(port(\"tail\"), s_tail),
            ],
        ),
    )


layout(
    frames = [
        frame(
            columns = [left_end(s, tail_m), right_end(s, tail_m)],
            rows = [
                s := cell(core()),
                tail_m := row(\"M0\", below = [t_bias := track(w_bias := wire(net(\"bias\"), gate(tail_m)))], sd = \"down\"),
            ],
        ),
    ],
    interface = interface(
        ports = [
            expose(port(\"bias\"), w_bias),
            expose(port(\"vss\"), contact_set(s, net(\"vss\"))),
            expose(port(\"outn\"), contact_set(s, net(\"outn\"))),
            expose(port(\"outp\"), contact_set(s, net(\"outp\"))),
            expose(port(\"inp\"), contact_set(s, net(\"inp\"))),
            expose(port(\"inn\"), contact_set(s, net(\"inn\"))),
        ],
    ),
)
";
    let errs = resolved_with(borrowed, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m
                .contains("the subcell `core` draws the pair \"M1\" and \"M2\", but has no axis")),
        "{errs:?}"
    );

    // 3. A wrapper around a `mirror_y` subcell without its own `mirror_y(axis = inner)`
    //    carries `top_to_bottom = false`, so a parent frame relying on
    //    `mirror_y(axis = stage)` is refused at the front end; adding
    //    `mirror_y(axis = inner)` in the wrapper passes.
    let nested_wrapper = |wrapper_sym: &str| {
        format!(
            "def core():
    return layout(
        frames = [
            frame(
                columns = [left_end(upper, tie, lower), right_end(upper, tie, lower)],
                rows = [
                    upper := row(
                        \"M1\",
                        above = [t_outn := track(w_outn := wire(net(\"outn\"), contacts(upper)))],
                        below = [t_inp := track(w_inp := wire(net(\"inp\"), gate(upper)))],
                        sd = \"up\",
                    ),
                    tie := rail(net(\"vss\")),
                    lower := row(
                        \"M2\",
                        above = [t_inn := track(w_inn := wire(net(\"inn\"), gate(lower)))],
                        below = [t_outp := track(w_outp := wire(net(\"outp\"), contacts(lower)))],
                        sd = \"down\",
                    ),
                ],
                straps = [
                    s_tail := strap(net(\"tail\"), contacts(upper), contacts(lower)),
                ],
                symmetry = [mirror_y(nets = schematic())],
            ),
        ],
        interface = interface(
            ports = [
                expose(port(\"outn\"), w_outn),
                expose(port(\"inp\"), w_inp),
                expose(port(\"vss\"), tie),
                expose(port(\"inn\"), w_inn),
                expose(port(\"outp\"), w_outp),
                expose(port(\"tail\"), s_tail),
            ],
        ),
    )


def wrapper():
    return layout(
        frames = [
            frame(
                columns = [left_end(inner), right_end(inner)],
                rows = [inner := cell(core())],
{wrapper_sym}            ),
        ],
        interface = interface(
            ports = [
                expose(port(\"outn\"), contact_set(inner, net(\"outn\"))),
                expose(port(\"inp\"), contact_set(inner, net(\"inp\"))),
                expose(port(\"vss\"), contact_set(inner, net(\"vss\"))),
                expose(port(\"inn\"), contact_set(inner, net(\"inn\"))),
                expose(port(\"outp\"), contact_set(inner, net(\"outp\"))),
                expose(port(\"tail\"), contact_set(inner, net(\"tail\"))),
            ],
        ),
    )


layout(
    frames = [
        frame(
            columns = [left_end(stage), right_end(stage)],
            rows = [stage := cell(wrapper())],
            symmetry = [mirror_y(axis = stage)],
        ),
        frame(
            columns = [left_end(tail_m), right_end(tail_m)],
            rows = [
                tail_m := row(\"M0\", below = [t_bias := track(w_bias := wire(net(\"bias\"), gate(tail_m)))], sd = \"down\"),
            ],
        ),
    ],
    align = \"bottom\",
    interface = interface(
        ports = [
            expose(port(\"bias\"), w_bias),
            expose(port(\"outn\"), contact_set(stage, net(\"outn\"))),
            expose(port(\"inp\"), contact_set(stage, net(\"inp\"))),
            expose(port(\"vss\"), contact_set(stage, net(\"vss\"))),
            expose(port(\"inn\"), contact_set(stage, net(\"inn\"))),
            expose(port(\"outp\"), contact_set(stage, net(\"outp\"))),
        ],
    ),
)
"
        )
    };
    let errs = resolved_with(&nested_wrapper(""), &facts).unwrap_err();
    assert!(
        errs.iter().any(|m| m.contains(
            "`stage` places the subcell `wrapper`, whose own layout has no whole-frame `mirror_y`"
        )),
        "{errs:?}"
    );
    let ok = resolved_with(
        &nested_wrapper("                symmetry = [mirror_y(axis = inner)],\n"),
        &facts,
    )
    .unwrap();
    let wrapper = ok
        .subcells
        .iter()
        .find(|s| s.name == "wrapper")
        .expect("wrapper");
    assert!(wrapper.part.top_to_bottom);
    assert_eq!(wrapper.part.top_to_bottom_devices, ["M1", "M2"]);
}

#[test]
fn subcell_top_to_bottom_devices_defers_diffusion_to_geometry_excludes_instances_and_tracks_l2r() {
    let make_dev = |kind: DeviceKind, terminals: &[(&str, &str)]| Device {
        kind,
        terminals: terminals
            .iter()
            .map(|(t, n)| ((*t).to_string(), (*n).to_string()))
            .collect(),
    };
    let empty_metal: std::collections::BTreeMap<String, String> = Default::default();
    let add_images = |f: &mut Facts| {
        f.images = [
            ("inp", "inn"),
            ("inn", "inp"),
            ("outn", "outp"),
            ("outp", "outn"),
        ]
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .into();
    };

    // 1. Equivalent diffusion syntax (`L1 . M1 . R1` over `L2 M2 R2`):
    //    the front end does not reject on syntactic marks, leaving diffusion
    //    sharing equivalence to placed geometry
    //    (`rows/native/images.rs::check_transistor_images`).
    let mut diff_facts = pair_facts();
    add_images(&mut diff_facts);
    let nmos = |d: &str, g: &str| {
        make_dev(
            DeviceKind::Mosfet,
            &[("d", d), ("g", g), ("s", "vss"), ("b", "vss")],
        )
    };
    for (name, g) in [("L1", "inp"), ("R1", "inp"), ("L2", "inn"), ("R2", "inn")] {
        diff_facts.devices.insert(name.into(), nmos("vss", g));
    }
    diff_facts.pairs.push(("M1".into(), "M2".into()));
    diff_facts.pairs.push(("L1".into(), "L2".into()));
    diff_facts.pairs.push(("R1".into(), "R2".into()));
    let diff_text = "layout(
    frames = [
        frame(
            columns = [
                vss_a := column(net(\"vss\")),
                left_end(upper, tie, lower),
                right_end(upper, tie, lower),
            ],
            rows = [
                t_on := track(w_on := wire(net(\"outn\"), contacts(upper), to = \"left\")),
                upper := row(\"L1 . M1 . R1\", sd = \"up\"),
                t_gp := track(w_gp := wire(net(\"inp\"), gate(upper), to = \"left\")),
                tie := rail(net(\"vss\"), vss_a),
                t_gn := track(w_gn := wire(net(\"inn\"), gate(lower), to = \"left\")),
                lower := row(\"L2 M2 R2\", sd = \"down\"),
                t_op := track(w_op := wire(net(\"outp\"), contacts(lower), to = \"left\")),
            ],
            symmetry = [
                mirror_y(nets = schematic()),
            ],
        ),
    ],
    interface = interface(
        ports = [
            expose(port(\"outn\"), w_on),
            expose(port(\"inp\"), w_gp),
            expose(port(\"vss\"), tie),
            expose(port(\"inn\"), w_gn),
            expose(port(\"outp\"), w_op),
        ],
    ),
)
";
    let v_diff = resolved_with(diff_text, &diff_facts).unwrap();
    let part_diff = Part::of("pair", &v_diff, &[], &diff_facts, &empty_metal);
    assert!(part_diff.top_to_bottom);
    assert_eq!(
        part_diff.top_to_bottom_devices,
        vec!["L1", "L2", "M1", "M2", "R1", "R2"],
        "equivalent diffusion syntax must pass front end to placed-geometry check"
    );

    // 2. Non-subcell instance rows (`cell(part("X1"))` over `cell(part("X2"))`): narrowed
    //    to keep vertical `|` rule, so `top_to_bottom_devices` stays empty.
    let mut inst_facts = pair_facts();
    add_images(&mut inst_facts);
    inst_facts.devices.insert(
        "X1".into(),
        make_dev(
            DeviceKind::Instance,
            &[("in", "inp"), ("out", "outn"), ("vss", "vss")],
        ),
    );
    inst_facts.devices.insert(
        "X2".into(),
        make_dev(
            DeviceKind::Instance,
            &[("in", "inn"), ("out", "outp"), ("vss", "vss")],
        ),
    );
    inst_facts.pairs.push(("X1".into(), "X2".into()));
    let inst_text = "layout(
    frames = [
        frame(
            columns = [
                vss_a := column(net(\"vss\")),
                left_end(upper, tie, lower),
                right_end(upper, tie, lower),
            ],
            rows = [
                t_on := track(w_on := wire(net(\"outn\"), contacts(upper), to = \"left\")),
                upper := cell(part(\"X1\")),
                t_gp := track(w_gp := wire(net(\"inp\"), contacts(upper), to = \"left\")),
                tie := rail(net(\"vss\"), vss_a),
                t_gn := track(w_gn := wire(net(\"inn\"), contacts(lower), to = \"left\")),
                lower := cell(part(\"X2\")),
                t_op := track(w_op := wire(net(\"outp\"), contacts(lower), to = \"left\")),
            ],
            symmetry = [
                mirror_y(nets = schematic()),
            ],
        ),
    ],
    interface = interface(
        ports = [
            expose(port(\"outn\"), w_on),
            expose(port(\"inp\"), w_gp),
            expose(port(\"vss\"), tie),
            expose(port(\"inn\"), w_gn),
            expose(port(\"outp\"), w_op),
        ],
    ),
)
";
    let v_inst = resolved_with(inst_text, &inst_facts).unwrap();
    let part_inst = Part::of("stages", &v_inst, &[], &inst_facts, &empty_metal);
    assert!(
        part_inst.top_to_bottom_devices.is_empty(),
        "instance rows must not earn top_to_bottom_devices credit: {:?}",
        part_inst.top_to_bottom_devices
    );

    // 3. Pair mirrored BOTH ways (`C1 | C2` over `C2 | C1` under `mirror_y`)
    //    populates BOTH `left_to_right_devices` AND `top_to_bottom_devices`.
    let mut cap_facts = pair_facts();
    add_images(&mut cap_facts);
    cap_facts.devices.insert(
        "C1".into(),
        make_dev(DeviceKind::Capacitor, &[("a", "outn"), ("b", "vss")]),
    );
    cap_facts.devices.insert(
        "C2".into(),
        make_dev(DeviceKind::Capacitor, &[("a", "outp"), ("b", "vss")]),
    );
    cap_facts.pairs.push(("C1".into(), "C2".into()));
    let unit_cap = cuts::Capacitor {
        multiplier: 2,
        square: true,
    };
    cap_facts.capacitors.insert("C1".into(), unit_cap);
    cap_facts.capacitors.insert("C2".into(), unit_cap);
    let dual_text = "layout(
    frames = [
        frame(
            columns = [
                vss_a := column(net(\"vss\")),
                left_end(upper, tie, lower),
                right_end(upper, tie, lower),
            ],
            rows = [
                upper := capacitor_units(\"C1 | C2\", legs = \"up\"),
                tie := rail(net(\"vss\"), vss_a),
                lower := capacitor_units(\"C2 | C1\", legs = \"down\"),
            ],
            symmetry = [
                mirror_y(nets = schematic()),
            ],
        ),
    ],
    interface = interface(
        ports = [
            expose(port(\"vss\"), tie),
        ],
    ),
)
";
    let v_dual = resolved_with(dual_text, &cap_facts).unwrap();
    let part_dual = Part::of("caps", &v_dual, &[], &cap_facts, &empty_metal);
    assert!(part_dual.axis);
    assert!(part_dual.top_to_bottom);
    assert_eq!(part_dual.left_to_right_devices, vec!["C1", "C2"]);
    assert_eq!(part_dual.top_to_bottom_devices, vec!["C1", "C2"]);

    // 4. Borrowed vertical axis: `M0 | M0` beside unmirrored `M1 / M2` sets
    //    `axis = true` with empty `left_to_right_devices`.
    let mut borrowed_facts = pair_facts();
    borrowed_facts.devices.insert(
        "M0".into(),
        make_dev(
            DeviceKind::Mosfet,
            &[("d", "vss"), ("g", "vss"), ("s", "vss"), ("b", "vss")],
        ),
    );
    borrowed_facts.pairs.push(("M1".into(), "M2".into()));
    let borrowed_text = "layout(
    frames = [
        frame(
            columns = [
                vss_a := column(net(\"vss\")),
                left_end(tie, pair_row, ground),
                right_end(tie, pair_row, ground),
            ],
            rows = [
                tie := row(\"M0 | M0\", sd = \"up\"),
                pair_row := row(\"M1 / M2\", sd = \"up\"),
                ground := rail(net(\"vss\"), vss_a),
            ],
        ),
    ],
    interface = interface(
        ports = [
            expose(port(\"vss\"), ground),
        ],
    ),
)
";
    let v_borrowed = resolved_with(borrowed_text, &borrowed_facts).unwrap();
    let part_borrowed = Part::of("core", &v_borrowed, &[], &borrowed_facts, &empty_metal);
    assert!(part_borrowed.axis);
    assert!(
        part_borrowed.left_to_right_devices.is_empty(),
        "unmirrored M1 / M2 beside M0 | M0 must not earn left_to_right_devices: {:?}",
        part_borrowed.left_to_right_devices
    );
}
