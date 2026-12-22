// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of two rows' gate straps of one wire that the expansion makes a
//! construction of the catalogue's (stick/expansion/opposing.rs;
//! proposals/done/lowering_construction_choices.md, step 4), each diagram placed
//! on real rows, expanded, lowered through production `draw_lowering`, and
//! finished: its connectivity and its statements' checks. The latch's wire
//! at offsets under what two vias need, past it and past the family's
//! envelope, the upper strap right or left; a `mirror_x` of two pairs, each
//! the other's image; a `half_turn` about a pair's own middle, its own
//! image, which has no construction that is its own image there and which
//! the lowering refuses; PR #320's `mirror_y` of four rows with paired
//! columns on both sides, which the expansion's keeper rule refused and
//! which draws now; and PR #320's cramped neighbour, two marked straps
//! stating `cuts = "two_x"` beside another net's strap, which its keeper
//! rule refused one way round, and of which the lowering now takes the
//! unobstructed strap's via, its cell clean by the repository's DRC; a
//! `mirror_x` that maps two pairs' upper joins alone, whose fallbacks' upper
//! vias alone it pairs; and one of two wires of the two joins alone, whose
//! fallbacks' vias it pairs, and which it refuses where an order keeps one
//! wire's run. Of two straps that stand aligned (decisions/routing.md, "Two
//! rows' contacts, or two rows' gate straps, that face each other on one wire
//! are joined as the construction catalogue offers, ..."): `cuts` two ways,
//! which open a site of a via each that the lowering finds no room for at one
//! window; a wire of the two alone beside another net's strap, which opens
//! and joins them on metal 1; and a `mirror_x` of two such wires, one beside
//! it, which opens both.

use std::ffi::OsStr;

use expansion_cases::reaching::{self, diagram, straps, straps_of};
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
    let (chosen, constructions, _) = drawn_whole(label, placed);
    (chosen, constructions)
}

/// [`drawn`], and the finished drawing.
fn drawn_whole(
    label: &str,
    placed: PlacedFixture,
) -> (Vec<(String, String)>, Vec<String>, LoweredFixture) {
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
    (chosen, constructions, lowered)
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

/// The mandatory DRC violations of the cell that `lowered` drew, as the
/// repository's decks find them.
fn violations(lowered: &LoweredFixture, name: &str) -> i64 {
    let tech = &lowered.inputs.tech;
    let library = cell_rust_proto::ledare::Library {
        cells: vec![draw_finishing::cell_message(name, &lowered.drawing.cell)],
        top: name.into(),
        pdk: tech.pdk().name.clone(),
        ..Default::default()
    };
    let report = drc_cases::mandatory(drc_cases::violations(
        tech,
        &library,
        name,
        &drc_cases::program(),
        &drc_cases::outputs(&tech.pdk().name),
    ));
    report.violations
}

/// The left edge of `shape`'s rectangle.
fn left(shape: &cell_rust_proto::ledare::Shape) -> i64 {
    shape.rect.as_option().map_or(0, |r| r.x0)
}

/// The middle of `shape`'s rectangle across x.
fn middle(shape: &cell_rust_proto::ledare::Shape) -> i64 {
    shape.rect.as_option().map_or(0, |r| (r.x0 + r.x1) / 2)
}

/// Rectangles drawn of a net, each with the via that owns it.
type Owned = Vec<(String, cell_rust_proto::ledare::Rect)>;

/// The cuts of "g" between metal 1 and metal 2 that `lowered` drew, each
/// with its via, left to right; and the metal 1 that its vias drew, each
/// with its via.
fn vias_of_g(lowered: &LoweredFixture) -> (Owned, Owned) {
    let on = |layer: &str| {
        let mut found: Vec<_> = lowered
            .drawn
            .shapes
            .iter()
            .filter_map(|o| o.shape.as_option().map(|s| (o.owner.clone(), s)))
            .filter(|(_, s)| s.layer == layer && s.net == "g")
            .filter_map(|(owner, s)| s.rect.as_option().map(|r| (owner, r.clone())))
            .collect();
        found.sort_by_key(|(_, r)| r.x0);
        found
    };
    let cuts = on("via1");
    let pads = on("m1")
        .into_iter()
        .filter(|(owner, _)| cuts.iter().any(|(via, _)| via == owner))
        .collect();
    (cuts, pads)
}

#[test]
fn a_cramped_neighbour_leaves_the_two_x_via_to_the_unobstructed_strap() {
    // PR #320's cramped case (construction_qualification.rs's
    // `Neighbour::Cramped`): both straps marked and stating `cuts =
    // "two_x"`, and MH0's strap of "h" right of the lower one in its row,
    // "h"'s track, to the cell's right edge, above "g"'s, so that its strap
    // stands beside "g"'s track. PR #320's keeper rule drew its via at one
    // strap alone, and refused the pair where that strap had no room. The
    // site's lowering takes one via that both straps share, its two cuts
    // side by side, whichever strap keeps it:
    // - 260 nm apart, PR #320's, the upper strap right of the lower one and
    //   left of it, with room at either strap;
    // - the upper strap right of the lower one and near enough "h"'s that
    //   its via, as wide as the one drawn, would stand nearer "h"'s strap
    //   than metal 1's space (1000 nm on gf180mcuD, 900 nm on sky130A, under
    //   where the qualification finds no construction): the lower strap's,
    //   which the upper strap's escape reaches.
    // Each cell passes the repository's DRC.
    let tracks = "                h := track(wire(\"h\", gate(lower, \"h\"), to = [\"right\"], \
                  pin = \"right\")),\n                \
                  t := track(wire(\"g\", c, gate(upper, \"g\", cuts = \"two_x\"), \
                  gate(lower, \"g\", cuts = \"two_x\"))),\n";
    let text = diagram("MSA MG1", "MSB MG0 MH0", COLUMN, tracks, "", "");
    let critical = ["MG0", "MG1"];
    let devices = |(a, b): (i64, i64)| {
        vec![
            ("MSA", "bias", a),
            ("MSB", "bias", b),
            ("MG1", "g", 500),
            ("MG0", "g", 500),
            ("MH0", "h", 500),
        ]
    };
    for pdk in PDKS {
        // The rows, which the placement centres, MH0 in the lower one
        // alone: the lower strap's place right of the upper one with the
        // spacers even, from which the spacers move the upper strap.
        let even = {
            let tag = format!("cramped_{pdk}_even");
            let block = reaching::block(pdk, &devices((500, 500)), &critical, &[]);
            let placed = reaching::placed(&tag, pdk, &text, &block);
            left(&straps(&placed.rows, "lower")[0].1) - left(&straps(&placed.rows, "upper")[0].1)
        };
        let near = if pdk == "gf180mcuD" { 1000 } else { 900 };
        for (offset, upper_right, upper_keeps) in
            [(260, true, true), (260, false, false), (near, true, false)]
        {
            let label = format!("{pdk} cramped two_x {offset} nm, upper right {upper_right}");
            let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
            // The upper strap's move right of where it stands even, twice
            // over in its spacer's length, as the row is centred.
            let shift = even + if upper_right { offset } else { -offset };
            let spacers = if shift >= 0 {
                (500 + 2 * shift, 500)
            } else {
                (500, 500 - 2 * shift)
            };
            let block = reaching::block(pdk, &devices(spacers), &critical, &[]);
            let placed = reaching::placed(&tag, pdk, &text, &block);
            let (upper, lower) = (
                straps(&placed.rows, "upper")[0].1.clone(),
                straps(&placed.rows, "lower")[0].1.clone(),
            );
            let h = straps_of(&placed.rows, "lower", "h")[0].1.clone();
            assert_eq!(
                left(&upper) - left(&lower),
                if upper_right { offset } else { -offset },
                "{label}: the straps as placed"
            );
            assert!(left(&h) > left(&lower), "{label}: MH0 right of MG0");
            let (chosen, constructions, lowered) = drawn_whole(&label, placed);
            assert_eq!(constructions.len(), 1, "{label}: {constructions:?}");
            let reach = match (upper_keeps, upper_right) {
                (true, true) => "reach_upper_right",
                (true, false) => "reach_upper_left",
                (false, true) => "reach_lower_left",
                (false, false) => "reach_lower_right",
            };
            assert_eq!(chosen.len(), 1, "{label}: {chosen:?}");
            assert_eq!(chosen[0].1, reach, "{label}: {chosen:?}");
            // One via of "g", its two cuts side by side along x, centred
            // over the keeping strap.
            let (cuts, pads) = vias_of_g(&lowered);
            assert_eq!(cuts.len(), 2, "{label}: {cuts:?}");
            assert_eq!(cuts[0].0, cuts[1].0, "{label}: one via: {cuts:?}");
            assert_eq!(
                (cuts[0].1.y0, cuts[0].1.y1),
                (cuts[1].1.y0, cuts[1].1.y1),
                "{label}: side by side: {cuts:?}"
            );
            assert!(cuts[0].1.x1 < cuts[1].1.x0, "{label}: {cuts:?}");
            let keeping = if upper_keeps { &upper } else { &lower };
            assert!(
                ((cuts[0].1.x0 + cuts[1].1.x1) / 2 - middle(keeping)).abs() <= 5,
                "{label}: over the keeping strap {:?}: {cuts:?}",
                keeping.rect
            );
            if !upper_keeps && upper_right {
                // The via's metal 1, moved over the upper strap, would
                // stand nearer "h"'s strap, beside the track, than metal
                // 1's space.
                let (_, pad) = &pads[0];
                let half = (pad.x1 - pad.x0) / 2;
                let space = lowered.inputs.tech.space("m1", None).expect("m1's space");
                let r = h.rect.as_option().expect("h's strap");
                assert!(
                    r.y0 < pad.y1 && pad.y0 < r.y1,
                    "{label}: h's strap {r:?} beside the via's metal 1 {pad:?}"
                );
                assert!(
                    middle(&upper) + half + space > r.x0,
                    "{label}: room for the via at the upper strap, h's strap at {}",
                    r.x0
                );
            }
            assert_eq!(violations(&lowered, &tag), 0, "{label}: DRC");
        }
    }
}

/// The pairs of `expanded`'s correspondences, each with its two names in
/// the order written.
fn correspondence_pairs(expanded: &Expanded) -> Vec<(String, String)> {
    expanded
        .graph
        .as_option()
        .expect("a graph")
        .correspondences
        .iter()
        .flat_map(|c| c.pairs.iter().map(|p| (p.first.clone(), p.second.clone())))
        .collect()
}

/// Whether `pairs` pairs `a` with `b`, either way round.
fn pairs_with(pairs: &[(String, String)], a: &str, b: &str) -> bool {
    pairs
        .iter()
        .any(|(x, y)| (x == a && y == b) || (x == b && y == a))
}

/// Whether `expanded`'s graph has a via `name`.
fn has_via(expanded: &Expanded, name: &str) -> bool {
    expanded
        .graph
        .as_option()
        .expect("a graph")
        .nodes
        .iter()
        .any(|n| {
            matches!(&n.kind, Some(graph_rust_proto::ledare::routing::node::Kind::Via(v))
                if v.name == name)
        })
}

#[test]
fn a_mirror_x_of_two_pairs_upper_joins_alone_pairs_their_upper_vias_alone() {
    // The upper row's halves mirrored about the axis and the lower row
    // `MSE MG0 MSC MG3`, of no halves, MSE 500 nm and MSC 4200 nm long,
    // so that each lower strap stands outside the upper one of its half but
    // not at the other's mirror place, the left one within the envelope
    // (830 nm on gf180mcuD, 1070 nm on sky130A, as placed) and the right one
    // 1850 nm out. The `mirror_x` maps the upper joins,
    // not the lower ones, so neither pair is a site, which would make the
    // lower vias images too: each takes its fallback, two vias on the
    // wire's run, and the correspondence pairs the upper ones' slots alone.
    let devices = [
        ("MSA", "bias", 500),
        ("MSB", "bias", 500),
        ("MSE", "bias", 500),
        ("MSC", "bias", 4200),
        ("MG1", "g", 500),
        ("MG2", "g", 500),
        ("MG0", "g", 500),
        ("MG3", "g", 500),
    ];
    let pairs = [("MG1", "MG2"), ("MSA", "MSB")];
    let tracks =
        "                t := track(wire(\"g\", gate(upper, \"g\"), gate(lower, \"g\"))),\n";
    for pdk in PDKS {
        let label = format!("{pdk} mirror_x of the upper joins alone");
        let text = diagram(
            "MG1 MSA | MSB MG2",
            "MSE MG0 MSC MG3",
            "",
            tracks,
            "                mirror_x(),\n",
            "",
        );
        let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        let placed = place(&tag, pdk, &text, &devices, &pairs);
        let mid = |s: &(String, cell_rust_proto::ledare::Shape)| middle(&s.1);
        let (u, l): (Vec<i64>, Vec<i64>) = (
            straps(&placed.rows, "upper").iter().map(mid).collect(),
            straps(&placed.rows, "lower").iter().map(mid).collect(),
        );
        let axis = u[0] + u[1];
        assert_ne!(
            l[0] + l[1],
            axis,
            "{label}: the lower straps mirrored: {u:?} {l:?}"
        );
        let expanded = reaching::expanded(&placed).unwrap_or_else(|s| panic!("{label}: {s}"));
        assert_eq!(
            sites(&expanded),
            Vec::<String>::new(),
            "{label}: {u:?} {l:?}"
        );
        let made = &expanded.constructions;
        assert_eq!(made.len(), 2, "{label}: {u:?} {l:?} {made:?}");
        let via = |site: &str, end: &str| format!("{site}.{end}");
        for site in made {
            assert!(
                has_via(&expanded, &via(site, "upper_via")),
                "{label}: {site}"
            );
            assert!(
                has_via(&expanded, &via(site, "lower_via")),
                "{label}: {site}"
            );
        }
        let paired = correspondence_pairs(&expanded);
        assert!(
            pairs_with(
                &paired,
                &via(&made[0], "upper_via"),
                &via(&made[1], "upper_via")
            ),
            "{label}: {paired:?}"
        );
        for site in made {
            let lower = via(site, "lower_via");
            assert!(
                !paired.iter().any(|(a, b)| *a == lower || *b == lower),
                "{label}: {lower} paired: {paired:?}"
            );
        }
        drawn(&label, placed);
    }
}

#[test]
fn a_mirror_x_of_a_wire_that_keeps_its_run_and_one_that_doesnt_is_refused() {
    // Two wires of the two joins alone, each other's images, each lower
    // strap 3000 nm outside the upper one of its half, past the envelope on
    // both PDKs, and a track of "bias" on m3 below them. Alone, each wire is
    // its construction whole (`opposing_joins_direct`), and the
    // correspondence pairs each of its fallback's vias with its image's.
    // Where an `above` orders the left wire above the "bias" track on m2,
    // it keeps its run (`opposing_joins_on_track`), and the right one
    // doesn't: the one's vias land on its run and the other's are a
    // bridge's ends, of which none can be another's image, so the expansion
    // refuses the statement, saying what keeps the one's run, rather than
    // pairing nothing or vias that the lowering would refuse.
    let (mut devices, pairs) = halves();
    for d in &mut devices {
        if matches!(d.0, "MSC" | "MSD") {
            d.2 = 3500;
        }
    }
    let tracks = |label: &str| {
        format!(
            "                t := track({label}wire(\"g\", gate(left(upper), \"g\"), \
             gate(left(lower), \"g\")), wire(\"g\", gate(right(upper), \"g\"), \
             gate(right(lower), \"g\"))),\n                \
             h := track(wire(\"bias\", gate(left(lower), \"bias\"), \
             gate(right(lower), \"bias\"), layer = \"m3\")),\n"
        )
    };
    for pdk in PDKS {
        let label = format!("{pdk} mirror_x of two direct wires");
        let text = diagram(
            "MG1 MSA | MSB MG2",
            "MG0 MSC | MSD MG3",
            "",
            &tracks(""),
            "                mirror_x(),\n",
            "",
        );
        let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        let placed = place(&tag, pdk, &text, &devices, &pairs);
        let expanded = reaching::expanded(&placed).unwrap_or_else(|s| panic!("{label}: {s}"));
        assert_eq!(sites(&expanded), Vec::<String>::new(), "{label}");
        let made = expanded.constructions.clone();
        assert_eq!(made.len(), 2, "{label}: {made:?}");
        let paired = correspondence_pairs(&expanded);
        for end in ["vu", "vl"] {
            let (a, b) = (format!("{}.{end}", made[0]), format!("{}.{end}", made[1]));
            assert!(has_via(&expanded, &a) && has_via(&expanded, &b), "{label}");
            assert!(pairs_with(&paired, &a, &b), "{label}: {a}, {b}: {paired:?}");
        }
        drawn(&label, placed);
        let label = format!("{pdk} mirror_x of an ordered wire and a direct one");
        let text = diagram(
            "MG1 MSA | MSB MG2",
            "MG0 MSC | MSD MG3",
            "",
            &tracks("gl := "),
            "                mirror_x(),\n",
            "        above(gl, h, layers = [\"m2\"]),\n",
        );
        let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        let placed = place(&tag, pdk, &text, &devices, &pairs);
        let said = reaching::expanded(&placed)
            .err()
            .unwrap_or_else(|| panic!("{label}: expanded"));
        assert!(
            said.contains("mirror_x()")
                && said.contains("keeps a run of its own on its track")
                && said.contains("is the two joins alone"),
            "{label}: {said}"
        );
    }
}

#[test]
fn an_authored_m1_order_on_an_opposing_pairs_via_slots_reaches_lowering() {
    // A wire of two opposing gate straps on m2 ordered on m1 above a track
    // on m3: `run_ordered` keeps the m2 run (`opposing_joins_on_track`) and
    // exposes the pair's via slots in `Made.metal`, so the authored m1 order
    // names both via slots and lowers cleanly both inside the coarse envelope
    // (open site) and past it (`two_vias` fallback).
    let tracks = "\
                t := track(wire(\"g\", gate(upper, \"g\"), gate(lower, \"g\"))),\n\
                h := track(wire(\"bias\", gate(lower, \"bias\"), layer = \"m3\")),\n";
    let statements = "        above(t, h, layers = [\"m1\"]),\n";
    for pdk in PDKS {
        for offset in [300, 3500] {
            let label = format!("{pdk} authored m1 order at {offset} nm");
            let text = diagram("MSA MG1", "MSB MG0", "", tracks, "", statements);
            let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
            let placed = place(&tag, pdk, &text, &two_rows(offset, false), &[]);
            let expanded = reaching::expanded(&placed).unwrap_or_else(|s| panic!("{label}: {s}"));
            let site = &expanded.constructions[0];
            let graph = expanded.graph.as_option().unwrap();
            for slot in ["upper_via", "lower_via"] {
                let expected = format!("{site}.{slot}");
                assert!(
                    graph.orders.iter().any(|o| {
                        o.label == "above(t, h, layers = [\"m1\"])"
                            && o.layers == ["m1"]
                            && o.items.first().is_some_and(|i| i == &expected)
                    }),
                    "{label}: missing m1 order for {expected} in {:?}",
                    graph.orders
                );
            }
            let (chosen, _) = drawn(&label, placed);
            assert_eq!(
                chosen.len(),
                usize::from(offset == 300),
                "{label}: {chosen:?}"
            );
        }
    }
}

#[test]
fn a_mirror_x_of_a_direct_pair_and_an_aligned_shared_via_is_refused() {
    // Two wires on one track whose upper straps mirror under `mirror_x()`:
    // the left wire's lower strap is offset (taking `DIRECT`), while the
    // right wire's lower strap is aligned with its upper strap (taking a
    // single shared plain via with no bridge overhang). Pairing the `DIRECT`
    // fallback's bridge end with the plain via would fail lowering's overhang
    // symmetry check, so expansion refuses `mirror_x()` directly. Keeping a
    // run on the left wire (`above(gl, h, layers = ["m2"])`, `ON_TRACK`) lets
    // its fallback's `upper_via` pair with the plain shared via and draw.
    let devices = [
        ("MSA", "bias", 500),
        ("MG1", "g", 500),
        ("MSB", "bias", 500),
        ("MSC", "bias", 500),
        ("MG2", "g", 500),
        ("MSD", "bias", 500),
        ("MG0", "g", 500),
        ("ME1", "bias", 500),
        ("ME2", "bias", 500),
        ("ME4", "bias", 500),
        ("MG3", "g", 500),
        ("ME3", "bias", 500),
    ];
    let pairs = [
        ("MG1", "MG2"),
        ("MSA", "MSD"),
        ("MSB", "MSC"),
        ("ME2", "ME4"),
    ];
    let mirrored = [("ME1", "MG3"), ("ME3", "MG0")];
    let place_mirrored = |tag: &str, pdk: &str, text: &str| {
        let block = reaching::block_with_mirrored(pdk, &devices, &[], &pairs, &mirrored);
        reaching::placed(tag, pdk, text, &block)
    };
    let tracks = |label: &str| {
        format!(
            "                t := track({label}wire(\"g\", gate(left(upper), \"g\"), \
             gate(left(lower), \"g\")), wire(\"g\", gate(right(upper), \"g\"), \
             gate(right(lower), \"g\"))),\n                \
             h := track(wire(\"bias\", gate(left(lower), \"bias\"), \
             gate(right(lower), \"bias\"), layer = \"m3\")),\n"
        )
    };
    for pdk in PDKS {
        let label = format!("{pdk} mirror_x of direct pair and aligned shared via");
        let text = diagram(
            "MSA MG1 MSB | MSC MG2 MSD",
            "MG0 ME1 ME2 | ME4 MG3 ME3",
            "",
            &tracks(""),
            "                mirror_x(),\n",
            "",
        );
        let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        let placed = place_mirrored(&tag, pdk, &text);
        let mid = |s: &(String, cell_rust_proto::ledare::Shape)| middle(&s.1);
        let u: Vec<i64> = straps(&placed.rows, "upper").iter().map(mid).collect();
        let l: Vec<i64> = straps(&placed.rows, "lower").iter().map(mid).collect();
        assert_ne!(u[0], l[0], "{label}: left pair must be offset");
        assert_eq!(u[1], l[1], "{label}: right pair must be aligned");
        let said = reaching::expanded(&placed)
            .err()
            .unwrap_or_else(|| panic!("{label}: expanded"));
        assert!(
            said.contains("mirror_x()") && said.contains("plain join's via"),
            "{label}: {said}"
        );

        let label = format!("{pdk} mirror_x of ordered pair and aligned shared via");
        let text = diagram(
            "MSA MG1 MSB | MSC MG2 MSD",
            "MG0 ME1 ME2 | ME4 MG3 ME3",
            "",
            &tracks("gl := "),
            "                mirror_x(),\n",
            "        above(gl, h, layers = [\"m2\"]),\n",
        );
        let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        let placed = place_mirrored(&tag, pdk, &text);
        let expanded = reaching::expanded(&placed).unwrap_or_else(|s| panic!("{label}: {s}"));
        assert_eq!(sites(&expanded), Vec::<String>::new(), "{label}");
        assert_eq!(expanded.constructions.len(), 1, "{label}");
        let upper_slot = format!("{}.upper_via", expanded.constructions[0]);
        let paired = correspondence_pairs(&expanded);
        assert!(
            paired
                .iter()
                .any(|(a, b)| *a == upper_slot || *b == upper_slot),
            "{label}: {upper_slot} not paired in {paired:?}"
        );
        drawn(&label, placed);
    }
}

#[test]
fn a_mirror_y_about_a_track_of_mirror_x_paired_opposing_wires_draws() {
    // Two `ON_TRACK` opposing-join wires on `t_mid`, kept as `ON_TRACK`
    // because `mirror_y(..., about = t_mid)` names `t_mid`, whose heights
    // `mirror_x()` ties through their construction via slots: `anchor_about_track`
    // must unite each slot with its run so `t_mid` resolves as one height
    // rather than being refused as two separate runs, and the diagram lowers
    // and draws cleanly on both PDKs.
    let (devices, pairs) = halves();
    let columns = "\
                vss_c := column(\"vss\"),\n\
                a := column(\"vss\"),\n\
                c := column(\"vss\"),\n";
    let tracks = "\
                ta := track(wire(\"vss\", vss_c, a, layer = \"m4\")),\n\
                t_mid := track(wire(\"g\", gate(left(upper), \"g\"), gate(left(lower), \"g\")), \
                 wire(\"g\", gate(right(upper), \"g\"), gate(right(lower), \"g\"))),\n\
                tc := track(wire(\"vss\", vss_c, c, layer = \"m4\")),\n";
    let symmetry = "\
                mirror_x(),\n\
                mirror_y(columns = {a: c}, within = [ta, tc], about = t_mid),\n";
    for pdk in PDKS {
        let label = format!("{pdk} mirror_y about track of mirror_x-paired opposing wires");
        let text = format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, ground),
                right_end(upper, lower, ground),
{columns}            ],
            rows = [
                upper := row(\"MG1 MSA | MSB MG2\", sd = \"up\"),
{tracks}                lower := row(\"MG0 MSC | MSD MG3\", sd = \"down\"),
                ground := rail(\"vss\", vss_c),
            ],
            symmetry = [
{symmetry}            ],
        ),
    ],
)
"
        );
        let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        let placed = place(&tag, pdk, &text, &devices, &pairs);
        let expanded = reaching::expanded(&placed).unwrap_or_else(|s| panic!("{label}: {s}"));
        assert_eq!(sites(&expanded).len(), 2, "{label}: {:?}", sites(&expanded));
        let graph = expanded.graph.as_option().unwrap();
        assert!(
            graph.correspondences.iter().any(|corr| {
                corr.pairs
                    .iter()
                    .any(|p| p.first == p.second && p.first.starts_with("t_mid."))
            }),
            "{label}: expected self-pair anchoring mirror_y to t_mid in {:?}",
            graph.correspondences
        );
        let (chosen, _) = drawn(&label, placed);
        assert_eq!(chosen.len(), 2, "{label}: {chosen:?}");
    }
}

/// A track of "h" whose wire takes the lower row's strap of "h", which
/// escapes up into the gap between the rows, to the cell's right edge, on
/// metal 3, which orders nothing of "g"'s wire on metal 2.
const H_TRACK: &str = "                h := track(wire(\"h\", gate(lower, \"h\"), to = [\"right\"], \
                       pin = \"right\", layer = \"m3\")),\n";

/// The upper row's spacer and gate over the lower row's spacer, gate and
/// MH0 of "h" beside it, the spacers' lengths `a` and `b` in nm.
fn beside_h(a: i64, b: i64) -> Vec<Device> {
    vec![
        ("MSA", "bias", a),
        ("MSB", "bias", b),
        ("MG1", "g", 500),
        ("MG0", "g", 500),
        ("MH0", "h", 500),
    ]
}

/// `text`, of rows `MSA MG1` over `MSB MG0 MH0`, placed on `pdk` with the
/// two straps of "g" of one window, aligned, and tagged by `label`.
fn aligned_beside_h(label: &str, pdk: &str, text: &str) -> PlacedFixture {
    let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
    // The lower strap's place right of the upper one with the spacers even,
    // from which the spacers move the upper strap, twice over as the row is
    // centred.
    let even = {
        let block = reaching::block(pdk, &beside_h(500, 500), &[], &[]);
        let placed = reaching::placed(&format!("{tag}_even"), pdk, text, &block);
        left(&straps(&placed.rows, "lower")[0].1) - left(&straps(&placed.rows, "upper")[0].1)
    };
    let (a, b) = if even >= 0 {
        (500 + 2 * even, 500)
    } else {
        (500, 500 - 2 * even)
    };
    let block = reaching::block(pdk, &beside_h(a, b), &[], &[]);
    let placed = reaching::placed(&tag, pdk, text, &block);
    let across = |row: &str| {
        let strap = &straps(&placed.rows, row)[0].1;
        strap.rect.as_option().map(|r| (r.x0, r.x1))
    };
    assert_eq!(
        across("upper"),
        across("lower"),
        "{label}: one window across"
    );
    placed
}

#[test]
fn aligned_straps_whose_cuts_differ_open_a_site_for_the_lowering_to_judge() {
    // The latch's straps of one window, their joins' `cuts` two ways, which
    // one via can't be: the expansion, which refused them as one shared via
    // stated two ways, opens a site whose slots each take their join's cuts,
    // offering a via each alone (`vias_distinct`). Of one window, the two
    // vias stand at one place across, which no order keeps apart, so the
    // lowering finds no construction, as step 3's qualification finds of
    // conflicting cuts under 775 nm on gf180mcuD and 555 nm on sky130A, and
    // its conflict names the site's two vias.
    let wire =
        "wire(\"g\", c, gate(upper, \"g\", cuts = \"one\"), gate(lower, \"g\", cuts = \"two_y\"))";
    for pdk in PDKS {
        let label = format!("{pdk} aligned with conflicting cuts");
        let text = diagram("MSA MG1", "MSB MG0 MH0", COLUMN, &track(wire), "", "");
        let placed = aligned_beside_h(&label, pdk, &text);
        let expanded = reaching::expanded(&placed).unwrap_or_else(|s| panic!("{label}: {s}"));
        let graph = expanded.graph.as_option().expect("a graph");
        assert_eq!(graph.sites.len(), 1, "{label}: {:?}", sites(&expanded));
        let offered: Vec<&str> = graph.sites[0]
            .alternatives
            .iter()
            .map(|a| a.name.as_str())
            .collect();
        assert_eq!(offered, ["two_vias"], "{label}");
        let site = graph.sites[0].name.clone();
        let refused = reaching::lowered(placed, expanded)
            .err()
            .unwrap_or_else(|| panic!("{label}: drawn"));
        let said = refused.refusal.failure.said();
        assert!(
            said.contains("contradictory geometry constraints")
                && said.contains(&format!("{site}.two_vias.vl and {site}.two_vias.vu"))
                && said.contains("no order keeps them apart"),
            "{label}: {said}"
        );
    }
}

#[test]
fn a_crowded_wire_of_two_aligned_straps_alone_joins_them_on_metal_1() {
    // A wire of the two straps alone, of one window, and MH0's strap of
    // "h" beside the lower one, escaping up into their gap: on gf180mcuD,
    // 790 nm off, within twice metal 1's least width and space (920 nm),
    // the construction whole opens, and the lowering joins the straps on
    // metal 1 with no via (`aligned_m1`), where they shared one plain via
    // of metal 1 to metal 2 before; on sky130A, 640 nm off, beyond twice
    // its pitch (560 nm), they keep it. And a wire that keeps its run, by
    // its column, keeps it of one window however near "h" stands. Each cell
    // passes the repository's DRC.
    let alone = "wire(\"g\", gate(upper, \"g\"), gate(lower, \"g\"))";
    let latch = track(LATCH);
    for pdk in PDKS {
        for (name, columns, tracks, opens) in [
            (
                "alone",
                "",
                format!("{H_TRACK}{}", track(alone)),
                pdk == "gf180mcuD",
            ),
            ("with its run", COLUMN, format!("{H_TRACK}{latch}"), false),
        ] {
            let label = format!("{pdk} crowded aligned wire {name}");
            let text = diagram("MSA MG1", "MSB MG0 MH0", columns, &tracks, "", "");
            let placed = aligned_beside_h(&label, pdk, &text);
            let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
            let (chosen, constructions, lowered) = drawn_whole(&label, placed);
            let (cuts, _) = vias_of_g(&lowered);
            if opens {
                assert_eq!(constructions.len(), 1, "{label}: {constructions:?}");
                assert_eq!(chosen.len(), 1, "{label}: {chosen:?}");
                assert_eq!(chosen[0].1, "aligned_m1", "{label}: {chosen:?}");
                assert_eq!(cuts, [], "{label}: no via of \"g\"");
            } else {
                assert_eq!(constructions, Vec::<String>::new(), "{label}");
                assert_ne!(cuts, [], "{label}: one plain via");
            }
            assert_eq!(violations(&lowered, &tag), 0, "{label}: DRC");
        }
    }
}

#[test]
fn a_mirror_x_opens_an_aligned_pair_whose_image_alone_is_crowded() {
    // Two wires of two straps alone, each half's, each of one window and
    // each the other's image under a `mirror_x` of their track, and MH0's
    // strap of "h" beside the left lower strap alone, its spacer's image
    // MSE of "bias", which no wire takes. On gf180mcuD the left pair is
    // crowded and its image isn't: the statement opens both, each the
    // other's image, rather than pairing a construction's vias with a plain
    // one's, which it refused; the lowering joins both alike, and the cell
    // passes DRC. On sky130A neither is crowded, and both keep a plain via.
    let devices = [
        ("MSX", "bias", 500),
        ("MSA", "bias", 500),
        ("MSB", "bias", 500),
        ("MSY", "bias", 500),
        ("MG1", "g", 500),
        ("MG2", "g", 500),
        ("MH0", "h", 500),
        ("MSC", "bias", 500),
        ("MSD", "bias", 500),
        ("MSE", "bias", 500),
        ("MG0", "g", 500),
        ("MG3", "g", 500),
    ];
    let pairs = [
        ("MG1", "MG2"),
        ("MSA", "MSB"),
        ("MSX", "MSY"),
        ("MG0", "MG3"),
        ("MSC", "MSD"),
    ];
    let mirrored = [("MH0", "MSE")];
    let tracks = "                t := track(wire(\"g\", gate(left(upper), \"g\"), \
                  gate(left(lower), \"g\")), wire(\"g\", gate(right(upper), \"g\"), \
                  gate(right(lower), \"g\"))),\n                \
                  h := track(wire(\"h\", gate(left(lower), \"h\"), to = [\"left\"], \
                  pin = \"left\", layer = \"m3\")),\n";
    for pdk in PDKS {
        let label = format!("{pdk} mirror_x of an aligned pair crowded on one side");
        let text = diagram(
            "MSX MG1 MSA | MSB MG2 MSY",
            "MH0 MG0 MSC | MSD MG3 MSE",
            "",
            tracks,
            "                mirror_x(within = [t, t]),\n",
            "",
        );
        let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        let block = reaching::block_with_mirrored(pdk, &devices, &[], &pairs, &mirrored);
        let placed = reaching::placed(&tag, pdk, &text, &block);
        let mid = |s: &(String, cell_rust_proto::ledare::Shape)| middle(&s.1);
        let u: Vec<i64> = straps(&placed.rows, "upper").iter().map(mid).collect();
        let l: Vec<i64> = straps(&placed.rows, "lower").iter().map(mid).collect();
        assert_eq!(u, l, "{label}: each half's straps aligned");
        let expanded = reaching::expanded(&placed).unwrap_or_else(|s| panic!("{label}: {s}"));
        let graph = expanded.graph.as_option().expect("a graph");
        let opens = pdk == "gf180mcuD";
        assert_eq!(
            graph.sites.len(),
            if opens { 2 } else { 0 },
            "{label}: {:?}",
            sites(&expanded)
        );
        for site in &graph.sites {
            assert_eq!(site.family, constructions::DIRECT, "{label}: {}", site.name);
            assert_eq!(site.images.len(), 1, "{label}: {}", site.name);
        }
        drop(expanded);
        let (chosen, _, lowered) = drawn_whole(&label, placed);
        if opens {
            assert_eq!(chosen.len(), 2, "{label}: {chosen:?}");
            let family = constructions::family(constructions::DIRECT).expect("the family");
            let image = constructions::mapped(
                family,
                graph_rust_proto::ledare::routing::correspondence::Transform::MIRROR_X,
                &chosen[0].1,
            )
            .expect("an image");
            assert_eq!(image.to, chosen[1].1, "{label}: {chosen:?}");
        }
        assert_eq!(violations(&lowered, &tag), 0, "{label}: DRC");
    }
}

#[test]
fn out_of_stack_no_end_pads_keeps_shared_via_alternatives_through_lowering() {
    // A one-sided `no_end_pads(layers = ["m3"], at = [u])` on an m1-m2 pair
    // has no effect on the via stack. For an aligned pair (0 nm), expansion
    // keeps one plain shared via and lowering draws it; for a tight offset
    // pair (260 nm, where two_vias cannot fit), expansion and lowering's
    // `Sites::excluded` both keep the single-via reach alternatives so the
    // pair draws with a shared via and passes DRC on both PDKs.
    let wire = "wire(\"g\", c, u := gate(upper, \"g\"), gate(lower, \"g\"))";
    let stmts = "        no_end_pads(layers = [\"m3\"], at = [u], why = \"above stack\"),\n";
    let text = diagram("MSA MG1", "MSB MG0", COLUMN, &track(wire), "", stmts);
    for pdk in PDKS {
        // Aligned (offset = 0): stays one plain shared via, zero sites.
        let label = format!("{pdk} out-of-stack no_end_pads aligned");
        let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        let placed = place(&tag, pdk, &text, &two_rows(0, false), &[]);
        let (chosen, constructions, lowered) = drawn_whole(&label, placed);
        assert!(constructions.is_empty(), "{label}: {constructions:?}");
        assert!(chosen.is_empty(), "{label}: {chosen:?}");
        assert_eq!(violations(&lowered, &tag), 0, "{label}: DRC");

        // Tight offset (260 nm): single-via reach stays eligible and is chosen.
        let label = format!("{pdk} out-of-stack no_end_pads offset");
        let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        let placed = place(&tag, pdk, &text, &two_rows(260, false), &[]);
        let (chosen, constructions, lowered) = drawn_whole(&label, placed);
        assert_eq!(constructions.len(), 1, "{label}: {constructions:?}");
        assert_eq!(chosen.len(), 1, "{label}: {chosen:?}");
        assert!(
            chosen[0].1.starts_with("reach_"),
            "{label}: expected single-via reach alternative, got {chosen:?}"
        );
        assert_eq!(violations(&lowered, &tag), 0, "{label}: DRC");
    }
}

#[test]
fn bracketed_gate_straps_at_tight_offset_lower_and_pass_drc() {
    // Reproduces the downstream `ends` bug (420 nm off-centre facing gate
    // straps in brackets with a column): bracketed alone on the wire, with
    // two columns in the same bracket, and in an interior bracket between
    // two fixed columns. Every variant opens a site, lowers cleanly, and
    // passes DRC on both PDKs.
    let alone_wire = "wire(\"g\", [gate(upper, \"g\"), gate(lower, \"g\"), c])";
    let alone_text = diagram("MSA MG1", "MSB MG0", COLUMN, &track(alone_wire), "", "");

    let two_cols = "                c := column(\"g\", to = \"top\", pin = True),\n\
                    \x20               c2 := column(\"g\", to = \"top\", pin = True),\n";
    let two_col_wire = "wire(\"g\", [gate(upper, \"g\"), gate(lower, \"g\"), c, c2])";
    // Right-hand spacers keep both rows' right ends beyond the bracket so
    // two m3 columns fit within `right_end(upper, lower, ground)` on both PDKs.
    let two_col_text = diagram(
        "MSA MG1 MSC",
        "MSB MG0 MSD",
        two_cols,
        &track(two_col_wire),
        "",
        "",
    );
    let mut two_col_devices = two_rows(900, false);
    two_col_devices.extend([("MSC", "bias", 1000), ("MSD", "bias", 1000)]);

    let interior_cols = "                c_left := column(\"g\", to = \"top\", pin = True),\n\
                         \x20               left_end(upper, lower, ground),\n\
                         \x20               c := column(\"g\", to = \"top\", pin = True),\n\
                         \x20               right_end(upper, lower, ground),\n\
                         \x20               c_right := column(\"g\", to = \"top\", pin = True),\n";
    let interior_wire = "wire(\"g\", c_left, [gate(upper, \"g\"), gate(lower, \"g\"), c], c_right)";
    let interior_text = format!(
        r#"layout(
    frames = [
        frame(
            columns = [
{interior_cols}            ],
            rows = [
                upper := row("MSA MG1", sd = "up"),
                t := track({interior_wire}),
                lower := row("MSB MG0", sd = "down"),
                ground := rail("vss"),
            ],
        ),
    ],
)
"#
    );

    for pdk in PDKS {
        for upper_right in [false, true] {
            let label = format!("{pdk} bracketed alone 420nm upper_right={upper_right}");
            let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
            let placed = place(&tag, pdk, &alone_text, &two_rows(420, upper_right), &[]);
            let (chosen, constructions, lowered) = drawn_whole(&label, placed);
            assert_eq!(constructions.len(), 1, "{label}: {constructions:?}");
            assert_eq!(chosen.len(), 1, "{label}: {chosen:?}");
            assert_eq!(violations(&lowered, &tag), 0, "{label}: DRC");
        }
        // Two m3 columns in the same bracket need room for both columns' m3
        // pitch inside the bracket span; 900 nm still opens a site on both PDKs.
        for (kind, text, devices) in [
            ("two_cols", &two_col_text, two_col_devices.as_slice()),
            ("interior", &interior_text, &two_rows(420, false)[..]),
        ] {
            let label = format!("{pdk} bracketed {kind}");
            let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
            let placed = place(&tag, pdk, text, devices, &[]);
            let (chosen, constructions, lowered) = drawn_whole(&label, placed);
            assert_eq!(constructions.len(), 1, "{label}: {constructions:?}");
            assert_eq!(chosen.len(), 1, "{label}: {chosen:?}");
            assert_eq!(violations(&lowered, &tag), 0, "{label}: DRC");
        }
    }
}

#[test]
fn mirrored_bracketed_gate_straps_pass_drc() {
    // Two mirrored bracketed pairs on one wire under `mirror_x`: each half's
    // gate straps are 420 nm apart inside brackets with that half's column.
    // Both open as mirrored sites, lower cleanly, and pass DRC on both PDKs.
    let offset = 420;
    let devices = [
        ("MSX", "bias", 500),
        ("MSA", "bias", 500),
        ("MSB", "bias", 500),
        ("MSY", "bias", 500),
        ("MG1", "g", 500),
        ("MG2", "g", 500),
        ("MSC", "bias", 500 + 2 * offset),
        ("MSD", "bias", 500 + 2 * offset),
        ("MSE", "bias", 500),
        ("MSF", "bias", 500),
        ("MG0", "g", 500),
        ("MG3", "g", 500),
    ];
    let pairs = [
        ("MG1", "MG2"),
        ("MSA", "MSB"),
        ("MSX", "MSY"),
        ("MG0", "MG3"),
        ("MSC", "MSD"),
        ("MSE", "MSF"),
    ];
    let columns = "                c_left := column(\"g\", to = \"top\", pin = True),\n\
                   \x20               c_right := column(\"g\", to = \"top\", pin = True),\n";
    let wire = "wire(\"g\", [gate(left(upper), \"g\"), gate(left(lower), \"g\"), c_left], \
                [gate(right(upper), \"g\"), gate(right(lower), \"g\"), c_right])";
    let text = diagram(
        "MSX MG1 MSA | MSB MG2 MSY",
        "MSE MG0 MSC | MSD MG3 MSF",
        columns,
        &track(wire),
        "                mirror_x(columns = {c_left: c_right}),\n",
        "",
    );
    for pdk in PDKS {
        let label = format!("{pdk} mirror_x bracketed 420nm");
        let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
        let placed = place(&tag, pdk, &text, &devices, &pairs);
        let (chosen, constructions, lowered) = drawn_whole(&label, placed);
        assert_eq!(constructions.len(), 2, "{label}: {constructions:?}");
        assert_eq!(chosen.len(), 2, "{label}: {chosen:?}");
        let family = constructions::family(constructions::ON_TRACK).expect("the family");
        let image = constructions::mapped(
            family,
            graph_rust_proto::ledare::routing::correspondence::Transform::MIRROR_X,
            &chosen[0].1,
        )
        .expect("an image");
        assert_eq!(image.to, chosen[1].1, "{label}: {chosen:?}");
        assert_eq!(violations(&lowered, &tag), 0, "{label}: DRC");
    }
}

#[test]
fn cross_bracket_facing_gate_straps_report_actionable_unproven_note() {
    // A column in brackets with one of two facing gate straps and not the
    // other leaves them unpaired: at 420 nm on gf180mcuD, their m1 escapes
    // lack a proven separation, and the located error reports both the
    // updated Unproven wording and the Stick-level facing-joins note.
    let wire = "wire(\"g\", [gate(upper, \"g\"), c], gate(lower, \"g\"))";
    let text = diagram("MSA MG1", "MSB MG0", COLUMN, &track(wire), "", "");
    let placed = place(
        "cross_bracket_unproven",
        "gf180mcuD",
        &text,
        &two_rows(420, false),
        &[],
    );
    let expanded = reaching::expanded(&placed).expect("expands");
    assert!(sites(&expanded).is_empty(), "cross-bracket stays unpaired");
    let refused = reaching::lowered(placed, expanded)
        .err()
        .expect("420 nm unpaired escapes must fail Unproven");
    let said = refused.refusal.failure.said();
    assert!(
        said.contains("Change the constraints above, or the routing."),
        "expected updated Unproven wording:\n{said}"
    );
    assert!(
        said.contains(
            "These two joins face each other on the wire of \"g\" on `t`, while `c` lands over only one of them"
        ),
        "expected Stick-level facing-joins note:\n{said}"
    );
}
