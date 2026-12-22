// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Placement of `tap = "up"` resistor rows, `check_mirrored` with `tap = "up"`,
//! and `check_images` on pairs of resistor rows (`DeclaredFrame.images`); and
//! `check_transistor_images` on pairs of rows of transistors.

use std::sync::atomic::{AtomicU64, Ordering};

use devices::passives::{Capacitor, Resistor};
use tech::{LeastRows, Tech};

use super::*;
use crate::checking::Devices;
use crate::declarations::{Capacitors, Resistors, Taps};
use crate::fixtures::{descriptor, inverter};
use crate::instances::Children;
use crate::native::fixtures::tech;
use crate::native::{Placement, place};
use crate::text::Value;
use crate::uncontacted;

static PLACED: AtomicU64 = AtomicU64::new(0);

fn resistor(tech: &Tech, a: &str, b: &str, length: i64, multiplier: i64) -> Resistor {
    let rules = &tech.pdk().layout.resistors[0];
    let class = tech
        .pdk()
        .resistor_classes
        .iter()
        .find(|c| c.cell == rules.cell)
        .expect("resistor class");
    let width = if class.fixed_width_nm != 0 {
        class.fixed_width_nm
    } else {
        class.min_width_nm
    };
    Resistor {
        a: a.to_string(),
        b: b.to_string(),
        body: "vss".to_string(),
        cell: rules.cell.clone(),
        width,
        length: length.max(class.min_length_nm),
        multiplier,
    }
}

fn row(
    name: &str,
    left: &[&str],
    right: Option<&[&str]>,
    tap: &str,
    flipped: &[&str],
    turned: &[(&str, i64)],
    source: &str,
) -> Native {
    Native::Resistors(Resistors {
        left: left.iter().map(|s| s.to_string()).collect(),
        right: right.map(|r| r.iter().map(|s| s.to_string()).collect()),
        name: Value::from(name),
        tap: Value::from(tap),
        flipped: Value::Tuple(flipped.iter().map(|s| Value::from(*s)).collect()),
        flipped_names: flipped.iter().map(|s| s.to_string()).collect(),
        turned: turned.iter().map(|(n, a)| (n.to_string(), *a)).collect(),
        source: Some(source.to_string()),
    })
}

fn place_with(
    pdk: &str,
    resistors: &BTreeMap<String, Resistor>,
    capacitors: &BTreeMap<String, Capacitor>,
    rows: &[Native],
    images: &[RowImage],
) -> Placing<Placement> {
    let tech = tech(pdk);
    let devices = inverter(&descriptor(pdk), 1);
    let given = Given {
        tech: &tech,
        least: LeastRows::default(),
        devices: &devices,
        grounds: &["vss".to_string()].into(),
        resistors,
        capacitors,
        diodes: &BTreeMap::new(),
        children: Children {
            instances: &BTreeMap::new(),
            cells: &BTreeMap::new(),
            differing: &BTreeSet::new(),
            modules: &BTreeMap::new(),
            subcells: &BTreeMap::new(),
            child_interfaces: None,
        },
        matched: &BTreeSet::new(),
        current: &[],
        single: &[],
        single_at: &[],
        untaken: &BTreeMap::new(),
        uncontacted: &crate::uncontacted::Circuit::default(),
        script: false,
        rows: (0x5e57, PLACED.fetch_add(1, Ordering::Relaxed)),
        fill_groups: &[],
        units: &BTreeMap::new(),
    };
    place(&given, rows, &[], None, &[], &[], &[], images)
}

#[test]
fn tap_up_places_tap_above_and_mirrors_halves_on_both_pdks() {
    for pdk in ["sky130A", "gf180mcuD"] {
        let t = tech(pdk);
        let resistors = BTreeMap::from([
            ("R1".to_string(), resistor(&t, "vdd", "outp", 4000, 1)),
            ("R2".to_string(), resistor(&t, "vdd", "outn", 4000, 1)),
        ]);
        let rows = [row(
            "loads",
            &["R1"],
            Some(&["R2"]),
            "up",
            &[],
            &[],
            "r.stk:1",
        )];
        let placed = place_with(pdk, &resistors, &BTreeMap::new(), &rows, &[])
            .expect("tap='up' mirrored resistor row places");
        let rail = placed.rows[0].rail.as_ref().expect("tap rail").shape.rect;
        let body = &t.pdk().layout.resistors[0].body;
        let bodies: Vec<Rect> = placed
            .shapes
            .iter()
            .filter(|s| s.layer == *body)
            .map(|s| s.rect)
            .collect();
        assert_eq!(bodies.len(), 2, "{pdk}");
        for rect in &bodies {
            assert!(
                rect.y1 < rail.y0,
                "{pdk}: body {rect:?} below rail {rail:?}"
            );
        }
    }
}

#[test]
fn check_images_accepts_opposite_taps_and_refuses_mismatches() {
    for pdk in ["sky130A", "gf180mcuD"] {
        let t = tech(pdk);
        let resistors = BTreeMap::from([
            ("R1".to_string(), resistor(&t, "vdd", "outp", 4000, 1)),
            ("R2".to_string(), resistor(&t, "vdd", "outn", 4000, 1)),
            ("R3".to_string(), resistor(&t, "vdd", "outp", 4000, 1)),
            ("R4".to_string(), resistor(&t, "vdd", "outn", 4000, 1)),
            ("Rlong".to_string(), resistor(&t, "vdd", "outn", 8000, 1)),
            ("Rtwo".to_string(), resistor(&t, "vdd", "outn", 4000, 2)),
        ]);
        let cap_rules = &t.pdk().layout.capacitors[0];
        let capacitors = BTreeMap::from([(
            "C1".to_string(),
            Capacitor {
                a: "outp".to_string(),
                b: "vss".to_string(),
                cell: cap_rules.cell.clone(),
                width: 5000,
                length: 5000,
                multiplier: 1,
            },
        )]);

        // Upright mirror_y with opposite taps passes.
        let upright = [
            row("top", &["R1", "R3"], None, "down", &[], &[], "r.stk:1"),
            row(
                "bot",
                &["R2", "R4"],
                None,
                "up",
                &["R2", "R4"],
                &[],
                "r.stk:2",
            ),
        ];
        place_with(
            pdk,
            &resistors,
            &capacitors,
            &upright,
            &[RowImage {
                a: 0,
                b: 1,
                across: false,
            }],
        )
        .expect("upright mirror_y passes");

        // Quarter-turned 90/90 under mirror_y passes.
        let q_my = [
            row("top", &["R1"], None, "down", &[], &[("R1", 90)], "r.stk:1"),
            row("bot", &["R2"], None, "up", &[], &[("R2", 90)], "r.stk:2"),
        ];
        place_with(
            pdk,
            &resistors,
            &capacitors,
            &q_my,
            &[RowImage {
                a: 0,
                b: 1,
                across: false,
            }],
        )
        .expect("quarter-turned mirror_y passes");

        // Quarter-turned 90/270 under half_turn passes (even width).
        let q_ht = [
            row("top", &["R1"], None, "down", &[], &[("R1", 90)], "r.stk:1"),
            row("bot", &["R2"], None, "up", &[], &[("R2", 270)], "r.stk:2"),
        ];
        place_with(
            pdk,
            &resistors,
            &capacitors,
            &q_ht,
            &[RowImage {
                a: 0,
                b: 1,
                across: true,
            }],
        )
        .expect("quarter-turned half_turn passes");

        // Refusal: self-image.
        let self_err = place_with(
            pdk,
            &resistors,
            &capacitors,
            &[row("top", &["R1"], None, "down", &[], &[], "r.stk:1")],
            &[RowImage {
                a: 0,
                b: 0,
                across: false,
            }],
        )
        .unwrap_err();
        assert!(
            format!("{self_err:?}").contains("can't be its own top-to-bottom image"),
            "{pdk}: {self_err:?}"
        );

        // Refusal: same tap side.
        let same_tap = [
            row("top", &["R1"], None, "down", &[], &[], "r.stk:1"),
            row("bot", &["R2"], None, "down", &["R2"], &[], "r.stk:2"),
        ];
        let tap_err = place_with(
            pdk,
            &resistors,
            &capacitors,
            &same_tap,
            &[RowImage {
                a: 0,
                b: 1,
                across: false,
            }],
        )
        .unwrap_err();
        assert!(
            format!("{tap_err:?}").contains(
                r#"their taps both stand down: write `tap = \"up\"` on bot (taps inward) or on top (taps outward)"#
            ),
            "{pdk}: {tap_err:?}"
        );

        // Refusal: mismatched length.
        let diff_len = [
            row("top", &["R1"], None, "down", &[], &[], "r.stk:1"),
            row("bot", &["Rlong"], None, "up", &["Rlong"], &[], "r.stk:2"),
        ];
        let len_err = place_with(
            pdk,
            &resistors,
            &capacitors,
            &diff_len,
            &[RowImage {
                a: 0,
                b: 1,
                across: false,
            }],
        )
        .unwrap_err();
        assert!(
            format!("{len_err:?}").contains("differ, so their rows can't be images"),
            "{pdk}: {len_err:?}"
        );

        // Refusal: mismatched strip count (multiplier).
        let diff_m = [
            row("top", &["R1"], None, "down", &[], &[], "r.stk:1"),
            row("bot", &["Rtwo"], None, "up", &["Rtwo"], &[], "r.stk:2"),
        ];
        let m_err = place_with(
            pdk,
            &resistors,
            &capacitors,
            &diff_m,
            &[RowImage {
                a: 0,
                b: 1,
                across: false,
            }],
        )
        .unwrap_err();
        assert!(
            format!("{m_err:?}").contains("differ, so their rows can't be images"),
            "{pdk}: {m_err:?}"
        );

        // Refusal: resistor row paired with capacitor row.
        let mixed = [
            row("top", &["R1"], None, "down", &[], &[], "r.stk:1"),
            Native::Capacitors(Capacitors {
                names: vec!["C1".to_string()],
                name: Value::from("cap"),
                contacts: Value::from("left"),
                turned: Vec::new(),
                source: Some("r.stk:2".to_string()),
            }),
        ];
        let mix_err = place_with(
            pdk,
            &resistors,
            &capacitors,
            &mixed,
            &[RowImage {
                a: 0,
                b: 1,
                across: false,
            }],
        )
        .unwrap_err();
        assert!(
            format!("{mix_err:?}").contains(
                "both are rows of a capacitor or of capacitor units, both are rows of \
                 resistors, or both are rows of transistors"
            ),
            "{pdk}: {mix_err:?}"
        );
    }
}

#[test]
fn half_turn_accepts_odd_width_gf180_resistors_and_keeps_ownership() {
    let t = tech("gf180mcuD");
    let cell = t.pdk().layout.resistors[0].cell.clone();
    let odd = |a: &str, b: &str, length: i64| Resistor {
        a: a.to_string(),
        b: b.to_string(),
        body: "vss".to_string(),
        cell: cell.clone(),
        width: 1005,
        length,
        multiplier: 1,
    };
    let resistors = BTreeMap::from([
        ("R1".to_string(), odd("vss", "outn1", 5000)),
        ("R2".to_string(), odd("vss", "outp1", 5000)),
        ("R3".to_string(), odd("vss", "outn2", 5005)),
        ("R4".to_string(), odd("vss", "outp2", 5005)),
    ]);
    let pair = [RowImage {
        a: 0,
        b: 1,
        across: true,
    }];

    // Quarter-turned 90/270 at 1,005 nm wide (2 contacts per head, off
    // midpoint) passes for both inward and outward taps, keeping R2's
    // terminal names, nets and head contact locations.
    for (top_tap, bot_tap) in [("down", "up"), ("up", "down")] {
        let rows = [
            row("top", &["R1"], None, top_tap, &[], &[("R1", 90)], "r.stk:1"),
            row(
                "bot",
                &["R2"],
                None,
                bot_tap,
                &[],
                &[("R2", 270)],
                "r.stk:2",
            ),
        ];
        let placed = place_with("gf180mcuD", &resistors, &BTreeMap::new(), &rows, &pair)
            .unwrap_or_else(|err| panic!("{top_tap}/{bot_tap} 1005 nm half_turn failed: {err:?}"));
        let bot = placed
            .rows
            .iter()
            .find(|r| r.name == "bot")
            .expect("bot row");
        let a = bot
            .contacts
            .iter()
            .find(|c| c.name == "bot.R2.a")
            .expect("bot.R2.a");
        let b = bot
            .contacts
            .iter()
            .find(|c| c.name == "bot.R2.b")
            .expect("bot.R2.b");
        assert_eq!(a.shape.net, "vss");
        assert_eq!(b.shape.net, "outp1");
        assert!(a.shape.rect.cx() > b.shape.rect.cx(), "270 puts a on right");
        let a_cuts: Vec<_> = placed
            .shapes
            .iter()
            .filter(|s| s.layer == "contact" && s.net == "vss" && a.shape.rect.contains(&s.rect))
            .collect();
        let b_cuts: Vec<_> = placed
            .shapes
            .iter()
            .filter(|s| s.layer == "contact" && s.net == "outp1" && b.shape.rect.contains(&s.rect))
            .collect();
        assert_eq!(a_cuts.len(), 2, "{top_tap}/{bot_tap}: 2 contacts in R2.a");
        assert_eq!(b_cuts.len(), 2, "{top_tap}/{bot_tap}: 2 contacts in R2.b");
    }

    // Single-contact head (ppolyf_u at 805 nm wide, off midpoint) populates
    // `Placement.sized` and keeps R2's device/terminal cut ownership.
    let lone_resistors = BTreeMap::from([
        (
            "R1".to_string(),
            Resistor {
                cell: "ppolyf_u".to_string(),
                width: 805,
                ..odd("vss", "outn1", 5000)
            },
        ),
        (
            "R2".to_string(),
            Resistor {
                cell: "ppolyf_u".to_string(),
                width: 805,
                ..odd("vss", "outp1", 5000)
            },
        ),
    ]);
    let lone_rows = [
        row("top", &["R1"], None, "down", &[], &[("R1", 90)], "r.stk:1"),
        row("bot", &["R2"], None, "up", &[], &[("R2", 270)], "r.stk:2"),
    ];
    let lone_placed = place_with(
        "gf180mcuD",
        &lone_resistors,
        &BTreeMap::new(),
        &lone_rows,
        &pair,
    )
    .expect("805 nm lone-cut half_turn passes");
    let bot = lone_placed
        .rows
        .iter()
        .find(|r| r.name == "bot")
        .expect("bot row");
    let a = bot
        .contacts
        .iter()
        .find(|c| c.name == "bot.R2.a")
        .expect("bot.R2.a");
    let b = bot
        .contacts
        .iter()
        .find(|c| c.name == "bot.R2.b")
        .expect("bot.R2.b");
    let r2_a_sized: Vec<_> = lone_placed
        .sized
        .iter()
        .filter(|s| s.device == "R2" && s.terminal == "a")
        .collect();
    let r2_b_sized: Vec<_> = lone_placed
        .sized
        .iter()
        .filter(|s| s.device == "R2" && s.terminal == "b")
        .collect();
    assert_eq!(r2_a_sized.len(), 1, "R2.a lone cut in sized");
    assert_eq!(r2_b_sized.len(), 1, "R2.b lone cut in sized");
    assert_eq!(r2_a_sized[0].cut.net, "vss");
    assert_eq!(r2_b_sized[0].cut.net, "outp1");
    assert!(a.shape.rect.contains(&r2_a_sized[0].cut.rect));
    assert!(b.shape.rect.contains(&r2_b_sized[0].cut.rect));

    // Upright 0/180 and odd-length 5,005 nm under half_turn also pass.
    let upright = [
        row("top", &["R3"], None, "down", &[], &[], "r.stk:1"),
        row("bot", &["R4"], None, "up", &["R4"], &[], "r.stk:2"),
    ];
    place_with("gf180mcuD", &resistors, &BTreeMap::new(), &upright, &pair)
        .expect("upright 1005x5005 half_turn passes");

    // Multi-device mixed upright + quarter-turned row at 1,005 nm passes.
    let mixed_resistors = BTreeMap::from([
        ("R1".to_string(), odd("vss", "outn1", 5000)),
        ("R2".to_string(), odd("vss", "outn2", 5000)),
        ("R3".to_string(), odd("vss", "outp2", 5000)),
        ("R4".to_string(), odd("vss", "outp1", 5000)),
    ]);
    let multi = [
        row(
            "top",
            &["R1", "R2"],
            None,
            "down",
            &[],
            &[("R2", 90)],
            "r.stk:1",
        ),
        row(
            "bot",
            &["R3", "R4"],
            None,
            "up",
            &["R4"],
            &[("R3", 270)],
            "r.stk:2",
        ),
    ];
    place_with(
        "gf180mcuD",
        &mixed_resistors,
        &BTreeMap::new(),
        &multi,
        &pair,
    )
    .expect("multi-device mixed 1005 nm half_turn passes");

    // Mismatched orientation (90 vs upright) is still refused.
    let bad = [
        row("top", &["R1"], None, "down", &[], &[("R1", 90)], "r.stk:1"),
        row("bot", &["R2"], None, "up", &["R2"], &[], "r.stk:2"),
    ];
    let err = place_with("gf180mcuD", &resistors, &BTreeMap::new(), &bad, &pair).unwrap_err();
    assert!(
        format!("{err:?}").contains("both upright or both quarter-turned"),
        "{err:?}"
    );
}

/// Transistor row pairs in `DeclaredFrame.images` (emitted for subcells
/// claiming top-to-bottom transistor credit under whole-frame `mirror_y`) are
/// checked against their placed geometry (`check_transistor_images`) on both
/// PDKs: valid opposite-`sd` mirrored rows pass; differing diffusion sharing
/// (`L1 . M1 . R1` vs `L2 / M2 / R2`), same `sd`, differing finger counts,
/// differing transistor kind/polarity, and self-pairing are all refused.
#[test]
fn transistor_row_images_verified_on_placed_geometry_both_pdks() {
    use circuit_rust_proto::ledare::{Mosfet, Polarity};

    use crate::checking::Grounds;
    use crate::declarations::Transistors;

    let make = |pdk: &str, polarity: Polarity, d: &str, g: &str, fingers: i32| {
        let bulk = if polarity == Polarity::NMOS {
            "vss"
        } else {
            "vdd"
        };
        let (cell, width, length) = match (pdk, polarity) {
            ("gf180mcuD", Polarity::NMOS) => ("nfet_03v3", 1000, 500),
            ("gf180mcuD", Polarity::PMOS) => ("pfet_03v3", 1000, 500),
            ("sky130A", Polarity::NMOS) => ("sky130_fd_pr__nfet_01v8", 1000, 500),
            ("sky130A", Polarity::PMOS) => ("sky130_fd_pr__pfet_01v8", 1000, 500),
            _ => unreachable!(),
        };
        Mosfet {
            d: d.into(),
            g: g.into(),
            s: bulk.into(),
            b: bulk.into(),
            cell: cell.into(),
            device_class: "core".into(),
            polarity: polarity.into(),
            finger_width_nm: width,
            length_nm: length,
            fingers,
            multiplier: 1,
            ..Default::default()
        }
    };
    let mos_row = |name: &str, left: &[&str], marks: &[&str], sd: &str| {
        Native::Cell(CellRow::Transistors(Transistors {
            name: name.into(),
            left: left.iter().map(|s| (*s).into()).collect(),
            right: None,
            marks: marks.iter().map(|s| (*s).into()).collect(),
            sd: Value::from(sd),
            dummies: Value::Int(0),
            butted: Value::Bool(false),
            source: Some("sub.stk:1".into()),
        }))
    };

    for pdk in ["gf180mcuD", "sky130A"] {
        let t = tech(pdk);
        let devices: Devices = [
            ("M1".into(), make(pdk, Polarity::NMOS, "outn", "inp", 2)),
            ("M2".into(), make(pdk, Polarity::NMOS, "outp", "inn", 2)),
            ("L1".into(), make(pdk, Polarity::NMOS, "vss", "inp", 2)),
            ("R1".into(), make(pdk, Polarity::NMOS, "vss", "inp", 2)),
            ("L2".into(), make(pdk, Polarity::NMOS, "vss", "inn", 2)),
            ("R2".into(), make(pdk, Polarity::NMOS, "vss", "inn", 2)),
            ("L2W".into(), make(pdk, Polarity::NMOS, "vss", "inn", 4)),
            ("MP2".into(), make(pdk, Polarity::PMOS, "outp", "inn", 2)),
        ]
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
            tech: &t,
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
        let tie = Native::Cell(CellRow::Taps(Taps {
            name: "tie".into(),
            ..Taps::on("vss")
        }));
        let pair_img = [RowImage {
            a: 0,
            b: 2,
            across: false,
        }];

        // 1. Valid opposite-sd mirrored pair (`L1 . M1 . R1` over `L2 . M2 . R2`).
        let valid = [
            mos_row("upper", &["L1", "M1", "R1"], &[".", "."], "up"),
            tie.clone(),
            mos_row("lower", &["L2", "M2", "R2"], &[".", "."], "down"),
        ];
        place(&given, &valid, &[], None, &[], &[], &[], &pair_img)
            .unwrap_or_else(|e| panic!("{pdk}: valid transistor images refused: {e:?}"));

        // 1b. Equivalent diffusion syntax (`L1 . M1 . R1` over `L2 M2 R2`):
        // equal-width devices with contacted shared diffusion produce identical
        // reflected geometry and MUST pass on both PDKs.
        let equiv_sharing = [
            mos_row("upper", &["L1", "M1", "R1"], &[".", "."], "up"),
            tie.clone(),
            mos_row("lower", &["L2", "M2", "R2"], &["", ""], "down"),
        ];
        place(&given, &equiv_sharing, &[], None, &[], &[], &[], &pair_img)
            .unwrap_or_else(|e| panic!("{pdk}: equivalent diffusion images refused: {e:?}"));

        // 2. Refusal: different diffusion sharing (`L1 . M1 . R1` vs `L2 / M2 / R2`).
        let diff_sharing = [
            mos_row("upper", &["L1", "M1", "R1"], &[".", "."], "up"),
            tie.clone(),
            mos_row("lower", &["L2", "M2", "R2"], &["/", "/"], "down"),
        ];
        let err = place(&given, &diff_sharing, &[], None, &[], &[], &[], &pair_img).unwrap_err();
        assert!(
            format!("{err:?}").contains("not as drawn on")
                && format!("{err:?}").contains("turned top to bottom aren't"),
            "{pdk}: {err:?}"
        );

        // 3. Refusal: same `sd` side (`up` and `up`).
        let same_sd = [
            mos_row("upper", &["M1"], &[], "up"),
            tie.clone(),
            mos_row("lower", &["M2"], &[], "up"),
        ];
        let err = place(&given, &same_sd, &[], None, &[], &[], &[], &pair_img).unwrap_err();
        assert!(
            format!("{err:?}").contains("where their `sd` sides are opposite"),
            "{pdk}: {err:?}"
        );

        // 4. Refusal: differing finger counts under identical diffusion marks (`.`).
        let diff_fingers = [
            mos_row("upper", &["L1", "M1"], &["."], "up"),
            tie.clone(),
            mos_row("lower", &["L2W", "M2"], &["."], "down"),
        ];
        let err = place(&given, &diff_fingers, &[], None, &[], &[], &[], &pair_img).unwrap_err();
        assert!(
            format!("{err:?}").contains("not as drawn on")
                && format!("{err:?}").contains("turned top to bottom aren't"),
            "{pdk}: {err:?}"
        );

        // 5. Refusal: differing polarity (`NMOS` vs `PMOS`).
        let vdd_tap = Native::Cell(CellRow::Taps(Taps {
            name: "vdd_tap".into(),
            ..Taps::on("vdd")
        }));
        let diff_kind = [
            mos_row("upper", &["M1"], &[], "up"),
            tie.clone(),
            mos_row("lower", &["MP2"], &[], "down"),
            vdd_tap,
        ];
        let err = place(&given, &diff_kind, &[], None, &[], &[], &[], &pair_img).unwrap_err();
        assert!(
            format!("{err:?}").contains("so their rows can't be images"),
            "{pdk}: {err:?}"
        );

        // 6. Refusal: self-pairing (`a == b`) on a transistor row.
        let self_pair = [mos_row("upper", &["M1"], &[], "up"), tie];
        let err = place(
            &given,
            &self_pair,
            &[],
            None,
            &[],
            &[],
            &[],
            &[RowImage {
                a: 0,
                b: 0,
                across: false,
            }],
        )
        .unwrap_err();
        assert!(
            format!("{err:?}").contains("can't be its own top-to-bottom image"),
            "{pdk}: {err:?}"
        );
    }
}
