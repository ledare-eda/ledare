// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The assembly's refusals of what the rules would take past 64 bits or
//! draw empty, each in its own words: a via's pads whose area the rules
//! would take past 64 bits, a via whose pads they would draw empty, an
//! array's pad held by its sides and ends, the rule that `primitives::via`
//! reads first failing before a later pad, a via's regions past 64 bits and
//! a rail window's middle past them; and the length along a pin piece at
//! which it holds a parent's pad.

#[path = "../testing/request_testing.rs"]
mod request_testing;

use super::*;

const MOST: i64 = i64::MAX;

#[test]
fn a_vias_pads_that_the_rules_would_take_past_64_bits_are_refused() {
    // sky130A's via1, from m1 to m2: a cut of 3,037,000,166 nm held and a nm
    // more refused, its pads' bound past the 64 bits of their area; and with
    // a region 2 um square, its space at 1,518,499,008 nm held and a nm more
    // refused, which a via of no region doesn't read; and the figure of a
    // matched device's enclosure. Each boundary is a recorded value: one
    // that moves changes which descriptors the lowering takes.
    let via = Via {
        name: "v".into(),
        bottom: "m1".into(),
        top: "m2".into(),
        ..Default::default()
    };
    let tech_with = |edit: &dyn Fn(&mut pdk_rust_proto::ledare::Cut)| {
        let mut descriptor = request_testing::descriptor("sky130A");
        let layout = descriptor.layout.get_or_insert_default();
        for cut in layout.cuts.iter_mut().filter(|c| c.name == "via1") {
            edit(cut);
        }
        Tech::new(descriptor).expect("the rules")
    };
    let refused = || {
        Err(Error::Layout(
            "v: its pads 3037000500 nm across, as far as its cuts' rules and regions reach, an \
             area past the 64 bits in which the rules take one"
                .into(),
        ))
    };
    let sized = |size: i64| tech_with(&|c| c.size_nm = size);
    assert_eq!(pads_held(&sized(3_037_000_166), &via, &[], None), Ok(()));
    assert_eq!(pads_held(&sized(3_037_000_167), &via, &[], None), refused());
    let region = [("via1".to_string(), Rect::new(-1000, -1000, 1000, 1000))];
    let spaced = |space: i64| tech_with(&|c| c.space_nm = space);
    assert_eq!(
        pads_held(&spaced(1_518_499_008), &via, &region, None),
        Ok(())
    );
    assert_eq!(
        pads_held(&spaced(1_518_499_009), &via, &region, None),
        refused()
    );
    assert_eq!(pads_held(&spaced(1_518_499_009), &via, &[], None), Ok(()));
    // A matched device's figure by which a pad encloses the cut, at
    // 1,518,500,008 nm held and a nm more refused.
    let around = |figure: i64| -> Around { vec![("via1".into(), vec![("m1".into(), figure)])] };
    let plain = tech_with(&|_| {});
    assert_eq!(
        pads_held(&plain, &via, &[], Some(&around(1_518_500_008))),
        Ok(())
    );
    assert_eq!(
        pads_held(&plain, &via, &[], Some(&around(1_518_500_009))),
        refused()
    );
}

#[test]
fn a_via_whose_pads_the_rules_would_draw_empty_is_refused() {
    // On sky130A, a cut of no size and of 5 nm; m1's enclosure of via1,
    // 150 nm wide, half of it below 0 and 5 nm less; a matched device's
    // figure as far; via2's region that its pads' inset of 85 nm leaves
    // nothing of, 170 nm across, and 175 nm; and via2's cuts in a region at
    // a pitch of 0, the array's too, and of 5 nm.
    let via = |bottom: &str, top: &str| Via {
        name: "v".into(),
        bottom: bottom.into(),
        top: top.into(),
        ..Default::default()
    };
    let tech_with =
        |cut: &str, rule: Option<(&str, i64)>, edit: &dyn Fn(&mut pdk_rust_proto::ledare::Cut)| {
            let mut descriptor = request_testing::descriptor("sky130A");
            let layout = descriptor.layout.get_or_insert_default();
            for c in layout.cuts.iter_mut().filter(|c| c.name == cut) {
                edit(c);
            }
            if let Some((layer, value)) = rule {
                for r in layout
                    .rules
                    .iter_mut()
                    .filter(|r| r.layer == layer && r.other == cut)
                {
                    r.enclosure_nm = Some(value);
                    r.end_enclosure_nm = Some(value);
                }
            }
            Tech::new(descriptor).expect("the rules")
        };
    let refused = |words: &str| Err(Error::Layout(words.into()));
    let one = via("m1", "m2");
    assert_eq!(
        pads_drawable(
            &tech_with("via1", None, &|c| c.size_nm = 0),
            &one,
            &[],
            None
        ),
        refused("v: its via1 cut 0 nm wide, which no square holds")
    );
    assert_eq!(
        pads_drawable(
            &tech_with("via1", None, &|c| c.size_nm = 5),
            &one,
            &[],
            None
        ),
        Ok(())
    );
    assert_eq!(
        pads_drawable(
            &tech_with("via1", Some(("m1", -75)), &|_| {}),
            &one,
            &[],
            None
        ),
        refused(
            "v: its m1 pad around its via1 cuts, enclosing them by -75 nm on their sides and -75 \
             nm on their ends, empty"
        )
    );
    assert_eq!(
        pads_drawable(
            &tech_with("via1", Some(("m1", -70)), &|_| {}),
            &one,
            &[],
            None
        ),
        Ok(())
    );
    let plain = tech_with("via1", None, &|_| {});
    let around = |figure: i64| -> Around { vec![("via1".into(), vec![("m2".into(), figure)])] };
    assert_eq!(
        pads_drawable(&plain, &one, &[], Some(&around(-75))),
        refused(
            "v: its m2 pad around its via1 cuts, enclosing them by -75 nm on every side, the \
             PDK's figure for a matched device's cuts, empty"
        )
    );
    assert_eq!(pads_drawable(&plain, &one, &[], Some(&around(-70))), Ok(()));
    let two = via("m2", "m3");
    let square = |side: i64| {
        [(
            "via2".to_string(),
            Rect::new(-(side / 2), -(side / 2), side - side / 2, side - side / 2),
        )]
    };
    let via2 = tech_with("via2", None, &|_| {});
    assert_eq!(
        pads_drawable(&via2, &two, &square(170), None),
        refused(
            "v: its via2 cuts' region (-0.085, -0.085)-(0.085, 0.085) um, of which the inset by \
             which their pads hold them, 85 nm, leaves nothing"
        )
    );
    assert_eq!(pads_drawable(&via2, &two, &square(175), None), Ok(()));
    let region = [("via2".to_string(), Rect::new(-1000, -1000, 1000, 1000))];
    let pitch_0 = || {
        refused(
            "v: its via2 cuts 200 nm wide and -200 nm apart, at a pitch of 0, by which no count \
             of them in its region divides",
        )
    };
    let spaced = |space: i64| tech_with("via2", None, &move |c| c.space_nm = space);
    assert_eq!(pads_drawable(&spaced(-200), &two, &region, None), pitch_0());
    assert_eq!(pads_drawable(&spaced(-195), &two, &region, None), Ok(()));
    let arrayed = |space: i64| {
        tech_with("via2", None, &move |c| {
            c.array_space_nm = space;
            c.array_cuts = 2;
        })
    };
    assert_eq!(
        pads_drawable(&arrayed(-200), &two, &region, None),
        pitch_0()
    );
    assert_eq!(pads_drawable(&arrayed(-195), &two, &region, None), Ok(()));
}

#[test]
fn an_arrays_pad_is_held_by_its_sides_and_its_ends() {
    // via2's cuts, 200 nm wide and apart, in a region that its pads' inset
    // of 85 nm leaves 1,000 by 200 nm, three columns in one row; m2's sides
    // 100 nm below 0 empty its pad across y; and an array of three or more
    // both ways at 100 nm apart, which one row is none, with m3's sides,
    // across x, of 450 nm below 0 held and of 500 nm refused.
    let via = Via {
        name: "v".into(),
        bottom: "m2".into(),
        top: "m3".into(),
        ..Default::default()
    };
    let refusal = |layer: &str, sides: i64, ends: i64, array: Option<(i64, i32)>| {
        let mut descriptor = request_testing::descriptor("sky130A");
        let layout = descriptor.layout.get_or_insert_default();
        for r in layout
            .rules
            .iter_mut()
            .filter(|r| r.layer == layer && r.other == "via2")
        {
            r.enclosure_nm = Some(sides);
            r.end_enclosure_nm = Some(ends);
        }
        if let Some((space, count)) = array {
            for c in layout.cuts.iter_mut().filter(|c| c.name == "via2") {
                c.array_space_nm = space;
                c.array_cuts = count;
            }
        }
        let tech = Tech::new(descriptor).expect("the rules");
        let region = [("via2".to_string(), Rect::new(-585, -185, 585, 185))];
        pads_drawable(&tech, &via, &region, None)
    };
    let empty = |layer: &str, sides: i64, ends: i64| {
        Err(Error::Layout(format!(
            "v: its {layer} pad around its via2 cuts, enclosing them by {sides} nm on their sides \
             and {ends} nm on their ends, empty"
        )))
    };
    assert_eq!(refusal("m2", -100, 0, None), empty("m2", -100, 0));
    assert_eq!(refusal("m3", -450, 0, Some((100, 3))), Ok(()));
    assert_eq!(refusal("m3", -500, 0, Some((100, 3))), empty("m3", -500, 0));
}

#[test]
fn a_rule_that_the_rules_via_reads_first_fails_before_a_later_pad() {
    // sky130A's via from m1 to m3, m3's enclosure of via2 100 nm below 0,
    // which empties its pad, with m2's least width as the descriptor gives
    // it, refused there, and of 0, which `primitives::via` reads at m2's
    // pad of via1, before, the rules' error there.
    let via = Via {
        name: "v".into(),
        bottom: "m1".into(),
        top: "m3".into(),
        ..Default::default()
    };
    let drawable = |no_width: bool| {
        let mut descriptor = request_testing::descriptor("sky130A");
        let layout = descriptor.layout.get_or_insert_default();
        for r in layout
            .rules
            .iter_mut()
            .filter(|r| r.layer == "m3" && r.other == "via2")
        {
            r.enclosure_nm = Some(-100);
            r.end_enclosure_nm = Some(-100);
        }
        if no_width {
            for l in layout.layers.iter_mut().filter(|l| l.name == "m2") {
                l.min_width_nm = 0;
            }
        }
        pads_drawable(&Tech::new(descriptor).expect("the rules"), &via, &[], None)
    };
    assert_eq!(
        drawable(false),
        Err(Error::Layout(
            "v: its m3 pad around its via2 cuts, enclosing them by -100 nm on their sides and \
             -100 nm on their ends, empty"
                .into()
        ))
    );
    assert_eq!(
        drawable(true),
        Err(Error::Rules(tech::Error::Rules(
            "sky130A's layout rules don't give the m2 width".into()
        )))
    );
}

#[test]
fn a_vias_regions_past_64_bits_are_refused() {
    let via = Via {
        name: "v".into(),
        bottom: "m1".into(),
        top: "m2".into(),
        ..Default::default()
    };
    let region = |x0: i128, y0: i128, x1: i128, y1: i128| Region { x0, y0, x1, y1 };
    let most = i128::from(MOST);
    let mut held = Ordered::new();
    held.insert("via1".to_string(), region(-most - 1, -most - 1, most, most));
    assert_eq!(
        regions_held(&via, &held).expect("held"),
        vec![(
            "via1".to_string(),
            Rect::new(-MOST - 1, -MOST - 1, MOST, MOST)
        )]
    );
    // Each edge past 64 bits, the others within them, after a region that
    // is held.
    for (past, text) in [
        (
            region(-most - 2, -5, 5, 5),
            "(-9.22337e+15, -0.005)-(0.005, 0.005)",
        ),
        (
            region(-5, -most - 2, 5, 5),
            "(-0.005, -9.22337e+15)-(0.005, 0.005)",
        ),
        (
            region(-5, -5, most + 1, 5),
            "(-0.005, -0.005)-(9.22337e+15, 0.005)",
        ),
        (
            region(-5, -5, 5, most + 1),
            "(-0.005, -0.005)-(0.005, 9.22337e+15)",
        ),
    ] {
        let mut given = Ordered::new();
        given.insert("via1".to_string(), region(-5, -5, 5, 5));
        given.insert("via2".to_string(), past);
        let Err(Error::Layout(words)) = regions_held(&via, &given) else {
            panic!("a refusal");
        };
        assert_eq!(
            words,
            format!(
                "v: its via2 cuts' region {text} um, past the 64 bits in which the rules take \
                 a rectangle"
            )
        );
    }
}

#[test]
fn a_rail_windows_middle_past_64_bits_is_refused() {
    // A pin that a choice's two cuts centre across its rail: its window
    // from the terminal's bottom to its top, less the pads' reach; its
    // middle within 64 bits where the pads stand about the point, and past
    // them where they stand far below it.
    let tech = Tech::new(request_testing::descriptor("sky130A")).expect("its rules");
    let held = RowsHeld {
        placed: None,
        rows_at: Ordered::new(),
        pin_rows: Ordered::new(),
        object_rows: Ordered::new(),
        pin_frames: Ordered::new(),
        object_frames: Ordered::new(),
        shape_rows: Ordered::new(),
        shape_tops: Ordered::new(),
        shape_frames: Ordered::new(),
        row_names: Vec::new(),
        free_rows: Vec::new(),
    };
    let terminal = Shape::new("m1", Rect::new(0, MOST - 1000, 100, MOST), "a");
    let about = [Region {
        x0: -5,
        y0: -5,
        x1: 5,
        y1: 5,
    }];
    let found = window(&tech, &held, "p", &terminal, &about, Some("y"), "").expect("a window");
    let found: Vec<(&str, &str, i128)> = found
        .iter()
        .map(|d| (d.before.as_str(), d.after.as_str(), d.distance))
        .collect();
    assert_eq!(
        found,
        vec![
            ("$zero", "p.x", 5),
            ("p.x", "$zero", -95),
            ("$zero", "p.y", 9223372036854775305),
            ("p.y", "$zero", -9223372036854775305),
        ]
    );
    // A window whose two edges' sum is odd, its middle rounded down, then
    // to the grid; and one of no height, which isn't centred.
    for (rect, pad, wanted) in [
        (
            Rect::new(0, 0, 100, 99),
            (-5, -5, 5, 5),
            [
                ("$zero", "p.x", 5),
                ("p.x", "$zero", -95),
                ("$zero", "p.y", 45),
                ("p.y", "$zero", -45),
            ],
        ),
        (
            Rect::new(0, 0, 100, 10),
            (-3, -3, 3, 7),
            [
                ("$zero", "p.x", 3),
                ("p.x", "$zero", -97),
                ("$zero", "p.y", 3),
                ("p.y", "$zero", -3),
            ],
        ),
    ] {
        let terminal = Shape::new("m1", rect, "a");
        let pads = [Region {
            x0: pad.0,
            y0: pad.1,
            x1: pad.2,
            y1: pad.3,
        }];
        let found = window(&tech, &held, "p", &terminal, &pads, Some("y"), "").expect("a window");
        let found: Vec<(&str, &str, i128)> = found
            .iter()
            .map(|d| (d.before.as_str(), d.after.as_str(), d.distance))
            .collect();
        assert_eq!(found, wanted);
    }
    // The first turned a quarter, a rail upright, as a cell's rail pin
    // after a quarter turn: centred across it in x, its middle rounded
    // down, then to the grid, and in y from its bottom to its top.
    let upright = Shape::new("m1", Rect::new(0, 0, 99, 100), "a");
    let found = window(&tech, &held, "p", &upright, &about, Some("x"), "").expect("a window");
    let found: Vec<(&str, &str, i128)> = found
        .iter()
        .map(|d| (d.before.as_str(), d.after.as_str(), d.distance))
        .collect();
    assert_eq!(
        found,
        vec![
            ("$zero", "p.x", 45),
            ("p.x", "$zero", -45),
            ("$zero", "p.y", 5),
            ("p.y", "$zero", -95),
        ]
    );
    let far = [Region {
        x0: -5,
        y0: -(1 << 62) - 10,
        x1: 5,
        y1: -(1 << 62),
    }];
    let Err(via_rows::Error::Layout(text)) =
        window(&tech, &held, "p", &terminal, &far, Some("y"), "")
    else {
        panic!("a refusal");
    };
    assert_eq!(
        text,
        "p: the middle of its native m1 pin window, 13835058055282163216 nm, past the 64 bits \
         in which the rules take a length"
    );
}

#[test]
fn a_pin_pieces_length_is_its_pads_along_it_where_it_holds_the_pad_across() {
    // The pad on a pin's layer of one cut from the conductor next above, as
    // a parent lands on the pin. gf180mcuD's m2 at its least width, 280 nm,
    // holds a via2's pad, 380 by 280 nm, across along the pin, so needs its
    // 380 nm along; at 380 nm wide, either way round, so needs 280. sky130A's
    // m2 at its least, 140 nm, holds no via2's pad, 280 by 370, nor its m3
    // at 300 nm a via3's, 320 by 380, which the inverter's 330 nm pin
    // columns hold. A top metal has nothing above it.
    let gf = Tech::new(request_testing::descriptor("gf180mcuD")).expect("its rules");
    let sky = Tech::new(request_testing::descriptor("sky130A")).expect("its rules");
    let found =
        |tech: &Tech, layer: &str, wide: i128| pin_length(tech, layer, wide).expect("its pad");
    let held = |length: i128, cut: &str, above: &str| Some((length, cut.into(), above.into()));
    assert_eq!(found(&gf, "m2", 280), held(380, "via2", "m3"));
    assert_eq!(found(&gf, "m2", 380), held(280, "via2", "m3"));
    assert_eq!(found(&sky, "m2", 140), None);
    assert_eq!(found(&sky, "m3", 300), None);
    assert_eq!(found(&sky, "m3", 330), held(380, "via3", "m4"));
    assert_eq!(found(&sky, "m5", 10_000), None);
}
