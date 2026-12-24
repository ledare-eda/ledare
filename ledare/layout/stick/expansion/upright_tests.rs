// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of a column that continues a cell's upright rail pin (upright.rs):
//! its pieces, its orders and its index.

use crate::expand::fixtures::{closed, expanded, made};

/// A layout of one frame whose one row is X2 alone, the fixtures' stage
/// turned a quarter, its vss rail pin on m1 standing upright, and a column
/// `up` of `column` among its columns, which a strap on m1 stands on the
/// pin, with `rows` above the row.
fn upright(column: &str, rows: &str) -> String {
    format!(
        "layout(
    frames = [
        frame(
            columns = [
                left_end(stages),
                up := {column},
                right_end(stages),
            ],
            rows = [
{rows}                stages := cell(part(\"X2\"), turned = 90),
            ],
            straps = [
                strap(net(\"vss\"), among(contacts(stages), up), layer = \"m1\"),
            ],
        ),
    ],
)
"
    )
}

#[test]
fn a_column_on_a_cells_upright_rail_pins_own_metal_continues_it_from_its_ends() {
    // X2's vss rail, turned upright on m1, which a column on m1 stands on,
    // from the cell's top edge through a track above the row, down to its
    // bottom edge: the rail continued upward from a pin at its top end, the
    // station's, through the track's junction and on to the edge, and
    // downward from one at its bottom end, each piece marked; a port of the whole column
    // exports each of the two straight runs that the rail parts.
    let found = expanded(
        &upright(
            "column(net(\"vss\"), layer = \"m1\", to = [\"top\", \"bottom\"])",
            "                t := track(wire(net(\"vss\"), up, layer = \"m1\", to = [\"left\"])),\n",
        )
        .replace(
            "    ],\n)",
            "    ],\n    interface = interface(exports = [expose(port(\"vss\"), up)]),\n)",
        ),
    )
    .unwrap();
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
            pin("up/stages.X2.vss.top_end", "stages.X2.vss"),
            pin("up/stages.X2.vss.bottom_end", "stages.X2.vss"),
        ]
    );
    let piece = |name: &str, start: &str, end: &str, direction: &str, continues: bool| {
        (
            name.to_string(),
            "m1".to_string(),
            start.to_string(),
            end.to_string(),
            direction.to_string(),
            continues,
        )
    };
    assert_eq!(
        found.segments,
        [
            piece("up/t-top", "up@t", "up.top", "up", true),
            piece(
                "up/stages.X2.vss.top_end-t",
                "up/stages.X2.vss.top_end",
                "up@t",
                "up",
                true
            ),
            piece(
                "up/stages.X2.vss.bottom_end-bottom",
                "up/stages.X2.vss.bottom_end",
                "up.bottom",
                "down",
                true
            ),
            piece("t.vss/left-up", "t.vss.left", "up@t", "right", false),
        ]
    );
    assert_eq!(
        exports,
        [
            ("up/t-top".to_string(), true),
            ("up/stages.X2.vss.bottom_end-bottom".to_string(), true),
        ]
    );
}

/// The diagram of `up`, a column on m1 to both edges that continues X2's
/// upright vss rail, and `c`, a column of mid on m1 right of it, of
/// `column`, which a track below the row joins, with the orders between
/// them, each its two items.
fn upright_orders(column: &str) -> Vec<Vec<String>> {
    let text = format!(
        "layout(
    frames = [
        frame(
            columns = [
                left_end(stages),
                up := column(net(\"vss\"), layer = \"m1\", to = [\"top\", \"bottom\"]),
                c := {column},
                right_end(stages),
            ],
            rows = [
                stages := cell(part(\"X2\"), turned = 90),
                t := track(wire(net(\"mid\"), c, layer = \"m1\", to = [\"right\"])),
            ],
            straps = [
                strap(net(\"vss\"), among(contacts(stages), up), layer = \"m1\"),
            ],
        ),
    ],
)
"
    );
    let found = expanded(&text).unwrap();
    closed(&found);
    found
        .graph
        .as_option()
        .unwrap()
        .orders
        .iter()
        .filter(|o| o.label == "left_to_right(up, c)")
        .map(|o| o.items.clone())
        .collect()
}

#[test]
fn a_column_that_a_continued_rail_parts_is_ordered_by_each_run_that_overlaps() {
    // `up`'s rail parts it into a run above the rail and one below it,
    // each standing where the rail does. `c` below the row alone faces the
    // lower run alone; `c` from edge to edge faces both.
    let pair = |a: &str, b: &str| vec![a.to_string(), b.to_string()];
    assert_eq!(
        upright_orders("column(net(\"mid\"), layer = \"m1\", to = [\"bottom\"])"),
        [pair("up/stages.X2.vss.bottom_end-bottom", "c/bottom-t")]
    );
    assert_eq!(
        upright_orders("column(net(\"mid\"), layer = \"m1\", to = [\"top\", \"bottom\"])"),
        [
            pair("up/stages.X2.vss.top_end-top", "c/t-top"),
            pair("up/stages.X2.vss.bottom_end-bottom", "c/t-top"),
        ]
    );
}

#[test]
fn a_column_continued_through_two_rails_is_ordered_by_each_of_its_runs() {
    // `up` continues X1's and X2's upright rails, in two rows one above
    // the other: its runs are the one above X1's rail, the one between the
    // two, which continues X2's up, and the one below X2's, each standing
    // where its rail does. `c`, from edge to edge beside it, is ordered
    // against each of them, as `columns` writes it; and so is `c`'s wire on
    // `t`, below the rows, by the statement `left_to_right(up, t)`, which would
    // else hold the run above X1's rail alone, and leave the run between
    // the rails free to stand past the wire's end.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower),
                up := column(net(\"vss\"), layer = \"m1\", to = [\"top\", \"bottom\"]),
                c := column(net(\"mid\"), layer = \"m1\", to = [\"top\", \"bottom\"]),
                right_end(upper, lower),
            ],
            rows = [
                upper := cell(part(\"X1\"), turned = 90),
                lower := cell(part(\"X2\"), turned = 90),
                t := track(wire(net(\"mid\"), c, layer = \"m1\", to = [\"right\"])),
            ],
            straps = [
                strap(net(\"vss\"), among(contacts(upper), up), layer = \"m1\"),
                strap(net(\"vss\"), among(contacts(lower), up), layer = \"m1\"),
            ],
        ),
    ],
    statements = [
        left_to_right(up, t),
    ],
)
";
    let found = expanded(text).unwrap();
    closed(&found);
    let graph = found.graph.as_option().unwrap();
    let orders = |label: &str| -> Vec<String> {
        graph
            .orders
            .iter()
            .filter(|o| o.label == label)
            .map(|o| o.items[0].clone())
            .collect()
    };
    let runs = [
        "up/upper.X1.vss.top_end-top",
        "up/lower.X2.vss.top_end-upper.X1.vss.bottom_end",
        "up/lower.X2.vss.bottom_end-bottom",
    ];
    assert_eq!(orders("left_to_right(up, c)"), runs);
    let stated = orders("left_to_right(up, t)");
    for run in runs {
        assert!(
            stated.iter().any(|i| i == run),
            "{run} unordered: {stated:?}"
        );
    }
}

#[test]
fn a_continuing_columns_index_holds_both_ends_of_its_rail() {
    // The column continues X2's rail both ways, and a track below the row
    // joins it: its index lists every node, top to bottom, the pins at the
    // rail's two ends among them, so that the piece from the bottom end
    // down to the track's junction is the column's.
    let found = expanded(&upright(
        "column(net(\"vss\"), layer = \"m1\", to = [\"top\", \"bottom\"])",
        "",
    )
    .replace(
        "            ],\n            straps",
        "                t := track(wire(net(\"vss\"), up, layer = \"m1\", to = [\"right\"])),\n            ],\n            straps",
    ))
    .unwrap();
    closed(&found);
    let index: Vec<(&str, Vec<&str>)> = found.frames[0]
        .columns
        .iter()
        .map(|c| {
            (
                c.label.as_str(),
                c.nodes.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(
        index,
        [(
            "up",
            vec![
                "up.top",
                "up/stages.X2.vss.top_end",
                "up/stages.X2.vss.bottom_end",
                "up@t",
                "up.bottom"
            ]
        )]
    );
    let segments: Vec<(String, String, String)> = made(&found)
        .segments
        .into_iter()
        .filter(|s| s.0.starts_with("up/"))
        .map(|s| (s.0, s.2, s.3))
        .collect();
    assert!(
        segments.contains(&(
            "up/stages.X2.vss.bottom_end-t".to_string(),
            "up/stages.X2.vss.bottom_end".to_string(),
            "up@t".to_string()
        )),
        "{segments:?}"
    );
}

#[test]
fn a_column_that_stands_on_an_upright_rail_pin_alone_is_refused() {
    let found = expanded(&upright("column(net(\"vss\"), layer = \"m1\")", "")).unwrap_err();
    assert_eq!(
        found,
        [
            "`up` stands on one of `stages`'s pins of \"vss\", a cell's rail pin that stands \
             upright, alone, on its own metal, m1, so it continues the rail nowhere: a column \
             that continues a rail runs on from it to a line above or below it or to an edge \
             in its `to`"
        ]
    );
}

#[test]
fn a_column_of_its_own_width_that_continues_an_upright_rail_pin_is_refused() {
    let found = expanded(&upright(
        "column(net(\"vss\"), layer = \"m1\", min_width = 600, to = [\"top\"])",
        "",
    ))
    .unwrap_err();
    assert_eq!(
        found,
        [
            "`up` is 600 nm wide by its own width, but it continues one of `stages`'s pins of \
             \"vss\", a cell's rail pin that stands upright, which it takes on as wide as the \
             rail is across: leave the width out"
        ]
    );
}

#[test]
fn a_column_on_an_upright_rail_pin_that_a_wire_crosses_continues_nothing() {
    // A wire on m1 that takes the pin with the column in an `among`, on to
    // the cell's left edge, crosses the rail where the column stands on it:
    // the column stands on the pin, its pieces plain, as before.
    let found = expanded(
        &upright("column(net(\"vss\"), layer = \"m1\", to = [\"top\"])", "")
            .replace(
                "            straps = [
                strap(net(\"vss\"), among(contacts(stages), up), layer = \"m1\"),
            ],
",
                "",
            )
            .replace(
                "cell(part(\"X2\"), turned = 90)",
                "cell(
                    part(\"X2\"),
                    turned = 90,
                    above = [
                        t := track(
                            wire(net(\"vss\"), among(contacts(stages), up), layer = \"m1\", to = [\"left\"]),
                        ),
                    ],
                )",
            ),
    )
    .unwrap();
    closed(&found);
    let found = made(&found);
    assert!(
        found.pins.iter().all(|(p, _)| !p.contains("_end")),
        "{:?}",
        found.pins
    );
    assert!(found.segments.iter().all(|s| !s.5), "{:?}", found.segments);
}
