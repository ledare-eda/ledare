// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of what a row of cells' statements and `nets = schematic()` resolve
//! to.

use crate::tests::fixtures::{cells_resolved, labelled_id};
use crate::*;

/// `pairs` as owned strings.
fn net_pairs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

/// A row of cells' statements as `resolve` evaluates them: `meet`'s two
/// whole sets, beside the gap that pins its rows together, the rows of
/// `exclude_fill`, and `nets = schematic()`'s pairs, the schematic's images of
/// the frame's nets alone, each once, the lesser first.
#[test]
fn a_row_of_cells_statements_resolve_to_their_sets_rows_ports_and_pairs() {
    use variant::{Def, Half, Of, StatementKind};
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(comparator, arrays),
                right_end(comparator, arrays),
            ],
            rows = [
                comparator := cells(
                    \"XC\",
                    above = [
                        t_vdd := track(
                            w_vdd := wire(
                                \"vdd\",
                                contacts(comparator, \"vdd\"),
                                layer = \"m1\",
                                to = [\"left\", \"right\"],
                            ),
                        ),
                    ],
                ),
                arrays := cells(\"XP | XN\", mirrored = [\"XP\"]),
            ],
            symmetry = [
                mirror_x(nets = schematic()),
            ],
        ),
    ],
    statements = [
        exact_gap(comparator, arrays, 0),
        meet(contact_set(comparator, \"topp\"), contact_set(left(arrays), \"topp\")),
        exclude_fill(arrays, why = \"the arrays keep the fill out\"),
    ],
    interface = interface(
        ports = [
            port(\"vdd\", w_vdd),
            forward(\"XC.clk\"),
            forward(\"XC.outn\"),
            forward(\"XC.outp\"),
            forward(\"XC.vss\"),
        ],
    ),
)
";
    let variant = cells_resolved(text).unwrap();
    let (comparator, arrays) = (
        labelled_id(&variant, "comparator"),
        labelled_id(&variant, "arrays"),
    );
    let Def::Frame(frame) = &variant.thing(variant.frames[0]).def else {
        panic!("a frame");
    };
    assert_eq!(
        frame.symmetry[0].nets,
        net_pairs(&[("bn0", "bp0"), ("topn", "topp")]),
        "not farn and farp, which no thing of the frame is on"
    );
    assert_eq!(frame.symmetry[0].text, "mirror_x(nets = schematic())");
    let [_, meet, excluded] = &variant.statements[..] else {
        panic!("three statements: {:?}", variant.statements);
    };
    let StatementKind::Meet { a, b } = &meet.kind else {
        panic!("a meet: {meet:?}");
    };
    assert_eq!(
        (a.of, a.net.as_str(), b.of, b.net.as_str()),
        (
            Of {
                band: comparator,
                half: None
            },
            "topp",
            Of {
                band: arrays,
                half: Some(Half::Left)
            },
            "topp"
        )
    );
    assert_eq!(
        meet.text,
        "meet(contact_set(comparator, \"topp\"), contact_set(left(arrays), \"topp\"))"
    );
    assert_eq!(
        excluded.kind,
        StatementKind::ExcludeFill { rows: vec![arrays] }
    );
    assert_eq!(
        excluded.why.as_deref(),
        Some("the arrays keep the fill out")
    );
}

/// `line_up`'s two whole sets as `resolve` evaluates them, in the order
/// written, `b`'s row above `a`'s and no gap pinned; the same set `a` of
/// two line-ups.
#[test]
fn a_line_up_resolves_to_its_two_sets() {
    use variant::{Half, Of, StatementKind};
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(arrays, comparator),
                right_end(arrays, comparator),
            ],
            rows = [
                arrays := cells(\"XP | XN\", mirrored = [\"XP\"]),
                comparator := cells(\"XC\"),
            ],
        ),
    ],
    statements = [
        line_up(contact_set(comparator, \"vss\"), contact_set(left(arrays), \"vss\")),
        line_up(contact_set(comparator, \"vss\"), contact_set(right(arrays), \"vss\")),
    ],
)
";
    let variant = cells_resolved(text).unwrap();
    let (comparator, arrays) = (
        labelled_id(&variant, "comparator"),
        labelled_id(&variant, "arrays"),
    );
    let sets: Vec<(Of, &str, Of, &str)> = (variant.statements.iter())
        .map(|s| match &s.kind {
            StatementKind::LineUp { a, b } => (a.of, a.net.as_str(), b.of, b.net.as_str()),
            other => panic!("a line-up: {other:?}"),
        })
        .collect();
    let of = |band, half| Of { band, half };
    assert_eq!(
        sets,
        [
            (
                of(comparator, None),
                "vss",
                of(arrays, Some(Half::Left)),
                "vss"
            ),
            (
                of(comparator, None),
                "vss",
                of(arrays, Some(Half::Right)),
                "vss"
            ),
        ]
    );
    assert_eq!(
        variant.statements[0].text,
        "line_up(contact_set(comparator, \"vss\"), contact_set(left(arrays), \"vss\"))"
    );
}

/// `nets = schematic()` keeps a pair of which one net is the frame's and
/// its image another frame's: the frame's points of that net then have no
/// image there and are listed, where taking the net as its own partner
/// would pair each with itself.
#[test]
fn schematic_nets_keep_a_pair_whose_image_stands_in_another_frame() {
    use variant::Def;
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(left_row),
                right_end(left_row),
            ],
            rows = [
                left_row := cells(\"XP\"),
            ],
            symmetry = [
                mirror_x(nets = schematic()),
            ],
        ),
        frame(
            columns = [
                left_end(right_row),
                right_end(right_row),
            ],
            rows = [
                right_row := cells(\"XN\"),
            ],
        ),
    ],
)
";
    let variant = cells_resolved(text).unwrap();
    let Def::Frame(frame) = &variant.thing(variant.frames[0]).def else {
        panic!("a frame");
    };
    assert_eq!(
        frame.symmetry[0].nets,
        net_pairs(&[("bn0", "bp0"), ("topn", "topp")]),
        "bn0 and topn are the other frame's, bp0 and topp this one's"
    );
    let listed: Vec<&str> = variant.unpaired.iter().map(|u| u.point.as_str()).collect();
    for net in ["\"topp\"", "\"bp0\""] {
        assert!(
            listed.iter().any(|p| p.contains(net)),
            "{net}'s contacts, whose image is in the other frame, are listed: {listed:?}"
        );
    }
    assert!(
        !listed.iter().any(|p| p.contains("\"vss\"")),
        "vss is its own partner, its contacts their own images: {listed:?}"
    );
}
