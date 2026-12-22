// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A row of capacitor units, drawn and placed: its leg, by each PDK's
//! figures; its pitch, its places and its terminals; its turned units, the
//! leg on the row's side whatever the turn; its refusals, of a leg shorter
//! than the least among them; and among the rows, its bound and its
//! spaces, the plates that it counts, the counts and turns that the rows
//! taken together must keep, and a tap row beside passive rows alone, a
//! substrate tie that spans them; and two rows of a capacitor or of its
//! units that a symmetry statement makes each other's images, held to be
//! mirror images as drawn (native/images.rs's `check_images`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};

use tech::LeastRows;

use super::*;
use crate::checking::Devices;
use crate::declarations::{CapacitorUnits, Capacitors, CellRow, RowImage, Taps};
use crate::fixtures::tech;
use crate::instances::Children;
use crate::native::{self, Failure, Given, Native, Placement};
use crate::text::Value;

const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

/// Each placement's own digest, so that none lends another its measures.
static PLACED: AtomicU64 = AtomicU64::new(0);

/// The schematic's capacitors, of `tech`'s MIM class: C1 and C2, 5 by 5
/// um, two units each, from `top` to `b1` and `b2`; CL, 5 um wide and 8 um
/// long, two units, from `top` to `bl`; CS, 5 by 5 um, one unit, from
/// `top` to `bs`; and, one unit each, off the grid's step, CW and CX 5.005
/// um wide and 5 um long, and CY and CZ 5 um wide and 5.005 um long; and
/// CB, 6 by 6 um, one unit, from `top` to `bb`.
fn capacitors(tech: &Tech) -> BTreeMap<String, Capacitor> {
    let cell = tech.pdk().layout.capacitors[0].cell.clone();
    let capacitor = |b: &str, length: i64, multiplier: i64| Capacitor {
        a: "top".into(),
        b: b.into(),
        cell: cell.clone(),
        width: 5000,
        length,
        multiplier,
    };
    BTreeMap::from([
        ("C1".to_string(), capacitor("b1", 5000, 2)),
        ("C2".to_string(), capacitor("b2", 5000, 2)),
        ("CL".to_string(), capacitor("bl", 8000, 2)),
        ("CS".to_string(), capacitor("bs", 5000, 1)),
        (
            "CW".to_string(),
            Capacitor {
                width: 5005,
                ..capacitor("bw", 5000, 1)
            },
        ),
        (
            "CX".to_string(),
            Capacitor {
                width: 5005,
                ..capacitor("bx", 5000, 1)
            },
        ),
        ("CY".to_string(), capacitor("by", 5005, 1)),
        ("CZ".to_string(), capacitor("bz", 5005, 1)),
        (
            "CB".to_string(),
            Capacitor {
                width: 6000,
                ..capacitor("bb", 6000, 1)
            },
        ),
    ])
}

/// A row of units named `name`, of `pattern` (with `|` for an axis), its
/// legs on `legs`, turning `turned`.
fn units(name: &str, pattern: &str, legs: &str, turned: &[(&str, i64)]) -> CapacitorUnits {
    let (places, right) = crate::declarations::unit_places(pattern).expect("a pattern of units");
    CapacitorUnits {
        places,
        right,
        name: Value::from(name),
        legs: Value::from(legs),
        turned: turned.iter().map(|(n, a)| (n.to_string(), *a)).collect(),
        source: Some("units.stk.star:7".into()),
    }
}

fn tap(name: &str, net: &str) -> Native {
    Native::Cell(CellRow::Taps(Taps {
        name: name.to_string(),
        ..Taps::on(net)
    }))
}

/// `rows` placed on `pdk` as one frame, of [`capacitors`] and no
/// transistor, `vss` the module's ground.
fn placed(pdk: &str, rows: &[Native]) -> std::result::Result<Placement, Failure> {
    placed_grouped(pdk, rows, &[])
}

/// `rows` placed as [`placed`] places them, the passive rows of each of
/// `fill_groups` of one `exclude_fill`.
fn placed_grouped(
    pdk: &str,
    rows: &[Native],
    fill_groups: &[crate::native::FillGroup],
) -> std::result::Result<Placement, Failure> {
    let none = BTreeMap::new();
    placed_among(
        pdk,
        rows,
        &none,
        &BTreeMap::new(),
        &BTreeMap::new(),
        fill_groups,
        &[],
        &BTreeMap::new(),
    )
}

/// `rows` placed as [`placed`] places them, their own rows to draw `units`
/// of each capacitor that it names, drawn in part with subcells.
fn placed_owning(
    pdk: &str,
    rows: &[Native],
    units: &[(&str, i64)],
) -> std::result::Result<Placement, Failure> {
    placed_among(
        pdk,
        rows,
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &[],
        &[],
        &units.iter().map(|&(n, k)| (n.to_string(), k)).collect(),
    )
}

/// `rows` placed as [`placed`] places them, the two rows of each of
/// `images` each other's images under a symmetry statement.
fn placed_imaged(
    pdk: &str,
    rows: &[Native],
    images: &[RowImage],
) -> std::result::Result<Placement, Failure> {
    placed_among(
        pdk,
        rows,
        &BTreeMap::new(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &[],
        images,
        &BTreeMap::new(),
    )
}

/// `rows` placed as [`placed`] places them, rows of cells placing
/// `instances`, drawn as `cells`, of `modules`, the members of each of
/// `fill_groups` of one `exclude_fill`, the two rows of each of `images`
/// each other's images under a symmetry statement, and the rows to draw
/// `units` of each capacitor that it names.
#[allow(clippy::too_many_arguments)]
fn placed_among(
    pdk: &str,
    rows: &[Native],
    instances: &BTreeMap<String, circuit_rust_proto::ledare::Instance>,
    cells: &BTreeMap<String, cell_rust_proto::ledare::Library>,
    modules: &BTreeMap<String, circuit_rust_proto::ledare::Module>,
    fill_groups: &[crate::native::FillGroup],
    images: &[RowImage],
    units: &BTreeMap<String, i64>,
) -> std::result::Result<Placement, Failure> {
    let tech = tech(pdk);
    let found = capacitors(&tech);
    let subcells = BTreeMap::new();
    let given = Given {
        tech: &tech,
        least: LeastRows::default(),
        devices: &Devices::new(),
        grounds: &["vss".to_string()].into(),
        resistors: &BTreeMap::new(),
        capacitors: &found,
        diodes: &BTreeMap::new(),
        children: Children {
            instances,
            cells,
            differing: &BTreeSet::new(),
            modules,
            subcells: &subcells,
            child_interfaces: None,
        },
        matched: &BTreeSet::new(),
        current: &[],
        single: &[],
        single_at: &[],
        untaken: &std::collections::BTreeMap::new(),
        uncontacted: &crate::uncontacted::Circuit::default(),
        script: false,
        rows: (0x0717, PLACED.fetch_add(1, Ordering::Relaxed)),
        fill_groups,
        units,
    };
    native::place(&given, rows, &[], None, &[], &[], &[], images)
}

/// The words of a placement's refusal.
fn refusal(found: std::result::Result<Placement, Failure>) -> String {
    match found {
        Err(Failure::Error(Error::Rows(words))) => words,
        other => panic!("a refusal: {other:?}"),
    }
}

/// `row` drawn on `tech`, each leg `length` long, or the least.
fn drawing(tech: &Tech, row: &CapacitorUnits, length: Option<i64>) -> Result<Drawing> {
    drawn(
        tech,
        row,
        &capacitors(tech),
        length,
        "units.stk.star:7: capacitor_units(...)",
    )
}

/// The shapes of `drawing` on `layer`, left to right.
fn on(drawing: &Drawing, layer: &str) -> Vec<Rect> {
    let mut found: Vec<Rect> = drawing
        .shapes
        .iter()
        .filter(|s| s.layer == layer)
        .map(|s| s.rect)
        .collect();
    found.sort_by_key(|r| (r.x0, r.y0));
    found
}

/// The rectangle of `drawing`'s terminal `name` of `device`.
fn terminal(drawing: &Drawing, device: &str, name: &str) -> Rect {
    drawing
        .terminals
        .iter()
        .find(|t| t.device == device && t.name == name)
        .unwrap_or_else(|| panic!("{device}'s {name}"))
        .shape
        .rect
}

#[test]
fn a_leg_is_a_one_cut_pad_wide_and_reaches_as_far_as_the_decks_plate() {
    // On gf180mcuD the decks' plate reaches 1.06 um from the top plate,
    // which the bottom plate encloses by 0.6 um, so a leg is 0.46 um long;
    // sky130A's decks don't grow the plate, and its leg is as long as it is
    // wide. Either is a via4's or a via3's pad across.
    for (pdk, width, least) in [("gf180mcuD", 280, 460), ("sky130A", 320, 320)] {
        let tech = tech(pdk);
        let rules = &tech.pdk().layout.capacitors[0];
        assert_eq!(leg(&tech, rules), Ok(Leg { width, least }), "{pdk}");
    }
}

#[test]
fn units_stand_at_one_pitch_centred_by_their_places_each_with_its_leg() {
    for pdk in PDKS {
        let tech = tech(pdk);
        let rules = &tech.pdk().layout.capacitors[0];
        let Leg { width, least } = leg(&tech, rules).expect("a leg");
        let row = units("units", "C1 C2 - C1 C2", "down", &[]);
        let found = drawing(&tech, &row, None).expect("drawn");
        let plates = on(&found, &rules.plate);
        let bottoms: Vec<Rect> = found
            .shapes
            .iter()
            .filter(|s| s.layer == rules.bottom && s.rect.height() > least)
            .map(|s| s.rect)
            .collect();
        assert_eq!((plates.len(), bottoms.len()), (4, 4), "{pdk}");
        // At one pitch, the bottom plates the capacitor rules' space apart,
        // the empty place keeping its pitch.
        let pitch = bottoms[0].width() + rules.space_nm;
        let x0s: Vec<i64> = bottoms.iter().map(|b| b.x0 - bottoms[0].x0).collect();
        assert_eq!(x0s, [0, pitch, 3 * pitch, 4 * pitch], "{pdk}");
        // Centred on the axis by its places, the top plates' bottom at 0.
        let span = bottoms[3].x1 + bottoms[0].x0;
        assert!(span.abs() < 2 * tech.grid(), "{pdk} {span}");
        assert!(plates.iter().all(|p| p.y0 == 0), "{pdk}");
        // A leg below each bottom plate, centred under it, as wide as a
        // one-cut pad and as long as the least, on its capacitor's net.
        let mut legs: Vec<&Shape> = found
            .shapes
            .iter()
            .filter(|s| s.layer == rules.bottom && s.rect.height() == least)
            .collect();
        legs.sort_by_key(|s| s.rect.x0);
        assert_eq!(legs.len(), 4, "{pdk}");
        for ((leg, bottom), net) in legs.iter().zip(&bottoms).zip(["b1", "b2", "b1", "b2"]) {
            assert_eq!(leg.net, net, "{pdk}");
            assert_eq!(leg.rect.width(), width, "{pdk}");
            assert_eq!(leg.rect.y1, bottom.y0, "{pdk}");
            assert!((leg.rect.x0 + leg.rect.x1 - bottom.x0 - bottom.x1).abs() < 2 * tech.grid());
        }
        // Terminals by their units, from the left: the pad over the top
        // plate, and the leg's foot, as wide as the leg and as long, at its
        // end.
        let names: Vec<String> = found
            .terminals
            .iter()
            .map(|t| format!("{}.{}", t.device, t.name))
            .collect();
        assert_eq!(
            names,
            [
                "C1.a.0", "C1.b.0", "C2.a.0", "C2.b.0", "C1.a.1", "C1.b.1", "C2.a.1", "C2.b.1"
            ],
            "{pdk}"
        );
        let foot = terminal(&found, "C1", "b.1");
        assert_eq!(
            foot,
            Rect::new(
                legs[2].rect.x0,
                legs[2].rect.y0,
                legs[2].rect.x1,
                legs[2].rect.y0 + width
            ),
            "{pdk}"
        );
        let pad = terminal(&found, "C2", "a.0");
        assert!(plates[1].contains(&pad) || pad.contains(&plates[1]) || pad.overlaps(&plates[1]));
        assert_eq!(found.clearance, rules.space_nm, "{pdk}");
    }
}

#[test]
fn legs_up_leave_the_units_above() {
    for pdk in PDKS {
        let tech = tech(pdk);
        let rules = &tech.pdk().layout.capacitors[0];
        let Leg { width, least } = leg(&tech, rules).expect("a leg");
        let found = drawing(&tech, &units("units", "C1 C1", "up", &[]), None).expect("drawn");
        let top = found
            .shapes
            .iter()
            .filter(|s| s.layer == rules.bottom && s.rect.height() > least)
            .map(|s| s.rect.y1)
            .max()
            .expect("bottom plates");
        let foot = terminal(&found, "C1", "b.0");
        assert_eq!(
            (foot.y0, foot.y1),
            (top + least - width, top + least),
            "{pdk}"
        );
    }
}

#[test]
fn a_leg_one_grid_step_shorter_than_the_least_is_refused() {
    let tech = tech("gf180mcuD");
    let row = units("units", "C1 C1", "down", &[]);
    assert!(drawing(&tech, &row, Some(460)).is_ok());
    assert_eq!(
        drawing(&tech, &row, Some(455)),
        Err(Error::Rows(
            "units.stk.star:7: capacitor_units(...): its units' legs are 0.455 um long, but on \
             gf180mcuD a leg reaches at least 0.46 um from the bottom plate, so that its foot \
             stands where the decks take the plate to end, or beyond"
                .into()
        ))
    );
}

#[test]
fn a_unit_turned_turns_about_its_centre_and_keeps_its_leg_on_the_rows_side() {
    // CL, 5 um wide and 8 um long, turned a quarter, is 8 um across and 5
    // um high; its leg leaves from the edge that then faces down, as long
    // as an upright unit's, at the pitch of the units as drawn.
    for pdk in PDKS {
        let tech = tech(pdk);
        let rules = &tech.pdk().layout.capacitors[0];
        let Leg { least, .. } = leg(&tech, rules).expect("a leg");
        let around = tech.enclosure(&rules.bottom, &rules.plate).expect("").sides;
        for angle in [90, 270] {
            let row = units("units", "CL CL", "down", &[("CL", angle)]);
            let found = drawing(&tech, &row, None).expect("drawn");
            let plates = on(&found, &rules.plate);
            assert_eq!(
                (plates[0].width(), plates[0].height()),
                (8000, 5000),
                "{pdk} {angle}"
            );
            let bottoms: Vec<Rect> = found
                .shapes
                .iter()
                .filter(|s| s.layer == rules.bottom && s.rect.height() > least)
                .map(|s| s.rect)
                .collect();
            assert_eq!(bottoms[0].width(), 8000 + 2 * around, "{pdk}");
            assert_eq!(
                bottoms[1].x0 - bottoms[0].x0,
                8000 + 2 * around + rules.space_nm,
                "{pdk}"
            );
            // The unit's own shapes, turned by `angle` about the origin and
            // moved: the top plate's cuts and markers with it.
            let unit =
                passives::capacitor_unit(&tech, "CL", &capacitors(&tech)["CL"]).expect("a unit");
            let mut own: Vec<(String, Rect)> = unit
                .shapes
                .iter()
                .map(|s| (s.layer.clone(), turned(s.rect, angle).expect("turned")))
                .collect();
            let first = own
                .iter()
                .find(|(l, _)| *l == rules.plate)
                .expect("a top plate")
                .1;
            let (dx, dy) = (plates[0].x0 - first.x0, plates[0].y0 - first.y0);
            own = own.into_iter().map(|(l, r)| (l, r.moved(dx, dy))).collect();
            for (layer, rect) in &own {
                assert!(
                    found
                        .shapes
                        .iter()
                        .any(|s| s.layer == *layer && s.rect == *rect),
                    "{pdk} {angle} {layer} {rect}"
                );
            }
            let foot = terminal(&found, "CL", "b.0");
            assert_eq!(foot.y0, bottoms[0].y0 - least, "{pdk} {angle}");
        }
        // A half turn of a square unit keeps the leg below it too.
        let found = drawing(
            &tech,
            &units("units", "C1 C1", "down", &[("C1", 180)]),
            None,
        )
        .expect("drawn");
        let foot = terminal(&found, "C1", "b.1");
        assert!(foot.y1 <= 0, "{pdk} {foot}");
    }
}

#[test]
fn a_row_of_two_extents_or_of_a_stranger_is_refused() {
    let tech = tech("sky130A");
    assert_eq!(
        drawing(&tech, &units("units", "C1 CL", "down", &[]), None),
        Err(Error::Rows(
            "units.stk.star:7: capacitor_units(...): its units are of one extent as drawn, but \
             C1's are 5.28 by 5.28 um and CL's 5.28 by 8.28 um, across by along"
                .into()
        ))
    );
    // Turned a quarter, CL is no more of C1's extent.
    assert!(drawing(&tech, &units("units", "C1 CL", "down", &[("CL", 90)]), None).is_err());
    assert_eq!(
        drawing(&tech, &units("units", "C1 C9 C8", "down", &[]), None),
        Err(Error::Rows(
            "units.stk.star:7: capacitor_units(...): C9, C8 are no capacitors of the schematic"
                .into()
        ))
    );
}

#[test]
fn a_row_of_units_among_the_rows_bounds_its_legs_and_counts_its_plates() {
    for pdk in PDKS {
        let tech = tech(pdk);
        let rules = &tech.pdk().layout.capacitors[0];
        let Leg { least, .. } = leg(&tech, rules).expect("a leg");
        let found = placed(
            pdk,
            &[
                Native::CapacitorUnits(units("units", "C1 C2 C1 C2", "down", &[])),
                tap("tie", "vss"),
            ],
        )
        .expect("placed");
        let [row, tie] = found.rows.as_slice() else {
            panic!("two rows");
        };
        assert_eq!(
            found.plates.entries,
            [("C1".to_string(), 2), ("C2".to_string(), 2)],
            "{pdk}"
        );
        // Its contacts, left to right, each its unit's terminal.
        let names: Vec<&str> = row.contacts.iter().map(|c| c.name.as_str()).collect();
        for name in [
            "units.C1.a.0",
            "units.C1.b.0",
            "units.C2.b.1",
            "units.C2.a.1",
        ] {
            assert!(names.contains(&name), "{pdk} {names:?}");
        }
        let foot = row
            .contacts
            .iter()
            .find(|c| c.name == "units.C1.b.0")
            .expect("a foot");
        assert_eq!((foot.kind, foot.shape.net.as_str()), ("terminal", "b1"));
        // Its bound, the box of its conductors and cuts, ends at the feet,
        // and keeps the plate's space on the bottom plate's layer.
        let bound = found.objects.get("row.units").expect("its bound");
        assert_eq!(bound.y0, foot.shape.rect.y0, "{pdk}");
        let bottom = found
            .shapes
            .iter()
            .find(|s| s.layer == rules.bottom && s.rect.height() > least);
        assert_eq!(bound.y0, bottom.expect("a plate").rect.y0 - least, "{pdk}");
        assert!(
            found
                .object_spaces
                .get("row.units")
                .expect("its spaces")
                .contains(&(rules.bottom.clone(), rules.space_nm)),
            "{pdk}"
        );
        // Its envelope holds its legs; the tie below it, which draws nothing
        // on the bottom plate's layer, keeps the rules between their shapes
        // and not the plate's space, nothing of it under a top plate on a
        // layer that the plate mustn't straddle (sky130A's capm.10), and
        // spans it.
        assert_eq!(row.envelope.y0, bound.y0, "{pdk}");
        let apart = row.envelope.y0 - tie.envelope.y1;
        assert!((0..rules.space_nm).contains(&apart), "{pdk} {apart}");
        let plates: Vec<Rect> = found
            .shapes
            .iter()
            .filter(|s| s.layer == rules.plate)
            .map(|s| s.rect)
            .collect();
        for s in found
            .shapes
            .iter()
            .filter(|s| rules.no_straddle.contains(&s.layer))
        {
            assert!(plates.iter().all(|p| !p.overlaps(&s.rect)), "{pdk} {s:?}");
        }
        let rail = tie.rail.as_ref().expect("its rail").shape.rect;
        assert!(
            rail.x0 <= row.envelope.x0 && row.envelope.x1 <= rail.x1,
            "{pdk}"
        );
        assert!(tie.active.x0 <= row.envelope.x0 && row.envelope.x1 <= tie.active.x1);
    }
}

#[test]
fn rows_of_units_stand_column_over_column_and_count_together() {
    let found = placed(
        "sky130A",
        &[
            Native::CapacitorUnits(units("upper", "C1 C2 CS", "down", &[])),
            Native::CapacitorUnits(units("lower", "C2 C1 -", "down", &[("C1", 90)])),
        ],
    )
    .expect("placed");
    assert_eq!(found.plates.get("C1"), Some(&2));
    let plates = |row: &str| -> Vec<i64> {
        let mut x: Vec<i64> = found
            .shapes
            .iter()
            .filter(|s| s.layer == "capm" && found.owners.get(s) == Some(&row.to_string()))
            .map(|s| s.rect.x0)
            .collect();
        x.sort();
        x
    };
    let (upper, lower) = (plates("upper"), plates("lower"));
    assert_eq!(upper[..2], lower[..], "{upper:?} {lower:?}");
}

#[test]
fn a_capacitors_units_are_its_multiplier_turned_alike_where_it_isnt_square() {
    assert_eq!(
        refusal(placed(
            "sky130A",
            &[Native::CapacitorUnits(units(
                "units",
                "C1 C2 C1",
                "down",
                &[]
            ))]
        )),
        "place_rows draws 1 unit of C2 in rows units, but the schematic's C2 has 2"
    );
    assert_eq!(
        refusal(placed(
            "gf180mcuD",
            &[
                Native::CapacitorUnits(units("upper", "CL", "down", &[("CL", 90)])),
                Native::CapacitorUnits(units("lower", "CL", "down", &[])),
            ]
        )),
        "place_rows: CL isn't square, but row 'upper' turns its units a quarter and row 'lower' \
         doesn't; turn them alike, as LVS compares one width and one length for all of its units"
    );
    // A square capacitor's units may turn unalike, as they extract alike.
    assert!(
        placed(
            "gf180mcuD",
            &[
                Native::CapacitorUnits(units("upper", "C1", "down", &[("C1", 90)])),
                Native::CapacitorUnits(units("lower", "C1", "up", &[])),
            ]
        )
        .is_ok()
    );
    // A capacitor drawn whole and as units.
    let whole = Native::Capacitors(Capacitors {
        names: vec!["C2".into()],
        name: Value::from("whole"),
        contacts: Value::from("left"),
        turned: Vec::new(),
        source: None,
    });
    assert_eq!(
        refusal(placed(
            "sky130A",
            &[
                whole,
                Native::CapacitorUnits(units("units", "C1 C2 C1 C2", "down", &[]))
            ]
        )),
        "place_rows draws C2 in a row of its own and in rows of capacitor units; a capacitor is \
         drawn whole or as units"
    );
}

#[test]
fn a_layouts_rows_hold_its_own_count_of_a_capacitor_drawn_in_part() {
    let row = |pattern: &str| Native::CapacitorUnits(units("units", pattern, "down", &[]));
    // C1's 2 units, one the layout's own, the other a subcell's.
    assert!(placed_owning("gf180mcuD", &[row("C1 C2 C2")], &[("C1", 1)]).is_ok());
    assert_eq!(
        refusal(placed_owning(
            "gf180mcuD",
            &[row("C1 C1 C2 C2")],
            &[("C1", 1)]
        )),
        "place_rows draws 2 units of C1 in rows units, but its own rows draw 1 of the \
         schematic's 2, as the plan counts them, its subcells the rest"
    );
    // One that the subcells draw whole is no unit of its rows'.
    assert_eq!(
        refusal(placed_owning("gf180mcuD", &[row("C1 C2 C2")], &[("C1", 0)])),
        "place_rows draws 1 unit of C1 in rows units, but its own rows draw 0 of the \
         schematic's 2, as the plan counts them, its subcells the rest"
    );
    // One that its rows are to draw and don't.
    assert_eq!(
        refusal(placed_owning("gf180mcuD", &[row("C2 C2")], &[("C1", 1)])),
        "place_rows draws no unit of C1, but its own rows draw 1 of the schematic's 2, as the \
         plan counts them, its subcells the rest"
    );
}

/// `frames`, each its name and rows, placed side by side on `pdk` as
/// [`placed`] places one frame's rows, their own rows to draw `units` of
/// each capacitor that it names.
fn frames_owning(
    pdk: &str,
    frames: Vec<(&str, Vec<Native>)>,
    units: &[(&str, i64)],
) -> std::result::Result<Placement, Failure> {
    let tech = tech(pdk);
    let found = capacitors(&tech);
    let subcells = BTreeMap::new();
    let units: BTreeMap<String, i64> = units.iter().map(|&(n, k)| (n.to_string(), k)).collect();
    let given = Given {
        tech: &tech,
        least: LeastRows::default(),
        devices: &Devices::new(),
        grounds: &["vss".to_string()].into(),
        resistors: &BTreeMap::new(),
        capacitors: &found,
        diodes: &BTreeMap::new(),
        children: Children {
            instances: &BTreeMap::new(),
            cells: &BTreeMap::new(),
            differing: &BTreeSet::new(),
            modules: &BTreeMap::new(),
            subcells: &subcells,
            child_interfaces: None,
        },
        matched: &BTreeSet::new(),
        current: &[],
        single: &[],
        single_at: &[],
        untaken: &std::collections::BTreeMap::new(),
        uncontacted: &crate::uncontacted::Circuit::default(),
        script: false,
        rows: (0x0717, PLACED.fetch_add(1, Ordering::Relaxed)),
        fill_groups: &[],
        units: &units,
    };
    let frames: Vec<Option<native::Frame>> = frames
        .into_iter()
        .map(|(name, rows)| {
            Some(native::Frame {
                name: name.to_string(),
                rows,
                gaps: Vec::new(),
                images: Vec::new(),
            })
        })
        .collect();
    native::place_frames(
        &given,
        &frames,
        &[],
        &Value::from("top"),
        &[],
        None,
        None,
        &[],
        &[],
    )
}

#[test]
fn a_frame_that_draws_none_of_a_capacitor_drawn_in_part_leaves_it_to_another() {
    let row = |name: &str, pattern: &str| Native::CapacitorUnits(units(name, pattern, "down", &[]));
    // C1's one unit of its own in the left frame, CS whole in the right:
    // the right frame's rows draw none of C1, which is no refusal.
    assert!(
        frames_owning(
            "gf180mcuD",
            vec![
                ("left", vec![row("ones", "C1")]),
                ("right", vec![row("others", "CS")]),
            ],
            &[("C1", 1)],
        )
        .is_ok()
    );
    // No frame's rows draw it: refused, of the whole layout.
    assert_eq!(
        refusal(frames_owning(
            "gf180mcuD",
            vec![
                ("left", vec![row("twos", "C2 C2")]),
                ("right", vec![row("others", "CS")]),
            ],
            &[("C1", 1)],
        )),
        "place_frames draws no unit of C1, but its own rows draw 1 of the schematic's 2, as the \
         plan counts them, its subcells the rest"
    );
}

#[test]
fn a_tap_row_among_passive_rows_alone_is_a_tie_but_a_frame_of_taps_alone_isnt() {
    let row = || Native::CapacitorUnits(units("units", "C1 C1", "down", &[]));
    assert!(placed("gf180mcuD", &[tap("tie", "vss"), row()]).is_ok());
    for rows in [vec![tap("tie", "vss")], vec![row(), tap("top", "vdd")]] {
        let found = placed("sky130A", &rows);
        let Err(Failure::Problems { problems, .. }) = found else {
            panic!("refused: {found:?}");
        };
        assert!(
            problems.iter().any(|p| p.wrong == "no row has transistors"
                || p.wrong == "vdd is the bulk of no transistor in the rows"),
            "{problems:?}"
        );
    }
}

#[test]
fn a_tie_beside_passive_rows_alone_stands_on_the_frames_axis() {
    // A row whose first place is empty stands centred by its places, so its
    // units' box stands off the axis, to its right; the tie spans them as
    // far either side of the axis, as the frame's rows stand about it.
    for pdk in PDKS {
        let found = placed(
            pdk,
            &[
                Native::CapacitorUnits(units("units", "- C1 C1", "down", &[])),
                tap("tie", "vss"),
            ],
        )
        .expect("placed");
        let [row, tie] = found.rows.as_slice() else {
            panic!("two rows");
        };
        let rail = tie.rail.as_ref().expect("its rail").shape.rect;
        assert_eq!(rail.x0, -rail.x1, "{pdk} {rail}");
        assert_eq!(tie.active.x0, -tie.active.x1, "{pdk}");
        assert!(
            row.envelope.x0 + row.envelope.x1 > 0,
            "{pdk} {}",
            row.envelope
        );
        assert!(
            rail.x1 >= row.envelope.x1 && rail.x0 <= -row.envelope.x1,
            "{pdk}"
        );
    }
}

#[test]
fn a_tie_beside_rows_of_cells_spans_them_whatever_passive_row_stands_by() {
    // A frame of a row of cells and a wider passive row, with no
    // transistors: the tie spans the row of cells as it did before rows of
    // units, not the passive row.
    use crate::declarations::Instances;
    use crate::fixtures::{cell_modules, libraries};
    let modules = cell_modules();
    let instances: BTreeMap<String, circuit_rust_proto::ledare::Instance> =
        match &modules["top"].body {
            Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) => netlist
                .instances
                .iter()
                .map(|i| (i.name.clone(), i.clone()))
                .collect(),
            _ => panic!("top has a netlist"),
        };
    let cells_row = || {
        Native::Instances(Instances {
            left: vec!["X1".into()],
            right: None,
            name: Value::from("stages"),
            mirrored: Vec::new(),
            turned: Vec::new(),
            source: None,
        })
    };
    for pdk in PDKS {
        let cells = libraries(pdk);
        let rail = |rows: &[Native]| -> (Rect, Rect) {
            let found = placed_among(
                pdk,
                rows,
                &instances,
                &cells,
                &modules,
                &[],
                &[],
                &BTreeMap::new(),
            )
            .expect("placed");
            let row = |name: &str| {
                found
                    .rows
                    .iter()
                    .find(|r| r.name == name)
                    .expect("the row")
                    .clone()
            };
            let (stages, tie) = (row("stages"), row("tie"));
            (
                tie.rail.as_ref().expect("its rail").shape.rect,
                stages.envelope,
            )
        };
        let (alone, stages) = rail(&[cells_row(), tap("tie", "vss")]);
        let units = Native::CapacitorUnits(units("units", "C1 C2 C1 C2", "down", &[]));
        let (beside, _) = rail(&[cells_row(), units, tap("tie", "vss")]);
        assert_eq!((beside.x0, beside.x1), (alone.x0, alone.x1), "{pdk}");
        assert!(
            alone.x0 <= stages.x0 && stages.x1 <= alone.x1,
            "{pdk} {alone} {stages}"
        );
    }
}

#[test]
fn rows_of_one_exclude_fill_keep_no_space_between_their_fill_exclusions() {
    // On gf180mcuD each unit's bottom plate carries its own NDMY, 20 um
    // apart from another's; two rows of units that one `exclude_fill`
    // names, which the layout merges, stand the plate's space apart, with
    // their least gap, which a lowering reads, alike.
    let rows = [
        Native::CapacitorUnits(units("upper", "C1 C1", "down", &[])),
        Native::CapacitorUnits(units("lower", "C2 C2", "down", &[])),
    ];
    // The upper row's exclusions over its plates, from its feet up by the
    // leg, 0.46 um, and the lower row's top: 20 um apart, less the leg.
    let apart = |found: &Placement| found.rows[0].envelope.y0 - found.rows[1].envelope.y1;
    let alone = placed_grouped("gf180mcuD", &rows, &[]).expect("placed");
    assert!(apart(&alone) >= 20000 - 460, "{}", apart(&alone));
    let group = crate::native::FillGroup {
        instances: Vec::new(),
        rows: vec!["upper".to_string(), "lower".to_string()],
        source: None,
    };
    let merged = placed_grouped("gf180mcuD", &rows, &[group]).expect("placed");
    assert!(apart(&merged) < 5000, "{}", apart(&merged));
    assert!(apart(&merged) >= 1200, "{}", apart(&merged));
    // The least that a lowering reads, between the rows' offsets, as placed.
    assert_eq!(
        merged.least,
        [merged.rows[0].offset - merged.rows[1].offset]
    );
}

#[test]
fn one_capacitor_split_across_two_fill_groups_keeps_the_exclusions_space() {
    // On gf180mcuD, two rows of units of the same capacitor C1 in two
    // separate `exclude_fill` statements are matched by row name, not by
    // device name, so they keep DE.4's 20 um between their NDMYs (unlike
    // two rows in one statement, which stand the plate's space apart).
    let rows = [
        Native::CapacitorUnits(units("upper", "C1", "down", &[])),
        Native::CapacitorUnits(units("lower", "C1", "down", &[])),
    ];
    let apart = |found: &Placement| found.rows[0].envelope.y0 - found.rows[1].envelope.y1;
    let split = [
        crate::native::FillGroup {
            instances: Vec::new(),
            rows: vec!["upper".to_string()],
            source: None,
        },
        crate::native::FillGroup {
            instances: Vec::new(),
            rows: vec!["lower".to_string()],
            source: None,
        },
    ];
    let kept = placed_grouped("gf180mcuD", &rows, &split).expect("placed");
    assert_eq!(apart(&kept), 20000, "{}", apart(&kept));
    let merged = placed_grouped(
        "gf180mcuD",
        &rows,
        &[crate::native::FillGroup {
            instances: Vec::new(),
            rows: vec!["upper".to_string(), "lower".to_string()],
            source: None,
        }],
    )
    .expect("placed");
    assert!(apart(&merged) < 5000, "{}", apart(&merged));
    assert!(apart(&merged) >= 1200, "{}", apart(&merged));
}

#[test]
fn one_capacitor_split_across_a_row_of_cells_keeps_the_exclusions_space() {
    // On gf180mcuD, two `legs = "down"` rows of units in two separate
    // `exclude_fill` statements separated by a row of cells (`faced` ->
    // `cells_gap`) must still keep DE.4's full 20 um between their drawn
    // bounding boxes (including the upper row's 460 nm leg), not just between
    // their raw unit NDMY shapes.
    use crate::declarations::Instances;
    use crate::fixtures::{cell_modules, libraries};
    let modules = cell_modules();
    let instances: BTreeMap<String, circuit_rust_proto::ledare::Instance> =
        match &modules["top"].body {
            Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) => netlist
                .instances
                .iter()
                .map(|i| (i.name.clone(), i.clone()))
                .collect(),
            _ => panic!("top has a netlist"),
        };
    let cells = libraries("gf180mcuD");
    let rows = [
        Native::CapacitorUnits(units("upper", "C1", "down", &[])),
        Native::Instances(Instances {
            left: vec!["X1".into()],
            right: None,
            name: Value::from("mid"),
            mirrored: Vec::new(),
            turned: Vec::new(),
            source: None,
        }),
        Native::CapacitorUnits(units("lower", "C1", "down", &[])),
    ];
    let split = [
        crate::native::FillGroup {
            instances: Vec::new(),
            rows: vec!["upper".to_string()],
            source: None,
        },
        crate::native::FillGroup {
            instances: Vec::new(),
            rows: vec!["lower".to_string()],
            source: None,
        },
    ];
    let found = placed_among(
        "gf180mcuD",
        &rows,
        &instances,
        &cells,
        &modules,
        &split,
        &[],
        &BTreeMap::new(),
    )
    .expect("placed");
    let upper = found
        .rows
        .iter()
        .find(|r| r.name == "upper")
        .expect("upper");
    let lower = found
        .rows
        .iter()
        .find(|r| r.name == "lower")
        .expect("lower");
    let gap = upper.envelope.y0 - lower.envelope.y1;
    assert!(
        gap >= 20000,
        "expected >= 20000 nm between stated boxes across cells row, got {gap}"
    );
}

#[test]
fn legacy_fill_group_instances_places_capacitor_units_identically_to_rows() {
    // Saved declarations that still carry passive device names in
    // `FillGroup.instances` (with empty `rows`) map those devices' rows to
    // the group rather than silently dropping the grouping.
    let rows = [
        Native::CapacitorUnits(units("upper", "C1 C2", "down", &[])),
        Native::CapacitorUnits(units("lower", "C2 C1", "down", &[])),
    ];
    let by_rows = placed_grouped(
        "gf180mcuD",
        &rows,
        &[crate::native::FillGroup {
            instances: Vec::new(),
            rows: vec!["upper".to_string(), "lower".to_string()],
            source: None,
        }],
    )
    .expect("placed by rows");
    let legacy = placed_grouped(
        "gf180mcuD",
        &rows,
        &[crate::native::FillGroup {
            instances: vec!["C1".to_string(), "C2".to_string()],
            rows: Vec::new(),
            source: None,
        }],
    )
    .expect("placed by legacy instances");
    let offsets = |p: &Placement| -> Vec<i64> { p.rows.iter().map(|r| r.offset).collect() };
    assert_eq!(offsets(&legacy), offsets(&by_rows));
}

/// A row of a capacitor, `name`, of the schematic's `capacitor`, its
/// bottom plate's cuts on the right.
fn capacitor_row(name: &str, capacitor: &str) -> Native {
    Native::Capacitors(Capacitors {
        names: vec![capacitor.into()],
        name: Value::from(name),
        contacts: Value::from("right"),
        turned: Vec::new(),
        source: Some("pair.stk:3".into()),
    })
}

/// The space between `found`'s rects on `layer` that stand below its row
/// `between`'s envelope and those above it, nearest each other.
fn across(found: &Placement, layer: &str, between: usize) -> i64 {
    let middle = found.rows[between].envelope;
    let on = || {
        found
            .shapes
            .iter()
            .filter(|s| s.layer == layer)
            .map(|s| s.rect)
    };
    let below = on().filter(|r| r.y1 <= middle.y1).map(|r| r.y1).max();
    let above = on().filter(|r| r.y0 >= middle.y0).map(|r| r.y0).min();
    above.expect("a shape above") - below.expect("a shape below")
}

/// That `found`, three rows whose first and last hold a bound beyond the
/// middle one that its neighbours' gaps don't, gives that bound whole, the
/// rows as placed holding it, and each gap's least as the neighbours alone
/// place the rows, whose sum doesn't reach it (`stacking::least_apart`), so
/// that a lowering may trade the two gaps, never narrowing their sum below
/// the bound.
fn given_whole(found: &Placement, pdk: &str) {
    let (upper, lower) = (&found.rows[0], &found.rows[2]);
    let bounds: Vec<(&str, &str, i64)> = found
        .beyond
        .iter()
        .map(|a| (a.lower.as_str(), a.upper.as_str(), a.least))
        .collect();
    let least = upper.offset - lower.offset;
    assert_eq!(
        bounds,
        [(lower.name.as_str(), upper.name.as_str(), least)],
        "{pdk}"
    );
    assert!(
        found.least.iter().sum::<i64>() < least,
        "{pdk}: {:?}",
        found.least
    );
}

#[test]
fn rows_of_a_capacitor_across_a_tie_keep_their_rules_from_each_other() {
    // Two rows of a capacitor about a substrate tie, as
    // proposals/done/capacitor_pairs.md draws a pair about the rail on its
    // frame's axis: the tie shares no layer and no rule with them, and its
    // neighbours' gaps alone left the capacitors as near each other as its
    // height, 0.38 um on gf180mcuD and 0.32 um on sky130A, under the
    // plates' 1.2 um (MIMTM.1; capm.2a, capm.2b, m3.3cd) and, on gf180mcuD,
    // DE.4's 20 um between their NDMY, which `finish` refused. The upper
    // keeps from the lower what it keeps from a neighbour: the plates'
    // space, and the fill exclusion's but where one `exclude_fill` names
    // both; and the lowering keeps that bound itself between the two rows.
    let group = crate::native::FillGroup {
        instances: Vec::new(),
        rows: vec!["c1".to_string(), "c2".to_string()],
        source: None,
    };
    for pdk in PDKS {
        let tech = tech(pdk);
        let rules = tech.pdk().layout.capacitors[0].clone();
        let fill = tech.pdk().layout.fill_exclusion.clone();
        let rows = [
            capacitor_row("c1", "C1"),
            tap("tie", "vss"),
            capacitor_row("c2", "C2"),
        ];
        let alone = placed_grouped(pdk, &rows, &[]).expect("placed");
        let merged = placed_grouped(pdk, &rows, std::slice::from_ref(&group)).expect("placed");
        assert_eq!(across(&merged, &rules.bottom, 1), rules.space_nm, "{pdk}");
        if fill.is_empty() {
            assert_eq!(across(&alone, &rules.bottom, 1), rules.space_nm, "{pdk}");
        } else {
            let space = tech.space(&fill, None).expect("the exclusion's space");
            assert_eq!(across(&alone, &fill, 1), space, "{pdk}");
        }
        for found in [&alone, &merged] {
            given_whole(found, pdk);
        }
    }
}

#[test]
fn rows_of_units_across_a_tie_keep_their_rules_from_each_other() {
    // Two rows of units across a tie, alike: on gf180mcuD each unit's NDMY
    // stands 20 um from the other row's, unless one `exclude_fill` names
    // both rows, and then their boxes, the upper's legs among
    // them, stand the plates' space apart, as on sky130A.
    let group = crate::native::FillGroup {
        instances: Vec::new(),
        rows: vec!["upper".to_string(), "lower".to_string()],
        source: None,
    };
    for pdk in PDKS {
        let tech = tech(pdk);
        let rules = tech.pdk().layout.capacitors[0].clone();
        let fill = tech.pdk().layout.fill_exclusion.clone();
        let rows = [
            Native::CapacitorUnits(units("upper", "C1 C1", "down", &[])),
            tap("tie", "vss"),
            Native::CapacitorUnits(units("lower", "C2 C2", "down", &[])),
        ];
        let apart = |found: &Placement| found.rows[0].envelope.y0 - found.rows[2].envelope.y1;
        let alone = placed_grouped(pdk, &rows, &[]).expect("placed");
        let merged = placed_grouped(pdk, &rows, std::slice::from_ref(&group)).expect("placed");
        assert_eq!(apart(&merged), rules.space_nm, "{pdk}");
        if fill.is_empty() {
            assert_eq!(apart(&alone), rules.space_nm, "{pdk}");
        } else {
            let space = tech.space(&fill, None).expect("the exclusion's space");
            assert_eq!(across(&alone, &fill, 1), space, "{pdk}");
        }
        for found in [&alone, &merged] {
            given_whole(found, pdk);
        }
    }
}

/// A row of the capacitor `device` named `name`, its cuts on `contacts`,
/// turned `turned` where it is a turn.
fn whole(name: &str, device: &str, contacts: &str, turned: Option<i64>) -> Native {
    Native::Capacitors(Capacitors {
        names: vec![device.into()],
        name: Value::from(name),
        contacts: Value::from(contacts),
        turned: turned
            .map(|a| (device.to_string(), a))
            .into_iter()
            .collect(),
        source: Some(format!("pair.stk:{}", name.len())),
    })
}

/// Rows `a` and `b` of the two placed rows each other's images, across
/// where `across`.
fn image(a: usize, b: usize, across: bool) -> RowImage {
    RowImage { a, b, across }
}

#[test]
fn two_rows_of_a_capacitor_are_images_top_to_bottom_in_their_netted_shapes() {
    for pdk in PDKS {
        let rows = |lower: Native| {
            vec![
                whole("upper", "C1", "right", None),
                tap("tie", "vss"),
                lower,
            ]
        };
        let mirror_y = [image(0, 2, false)];
        let half_turn = [image(0, 2, true)];
        // Under mirror_y one contacts side, or the other side turned a
        // half, gf180mcuD's marker at y = 0 of both alike.
        assert!(
            placed_imaged(pdk, &rows(whole("lower", "C2", "right", None)), &mirror_y).is_ok(),
            "{pdk}"
        );
        assert!(
            placed_imaged(
                pdk,
                &rows(whole("lower", "C2", "left", Some(180))),
                &mirror_y
            )
            .is_ok(),
            "{pdk}"
        );
        // The other side alone, or a turn alone, isn't the image.
        for lower in [
            whole("lower", "C2", "left", None),
            whole("lower", "C2", "right", Some(180)),
        ] {
            let words = refusal(placed_imaged(pdk, &rows(lower), &mirror_y));
            assert!(
                words.starts_with("pair.stk:5: capacitors('C1', name='upper', contacts='right')"),
                "{words}"
            );
            assert!(
                words.contains(
                    "are each other's images under a symmetry statement of their frame, but not \
                     as drawn"
                ),
                "{words}"
            );
            assert!(
                words.contains(
                    "under mirror_y the image of one turned t states the same contacts side \
                     turned -t"
                ),
                "{words}"
            );
        }
        // Under a half turn about the axis it is the other way round.
        assert!(
            placed_imaged(pdk, &rows(whole("lower", "C2", "left", None)), &half_turn).is_ok(),
            "{pdk}"
        );
        let words = refusal(placed_imaged(
            pdk,
            &rows(whole("lower", "C2", "right", None)),
            &half_turn,
        ));
        assert!(
            words.contains("turned top to bottom and across the axis"),
            "{words}"
        );
        // Turned rows: under mirror_y one turned 90 is the image of one
        // turned 270, not of another turned 90; under a half turn, of the
        // other side turned 90 too.
        let turned = |upper: (&str, i64), lower: (&str, i64), across: bool| {
            placed_imaged(
                pdk,
                &[
                    whole("upper", "C1", upper.0, Some(upper.1)),
                    tap("tie", "vss"),
                    whole("lower", "C2", lower.0, Some(lower.1)),
                ],
                &[image(0, 2, across)],
            )
        };
        assert!(
            turned(("right", 90), ("right", 270), false).is_ok(),
            "{pdk}"
        );
        assert!(
            turned(("right", 90), ("right", 90), false).is_err(),
            "{pdk}"
        );
        assert!(turned(("right", 90), ("left", 90), false).is_ok(), "{pdk}");
        assert!(turned(("right", 90), ("left", 90), true).is_ok(), "{pdk}");
        assert!(turned(("right", 90), ("right", 270), true).is_ok(), "{pdk}");
        assert!(turned(("right", 90), ("right", 90), true).is_err(), "{pdk}");
        // Sides and turns that are images, of sizes off the grid's step:
        // under a half turn, unturned rows of the two sides, a plate's
        // middle off the grid; under mirror_y, unturned rows of one side,
        // their cuts and pads. The hint says which it is.
        for (upper, lower, across) in [("CW", "CX", true), ("CY", "CZ", false)] {
            let side = if across { "left" } else { "right" };
            let words = refusal(placed_imaged(
                pdk,
                &[
                    whole("upper", upper, "right", None),
                    tap("tie", "vss"),
                    whole("lower", lower, side, None),
                ],
                &[image(0, 2, across)],
            ));
            assert!(
                words.contains(
                    "their contacts sides and turns are images and their capacitors alike, but \
                     their drawn shapes aren't"
                ),
                "{pdk} {upper}: {words}"
            );
        }
        // Capacitors of two sizes, one side unturned: the sizes, not the
        // grid, are why.
        let words = refusal(placed_imaged(
            pdk,
            &[
                whole("upper", "CS", "right", None),
                tap("tie", "vss"),
                whole("lower", "CB", "right", None),
            ],
            &[image(0, 2, false)],
        ));
        assert!(
            words.contains(
                "their capacitors differ, 5000 by 5000 nm across and up, 1 of them, against \
                 6000 by 6000 nm, 1, so their rows can't be images"
            ),
            "{pdk}: {words}"
        );
        assert!(!words.contains("off the grid"), "{pdk}: {words}");
        // Two rows with nothing between them, of capacitors of two
        // multipliers.
        let next = [
            whole("upper", "C1", "right", None),
            whole("lower", "C2", "right", None),
        ];
        assert!(
            placed_imaged(pdk, &next, &[image(0, 1, false)]).is_ok(),
            "{pdk}"
        );
    }
}

#[test]
fn a_row_of_a_capacitor_is_its_own_image_top_to_bottom_but_not_across() {
    for pdk in PDKS {
        let rows = [whole("own", "CS", "right", None)];
        assert!(
            placed_imaged(pdk, &rows, &[image(0, 0, false)]).is_ok(),
            "{pdk}"
        );
        let words = refusal(placed_imaged(pdk, &rows, &[image(0, 0, true)]));
        assert!(
            words.contains(
                "capacitors('CS', name='own', contacts='right') is its own image under a \
                 symmetry statement of their frame, but not as drawn"
            ),
            "{words}"
        );
    }
}

#[test]
fn two_rows_of_capacitor_units_are_images_with_their_legs_on_opposite_sides() {
    for pdk in PDKS {
        let rows = |upper: &str, lower: &str, turned: &[(&str, i64)]| {
            vec![
                Native::CapacitorUnits(units("upper", "C1 C2", upper, &[])),
                Native::CapacitorUnits(units("lower", "C2 C1", lower, turned)),
            ]
        };
        for across in [false, true] {
            let images = [image(0, 1, across)];
            let found = placed_imaged(pdk, &rows("down", "up", &[]), &images);
            assert!(found.is_ok(), "{pdk} {across}: {found:?}");
            let words = refusal(placed_imaged(pdk, &rows("down", "down", &[]), &images));
            assert!(words.contains("legs leave on opposite sides"), "{words}");
        }
        // Units of another size are no images.
        let sized = vec![
            Native::CapacitorUnits(units("upper", "C1 C1", "down", &[])),
            Native::CapacitorUnits(units("lower", "CL CL", "up", &[])),
        ];
        let words = refusal(placed_imaged(pdk, &sized, &[image(0, 1, false)]));
        assert!(words.contains("but not as drawn"), "{words}");
    }
}

#[test]
fn a_row_image_of_another_row_or_of_none_is_refused() {
    let rows = [
        whole("upper", "C1", "right", None),
        tap("tie", "vss"),
        whole("lower", "C2", "right", None),
    ];
    let words = refusal(placed_imaged("sky130A", &rows, &[image(0, 1, false)]));
    assert!(
        words.ends_with(
            "place_rows's rows are made each other's images by a symmetry statement only where \
             both are rows of a capacitor or of capacitor units, both are rows of resistors, or \
             both are rows of transistors"
        ),
        "{words}"
    );
    assert_eq!(
        refusal(placed_imaged("sky130A", &rows, &[image(0, 3, false)])),
        "place_rows: a symmetry statement makes its rows[0] and rows[3] each other's images, \
         but it has 3 rows"
    );
}

#[test]
fn a_mirrored_row_of_units_draws_about_the_axis_on_both_pdks() {
    for pdk in PDKS {
        let tech = tech(pdk);
        let row = units("caps", "C1 C2 - | - C2 C1", "down", &[]);
        let found = drawing(&tech, &row, None).expect("mirrored row draws");
        let drawn: BTreeSet<(String, Rect)> = found
            .shapes
            .iter()
            .filter(|s| !s.net.is_empty())
            .map(|s| (s.layer.clone(), s.rect))
            .collect();
        let reflected: BTreeSet<(String, Rect)> = drawn
            .iter()
            .map(|(l, r)| (l.clone(), Rect::new(-r.x1, r.y0, -r.x0, r.y1)))
            .collect();
        assert_eq!(drawn, reflected, "{pdk}");
        // Placed through native::place with matching counts (two C1, two C2).
        let placed_row = placed(pdk, &[Native::CapacitorUnits(row)]);
        assert!(placed_row.is_ok(), "{pdk}: {placed_row:?}");
        // Quarter-turned pair on both sides also mirrors about x = 0.
        let turned = units("turned", "CL | CL", "up", &[("CL", 90)]);
        assert!(drawing(&tech, &turned, None).is_ok(), "{pdk}");
    }
}

#[test]
fn a_mirrored_row_of_units_refuses_a_plate_whose_middle_is_off_the_grid() {
    for pdk in PDKS {
        let tech = tech(pdk);
        let cell = tech.pdk().layout.capacitors[0].cell.clone();
        // 5005 nm is an odd multiple of the 5 nm grid, so the plate's middle
        // is off the grid and every unit's leg snaps left rather than
        // mirroring about x = 0.
        let off = |b: &str| Capacitor {
            a: "top".into(),
            b: b.into(),
            cell: cell.clone(),
            width: 5005,
            length: 5000,
            multiplier: 1,
        };
        let caps = BTreeMap::from([("C1".to_string(), off("b1")), ("C2".to_string(), off("b2"))]);
        let row = units("caps", "C1 | C2", "down", &[]);
        let Err(Error::Rows(words)) = drawn(&tech, &row, &caps, None, "caps") else {
            panic!("{pdk}: off-grid plate middle passed");
        };
        assert!(
            words.contains("its units' drawn width across the row is")
                && words.contains("isn't a multiple of two of")
                && words.contains("leg can't stand centred on the grid"),
            "{pdk}: {words}"
        );
        // Without an axis, the same unit size draws as before.
        let plain = units("caps", "C1 C2", "down", &[]);
        assert!(drawn(&tech, &plain, &caps, None, "caps").is_ok(), "{pdk}");
    }
}
