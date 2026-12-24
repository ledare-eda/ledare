// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of `left_to_right` statements against the left-to-right orders that the
//! text binds, and against each other.

use std::sync::Arc;

use buffa::Message;
use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::Package;
use expansion_rust_proto::ledare::stick::Expanded;
use pdk_rust_proto::ledare::Pdk as PdkDescriptor;
use stick_frontend::{
    DescriptorPool, DynamicMessage, Facts, Pdk, PdkLayers, Schema, evaluate, read, resolve,
    switches,
};

use crate::expand::fixtures::{MESSAGE, closed, expanded, runfile};

#[test]
fn combined_bound_and_explicit_left_to_right_cycles_are_refused_in_expansion() {
    // 1. Re-review P3 (`cycle-both`, `cycle-first`, `cycle-second`): two
    //    explicit `left_to_right` statements bridging a non-splitting local column
    //    `local_probe` reverse `Bound::Columns(cm_ccr, nb_cl)`. Either
    //    statement alone expands cleanly; both together are refused by
    //    expansion's combined-graph cycle check, reporting both authored
    //    statements.
    let make_local = |stmts: &str, label_nb_t: bool| {
        let nb_t = if label_nb_t {
            "nb_cl_t := via(nb_cl)"
        } else {
            "nb_cl"
        };
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(tail, ground),
                right_end(tail, ground),
            ],
            rows = [
                t_top := track(
                    wire(net(\"tail\"), contacts(tail), cm_ccr_t := via(cm_ccr)),
                    wire(net(\"outn\"), {nb_t}, to = \"left\"),
                ),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [
                cm_ccr := column(net(\"tail\")),
                nb_cl := column(net(\"outn\")),
                local_probe := column(net(\"bias\")),
                left_end(pair, mid_vss),
                right_end(pair, mid_vss),
            ],
            rows = [
                t_mid := track(wire(net(\"outn\"), contacts(pair), nb_cl_m := via(nb_cl))),
                t_loc := track(wire(net(\"bias\"), local_v := via(local_probe), to = \"right\")),
                pair := row(\"M1 | M2\", sd = \"up\"),
                mid_vss := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [
                left_end(roof, load),
                right_end(roof, load),
            ],
            rows = [
                roof := rail(net(\"vdd\")),
                load := row(\"M3 | M4\", sd = \"down\"),
                t_bot := track(wire(net(\"tail\"), cm_ccr_b := via(cm_ccr), to = \"right\")),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        top_to_bottom(cm_ccr_t, cm_ccr_b),
        top_to_bottom(nb_cl_t, nb_cl_m),
        top_to_bottom(cm_ccr_b, local_v, layers = [\"m3\"]),
{stmts}    ],
)
"
        )
    };
    let ok_local_1 = expanded(&make_local(
        "        left_to_right(nb_cl_t, local_v, layers = [\"m3\"]),\n",
        true,
    ));
    assert!(
        ok_local_1.is_ok(),
        "single explicit left_to_right #1 (local) should expand: {ok_local_1:?}"
    );
    let ok_local_2 = expanded(&make_local(
        "        left_to_right(local_v, cm_ccr_t, layers = [\"m3\"]),\n",
        true,
    ));
    assert!(
        ok_local_2.is_ok(),
        "single explicit left_to_right #2 (local) should expand: {ok_local_2:?}"
    );
    let errs_local = expanded(&make_local(
        "        left_to_right(nb_cl_t, local_v, layers = [\"m3\"]),\n\
         \x20       left_to_right(local_v, cm_ccr_t, layers = [\"m2\", \"m3\"]),\n",
        true,
    ))
    .unwrap_err();
    assert_eq!(
        errs_local.len(),
        2,
        "expected both local-probe cycle statements: {errs_local:?}"
    );
    assert!(
        errs_local.iter().all(
            |m| m.contains("left-to-right cycle") && m.contains("left_to_right(cm_ccr, nb_cl)")
        ),
        "{errs_local:?}"
    );

    // 2. Re-review P3 (`cycle-real-outp_cc_t`): a cross-frame column `mid`
    //    with a flush cell pin and 3 stations bridges two explicit `left_to_right`
    //    statements that together reverse the bound `left_to_right(cm_ccr, nb_cl)`
    //    order. Either explicit `left_to_right` alone expands cleanly; both together
    //    are refused by expansion's combined-graph cycle check, reporting both
    //    authored statements.
    let make = |stmts: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(tail, ground),
                right_end(tail, ground),
            ],
            rows = [
                t_top := track(
                    wire(net(\"tail\"), contacts(tail), cm_ccr_t := via(cm_ccr)),
                    wire(net(\"outn\"), nb_cl_t := via(nb_cl), to = \"left\"),
                    wire(net(\"mid\"), mid_t := via(mid), to = \"right\"),
                ),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [
                cm_ccr := column(net(\"tail\")),
                nb_cl := column(net(\"outn\")),
                left_end(pair, mid_vss),
                right_end(pair, mid_vss),
            ],
            rows = [
                t_mid := track(wire(net(\"outn\"), contacts(pair), nb_cl_m := via(nb_cl))),
                pair := row(\"M1 | M2\", sd = \"up\"),
                mid_vss := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [
                left_end(strips),
                mid := column(net(\"mid\"), to = \"top\", centred_on = contact_set(strips, net(\"mid\"))),
                right_end(strips),
            ],
            rows = [
                strips := cell(part(\"XV\")),
                t_bot := track(wire(net(\"tail\"), cm_ccr_b := via(cm_ccr), to = \"right\")),
            ],
            straps = [
                strap(net(\"mid\"), among(contacts(strips), mid_p := via(mid)), layer = \"m3\"),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        top_to_bottom(cm_ccr_t, cm_ccr_b),
        top_to_bottom(nb_cl_t, nb_cl_m),
        top_to_bottom(mid_t, mid_p),
{stmts}    ],
)
"
        )
    };

    // Either statement alone expands cleanly.
    let ok1 = expanded(&make(
        "        left_to_right(nb_cl_t, mid_t, layers = [\"m3\"]),\n",
    ));
    assert!(
        ok1.is_ok(),
        "single explicit left_to_right #1 should expand: {ok1:?}"
    );
    let ok2 = expanded(&make(
        "        left_to_right(mid_t, cm_ccr_t, layers = [\"m3\"]),\n",
    ));
    assert!(
        ok2.is_ok(),
        "single explicit left_to_right #2 should expand: {ok2:?}"
    );

    // Both together form `cm_ccr < nb_cl < mid < cm_ccr`, refused at both
    // authored statements in expansion.
    let errs = expanded(&make(
        "        left_to_right(nb_cl_t, mid_t, layers = [\"m3\"]),\n\
         \x20       left_to_right(mid_t, cm_ccr_t, layers = [\"m2\", \"m3\"]),\n",
    ))
    .unwrap_err();
    assert_eq!(errs.len(), 2, "expected both cycle statements: {errs:?}");
    assert!(
        errs.iter().all(
            |m| m.contains("left-to-right cycle") && m.contains("left_to_right(cm_ccr, nb_cl)")
        ),
        "{errs:?}"
    );

    // As one list, the front end sees its first and last item against the
    // written order.
    let errs = expanded(&make(
        "        left_to_right(nb_cl_t, mid_t, cm_ccr_t, layers = [\"m3\"]),\n",
    ))
    .unwrap_err();
    assert!(
        errs.len() == 1
            && errs[0].contains("`nb_cl` stands right of `cm_ccr`")
            && errs[0].contains("against the written order"),
        "{errs:?}"
    );

    // 3. Re-review P2 (`wide-shared-pin-cycle`): two m3 columns leaving one
    //    wide cell pin in opposite directions take no bound `left_to_right(up, down)`
    //    order (`runs_meet_joined`), so `left_to_right(down, middle, up)`
    //    expands cleanly with no false cycle.
    let shared_pin_chain = "layout(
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
    let exp = expanded(shared_pin_chain)
        .unwrap_or_else(|errs| panic!("shared-pin reversed chain should expand: {errs:?}"));
    closed(&exp);
    let graph = exp.graph.as_option().expect("graph");
    assert!(
        !graph
            .orders
            .iter()
            .any(|o| o.label == "left_to_right(up, down)")
    );
    assert!(
        graph
            .orders
            .iter()
            .any(|o| o.label.starts_with("left_to_right(down, middle) in "))
    );
    assert!(
        graph
            .orders
            .iter()
            .any(|o| o.label.starts_with("left_to_right(middle, up) in "))
    );
}

#[test]
fn reversed_left_to_right_across_cells_pins_refuses_crossed_and_keeps_disjoint() {
    // Helper returning raw diagnostics with source spans from expansion so we
    // verify conflicts are reported at the authored `left_to_right` statement.
    let expand_diagnostics = |text: &str| -> Result<Expanded, Vec<stick_frontend::Diagnostic>> {
        let pool =
            Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
        let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
        let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
        let circuit = runfile("FIXTURE_CIRCUIT");
        let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
            .unwrap()
            .without_port_pin_check();
        let pdk = Pdk::new("gf180mcuD");
        let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk))?;
        let document = read(text, &schema)?;
        let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
        let values = evaluate(&document, &parameters, pdk.clone())?;
        let switches = switches(&document, &parameters, pdk);
        let variant = resolve(&document, &switches, &values, &facts)?;
        let declarations = crate::declarations(&variant, "test.stk", text)?;
        let rows = stick_expansion_testing::placed(
            declarations,
            &Package::decode_from_slice(&circuit).unwrap(),
            &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
            &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
        )
        .expect("rows");
        crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing)
    };

    // 1. Crossed flush pins with NO `mirror_y`: `a` written before `b`, routed
    //    DOWN from top pin (`outp`, y=[1600, 2000]), `b` routed UP from bottom
    //    pin (`outn`, y=[400, 800]), plus reversed `left_to_right(b, a)`. Front end
    //    defers; expansion emits `left_to_right(a, b)` because the runs overlap and
    //    must refuse `left_to_right(b, a)` at the authored statement.
    let crossed_flush = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(net(\"outp\"), to = \"bottom\"),
                b := column(net(\"outn\"), to = \"top\"),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(net(\"outn\"), b, to = \"right\")),
                stage := cell(part(\"X7\"), turned = 270),
                t_dn := track(wire(net(\"outp\"), a, to = \"right\")),
            ],
            straps = [
                strap(net(\"outp\"), among(contacts(stage), a), layer = \"m3\"),
                strap(net(\"outn\"), among(contacts(stage), b), layer = \"m3\"),
            ],
        ),
    ],
    statements = [
        left_to_right(b, a),
    ],
)
";
    let diags = expand_diagnostics(crossed_flush).unwrap_err();
    let stmt_start = crossed_flush
        .find("left_to_right(b, a)")
        .expect("statement") as u32;
    let stmt_end = stmt_start + "left_to_right(b, a)".len() as u32;
    assert!(
        diags
            .iter()
            .any(|d| d.message.contains("left_to_right(b, a)")
                && d.message.contains("left_to_right(a, b)")
                && d.range.start == stmt_start
                && d.range.end == stmt_end),
        "expected crossed reversed left_to_right refusal at statement span ({stmt_start}..{stmt_end}), \
         got {diags:?}"
    );

    // 2. Disjoint flush pins with NO `mirror_y`: `a` routed UP from top pin,
    //    `b` routed DOWN from bottom pin, plus `left_to_right(b, a)`. No bound
    //    `left_to_right(a, b)` is emitted, so `left_to_right(b, a)` is kept cleanly.
    let disjoint_flush = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(net(\"outp\"), to = \"top\"),
                b := column(net(\"outn\"), to = \"bottom\"),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(net(\"outp\"), a, to = \"right\")),
                stage := cell(part(\"X7\"), turned = 270),
                t_dn := track(wire(net(\"outn\"), b, to = \"right\")),
            ],
            straps = [
                strap(net(\"outp\"), among(contacts(stage), a), layer = \"m3\"),
                strap(net(\"outn\"), among(contacts(stage), b), layer = \"m3\"),
            ],
        ),
    ],
    statements = [
        left_to_right(b, a),
    ],
)
";
    let ok = expanded(disjoint_flush).expect("disjoint reversed left_to_right should expand");
    let graph = ok.graph.as_option().expect("graph");
    assert!(
        !graph
            .orders
            .iter()
            .any(|o| o.label == "left_to_right(a, b)"),
        "disjoint pins must not emit bound left_to_right(a, b)"
    );
    assert!(
        graph
            .orders
            .iter()
            .any(|o| o.label == "left_to_right(b, a)"),
        "explicit left_to_right(b, a) must be emitted"
    );

    // 3. Crossed and disjoint m4-over-m3 via runs (both column-level and
    //    via-level `left_to_right`) without `mirror_y`.
    let crossed_vias = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(net(\"outp\"), layer = \"m4\", to = \"bottom\", centred_on = contact_set(stage, net(\"outp\"))),
                b := column(net(\"outn\"), layer = \"m4\", to = \"top\", centred_on = contact_set(stage, net(\"outn\"))),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(net(\"outn\"), b, to = \"right\")),
                stage := cell(part(\"X7\"), turned = 270),
                t_dn := track(wire(net(\"outp\"), a, to = \"right\")),
            ],
            straps = [
                strap(net(\"outp\"), among(contacts(stage), va := via(a)), layer = \"m3\"),
                strap(net(\"outn\"), among(contacts(stage), vb := via(b)), layer = \"m3\"),
            ],
        ),
    ],
    statements = [
        left_to_right(vb, va),
    ],
)
";
    let err = expanded(crossed_vias).unwrap_err();
    assert!(
        err.iter()
            .any(|m| m.contains("left_to_right(vb, va)") && m.contains("left_to_right(a, b)")),
        "crossed via-level reversed left_to_right must be refused, got {err:?}"
    );

    let disjoint_vias = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(net(\"outp\"), layer = \"m4\", to = \"top\", centred_on = contact_set(stage, net(\"outp\"))),
                b := column(net(\"outn\"), layer = \"m4\", to = \"bottom\", centred_on = contact_set(stage, net(\"outn\"))),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(net(\"outp\"), a, to = \"right\")),
                stage := cell(part(\"X7\"), turned = 270),
                t_dn := track(wire(net(\"outn\"), b, to = \"right\")),
            ],
            straps = [
                strap(net(\"outp\"), among(contacts(stage), a), layer = \"m3\"),
                strap(net(\"outn\"), among(contacts(stage), b), layer = \"m3\"),
            ],
        ),
    ],
    statements = [
        left_to_right(b, a),
    ],
)
";
    let ok =
        expanded(disjoint_vias).expect("disjoint m4-over-m3 reversed left_to_right should expand");
    assert!(
        ok.graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_to_right(b, a)"),
        "explicit left_to_right(b, a) must be emitted on disjoint m4-over-m3 runs"
    );
    assert!(
        !ok.graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_to_right(a, b)"),
        "disjoint m4-over-m3 runs must not emit bound left_to_right(a, b)"
    );

    // 4. Same-height unturned X7 with opposite runs and reversed `left_to_right(b, a)`
    //    without `mirror_y`: must be refused in expansion.
    let same_height = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(net(\"outp\"), to = \"top\"),
                b := column(net(\"outn\"), to = \"bottom\"),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(net(\"outp\"), a, to = \"right\")),
                stage := cell(part(\"X7\")),
                t_dn := track(wire(net(\"outn\"), b, to = \"right\")),
            ],
            straps = [
                strap(net(\"outp\"), among(contacts(stage), a), layer = \"m3\"),
                strap(net(\"outn\"), among(contacts(stage), b), layer = \"m3\"),
            ],
        ),
    ],
    statements = [
        left_to_right(b, a),
    ],
)
";
    let err = expanded(same_height).unwrap_err();
    assert!(
        err.iter()
            .any(|m| m.contains("left_to_right(b, a)") && m.contains("left_to_right(a, b)")),
        "same-height pins with reversed left_to_right must be refused, got {err:?}"
    );
}
