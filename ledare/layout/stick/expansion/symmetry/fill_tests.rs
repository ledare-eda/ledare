// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of what the symmetry statements ask of the fill, and of what each
//! frame's axis height is read from.

use crate::expand::fixtures::{closed, expanded, frames, mirrored_frame};

#[test]
fn a_whole_frames_mirror_y_asks_for_fill_mirrored_across_the_middle() {
    // A `mirror_y` of the whole frame: the cell's fill is mirrored across
    // its middle row too, as a picture's `mirror_y` without `within` sets.
    let whole = expanded(&frames(&mirrored_frame("                mirror_y(),\n"))).unwrap();
    closed(&whole);
    assert!(whole.top_to_bottom);
    // A `mirror_y` within some of the frame's lines speaks of them alone,
    // and a frame with no symmetry statement, or a `mirror_x` alone, says
    // nothing of it. (Within the two rows alone it would pair only their
    // own contacts, which pair with nothing, and be refused as holding
    // nothing, as the test after this one holds; within the tracks it
    // pairs their vias.)
    for symmetry in [
        "                mirror_y(within = [t_upper, t_lower]),\n",
        "",
        "                mirror_x(),\n",
    ] {
        let found = expanded(&frames(&mirrored_frame(symmetry))).unwrap();
        assert!(!found.top_to_bottom, "{symmetry:?}");
    }
    // Nor a `mirror_y` of one of two frames, of which no statement speaks
    // as a whole: it asks for its own frame's fill mirrored so
    // (`Expanded.frame_fills`), with its correspondence, which pairs the
    // tracks' vias, as its axis height's source; the other frame asks
    // nothing. Neither frame is mirrored left to right by a statement.
    let second = "        frame(
            columns = [
                left_end(pair, ground),
                right_end(pair, ground),
            ],
            rows = [
                pair := row(\"M1 M2\", sd = \"up\"),
                ground := rail(net(\"vss\")),
            ],
        ),
";
    let two = expanded(&frames(&format!(
        "{}{second}",
        mirrored_frame("                mirror_y(),\n")
    )))
    .unwrap();
    assert!(!two.top_to_bottom);
    let [first, other] = &two.frame_fills[..] else {
        panic!("{:?}", two.frame_fills);
    };
    assert_eq!(
        (first.frame.as_str(), other.frame.as_str()),
        ("top", "pair")
    );
    assert!(!first.left_to_right && !other.left_to_right);
    assert!(other.top_to_bottom.is_empty());
    let [axis] = &first.top_to_bottom[..] else {
        panic!("{first:?}");
    };
    assert_eq!(axis.statement, "top.mirror_y()");
    assert_eq!(axis.correspondence, "top.mirror_y()");
    assert!(axis.rails.is_empty() && axis.images.is_empty(), "{axis:?}");
    let graph = two.graph.as_option().unwrap();
    assert!(
        graph
            .correspondences
            .iter()
            .any(|c| c.name == axis.correspondence)
    );
    // A whole frame's `mirror_x` among several asks for its frame's fill
    // mirrored left to right, though it holds no pair.
    let found = expanded(&frames(&format!(
        "{}{second}",
        mirrored_frame("                mirror_x(),\n")
    )))
    .unwrap();
    assert!(found.frame_fills[0].left_to_right);
    assert!(found.frame_fills[0].top_to_bottom.is_empty());
    assert!(!found.frame_fills[1].left_to_right);
    // A layout of one frame writes no frame's fill.
    assert!(whole.frame_fills.is_empty());
}

/// A frame among several whose `mirror_y` makes a rail its own image, the
/// middle band of an odd number of lines, and two rows of a capacitor each
/// other's images, carries both as its axis height's sources, by their
/// names in the placed rows, beside its correspondence
/// (fixtures/capacitor_pair_mirror_y.stk's frame).
#[test]
fn a_frames_mirror_y_carries_its_rail_and_its_rows_images() {
    let caps = "        frame(
            columns = [
                p_col := column(net(\"outp\"), to = \"top\"),
                n_col := column(net(\"outn\"), to = \"bottom\"),
                left_end(c1, tie, c2),
                right_end(c1, tie, c2),
                vss_col := column(net(\"vss\")),
            ],
            rows = [
                c1 := capacitors(\"C1\", contacts = \"right\"),
                tie := rail(net(\"vss\"), vss_col),
                c2 := capacitors(\"C2\", contacts = \"right\"),
            ],
            straps = [
                strap(net(\"outp\"), in_order(p_col, contacts(c1)), layer = \"m5\"),
                strap(net(\"vss\"), in_order(contacts(c1), vss_col), layer = \"m5\"),
                strap(net(\"outn\"), in_order(n_col, contacts(c2)), layer = \"m5\"),
                strap(net(\"vss\"), in_order(contacts(c2), vss_col), layer = \"m5\"),
            ],
            symmetry = [
                mirror_y(nets = schematic()),
            ],
        ),
";
    let found = expanded(&frames(&format!(
        "{}{caps}",
        mirrored_frame("                mirror_y(),\n")
    )))
    .unwrap();
    let fill = (found.frame_fills.iter())
        .find(|f| f.frame == "c1")
        .expect("the capacitors' frame");
    let [axis] = &fill.top_to_bottom[..] else {
        panic!("{fill:?}");
    };
    assert_eq!(axis.correspondence, "c1.mirror_y(nets = schematic())");
    assert_eq!(axis.rails, ["tie"]);
    let images: Vec<(&str, &str)> = (axis.images.iter())
        .map(|pair| (pair.upper.as_str(), pair.lower.as_str()))
        .collect();
    assert_eq!(images, [("c1", "c2")]);
}

#[test]
fn resistor_tap_up_orders_body_above_and_records_frame_fill_images() {
    // A column joining `chain` (tap = "up") and its `body` puts `body` ABOVE
    // `chain`, so the vertical m3 piece runs up from `chain` to `body`.
    let tap_up_col = "layout(
    frames = [
        frame(
            columns = [
                left_end(body, chain),
                right_end(body, chain),
                vss_col := column(net(\"vss\")),
            ],
            rows = [
                chain := resistors(\"R2\", body := rail(net(\"vss\")), tap = \"up\"),
            ],
            straps = [
                strap(net(\"vss\"), body, vss_col, layer = \"m2\"),
                strap(net(\"vss\"), contacts(chain), vss_col, layer = \"m2\"),
            ],
        ),
    ],
)
";
    let found = expanded(tap_up_col).unwrap();
    closed(&found);
    let graph = found.graph.as_option().expect("graph");
    assert!(
        graph
            .segments
            .iter()
            .any(|s| s.name == "vss_col/chain-body"),
        "expected column piece from chain up to body: {:?}",
        graph.segments.iter().map(|s| &s.name).collect::<Vec<_>>()
    );

    // Multi-frame layout with a mirror_y resistor frame records its resistor
    // row pair in `Expanded.frame_fills[1].top_to_bottom[0].images`.
    let framed = "layout(
    frames = [
        core := frame(
            columns = [left_end(pair, tie), right_end(pair, tie)],
            rows = [
                pair := row(\"M1 M2\", sd = \"up\"),
                tie := rail(net(\"vss\")),
            ],
        ),
        res := frame(
            columns = [left_end(r1, b1, b3, r3), right_end(r1, b1, b3, r3)],
            rows = [
                r1 := resistors(\"R1\", b1 := rail(net(\"vss\")), tap = \"down\"),
                r3 := resistors(\"R3\", b3 := rail(net(\"vss\")), tap = \"up\", turned = [part(\"R3\")]),
            ],
            symmetry = [mirror_y(nets = schematic())],
        ),
    ],
    align = \"bottom\",
    statements = [least_gap(core, res, 1000)],
)
";
    let found = expanded(framed).unwrap();
    closed(&found);
    let [core_fill, res_fill] = &found.frame_fills[..] else {
        panic!("expected two frame fills: {:?}", found.frame_fills);
    };
    assert_eq!(core_fill.frame, "core");
    assert!(core_fill.top_to_bottom.is_empty());
    assert_eq!(res_fill.frame, "res");
    assert_eq!(res_fill.top_to_bottom.len(), 1);
    let pairs: Vec<(&str, &str)> = res_fill.top_to_bottom[0]
        .images
        .iter()
        .map(|p| (p.upper.as_str(), p.lower.as_str()))
        .collect();
    assert_eq!(pairs, [("r1", "r3")]);
}

#[test]
fn whole_frame_mirror_y_columns_joins_axis_height_correspondence() {
    // In a two-frame layout, a whole-frame `mirror_y(columns = {on_c: op_c})`
    // puts the paired column stations into the statement's correspondence,
    // which supplies `AxisHeight.correspondence` for step 2's fill alongside
    // its self-image rail.
    let text = "layout(
    align = \"top\",
    frames = [
        frame(
            columns = [
                left_end(rail_u, upper, ground, lower, rail_l),
                right_end(rail_u, upper, ground, lower, rail_l),
                vss_c := column(net(\"vss\")),
                on_c := column(net(\"outn\"), to = \"top\"),
                op_c := column(net(\"outp\"), to = \"bottom\"),
            ],
            rows = [
                rail_u := rail(net(\"vss\"), vss_c),
                t_up := track(wire(net(\"outn\"), contacts(upper), on_c)),
                upper := row(\"M1\", sd = \"up\"),
                ground := rail(net(\"vss\"), vss_c),
                lower := row(\"M2\", sd = \"down\"),
                t_dn := track(wire(net(\"outp\"), contacts(lower), op_c)),
                rail_l := rail(net(\"vss\"), vss_c),
            ],
            symmetry = [
                mirror_y(nets = schematic(), columns = {on_c: op_c}),
            ],
        ),
        frame(
            columns = [
                left_end(bias, ground_b),
                right_end(bias, ground_b),
            ],
            rows = [
                bias := row(\"M0\", sd = \"down\"),
                ground_b := rail(net(\"vss\")),
            ],
        ),
    ],
)
";
    let found = expanded(text).unwrap();
    closed(&found);
    let [axis] = &found.frame_fills[0].top_to_bottom[..] else {
        panic!("{:?}", found.frame_fills);
    };
    assert_eq!(axis.correspondence, axis.statement);
    assert_eq!(axis.rails, vec!["ground"]);
    let corr = found
        .graph
        .as_option()
        .unwrap()
        .correspondences
        .iter()
        .find(|c| c.name == axis.correspondence)
        .expect("correspondence present");
    assert!(
        corr.pairs.iter().any(|p| {
            (p.first == "on_c@t_up" && p.second == "op_c@t_dn")
                || (p.first == "op_c@t_dn" && p.second == "on_c@t_up")
        }),
        "{:?}",
        corr.pairs
    );
}
