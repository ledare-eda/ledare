// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the matched groups that the gaps between rows could move apart,
//! and of a subcell's share of one.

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

use crate::expand::fixtures::{MESSAGE, runfile};

/// The diagram `text` expanded as [`expanded_on_rows`] expands it, its
/// facts edited by `facts` first, and its `Variant` edited by `edit` once
/// its rows are placed, so that a row of cells may place a subcell that
/// the fixtures' library has no cell of.
fn expanded_placed_then(
    text: &str,
    facts: impl FnOnce(&mut Facts),
    edit: impl FnOnce(&mut stick_frontend::Variant),
) -> Result<Expanded, Vec<String>> {
    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let mut decoded = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    facts(&mut decoded);
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).map_err(messages)?;
    let document = read(text, &schema).map_err(messages)?;
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).map_err(messages)?;
    let switches = switches(&document, &parameters, pdk);
    let mut variant = resolve(&document, &switches, &values, &decoded).map_err(messages)?;
    let declarations = crate::declarations(&variant, "test.stk", text).map_err(messages)?;
    let rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .map_err(|problems| vec![problems])?;
    edit(&mut variant);
    crate::expand_freeing(&variant, &rows, &decoded, &crate::Free::Nothing).map_err(messages)
}

/// The part of a subcell `half` that draws MA, of the fixtures' group of MA
/// and MB, which asks for a common centroid.
fn half_of_ma() -> stick_frontend::Part {
    stick_frontend::Part {
        name: "half".to_string(),
        devices: vec!["MA".to_string()],
        ..Default::default()
    }
}

#[test]
fn a_subcell_that_holds_some_of_a_group_pins_every_gap_between_its_rows() {
    // MA over a ground rail, as the subcell `half` whose part draws MA and
    // not MB: its gap that the lowering derives is refused.
    let text = |statements: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(a, ground),
                right_end(a, ground),
            ],
            rows = [
                a := row(\"MA\", sd = \"up\"),
                ground := rail(net(\"vss\")),
            ],
        ),
    ],
    statements = [{statements}],
)
"
        )
    };
    let as_half = |variant: &mut stick_frontend::Variant| variant.part = Some(half_of_ma());
    assert_eq!(
        expanded_placed_then(&text(""), |_| {}, as_half).err(),
        Some(vec![
            "the subcell `half` draws 2 of the 4 fingers of the group MA+MB, some and not all, \
             and the lowering derives the gap a to ground, which would move its fingers against \
             the group's others outside it, where its placer's guard sees it as one count: a \
             subcell that holds some of a group's units and not all states every gap between \
             its rows (`exact_gap`) and has one frame"
                .to_string()
        ])
    );
    // Pinned: nothing.
    assert!(expanded_placed_then(&text("exact_gap(a, ground, 600)"), |_| {}, as_half).is_ok());
    // The block's own layout, of no part: as before.
    assert!(expanded_placed_then(&text(""), |_| {}, |_| {}).is_ok());
}

#[test]
fn a_subcell_that_draws_a_capacitor_in_part_holds_its_count_of_its_units() {
    // C1 and C2, a group that asks for a common centroid here, C1 of four
    // units: the subcell `half`, whose part draws one of C1's units, some
    // and not all, holds that one against the group's five, not C1's four,
    // as the host's guard reads a part (`Part::holds`).
    let text = |statements: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(one, ground),
                right_end(one, ground),
            ],
            rows = [
                one := capacitors(\"C1\", contacts = \"left\"),
                ground := rail(net(\"vss\")),
            ],
        ),
    ],
    statements = [{statements}],
)
"
        )
    };
    let grouped = |facts: &mut Facts| {
        facts.units.insert("C1".to_string(), 4);
        facts.groups.push(stick_frontend::MatchGroup {
            members: vec!["C1".to_string(), "C2".to_string()],
            equal_metal_coverage: false,
            no_unrelated_conductors: false,
            common_centroid: true,
            equal_second_moments: false,
        });
    };
    let as_half = |variant: &mut stick_frontend::Variant| {
        variant.part = Some(stick_frontend::Part {
            name: "half".to_string(),
            devices: vec!["C1".to_string()],
            units: vec![("C1".to_string(), 1)],
            ..Default::default()
        })
    };
    let found = expanded_placed_then(&text(""), grouped, as_half)
        .err()
        .unwrap_or_default();
    assert!(
        found.iter().any(|m| m.starts_with(
            "the subcell `half` draws 1 of the 5 units of the group C1+C2, some and not all, and \
             the lowering derives the gap one to ground"
        )),
        "{found:?}"
    );
    // Pinned: nothing.
    assert!(expanded_placed_then(&text("exact_gap(one, ground, 5000)"), grouped, as_half).is_ok());
}

#[test]
fn a_row_of_cells_counts_its_subcells_units_of_a_group() {
    // A row of cells of the subcell `half`, of MA, between two rows of MB
    // across gaps that the lowering derives: MB stands above and below MA,
    // refused as rows of transistors are. Placed as a row of the fixtures'
    // plug, X3, then read as the subcell's.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(top, halves, b, ground),
                right_end(top, halves, b, ground),
            ],
            rows = [
                top := row(\"MB\", sd = \"up\"),
                halves := cell(part(\"X3\")),
                b := row(\"MB\", sd = \"up\"),
                ground := rail(net(\"vss\")),
            ],
        ),
    ],
)
";
    let calls_half = |variant: &mut stick_frontend::Variant| {
        let row = (variant.things.iter_mut())
            .find(|t| t.label.as_deref() == Some("halves"))
            .unwrap();
        let stick_frontend::variant::Def::Cells(cells) = &mut row.def else {
            panic!("a row of cells");
        };
        cells.subcell = Some("half".into());
        variant.callees = vec![half_of_ma()];
    };
    let found = expanded_placed_then(text, |_| {}, calls_half)
        .err()
        .unwrap_or_default();
    assert!(
        found.iter().any(|m| m.starts_with(
            "MA+MB stand in rows `top` to `b` in unequal shares, and the lowering derives the \
             gaps top to halves, halves to b, which could move the members' centroids apart"
        )),
        "{found:?}"
    );
    // The plug's row, of no subcell: as before.
    assert!(expanded_placed_then(text, |_| {}, |_| {}).is_ok());
    // MA's row of cells over MB's row, MA and MB of one size: their
    // centroids are a row apart whatever the gap, which changes their second
    // moments alike, so nothing is refused.
    let above = (text.replace("                top := row(\"MB\", sd = \"up\"),\n", ""))
        .replace("(top, halves", "(halves");
    let found = expanded_placed_then(&above, |_| {}, calls_half);
    assert!(found.is_ok(), "{found:?}");
}

#[test]
fn a_row_of_cells_counts_its_subcells_share_of_a_capacitor_drawn_in_part() {
    // C1 and C2, a group that asks for a common centroid here, of three
    // units each: above the gap that the lowering derives, the tile `t0`'s
    // one unit of C1 and two of C2 and a unit of C1 drawn here; below it, the
    // tile `t1`'s one unit of each. By the units that each tile's part
    // counts, a third of each member stands below the gap, and the guard
    // takes it; by each device's whole count, as a row of cells counted a
    // subcell's before its share was counted, 3 of C1's 7 places and 3 of
    // C2's 6 would stand there, refused. The plug's and the bar's rows are
    // placed, then read as the tiles'.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, units, lower, ground),
                right_end(upper, units, lower, ground),
            ],
            rows = [
                upper := cell(part(\"X3\")),
                units := capacitor_units(\"C1\", legs = \"down\"),
                lower := cell(part(\"X4\")),
                ground := rail(net(\"vss\")),
            ],
        ),
    ],
    statements = [exact_gap(upper, units, 5000)],
)
";
    let grouped = |facts: &mut Facts| {
        facts.units.insert("C1".to_string(), 3);
        facts.units.insert("C2".to_string(), 3);
        facts.groups.push(stick_frontend::MatchGroup {
            members: vec!["C1".to_string(), "C2".to_string()],
            equal_metal_coverage: false,
            no_unrelated_conductors: false,
            common_centroid: true,
            equal_second_moments: false,
        });
    };
    // The tiles' parts, each with its share of each capacitor, or none.
    let tile = |name: &str, units: &[(&str, i64)]| stick_frontend::Part {
        name: name.to_string(),
        devices: vec!["C1".to_string(), "C2".to_string()],
        units: (units.iter())
            .map(|&(device, count)| (device.to_string(), count))
            .collect(),
        ..Default::default()
    };
    let calls_tiles = |shares: bool| {
        move |variant: &mut stick_frontend::Variant| {
            for (label, name) in [("upper", "t0"), ("lower", "t1")] {
                let row = (variant.things.iter_mut())
                    .find(|t| t.label.as_deref() == Some(label))
                    .unwrap();
                let stick_frontend::variant::Def::Cells(cells) = &mut row.def else {
                    panic!("a row of cells");
                };
                cells.subcell = Some(name.into());
            }
            variant.callees = if shares {
                vec![
                    tile("t0", &[("C1", 1), ("C2", 2)]),
                    tile("t1", &[("C1", 1), ("C2", 1)]),
                ]
            } else {
                vec![tile("t0", &[]), tile("t1", &[])]
            };
        }
    };
    let found = expanded_placed_then(text, grouped, calls_tiles(true));
    assert!(found.is_ok(), "{found:?}");
    let found = expanded_placed_then(text, grouped, calls_tiles(false))
        .err()
        .unwrap_or_default();
    assert!(
        found.iter().any(|m| m.starts_with(
            "C1+C2 stand in rows `upper` to `lower` in unequal shares, and the lowering derives \
             the gap units to lower"
        )),
        "{found:?}"
    );
}

#[test]
fn a_whole_capacitors_row_counts_its_units() {
    // C1, whole in a row of its own, and MA, whose fingers stand in a row
    // above it and one below, a group that asks for a common centroid
    // here, across gaps that the lowering derives: refused, as C1's units
    // count.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(top, one, bottom, ground),
                right_end(top, one, bottom, ground),
            ],
            rows = [
                top := row(\"MA\", sd = \"up\"),
                one := capacitors(\"C1\", contacts = \"left\"),
                bottom := row(\"MA\", sd = \"up\"),
                ground := rail(net(\"vss\")),
            ],
        ),
    ],
)
";
    let grouped = |members: &[&str]| {
        let members: Vec<String> = members.iter().map(|m| m.to_string()).collect();
        move |facts: &mut Facts| {
            facts.groups.push(stick_frontend::MatchGroup {
                members,
                equal_metal_coverage: false,
                no_unrelated_conductors: false,
                common_centroid: true,
                equal_second_moments: false,
            });
        }
    };
    let found = expanded_placed_then(text, grouped(&["C1", "MA"]), |_| {})
        .err()
        .unwrap_or_default();
    assert!(
        found.iter().any(|m| m.starts_with(
            "C1+MA stand in rows `top` to `bottom` in unequal shares, and the lowering derives \
             the gaps top to one, one to bottom"
        )),
        "{found:?}"
    );
    // C1 and C2, of one size, each whole in a row of its own: their
    // centroids are a row apart whatever the gap, which changes their second
    // moments alike, so nothing is refused.
    let apart = "layout(
    frames = [
        frame(
            columns = [
                left_end(one, two, ground),
                right_end(one, two, ground),
            ],
            rows = [
                one := capacitors(\"C1\", contacts = \"left\"),
                two := capacitors(\"C2\", contacts = \"left\"),
                ground := rail(net(\"vss\")),
            ],
        ),
    ],
)
";
    let found = expanded_placed_then(apart, grouped(&["C1", "C2"]), |_| {});
    assert!(found.is_ok(), "{found:?}");
    // C1 over MA, each in a row of its own, of two sizes: refused, as a gap
    // would part their second moments.
    let unlike = text.replace("                top := row(\"MA\", sd = \"up\"),\n", "");
    let unlike = unlike.replace("(top, one", "(one");
    let found = expanded_placed_then(&unlike, grouped(&["C1", "MA"]), |_| {})
        .err()
        .unwrap_or_default();
    assert!(
        found.iter().any(|m| m.starts_with(
            "C1+MA stand in rows `one` to `bottom` in unequal shares, and the lowering derives \
             the gap one to bottom"
        )),
        "{found:?}"
    );
}
