// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of `left_to_right` against the written order.

use crate::tests::fixtures::{schema, schematic, unset};
use crate::*;

#[test]
fn reversed_left_to_right_on_foreign_vias_is_refused() {
    // Review P2 (`reversed-foreign-vias`): `left_to_right` naming foreign vias
    // against `Bound::Columns` (or transitive `Bound::End` / same-column run)
    // is refused at the authored statement, while an order restricted to a
    // layer neither endpoint carries is still accepted.
    let facts = Facts {
        module: schematic(&["a", "b", "c", "vss"]),
        devices: Default::default(),
        ports: [("vss".to_string(), Port { role: Role::Ground })].into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers {
            layers: ["m1", "m2", "m3", "m4", "m5"].map(String::from).into(),
            metals: ["m1", "m2", "m3", "m4", "m5"].map(String::from).to_vec(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    let build = |stmt: &str, label_nb_t: bool, label_far: bool| {
        let nb_t_j = if label_nb_t {
            "nb_cl_t := via(nb_cl)"
        } else {
            "nb_cl"
        };
        let far_j = if label_far {
            "far_v := via(far_m4)"
        } else {
            "far_m4"
        };
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(r0),
                right_end(r0),
            ],
            rows = [
                t_top := track(
                    wire(net(\"a\"), cm_ccr_t := via(cm_ccr), to = \"left\"),
                    wire(net(\"b\"), {nb_t_j}, to = \"left\"),
                ),
                r0 := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [
                cm_ccr := column(net(\"a\")),
                nb_cl := column(net(\"b\")),
                left_end(r1),
                right_end(r1),
                far_m4 := column(net(\"c\"), layer = \"m4\"),
            ],
            rows = [
                t_mid := track(wire(net(\"b\"), nb_cl, to = \"right\")),
                r1 := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [
                left_end(r2),
                right_end(r2),
            ],
            rows = [
                r2 := rail(net(\"vss\")),
                t_bot := track(
                    wire(net(\"a\"), cm_ccr_b := via(cm_ccr), to = \"right\"),
                    wire(net(\"c\"), {far_j}, to = \"right\"),
                ),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        top_to_bottom(cm_ccr_t, cm_ccr_b),
{stmt}    ],
)
"
        )
    };
    let run = |stmt: &str, label_nb_t: bool, label_far: bool| {
        let src = build(stmt, label_nb_t, label_far);
        let document = read(&src, &schema()).unwrap();
        let pdk = Pdk::new("gf180mcuD");
        let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
        let switches = switches(&document, &unset(), pdk);
        resolve(&document, &switches, &values, &facts)
    };

    // Direct foreign-via reversal on m3, mixed via-vs-column reversal, and m2
    // via-pad reversal are all refused against `Bound::Columns(cm_ccr, nb_cl)`.
    for stmt in [
        "        left_to_right(nb_cl_t, cm_ccr_t, layers = [\"m3\"]),\n",
        "        left_to_right(nb_cl_t, cm_ccr, layers = [\"m3\"]),\n",
        "        left_to_right(nb_cl_t, cm_ccr_t, layers = [\"m2\"]),\n",
    ] {
        let errs = run(stmt, true, false).unwrap_err();
        assert!(
            errs.iter().any(|d| d.message.contains("`nb_cl`")
                && d.message.contains("`cm_ccr`")
                && d.message.contains("against the written order")),
            "expected refusal for {stmt:?}, got {errs:?}"
        );
    }

    // On a layer that neither endpoint carries (`m5`), a list holds nothing.
    let errs = run(
        "        left_to_right(nb_cl_t, cm_ccr_t, layers = [\"m5\"]),\n",
        true,
        false,
    )
    .unwrap_err();
    assert!(
        errs.iter()
            .all(|d| d.message.contains("nothing holds `nb_cl_t` and `cm_ccr_t`")),
        "{errs:?}"
    );

    // Two vias of the same column contradict its vertical run.
    let errs = run(
        "        left_to_right(cm_ccr_t, cm_ccr_b, layers = [\"m3\"]),\n",
        false,
        false,
    )
    .unwrap_err();
    assert!(
        errs.iter()
            .any(|d| d.message.contains("same column `cm_ccr`")
                && d.message.contains("contradicts its vertical run")),
        "{errs:?}"
    );

    // Transitive `Bound::End`-forced reversal across `r1` (`cm_ccr` left of
    // `r1`, `far_m4` right of `r1`, no direct `Bound::Columns` because m3 vs m4).
    let errs = run(
        "        left_to_right(far_v, cm_ccr_t, layers = [\"m2\"]),\n",
        false,
        true,
    )
    .unwrap_err();
    assert!(
        errs.iter().any(|d| d.message.contains("`far_m4`")
            && d.message.contains("`cm_ccr`")
            && d.message.contains("bound order of `columns`")),
        "{errs:?}"
    );
}

#[test]
fn shared_cell_pin_reversed_explicit_chain_passes_frontend() {
    // Re-review P2 (`wide-shared-pin-cycle`): two m3 columns (`up`, `down`)
    // leaving one wide cell pin in opposite directions take no `left_to_right(up,
    // down)` in expansion (`runs_meet_joined`), so multi-statement `left_to_right`
    // cycle detection lives in expansion's exact emitted-graph check rather
    // than the front end, letting `down < middle < up` pass `resolve`.
    let facts = Facts {
        module: schematic(&["bias"]),
        devices: [(
            "XK".to_string(),
            Device {
                kind: DeviceKind::Instance,
                terminals: [("p".to_string(), "bias".to_string())].into(),
            },
        )]
        .into(),
        ports: [("bias".to_string(), Port { role: Role::Signal })].into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers {
            layers: ["m1", "m2", "m3", "m4"].map(String::from).into(),
            metals: ["m1", "m2", "m3", "m4"].map(String::from).to_vec(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    let src = "layout(
    frames = [
        frame(
            columns = [
                feed := column(net(\"bias\"), to = \"top\"),
                left_end(strips),
                up := column(net(\"bias\")),
                middle := column(net(\"bias\")),
                down := column(net(\"bias\"), to = \"bottom\"),
                right_end(strips),
            ],
            rows = [
                high := track(wire(net(\"bias\"), feed, middle, layer = \"m3\")),
                low := track(wire(net(\"bias\"), feed, up, layer = \"m3\")),
                strips := cell(part(\"XK\")),
            ],
            straps = [
                strap(net(\"bias\"), among(contacts(strips), up, down), layer = \"m3\"),
            ],
        ),
    ],
    statements = [
        left_to_right(down, middle, up),
    ],
)
";
    let document = read(src, &schema()).unwrap();
    let pdk = Pdk::new("gf180mcuD");
    let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
    let switches = switches(&document, &unset(), pdk);
    assert!(
        resolve(&document, &switches, &values, &facts).is_ok(),
        "valid chain down < middle < up across a shared cell pin must pass front-end check"
    );
}
