// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of two rows of capacitor units' feet facing each other across a
//! channel, which one wire takes, that the expansion makes a construction of
//! the catalogue's `facing_feet_on_track` (stick/expansion/run/pairs.rs
//! and feet.rs; proposals/done/lowering_construction_choices.md, "Step 5, family 3"),
//! each diagram placed on real rows of a block of MIM capacitors, expanded,
//! lowered through production `draw_lowering`, finished, and its cell
//! checked by the repository's DRC.

use expansion_cases::reaching::{self, Unit};
use expansion_cases::{LoweredFixture, PDKS, PlacedFixture};
use expansion_rust_proto::ledare::stick::Expanded;
use lowering_rust_proto::ledare::lowering::Choices;

/// The diagram of `upper` over `lower`, each a row of units' pattern, the
/// upper one's legs down and the lower one's up into the channel between,
/// whose track takes their feet of "bot" by `joins` and the column `bot_col`
/// right of the rows; their pads strapped to a column of "top" left of them;
/// a substrate tie below; and the layout's statements `statements`, each a
/// line.
fn diagram(upper: &str, lower: &str, joins: &str, statements: &str) -> String {
    format!(
        r#"# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

above_plate = {{"gf180mcuD": "m5", "sky130A": "m4"}}[pdk()]

layout(
    frames = [
        frame(
            columns = [
                top_col := column(net("top"), to = ["bottom", "top"]),
                left_end(upper, lower, tie),
                right_end(upper, lower, tie),
                bot_col := column(net("bot"), to = ["bottom", "top"]),
                vss_col := column(net("vss"), to = ["bottom", "top"]),
            ],
            rows = [
                upper := capacitor_units("{upper}", legs = "down"),
                t := track(wire(net("bot"), {joins}, bot_col, layer = above_plate)),
                lower := capacitor_units("{lower}", legs = "up"),
                tie := rail(net("vss"), vss_col),
            ],
            straps = [
                strap(net("top"), top_col, contacts(upper), layer = above_plate),
                strap(net("top"), top_col, contacts(lower), layer = above_plate),
            ],
        ),
    ],
    statements = [
        exclude_fill(upper, lower, why = "the units' own exclusions, merged"),
{statements}    ],
    interface = interface(
        exports = [
            expose(port("top"), top_col),
            expose(port("bot"), bot_col),
            expose(port("vss"), vss_col),
        ],
    ),
)
"#
    )
}

/// The diagram of two rows, `upper` and `lower`, each mirrored about the
/// axis (`|`), the feet of "bot" of each half on one wire between a column
/// of "bot" on each side, each row's pads strapped to a column of "top" of
/// its own on each side, a `mirror_x` pairing the sides.
fn mirrored(upper: &str, lower: &str) -> String {
    format!(
        r#"# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

above_plate = {{"gf180mcuD": "m5", "sky130A": "m4"}}[pdk()]

layout(
    frames = [
        frame(
            columns = [
                vss_left := column(net("vss"), to = ["bottom", "top"]),
                top_left := column(net("top"), to = ["bottom", "top"]),
                low_left := column(net("top"), to = ["bottom", "top"]),
                bot_left := column(net("bot"), to = ["bottom", "top"]),
                left_end(upper, lower, tie),
                right_end(upper, lower, tie),
                bot_right := column(net("bot"), to = ["bottom", "top"]),
                low_right := column(net("top"), to = ["bottom", "top"]),
                top_right := column(net("top"), to = ["bottom", "top"]),
                vss_right := column(net("vss"), to = ["bottom", "top"]),
            ],
            rows = [
                upper := capacitor_units("{upper}", legs = "down"),
                t := track(
                    wire(
                        net("bot"),
                        bot_left,
                        contacts(left(upper)),
                        contacts(right(upper)),
                        contacts(left(lower)),
                        contacts(right(lower)),
                        bot_right,
                        layer = above_plate,
                    ),
                ),
                lower := capacitor_units("{lower}", legs = "up"),
                tie := rail(net("vss"), vss_left, vss_right),
            ],
            straps = [
                strap(net("top"), top_left, contacts(upper), top_right, layer = above_plate),
                strap(net("top"), low_left, contacts(lower), low_right, layer = above_plate),
            ],
            symmetry = [
                mirror_x(
                    columns = {{
                        vss_left: vss_right,
                        top_left: top_right,
                        low_left: low_right,
                        bot_left: bot_right,
                    }},
                ),
            ],
        ),
    ],
    statements = [
        exclude_fill(upper, lower, why = "the units' own exclusions, merged"),
    ],
    interface = interface(
        exports = [
            expose(port("top"), sites = {{"ul": top_left, "ll": low_left, "lr": low_right, "ur": top_right}}),
            expose(port("bot"), sites = {{"l": bot_left, "r": bot_right}}),
            expose(port("vss"), sites = {{"l": vss_left, "r": vss_right}}),
        ],
        requires_from_parent = [
            connect(port("top"), all_sites = True),
            connect(port("bot"), all_sites = True),
            connect(port("vss"), all_sites = True),
        ],
    ),
)
"#
    )
}

/// The feet's joins, the upper row's first.
const JOINS: &str = "contacts(upper), contacts(lower)";

/// `text` placed on `pdk` for a block of `units`, `pairs` of them symmetric
/// and `matched` matched.
fn place(
    tag: &str,
    pdk: &str,
    text: &str,
    units: &[Unit],
    pairs: &[(&str, &str)],
    matched: &[&str],
) -> PlacedFixture {
    let block = reaching::units_block(pdk, units, pairs, matched);
    reaching::placed(tag, pdk, text, &block)
}

/// The construction sites of `expanded`'s graph, by name, each with its
/// alternatives.
fn sites(expanded: &Expanded) -> Vec<(String, Vec<String>)> {
    expanded
        .graph
        .as_option()
        .map(|g| {
            g.sites
                .iter()
                .map(|s| {
                    (
                        s.name.clone(),
                        s.alternatives.iter().map(|a| a.name.clone()).collect(),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `placed` lowered on `expanded` and finished, or a panic tagged `label`:
/// the alternative chosen of each site, and the drawing.
fn drawn(
    label: &str,
    placed: PlacedFixture,
    expanded: Expanded,
) -> (Vec<(String, String)>, LoweredFixture) {
    let lowered = reaching::lowered(placed, expanded)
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
    (chosen, lowered)
}

/// The mandatory DRC violations of the cell that `lowered` drew, its
/// units' fill exclusions merged into one over them all, as the layout's
/// `exclude_fill` asks and `finish` draws it (capacitor_units.rs' `drc`).
fn violations(lowered: &LoweredFixture, name: &str) -> i64 {
    use cell_rust_proto::ledare::{Rect, Shape, cell};
    let tech = &lowered.inputs.tech;
    let mut message = draw_finishing::cell_message(name, &lowered.drawing.cell);
    let fill = tech
        .pdk()
        .layout
        .as_option()
        .map(|l| l.fill_exclusion.clone())
        .unwrap_or_default();
    if let Some(cell::Body::Geometry(geometry)) = message.body.as_mut() {
        let rects: Vec<Rect> = (geometry.shapes.iter())
            .filter(|s| !fill.is_empty() && s.layer == fill)
            .filter_map(|s| s.rect.as_option().cloned())
            .collect();
        if rects.len() > 1 {
            let bounding = Rect {
                x0: rects.iter().map(|r| r.x0).min().expect("a rect"),
                y0: rects.iter().map(|r| r.y0).min().expect("a rect"),
                x1: rects.iter().map(|r| r.x1).max().expect("a rect"),
                y1: rects.iter().map(|r| r.y1).max().expect("a rect"),
                ..Default::default()
            };
            geometry.shapes.push(Shape {
                layer: fill,
                rect: buffa::MessageField::some(bounding),
                ..Default::default()
            });
        }
    }
    let library = cell_rust_proto::ledare::Library {
        cells: vec![message],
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

/// A unit of `pdk`'s MIM class as small as the fixture draws: 5 um square.
const SIDE: i64 = 5000;

/// The block of two capacitors, C1 in the upper row and C2 in the lower,
/// each a unit `SIDE` long, C1 `SIDE` wide and C2 twice `offset` wider, so
/// that rows of `C1 -` and `C2 -`, each centred by its two places, stand C1's
/// foot `offset` right of C2's.
fn offset_units(offset: i64) -> [Unit; 2] {
    [
        ("C1", SIDE, SIDE, 1, "bot"),
        ("C2", SIDE + 2 * offset, SIDE, 1, "bot"),
    ]
}

/// The one site of `expanded`, by its name and alternatives.
fn one_site(label: &str, expanded: &Expanded) -> (String, Vec<String>) {
    let found = sites(expanded);
    let [site] = found.as_slice() else {
        panic!("{label}: one site, not {found:?}");
    };
    site.clone()
}

#[test]
fn slightly_offset_feet_reach_one_via_and_farther_ones_take_a_via_each() {
    // C1's foot 600 nm right of C2's, past where their windows overlap and
    // nearer than two vias' pads and their space: the lower foot's stub
    // turns right to the upper one's via. At 1500 nm two vias fit, which
    // the lowering takes on a tie with the reach, its tier ahead; past the
    // envelope (6 times the plates' metal's pitch, 3360 nm on gf180mcuD's
    // m4 and 3600 nm on sky130A's m3) each foot keeps its own via, a stop
    // of the run, as before the catalogue. Each cell passes DRC.
    for pdk in PDKS {
        for (offset, wanted) in [
            (600, Some("reach_upper_right")),
            (1500, Some("two_vias")),
            (4000, None),
        ] {
            let label = format!("{pdk} offset {offset}");
            let text = diagram("C1 -", "C2 -", JOINS, "");
            let placed = place("offset", pdk, &text, &offset_units(offset), &[], &[]);
            let expanded = reaching::expanded(&placed).unwrap_or_else(|s| panic!("{label}: {s}"));
            match wanted {
                Some(_) => {
                    let (_, alternatives) = one_site(&label, &expanded);
                    assert_eq!(alternatives.len(), 6, "{label}: {alternatives:?}");
                }
                None => assert!(sites(&expanded).is_empty(), "{label}"),
            }
            let (chosen, lowered) = drawn(&label, placed, expanded);
            let chose: Vec<&str> = chosen.iter().map(|(_, a)| a.as_str()).collect();
            assert_eq!(chose, wanted.into_iter().collect::<Vec<_>>(), "{label}");
            assert_eq!(violations(&lowered, "offset"), 0, "{label}: DRC");
        }
    }
}

#[test]
fn partly_overlapping_feet_open_where_one_plain_via_may_not_fit() {
    // C1's foot 300 nm right of C2's, their windows overlapping by less
    // than a stub's width on sky130A, where the one plain via that they
    // shared stood in neither window whole and the lowering refused it: the
    // two open as a site, whose lowering joins them and passes DRC.
    for pdk in PDKS {
        let label = format!("{pdk} partly overlapping");
        let text = diagram("C1 -", "C2 -", JOINS, "");
        let placed = place("overlap", pdk, &text, &offset_units(300), &[], &[]);
        let expanded = reaching::expanded(&placed).unwrap_or_else(|s| panic!("{label}: {s}"));
        let (_, alternatives) = one_site(&label, &expanded);
        assert!(alternatives.contains(&"aligned".to_string()), "{label}");
        let (chosen, lowered) = drawn(&label, placed, expanded);
        assert_eq!(chosen.len(), 1, "{label}: {chosen:?}");
        assert_eq!(violations(&lowered, "overlap"), 0, "{label}: DRC");
    }
}

#[test]
fn aligned_feet_whose_cuts_differ_open_a_site_of_a_via_each() {
    // Two aligned feet, the one's join stating two cuts along x and the
    // other's one cut: one via can't be both, which the expansion refused
    // as one via stated two ways; the two open as a site whose one
    // alternative left is a via each, and the lowering, finding no room for
    // two vias in one window across, refuses it naming the site's
    // alternative.
    let joins = "contacts(upper, cuts = \"two_x\"), contacts(lower, cuts = \"one\")";
    for pdk in PDKS {
        let label = format!("{pdk} cuts two ways");
        let text = diagram("C1 -", "C2 -", joins, "");
        let placed = place("cuts", pdk, &text, &offset_units(0), &[], &[]);
        let expanded = reaching::expanded(&placed).unwrap_or_else(|s| panic!("{label}: {s}"));
        let (site, alternatives) = one_site(&label, &expanded);
        assert_eq!(alternatives, ["two_vias"], "{label}");
        let refused = reaching::lowered(placed, expanded)
            .err()
            .unwrap_or_else(|| panic!("{label}: drew"));
        let said = refused.refusal.failure.said();
        assert!(said.contains(&site), "{label}: {said}");
        assert!(said.contains("two_vias"), "{label}: {said}");
    }
}

#[test]
fn matched_capacitors_feet_never_reach() {
    // C1 matched with C3 beside it in the upper row and C2 with C4 in the
    // lower, C3's and C4's feet on nets of their own: neither foot on "bot"
    // turns its stub along the row to the other's via, an asymmetric stub
    // on a matched capacitor's plate, so the site offers one via over both
    // and a via each alone.
    for pdk in PDKS {
        let label = format!("{pdk} matched");
        let units: [Unit; 4] = [
            ("C1", SIDE, SIDE, 1, "bot"),
            ("C3", SIDE, SIDE, 1, "aux"),
            ("C2", SIDE + 3000, SIDE, 1, "bot"),
            ("C4", SIDE + 3000, SIDE, 1, "aux"),
        ];
        let text = diagram("C1 C3", "C2 C4", JOINS, "");
        let block = reaching::units_block_matched(pdk, &units, &[&["C1", "C3"], &["C2", "C4"]]);
        let placed = reaching::placed("matched", pdk, &text, &block);
        let expanded = reaching::expanded(&placed).unwrap_or_else(|s| panic!("{label}: {s}"));
        let (_, alternatives) = one_site(&label, &expanded);
        assert_eq!(alternatives, ["aligned", "two_vias"], "{label}");
    }
}

#[test]
fn a_mirror_x_pairs_two_sites_of_facing_feet_each_the_others_image() {
    // Two mirrored rows, C1 | C2 over C3 | C4, the lower row's units 1200
    // nm wider, so that each upper foot stands 600 nm nearer the axis than
    // the lower one that it faces: two sites, each the other's image under
    // the `mirror_x`, of which the lowering takes images (a reach each on
    // gf180mcuD, a via each on sky130A, 2026-12-11), and the cell passes
    // DRC.
    let pairs = [("C1", "C2"), ("C3", "C4")];
    for pdk in PDKS {
        let label = format!("{pdk} mirror_x");
        let units: [Unit; 4] = [
            ("C1", SIDE, SIDE, 1, "bot"),
            ("C2", SIDE, SIDE, 1, "bot"),
            ("C3", SIDE + 1200, SIDE, 1, "bot"),
            ("C4", SIDE + 1200, SIDE, 1, "bot"),
        ];
        let text = mirrored("C1 | C2", "C3 | C4");
        let placed = place("mirror_x", pdk, &text, &units, &pairs, &[]);
        let expanded = reaching::expanded(&placed).unwrap_or_else(|s| panic!("{label}: {s}"));
        let graph = expanded.graph.as_option().expect("a graph");
        assert_eq!(graph.sites.len(), 2, "{label}: {:?}", sites(&expanded));
        for site in &graph.sites {
            assert_eq!(site.images.len(), 1, "{label}: {}", site.name);
        }
        let (chosen, lowered) = drawn(&label, placed, expanded);
        assert_eq!(chosen.len(), 2, "{label}: {chosen:?}");
        let family = constructions::family(constructions::FEET_ON_TRACK).expect("the family");
        let image = constructions::mapped(
            family,
            graph_rust_proto::ledare::routing::correspondence::Transform::MIRROR_X,
            &chosen[0].1,
        )
        .expect("an image");
        assert_eq!(image.to, chosen[1].1, "{label}: {chosen:?}");
        assert_eq!(violations(&lowered, "mirror_x"), 0, "{label}: DRC");
    }
}

#[test]
fn bracketed_facing_feet_at_tight_offset_lower_and_pass_drc() {
    // Two facing capacitor-unit feet 600 nm apart in brackets with an m5
    // `bot_col` on sky130A (m3 bottom plates -> m4 track -> m5 column; on
    // gf180mcuD the bottom plate is m4 and the track is top metal m5, so no
    // column metal sits above it): opens a `facing_feet_on_track` site, reuses
    // the run's free ends for the column landing, lowers with a reach, and
    // passes DRC.
    let text = r#"# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

layout(
    frames = [
        frame(
            columns = [
                top_col := column(net("top"), to = ["bottom", "top"]),
                left_end(upper, lower, tie),
                bot_col := column(net("bot"), layer = "m5", to = ["bottom", "top"]),
                right_end(upper, lower, tie),
                vss_col := column(net("vss"), to = ["bottom", "top"]),
            ],
            rows = [
                upper := capacitor_units("C1 -", legs = "down"),
                t := track(
                    wire(
                        net("bot"),
                        [contacts(upper), contacts(lower), bot_col],
                        layer = "m4",
                    ),
                ),
                lower := capacitor_units("C2 -", legs = "up"),
                tie := rail(net("vss"), vss_col),
            ],
            straps = [
                strap(net("top"), top_col, contacts(upper), layer = "m4"),
                strap(net("top"), top_col, contacts(lower), layer = "m4"),
            ],
        ),
    ],
    statements = [
        exclude_fill(upper, lower, why = "the units' own exclusions, merged"),
    ],
    interface = interface(
        exports = [
            expose(port("top"), top_col),
            expose(port("bot"), bot_col),
            expose(port("vss"), vss_col),
        ],
    ),
)
"#;
    let pdk = "sky130A";
    let label = format!("{pdk} bracketed feet 600nm");
    let placed = place("bracketed_feet", pdk, text, &offset_units(600), &[], &[]);
    let expanded = reaching::expanded(&placed).unwrap_or_else(|s| panic!("{label}: {s}"));
    let (_, alternatives) = one_site(&label, &expanded);
    assert_eq!(alternatives.len(), 6, "{label}: {alternatives:?}");
    let (chosen, lowered) = drawn(&label, placed, expanded);
    assert_eq!(chosen.len(), 1, "{label}: {chosen:?}");
    assert!(
        chosen[0].1.starts_with("reach_"),
        "{label}: expected reach alternative, got {chosen:?}"
    );
    assert_eq!(violations(&lowered, "bracketed_feet"), 0, "{label}: DRC");
}
