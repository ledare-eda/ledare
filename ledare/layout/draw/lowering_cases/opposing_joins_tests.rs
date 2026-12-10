// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of two rows' gate straps of one wire that the expansion makes a
//! construction of the catalogue's (stick/expansion/opposing.rs;
//! proposals/lowering_construction_choices.md, step 4), each diagram placed
//! on real rows, expanded, lowered through production `draw_lowering`, and
//! finished: its connectivity and its statements' checks. The latch's wire
//! at offsets under what two vias need, past it and past the family's
//! envelope, the upper strap right or left; a `mirror_x` of two pairs, each
//! the other's image; a `half_turn` about a pair's own middle, its own
//! image, which has no construction that is its own image there and which
//! the lowering refuses; and PR #320's `mirror_y` of four rows with paired
//! columns on both sides, which the expansion's keeper rule refused and
//! which draws now.

use std::ffi::OsStr;

use expansion_cases::reaching::{self, diagram, straps};
use expansion_cases::{LoweredFixture, PDKS, PlacedFixture};
use expansion_rust_proto::ledare::stick::Expanded;
use lowering_rust_proto::ledare::lowering::Choices;

/// The column of "g" to the top edge, its pin.
const COLUMN: &str = "                c := column(\"g\", to = \"top\", pin = True),\n";

/// The track `t` of the wire `wire`.
fn track(wire: &str) -> String {
    format!("                t := track({wire}),\n")
}

/// The wire of the downstream latch's output, a column beside both joins,
/// before them.
const LATCH: &str = "wire(\"g\", c, gate(upper, \"g\"), gate(lower, \"g\"))";

/// A device of a block: its name, its gate's net and its length in nm.
type Device = (&'static str, &'static str, i64);

/// Two rows' devices, each its spacer before its gate's device: the upper
/// row's `MSA MG1`, the lower one's `MSB MG0`, the strap of the row whose
/// spacer is the longer standing `offset` nm right of the other's, the
/// upper one's where `upper_right`.
fn two_rows(offset: i64, upper_right: bool) -> Vec<Device> {
    let (a, b) = if upper_right {
        (500 + 2 * offset, 500)
    } else {
        (500, 500 + 2 * offset)
    };
    vec![
        ("MSA", "bias", a),
        ("MSB", "bias", b),
        ("MG1", "g", 500),
        ("MG0", "g", 500),
    ]
}

/// `text` placed on `pdk` of `devices`, `pairs` of them declared symmetric.
fn place(
    tag: &str,
    pdk: &str,
    text: &str,
    devices: &[Device],
    pairs: &[(&str, &str)],
) -> PlacedFixture {
    let block = reaching::block(pdk, devices, &[], pairs);
    reaching::placed(tag, pdk, text, &block)
}

/// The construction sites of `expanded`'s graph, by name.
fn sites(expanded: &Expanded) -> Vec<String> {
    expanded
        .graph
        .as_option()
        .map(|g| g.sites.iter().map(|s| s.name.clone()).collect())
        .unwrap_or_default()
}

/// `placed` expanded, lowered and finished, or a panic with what refused it,
/// tagged by `label`: the alternative that the lowering chose of each site,
/// by the site's name, and the constructions that the expansion made.
fn drawn(label: &str, placed: PlacedFixture) -> (Vec<(String, String)>, Vec<String>) {
    let expanded =
        reaching::expanded(&placed).unwrap_or_else(|said| panic!("{label}: refused: {said}"));
    let constructions = expanded.constructions.clone();
    let mut lowered = reaching::lowered(placed, expanded)
        .unwrap_or_else(|e| panic!("{label}: refused: {}", e.refusal.failure.said()));
    let chosen = lowered
        .drawing
        .choices
        .last()
        .map(|bytes| {
            let choices = <Choices as buffa::Message>::decode_from_slice(bytes)
                .expect("the lowering's choices");
            choices
                .sites
                .iter()
                .map(|s| (s.site.clone(), s.alternative.clone()))
                .collect()
        })
        .unwrap_or_default();
    finished(label, &mut lowered);
    (chosen, constructions)
}

/// `lowered` finished as the drawing step finishes it: what the expansion
/// says of the cell, then `finish`'s checks, which find no open or short.
/// The fixtures' block has ports that these diagrams pin nowhere, which
/// `finish` refuses alone.
fn finished(label: &str, lowered: &mut LoweredFixture) {
    let name = format!(
        "{}.stk",
        label.replace(|c: char| !c.is_ascii_alphanumeric(), "_")
    );
    let said = draw_lowering::Said {
        block: "fixture",
        name: &name,
        path: OsStr::new(&name),
        script: false,
    };
    draw_lowering::applied::said(
        &mut lowered.drawing,
        &lowered.inputs,
        &lowered.expanded,
        &said,
    )
    .unwrap_or_else(|r| panic!("{label}: said: {}", r.failure.said()));
    let (checked, failure) = draw_finishing::checked(&mut lowered.drawing, &mut lowered.inputs);
    if let Some(failure) = failure {
        panic!("{label}: finish failed: {}", failure.said());
    }
    if let Some(refusal) = &checked.refusal {
        let words = refusal.to_lowercase();
        assert!(
            !words.contains("short") && !words.contains("open"),
            "{label}: finish found the routing's nets apart or joined: {refusal}"
        );
    }
}

#[test]
fn the_latchs_wire_draws_its_construction_at_every_offset() {
    // Under what two vias need (250 nm), past it (750 nm) and near the
    // envelope (2500 nm), a site that the lowering chooses an alternative
    // of; past the envelope, six times m1's pitch (2760 nm on gf180mcuD,
    // 1680 nm on sky130A), the plain fallback of two vias. The upper strap
    // right of the lower one and left of it.
    for pdk in PDKS {
        for offset in [250, 750, 2500, 3500] {
            for upper_right in [true, false] {
                let label = format!("{pdk} latch {offset} nm, upper right {upper_right}");
                let text = diagram("MSA MG1", "MSB MG0", COLUMN, &track(LATCH), "", "");
                let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
                let placed = place(&tag, pdk, &text, &two_rows(offset, upper_right), &[]);
                let (u, l) = (
                    straps(&placed.rows, "upper")[0].1.clone(),
                    straps(&placed.rows, "lower")[0].1.clone(),
                );
                let left =
                    |s: &cell_rust_proto::ledare::Shape| s.rect.as_option().map_or(0, |r| r.x0);
                let apart = if upper_right {
                    left(&u) - left(&l)
                } else {
                    left(&l) - left(&u)
                };
                assert_eq!(apart, offset, "{label}: the straps as placed");
                let (chosen, constructions) = drawn(&label, placed);
                assert_eq!(constructions.len(), 1, "{label}: {constructions:?}");
                let opens = offset <= if pdk == "gf180mcuD" { 2760 } else { 1680 };
                assert_eq!(chosen.len(), usize::from(opens), "{label}: {chosen:?}");
            }
        }
    }
}

/// The devices of two halves of a row each, mirrored about the axis: the
/// upper row's `MG1 MSA | MSB MG2` over the lower one's `MG0 MSC | MSD
/// MG3`, each half placed from the axis out, MSC and MSD 250 nm the longer,
/// so that each lower strap stands outside the upper one of its half, 250
/// nm from it; and the pairs that the rows' mirror declares symmetric.
fn halves() -> (Vec<Device>, Vec<(&'static str, &'static str)>) {
    (
        vec![
            ("MSA", "bias", 500),
            ("MSB", "bias", 500),
            ("MSC", "bias", 750),
            ("MSD", "bias", 750),
            ("MG1", "g", 500),
            ("MG2", "g", 500),
            ("MG0", "g", 500),
            ("MG3", "g", 500),
        ],
        vec![
            ("MG1", "MG2"),
            ("MG0", "MG3"),
            ("MSA", "MSB"),
            ("MSC", "MSD"),
        ],
    )
}

#[test]
fn a_mirror_x_pairs_two_constructions_each_the_others_image() {
    // One wire over both halves, its column on the axis between them: the
    // two pairs' sites are each other's images, and the lowering chooses
    // each the image of the other's alternative.
    let symmetry = "                mirror_x(columns = {c: c}),\n";
    let wire = "wire(\"g\", gate(left(upper), \"g\"), gate(left(lower), \"g\"), c, \
                gate(right(upper), \"g\"), gate(right(lower), \"g\"))";
    let (devices, pairs) = halves();
    for pdk in PDKS {
        let label = format!("{pdk} mirror_x");
        let text = diagram(
            "MG1 MSA | MSB MG2",
            "MG0 MSC | MSD MG3",
            COLUMN,
            &track(wire),
            symmetry,
            "",
        );
        let placed = place("mirror_x", pdk, &text, &devices, &pairs);
        let expanded = reaching::expanded(&placed).unwrap_or_else(|s| panic!("{label}: {s}"));
        let graph = expanded.graph.as_option().expect("a graph");
        assert_eq!(graph.sites.len(), 2, "{label}: {:?}", sites(&expanded));
        for site in &graph.sites {
            assert_eq!(site.images.len(), 1, "{label}: {}", site.name);
        }
        let (chosen, _) = drawn(&label, placed);
        assert_eq!(chosen.len(), 2, "{label}: {chosen:?}");
        let family = constructions::family(constructions::ON_TRACK).expect("the family");
        let image = constructions::mapped(
            family,
            graph_rust_proto::ledare::routing::correspondence::Transform::MIRROR_X,
            &chosen[0].1,
        )
        .expect("an image");
        assert_eq!(image.to, chosen[1].1, "{label}: {chosen:?}");
    }
}

#[test]
fn a_half_turn_about_a_pairs_own_middle_is_refused_by_the_lowering() {
    // MG1 125 nm right of the middle and MG0 125 nm left of it, a column on
    // each side, each the other's image: the half turn maps the pair's site
    // onto itself, so the lowering may take only an alternative that is its
    // own image, one aligned via or a via each, and the straps stand too
    // far off for one and too near for two. The expansion makes the site
    // with its own image, and the lowering's conflict names the site's
    // reaches, none of which is its own image under a half turn.
    let devices = [
        ("MSA", "bias", 750),
        ("MSB", "bias", 500),
        ("MSC", "bias", 500),
        ("MSD", "bias", 750),
        ("MG1", "g", 500),
        ("MG0", "g", 500),
    ];
    let columns = format!("{COLUMN}                d := column(\"g\", to = \"bottom\"),\n");
    let wire = "wire(\"g\", c, gate(upper, \"g\"), gate(lower, \"g\"), d)";
    let symmetry = "                half_turn(within = [upper, lower], columns = {c: d}),\n";
    for pdk in PDKS {
        let label = format!("{pdk} half_turn");
        let text = diagram(
            "MSA MG1 MSB",
            "MSC MG0 MSD",
            &columns,
            &track(wire),
            symmetry,
            "",
        );
        let placed = place("half_turn", pdk, &text, &devices, &[]);
        let expanded = reaching::expanded(&placed).unwrap_or_else(|s| panic!("{label}: {s}"));
        let graph = expanded.graph.as_option().expect("a graph");
        assert_eq!(graph.sites.len(), 1, "{label}");
        assert_eq!(graph.sites[0].images.len(), 1, "{label}");
        assert_eq!(
            graph.sites[0].images[0].site, graph.sites[0].name,
            "{label}"
        );
        let refused = reaching::lowered(placed, expanded)
            .err()
            .unwrap_or_else(|| panic!("{label}: drawn"));
        let said = refused.refusal.failure.said();
        assert!(
            said.contains("contradictory geometry constraints")
                && said.contains("maps onto none of its images' alike"),
            "{label}: {said}"
        );
    }
}

/// Four rows under `mirror_y(columns = {...})`: each channel's wire, `wire`
/// with `FIRST` and `SECOND` for its rows and `@C` and `@D` for its columns,
/// `c1` and `d1` above the axis and `c2` and `d2` below it, which the
/// statement pairs as `pairs` writes them.
fn four_rows_columns(columns: &str, wire: &str, pairs: &str) -> String {
    let wire = |first: &str, second: &str, c: &str, d: &str| {
        wire.replace("FIRST", first)
            .replace("SECOND", second)
            .replace("@C", c)
            .replace("@D", d)
    };
    format!(
        r#"layout(
    frames = [
        frame(
            columns = [
                left_end(top, r1, r2, r3, r4, ground),
{columns}                right_end(top, r1, r2, r3, r4, ground),
            ],
            rows = [
                top := rail("vss"),
                r1 := row("S1 G1", sd = "up"),
                t1 := track({}),
                r2 := row("S2 G2", sd = "down"),
                r3 := row("S3 G3", sd = "up"),
                t2 := track({}),
                r4 := row("S4 G4", sd = "down"),
                ground := rail("vss"),
            ],
            symmetry = [
                mirror_y(columns = {{{pairs}}}),
            ],
        ),
    ],
)
"#,
        wire("r1", "r2", "c1", "d1"),
        wire("r3", "r4", "c2", "d2"),
    )
}

#[test]
fn a_mirror_y_of_four_rows_with_paired_columns_on_both_sides_draws() {
    // PR #320's refused case: each channel's wire between a paired column
    // on each side, `c1` and `d1` above the axis, `c2` and `d2` below it,
    // where the keeper rule mapped one pair's keeping strap to the other's
    // reaching one and refused all four joins. The two sites are each
    // other's images, the upper and lower joins exchanged, and both draw.
    let devices = [
        ("S1", "bias", 1000),
        ("S2", "bias", 500),
        ("S3", "bias", 500),
        ("S4", "bias", 1000),
        ("G1", "g", 500),
        ("G2", "g", 500),
        ("G3", "g", 500),
        ("G4", "g", 500),
    ];
    let wire = "wire(\"g\", @C, gate(FIRST, \"g\"), gate(SECOND, \"g\"), @D)";
    let columns = "                c1 := column(\"g\", to = \"top\", pin = \"top\"),\n                \
                   c2 := column(\"g\", to = \"bottom\", pin = \"bottom\"),\n                \
                   d1 := column(\"g\", to = \"top\"),\n                \
                   d2 := column(\"g\", to = \"bottom\"),\n";
    for pdk in PDKS {
        let label = format!("{pdk} mirror_y(columns = {{c1: c2, d1: d2}})");
        let text = four_rows_columns(columns, wire, "c1: c2, d1: d2");
        let placed = place("mirror_y_columns_two", pdk, &text, &devices, &[]);
        let expanded = reaching::expanded(&placed).unwrap_or_else(|s| panic!("{label}: {s}"));
        let graph = expanded.graph.as_option().expect("a graph");
        assert_eq!(graph.sites.len(), 2, "{label}: {:?}", sites(&expanded));
        let (chosen, _) = drawn(&label, placed);
        let family = constructions::family(constructions::ON_TRACK).expect("the family");
        let image = constructions::mapped(
            family,
            graph_rust_proto::ledare::routing::correspondence::Transform::MIRROR_Y,
            &chosen[0].1,
        )
        .expect("an image");
        assert_eq!(image.to, chosen[1].1, "{label}: {chosen:?}");
    }
}
