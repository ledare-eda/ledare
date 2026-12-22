// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A tap row's rail on a matched group's net, which native_test once called
//! by its private name, and a guard ring around a row of flared fingers.

use std::collections::BTreeMap;

use tech::LeastRows;

use super::*;
use crate::checking::Devices;
use crate::instances::Children;
use crate::native::fixtures::tech;
use crate::native::{StatedGap, place};
use crate::uncontacted;

#[test]
fn a_matched_net_s_rail_grows_only_as_far_as_its_first_vias_need() {
    // On gf180mcuD a tap's rail on a matched group's net holds as many rows
    // of a first via1's cuts at the figure as of another's: the least,
    // 0.38 um, grows to 0.50 um for one, a stated 0.9 um to 1.02 um for
    // two, and 1.1 um, which holds two already, stays; others stay as
    // stated, and sky130A, which holds no figure, never grows them.
    let gf = tech("gf180mcuD");
    for (stated, matched, drawn) in [
        (0, true, 500),
        (900, true, 1020),
        (1100, true, 1100),
        (0, false, 0),
        (900, false, 900),
    ] {
        assert_eq!(
            rail_width(&gf, stated, matched, 380),
            Ok(drawn),
            "{stated} {matched}"
        );
    }
    assert_eq!(rail_width(&tech("sky130A"), 0, true, 320), Ok(0));
}

/// A narrow `220 nm` flared NMOS row on `gf180mcuD` inside a guard ring near
/// the `20 um` tap-distance limit (`DF.13`/`DF.14`) uses its flared
/// `Row.active` height (`360 nm`, not the `220 nm` channel width) conservatively
/// for both guard-ring geometry and tap-distance checking.
#[test]
fn flared_row_in_guard_ring_near_tap_distance_limit_uses_flared_active_height() {
    use circuit_rust_proto::ledare::{Mosfet, Polarity};

    use crate::checking::Grounds;
    use crate::declarations::Transistors;

    let gf = tech("gf180mcuD");
    // 50 fingers (~43 um wide > 2 * 20 um) so the row's horizontal centre is
    // bounded vertically by the top/bottom ring bars rather than the side bars.
    let devices: Devices = [(
        "MN1".into(),
        Mosfet {
            d: "out".into(),
            g: "in".into(),
            s: "vss".into(),
            b: "vss".into(),
            cell: "nfet_03v3".into(),
            device_class: "core".into(),
            polarity: Polarity::NMOS.into(),
            finger_width_nm: 220,
            length_nm: 280,
            fingers: 50,
            multiplier: 1,
            ..Default::default()
        },
    )]
    .into_iter()
    .collect();
    let grounds: Grounds = ["vss".to_string()].into_iter().collect();
    let empty_res = BTreeMap::new();
    let empty_cap = BTreeMap::new();
    let empty_dio = BTreeMap::new();
    let empty_inst = BTreeMap::new();
    let empty_cells = BTreeMap::new();
    let empty_mods = BTreeMap::new();
    let empty_sub = BTreeMap::new();
    let empty_units = BTreeMap::new();
    let empty_set = BTreeSet::new();
    let empty_untaken = BTreeMap::new();
    let empty_uncontacted = uncontacted::Circuit::default();
    let given = Given {
        tech: &gf,
        least: LeastRows::default(),
        devices: &devices,
        resistors: &empty_res,
        capacitors: &empty_cap,
        diodes: &empty_dio,
        grounds: &grounds,
        matched: &empty_set,
        current: &[],
        single: &[],
        single_at: &[],
        untaken: &empty_untaken,
        uncontacted: &empty_uncontacted,
        rows: (0, 0),
        children: Children {
            instances: &empty_inst,
            cells: &empty_cells,
            differing: &empty_set,
            modules: &empty_mods,
            subcells: &empty_sub,
            child_interfaces: None,
        },
        fill_groups: &[],
        units: &empty_units,
        script: false,
    };
    let ring_tap = |name: &str| {
        Native::Cell(CellRow::Taps(Taps {
            name: name.into(),
            ring: "r".into(),
            around: String::new(),
            source: Some("ring.stk:1".into()),
            ..Taps::on("vss")
        }))
    };
    let nmos = Native::Cell(CellRow::Transistors(Transistors {
        name: "nmos".into(),
        left: vec!["MN1".into()],
        right: None,
        marks: Vec::new(),
        sd: Value::from("up"),
        dummies: Value::Int(0),
        butted: Value::Bool(false),
        source: Some("ring.stk:2".into()),
    }));

    // 1. Inside a guard ring just inside the 20 um tap-distance limit: places
    // cleanly, with flared active height 360 nm and tap-distance furthest point
    // within 20_000 nm.
    let ringed = [ring_tap("ring_top"), nmos.clone(), ring_tap("ring_bot")];
    let placed = place(
        &given,
        &ringed,
        &[StatedGap::Nm(18_000), StatedGap::Nm(18_000)],
        None,
        &[],
        &[],
        &[],
        &[],
    )
    .expect("flared 220 nm row inside guard ring near tap-distance limit places cleanly");
    let nmos_row = placed
        .rows
        .iter()
        .find(|r| r.name == "nmos")
        .expect("nmos row");
    assert_eq!(nmos_row.active.height(), 360);
    let td = nmos_row
        .tap_distance
        .as_ref()
        .expect("tap_distance recorded");
    assert_eq!(td.limit, 20_000);
    assert!(
        td.furthest.distance <= td.limit as f64,
        "expected tap distance <= 20_000 nm, got {}",
        td.furthest.distance
    );

    // 2. Single bottom tap whose gap puts `active.y0 + 220` within 20_000 nm
    // while the flared top `active.y0 + 360` exceeds 20_000 nm: verify the
    // measured tap distance uses the flared `active.y1` (`+360 nm`) conservatively
    // and refuses the over-limit placement.
    let single_tap = [
        nmos,
        Native::Cell(CellRow::Taps(Taps {
            name: "tie".into(),
            source: Some("ring.stk:3".into()),
            ..Taps::on("vss")
        })),
    ];
    let baseline = place(
        &given,
        &single_tap,
        &[StatedGap::Nm(1_000)],
        None,
        &[],
        &[],
        &[],
        &[],
    )
    .expect("baseline placement");
    let base_nmos = baseline.rows.iter().find(|r| r.name == "nmos").unwrap();
    let base_tie = baseline.rows.iter().find(|r| r.name == "tie").unwrap();
    let base_td = base_nmos.tap_distance.as_ref().unwrap();
    assert_eq!(base_nmos.active.height(), 360);
    assert_eq!(
        base_td.furthest.y, base_nmos.active.y1 as f64,
        "furthest tap-distance point must sit at flared active.y1"
    );
    // Shift gap so active.y1 - tie.active.y1 = 20_050 nm (> 20_000 nm), while
    // active.y0 + 220 - tie.active.y1 = 19_910 nm (< 20_000 nm).
    let base_span = base_nmos.active.y1 - base_tie.active.y1;
    let over_limit_gap = 1_000 + (20_050 - base_span);
    let err = place(
        &given,
        &single_tap,
        &[StatedGap::Nm(over_limit_gap)],
        None,
        &[],
        &[],
        &[],
        &[],
    )
    .unwrap_err();
    assert!(
        format!("{err:?}").contains("20 um") || format!("{err:?}").contains("tap"),
        "expected conservative tap-distance refusal from flared active.y1: {err:?}"
    );
}
