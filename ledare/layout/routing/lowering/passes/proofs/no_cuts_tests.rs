// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A cut that a pin's contact refuses, through each join of the graph's.

use lowering_rust_proto::ledare::lowering;

use crate::testing::request_testing::graph::pin::NativeArea;
use crate::testing::request_testing::graph::segment::Direction::RIGHT;
use crate::testing::request_testing::{first, junction, pin, segment, via};
use crate::testing::{checked_text, graph, request_testing};

/// `m`'s graph emptied, with the row of MIM cells (testdata/mim_cells.txtpb)
/// as its rows, and `nodes` and `segments` as its own.
fn on_mim_cells(
    m: &mut lowering::Request,
    nodes: Vec<request_testing::graph::Node>,
    segments: Vec<request_testing::graph::Segment>,
) {
    request_testing::with_mim_cells(m);
    let g = graph(m);
    g.nodes = nodes;
    g.segments = segments;
    g.orders.clear();
    g.exports.clear();
    g.correspondences.clear();
    g.accesses.clear();
    g.spacings.clear();
    g.widths.clear();
    g.same_metals.clear();
    g.withins.clear();
}

#[test]
fn a_via_is_refused_where_it_draws_a_cut_that_its_pins_contact_refuses() {
    // The row of MIM cells (testdata/mim_cells.txtpb): X1's pin b on its
    // bottom plate's m4 refuses via3 (MIMTM.10), on its metal and on the
    // routing's m4 joined to it; t, the m5 over its top plate, refuses
    // via4. A via at b from m3 up, at a junction of m4 that a wire of m4
    // from b reaches, as a wire taking the plate on beside the cell, or a
    // stack from m2 to m5 there, which draws via3 under its m4 pad, is
    // refused, at the route's source, in the words of the via, the pin
    // and the contact's why; a via at b up to m5, which draws via4 alone,
    // and a stack from m3 to m5 at a junction of m5 that a wire from that
    // via reaches, its m4 pad on no metal of m4 joined to b, are not, nor a
    // via from m4 at t's m5 up to nothing, as none stands there: a via down
    // from t to m4 draws via4 and is refused.
    use request_testing::graph::segment::Direction;
    let b = || pin("pb", "caps.X1.b", NativeArea::OFF);
    let t = || pin("pt", "caps.X1.t", NativeArea::OFF);
    let seg = |name: &str, layer: &str, from: &str, to: &str, way: Direction| {
        segment(name, layer, from, to, way, 0, false)
    };
    let text = |nodes: Vec<request_testing::graph::Node>,
                segments: Vec<request_testing::graph::Segment>| {
        let mut m = first("gf180mcuD");
        on_mim_cells(&mut m, nodes, segments);
        checked_text(&m)
    };
    let bottom = "its metal is of X1's MIM capacitor's bottom plate, on m4, which gf180mcuD's \
                  decks reach from above alone: no via3 on it (MIMTM.10)";
    assert_eq!(
        text(vec![b(), via("v", "m3", "m4", Some("pb"), None)], vec![]),
        format!(
            "refused: v: draws via3, joined on m4 to pb, a pin of caps.X1.b, on whose metal no \
             via draws via3: {bottom}"
        )
    );
    for (bottom_layer, top_layer) in [("m3", "m4"), ("m2", "m5")] {
        assert_eq!(
            text(
                vec![
                    b(),
                    junction("j", "m4", false),
                    via("v", bottom_layer, top_layer, Some("j"), None),
                ],
                vec![seg("w", "m4", "pb", "j", RIGHT)],
            ),
            format!(
                "refused: v: draws via3, joined on m4 to pb, a pin of caps.X1.b, on whose metal \
                 no via draws via3: {bottom}"
            )
        );
    }
    for (nodes, segments) in [
        (vec![b(), via("v", "m4", "m5", Some("pb"), None)], vec![]),
        (
            vec![
                b(),
                via("up", "m4", "m5", Some("pb"), None),
                junction("j", "m5", false),
                via("v", "m3", "m5", Some("j"), None),
            ],
            vec![seg("w", "m5", "up", "j", RIGHT)],
        ),
    ] {
        let found = text(nodes, segments);
        assert!(!found.starts_with("refused"), "{found}");
    }
    assert_eq!(
        text(vec![t(), via("v", "m4", "m5", Some("pt"), None)], vec![]),
        "refused: v: draws via4, joined on m5 to pt, a pin of caps.X1.t, on whose metal no via \
         draws via4: X1's capm stands 0 um from its metal, where capm asks 0.4 um of via4 \
         (rows/seams.rs)"
    );
    // A contact that refuses what is no cut of the rules is refused first.
    let mut m = first("gf180mcuD");
    on_mim_cells(&mut m, vec![b()], vec![]);
    let rows = m
        .placed
        .get_or_insert_default()
        .native_rows
        .get_or_insert_default();
    rows.rows[0].contacts[1].no_cuts[0].cut = "via9".into();
    assert_eq!(
        checked_text(&m),
        "refused: contact 'caps.X1.b': refuses 'via9' at its pin, which is no cut of gf180mcuD's"
    );
}
