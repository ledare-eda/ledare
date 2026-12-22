// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `exclude_fill` groups past the PDK's area limit as placed, refused before
//! the lowering where no gap that it moves can shrink them.

use std::collections::BTreeSet;

use devices::passives::{Capacitor, Resistor};
use tech::{LeastRows, Tech};

use super::*;
use crate::checking::Devices;
use crate::declarations::{Capacitors, Instances, Resistors};
use crate::fixtures::varied;
use crate::instances::Children;
use crate::native::fixtures::tech;
use crate::native::{Failure, Placement, StatedGap, place};
use crate::{Error, uncontacted};

/// Helper building `n` identical single-cell modules `tile_0..tile_{n-1}` and
/// instances `T0..T{n-1}` drawing `shapes` for `fill_exclusion_limit` tests.
fn fill_limit_cells(
    pdk_name: &str,
    shapes: &[(&str, Rect)],
    count: usize,
) -> (
    BTreeMap<String, circuit_rust_proto::ledare::Instance>,
    BTreeMap<String, cell_rust_proto::ledare::Library>,
    BTreeMap<String, circuit_rust_proto::ledare::Module>,
) {
    use buffa::MessageField;
    use cell_rust_proto::ledare as cell;
    use circuit_rust_proto::ledare as circuit;
    let mut instances = BTreeMap::new();
    let mut libraries = BTreeMap::new();
    let mut modules = BTreeMap::new();
    for k in 0..count {
        let inst = format!("T{k}");
        let modu = format!("tile_{k}");
        let cell_shapes = shapes
            .iter()
            .map(|(layer, r)| cell::Shape {
                layer: layer.to_string(),
                rect: MessageField::some(cell::Rect {
                    x0: r.x0,
                    y0: r.y0,
                    x1: r.x1,
                    y1: r.y1,
                    ..Default::default()
                }),
                ..Default::default()
            })
            .collect();
        libraries.insert(
            modu.clone(),
            cell::Library {
                pdk: pdk_name.into(),
                top: modu.clone(),
                cells: vec![cell::Cell {
                    name: modu.clone(),
                    body: Some(cell::cell::Body::Geometry(Box::new(cell::Geometry {
                        shapes: cell_shapes,
                        ..Default::default()
                    }))),
                    ..Default::default()
                }],
                ..Default::default()
            },
        );
        modules.insert(
            modu.clone(),
            circuit::Module {
                name: modu.clone(),
                ..Default::default()
            },
        );
        instances.insert(
            inst.clone(),
            circuit::Instance {
                name: inst,
                module: modu,
                ..Default::default()
            },
        );
    }
    (instances, libraries, modules)
}

#[test]
fn oversized_exclude_fill_of_cells_in_one_row_is_refused_early() {
    // Two 100 x 100 um tiles (10,000 um^2 each, individually under GF180MCU's
    // DE.3 15,000 um^2 limit) grouped by one `exclude_fill` on a row of cells:
    // waiving DE.4 pulls them together and their merged NDMY exceeds 15,000
    // um^2, so `place` refuses immediately citing the `exclude_fill` source.
    let area = Rect::new(0, 0, 100_000, 100_000);
    let m3 = Rect::new(0, 0, 100_000, 100_000);
    let shapes: &[(&str, Rect)] = &[("ndmy", area), ("pmndmy", area), ("m3", m3)];
    let (instances, libraries, modules) = fill_limit_cells("gf180mcuD", shapes, 2);
    let row = Native::Instances(Instances {
        left: vec!["T0".into(), "T1".into()],
        right: None,
        name: Value::from("r1"),
        mirrored: Vec::new(),
        turned: Vec::new(),
        source: None,
    });
    let groups = [FillGroup {
        instances: vec!["T0".into(), "T1".into()],
        rows: Vec::new(),
        source: Some("cdac.stk.star:500".into()),
    }];
    let empty_devices = Devices::default();
    let empty_grounds = BTreeSet::new();
    let empty_res = BTreeMap::new();
    let empty_cap = BTreeMap::new();
    let empty_dio = BTreeMap::new();
    let empty_set = BTreeSet::new();
    let empty_untaken = BTreeMap::new();
    let empty_uncontacted = uncontacted::Circuit::default();
    let empty_sub = BTreeMap::new();
    let empty_units = BTreeMap::new();
    let place_case = |tech: &Tech,
                      instances: &BTreeMap<String, circuit_rust_proto::ledare::Instance>,
                      libraries: &BTreeMap<String, cell_rust_proto::ledare::Library>,
                      modules: &BTreeMap<String, circuit_rust_proto::ledare::Module>,
                      fill_groups: &[FillGroup]| {
        let given = Given {
            tech,
            least: LeastRows::default(),
            devices: &empty_devices,
            grounds: &empty_grounds,
            resistors: &empty_res,
            capacitors: &empty_cap,
            diodes: &empty_dio,
            children: Children {
                instances,
                cells: libraries,
                differing: &empty_set,
                modules,
                subcells: &empty_sub,
                child_interfaces: None,
            },
            matched: &empty_set,
            current: &[],
            single: &[],
            single_at: &[],
            untaken: &empty_untaken,
            uncontacted: &empty_uncontacted,
            script: false,
            rows: (0xde3, 1),
            fill_groups,
            units: &empty_units,
        };
        place(
            &given,
            std::slice::from_ref(&row),
            &[],
            None,
            &[],
            &[],
            &[],
            &[],
        )
    };

    let gf = tech("gf180mcuD");
    let err = place_case(&gf, &instances, &libraries, &modules, &groups).unwrap_err();
    let Failure::Error(Error::Rows(words)) = err else {
        panic!("expected Rows refusal, got {err:?}");
    };
    assert!(
        words.starts_with(r#"cdac.stk.star:500: exclude_fill(r1) (cells T0, T1): ndmy at "#),
        "{words}"
    );
    assert!(
        words.contains("past the 15000 um^2 that DE.3 allows")
            && words.contains("leave the row ungrouped or split its cells across separate rows"),
        "{words}"
    );

    // Exact boundary: raise the limit to the exact bridged area -> passes;
    // 1 nm^2 lower -> refuses.
    let generous = varied("gf180mcuD", |pdk| {
        pdk.layout
            .get_or_insert_default()
            .fill_exclusion_limit
            .get_or_insert_default()
            .area_nm2 = 100_000_000_000;
    });
    let placed = place_case(&generous, &instances, &libraries, &modules, &groups)
        .expect("generous limit passes");
    let span = placed.rows[0].envelope;
    let exact_area = i64::try_from((span.x1 - span.x0) as i128 * (span.y1 - span.y0) as i128)
        .expect("area fits i64");
    let exact = varied("gf180mcuD", |pdk| {
        pdk.layout
            .get_or_insert_default()
            .fill_exclusion_limit
            .get_or_insert_default()
            .area_nm2 = exact_area;
    });
    place_case(&exact, &instances, &libraries, &modules, &groups).expect("exact limit passes");
    let one_under = varied("gf180mcuD", |pdk| {
        pdk.layout
            .get_or_insert_default()
            .fill_exclusion_limit
            .get_or_insert_default()
            .area_nm2 = exact_area - 1;
    });
    assert!(place_case(&one_under, &instances, &libraries, &modules, &groups).is_err());

    // Without `exclude_fill`, DE.4 keeps the two 10,000 um^2 tiles 20 um apart,
    // so they don't merge and placement passes.
    place_case(&gf, &instances, &libraries, &modules, &[]).expect("ungrouped tiles pass");

    // When another layer keeps the two grouped tiles' stated areas >= 20 um
    // apart, `bridges` draws no bridge, so `place` does not refuse.
    let wide_m3 = Rect::new(0, 0, 125_000, 100_000);
    let apart_shapes: &[(&str, Rect)] = &[("ndmy", area), ("pmndmy", area), ("m3", wide_m3)];
    let (apart_inst, apart_libs, apart_mods) = fill_limit_cells("gf180mcuD", apart_shapes, 2);
    place_case(&gf, &apart_inst, &apart_libs, &apart_mods, &groups)
        .expect("unbridged tiles >= 20 um apart pass");

    // On sky130A (no `fill_exclusion_limit`), oversized groups pass.
    let sky = tech("sky130A");
    let sky_stated = sky.pdk().layout.stated_fill_exclusions[0].as_str();
    let sky_shapes: &[(&str, Rect)] = &[(sky_stated, area), ("m3", m3)];
    let (sky_inst, sky_libs, sky_mods) = fill_limit_cells("sky130A", sky_shapes, 2);
    place_case(&sky, &sky_inst, &sky_libs, &sky_mods, &groups)
        .expect("sky130A has no fill_exclusion_limit");
}

#[test]
fn oversized_exclude_fill_across_two_cell_rows_checks_pinned_and_defers_free() {
    let area = Rect::new(0, 0, 100_000, 100_000);
    let shapes: &[(&str, Rect)] = &[("ndmy", area), ("pmndmy", area), ("m3", area)];
    let (instances, libraries, modules) = fill_limit_cells("gf180mcuD", shapes, 2);
    let rows = [
        Native::Instances(Instances {
            left: vec!["T0".into()],
            right: None,
            name: Value::from("r0"),
            mirrored: Vec::new(),
            turned: Vec::new(),
            source: None,
        }),
        Native::Instances(Instances {
            left: vec!["T1".into()],
            right: None,
            name: Value::from("r1"),
            mirrored: Vec::new(),
            turned: Vec::new(),
            source: None,
        }),
    ];
    let groups = [FillGroup {
        instances: vec!["T0".into(), "T1".into()],
        rows: Vec::new(),
        source: Some("tiled.stk.star:40".into()),
    }];
    let gf = tech("gf180mcuD");
    let empty_devices = Devices::default();
    let empty_grounds = BTreeSet::new();
    let empty_res = BTreeMap::new();
    let empty_cap = BTreeMap::new();
    let empty_dio = BTreeMap::new();
    let empty_set = BTreeSet::new();
    let empty_untaken = BTreeMap::new();
    let empty_uncontacted = uncontacted::Circuit::default();
    let empty_sub = BTreeMap::new();
    let empty_units = BTreeMap::new();
    let given = Given {
        tech: &gf,
        least: LeastRows::default(),
        devices: &empty_devices,
        grounds: &empty_grounds,
        resistors: &empty_res,
        capacitors: &empty_cap,
        diodes: &empty_dio,
        children: Children {
            instances: &instances,
            cells: &libraries,
            differing: &empty_set,
            modules: &modules,
            subcells: &empty_sub,
            child_interfaces: None,
        },
        matched: &empty_set,
        current: &[],
        single: &[],
        single_at: &[],
        untaken: &empty_untaken,
        uncontacted: &empty_uncontacted,
        script: false,
        rows: (0xde3, 2),
        fill_groups: &groups,
        units: &empty_units,
    };

    // Pinned 10 um gap (< 20 um): cross-row bridge is guaranteed -> refused early.
    let err = place(
        &given,
        &rows,
        &[StatedGap::Nm(10_000)],
        None,
        &[],
        &[],
        &[],
        &[],
    )
    .unwrap_err();
    let Failure::Error(Error::Rows(words)) = err else {
        panic!("expected Rows refusal, got {err:?}");
    };
    assert!(
        words.starts_with(r#"tiled.stk.star:40: exclude_fill(r0, r1) (cells T0, T1): ndmy at "#)
            && words.contains("DE.3")
            && words.contains(
                "split the exclusion across smaller groups of rows or leave rows ungrouped"
            ),
        "{words}"
    );

    // Pinned 24 um gap (>= 20 um): no bridge formed -> passes.
    place(
        &given,
        &rows,
        &[StatedGap::Nm(24_000)],
        None,
        &[],
        &[],
        &[],
        &[],
    )
    .expect("pinned 24 um gap forms no bridge");

    // Free gap (`AtLeast(0)`): lowering might widen past 20 um -> deferred to `finish`.
    place(
        &given,
        &rows,
        &[StatedGap::AtLeast(0)],
        None,
        &[],
        &[],
        &[],
        &[],
    )
    .expect("free gap deferred to finish");

    // Multi-row statement where a single row alone exceeds DE.3: refuses naming
    // the offending row and using the single-row remedy rather than advising to
    // split the statement across rows (which would leave that row oversized).
    let (three_inst, three_libs, three_mods) = fill_limit_cells("gf180mcuD", shapes, 3);
    let uneven_rows = [
        Native::Instances(Instances {
            left: vec!["T0".into()],
            right: None,
            name: Value::from("r0"),
            mirrored: Vec::new(),
            turned: Vec::new(),
            source: None,
        }),
        Native::Instances(Instances {
            left: vec!["T1".into(), "T2".into()],
            right: None,
            name: Value::from("r1"),
            mirrored: Vec::new(),
            turned: Vec::new(),
            source: None,
        }),
    ];
    let uneven_groups = [FillGroup {
        instances: vec!["T0".into(), "T1".into(), "T2".into()],
        rows: Vec::new(),
        source: Some("tiled.stk.star:45".into()),
    }];
    let uneven_given = Given {
        children: Children {
            instances: &three_inst,
            cells: &three_libs,
            differing: &empty_set,
            modules: &three_mods,
            subcells: &empty_sub,
            child_interfaces: None,
        },
        fill_groups: &uneven_groups,
        ..given
    };
    let err = place(
        &uneven_given,
        &uneven_rows,
        &[StatedGap::AtLeast(0)],
        None,
        &[],
        &[],
        &[],
        &[],
    )
    .unwrap_err();
    let Failure::Error(Error::Rows(words)) = err else {
        panic!("expected Rows refusal for single oversized row in multi-row group, got {err:?}");
    };
    assert!(
        words.starts_with(
            r#"tiled.stk.star:45: exclude_fill(r0, r1) (row r1: cells T1, T2): ndmy at "#
        ) && words.contains("DE.3")
            && words.contains("leave the row ungrouped or split its cells across separate rows"),
        "{words}"
    );
}

#[test]
fn oversized_exclude_fill_of_passive_rows_is_refused_early_and_skipped_on_replay() {
    use crate::declarations::{CapacitorUnits, unit_places};
    let gf = tech("gf180mcuD");
    let cell = gf.pdk().layout.capacitors[0].cell.clone();
    let mut capacitors = BTreeMap::new();
    capacitors.insert(
        "C1".to_string(),
        Capacitor {
            a: "top".into(),
            b: "bot".into(),
            cell,
            width: 10_000,
            length: 10_000,
            multiplier: 2,
        },
    );
    let (places, right) = unit_places("C1").expect("unit places");
    let rows = [
        Native::CapacitorUnits(CapacitorUnits {
            places: places.clone(),
            right: right.clone(),
            name: Value::from("r0"),
            legs: Value::from("down"),
            turned: Vec::new(),
            source: None,
        }),
        Native::CapacitorUnits(CapacitorUnits {
            places,
            right,
            name: Value::from("r1"),
            legs: Value::from("down"),
            turned: Vec::new(),
            source: None,
        }),
    ];
    let groups = [FillGroup {
        instances: Vec::new(),
        rows: vec!["r0".into(), "r1".into()],
        source: Some("array.stk.star:12".into()),
    }];
    let empty_devices = Devices::default();
    let empty_grounds = BTreeSet::new();
    let empty_res = BTreeMap::new();
    let empty_dio = BTreeMap::new();
    let empty_inst = BTreeMap::new();
    let empty_cells = BTreeMap::new();
    let empty_mods = BTreeMap::new();
    let empty_sub = BTreeMap::new();
    let empty_set = BTreeSet::new();
    let empty_untaken = BTreeMap::new();
    let empty_uncontacted = uncontacted::Circuit::default();
    let empty_units = BTreeMap::new();
    let place_case = |tech: &Tech,
                      fill_groups: &[FillGroup],
                      gaps: &[StatedGap],
                      stated: Option<&[StatedGap]>| {
        let given = Given {
            tech,
            least: LeastRows::default(),
            devices: &empty_devices,
            grounds: &empty_grounds,
            resistors: &empty_res,
            capacitors: &capacitors,
            diodes: &empty_dio,
            children: Children {
                instances: &empty_inst,
                cells: &empty_cells,
                differing: &empty_set,
                modules: &empty_mods,
                subcells: &empty_sub,
                child_interfaces: None,
            },
            matched: &empty_set,
            current: &[],
            single: &[],
            single_at: &[],
            untaken: &empty_untaken,
            uncontacted: &empty_uncontacted,
            script: false,
            rows: (0xde3, 3),
            fill_groups,
            units: &empty_units,
        };
        place(&given, &rows, gaps, stated, &[], &[], &[], &[])
    };

    // Measure the exact combined bounding box area under GF180MCU's normal limit.
    let baseline =
        place_case(&gf, &groups, &[StatedGap::AtLeast(0)], None).expect("baseline passes");
    let bound = Rect::bounding(
        baseline
            .owners
            .entries
            .iter()
            .filter(|(_, owner)| owner == "r0" || owner == "r1")
            .map(|(s, _)| s.rect),
    )
    .expect("passive rows have shapes");
    let box_area =
        i64::try_from((bound.x1 - bound.x0) as i128 * (bound.y1 - bound.y0) as i128).unwrap();

    // Exact limit passes; 1 nm^2 lower refuses at initial placement citing source.
    let exact = varied("gf180mcuD", |pdk| {
        pdk.layout
            .get_or_insert_default()
            .fill_exclusion_limit
            .get_or_insert_default()
            .area_nm2 = box_area;
    });
    place_case(&exact, &groups, &[StatedGap::AtLeast(0)], None).expect("exact limit passes");

    let tight = varied("gf180mcuD", |pdk| {
        pdk.layout
            .get_or_insert_default()
            .fill_exclusion_limit
            .get_or_insert_default()
            .area_nm2 = box_area - 1;
    });
    let err = place_case(&tight, &groups, &[StatedGap::AtLeast(0)], None).unwrap_err();
    let Failure::Error(Error::Rows(words)) = err else {
        panic!("expected Rows refusal, got {err:?}");
    };
    assert!(
        words.starts_with(r#"array.stk.star:12: exclude_fill(r0, r1): ndmy at "#)
            && words.contains("DE.3")
            && words.contains(
                "split the exclusion across smaller groups of rows or leave rows ungrouped"
            ),
        "{words}"
    );

    // A single oversized passive row reports the single-row remedy.
    let single_row = [FillGroup {
        instances: Vec::new(),
        rows: vec!["r0".into()],
        source: Some("array.stk.star:15".into()),
    }];
    let row0_bound = Rect::bounding(
        baseline
            .owners
            .entries
            .iter()
            .filter(|(_, owner)| owner == "r0")
            .map(|(s, _)| s.rect),
    )
    .expect("r0 has shapes");
    let row0_area = i64::try_from(
        (row0_bound.x1 - row0_bound.x0) as i128 * (row0_bound.y1 - row0_bound.y0) as i128,
    )
    .unwrap();
    let tight_single = varied("gf180mcuD", |pdk| {
        pdk.layout
            .get_or_insert_default()
            .fill_exclusion_limit
            .get_or_insert_default()
            .area_nm2 = row0_area - 1;
    });
    let err = place_case(&tight_single, &single_row, &[StatedGap::AtLeast(0)], None).unwrap_err();
    let Failure::Error(Error::Rows(words)) = err else {
        panic!("expected Rows refusal, got {err:?}");
    };
    assert!(
        words.starts_with(r#"array.stk.star:15: exclude_fill(r0): ndmy at "#)
            && words.contains("DE.3")
            && words.contains("leave the row ungrouped or split it into smaller rows"),
        "{words}"
    );

    // Splitting into two separate statements passes when each row is under `box_area - 1`.
    let split = [
        FillGroup {
            instances: Vec::new(),
            rows: vec!["r0".into()],
            source: Some("array.stk.star:12".into()),
        },
        FillGroup {
            instances: Vec::new(),
            rows: vec!["r1".into()],
            source: Some("array.stk.star:13".into()),
        },
    ];
    place_case(&tight, &split, &[StatedGap::AtLeast(0)], None).expect("split groups pass");

    // Replay (`stated = Some(...)`) skips the early check so `finish` handles
    // gaps widened by lowering.
    place_case(
        &exact,
        &groups,
        &[StatedGap::Nm(50_000)],
        Some(&[StatedGap::AtLeast(0)]),
    )
    .expect("replay defers widened-gap DE.3 check to finish");
}

#[test]
fn passive_exclude_fill_defers_across_tradable_beyond_gap_and_refuses_when_pinned() {
    // Regression for gap trading under `Rows.beyond`: an ungrouped capacitor
    // (`c_bot`) below two thin resistor rows (`res1`, `res2`) and an upper
    // capacitor (`c_top`).
    // - With free gaps and `exclude_fill(c_top, res1)`, bottom-up stacking
    //   folds DE.4's 20 um space between `c_bot` and `c_top` into the top gap,
    //   inflating `{c_top, res1}`'s initial bounding box. Because lowering may
    //   trade that slack downward, `place` must defer rather than falsely refuse.
    // - With `res1`–`res2` pinned at 2 um and outer gaps free, the `beyond`
    //   bound between `c_top` and `c_bot` stays active across all three gaps
    //   (including the pinned middle gap), so `exclude_fill(res1, res2)`
    //   exercises the pinned exception under an active bound and refuses early.
    let gf = tech("gf180mcuD");
    let cap_cell = gf.pdk().layout.capacitors[0].cell.clone();
    let res_rules = &gf.pdk().layout.resistors[0];
    let res_class = gf
        .pdk()
        .resistor_classes
        .iter()
        .find(|c| c.cell == res_rules.cell)
        .expect("resistor class");
    let res_width = if res_class.fixed_width_nm != 0 {
        res_class.fixed_width_nm
    } else {
        res_class.min_width_nm
    };
    let mut resistors = BTreeMap::new();
    for name in ["R1", "R2"] {
        resistors.insert(
            name.to_string(),
            Resistor {
                a: "a".into(),
                b: "b".into(),
                body: "vss".into(),
                cell: res_rules.cell.clone(),
                width: res_width,
                length: res_class.min_length_nm.max(2_000),
                multiplier: 1,
            },
        );
    }
    let mut capacitors = BTreeMap::new();
    for name in ["C1", "C2"] {
        capacitors.insert(
            name.to_string(),
            Capacitor {
                a: "top".into(),
                b: "bot".into(),
                cell: cap_cell.clone(),
                width: 10_000,
                length: 10_000,
                multiplier: 1,
            },
        );
    }
    let rows = [
        Native::Capacitors(Capacitors {
            names: vec!["C1".into()],
            name: Value::from("c_top"),
            contacts: Value::from("left"),
            turned: Vec::new(),
            source: None,
        }),
        Native::Resistors(Resistors {
            left: vec!["R1".into()],
            right: None,
            name: Value::from("res1"),
            tap: Value::None,
            flipped: Value::Tuple(Vec::new()),
            flipped_names: Vec::new(),
            turned: vec![("R1".into(), 90)],
            source: None,
        }),
        Native::Resistors(Resistors {
            left: vec!["R2".into()],
            right: None,
            name: Value::from("res2"),
            tap: Value::None,
            flipped: Value::Tuple(Vec::new()),
            flipped_names: Vec::new(),
            turned: vec![("R2".into(), 90)],
            source: None,
        }),
        Native::Capacitors(Capacitors {
            names: vec!["C2".into()],
            name: Value::from("c_bot"),
            contacts: Value::from("left"),
            turned: Vec::new(),
            source: None,
        }),
    ];
    let empty_devices = Devices::default();
    let empty_grounds = BTreeSet::new();
    let empty_dio = BTreeMap::new();
    let empty_inst = BTreeMap::new();
    let empty_cells = BTreeMap::new();
    let empty_mods = BTreeMap::new();
    let empty_sub = BTreeMap::new();
    let empty_set = BTreeSet::new();
    let empty_untaken = BTreeMap::new();
    let empty_uncontacted = uncontacted::Circuit::default();
    let empty_units = BTreeMap::new();
    let place_case = |tech: &Tech, fill_groups: &[FillGroup], gaps: &[StatedGap]| {
        let given = Given {
            tech,
            least: LeastRows::default(),
            devices: &empty_devices,
            grounds: &empty_grounds,
            resistors: &resistors,
            capacitors: &capacitors,
            diodes: &empty_dio,
            children: Children {
                instances: &empty_inst,
                cells: &empty_cells,
                differing: &empty_set,
                modules: &empty_mods,
                subcells: &empty_sub,
                child_interfaces: None,
            },
            matched: &empty_set,
            current: &[],
            single: &[],
            single_at: &[],
            untaken: &empty_untaken,
            uncontacted: &empty_uncontacted,
            script: false,
            rows: (0xde3, 4),
            fill_groups,
            units: &empty_units,
        };
        place(&given, &rows, gaps, None, &[], &[], &[], &[])
    };
    let box_area = |placed: &Placement, names: &[&str]| {
        let b = Rect::bounding(
            placed
                .owners
                .entries
                .iter()
                .filter(|(_, owner)| names.contains(&owner.as_str()))
                .map(|(s, _)| s.rect),
        )
        .expect("named rows have shapes");
        i64::try_from((b.x1 - b.x0) as i128 * (b.y1 - b.y0) as i128).unwrap()
    };

    // Free gaps covered by `beyond`: lowering may shrink the gap between
    // `c_top` and `res1`, so `place` must defer rather than falsely refuse.
    let free_groups = [FillGroup {
        instances: Vec::new(),
        rows: vec!["c_top".into(), "res1".into()],
        source: Some("trade.stk.star:20".into()),
    }];
    let free_gaps = [
        StatedGap::AtLeast(0),
        StatedGap::AtLeast(0),
        StatedGap::AtLeast(0),
    ];
    let baseline = place_case(&gf, &free_groups, &free_gaps).expect("baseline passes");
    assert!(
        baseline
            .beyond
            .iter()
            .any(|b| b.upper == "c_top" && b.lower == "c_bot"),
        "expected a beyond bound between c_top and c_bot, got {:?}",
        baseline.beyond
    );
    let initial_box_area = box_area(&baseline, &["c_top", "res1"]);
    let free_single_max = box_area(&baseline, &["c_top"]).max(box_area(&baseline, &["res1"]));
    assert!(
        initial_box_area > free_single_max,
        "expected combined box ({initial_box_area}) > single row ({free_single_max})"
    );
    let limit_free = varied("gf180mcuD", |pdk| {
        pdk.layout
            .get_or_insert_default()
            .fill_exclusion_limit
            .get_or_insert_default()
            .area_nm2 = initial_box_area - 1;
    });
    place_case(&limit_free, &free_groups, &free_gaps)
        .expect("tradable beyond gap deferred to finish");

    // Pinned middle gap (`res1`–`res2`) inside an active `beyond` bound:
    // `beyond` stays active across all three gaps, yet the pinned gap cannot
    // shrink, so `exclude_fill(res1, res2)` is a sound lower bound and
    // refuses early.
    let pinned_groups = [FillGroup {
        instances: Vec::new(),
        rows: vec!["res1".into(), "res2".into()],
        source: Some("trade.stk.star:25".into()),
    }];
    let pinned_gaps = [
        StatedGap::AtLeast(0),
        StatedGap::Nm(2_000),
        StatedGap::AtLeast(0),
    ];
    let pinned_baseline =
        place_case(&gf, &pinned_groups, &pinned_gaps).expect("pinned baseline passes");
    // Passive contacts carry device and base terminal (stripping `.k` on
    // capacitor_units), while body rails leave both empty.
    let res1 = pinned_baseline
        .rows
        .iter()
        .find(|r| r.name == "res1")
        .expect("res1");
    assert_eq!(
        res1.contacts
            .iter()
            .map(|c| (c.device.as_str(), c.terminal.as_str()))
            .collect::<Vec<_>>(),
        [("R1", "a"), ("R1", "b")]
    );
    let rail = res1.rail.as_ref().expect("res1 rail");
    assert_eq!((rail.device.as_str(), rail.terminal.as_str()), ("", ""));
    let c_top = pinned_baseline
        .rows
        .iter()
        .find(|r| r.name == "c_top")
        .expect("c_top");
    assert!(
        c_top
            .contacts
            .iter()
            .all(|c| c.device == "C1" && (c.terminal == "a" || c.terminal == "b")),
        "expected base terminal names on capacitor_units, got {:?}",
        c_top
            .contacts
            .iter()
            .map(|c| (&c.name, &c.device, &c.terminal))
            .collect::<Vec<_>>()
    );
    assert!(
        pinned_baseline
            .beyond
            .iter()
            .any(|b| b.upper == "c_top" && b.lower == "c_bot"),
        "expected beyond bound to stay active across pinned middle gap, got {:?}",
        pinned_baseline.beyond
    );
    let pinned_box_area = box_area(&pinned_baseline, &["res1", "res2"]);
    let pinned_single_max =
        box_area(&pinned_baseline, &["res1"]).max(box_area(&pinned_baseline, &["res2"]));
    assert!(
        pinned_box_area > pinned_single_max,
        "expected pinned combined box ({pinned_box_area}) > single row ({pinned_single_max})"
    );
    let limit_pinned = varied("gf180mcuD", |pdk| {
        pdk.layout
            .get_or_insert_default()
            .fill_exclusion_limit
            .get_or_insert_default()
            .area_nm2 = pinned_box_area - 1;
    });
    let err = place_case(&limit_pinned, &pinned_groups, &pinned_gaps).unwrap_err();
    let Failure::Error(Error::Rows(words)) = err else {
        panic!("expected Rows refusal when middle gap is pinned under active beyond, got {err:?}");
    };
    assert!(
        words.starts_with(r#"trade.stk.star:25: exclude_fill(res1, res2): ndmy at "#)
            && words.contains("DE.3"),
        "{words}"
    );
}
