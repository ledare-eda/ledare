// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of wires and columns that land on the pins of a row of cells, or
//! continue a cell's rail pin on its own metal.

use crate::expand::fixtures::{closed, expanded, made, stages};

#[test]
fn a_track_over_a_row_of_cells_lands_on_its_pins_by_vias_up_from_them() {
    // `mid` is X1's y port's two pins and X2's a pin, all on m3: a via up
    // to the wire's m4 at each, at its pin, and the run between them, with
    // no escape or access, as a passive row's terminals take none.
    let found = expanded(&stages(
        "                    above = [t := track(wire(net(\"mid\"), contacts(stages), layer = \"m4\"))],\n"
    ))
    .unwrap();
    closed(&found);
    let graph = found.graph.as_option().unwrap();
    assert!(graph.accesses.is_empty(), "{:?}", graph.accesses);
    let found = made(&found);
    let pin = |name: &str| (name.to_string(), name.to_string());
    assert_eq!(
        found.pins,
        [
            pin("stages.X1.y.0"),
            pin("stages.X1.y.1"),
            pin("stages.X2.a")
        ]
    );
    let via = |pin: &str| {
        (
            format!("t.mid/{pin}.via"),
            "m3".to_string(),
            "m4".to_string(),
            Some(pin.to_string()),
        )
    };
    assert_eq!(
        found.vias,
        [
            via("stages.X1.y.0"),
            via("stages.X1.y.1"),
            via("stages.X2.a")
        ]
    );
    let piece = |a: &str, b: &str| {
        (
            format!("t.mid/{a}-{b}"),
            "m4".to_string(),
            format!("t.mid/{a}.via"),
            format!("t.mid/{b}.via"),
            "right".to_string(),
            false,
        )
    };
    assert_eq!(
        found.segments,
        [
            piece("stages.X1.y.0", "stages.X1.y.1"),
            piece("stages.X1.y.1", "stages.X2.a"),
        ]
    );
}

#[test]
fn a_wire_on_a_cells_rail_pins_own_metal_continues_it_from_its_ends() {
    // X1's and X2's vss rails, on m1 along their bottoms, taken by a wire
    // on m1 from a column left of the row to the cell's right edge: X1's
    // rail continued leftward from its left end to the column, and
    // rightward from its right end to X2's, and X2's on from its right end
    // to the edge, each piece as wide as the rail, from pins at the rails'
    // ends whose source is the rail; no pin of the rail's own.
    let text = "layout(
    frames = [
        frame(
            columns = [
                vss_col := column(net(\"vss\"), layer = \"m2\", to = \"bottom\"),
                left_end(stages),
                right_end(stages),
            ],
            rows = [
                stages := cells(
                    \"X1 X2\",
                    below = [
                        t := track(
                            w_vss := wire(
                                net(\"vss\"),
                                vss_col,
                                contacts(stages),
                                layer = \"m1\",
                                to = [\"right\"],
                            ),
                        ),
                    ],
                ),
            ],
        ),
    ],
    interface = interface(
        exports = [
            expose(port(\"vss\"), w_vss),
        ],
    ),
)
";
    let found = expanded(text).unwrap();
    closed(&found);
    let exports: Vec<(String, bool)> = found
        .graph
        .as_option()
        .unwrap()
        .exports
        .iter()
        .map(|e| (e.segment.clone(), e.run))
        .collect();
    let found = made(&found);
    let pin = |name: &str, rail: &str| (name.to_string(), rail.to_string());
    assert_eq!(
        found.pins,
        [
            pin("w_vss/stages.X1.vss.left_end", "stages.X1.vss"),
            pin("w_vss/stages.X1.vss.right_end", "stages.X1.vss"),
            pin("w_vss/stages.X2.vss.left_end", "stages.X2.vss"),
            pin("w_vss/stages.X2.vss.right_end", "stages.X2.vss"),
        ]
    );
    let piece = |name: &str, start: &str, end: &str, direction: &str| {
        (
            name.to_string(),
            "m1".to_string(),
            start.to_string(),
            end.to_string(),
            direction.to_string(),
            true,
        )
    };
    let column: Vec<_> = found
        .segments
        .iter()
        .filter(|s| s.0.starts_with("w_vss/"))
        .cloned()
        .collect();
    assert_eq!(
        column,
        [
            piece(
                "w_vss/stages.X1.vss.left_end-vss_col",
                "w_vss/stages.X1.vss.left_end",
                "vss_col@t",
                "left"
            ),
            piece(
                "w_vss/stages.X1.vss.right_end-stages.X2.vss.left_end",
                "w_vss/stages.X1.vss.right_end",
                "w_vss/stages.X2.vss.left_end",
                "right"
            ),
            piece(
                "w_vss/stages.X2.vss.right_end-right",
                "w_vss/stages.X2.vss.right_end",
                "w_vss.right",
                "right"
            ),
        ]
    );
    // Whole-wire port export: each straight run whole, which the rails part.
    assert_eq!(
        exports,
        [
            ("w_vss/stages.X1.vss.left_end-vss_col".to_string(), true),
            (
                "w_vss/stages.X1.vss.right_end-stages.X2.vss.left_end".to_string(),
                true
            ),
            ("w_vss/stages.X2.vss.right_end-right".to_string(), true),
        ]
    );
}

#[test]
fn a_wire_that_takes_a_cells_rail_pin_alone_on_its_metal_is_refused() {
    // X1's vss rail pin alone, in a row of X1 alone, with nothing beyond
    // it to continue it to.
    let found = expanded(
        &stages(
            "                    below = [t := track(wire(net(\"vss\"), contacts(stages), layer = \"m1\"))],\n"
        )
        .replace("cells(", "cell(")
        .replace("\"X1 X2\"", "part(\"X1\")"),
    )
    .unwrap_err();
    assert_eq!(
        found,
        [
            "the wire of \"vss\" on `t` takes one of `stages`'s pins of \"vss\", a cell's rail \
             pin, alone, on its own metal, m1, so it continues the rail nowhere: a wire that \
             continues a rail runs on from it to a column or to an edge in its `to`"
        ]
    );
}

#[test]
fn a_cells_pin_above_its_wires_layer_is_refused_as_landings_rise() {
    // X1's y pin is on m3, above a wire on m2: a landing rises from a pin,
    // never falls to it.
    let found = expanded(&stages(
        "                    above = [t := track(wire(net(\"mid\"), contacts(stages)))],\n",
    ))
    .unwrap_err();
    assert_eq!(
        found,
        [
            "`stages`'s pins of \"mid\" are on m3, above the layer of the wire of \"mid\" on `t`, \
             m2, which a via from their metal up to it can't reach"
        ]
    );
}

#[test]
fn a_continuation_stops_at_a_pin_that_it_doesnt_continue() {
    // X2 turned a quarter, its vss rail pin standing upright, which the
    // wire on m1 crosses: X1's rail is continued up to it, and the piece
    // from it on to the edge is no continuation, as the lowering would take
    // X2's pin at its start for the rail that it continues and refuse its
    // way across it (fixtures/cells_through.stk holds the same of a
    // terminal).
    let found = expanded(
        &stages(
            "                    turned = {part(\"X2\"): 90},
                    below = [t := track(wire(net(\"vss\"), contacts(stages), layer = \"m1\", to = [\"right\"]))],
",
        ),
    )
    .unwrap();
    closed(&found);
    let found = made(&found);
    let pieces: Vec<(&str, &str, &str, bool)> = found
        .segments
        .iter()
        .map(|s| (s.0.as_str(), s.2.as_str(), s.4.as_str(), s.5))
        .collect();
    assert_eq!(
        pieces,
        [
            (
                "t.vss/stages.X1.vss.right_end-stages.X2.vss",
                "t.vss/stages.X1.vss.right_end",
                "right",
                true
            ),
            ("t.vss/stages.X2.vss-right", "stages.X2.vss", "right", false),
        ]
    );
}

#[test]
fn a_column_on_a_short_pin_on_its_own_metal_goes_on_over_the_cell_whatever_the_keywords_order() {
    // `up`, on m3, stands on XV's h pin, on m3, which XV fills, short of
    // its top edge, and runs up to the top edge: expanded whether the frame
    // writes its columns before its straps or after, as a parent's metal
    // may stand over a block on m1 to m5, whose fill gives way to it.
    let columns = "columns = [
                left_end(strips),
                up := column(net(\"mid\"), centred_on = contact_set(strips, net(\"mid\")), to = \"top\"),
                right_end(strips),
            ],";
    let rows = "rows = [strips := cell(part(\"XV\"))],";
    let straps = "straps = [strap(net(\"mid\"), [contacts(strips), up], layer = \"m3\")],";
    for (first, last) in [(columns, straps), (straps, columns)] {
        let text = format!(
            "layout(
    frames = [
        frame(
            {first}
            {rows}
            {last}
        ),
    ],
)
"
        );
        let found = expanded(&text).unwrap();
        closed(&found);
    }
}
