// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the devices' Python tests, which test the drawing through
//! primitives.py, mos.py and passives.py, can't reach: Python's arithmetic
//! and words, the drawing's private steps (`matched_dimensions`), and the
//! orders that Python's dicts kept, on each PDK's descriptor; and the tap
//! rows' cuts and the matched groups' contacts.

use buffa::Message;
use pdk_rust_proto::ledare::Pdk;
use tech::{LeastRows, Tech};

use super::mos::{self, Group, RowOptions, TapOptions};
use super::primitives::{self, Stack};
use super::*;

/// A PDK's descriptor, which the build compiled, by its name.
fn descriptor(name: &str) -> Pdk {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(name.to_uppercase()).expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the descriptor's bytes");
    Pdk::decode_from_slice(&bytes).expect("the descriptor decodes")
}

fn tech(name: &str) -> Tech {
    Tech::new(descriptor(name)).expect("the descriptor has layout rules")
}

const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

fn least_rows() -> LeastRows {
    LeastRows::default()
}

#[test]
fn division_floors_and_ceils_at_every_sign() {
    assert_eq!(floor(7, 2), Ok(3));
    assert_eq!(floor(-7, 2), Ok(-4));
    assert_eq!(floor(-8, 2), Ok(-4));
    assert_eq!(floor(7, -2), Ok(-4));
    assert_eq!(ceil(7, 2), Ok(4));
    assert_eq!(ceil(-7, 2), Ok(-3));
    assert_eq!(floor(1, 0), Err(Error::Tech(tech::Error::NoGrid)));
    // Past 64 bits, refused as the rules refuse a length past them, where
    // the division and the negations panicked.
    let past = Err(Error::Tech(tech::Error::Overflow));
    assert_eq!(floor(i64::MIN, -1), past);
    assert_eq!(floor(i64::MIN, 1), Ok(i64::MIN));
    assert_eq!(ceil(i64::MIN, 1), past);
    assert_eq!(ceil(i64::MIN + 1, 1), Ok(i64::MIN + 1));
    assert_eq!(ceil(i64::MAX, -1), Ok(-i64::MAX));
}

/// The drawing's other sums past 64 bits are refused as the rules refuse a
/// length past them, where they panicked (commit 2d39efea3's cases, and the
/// edges each function reads): a tap row's fit, a stack of vias' square,
/// region and pads, a row of cuts' regions, and a pad's growth and
/// enclosure; and the same calls a little within 64 bits answer.
#[test]
fn the_drawings_sums_past_64_bits_are_refused() {
    let past = || Error::Tech(tech::Error::Overflow);
    let gf = tech("gf180mcuD");
    let sky = tech("sky130A");
    let tap_row = |t: &Tech, x0: i64, x1: i64, contact_rows: i64| {
        mos::tap_row(
            t,
            least_rows(),
            "ptap",
            "vss",
            x0,
            x1,
            TapOptions {
                contact_rows,
                ..TapOptions::default()
            },
        )
        .map(|row| row.shapes.len())
    };
    // A tap row's fit: its inner span, and its ends' enclosure past either
    // edge; and a row at either edge, its sums within 64 bits.
    assert_eq!(tap_row(&gf, i64::MIN, i64::MAX, 4), Err(past()));
    assert_eq!(tap_row(&sky, i64::MIN, i64::MIN + 10, 1), Err(past()));
    assert_eq!(tap_row(&sky, i64::MAX - 10, i64::MAX, 1), Err(past()));
    assert!(tap_row(&sky, i64::MIN, i64::MIN + 5000, 1).is_ok());
    assert!(tap_row(&sky, i64::MAX - 5000, i64::MAX, 1).is_ok());
    assert!(tap_row(&sky, i64::MAX - (1 << 40), i64::MAX - (1 << 40) + 5000, 1).is_ok());
    // A stack of vias: its region from edge to edge, its pad grown past the
    // edge (at i64::MAX - 100, where the square still holds), its square
    // centred past it (at i64::MAX - 50), and its region moved past it.
    let mut stack = primitives::Stack::default();
    stack
        .regions
        .push(("via1".to_string(), Rect::new(i64::MIN, -500, i64::MAX, 500)));
    let via = |t: &Tech, x: i64, stack: &primitives::Stack| {
        primitives::via(t, "m1", "m2", x, 0, "n", stack).map(|shapes| shapes.len())
    };
    assert_eq!(via(&gf, 0, &stack), Err(past()));
    let plain = primitives::Stack::default();
    assert_eq!(via(&sky, i64::MAX - 100, &plain), Err(past()));
    assert_eq!(via(&sky, i64::MAX - 50, &plain), Err(past()));
    let mut moved = primitives::Stack::default();
    moved
        .regions
        .push(("via1".to_string(), Rect::new(-1000, -500, 1000, 500)));
    assert_eq!(via(&sky, i64::MAX - 500, &moved), Err(past()));
    assert!(via(&sky, i64::MAX - (1 << 40), &moved).is_ok());
    // A row of cuts' regions, its length past 64 bits.
    let rows = |cuts: i64| primitives::row_regions(&sky, "m1", "m2", cuts, "x", &Vec::new());
    assert_eq!(rows(1 << 62).map(|r| r.len()), Err(past()));
    assert_eq!(rows(4).map(|r| r.len()), Ok(1));
    // A pad's growth and enclosure, at the edges.
    let edge = Rect::new(i64::MAX - 10, 0, i64::MAX, 10);
    assert_eq!(
        primitives::at_least(&sky, "m1", &edge, true, true),
        Err(past())
    );
    let wide = Rect::new(i64::MIN, 0, i64::MAX, 10);
    assert_eq!(
        primitives::at_least(&sky, "m1", &wide, true, true),
        Err(past())
    );
    // Its area past 64 bits, of a square 2^32 nm a side, which holds.
    let square = Rect::new(0, 0, 1 << 32, 1 << 32);
    assert_eq!(
        primitives::at_least(&sky, "m1", &square, true, true),
        Err(past())
    );
    assert!(primitives::at_least(&sky, "m1", &square, true, false).is_ok());
    assert_eq!(
        primitives::enclose_rects(&sky, "m1", "mcon", &[edge], None, true),
        Err(past())
    );
    assert_eq!(
        primitives::enclose_rects(&sky, "m1", "mcon", &[wide], Some(true), true),
        Err(past())
    );
    let within = Rect::new(i64::MAX - (1 << 40), 0, i64::MAX - (1 << 40) + 170, 170);
    assert!(primitives::enclose_rects(&sky, "m1", "mcon", &[within], None, true).is_ok());
}

/// A row's pitches and span past 64 bits, of a gate's length that a
/// declaration may state, and a guard ring's column's sums, are refused as
/// the rules refuse a length past them, where they panicked (commit 33a6db512's
/// review's cases), and the strap stack's run along a tap at the edge
/// (`strap_stack`'s ends, which `tap_row` refuses first).
#[test]
fn a_rows_pitches_span_and_column_past_64_bits_are_refused() {
    let past = || Error::Tech(tech::Error::Overflow);
    for name in PDKS {
        let t = tech(name);
        // The pitches of a gate of length i64::MIN.
        assert_eq!(
            mos::dimensions(&t, least_rows(), i64::MIN).map(|_| ()),
            Err(past()),
            "{name}"
        );
        // Two one-finger groups of length i64::MAX - 100 (their span).
        let group = Group {
            device: "m".to_string(),
            d: "d".to_string(),
            g: "g".to_string(),
            s: "s".to_string(),
            b: "b".to_string(),
            polarity: mos::NMOS,
            width: 1000,
            length: i64::MAX - 100,
            fingers: 1,
            ..Group::default()
        };
        let other = Group {
            device: "n".to_string(),
            ..group.clone()
        };
        // A following group whose span passes 64 bits, which the spacing of
        // a region that it shares with the one before, of another gate,
        // reads (`head_spacing`, `overhang`) before its gates are drawn.
        let first = Group {
            length: 150,
            ..group.clone()
        };
        let following = Group {
            device: "n".to_string(),
            g: "h".to_string(),
            length: 1 << 62,
            fingers: 2,
            flipped: true,
            ..group.clone()
        };
        assert_eq!(
            mos::mos_row(
                &t,
                least_rows(),
                &[first, following],
                &RowOptions::default()
            )
            .map(|row| row.shapes.len()),
            Err(past()),
            "{name}"
        );
        assert_eq!(
            mos::mos_row(&t, least_rows(), &[group, other], &RowOptions::default())
                .map(|row| row.shapes.len()),
            Err(past()),
            "{name}"
        );
        // A guard ring's column at the edge, and over a span past 64 bits.
        let column = |x0: i64, spans: &[(i64, i64)]| {
            mos::tap_column(
                &t,
                least_rows(),
                "ptap",
                "vss",
                x0,
                &[],
                spans,
                TapOptions {
                    contact_rows: 1,
                    ..TapOptions::default()
                },
            )
            .map(|shapes| shapes.len())
        };
        assert_eq!(column(i64::MAX - 100, &[(0, 5000)]), Err(past()), "{name}");
        assert_eq!(column(0, &[(i64::MIN, i64::MAX)]), Err(past()), "{name}");
        assert!(column(0, &[(0, 5000)]).is_ok(), "{name}");
        // The strap stack run along a tap whose low end is at the edge: of
        // sky130A's li and m1, as gf180mcuD's straps are m1 alone, which
        // runs along no span between straps.
        if name == "sky130A" {
            let d = mos::dimensions(&t, least_rows(), 150).unwrap();
            let region = Rect::new(0, 0, 1000, 500);
            let contacts = primitives::cuts(&t, "contact", &region, "n", None).unwrap();
            let run = |along| {
                mos::strap_stack(&t, &contacts, &d, "n", false, false, 1, along).map(|_| ())
            };
            assert_eq!(run(Some((i64::MAX - 10, i64::MAX))), Err(past()));
            assert!(run(Some((-5000, 5000))).is_ok());
        }
    }
}

/// A row whose gate is a little shorter than 64 bits hold, so that the gate
/// fits and the row's regions, heads and taps past it don't, refuses as the
/// rules refuse a length past 64 bits, and never panics (commit 33a6db512:
/// on gf180mcuD a one-finger NMOS row of length i64::MAX - 500 panicked at
/// its end region): over each length i64::MAX - k, on both PDKs, with and
/// without a butted tap, at one end and at both. A one-finger row is swept to the last k that
/// refuses, past which it fits in 64 bits and its head draws its contacts
/// along the whole gate, more than memory holds, which is no refusal but a
/// limit on declared lengths' (the follow-ups' "A drawing too large for
/// memory"); a two-finger row, whose two gates can't both fit, is swept to
/// 3,000.
#[test]
fn a_row_at_the_edge_refuses_and_never_panics() {
    // The last k that refuses: (PDK, butted, butted at both ends, one
    // finger's).
    let last = [
        ("gf180mcuD", false, false, 880),
        ("gf180mcuD", true, false, 1879),
        ("gf180mcuD", true, true, 1879),
        ("sky130A", false, false, 532),
        ("sky130A", true, false, 1289),
        ("sky130A", true, true, 1289),
    ];
    for (name, butted, both, one) in last {
        let t = tech(name);
        for (fingers, to) in [(1, one), (2, 3000)] {
            for k in 1..=to {
                let group = Group {
                    device: "m".to_string(),
                    // On the body's net, so that a butted tap butts it: the
                    // source at the left end, the drain at the right.
                    d: if both { "b" } else { "d" }.to_string(),
                    g: "g".to_string(),
                    s: if butted { "b" } else { "s" }.to_string(),
                    b: "b".to_string(),
                    polarity: mos::NMOS,
                    width: 1000,
                    length: i64::MAX - k,
                    fingers,
                    ..Group::default()
                };
                let options = RowOptions {
                    butted,
                    ..RowOptions::default()
                };
                let found =
                    mos::mos_row(&t, least_rows(), &[group], &options).map(|row| row.shapes.len());
                assert_eq!(
                    found,
                    Err(Error::Tech(tech::Error::Overflow)),
                    "{name}, butted {butted}, at both ends {both}, {fingers} fingers, k {k}"
                );
            }
        }
    }
}

/// A row's gate whose length passes 64 bits, as a declaration or a
/// recorded cell may state it, is refused as the rules refuse a length past
/// them, where the gate's sums panicked (commit 3824282e1: a recorded
/// one-group NMOS row of gate length i64::MAX); a long gate within them is
/// drawn.
#[test]
fn a_gate_past_64_bits_is_refused() {
    for name in PDKS {
        let t = tech(name);
        let group = |length: i64| Group {
            device: "m".to_string(),
            d: "d".to_string(),
            g: "g".to_string(),
            s: "s".to_string(),
            b: "b".to_string(),
            polarity: mos::NMOS,
            width: 1000,
            length,
            fingers: 1,
            ..Group::default()
        };
        let row = |length: i64| {
            mos::mos_row(&t, least_rows(), &[group(length)], &RowOptions::default())
                .map(|row| row.shapes.len())
        };
        assert_eq!(
            row(i64::MAX),
            Err(Error::Tech(tech::Error::Overflow)),
            "{name}"
        );
        assert!(row(100_000).is_ok(), "{name}");
    }
}

/// A pitch of -1 (a space of -(size + 1)), which a descriptor may state,
/// with a length or an extent and a space at i64::MIN: the counts' floor
/// divides past 64 bits, and refuses, where it panicked (commit 2d39efea3).
#[test]
fn a_count_that_divides_past_64_bits_is_refused() {
    let mut pdk = descriptor("sky130A");
    let via = pdk
        .layout
        .get_or_insert_default()
        .cuts
        .iter_mut()
        .find(|cut| cut.name == "via1")
        .expect("sky130A has a via1");
    let size = via.size_nm;
    via.space_nm = -(size + 1);
    let t = Tech::new(pdk).expect("the descriptor has layout rules");
    let past = Error::Tech(tech::Error::Overflow);
    assert_eq!(
        primitives::cut_count(&t, "via1", i64::MIN + size + 1),
        Err(past.clone())
    );
    let inverted = Rect::new(0, 0, i64::MIN + size + 1, 10);
    let given = primitives::cuts(&t, "via1", &inverted, "n", Some(-(size + 1)));
    assert_eq!(given.map(|cuts| cuts.len()), Err(past));
}

/// A pitch of 0 stops the columns' count, before the height is read: so a
/// height past 64 bits is never reached, and the refusal is a division by
/// zero, as Python's was (commit 2d39efea3's case, on gf180mcuD's via1).
#[test]
fn a_pitch_of_0_stops_before_the_height_is_read() {
    let t = tech("gf180mcuD");
    let size = primitives::cut_count(&t, "via1", 0).map(|_| ());
    assert_eq!(size, Ok(()));
    let region = Rect::new(-56549, i64::MIN + 26633, -56445, 317685944073812205);
    let found = primitives::cuts(&t, "via1", &region, "n", Some(-260));
    assert_eq!(
        found.map(|cuts| cuts.len()),
        Err(Error::Tech(tech::Error::NoGrid))
    );
}

/// An array of cuts past 64 bits is refused as the rules refuse a length
/// past them, where its arithmetic panicked: a region's width, the width
/// with a space, a pitch, and a cut's place past either edge; and a region
/// far out within them gets its array exactly, the origin's moved there.
#[test]
fn cut_arrays_refuse_past_64_bits_and_hold_within_them() {
    let past: Result<usize> = Err(Error::Tech(tech::Error::Overflow));
    for name in PDKS {
        let t = tech(name);
        let count = |region: Rect, space: Option<i64>| {
            primitives::cuts(&t, "contact", &region, "n", space).map(|cuts| cuts.len())
        };
        let refused = [
            (
                "a width past 64 bits",
                Rect::new(i64::MIN, 0, i64::MAX, 1000),
                None,
            ),
            (
                "the width and a space",
                Rect::new(0, 0, i64::MAX, 1000),
                None,
            ),
            ("a pitch", Rect::new(0, 0, 1000, 1000), Some(i64::MAX)),
            (
                "a cut past the top edge",
                Rect::new(i64::MAX - 20, 0, i64::MAX, 20),
                None,
            ),
            (
                "a cut past the bottom edge",
                Rect::new(i64::MIN, 0, i64::MIN + 20, 20),
                None,
            ),
            (
                "a row past the top edge",
                Rect::new(0, i64::MAX - 20, 20, i64::MAX),
                None,
            ),
        ];
        for (what, region, space) in refused {
            assert_eq!(count(region, space), past, "{name}: {what}");
        }
        assert_eq!(
            primitives::cut_count(&t, "contact", i64::MAX),
            Err(Error::Tech(tech::Error::Overflow)),
            "{name}: a count's length"
        );
        // Far out within 64 bits, by a multiple of the grid.
        let offset = 5 * (1 << 58);
        let region = Rect::new(-1234, -567, 4321, 765);
        let moved = Rect::new(
            region.x0 + offset,
            region.y0 - offset,
            region.x1 + offset,
            region.y1 - offset,
        );
        let at_origin = primitives::cuts(&t, "contact", &region, "n", None).unwrap();
        let far = primitives::cuts(&t, "contact", &moved, "n", None).unwrap();
        assert!(at_origin.len() > 1, "{name}");
        let shifted: Vec<Rect> = at_origin
            .iter()
            .map(|cut| {
                let r = cut.rect;
                Rect::new(r.x0 + offset, r.y0 - offset, r.x1 + offset, r.y1 - offset)
            })
            .collect();
        let found: Vec<Rect> = far.iter().map(|cut| cut.rect).collect();
        assert_eq!(found, shifted, "{name}");
    }
}

#[test]
fn rectangles_refuse_empty_extents_and_keep_odd_sizes() {
    let refused: Result<Rect> = Rect::checked(0, 0, 0, 1500).map_err(Error::from);
    assert_eq!(refused, Err(Error::Empty(Rect::new(0, 0, 0, 1500))));
    assert_eq!(
        refused.unwrap_err().to_string(),
        "empty rectangle (0, 0)-(0, 1.5) um"
    );
    // Odd sizes put the extra nm on the high side.
    assert_eq!(Rect::centered(-3, 0, 5, 4), Ok(Rect::new(-5, -2, 0, 2)));
    assert_eq!(Rect::new(-3, -3, 0, 0).cx(), -2);
    assert_eq!(
        bounding(Vec::new()),
        Err(Error::Value("no rectangles to bound".to_string()))
    );
}

#[test]
fn cut_row_regions_follow_span_halves_and_refuse_unknown_axes() {
    // Flooring -w keeps a symmetric region, so an odd region is a nm wider on the
    // low side than its half; the cuts' pads read it so.
    let sky130 = tech("sky130A");
    let regions = primitives::row_regions(&sky130, "m1", "m2", 2, "x", &Vec::new()).unwrap();
    let (name, region) = &regions[0];
    assert_eq!(name, "via1");
    let via1 = sky130.cut("via1").unwrap();
    let inset = primitives::array_inset(&sky130, "via1", &["m1", "m2"], None).unwrap();
    let w = 2 * via1.size_nm + via1.space_nm + 2 * inset;
    assert_eq!(region.x0, (-w).div_euclid(2));
    assert_eq!(region.x1, w - w / 2);
    assert_eq!(
        primitives::row_regions(&sky130, "m1", "m2", 2, "z", &Vec::new()),
        Err(Error::Tech(tech::Error::Rules(
            "cuts stand along x or y, not 'z'".to_string()
        )))
    );
}

#[test]
fn a_via_s_pads_come_in_the_order_first_padded() {
    for name in PDKS {
        let t = tech(name);
        let shapes = primitives::via(&t, "li", "m3", 0, 0, "a", &Stack::default());
        let shapes = match (name, shapes) {
            // gf180mcuD has no li.
            ("gf180mcuD", Err(Error::Tech(_))) => continue,
            (_, shapes) => shapes.unwrap(),
        };
        let layers: Vec<&str> = shapes.iter().map(|s| s.layer.as_str()).collect();
        assert_eq!(layers, ["mcon", "via1", "via2", "li", "m1", "m2", "m3"]);
    }
}

#[test]
fn a_group_s_regions_alternate_from_its_source() {
    let group = Group {
        device: "m".to_string(),
        d: "d".to_string(),
        g: "g".to_string(),
        s: "s".to_string(),
        b: "b".to_string(),
        polarity: mos::NMOS,
        width: 1000,
        length: 500,
        fingers: 3,
        flipped: false,
        dummy: false,
        matched: false,
        ..Group::default()
    };
    let regions: Vec<&str> = (0..4).map(|i| group.region(i).unwrap()).collect();
    assert_eq!(regions, ["s", "d", "s", "d"]);
    assert_eq!(group.region(-1), Ok("d"));
    assert!(group.region(4).is_err());
    let flipped = Group {
        flipped: true,
        ..group.clone()
    };
    assert_eq!(flipped.region(0), Ok("d"));
    assert!(mos::shares(&group, &flipped, "").unwrap());
    assert!(!mos::shares(&group, &flipped, mos::BREAK).unwrap());
    let wide = Group {
        width: 2000,
        flipped: true,
        ..group.clone()
    };
    assert!(!mos::shares(&group, &wide, "").unwrap());
    assert!(mos::shares(&group, &wide, mos::SHARE).unwrap());
}

#[test]
fn row_marks_format_as_quoted_pairs() {
    let t = tech("sky130A");
    let group = Group {
        device: "m".to_string(),
        d: "d".to_string(),
        g: "g".to_string(),
        s: "s".to_string(),
        b: "b".to_string(),
        polarity: mos::NMOS,
        width: 1000,
        length: 150,
        fingers: 1,
        flipped: false,
        dummy: false,
        matched: false,
        ..Group::default()
    };
    let options = RowOptions {
        marks: vec!["x".to_string()],
        widths: vec![1000],
        ..RowOptions::default()
    };
    assert_eq!(
        mos::mos_row(&t, least_rows(), &[group.clone(), group], &options),
        Err(Error::Mos(
            "a row of 2 groups has 1 marks between them, each one of ('', '~', '/', '.'), not ('x',)"
                .to_string()
        ))
    );
}

#[test]
fn a_matched_top_strap_keeps_room_for_its_first_via_s_pad() {
    // On gf180mcuD a matched group's top strap, m1, keeps its neighbours as
    // far as a first via1's pad at the figure, 0.50 um; sky130A's li and
    // m1 hold their pads, which keep no room beyond them.
    let gf180 = tech("gf180mcuD");
    // The core devices' least length (`device_classes`).
    let length = 280;
    let d = mos::dimensions(&gf180, least_rows(), length).unwrap();
    let m = mos::matched_dimensions(&gf180, least_rows(), &d, length).unwrap();
    assert_eq!(m.room, [("m1".to_string(), 500)]);
    assert_eq!(m.straps, d.straps);
    let sky130 = tech("sky130A");
    let d = mos::dimensions(&sky130, least_rows(), 150).unwrap();
    assert_eq!(d.straps, ["li", "m1"]);
    let widths: Vec<&str> = d.strap_widths.iter().map(|(l, _)| l.as_str()).collect();
    assert_eq!(widths, ["li", "m1"]);
}

#[test]
fn tap_column_extents_format_in_insertion_order() {
    let t = tech("sky130A");
    let reach = vec![("tap".to_string(), (0, 5000))];
    let shapes = mos::tap_column(
        &t,
        least_rows(),
        "ptap",
        "vss",
        0,
        &reach,
        &[(0, 2000), (3000, 5000)],
        TapOptions {
            contact_rows: 1,
            ..TapOptions::default()
        },
    )
    .unwrap();
    let last = shapes.last().unwrap();
    assert_eq!(last.layer, "tap");
    assert_eq!((last.rect.y0, last.rect.y1), (0, 5000));
}

#[test]
fn drawing_values_keep_mapping_order() {
    let mut entries: Vec<(String, i64)> = Vec::new();
    put(&mut entries, "b", 1);
    put(&mut entries, "a", 2);
    put(&mut entries, "b", 3);
    assert_eq!(entries, [("b".to_string(), 3), ("a".to_string(), 2)]);
    assert_eq!(at(&entries, "c"), Err(Error::Key("c".to_string())));
}

#[test]
fn a_row_reports_every_dummy_group_in_its_order() {
    // A dummy group given among the groups is reported by its index, as
    // Python reported its own MOSFET; those that `dummies` draws are made.
    let t = tech("sky130A");
    let group = Group {
        device: "m".to_string(),
        d: "d".to_string(),
        g: "g".to_string(),
        s: "s".to_string(),
        b: "vss".to_string(),
        polarity: mos::NMOS,
        width: 1000,
        length: 150,
        fingers: 2,
        ..Group::default()
    };
    let lead = mos::dummy(&group, "s", 1);
    let options = RowOptions {
        dummies: 1,
        widths: vec![1000],
        ..RowOptions::default()
    };
    let row = mos::mos_row(&t, least_rows(), &[group.clone(), lead.clone()], &options).unwrap();
    assert_eq!(
        row.dummies,
        [
            mos::Dummy::Made(mos::dummy(&group, "s", 1)),
            mos::Dummy::Given(1),
            mos::Dummy::Made(mos::dummy(&lead, "s", 1)),
        ]
    );
    // Dummies at the left end beside dummies alone share no region with a
    // device: Python's KeyError of the end, an int.
    assert_eq!(
        mos::mos_row(&t, least_rows(), &[lead.clone(), group.clone()], &options),
        Err(Error::KeyInt(0))
    );
    // An explicit dummy group with `dummies: 0` draws no outer dummies and
    // reports only the given group's index.
    let explicit_only = mos::mos_row(
        &t,
        least_rows(),
        &[lead, group],
        &RowOptions {
            dummies: 0,
            widths: vec![1000],
            ..RowOptions::default()
        },
    )
    .unwrap();
    assert_eq!(explicit_only.dummies, [mos::Dummy::Given(0)]);
    assert_eq!(explicit_only.fingers, [("m".to_string(), 2)]);
    assert_eq!(row.fingers, [("m".to_string(), 2)]);
}

#[test]
fn a_break_reads_neither_group() {
    let unread = || -> std::result::Result<String, Error> { panic!("an end read past a break") };
    let unmeasured = || -> std::result::Result<i64, Error> { panic!("a width read") };
    let end =
        |net: &'static str| move || -> std::result::Result<String, Error> { Ok(net.to_string()) };
    assert_eq!(
        mos::shares_lazily(mos::BREAK, unread, unread, unmeasured, unmeasured),
        Ok(false)
    );
    // No width where the mark asks none, or where the ends face other nets.
    assert_eq!(
        mos::shares_lazily(mos::SHARE, end("s"), end("s"), unmeasured, unmeasured),
        Ok(true)
    );
    assert_eq!(
        mos::shares_lazily("", end("s"), end("d"), unmeasured, unmeasured),
        Ok(false)
    );
    // A width is read where the ends face one net and no mark is given: its
    // error is the call's.
    let refused = || -> std::result::Result<i64, Error> { Err(Error::Value("no width".into())) };
    assert_eq!(
        mos::shares_lazily("", end("s"), end("s"), refused, unmeasured),
        Err(Error::Value("no width".into()))
    );
    // A group of no regions shares nothing past a break, and else is
    // Python's IndexError of its regions.
    let empty = Group {
        fingers: -1,
        ..Group::default()
    };
    assert_eq!(mos::shares(&empty, &empty, mos::BREAK), Ok(false));
    assert_eq!(
        mos::shares(&empty, &empty, "").map_err(|e| e.to_string()),
        Err("list index out of range".to_string())
    );
}

#[test]
fn facing_ends_share_by_their_widths_unless_marked() {
    // One finger each: a group's drain faces its flipped image's drain; a
    // group faces itself on two nets; a wider neighbour shares only where
    // the mark asks it to.
    let a = Group {
        device: "a".to_string(),
        d: "d".to_string(),
        g: "g".to_string(),
        s: "s".to_string(),
        b: "vss".to_string(),
        polarity: mos::NMOS,
        width: 1000,
        length: 500,
        fingers: 1,
        ..Group::default()
    };
    let wide = Group {
        device: "b".to_string(),
        width: 2000,
        flipped: true,
        ..a.clone()
    };
    assert!(mos::shares(&a, &a.flip(), "").unwrap());
    assert!(!mos::shares(&a, &a, "").unwrap());
    assert!(!mos::shares(&a, &wide, "").unwrap());
    assert!(mos::shares(&a, &wide, mos::SHARE).unwrap());
}

// Tap rows and matched groups.

/// A tap row of `kind` on `net` from `x0` to `x1`, of `contact_rows` rows
/// of contacts, every other option at mos.py's default.
fn tap(t: &Tech, x0: i64, x1: i64, contact_rows: i64) -> mos::Row {
    mos::tap_row(
        t,
        least_rows(),
        "ptap",
        "vss",
        x0,
        x1,
        TapOptions {
            contact_rows,
            ..TapOptions::default()
        },
    )
    .unwrap()
}

/// The rectangles of `row`'s shapes on `layer`.
fn on(row: &mos::Row, layer: &str) -> Vec<Rect> {
    row.shapes
        .iter()
        .filter(|s| s.layer == layer)
        .map(|s| s.rect)
        .collect()
}

/// sky130A's inverter's tap, 0.68 um long, one licon, whose li and m1
/// strips have room for two mcons, not the one over its licon (mos.rs's
/// `strap_stack`, which runs the straps from end to end of the tap before
/// it draws the cuts between them).
#[test]
fn a_tap_one_contact_long_gets_two_mcons() {
    let t = tech("sky130A");
    let row = tap(&t, -340, 340, 1);
    assert_eq!(on(&row, "contact").len(), 1);
    assert_eq!(on(&row, "mcon").len(), 2);
}

/// A tap whose strips hold no more mcons, within both by their enclosures,
/// than its contacts' li holds keeps those over its contacts: sky130A's
/// tap 2.0 um long, five licons, holds five either way, and one 2.79 um
/// long, eight licons, whose li holds eight, its m1 reaching 10 nm past the
/// tap's ends, where the strips hold seven within m1's end enclosure.
#[test]
fn a_tap_s_strips_without_room_keep_the_cuts_over_its_contacts() {
    let t = tech("sky130A");
    for (half, held, past) in [(1000, 5, 0), (1395, 8, 10)] {
        let row = tap(&t, -half, half, 1);
        let at = format!("{} nm", 2 * half);
        let rail = row.rail.unwrap();
        assert_eq!((rail.x0, rail.x1), (-half - past, half + past), "{at}");
        let contacts: Vec<Shape> = row
            .shapes
            .iter()
            .filter(|s| s.layer == "contact")
            .cloned()
            .collect();
        let li = primitives::enclose(&t, "li", &contacts, Some(true), true).unwrap();
        let over: Vec<Rect> = primitives::cuts(&t, "mcon", &li, "vss", None)
            .unwrap()
            .into_iter()
            .map(|s| s.rect)
            .collect();
        assert_eq!(over.len(), held, "{at}");
        assert_eq!(on(&row, "mcon"), over, "{at}");
    }
}

/// At every length up to 5 um, each mcon is within the li strip and the m1
/// rail by their enclosures of it, its ends along the tap, and there are
/// at least as many as fit along them, or the stack's over the contacts
/// where it put more.
#[test]
fn each_mcon_is_within_both_strips() {
    let t = tech("sky130A");
    let m1 = t.enclosure("m1", "mcon").unwrap();
    let ends = ["li", "m1"]
        .iter()
        .map(|layer| t.enclosure(layer, "mcon").unwrap().ends)
        .max()
        .unwrap();
    for half in (340..2500).step_by(35) {
        let row = tap(&t, -half, half, 1);
        let at = format!("{} nm", 2 * half);
        let (li, rail) = match (&on(&row, "li")[..], &on(&row, "m1")[..]) {
            ([li], [rail]) => (*li, *rail),
            found => panic!("{at}: one li strip and one rail, {found:?}"),
        };
        let cuts = on(&row, "mcon");
        for cut in &cuts {
            assert!(li.contains(cut), "{at}: {cut:?}");
            assert!(cut.x0 - rail.x0 >= ends, "{at}: {cut:?}");
            assert!(rail.x1 - cut.x1 >= ends, "{at}: {cut:?}");
            assert!(cut.y0 - rail.y0 >= m1.sides, "{at}: {cut:?}");
            assert!(rail.y1 - cut.y1 >= m1.sides, "{at}: {cut:?}");
        }
        let room = t.snap_down(li.x1.min(rail.x1) - ends).unwrap()
            - t.snap_up(li.x0.max(rail.x0) + ends).unwrap();
        let fit = primitives::cut_count(&t, "mcon", room).unwrap();
        assert!(i64::try_from(cuts.len()).unwrap() >= fit, "{at}");
    }
}

/// sky130A's tap 0.70 um long, three rows of licons, whose stack puts two
/// rows of mcons over its contacts, one each: its strips hold two a row,
/// four, as many as fit between them by their enclosures, where comparing
/// one row's room with every row's cuts kept the stack's two.
#[test]
fn a_short_tap_of_three_rows_gets_every_mcon_that_fits() {
    let t = tech("sky130A");
    let row = tap(&t, -350, 350, 3);
    let cuts = on(&row, "mcon");
    let rows: std::collections::BTreeSet<i64> = cuts.iter().map(|c| c.y0).collect();
    assert_eq!(rows.len(), 2);
    assert_eq!(cuts.len(), 4);
    let (li, rail) = match (&on(&row, "li")[..], &on(&row, "m1")[..]) {
        ([li], [rail]) => (*li, *rail),
        found => panic!("one li strip and one rail, {found:?}"),
    };
    let m1 = t.enclosure("m1", "mcon").unwrap();
    for cut in &cuts {
        assert!(li.contains(cut), "{cut:?}");
        assert!(
            rail.grown(-m1.sides, -m1.sides).unwrap().contains(cut),
            "{cut:?}"
        );
    }
}

/// On gf180mcuD, four rows on a tap 1.80 um long, whose contacts fit four
/// columns at CO.2a's 0.25 um and three at CO.2b's 0.28 um, are three
/// columns at 0.25 um, no array, the tap 1.77 um tall, where three at 0.28
/// um would take 1.86 um; on a tap 2.0 um long, four columns at 0.28 um,
/// an array; three rows always keep 0.25 um.
#[test]
fn four_rows_are_an_array_only_where_its_columns_fit() {
    let t = tech("gf180mcuD");
    let cut = t.cut("contact").unwrap().clone();
    for (half, rows, space, columns, height) in [
        (900, 4, cut.space_nm, 3, 1770),
        (1000, 4, cut.array_space_nm, 4, 1860),
        (1000, 3, cut.space_nm, 4, 1300),
    ] {
        let at = format!("{} nm, {rows} rows", 2 * half);
        let row = tap(&t, -half, half, rows);
        let contacts = on(&row, "contact");
        let xs: Vec<i64> = contacts
            .iter()
            .map(|c| c.x0)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        let ys: Vec<i64> = contacts
            .iter()
            .map(|c| c.y0)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        assert_eq!((xs.len(), ys.len() as i64), (columns, rows), "{at}");
        assert_eq!(xs[1] - xs[0], cut.size_nm + space, "{at}");
        assert_eq!(ys[1] - ys[0], cut.size_nm + space, "{at}");
        assert_eq!(row.active.height(), height, "{at}");
    }
}

/// A group of `fingers` fingers 1 um wide of a core NMOS of `length`, its
/// source on `s`, drain on `d` and gate on `g`, as rows/testing.py's
/// `mosfet` makes its MOSFET.
fn matched_group(
    device: &str,
    (s, d, g): (&str, &str, &str),
    fingers: i64,
    length: i64,
    matched: bool,
) -> Group {
    Group {
        device: device.to_string(),
        d: d.to_string(),
        g: g.to_string(),
        s: s.to_string(),
        b: "vss".to_string(),
        cell: "nfet".to_string(),
        device_class: "core".to_string(),
        polarity: mos::NMOS,
        width: 1000,
        length,
        fingers,
        flipped: false,
        dummy: false,
        matched,
    }
}

/// How far the row's `layer` of `net` reaches past `cut` on its narrowest
/// side, each side measured where one shape covers it whole, as the rows
/// draw a pad over each run of contacts.
fn enclosure(cut: &Rect, shapes: &[Shape], layer: &str, net: &str) -> i64 {
    shapes
        .iter()
        .filter(|s| s.layer == layer && s.net == net && s.rect.contains(cut))
        .map(|s| {
            let r = s.rect;
            (cut.x0 - r.x0)
                .min(r.x1 - cut.x1)
                .min(cut.y0 - r.y0)
                .min(r.y1 - cut.y1)
        })
        .max()
        .unwrap_or(0)
}

fn row_of(t: &Tech, groups: &[Group]) -> mos::Row {
    let options = RowOptions {
        widths: vec![1000],
        ..RowOptions::default()
    };
    mos::mos_row(t, least_rows(), groups, &options).unwrap()
}

/// On gf180mcuD, whose CO.6iii asks for 0.12 um of Metal1 around a
/// contact, a matched group's sources', drains' and gates' contacts have
/// it, also a region that it shares with an unmatched group; that group's
/// own region and head keep the least that DRC allows, and the groups that
/// don't share diffusion stand far enough apart for the matched straps.
///
/// The Python test that this ports stated this case after its
/// `unittest.main()`, so that it never ran, and its matched group, unflipped, ended on a, where
/// the unmatched group began on b: the groups shared no region, and the
/// unmatched group's own b, drawn as an unmatched group's, failed it. Here
/// the matched group is flipped, so that the two share b, as the case
/// says.
#[test]
fn a_matched_group_s_contacts_are_enclosed_by_the_figure() {
    let t = tech("gf180mcuD");
    let figure = t.matched_enclosure("m1", "contact").unwrap();
    assert_eq!(figure, 120);
    // The core devices' least length.
    let length = 280;
    let matched = matched_group("M1", ("a", "b", "g1"), 2, length, true);
    let plain = matched_group("M2", ("b", "c", "g2"), 1, length, false);
    let flipped = Group {
        flipped: true,
        ..matched.clone()
    };
    assert!(mos::shares(&flipped, &plain, "").unwrap());
    let drawn = row_of(&t, &[flipped, plain]);
    for shape in drawn.shapes.iter().filter(|s| s.layer == "contact") {
        let reach = enclosure(&shape.rect, &drawn.shapes, "m1", &shape.net);
        let at = format!("{} at {:?}", shape.net, shape.rect);
        if ["a", "b", "g1"].contains(&shape.net.as_str()) {
            assert!(reach >= figure, "{at}");
        } else {
            assert!(reach < figure, "{at}");
        }
    }
    let other = matched_group("M3", ("x", "y", "g3"), 1, length, true);
    let apart = row_of(&t, &[matched, other]);
    let mut m1: Vec<Rect> = apart
        .shapes
        .iter()
        .filter(|s| s.layer == "m1" && (s.net == "b" || s.net == "x"))
        .map(|s| s.rect)
        .collect();
    m1.sort_by_key(|r| r.x0);
    let gaps: Vec<i64> = m1
        .windows(2)
        .filter(|pair| pair[1].x0 > pair[0].x1)
        .map(|pair| pair[1].x0 - pair[0].x1)
        .collect();
    assert!(gaps.iter().min().unwrap() >= &t.space("m1", None).unwrap());
}

/// A PDK that answers the hazard unchecked holds no figure: a matched
/// group draws the same shapes as an unmatched one.
///
/// The Python test that this ports stated this case after its
/// `unittest.main()`, so that it never ran, of sky130A, which has since held a figure (li over
/// its mcons, 0.12 um); here sky130A's answer is unchecked.
#[test]
fn a_pdk_that_holds_no_figure_draws_them_as_any_other_s() {
    let mut pdk = descriptor("sky130A");
    pdk.signoff
        .get_or_insert_default()
        .matched_cuts
        .get_or_insert_default()
        .answer = Some(pdk_rust_proto::ledare::matched_cuts::Answer::Unchecked(
        Box::new(pdk_rust_proto::ledare::Unchecked {
            reason: "a test's".to_string(),
            ..Default::default()
        }),
    ));
    let t = Tech::new(pdk).unwrap();
    assert!(!t.holds_matched_cuts().unwrap());
    // The core devices' least length.
    let length = 150;
    let matched = matched_group("M1", ("a", "b", "g"), 2, length, true);
    let plain = matched_group("M1", ("a", "b", "g"), 2, length, false);
    assert_eq!(row_of(&t, &[matched]).shapes, row_of(&t, &[plain]).shapes);
}

#[test]
fn a_tap_of_rows_of_contacts_past_any_layout_is_refused() {
    // A count of rows that a declaration may state, whose span would pass
    // 64 bits, or 2^53 nm: refused in the tap's words, where the crate's
    // overflow checks panicked.
    for name in PDKS {
        let t = tech(name);
        for contact_rows in [1 << 62, 1 << 50] {
            let found = mos::tap_row(
                &t,
                least_rows(),
                "ptap",
                "vss",
                -340,
                340,
                TapOptions {
                    contact_rows,
                    ..TapOptions::default()
                },
            );
            assert_eq!(
                found.err(),
                Some(Error::Mos(format!(
                    "tap vss: {contact_rows} rows of contacts span more than 2^53 nm, beyond any \
                     layout; a tap has a few"
                ))),
                "{name}"
            );
        }
    }
}

/// The least distance between two rectangles, 0 where they touch or
/// overlap.
fn distance(a: &Rect, b: &Rect) -> f64 {
    let dx = (b.x0 - a.x1).max(a.x0 - b.x1).max(0) as f64;
    let dy = (b.y0 - a.y1).max(a.y0 - b.y1).max(0) as f64;
    (dx * dx + dy * dy).sqrt()
}

#[test]
fn a_butted_matched_ends_straps_keep_their_space_across_its_gate() {
    // The left half of a matched pair's row, M3 | M4 about an axis that
    // its sources share, two fingers on vss, its body, and outn, butted at
    // its outer end, as cut_paired's load would be (ledare/tests/
    // subcell_test): the region between the butted tap and the end gate
    // holds its contacts' column as far from the gate as the matched
    // group's own end would, so that its straps' pads keep the layer's
    // space from the drain's across the gate. At the tap's own figures
    // from the gate, sky130A's li pad stood 65 nm past the region's
    // diffusion, 95 nm from the drain's (li.3). Unmatched, the tap's
    // figures hold the pads alike. The same group as a whole row, no half
    // of a mirrored one, ends on its bulk at both ends, each butted, its
    // right end drawn by the row's right end.
    for name in PDKS {
        let t = tech(name);
        let length = if name == "sky130A" { 150 } else { 280 };
        for (matched, axis, taps) in [
            (true, Some("shared"), 1),
            (false, Some("shared"), 1),
            (true, None, 2),
            (false, None, 2),
        ] {
            let group = Group {
                device: "M3".to_string(),
                d: "outn".to_string(),
                g: "bias".to_string(),
                s: "vss".to_string(),
                b: "vss".to_string(),
                polarity: mos::NMOS,
                width: if name == "sky130A" { 840 } else { 1120 },
                length,
                fingers: 2,
                flipped: false,
                dummy: false,
                matched,
                ..Group::default()
            };
            let options = RowOptions {
                axis: axis.map(str::to_string),
                butted: true,
                widths: vec![group.width],
                ..RowOptions::default()
            };
            let row = mos::mos_row(&t, least_rows(), std::slice::from_ref(&group), &options)
                .unwrap_or_else(|e| panic!("{name}: {e:?}"));
            assert_eq!(row.butts.len(), taps, "{name}, axis {axis:?}");
            let d = mos::dimensions(&t, least_rows(), length).unwrap();
            for layer in &d.straps {
                let space = t.space(layer, None).unwrap() as f64;
                let shapes: Vec<&Shape> = row.shapes.iter().filter(|s| &s.layer == layer).collect();
                for (k, a) in shapes.iter().enumerate() {
                    for b in &shapes[k + 1..] {
                        if a.net != b.net && !a.net.is_empty() && !b.net.is_empty() {
                            assert!(
                                distance(&a.rect, &b.rect) >= space,
                                "{name}, matched {matched}, axis {axis:?}: {layer} of {} at \
                                 {:?} and of {} at {:?} are nearer than {space} nm",
                                a.net,
                                a.rect,
                                b.net,
                                b.rect
                            );
                        }
                    }
                }
            }
        }
    }
}

/// The old primitives_test.py's toy PDK, of round numbers: cuts 60 nm with
/// 70 nm between them (a pitch of 130), enclosed by m1 by 10 on the sides
/// and 30 at the ends, and m1 50 nm wide and 20000 nm2 at least.
fn toy() -> Tech {
    use buffa::MessageField;
    use pdk_rust_proto::ledare::{Cut, GdsLayer, Layer, LayoutRules, Rule};
    let layer = |name: &str, gds: i32, min_width_nm: i64, min_area_nm2: i64| Layer {
        name: name.into(),
        gds: MessageField::some(GdsLayer {
            layer: gds,
            ..Default::default()
        }),
        min_width_nm,
        min_area_nm2,
        ..Default::default()
    };
    let rule = |layer: &str, other: &str, enclosure: i64, end: Option<i64>| Rule {
        layer: layer.into(),
        other: other.into(),
        enclosure_nm: Some(enclosure),
        end_enclosure_nm: end,
        ..Default::default()
    };
    Tech::new(Pdk {
        name: "toy".into(),
        grid_nm: 5,
        layout: MessageField::some(LayoutRules {
            layers: vec![
                layer("m1", 1, 50, 20000),
                layer("m2", 3, 150, 0),
                layer("via1", 2, 0, 0),
            ],
            cuts: vec![Cut {
                name: "via1".into(),
                below: vec!["m1".into()],
                above: "m2".into(),
                size_nm: 60,
                space_nm: 70,
                ..Default::default()
            }],
            rules: vec![
                rule("m1", "via1", 10, Some(30)),
                rule("m2", "via1", 20, None),
            ],
            metals: vec!["m1".into(), "m2".into()],
            ..Default::default()
        }),
        ..Default::default()
    })
    .expect("the toy's rules")
}

#[test]
fn a_row_of_cuts_holds_as_many_as_fit_and_one_at_least() {
    // The old primitives_test.py's `CutsTest.test_count`, on the toy: a
    // row holds a cut per pitch, 130 nm, of its length and a space, and
    // one where none fits.
    let t = toy();
    for (length, count) in [
        (0, 1),
        (59, 1),
        (60, 1),
        (189, 1),
        (190, 2),
        (319, 2),
        (320, 3),
    ] {
        assert_eq!(
            primitives::cut_count(&t, "via1", length),
            Ok(count),
            "{length}"
        );
    }
}

#[test]
fn a_toys_row_and_pad_past_64_bits_are_refused() {
    // The old primitives_test.py's `CutsTest`, its rows of cuts and pads
    // past 64 bits: a row's length, and a pad grown past them.
    let t = toy();
    let past = || Error::Tech(tech::Error::Overflow);
    assert_eq!(primitives::cut_count(&t, "via1", i64::MAX), Err(past()));
    let edge = Rect::new(i64::MAX - 10, 0, i64::MAX, 10);
    assert_eq!(
        primitives::at_least(&t, "m1", &edge, true, true),
        Err(past())
    );
}

#[test]
fn a_pad_grows_symmetrically_and_on_the_grid() {
    // The old primitives_test.py's `EncloseTest.test_growth_is_symmetric_and_on_the_grid`:
    // 20000 / 80 = 250 is 130 more than 120: 65 on each side.
    let t = toy();
    for rect in [
        Rect::new(0, 0, 3, 3),
        Rect::new(0, 0, 120, 80),
        Rect::new(5, 5, 26, 71),
    ] {
        let grown = primitives::at_least(&t, "m1", &rect, true, true).expect("grown");
        assert_eq!(rect.x0 - grown.x0, grown.x1 - rect.x1, "{rect:?}");
        assert_eq!(rect.y0 - grown.y0, grown.y1 - rect.y1, "{rect:?}");
        assert_eq!((rect.x0 - grown.x0) % 5, 0, "{rect:?}");
        assert_eq!((rect.y0 - grown.y0) % 5, 0, "{rect:?}");
        let (width, height) = (grown.x1 - grown.x0, grown.y1 - grown.y0);
        assert!(width.min(height) >= 50, "{rect:?}: {grown:?}");
        assert!(width * height >= 20000, "{rect:?}: {grown:?}");
    }
    assert_eq!(
        primitives::at_least(&t, "m1", &Rect::new(0, 0, 120, 80), true, true),
        Ok(Rect::new(-65, 0, 185, 80))
    );
}

/// The old core_extension_test.py's toy PDK: a grid of 5 nm and one layer,
/// m1, at least 100 nm wide.
fn extension_toy() -> Tech {
    use buffa::MessageField;
    use pdk_rust_proto::ledare::{Layer, LayoutRules};
    Tech::new(Pdk {
        name: "toy".into(),
        grid_nm: 5,
        layout: MessageField::some(LayoutRules {
            layers: vec![Layer {
                name: "m1".into(),
                min_width_nm: 100,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    })
    .expect("the toy's rules")
}

#[test]
fn a_toys_pad_grows_and_its_row_and_tap_are_refused_in_the_rules_words() {
    // The old core_extension_test.py's
    // `test_a_drawing_reads_a_rect_by_its_attributes` and
    // `test_a_drawing_s_errors_are_the_callers`, of the bindings `at_least`,
    // `cut_count` and `tap_row`: a 10 nm square grown to m1's least width, a
    // whole grid step a side, without area; a row of a cut that the toy
    // hasn't; and a tap of no rows of contacts.
    let t = extension_toy();
    assert_eq!(
        primitives::at_least(&t, "m1", &Rect::new(0, 0, 10, 10), true, false),
        Ok(Rect::new(-45, -45, 55, 55))
    );
    assert_eq!(
        primitives::cut_count(&t, "via1", 1000),
        Err(Error::Tech(tech::Error::Rules(
            "toy has no cut layer 'via1'".to_string()
        )))
    );
    let tapped = mos::tap_row(
        &t,
        least_rows(),
        "ptap",
        "vss",
        0,
        1000,
        TapOptions {
            contact_rows: 0,
            ..TapOptions::default()
        },
    );
    assert_eq!(
        tapped.map(|row| row.shapes.len()),
        Err(Error::Mos(
            "tap vss: 0 rows of contacts; a tap has one or more".to_string()
        ))
    );
}

#[test]
fn a_flipped_group_is_itself_turned_the_other_way() {
    // The old mirrored_test.py's cases of `Group.flip`'s copy, its Python
    // (mos.py's `dataclasses.replace(self, flipped=not self.flipped)`) gone:
    // groups of every field's values that a copy of the whole group keeps,
    // fingers, turning, dummy and matched, of MOSFETs of either polarity,
    // each flipped the same group turned the other way.
    let flags = [false, true];
    let mut cases = 0;
    // circuit.proto's NMOS and PMOS.
    for polarity in [mos::NMOS, 2] {
        for fingers in 0..3 {
            for flipped in flags {
                for dummy in flags {
                    for matched in flags {
                        let group = Group {
                            device: "M1".into(),
                            d: "d".into(),
                            g: "g".into(),
                            s: "s".into(),
                            b: "b".into(),
                            cell: "nfet".into(),
                            device_class: "core".into(),
                            polarity,
                            width: 1000,
                            length: 150,
                            fingers,
                            flipped,
                            dummy,
                            matched,
                        };
                        let expected = Group {
                            flipped: !flipped,
                            ..group.clone()
                        };
                        assert_eq!(group.flip(), expected, "{group:?}");
                        cases += 1;
                    }
                }
            }
        }
    }
    assert_eq!(cases, 48);
}

/// The cases that mirrored_test.py held `Row::extent` and `Drawing::bbox`
/// to while their Python lived (proposals/cpython_shaped_helpers.md, step
/// 5), each made as the Python's generators made it, its answer held to an
/// oracle: the rectangles' bounding box, in 128 bits, as Python's ints
/// hold them past 64 bits' ends, and the Python's words of no rectangles.
/// A few dozen of the Python's own answers, recorded at a150faf0e by
/// ledare/layout/record_mirrored_cases.py, are held as anchors, each case
/// written as the record writes it; every oracle agreed with the whole
/// record, 52,684 cases, once, before it went.
mod mirrored_cases {
    use super::super::{Rect, Shape, mos, passives};
    use std::collections::HashMap;

    /// Recorded cases: each copy's path, a case's inputs and the Python's
    /// answer, as the record wrote them.
    const ANCHORS: &[(&str, &str, &str)] = &[
        // devices::mos::Row::extent: 28 of 50016.
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(0, 0, 1, 1), 'nmos', []),)"#,
            r#"(0, 0, 1, 1)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(0, 0, 1, 1), 'nmos', [Rect(0, 0, 1, 1)]),)"#,
            r#"(0, 0, 1, 1)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(0, 0, 1, 1), 'nmos', [Rect(0, 1, 1, 3)]),)"#,
            r#"(0, 0, 1, 3)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(0, 0, 1, 1), 'nmos', [Rect(0, 0, 2, 3)]),)"#,
            r#"(0, 0, 2, 3)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(0, 0, 2, 3), 'nmos', [Rect(0, 0, 3, 1), Rect(1, 0, 2, 3)]),)"#,
            r#"(0, 0, 3, 3)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(0, 2, 3, 3), 'nmos', [Rect(0, 1, 1, 3), Rect(0, 0, 2, 3)]),)"#,
            r#"(0, 0, 3, 3)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(1, 0, 3, 3), 'nmos', [Rect(0, 0, 3, 1)]),)"#,
            r#"(0, 0, 3, 3)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(2, 2, 3, 3), 'nmos', [Rect(1, 1, 3, 3), Rect(2, 0, 3, 3)]),)"#,
            r#"(1, 0, 3, 3)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(-9223372036854775808, -9223372036854775808, -9223372036854775807, -9223372036854775807), 'pmos', [Rect(-9223372036854775808, -9223372036854775808, -9223372036854775807, -9223372036854775807)]),)"#,
            r#"(-9223372036854775808, -9223372036854775808, -9223372036854775807, -9223372036854775807)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(-9223372036854775808, -9223372036854775808, -9223372036854775807, -9223372036854775807), 'pmos', [Rect(-9223372036854775808, -9223372036854775808, -9223372036854775807, 9223372036854775807)]),)"#,
            r#"(-9223372036854775808, -9223372036854775808, -9223372036854775807, 9223372036854775807)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(-9223372036854775808, -9223372036854775808, -9223372036854775807, -9223372036854775807), 'pmos', [Rect(-9223372036854775808, -9223372036854775807, -9223372036854775807, 9223372036854775807)]),)"#,
            r#"(-9223372036854775808, -9223372036854775808, -9223372036854775807, 9223372036854775807)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(-9223372036854775808, -9223372036854775808, -9223372036854775807, -9223372036854775807), 'pmos', [Rect(-9223372036854775808, -1, -9223372036854775807, 0)]),)"#,
            r#"(-9223372036854775808, -9223372036854775808, -9223372036854775807, 0)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(-9223372036854775808, -9223372036854775808, -9223372036854775807, 9007199254740993), 'pmos', [Rect(1, 9007199254740993, 9007199254740993, 9223372036854775806)]),)"#,
            r#"(-9223372036854775808, -9223372036854775808, 9007199254740993, 9223372036854775806)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(-9223372036854775808, -9007199254740993, -9007199254740993, 9223372036854775806), 'pmos', [Rect(0, -9223372036854775808, 9223372036854775806, 9223372036854775807)]),)"#,
            r#"(-9223372036854775808, -9223372036854775808, 9223372036854775806, 9223372036854775807)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(-9223372036854775808, -9007199254740993, 1, 0), 'pmos', [Rect(-9007199254740993, 9007199254740993, 0, 9223372036854775806)]),)"#,
            r#"(-9223372036854775808, -9007199254740993, 1, 9223372036854775806)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(-9223372036854775808, -9223372036854775807, 9223372036854775807, 9223372036854775806), 'pmos', [Rect(-9223372036854775808, -9007199254740993, 9007199254740993, 0)]),)"#,
            r#"(-9223372036854775808, -9223372036854775807, 9223372036854775807, 9223372036854775806)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(-9223372036854775807, -9223372036854775808, 0, 9007199254740993), 'pmos', [Rect(1, -9223372036854775808, 9007199254740993, 9007199254740993)]),)"#,
            r#"(-9223372036854775807, -9223372036854775808, 9007199254740993, 9007199254740993)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(-9223372036854775807, -9223372036854775808, 9223372036854775806, -1), 'pmos', [Rect(-9007199254740993, 1, 9007199254740993, 9223372036854775806)]),)"#,
            r#"(-9223372036854775807, -9223372036854775808, 9223372036854775806, 9223372036854775806)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(-9007199254740993, 9223372036854775806, -1, 9223372036854775807), 'pmos', [Rect(-9223372036854775808, -9223372036854775807, 9223372036854775807, 9223372036854775807)]),)"#,
            r#"(-9223372036854775808, -9223372036854775807, 9223372036854775807, 9223372036854775807)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(-9007199254740993, 0, 9007199254740993, 9007199254740993), 'pmos', [Rect(1, -9223372036854775808, 9223372036854775807, 0)]),)"#,
            r#"(-9007199254740993, -9223372036854775808, 9223372036854775807, 9007199254740993)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(-1, -1, 0, 9223372036854775806), 'pmos', [Rect(-9007199254740993, -1, 9223372036854775807, 1)]),)"#,
            r#"(-9007199254740993, -1, 9223372036854775807, 9223372036854775806)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(-1, -1, 9223372036854775806, 0), 'pmos', [Rect(-9223372036854775807, -9223372036854775807, -1, 9007199254740993)]),)"#,
            r#"(-9223372036854775807, -9223372036854775807, 9223372036854775806, 9007199254740993)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(0, -9223372036854775807, 9007199254740993, 9223372036854775806), 'pmos', [Rect(9007199254740993, -9223372036854775808, 9223372036854775807, -9007199254740993)]),)"#,
            r#"(0, -9223372036854775808, 9223372036854775807, 9223372036854775806)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(1, -9223372036854775807, 9007199254740993, 0), 'pmos', [Rect(-1, -9007199254740993, 1, 9223372036854775807)]),)"#,
            r#"(-1, -9223372036854775807, 9007199254740993, 9223372036854775807)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(9007199254740993, -9223372036854775808, 9223372036854775806, 9223372036854775807), 'pmos', [Rect(-9223372036854775807, -9223372036854775807, 1, 0)]),)"#,
            r#"(-9223372036854775807, -9223372036854775808, 9223372036854775806, 9223372036854775807)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(9007199254740993, -1, 9223372036854775807, 0), 'pmos', [Rect(-9223372036854775807, 0, -9007199254740993, 9007199254740993)]),)"#,
            r#"(-9223372036854775807, -1, 9223372036854775807, 9007199254740993)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(9223372036854775806, 9223372036854775806, 9223372036854775807, 9223372036854775807), 'pmos', [Rect(9007199254740993, -1, 9223372036854775807, 1)]),)"#,
            r#"(9007199254740993, -1, 9223372036854775807, 9223372036854775807)"#,
        ),
        (
            "devices::mos::Row::extent",
            r#"(Row(Rect(9223372036854775806, 9223372036854775806, 9223372036854775807, 9223372036854775807), 'pmos', [Rect(9223372036854775806, 9223372036854775806, 9223372036854775807, 9223372036854775807)]),)"#,
            r#"(9223372036854775806, 9223372036854775806, 9223372036854775807, 9223372036854775807)"#,
        ),
        // devices::passives::Drawing::bbox: 26 of 2668.
        (
            "devices::passives::Drawing::bbox",
            r#"(Drawing([]),)"#,
            r#"(None, 'no rectangles to bound')"#,
        ),
        (
            "devices::passives::Drawing::bbox",
            r#"(Drawing([Rect(0, 0, 1, 1)]),)"#,
            r#"((0, 0, 1, 1), None)"#,
        ),
        (
            "devices::passives::Drawing::bbox",
            r#"(Drawing([Rect(0, 0, 1, 2)]),)"#,
            r#"((0, 0, 1, 2), None)"#,
        ),
        (
            "devices::passives::Drawing::bbox",
            r#"(Drawing([Rect(0, 0, 1, 3)]),)"#,
            r#"((0, 0, 1, 3), None)"#,
        ),
        (
            "devices::passives::Drawing::bbox",
            r#"(Drawing([Rect(0, 1, 1, 2)]),)"#,
            r#"((0, 1, 1, 2), None)"#,
        ),
        (
            "devices::passives::Drawing::bbox",
            r#"(Drawing([Rect(0, 1, 1, 3)]),)"#,
            r#"((0, 1, 1, 3), None)"#,
        ),
        (
            "devices::passives::Drawing::bbox",
            r#"(Drawing([Rect(0, 1, 1, 2), Rect(0, 2, 1, 3)]),)"#,
            r#"((0, 1, 1, 3), None)"#,
        ),
        (
            "devices::passives::Drawing::bbox",
            r#"(Drawing([Rect(0, 0, 2, 2), Rect(1, 1, 3, 3)]),)"#,
            r#"((0, 0, 3, 3), None)"#,
        ),
        (
            "devices::passives::Drawing::bbox",
            r#"(Drawing([Rect(0, 0, 3, 2), Rect(1, 1, 2, 2)]),)"#,
            r#"((0, 0, 3, 2), None)"#,
        ),
        (
            "devices::passives::Drawing::bbox",
            r#"(Drawing([Rect(1, 0, 2, 3), Rect(2, 2, 3, 3)]),)"#,
            r#"((1, 0, 3, 3), None)"#,
        ),
        (
            "devices::passives::Drawing::bbox",
            r#"(Drawing([Rect(0, 0, 1, 1), Rect(0, 0, 1, 3), Rect(0, 1, 1, 3)]),)"#,
            r#"((0, 0, 1, 3), None)"#,
        ),
        (
            "devices::passives::Drawing::bbox",
            r#"(Drawing([Rect(0, 0, 1, 1), Rect(0, 0, 2, 1), Rect(1, 1, 2, 3)]),)"#,
            r#"((0, 0, 2, 3), None)"#,
        ),
        (
            "devices::passives::Drawing::bbox",
            r#"(Drawing([Rect(0, 0, 1, 1), Rect(0, 2, 2, 3), Rect(2, 1, 3, 2)]),)"#,
            r#"((0, 0, 3, 3), None)"#,
        ),
        (
            "devices::passives::Drawing::bbox",
            r#"(Drawing([Rect(0, 0, 1, 1), Rect(1, 0, 2, 1), Rect(2, 1, 3, 2)]),)"#,
            r#"((0, 0, 3, 2), None)"#,
        ),
        (
            "devices::passives::Drawing::bbox",
            r#"(Drawing([Rect(0, 0, 1, 2), Rect(0, 0, 1, 3), Rect(0, 1, 1, 3)]),)"#,
            r#"((0, 0, 1, 3), None)"#,
        ),
        (
            "devices::passives::Drawing::bbox",
            r#"(Drawing([Rect(0, 0, 1, 2), Rect(0, 0, 2, 1), Rect(1, 2, 2, 3)]),)"#,
            r#"((0, 0, 2, 3), None)"#,
        ),
        (
            "devices::passives::Drawing::bbox",
            r#"(Drawing([Rect(0, 0, 1, 2), Rect(0, 2, 2, 3), Rect(2, 1, 3, 2)]),)"#,
            r#"((0, 0, 3, 3), None)"#,
        ),
        (
            "devices::passives::Drawing::bbox",
            r#"(Drawing([Rect(0, 0, 1, 2), Rect(1, 0, 2, 1), Rect(2, 1, 3, 2)]),)"#,
            r#"((0, 0, 3, 2), None)"#,
        ),
        (
            "devices::passives::Drawing::bbox",
            r#"(Drawing([Rect(0, 0, 1, 3), Rect(0, 1, 1, 2), Rect(0, 0, 2, 1)]),)"#,
            r#"((0, 0, 2, 3), None)"#,
        ),
        (
            "devices::passives::Drawing::bbox",
            r#"(Drawing([Rect(0, 0, 1, 3), Rect(0, 0, 2, 2), Rect(1, 1, 3, 3)]),)"#,
            r#"((0, 0, 3, 3), None)"#,
        ),
        (
            "devices::passives::Drawing::bbox",
            r#"(Drawing([Rect(0, 0, 1, 3), Rect(0, 0, 3, 2), Rect(1, 1, 2, 3)]),)"#,
            r#"((0, 0, 3, 3), None)"#,
        ),
        (
            "devices::passives::Drawing::bbox",
            r#"(Drawing([Rect(0, 0, 1, 3), Rect(1, 1, 2, 2), Rect(1, 1, 2, 3)]),)"#,
            r#"((0, 0, 2, 3), None)"#,
        ),
        (
            "devices::passives::Drawing::bbox",
            r#"(Drawing([Rect(0, 1, 1, 2), Rect(0, 2, 1, 3), Rect(0, 1, 2, 3)]),)"#,
            r#"((0, 1, 2, 3), None)"#,
        ),
        (
            "devices::passives::Drawing::bbox",
            r#"(Drawing([Rect(0, 1, 1, 2), Rect(0, 1, 2, 3), Rect(0, 1, 3, 3)]),)"#,
            r#"((0, 1, 3, 3), None)"#,
        ),
        (
            "devices::passives::Drawing::bbox",
            r#"(Drawing([Rect(0, 1, 1, 2), Rect(0, 1, 3, 3), Rect(1, 0, 3, 3)]),)"#,
            r#"((0, 0, 3, 3), None)"#,
        ),
        (
            "devices::passives::Drawing::bbox",
            r#"(Drawing([Rect(-9223372036854775808, -9223372036854775808, -9223372036854775807, -9223372036854775807), Rect(-9223372036854775808, -9223372036854775808, -9223372036854775807, -9007199254740993), Rect(-9223372036854775808, -9223372036854775808, -9223372036854775807, -1), Rect(-9223372036854775808, -9223372036854775808, -9223372036854775807, 0), Rect(-9223372036854775808, -9223372036854775808, -9223372036854775807, 1), Rect(-9223372036854775808, -9223372036854775808, -9223372036854775807, 9007199254740993), Rect(-9223372036854775808, -9223372036854775808, -9223372036854775807, 9223372036854775806), Rect(-9223372036854775808, -9223372036854775808, -9223372036854775807, 9223372036854775807), Rect(-9223372036854775808, -9223372036854775807, -9223372036854775807, -9007199254740993), Rect(-9223372036854775808, -9223372036854775807, -9223372036854775807, -1), Rect(-9223372036854775808, -9223372036854775807, -9223372036854775807, 0), Rect(-9223372036854775808, -9223372036854775807, -9223372036854775807, 1), Rect(-9223372036854775808, -9223372036854775807, -9223372036854775807, 9007199254740993), Rect(-9223372036854775808, -9223372036854775807, -9223372036854775807, 9223372036854775806), Rect(-9223372036854775808, -9223372036854775807, -9223372036854775807, 9223372036854775807), Rect(-9223372036854775808, -9007199254740993, -9223372036854775807, -1), Rect(-9223372036854775808, -9007199254740993, -9223372036854775807, 0), Rect(-9223372036854775808, -9007199254740993, -9223372036854775807, 1), Rect(-9223372036854775808, -9007199254740993, -9223372036854775807, 9007199254740993), Rect(-9223372036854775808, -9007199254740993, -9223372036854775807, 9223372036854775806)]),)"#,
            r#"((-9223372036854775808, -9223372036854775808, -9223372036854775807, 9223372036854775807), None)"#,
        ),
    ];

    /// Every rectangle with corners among `coordinates` (`_rects`).
    fn rects(coordinates: &[i64]) -> Vec<Rect> {
        let mut sorted = coordinates.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        let spans = combinations(&sorted, 2);
        let mut found = Vec::new();
        for x in &spans {
            for y in &spans {
                found.push(Rect::new(x[0], y[0], x[1], y[1]));
            }
        }
        found
    }

    /// `itertools.combinations(items, count)`, in its order.
    fn combinations<T: Clone>(items: &[T], count: usize) -> Vec<Vec<T>> {
        if count == 0 {
            return vec![Vec::new()];
        }
        let mut found = Vec::new();
        for (k, item) in items.iter().enumerate() {
            for mut rest in combinations(&items[k + 1..], count - 1) {
                rest.insert(0, item.clone());
                found.push(rest);
            }
        }
        found
    }

    fn small() -> Vec<Rect> {
        rects(&[0, 1, 2, 3])
    }

    fn large() -> Vec<Rect> {
        let (low, high) = (i64::MIN, i64::MAX);
        rects(&[
            low,
            low + 1,
            -(1 << 53) - 1,
            -1,
            0,
            1,
            (1 << 53) + 1,
            high - 1,
            high,
        ])
    }

    fn every<T: Clone>(items: &[T], step: usize) -> Vec<T> {
        items.iter().step_by(step).cloned().collect()
    }

    fn rect(r: &Rect) -> String {
        format!("Rect({}, {}, {}, {})", r.x0, r.y0, r.x1, r.y1)
    }

    fn corners(r: &Rect) -> String {
        format!("({}, {}, {}, {})", r.x0, r.y0, r.x1, r.y1)
    }

    fn list(items: impl Iterator<Item = String>) -> String {
        format!("[{}]", items.collect::<Vec<_>>().join(", "))
    }

    /// A rectangle's corners in 128 bits.
    fn wide(r: &Rect) -> [i128; 4] {
        [r.x0, r.y0, r.x1, r.y1].map(i128::from)
    }

    /// The oracle: the box that bounds `rects`, its least x0 and y0 and its
    /// greatest x1 and y1, in 128 bits; None of no rectangle.
    fn bounding(rects: &[Rect]) -> Option<[i128; 4]> {
        rects.iter().map(wide).reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        })
    }

    /// Each anchor of `path` held to the cases made: its inputs among
    /// them, written alike, and its answer theirs.
    fn anchored(path: &str, cases: impl Iterator<Item = (String, String)>) {
        let answers: HashMap<String, String> = cases.collect();
        let mut held = 0;
        for (anchor, inputs, answer) in ANCHORS {
            if *anchor != path {
                continue;
            }
            assert_eq!(
                answers.get(*inputs).map(String::as_str),
                Some(*answer),
                "{path}: {inputs}"
            );
            held += 1;
        }
        assert!(held > 0, "{path}: no anchor");
    }

    fn row(active: Rect, kind: &str, butts: Vec<Rect>) -> mos::Row {
        mos::Row {
            shapes: Vec::new(),
            terminals: Vec::new(),
            bottom: 0,
            top: 1,
            active,
            kind: kind.to_string(),
            device_class: String::new(),
            net: String::new(),
            rail: None,
            contact_rows: 1,
            fingers: Vec::new(),
            dummies: Vec::new(),
            end: 0,
            butts,
            sized: Vec::new(),
            heads: Vec::new(),
            channels: Vec::new(),
        }
    }

    /// `Row.extent`'s cases (`_built`).
    fn rows() -> Vec<mos::Row> {
        let mut rows = Vec::new();
        let small = small();
        for active in &small {
            for count in 0..3 {
                for butts in combinations(&every(&small, 4), count).into_iter().take(40) {
                    rows.push(row(*active, "nmos", butts));
                }
            }
        }
        let large = large();
        for active in every(&large, 5) {
            for butt in every(&large, 7) {
                rows.push(row(active, "pmos", vec![butt]));
            }
        }
        rows
    }

    /// A row as the record writes it.
    fn row_inputs(r: &mos::Row) -> String {
        format!(
            "(Row({}, {}, {}),)",
            rect(&r.active),
            tech::quoted(&r.kind),
            list(r.butts.iter().map(rect))
        )
    }

    /// `Drawing.bbox`'s cases (`_drawings` of `_boundings`): the rectangles
    /// of each drawing.
    fn drawings() -> Vec<Vec<Rect>> {
        let small = small();
        let mut sets: Vec<Vec<Rect>> = vec![Vec::new()];
        for count in 1..=3 {
            sets.extend(combinations(&small, count).into_iter().take(2000));
        }
        sets.push(large()[..20].to_vec());
        sets
    }

    fn drawing(rects: &[Rect]) -> passives::Drawing {
        passives::Drawing {
            shapes: rects.iter().map(|r| Shape::new("m1", *r, "")).collect(),
            terminals: Vec::new(),
            turnable: false,
            clearance: 0,
            sized: Vec::new(),
            units: Vec::new(),
        }
    }

    #[test]
    fn a_rows_extent_is_its_diffusions_and_its_butted_taps_bounding_box() {
        let rows = rows();
        assert_eq!(rows.len(), 50_016);
        for (k, row) in rows.iter().enumerate() {
            let rects: Vec<Rect> = std::iter::once(row.active)
                .chain(row.butts.iter().copied())
                .collect();
            assert_eq!(
                Some(wide(&row.extent())),
                bounding(&rects),
                "Row::extent[{k}]: {}",
                row_inputs(row)
            );
        }
        anchored(
            "devices::mos::Row::extent",
            rows.iter().map(|r| (row_inputs(r), corners(&r.extent()))),
        );
    }

    #[test]
    fn a_drawings_box_bounds_its_shapes_and_none_is_refused() {
        let drawings = drawings();
        assert_eq!(drawings.len(), 2_668);
        let mut cases = Vec::new();
        for (k, rects) in drawings.iter().enumerate() {
            let inputs = format!("(Drawing({}),)", list(rects.iter().map(rect)));
            let found = drawing(rects).bbox().map_err(|e| e.to_string());
            match bounding(rects) {
                Some(bound) => assert_eq!(
                    found.as_ref().map(wide),
                    Ok(bound),
                    "Drawing::bbox[{k}]: {inputs}"
                ),
                None => assert_eq!(
                    found,
                    Err("no rectangles to bound".to_string()),
                    "Drawing::bbox[{k}]: {inputs}"
                ),
            }
            let answer = match found {
                Ok(r) => format!("({}, None)", corners(&r)),
                Err(e) => format!("(None, {})", tech::quoted(&e)),
            };
            cases.push((inputs, answer));
        }
        anchored("devices::passives::Drawing::bbox", cases.into_iter());
    }
}

/// An untaken contact's pad grows across within its region of diffusion,
/// each side alike where it can, then taller and narrower; where its space
/// rules out the first that holds the area, the search goes on to the next,
/// and finds none only where none of the region's rectangles that hold the
/// pad and the area keeps it.
#[test]
fn an_untaken_pad_grows_to_the_first_rectangle_that_keeps_its_space() {
    let pad = Rect::new(-130, 760, 130, 1100);
    let region = Rect::new(-260, 750, 260, 1110);
    let any = |_: &Rect| Ok(true);
    // gf180mcuD's m1, 0.1444 um^2: 425 nm across at 340 nm, 430 to grow
    // alike, 85 nm a side.
    assert_eq!(
        mos::untaken_pad(&pad, &region, 144_400, 5, any),
        Ok(Some(Rect::new(-215, 760, 215, 1100)))
    );
    // A region that stops the left side at -200 nm: the even width, its
    // left side there.
    let stopped = Rect::new(-200, 750, 400, 1110);
    assert_eq!(
        mos::untaken_pad(&pad, &stopped, 144_400, 5, any),
        Ok(Some(Rect::new(-200, 760, 230, 1100)))
    );
    // Something 10 nm too near either side of the 430 nm pad: no rectangle
    // of 340 nm keeps it, and at 345 nm the area asks 420 nm, which does.
    let inside = |r: &Rect| Ok(r.x0 >= -210 && r.x1 <= 210);
    assert_eq!(
        mos::untaken_pad(&pad, &region, 144_400, 5, inside),
        Ok(Some(Rect::new(-210, 755, 210, 1100)))
    );
    // Something above the pad's top: it grows down alone.
    let below = |r: &Rect| Ok(r.y1 <= 1100);
    let found = mos::untaken_pad(&pad, &region, 180_000, 5, below).unwrap();
    assert_eq!(found, Some(Rect::new(-260, 750, 260, 1100)));
    // 0.18 um^2 asks 530 nm across at 340 nm, past the region's 520: at the
    // whole width, 350 nm along, 5 nm a side.
    assert_eq!(
        mos::untaken_pad(&pad, &region, 180_000, 5, any),
        Ok(Some(Rect::new(-260, 755, 260, 1105)))
    );
    // 0.2 um^2 asks 385 nm along at the whole width, past its 360; and
    // where nothing keeps its space, none.
    assert_eq!(mos::untaken_pad(&pad, &region, 200_000, 5, any), Ok(None));
    let none = |_: &Rect| Ok(false);
    assert_eq!(mos::untaken_pad(&pad, &region, 144_400, 5, none), Ok(None));
}

/// The narrowest NMOS in series that hold a contact, MNA from vss to x and
/// MNB from x to y, sharing x's region, drawn with x untaken and not.
fn series(t: &Tech, untaken: &[&str], reversed: bool) -> mos::Row {
    let width =
        t.cut("contact").unwrap().size_nm + 2 * t.enclosure("diff", "contact").unwrap().ends;
    let width = width.max(match t.name() {
        "sky130A" => 420,
        _ => 0,
    });
    let length = t.pdk().device_classes[0].nmos.min_length_nm;
    let group = |device: &str, s: &str, d: &str, g: &str| Group {
        device: device.to_string(),
        d: d.to_string(),
        g: g.to_string(),
        s: s.to_string(),
        b: "vss".to_string(),
        polarity: mos::NMOS,
        width,
        length,
        fingers: 1,
        flipped: reversed,
        ..Group::default()
    };
    let mut groups = vec![group("MNA", "vss", "x", "a"), group("MNB", "x", "y", "b")];
    if reversed {
        groups.reverse();
    }
    let options = RowOptions {
        widths: vec![width],
        untaken: untaken.iter().map(|n| n.to_string()).collect(),
        ..RowOptions::default()
    };
    mos::mos_row(t, least_rows(), &groups, &options).unwrap()
}

/// The `m1` of `net` in `row`.
fn m1_of(row: &mos::Row, net: &str) -> Vec<Rect> {
    row.shapes
        .iter()
        .filter(|s| s.layer == "m1" && s.net == net)
        .map(|s| s.rect)
        .collect()
}

/// On each PDK, x's pad of one contact, under m1's least area, grows to it
/// along its fingers where its region holds that, else across its region,
/// off the gates and centred on its column, where x is
/// untaken; every other shape, the taken nets' pads among them, is drawn as
/// it is where nothing is untaken; and a row drawn the other way round
/// draws x's pad as its mirror image.
#[test]
fn an_untaken_nets_pad_holds_its_area_and_the_rest_is_drawn_alike() {
    for name in PDKS {
        let t = tech(name);
        let least = t.area("m1").unwrap();
        let plain = series(&t, &[], false);
        let drawn = series(&t, &["x"], false);
        let (before, after) = (m1_of(&plain, "x"), m1_of(&drawn, "x"));
        assert_eq!((before.len(), after.len()), (1, 1), "{name}");
        let (before, after) = (before[0], after[0]);
        assert!(before.area() < least, "{name}: {before}");
        assert!(after.area() >= least, "{name}: {after}");
        assert!(after.contains(&before), "{name}");
        let region = drawn
            .shapes
            .iter()
            .find(|s| s.layer == "diff" && s.net == "x")
            .expect("x's region")
            .rect;
        if (after.x0, after.x1) == (before.x0, before.x1) {
            // Along the fingers, where the region holds it: sky130A's 0.42
            // um fingers, 0.26 by 0.32 um, within the diffusion.
            assert!(
                region.y0 <= after.y0 && after.y1 <= region.y1,
                "{name}: {after}"
            );
            assert_eq!(name, "sky130A");
        } else {
            // Across, where it doesn't: gf180mcuD's 0.36 um fingers, 0.43 by
            // 0.34 um, centred on the column within the region.
            assert_eq!((after.y0, after.y1), (before.y0, before.y1), "{name}");
            assert_eq!(before.x0 - after.x0, after.x1 - before.x1, "{name}");
            assert!(region.x0 <= after.x0 && after.x1 <= region.x1, "{name}");
            assert_eq!(name, "gf180mcuD");
        }
        let others = |row: &mos::Row| -> Vec<Shape> {
            row.shapes
                .iter()
                .filter(|s| !(s.layer == "m1" && s.net == "x"))
                .cloned()
                .collect()
        };
        assert_eq!(others(&drawn), others(&plain), "{name}");
        // Only a net that is named untaken grows: y's pad is under the
        // least too, and stays.
        assert_eq!(m1_of(&drawn, "y"), m1_of(&plain, "y"), "{name}");
        // The row drawn right to left: x's pad the mirror image of its own
        // about the middle of the diffusion.
        let reversed = series(&t, &["x"], true);
        let mirrored = m1_of(&reversed, "x")[0];
        let (a, b) = (drawn.active, reversed.active);
        assert_eq!(
            (after.x0 - a.x0, a.x1 - after.x1),
            (b.x1 - mirrored.x1, mirrored.x0 - b.x0),
            "{name}"
        );
    }
}

/// A row of one narrow NMOS with a dummy at each end, its source and drain
/// untaken: the regions that are only the dummies' keep their pads, which
/// the strap across their tops joins to the end regions', and an end
/// region's pad, whose piece that strap brings to the least, stays as it
/// was drawn: every shape of the two nets' metal is the one drawn without
/// the growth.
#[test]
fn a_dummys_pads_and_a_pad_joined_to_them_stay_as_drawn() {
    for name in PDKS {
        let t = tech(name);
        let width =
            t.cut("contact").unwrap().size_nm + 2 * t.enclosure("diff", "contact").unwrap().ends;
        let width = width.max(if name == "sky130A" { 420 } else { 0 });
        let group = Group {
            device: "M1".to_string(),
            d: "y".to_string(),
            g: "g".to_string(),
            s: "x".to_string(),
            b: "vss".to_string(),
            polarity: mos::NMOS,
            width,
            length: t.pdk().device_classes[0].nmos.min_length_nm,
            fingers: 1,
            ..Group::default()
        };
        let draw = |untaken: &[&str]| {
            let options = RowOptions {
                widths: vec![width],
                dummies: 1,
                untaken: untaken.iter().map(|n| n.to_string()).collect(),
                ..RowOptions::default()
            };
            mos::mos_row(&t, least_rows(), std::slice::from_ref(&group), &options).unwrap()
        };
        let (plain, drawn) = (draw(&[]), draw(&["x", "y"]));
        let least = t.area("m1").unwrap();
        for net in ["x", "y"] {
            let (before, after) = (m1_of(&plain, net), m1_of(&drawn, net));
            assert_eq!(before, after, "{name} {net}");
            // The piece of the net's metal holds the least as drawn.
            let piece = geometry::union_area(&after).unwrap();
            assert!(piece >= i128::from(least), "{name} {net}: {piece}");
        }
    }
}

/// The narrow series pair of `series` with a dummy at each end, x untaken:
/// x's pad, which no dummy's strap joins, grows to the least, and every
/// other shape of the row, the dummies' among them, stays as drawn.
#[test]
fn a_pad_between_a_rows_dummies_grows_and_theirs_stay() {
    for name in PDKS {
        let t = tech(name);
        let plain = series(&t, &[], false);
        let width = plain.active.height();
        let length = t.pdk().device_classes[0].nmos.min_length_nm;
        let group = |device: &str, s: &str, d: &str, g: &str| Group {
            device: device.to_string(),
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: "vss".to_string(),
            polarity: mos::NMOS,
            width,
            length,
            fingers: 1,
            ..Group::default()
        };
        let groups = [group("MNA", "vss", "x", "a"), group("MNB", "x", "y", "b")];
        let draw = |untaken: &[&str]| {
            let options = RowOptions {
                widths: vec![width],
                dummies: 1,
                untaken: untaken.iter().map(|n| n.to_string()).collect(),
                ..RowOptions::default()
            };
            mos::mos_row(&t, least_rows(), &groups, &options).unwrap()
        };
        let (plain, drawn) = (draw(&[]), draw(&["x"]));
        let least = t.area("m1").unwrap();
        let (before, after) = (m1_of(&plain, "x"), m1_of(&drawn, "x"));
        assert_eq!((before.len(), after.len()), (1, 1), "{name}");
        assert!(before[0].area() < least, "{name}: {before:?}");
        assert!(
            after[0].area() >= least && after[0].contains(&before[0]),
            "{name}: {after:?}"
        );
        let others = |row: &mos::Row| -> Vec<_> {
            row.shapes
                .iter()
                .filter(|s| s.net != "x")
                .cloned()
                .collect()
        };
        assert_eq!(others(&drawn), others(&plain), "{name}");
    }
}

/// Three narrow NMOS in series, x1 and x2 their inner regions, both
/// untaken, on gf180mcuD with m1 drawn 70 % past its least space, 0.39 um:
/// x1's pad grows first, and x2's keeps the drawn space from x1's as it
/// grew, not as it was drawn; every two nets' m1 of the row keeps it.
#[test]
fn two_untaken_pads_of_one_half_keep_the_drawn_space_from_each_other() {
    let mut pdk = descriptor("gf180mcuD");
    pdk.layout.get_or_insert_default().relaxed_space_percent = Some(70);
    let t = Tech::new(pdk).expect("the descriptor has layout rules");
    let drawn = t.drawn_space("m1", None, least_rows()).unwrap();
    let width =
        t.cut("contact").unwrap().size_nm + 2 * t.enclosure("diff", "contact").unwrap().ends;
    let length = t.pdk().device_classes[0].nmos.min_length_nm;
    let group = |device: &str, s: &str, d: &str| Group {
        device: device.to_string(),
        d: d.to_string(),
        g: format!("g{device}"),
        s: s.to_string(),
        b: "vss".to_string(),
        polarity: mos::NMOS,
        width,
        length,
        fingers: 1,
        ..Group::default()
    };
    let groups = [
        group("MA", "vss", "x1"),
        group("MB", "x1", "x2"),
        group("MC", "x2", "y"),
    ];
    let options = RowOptions {
        widths: vec![width],
        untaken: vec!["x1".to_string(), "x2".to_string()],
        ..RowOptions::default()
    };
    let row = mos::mos_row(&t, least_rows(), &groups, &options).unwrap();
    let least = t.area("m1").unwrap();
    let metal: Vec<&Shape> = row.shapes.iter().filter(|s| s.layer == "m1").collect();
    for net in ["x1", "x2"] {
        let pads: Vec<Rect> = metal
            .iter()
            .filter(|s| s.net == net)
            .map(|s| s.rect)
            .collect();
        assert_eq!(pads.len(), 1, "{net}");
        assert!(pads[0].area() >= least, "{net}: {:?}", pads[0]);
    }
    for (i, a) in metal.iter().enumerate() {
        for b in &metal[i + 1..] {
            if a.net == b.net {
                continue;
            }
            let (gx, gy) = a.rect.gaps(&b.rect);
            let squared = u128::from(gx).pow(2) + u128::from(gy).pow(2);
            assert!(
                squared >= u128::from(drawn.unsigned_abs()).pow(2)
                    || !["x1", "x2"].contains(&a.net.as_str())
                        && !["x1", "x2"].contains(&b.net.as_str()),
                "{} {:?} and {} {:?} stand {gx}, {gy} nm apart, under {drawn}",
                a.net,
                a.rect,
                b.net,
                b.rect
            );
        }
    }
}

/// A pad keeps its own net's metal at the space and touches it nowhere,
/// so that it can leave no notch or neck there; and the search, whose test
/// then holds of every rectangle within one that it holds of, finds a
/// taller, narrower pad where the widest stands too near, and none where
/// only reaching the metal would join it (the review's flush join).
#[test]
fn a_pad_keeps_its_own_nets_metal_at_the_space_and_never_joins_it() {
    let space = 230;
    let pad = Rect::new(-130, 760, 130, 1100);
    let region = Rect::new(-260, 750, 260, 1110);
    // Its own net's metal to the right, at 440 nm: the centred 430 nm pad
    // stands 225 nm from it; the same pad 5 nm to the left, 230.
    let at = |x0: i64| Rect::new(x0, 760, x0 + 230, 1100);
    assert!(!mos::keeps(
        &Rect::new(-215, 760, 215, 1100),
        &at(440),
        space
    ));
    assert!(mos::keeps(
        &Rect::new(-220, 760, 210, 1100),
        &at(440),
        space
    ));
    let clear = |r: &Rect| Ok(mos::keeps(r, &at(440), space));
    assert_eq!(
        mos::untaken_pad(&pad, &region, 144_400, 5, clear),
        Ok(Some(Rect::new(-220, 760, 210, 1100)))
    );
    // At 220 nm, 5 nm past the centred pad: a pad that reached it would
    // join it, which none does, and none that stands apart holds the area.
    assert!(!mos::keeps(
        &Rect::new(-220, 760, 220, 1100),
        &at(220),
        space
    ));
    let flush = |r: &Rect| Ok(mos::keeps(r, &at(220), space));
    assert_eq!(mos::untaken_pad(&pad, &region, 144_400, 5, flush), Ok(None));
}

/// A pad that grew is found where it stands now, though the index holds it
/// as it was: indexed at (1.7, 0)-(1.99, 0.3) um, in the index's first
/// square of 2 um alone, grown 110 nm to the right, into the next; a
/// candidate 300 nm right of it as it grew, under a reach of 395 nm, queries
/// the next square alone at that reach, and both at that reach and the
/// 110 nm that pads have grown.
#[test]
fn a_grown_pad_is_found_where_it_stands_beyond_its_indexed_square() {
    let indexed = Rect::new(1700, 0, 1990, 300);
    let grown = Rect::new(1700, 0, 2100, 300);
    let index = cut_connections::Index::new(&[indexed]);
    let candidate = Rect::new(2400, 0, 2600, 300);
    assert!(!mos::keeps(&candidate, &grown, 395));
    assert_eq!(mos::near_grown(&index, &candidate, 395, 0), Ok(vec![]));
    assert_eq!(mos::near_grown(&index, &candidate, 395, 110), Ok(vec![0]));
}

/// Two untaken pads of one half where the first grows past the square of
/// 2 um that indexes it as first drawn: gf180mcuD's m1 drawn 70 % past its
/// least space, MA's gate long enough that x1's pad ends just short of 2 um
/// from the row's start and grows across that line, and x2's pad beyond it.
/// x2's grown pad keeps the drawn space from x1's as x1's grew, which a
/// query of the index at the drawn space alone, from x2's pad, misses
/// (`near_grown`'s slack).
#[test]
fn a_pad_keeps_its_space_from_one_grown_past_its_indexed_square() {
    let mut pdk = descriptor("gf180mcuD");
    pdk.layout.get_or_insert_default().relaxed_space_percent = Some(70);
    let t = Tech::new(pdk).expect("the descriptor has layout rules");
    let drawn = t.drawn_space("m1", None, least_rows()).unwrap();
    let mut straddled = 0;
    for length in (1080..1200).step_by(5) {
        let group = |device: &str, s: &str, d: &str, length: i64| Group {
            device: device.to_string(),
            d: d.to_string(),
            g: format!("g{device}"),
            s: s.to_string(),
            b: "vss".to_string(),
            polarity: mos::NMOS,
            width: 360,
            length,
            fingers: 1,
            ..Group::default()
        };
        let groups = [
            group("MA", "vss", "x1", length),
            group("MB", "x1", "x2", 280),
            group("MC", "x2", "y", 280),
        ];
        let draw = |untaken: &[&str]| {
            let options = RowOptions {
                widths: vec![360],
                untaken: untaken.iter().map(|n| n.to_string()).collect(),
                ..RowOptions::default()
            };
            mos::mos_row(&t, least_rows(), &groups, &options).unwrap()
        };
        let (plain, row) = (draw(&[]), draw(&["x1", "x2"]));
        let (indexed, first, second) = (
            m1_of(&plain, "x1")[0],
            m1_of(&row, "x1")[0],
            m1_of(&row, "x2")[0],
        );
        let square = |v: i64| v.div_euclid(cut_connections::BUCKET_NM);
        if square(indexed.x1) < square(first.x1) {
            straddled += 1;
        }
        let (gx, gy) = first.gaps(&second);
        assert!(
            u128::from(gx).pow(2) + u128::from(gy).pow(2)
                >= u128::from(drawn.unsigned_abs()).pow(2),
            "MA {length} nm: x1 {first:?} and x2 {second:?} stand {gx}, {gy} nm apart"
        );
    }
    assert!(straddled > 0, "no x1 grew past its indexed square");
}

/// The cuts that stand alone on their layer of a stack whose count the size
/// of what it contacts sets, each with what holds it: a narrow finger's
/// source's and drain's contacts and the cuts of their straps, which the
/// rows record among their shapes; none of a wide finger's, nor of a head,
/// whose two cuts the rows make room for.
#[test]
fn a_narrow_finger_s_lone_cuts_are_recorded_by_its_size() {
    let t = tech("sky130A");
    let narrow = Group {
        width: 500,
        ..matched_group("MD3", ("s", "d", "g"), 1, 150, false)
    };
    let options = |width: i64| RowOptions {
        widths: vec![width],
        ..RowOptions::default()
    };
    let drawn = mos::mos_row(&t, least_rows(), &[narrow], &options(500)).unwrap();
    assert!(!drawn.sized.is_empty());
    let mut held: Vec<(String, String, String, String)> = drawn
        .sized
        .iter()
        .map(|s| {
            (
                s.device.clone(),
                s.terminal.clone(),
                s.cut.net.clone(),
                s.cut.layer.clone(),
            )
        })
        .collect();
    held.sort();
    held.dedup();
    let layers: Vec<&str> = held.iter().map(|h| h.3.as_str()).collect();
    assert!(layers.contains(&"mcon"), "{held:?}");
    for (device, terminal, net, _) in &held {
        assert_eq!(device, "MD3");
        let expected = if net == "s" { "source" } else { "drain" };
        assert_eq!(terminal, expected, "{held:?}");
    }
    for record in &drawn.sized {
        assert!(drawn.shapes.contains(&record.cut), "{record:?}");
        let alike = drawn
            .shapes
            .iter()
            .filter(|s| {
                s.layer == record.cut.layer
                    && s.net == record.cut.net
                    && s.rect.overlaps(&grown(&record.cut.rect, 400, 400).unwrap())
            })
            .count();
        assert_eq!(alike, 1, "{record:?}");
    }
    let wide = matched_group("MD3", ("s", "d", "g"), 1, 150, false);
    let drawn = mos::mos_row(&t, least_rows(), &[wide], &options(1000)).unwrap();
    assert_eq!(drawn.sized, []);
}

/// A dummy's region of no device is a dummy's, and one that it shares with
/// its group is the group's.
#[test]
fn a_dummy_s_lone_cuts_are_a_dummy_s() {
    let t = tech("sky130A");
    let narrow = Group {
        width: 500,
        ..matched_group("MD3", ("s", "d", "g"), 1, 150, false)
    };
    let options = RowOptions {
        widths: vec![500],
        dummies: 1,
        ..RowOptions::default()
    };
    let drawn = mos::mos_row(&t, least_rows(), &[narrow], &options).unwrap();
    let mut owners: Vec<(String, String)> = drawn
        .sized
        .iter()
        .map(|s| (s.device.clone(), s.terminal.clone()))
        .collect();
    owners.sort();
    owners.dedup();
    assert_eq!(
        owners,
        [
            (String::new(), "dummy".to_string()),
            ("MD3".to_string(), "drain".to_string()),
            ("MD3".to_string(), "source".to_string()),
        ]
    );
}

/// A resistor's head holds one contact across a strip too narrow for two,
/// gf180mcuD's ppolyf_u at its least width, 0.8 um, which the drawing
/// records as its head's, "a" or "b", each strip's; and its row's tap's
/// cuts, which its caller names.
#[test]
fn a_narrow_resistor_s_heads_are_recorded_by_its_size() {
    let t = tech("gf180mcuD");
    let device = passives::Resistor {
        a: "in".into(),
        b: "out".into(),
        body: "vss".into(),
        cell: "ppolyf_u".into(),
        width: 800,
        length: 4000,
        multiplier: 2,
    };
    let drawing = passives::resistors(
        &t,
        least_rows(),
        &[("R1".into(), device)],
        &[],
        &[],
        &[],
        "down",
    )
    .unwrap();
    let heads: Vec<(&str, &str, &str)> = drawing
        .sized
        .iter()
        .filter(|s| s.terminal != "tap")
        .map(|s| (s.device.as_str(), s.terminal.as_str(), s.cut.layer.as_str()))
        .collect();
    assert_eq!(
        heads,
        [
            ("R1", "a", "contact"),
            ("R1", "b", "contact"),
            ("R1", "a", "contact"),
            ("R1", "b", "contact"),
        ]
    );
    for record in &drawing.sized {
        assert!(drawing.shapes.contains(&record.cut), "{record:?}");
    }
    let mut taps = drawing.sized.clone();
    crate::named(&mut taps, "rows_r");
    assert!(
        taps.iter()
            .filter(|s| s.terminal == "tap")
            .all(|s| s.device == "rows_r")
    );
}

/// `tap = "up"` draws the exact top-to-bottom reflection of `tap = "down"`
/// on shapes, terminals and sized cuts, while keeping `a` at the top of an
/// unturned unit, `b` at the top of a flipped one, and `a` on the left (90)
/// or right (270) of a quarter-turned one.
#[test]
fn resistor_tap_up_reflects_down_and_keeps_terminal_orientation() {
    for pdk in ["sky130A", "gf180mcuD"] {
        let t = tech(pdk);
        let rules = &t.pdk().layout.resistors[0];
        let class = &t.pdk().resistor_classes[0];
        let width = if class.fixed_width_nm != 0 {
            class.fixed_width_nm
        } else {
            class.min_width_nm
        };
        let make = |a: &str, b: &str| passives::Resistor {
            a: a.into(),
            b: b.into(),
            body: "vss".into(),
            cell: rules.cell.clone(),
            width,
            length: 5 * class.min_length_nm,
            multiplier: 2,
        };
        let devices = vec![
            ("R1".to_string(), make("a1", "b1")),
            ("R2".to_string(), make("a2", "b2")),
            ("R3".to_string(), make("a3", "b3")),
        ];
        let turned = vec![("R2".to_string(), 90), ("R3".to_string(), 270)];
        let matched = vec!["R1".to_string(), "R2".to_string()];
        let down = passives::resistors(&t, least_rows(), &devices, &[], &turned, &matched, "down")
            .unwrap();
        let up = passives::resistors(
            &t,
            least_rows(),
            &devices,
            &["R1".to_string()],
            &turned,
            &matched,
            "up",
        )
        .unwrap();
        let reflect = |r: crate::Rect| crate::Rect::new(r.x0, -r.y1, r.x1, -r.y0);
        // Flipping R1 in `up` draws the exact reflection of unturned `down`,
        // with every shape's box and every sized cut reflected across y = 0.
        let down_shapes: std::collections::BTreeSet<(String, crate::Rect)> = down
            .shapes
            .iter()
            .map(|s| (s.layer.clone(), reflect(s.rect)))
            .collect();
        let up_shapes: std::collections::BTreeSet<(String, crate::Rect)> = up
            .shapes
            .iter()
            .map(|s| (s.layer.clone(), s.rect))
            .collect();
        assert_eq!(down_shapes, up_shapes, "{pdk}");
        assert_eq!(up.sized.len(), down.sized.len(), "{pdk}");
        for (d, u) in down.sized.iter().zip(&up.sized) {
            assert_eq!(u.cut.rect, reflect(d.cut.rect), "{pdk}");
            assert!(up.shapes.contains(&u.cut), "{pdk}");
        }
        // In `up` with R1 unturned, `a` is still at the top, `b` at the
        // bottom, and the tap is above the heads; R2 (90) still has `a`
        // left and `b` right, and R3 (270) `a` right and `b` left.
        let unturned_up =
            passives::resistors(&t, least_rows(), &devices, &[], &turned, &matched, "up").unwrap();
        fn term<'a>(d: &'a passives::Drawing, dev: &str, name: &str) -> &'a passives::Terminal {
            d.terminals
                .iter()
                .find(|t| t.device == dev && t.name == name)
                .unwrap()
        }
        assert!(
            term(&unturned_up, "R1", "a").shape.rect.cy()
                > term(&unturned_up, "R1", "b").shape.rect.cy()
        );
        assert!(
            term(&unturned_up, "R1", "body").shape.rect.y0
                > term(&unturned_up, "R1", "a").shape.rect.y1
        );
        assert!(
            term(&unturned_up, "R2", "a").shape.rect.cx()
                < term(&unturned_up, "R2", "b").shape.rect.cx()
        );
        assert!(
            term(&unturned_up, "R3", "a").shape.rect.cx()
                > term(&unturned_up, "R3", "b").shape.rect.cx()
        );
        assert!(term(&unturned_up, "R1", "a").matched);
        assert!(term(&unturned_up, "R2", "a").matched);
        assert!(!term(&unturned_up, "R3", "a").matched);

        let err = passives::resistors(&t, least_rows(), &devices[..1], &[], &[], &[], "left")
            .unwrap_err();
        assert!(err.to_string().contains("down or up"), "{err}");
    }
}

/// Two matched resistors turned a quarter meet end to end, where each
/// head's pad on m1 grows past the head to hold two vias (gf180mcuD's
/// ppolyf_u_1k at 1 um, as fd_ota's sense strips are): pads of two nets
/// keep m1's drawn space, the second unit standing further right; pads of
/// one net stay where the strips' space puts them, overlapping.
#[test]
fn turned_resistors_end_to_end_keep_m1_s_drawn_space_between_pads_of_two_nets() {
    let t = tech("gf180mcuD");
    // m1's drawn space, its relaxed space on gf180mcuD (G13), as a layout
    // that keeps no `allow_min_space` draws it, and wider than its least.
    let space = t.drawn_space("m1", None, least_rows()).unwrap();
    assert!(space > t.layer("m1").unwrap().min_space_nm);
    let facing = |left: &str, right: &str| {
        let make = |a: &str, b: &str| passives::Resistor {
            a: a.into(),
            b: b.into(),
            body: "vss".into(),
            cell: "ppolyf_u_1k".into(),
            width: 1000,
            length: 11560,
            multiplier: 1,
        };
        // R1 turned 90 has b at its right end, R2 turned 270 b at its left.
        let devices = vec![
            ("R1".to_string(), make("outp", left)),
            ("R2".to_string(), make("outn", right)),
        ];
        let turned = vec![("R1".to_string(), 90), ("R2".to_string(), 270)];
        let matched = vec!["R1".to_string(), "R2".to_string()];
        let drawing =
            passives::resistors(&t, least_rows(), &devices, &[], &turned, &matched, "down")
                .unwrap();
        let drawing = passives::with_matched_heads(&t, drawing, true).unwrap();
        let pad = |device: &str| {
            let found = drawing
                .terminals
                .iter()
                .find(|t| t.device == device && t.name == "b")
                .unwrap();
            assert_eq!(found.shape.layer, "m1");
            found.shape.rect
        };
        (pad("R1"), pad("R2"))
    };
    let (r1, r2) = facing("m1a", "m1b");
    assert!(r2.x0 - r1.x1 >= space, "{r1:?} {r2:?} at {space} nm");
    let (r1, r2) = facing("cm", "cm");
    assert!(r2.x0 < r1.x1, "{r1:?} {r2:?}");
}

#[test]
fn resistors_as_image_mirrors_half_turn_odd_width_cuts_and_ownership() {
    let t = tech("gf180mcuD");
    // Exercise both `ppolyf_u_1k` at 1,005 nm (2-contact head array off
    // midpoint) and `ppolyf_u` at 805 nm (1 lone contact per head off
    // midpoint, populating `Drawing.sized` for head cut ownership).
    for (cell, width, expect_head_sized) in [("ppolyf_u_1k", 1005, false), ("ppolyf_u", 805, true)]
    {
        let make = |a: &str, b: &str| passives::Resistor {
            a: a.into(),
            b: b.into(),
            body: "vss".into(),
            cell: cell.to_string(),
            width,
            length: 5005,
            multiplier: 2,
        };
        let upper_devices = vec![
            ("R1".to_string(), make("a1", "b1")),
            ("R2".to_string(), make("a2", "b2")),
            ("R3".to_string(), make("a3", "b3")),
        ];
        let lower_devices = vec![
            ("R4".to_string(), make("a4", "b4")),
            ("R5".to_string(), make("a5", "b5")),
            ("R6".to_string(), make("a6", "b6")),
        ];
        let upper_turned = vec![("R2".to_string(), 90), ("R3".to_string(), 270)];
        // Under half_turn, R4 mirrors R3 (270 -> 90), R5 mirrors R2 (90 -> 270),
        // R6 mirrors R1 (upright -> flipped upright).
        let lower_turned = vec![("R4".to_string(), 90), ("R5".to_string(), 270)];
        let partner_turned = vec![("R4".to_string(), 270), ("R5".to_string(), 90)];
        let upper_matched = vec!["R1".to_string(), "R2".to_string()];
        let lower_matched = vec!["R5".to_string(), "R6".to_string()];
        let rotate180 = |r: crate::Rect| crate::Rect::new(-r.x1, -r.y1, -r.x0, -r.y0);
        fn term<'a>(d: &'a passives::Drawing, dev: &str, name: &str) -> &'a passives::Terminal {
            d.terminals
                .iter()
                .find(|t| t.device == dev && t.name == name)
                .unwrap()
        }

        for (upper_tap, lower_tap) in [("down", "up"), ("up", "down")] {
            let upper = passives::resistors(
                &t,
                least_rows(),
                &upper_devices,
                &[],
                &upper_turned,
                &upper_matched,
                upper_tap,
            )
            .unwrap();
            let lower = passives::resistors_as_image(
                &t,
                least_rows(),
                &lower_devices,
                &["R6".to_string()],
                &lower_turned,
                &lower_matched,
                lower_tap,
                &partner_turned,
                true,
            )
            .unwrap();
            let upper_shapes: std::collections::BTreeSet<(String, crate::Rect)> = upper
                .shapes
                .iter()
                .map(|s| (s.layer.clone(), rotate180(s.rect)))
                .collect();
            let lower_shapes: std::collections::BTreeSet<(String, crate::Rect)> = lower
                .shapes
                .iter()
                .map(|s| (s.layer.clone(), s.rect))
                .collect();
            assert_eq!(upper_shapes, lower_shapes, "{cell} {upper_tap}/{lower_tap}");

            // Terminals stand left-to-right (R4, R5, R6), with R4's `a` left (90),
            // R5's `a` right (270), R6's `a` at the bottom (flipped), and tap on
            // the declared side.
            assert!(
                term(&lower, "R4", "a").shape.rect.cx() < term(&lower, "R4", "b").shape.rect.cx()
            );
            assert!(
                term(&lower, "R5", "a").shape.rect.cx() > term(&lower, "R5", "b").shape.rect.cx()
            );
            assert!(
                term(&lower, "R6", "a").shape.rect.cy() < term(&lower, "R6", "b").shape.rect.cy()
            );
            assert!(
                term(&lower, "R4", "a").shape.rect.cx() < term(&lower, "R5", "a").shape.rect.cx()
            );
            assert!(
                term(&lower, "R5", "b").shape.rect.cx() < term(&lower, "R6", "a").shape.rect.cx()
            );
            assert!(!term(&lower, "R4", "a").matched);
            assert!(term(&lower, "R5", "a").matched);
            assert!(term(&lower, "R6", "a").matched);
            assert_eq!(term(&lower, "R4", "a").shape.net, "a4");
            assert_eq!(term(&lower, "R5", "b").shape.net, "b5");
            assert_eq!(term(&lower, "R6", "a").shape.net, "a6");
            let rail = term(&lower, "R4", "body").shape.rect;
            if lower_tap == "up" {
                assert!(rail.y0 > term(&lower, "R6", "b").shape.rect.y1);
            } else {
                assert!(rail.y1 < term(&lower, "R6", "a").shape.rect.y0);
            }

            // Every sized cut reflects 180 degrees and keeps lower's ownership.
            assert_eq!(
                lower.sized.len(),
                upper.sized.len(),
                "{cell} {upper_tap}/{lower_tap}"
            );
            if expect_head_sized {
                assert!(
                    !lower.sized.is_empty(),
                    "{cell} {upper_tap}/{lower_tap}: expected lone head cuts in sized"
                );
            }
            let upper_cuts: std::collections::BTreeSet<(String, crate::Rect)> = upper
                .sized
                .iter()
                .map(|s| (s.cut.layer.clone(), rotate180(s.cut.rect)))
                .collect();
            let lower_cuts: std::collections::BTreeSet<(String, crate::Rect)> = lower
                .sized
                .iter()
                .map(|s| (s.cut.layer.clone(), s.cut.rect))
                .collect();
            assert_eq!(upper_cuts, lower_cuts, "{cell} {upper_tap}/{lower_tap}");
            for s in &lower.sized {
                assert!(lower.shapes.contains(&s.cut), "{s:?}");
                assert!(
                    matches!(s.device.as_str(), "" | "R4" | "R5" | "R6"),
                    "unexpected owner: {s:?}"
                );
                if s.device.is_empty() {
                    assert_eq!(s.terminal, "");
                    assert_eq!(s.cut.net, "vss");
                } else {
                    let expected = term(&lower, &s.device, &s.terminal);
                    assert_eq!(s.cut.net, expected.shape.net);
                    assert!(expected.shape.rect.contains(&s.cut.rect), "{s:?}");
                }
            }
        }
    }
}

/// A region that two groups share, stepped from a narrow group to a wider
/// one, holds as many cuts as the wider's width does: its lone cuts are the
/// wider's, which widening the narrower alone wouldn't add to.
#[test]
fn a_shared_region_s_lone_cuts_are_the_wider_group_s() {
    let t = tech("sky130A");
    let narrow = Group {
        width: 400,
        ..matched_group("MA", ("a", "x", "g1"), 1, 150, false)
    };
    let wide = Group {
        width: 500,
        ..matched_group("MB", ("x", "b", "g2"), 1, 150, false)
    };
    let options = RowOptions {
        widths: vec![400, 500],
        marks: vec![mos::SHARE.to_string()],
        ..RowOptions::default()
    };
    let drawn = mos::mos_row(&t, least_rows(), &[narrow, wide], &options).unwrap();
    let mut owners: Vec<(String, String, String)> = drawn
        .sized
        .iter()
        .map(|s| (s.cut.net.clone(), s.device.clone(), s.terminal.clone()))
        .collect();
    owners.sort();
    owners.dedup();
    assert_eq!(
        owners,
        [
            ("a".to_string(), "MA".to_string(), "source".to_string()),
            ("b".to_string(), "MB".to_string(), "drain".to_string()),
            ("x".to_string(), "MB".to_string(), "source".to_string()),
        ]
    );
}

/// `mos::group_min_widths` computes the pre-flare contact-column and butted-tap
/// limits per group (tap-contact enclosure and edge length at butted ends,
/// butted diffusion-run limit on shared neighbours, ordinary limit behind `/`),
/// while `mos::narrow_fingers` accepts widths `>= tech.width("diff")` for
/// flaring and refuses widths below `tech.width("diff")` (or PDKs missing
/// contact rules).
#[test]
fn narrow_fingers_checks_butted_tap_enclosure_and_edge_limits_at_ends() {
    let mk = |device: &str, s: &str, d: &str, width: i64| Group {
        device: device.into(),
        d: d.into(),
        g: "g".into(),
        s: s.into(),
        b: "vss".into(),
        cell: "nfet_03v3".into(),
        device_class: "core".into(),
        polarity: mos::NMOS,
        width,
        length: 280,
        fingers: 1,
        flipped: false,
        dummy: false,
        matched: false,
    };

    // Case 1: tap-over-contact enclosure (150 nm -> 520 nm) exceeds the
    // butted diffusion-run limit (420 nm).
    let mut pdk = descriptor("gf180mcuD");
    for rule in &mut pdk.layout.get_or_insert_default().rules {
        if rule.layer == "tap" && rule.other == "contact" {
            rule.enclosure_nm = Some(150);
            rule.end_enclosure_nm = Some(150);
        }
    }
    let t_tap = Tech::new(pdk).unwrap();
    // M1 (480 nm, left end on vss) ~ M2 (400 nm, same butted run) / M3 (360 nm, middle) / M4 (480 nm, right end on vss)
    let groups = [
        mk("M1", "vss", "n1", 480),
        mk("M2", "n1", "n2", 400),
        mk("M3", "n3", "n4", 360),
        mk("M4", "n5", "vss", 480),
    ];
    let marks = vec![mos::SHARE.into(), mos::BREAK.into(), mos::BREAK.into()];
    assert_eq!(
        mos::group_min_widths(&t_tap, &groups, &marks, true, false).unwrap(),
        vec![520, 420, 360, 520]
    );
    // All four are >= tech.width("diff") (220 nm), so flaring accepts them and
    // draws outer taps at 520 nm while M2 flares to 420 nm and M3 stays 360 nm.
    assert!(
        mos::narrow_fingers(&t_tap, &groups, &marks, true, false)
            .unwrap()
            .is_empty()
    );
    let drawn = mos::mos_row(
        &t_tap,
        least_rows(),
        &groups,
        &RowOptions {
            marks: marks.clone(),
            butted: true,
            widths: vec![360, 400, 480],
            ..RowOptions::default()
        },
    )
    .unwrap();
    assert_eq!(drawn.butts.len(), 2);
    assert!(drawn.butts.iter().all(|b| b.y0 == 0 && b.y1 == 520));

    // Case 2: butted edge_length_nm (560 nm) exceeds both butted-run (420 nm)
    // and tap-contact (420 nm) limits at the butted end.
    let mut pdk = descriptor("gf180mcuD");
    pdk.layout
        .get_or_insert_default()
        .mos
        .get_or_insert_default()
        .butted
        .get_or_insert_default()
        .edge_length_nm = 560;
    let t_edge = Tech::new(pdk).unwrap();
    let end_groups = [mk("M1", "vss", "n1", 500), mk("M2", "n1", "n2", 420)];
    assert_eq!(
        mos::group_min_widths(&t_edge, &end_groups, &[mos::SHARE.into()], true, false).unwrap(),
        vec![560, 420]
    );
    assert!(
        mos::narrow_fingers(&t_edge, &end_groups, &[mos::SHARE.into()], true, false)
            .unwrap()
            .is_empty()
    );
    let drawn = mos::mos_row(
        &t_edge,
        least_rows(),
        &end_groups,
        &RowOptions {
            marks: vec![mos::SHARE.into()],
            butted: true,
            widths: vec![420, 500],
            ..RowOptions::default()
        },
    )
    .unwrap();
    assert_eq!(drawn.butts.len(), 1);
    assert_eq!((drawn.butts[0].y0, drawn.butts[0].y1), (0, 560));

    // Case 3: widths below tech.width("diff") (220 nm on gf180mcuD), including
    // non-positive widths, are refused by both `narrow_fingers` and `mos_row`.
    let gf = tech("gf180mcuD");
    let too_narrow = [mk("M1", "vss", "n1", 215), mk("M2", "n1", "vss", 0)];
    let found = mos::narrow_fingers(&gf, &too_narrow, &[], true, false).unwrap();
    assert_eq!(
        found,
        vec![
            mos::NarrowFinger {
                group: 0,
                device: "M1".into(),
                width: 215,
                least: 220,
                reason: "narrower than minimum diffusion width on gf180mcuD (at least 220 nm)"
                    .into(),
            },
            mos::NarrowFinger {
                group: 1,
                device: "M2".into(),
                width: 0,
                least: 220,
                reason: "narrower than minimum diffusion width on gf180mcuD (at least 220 nm)"
                    .into(),
            },
        ]
    );
    let err = mos::mos_row(
        &gf,
        least_rows(),
        &[mk("M1", "vss", "n1", 215)],
        &RowOptions::default(),
    )
    .unwrap_err();
    assert_eq!(
        err,
        Error::Mos(
            "fingers 215 nm wide are narrower than minimum diffusion width on gf180mcuD (at least 220 nm)"
                .into()
        )
    );

    // Case 4: missing diff-over-contact enclosure rules are still refused by
    // `narrow_fingers`.
    let mut no_contact_enc = descriptor("gf180mcuD");
    no_contact_enc
        .layout
        .get_or_insert_default()
        .rules
        .retain(|r| !(r.layer == "diff" && r.other == "contact"));
    let t_no_contact = Tech::new(no_contact_enc).unwrap();
    assert!(
        mos::narrow_fingers(
            &t_no_contact,
            &[mk("M1", "vss", "n1", 220)],
            &[],
            false,
            false
        )
        .is_err()
    );
}

/// Helper building a gf180mcuD core NMOS group with explicit terminals and size.
fn gf_nmos(
    device: &str,
    s: &str,
    d: &str,
    g: &str,
    width: i64,
    fingers: i64,
    matched: bool,
) -> Group {
    Group {
        device: device.into(),
        d: d.into(),
        g: g.into(),
        s: s.into(),
        b: "vss".into(),
        cell: "nfet_03v3".into(),
        device_class: "core".into(),
        polarity: mos::NMOS,
        width,
        length: 280,
        fingers,
        flipped: false,
        dummy: false,
        matched,
    }
}

/// `mos::flared_dimensions` reports canonical default unbutted dog-bone
/// dimensions on gf180mcuD (both default and `allow_min_space(layers="poly")`)
/// and sky130A.
#[test]
fn flared_dimensions_helper_matches_gf180mcu_dogbone_geometry() {
    let gf = tech("gf180mcuD");
    assert_eq!(
        mos::flared_dimensions(&gf, least_rows(), 280).unwrap(),
        mos::FlaredDimensions {
            width_nm: 360,
            neck_nm: 110,
            end_nm: 470,
            shared_nm: 580,
        }
    );
    assert_eq!(
        mos::flared_dimensions(&gf, LeastRows::of(["poly"]), 280).unwrap(),
        mos::FlaredDimensions {
            width_nm: 360,
            neck_nm: 100,
            end_nm: 460,
            shared_nm: 560,
        }
    );
    let sky = tech("sky130A");
    let sky_flared = mos::flared_dimensions(&sky, least_rows(), 150).unwrap();
    assert_eq!(sky_flared.width_nm, 290);
    assert!(sky_flared.neck_nm > 0);
    assert!(sky_flared.end_nm > sky_flared.neck_nm);
    assert!(sky_flared.shared_nm > sky_flared.end_nm);
}

/// Equal-width narrow rows flare contacted pads on ordinary and `butted=true`
/// runs (including odd multi-finger left/right single-side butts, `dummies > 0`
/// with `butted=true` and `matched=true`), keep bare uncontacted joins
/// straight while `.` forces a contact and flares, and ensure `row.top` clears
/// flared pads and straps even when `pad_h > w + endcap`.
#[test]
fn narrow_equal_width_rows_flare_pads_butts_dummies_bare_joins_and_row_top() {
    let gf = tech("gf180mcuD");

    // 1. Ordinary 220 nm and 355 nm rows: 2-finger flared geometry.
    for w in [220, 355] {
        let g = gf_nmos("M1", "s", "d", "g", w, 2, false);
        let opts = RowOptions {
            widths: vec![w],
            ..RowOptions::default()
        };
        let row = mos::mos_row(&gf, least_rows(), &[g], &opts).unwrap();
        assert_eq!(row.active.y0, 0, "w={w}");
        assert_eq!(row.active.y1, 360, "w={w}");
        // Left outer end: 470 nm long (`base` 0..w + `pad` 0..360); internal
        // shared "d": 580 nm long (`base` 0..w + `pad` 0..360).
        let d_diffs: Vec<Rect> = row
            .shapes
            .iter()
            .filter(|s| s.layer == "diff" && s.net == "d")
            .map(|s| s.rect)
            .collect();
        assert_eq!(d_diffs.len(), 2, "w={w}: base + pad: {d_diffs:?}");
        assert!(d_diffs.iter().any(|r| r.height() == w && r.width() == 580));
        assert!(
            d_diffs
                .iter()
                .any(|r| r.height() == 360 && r.width() == 360)
        );
        // Every contact on s/d is enclosed by some diff pad by >= 70 nm.
        for c in row
            .shapes
            .iter()
            .filter(|s| s.layer == "contact" && (s.net == "s" || s.net == "d"))
        {
            assert!(
                row.shapes.iter().any(|s| {
                    s.layer == "diff"
                        && s.net == c.net
                        && s.rect.x0 + 70 <= c.rect.x0
                        && s.rect.x1 - 70 >= c.rect.x1
                        && s.rect.y0 + 70 <= c.rect.y0
                        && s.rect.y1 - 70 >= c.rect.y1
                }),
                "w={w}: contact {c:?} not enclosed"
            );
        }
    }

    // 2. Butted 220 nm and 415 nm: odd multi-finger left-only and right-only
    // butts plus matched dummies.
    for w in [220, 415] {
        // Left-only butt: 3 fingers (s=vss on left, d on right).
        let left_only = gf_nmos("M1", "vss", "d", "g", w, 3, false);
        let row_l = mos::mos_row(
            &gf,
            least_rows(),
            &[left_only],
            &RowOptions {
                butted: true,
                widths: vec![w],
                ..RowOptions::default()
            },
        )
        .unwrap();
        assert_eq!(row_l.butts.len(), 1, "w={w}: left-only butt");
        assert_eq!((row_l.butts[0].y0, row_l.butts[0].y1), (0, 420), "w={w}");
        assert_eq!(row_l.active.y1, 420, "w={w}");
        // Right-only butt: 3 fingers flipped (d on left, s=vss on right).
        let mut right_only = gf_nmos("M1", "vss", "d", "g", w, 3, false);
        right_only.flipped = true;
        let row_r = mos::mos_row(
            &gf,
            least_rows(),
            &[right_only],
            &RowOptions {
                butted: true,
                widths: vec![w],
                ..RowOptions::default()
            },
        )
        .unwrap();
        assert_eq!(row_r.butts.len(), 1, "w={w}: right-only butt");
        assert_eq!((row_r.butts[0].y0, row_r.butts[0].y1), (0, 420), "w={w}");
        assert_eq!(row_r.active.y1, 420, "w={w}");
        assert_eq!(
            row_l.end, row_r.end,
            "w={w}: symmetric left/right butt span"
        );

        // Dummies > 0 with butted=true and matched=true.
        let dm = gf_nmos("M1", "vss", "d", "g", w, 2, true);
        let row_dm = mos::mos_row(
            &gf,
            least_rows(),
            &[dm],
            &RowOptions {
                butted: true,
                dummies: 1,
                widths: vec![w],
                ..RowOptions::default()
            },
        )
        .unwrap();
        assert_eq!(row_dm.butts.len(), 2, "w={w}: both dummy outer ends butted");
        assert!(row_dm.butts.iter().all(|b| b.y0 == 0 && b.y1 == 420));
        assert_eq!(row_dm.active.y1, 420, "w={w}");
    }

    // 3. Bare uncontacted join stays straight without flaring; `.` (KEEP)
    // forces a contact and flares to 360 nm.
    let pair = [
        gf_nmos("M1", "s1", "mid", "g1", 220, 1, false),
        gf_nmos("M2", "mid", "d2", "g2", 220, 1, false),
    ];
    let bare = mos::mos_row(
        &gf,
        least_rows(),
        &pair,
        &RowOptions {
            uncontacted: vec![0],
            widths: vec![220],
            ..RowOptions::default()
        },
    )
    .unwrap();
    let mid_bare_diff: Vec<Rect> = bare
        .shapes
        .iter()
        .filter(|s| s.layer == "diff" && s.net == "mid")
        .map(|s| s.rect)
        .collect();
    assert_eq!(mid_bare_diff.len(), 1, "bare join is one straight rect");
    assert_eq!(mid_bare_diff[0].height(), 220);
    assert_eq!(
        mid_bare_diff[0].width(),
        gf.pdk().source_drain.uncontacted_nm
    );
    assert!(
        !bare
            .shapes
            .iter()
            .any(|s| s.layer == "contact" && s.net == "mid")
    );

    let kept = mos::mos_row(
        &gf,
        least_rows(),
        &pair,
        &RowOptions {
            marks: vec![mos::KEEP.into()],
            uncontacted: vec![0],
            widths: vec![220],
            ..RowOptions::default()
        },
    )
    .unwrap();
    let mid_kept_diff: Vec<Rect> = kept
        .shapes
        .iter()
        .filter(|s| s.layer == "diff" && s.net == "mid")
        .map(|s| s.rect)
        .collect();
    assert_eq!(mid_kept_diff.len(), 2, "`.` forces contact and flares");
    assert!(mid_kept_diff.iter().any(|r| r.height() == 360));
    assert!(
        kept.shapes
            .iter()
            .any(|s| s.layer == "contact" && s.net == "mid")
    );

    // 4. Synthetic PDK where pad_h (520 nm) > w + poly endcap (220 + 220 = 440):
    // `row.top` clears both `active.y1` and every S/D strap's `y1`.
    let mut tall_pad = descriptor("gf180mcuD");
    for rule in &mut tall_pad.layout.get_or_insert_default().rules {
        if rule.layer == "diff" && rule.other == "contact" {
            rule.end_enclosure_nm = Some(150);
        }
    }
    let t_tall = Tech::new(tall_pad).unwrap();
    let row_tall = mos::mos_row(
        &t_tall,
        least_rows(),
        &[gf_nmos("M1", "s", "d", "g", 220, 1, false)],
        &RowOptions {
            widths: vec![220],
            ..RowOptions::default()
        },
    )
    .unwrap();
    assert_eq!(row_tall.active.y1, 520);
    let max_sd_strap_y1 = row_tall
        .terminals
        .iter()
        .filter(|t| t.side == "sd")
        .map(|t| t.strap.y1)
        .max()
        .unwrap();
    assert!(
        row_tall.top >= row_tall.active.y1 && row_tall.top >= max_sd_strap_y1,
        "row.top={} active.y1={} max_sd_strap_y1={}",
        row_tall.top,
        row_tall.active.y1,
        max_sd_strap_y1
    );
    assert!(row_tall.top >= 520);
}

/// Unequal-width `~` and `.` joins in both orientations:
/// - Case B (`220 ~ 300`, `300 ~ 220`, `220 . 300`, `300 . 220`) across all
///   four `allow_min_space` combinations emits `[base, wide_step, pad]` with
///   explicit net and a centered on-grid contact.
/// - Case A (`220 ~ 700` ordinary, `220 ~ 830` butted, both orientations) keeps
///   exact `[wide, narrow]` geometry and emits both with the shared net
///   directly even when `narrow` misses the wide cut.
#[test]
fn narrow_unequal_width_joins_case_a_and_case_b_both_orientations() {
    let gf = tech("gf180mcuD");
    // `length = spacing.max(flared_shared).max(step_len)`:
    // default: max(520, 580, 600) = 600
    // poly:    max(520, 560, 590) = 590
    // diff:    max(520, 580, 550) = 580
    // both:    max(520, 560, 540) = 560
    let least_cases = [
        (LeastRows::default(), 600, 110),
        (LeastRows::of(["poly"]), 590, 100),
        (LeastRows::of(["diff"]), 580, 110),
        (LeastRows::of(["poly", "diff"]), 560, 100),
    ];

    // Case B: 220 ~ 300 and 300 ~ 220, with both `~` and `.`.
    for (least, expected_len, neck) in least_cases {
        for mark in [mos::SHARE, mos::KEEP] {
            for (wl, wr) in [(220, 300), (300, 220)] {
                let groups = [
                    gf_nmos("ML", "s", "x", "g", wl, 1, false),
                    gf_nmos("MR", "x", "d", "g", wr, 1, false),
                ];
                let row = mos::mos_row(
                    &gf,
                    least,
                    &groups,
                    &RowOptions {
                        marks: vec![mark.into()],
                        widths: vec![220, 300],
                        ..RowOptions::default()
                    },
                )
                .unwrap();
                let x_diffs: Vec<Rect> = row
                    .shapes
                    .iter()
                    .filter(|s| s.layer == "diff" && s.net == "x")
                    .map(|s| s.rect)
                    .collect();
                assert_eq!(
                    x_diffs.len(),
                    3,
                    "least={least:?} mark={mark} {wl}/{wr}: expected [base, wide_step, pad], got {x_diffs:?}"
                );
                let base = x_diffs.iter().find(|r| r.height() == 220).unwrap();
                let wide_step = x_diffs.iter().find(|r| r.height() == 300).unwrap();
                let pad = x_diffs.iter().find(|r| r.height() == 360).unwrap();
                assert_eq!(base.width(), expected_len, "least={least:?} {wl}/{wr}");
                assert_eq!(wide_step.width(), expected_len - neck);
                if wl > wr {
                    assert_eq!(wide_step.x0, base.x0);
                    assert_eq!(wide_step.x1, base.x1 - neck);
                } else {
                    assert_eq!(wide_step.x0, base.x0 + neck);
                    assert_eq!(wide_step.x1, base.x1);
                }
                assert_eq!(pad.x0, base.x0 + neck);
                assert_eq!(pad.x1, base.x1 - neck);
                let cuts: Vec<Rect> = row
                    .shapes
                    .iter()
                    .filter(|s| s.layer == "contact" && s.net == "x")
                    .map(|s| s.rect)
                    .collect();
                assert_eq!(cuts.len(), 1);
                assert_eq!(cuts[0].x0 + cuts[0].x1, base.x0 + base.x1);
            }
        }
    }

    // Case A: 220 ~ 700 ordinary and 220 ~ 830 butted (both orientations).
    for (wide_w, butted, expected_cut_y) in [(700, false, (240, 460)), (830, true, (305, 525))] {
        for (wl, wr) in [(220, wide_w), (wide_w, 220)] {
            let (s_l, d_r) = if butted { ("vss", "vss") } else { ("s", "d") };
            let groups = [
                gf_nmos("ML", s_l, "x", "g", wl, 1, false),
                gf_nmos("MR", "x", d_r, "g", wr, 1, false),
            ];
            let row = mos::mos_row(
                &gf,
                least_rows(),
                &groups,
                &RowOptions {
                    marks: vec![mos::SHARE.into()],
                    butted,
                    widths: vec![220, wide_w],
                    ..RowOptions::default()
                },
            )
            .unwrap();
            let x_diffs: Vec<Rect> = row
                .shapes
                .iter()
                .filter(|s| s.layer == "diff" && s.net == "x")
                .map(|s| s.rect)
                .collect();
            assert_eq!(
                x_diffs.len(),
                2,
                "Case A {wl}~{wr} butted={butted}: expected exact [wide, narrow], got {x_diffs:?}"
            );
            let wide = x_diffs.iter().find(|r| r.height() == wide_w).unwrap();
            let narrow = x_diffs.iter().find(|r| r.height() == 220).unwrap();
            let cuts: Vec<Rect> = row
                .shapes
                .iter()
                .filter(|s| s.layer == "contact" && s.net == "x")
                .map(|s| s.rect)
                .collect();
            assert_eq!(cuts.len(), 1);
            assert_eq!((cuts[0].y0, cuts[0].y1), expected_cut_y);
            // Narrow misses the wide cut vertically, yet received explicit net "x".
            assert!(narrow.y1 < cuts[0].y0);
            assert!(wide.contains(&cuts[0]));
        }
    }

    // Case A with matched 220 nm narrow device and unmatched wide neighbor
    // (1 x 280 nm finger per group, shared gate net "g", default spacing):
    // verify exact emitted gate-to-cut distance (225 nm ordinary, 260 nm
    // butted), cut y-range (240..460 ordinary, 305..525 butted), and 120 nm
    // matched M1 enclosure.
    for (wide_w, butted, expected_cut_y, expected_gap) in
        [(700, false, (240, 460), 225), (830, true, (305, 525), 260)]
    {
        for (wl, wr, narrow_left) in [(220, wide_w, true), (wide_w, 220, false)] {
            let (s_l, d_r) = if butted { ("vss", "vss") } else { ("s", "d") };
            let groups = [
                gf_nmos("ML", s_l, "x", "g", wl, 1, narrow_left),
                gf_nmos("MR", "x", d_r, "g", wr, 1, !narrow_left),
            ];
            let row = mos::mos_row(
                &gf,
                least_rows(),
                &groups,
                &RowOptions {
                    marks: vec![mos::SHARE.into()],
                    butted,
                    widths: vec![220, wide_w],
                    ..RowOptions::default()
                },
            )
            .unwrap();
            let narrow_ch = row
                .shapes
                .iter()
                .find(|s| s.layer == "diff" && s.net.is_empty() && s.rect.height() == 220)
                .unwrap()
                .rect;
            let cuts: Vec<Rect> = row
                .shapes
                .iter()
                .filter(|s| s.layer == "contact" && s.net == "x")
                .map(|s| s.rect)
                .collect();
            assert_eq!(cuts.len(), 1, "matched Case A {wl}~{wr}");
            let cut = cuts[0];
            assert_eq!((cut.y0, cut.y1), expected_cut_y, "matched Case A {wl}~{wr}");
            let gap = if narrow_left {
                cut.x0 - narrow_ch.x1
            } else {
                narrow_ch.x0 - cut.x1
            };
            assert_eq!(gap, expected_gap, "matched Case A {wl}~{wr}");
            let m1_pads: Vec<Rect> = row
                .shapes
                .iter()
                .filter(|s| s.layer == "m1" && s.net == "x")
                .map(|s| s.rect)
                .collect();
            assert_eq!(m1_pads.len(), 1, "matched Case A {wl}~{wr}");
            let pad = m1_pads[0];
            assert_eq!(
                (
                    cut.x0 - pad.x0,
                    pad.x1 - cut.x1,
                    cut.y0 - pad.y0,
                    pad.y1 - cut.y1
                ),
                (120, 120, 120, 120),
                "matched Case A {wl}~{wr}: 120 nm matched M1 enclosure"
            );
        }
    }
}

/// Untaken outer contact on 220 nm gf180mcuD grows within the flared box
/// `Rect(0, 0, 470, 360)` to >= M1.3 minimum area while keeping M1.2a drawn
/// space; straight `420 ~ 1500 nm` untaken shared pad stays strictly inside its
/// wide-side diffusion rectangle.
#[test]
fn untaken_outer_contact_on_220nm_flared_and_straight_420_1500_preservation() {
    let gf = tech("gf180mcuD");
    let min_area = gf.area("m1").unwrap();
    let m1_drawn = gf.drawn_space("m1", None, least_rows()).unwrap();

    // 1. 220 nm outer untaken contact on "s".
    let g = gf_nmos("M1", "s", "d", "g", 220, 1, false);
    let row = mos::mos_row(
        &gf,
        least_rows(),
        &[g],
        &RowOptions {
            widths: vec![220],
            untaken: vec!["s".into()],
            ..RowOptions::default()
        },
    )
    .unwrap();
    let s_pads: Vec<Rect> = row
        .shapes
        .iter()
        .filter(|s| s.layer == "m1" && s.net == "s")
        .map(|s| s.rect)
        .collect();
    assert_eq!(s_pads.len(), 1, "one m1 pad on untaken s: {s_pads:?}");
    let s_pad = s_pads[0];
    let outer_box = Rect::new(0, 0, 470, 360);
    assert!(
        outer_box.contains(&s_pad),
        "s_pad {s_pad:?} must fit inside {outer_box:?}"
    );
    assert!(
        s_pad.width() * s_pad.height() >= min_area,
        "s_pad area {} < M1.3 {}",
        s_pad.width() * s_pad.height(),
        min_area
    );
    assert!(
        s_pad.y1 > 220,
        "expected pad growth above 220 nm finger width inside 360 nm flared box: {s_pad:?}"
    );
    // Keeps M1.2a drawn space from every other M1 shape.
    for other in row
        .shapes
        .iter()
        .filter(|s| s.layer == "m1" && s.net != "s")
    {
        let dist2 = s_pad.squared_distance(&other.rect).unwrap();
        assert!(
            dist2 >= (m1_drawn as u128) * (m1_drawn as u128),
            "s_pad {s_pad:?} too close to {other:?} (dist2={dist2}, need>={})",
            m1_drawn * m1_drawn
        );
    }

    // 2. Straight single-cut stepped rows (`420 ~ 500 nm`, `420 ~ 700 nm`, and
    // `420 ~ 500 nm` under `allow_min_space(layers="diff")`) whose initial shared
    // M1 pad is below M1.3 (`144,400 nm^2`): verify `untaken_pads` actually
    // grows the pad (`grown_area >= min_area && grown_area > initial_area`)
    // while staying strictly inside the wide-side diffusion rectangle alone
    // (never expanding into the narrow side).
    for (wide_w, least) in [
        (500, least_rows()),
        (700, least_rows()),
        (500, LeastRows::of(["diff"])),
    ] {
        let stepped_pair = [
            gf_nmos("ML", "s", "x", "g", 420, 1, false),
            gf_nmos("MR", "x", "d", "g", wide_w, 1, false),
        ];
        let base_opts = RowOptions {
            marks: vec![mos::SHARE.into()],
            widths: vec![420, wide_w],
            ..RowOptions::default()
        };
        let plain = mos::mos_row(&gf, least, &stepped_pair, &base_opts).unwrap();
        let initial_pad = plain
            .shapes
            .iter()
            .find(|s| s.layer == "m1" && s.net == "x")
            .unwrap()
            .rect;
        let initial_area = initial_pad.width() * initial_pad.height();
        assert!(
            initial_area < min_area,
            "420~{wide_w} ({least:?}): initial area {initial_area} must be below M1.3 {min_area}"
        );

        let grown_row = mos::mos_row(
            &gf,
            least,
            &stepped_pair,
            &RowOptions {
                untaken: vec!["x".into()],
                ..base_opts
            },
        )
        .unwrap();
        let x_pads: Vec<Rect> = grown_row
            .shapes
            .iter()
            .filter(|s| s.layer == "m1" && s.net == "x")
            .map(|s| s.rect)
            .collect();
        assert_eq!(x_pads.len(), 1, "one m1 pad on untaken x: {x_pads:?}");
        let grown_pad = x_pads[0];
        let grown_area = grown_pad.width() * grown_pad.height();
        assert!(
            grown_area >= min_area && grown_area > initial_area,
            "420~{wide_w} ({least:?}): expected untaken_pads growth (initial={initial_area}, grown={grown_area}, min={min_area})"
        );
        let wide_diff = grown_row
            .shapes
            .iter()
            .find(|s| s.layer == "diff" && s.net == "x" && s.rect.height() == wide_w)
            .unwrap()
            .rect;
        assert!(
            wide_diff.contains(&grown_pad),
            "straight 420~{wide_w} ({least:?}) untaken pad {grown_pad:?} escaped wide rect {wide_diff:?}"
        );
    }

    // 3. Straight 420 ~ 1500 nm untaken shared net "x" (3 cuts, already above
    // M1.3) also remains untouched and strictly inside `wide_diff`.
    let stepped_1500 = [
        gf_nmos("ML", "s", "x", "g", 420, 1, false),
        gf_nmos("MR", "x", "d", "g", 1500, 1, false),
    ];
    let straight = mos::mos_row(
        &gf,
        least_rows(),
        &stepped_1500,
        &RowOptions {
            marks: vec![mos::SHARE.into()],
            widths: vec![420, 1500],
            untaken: vec!["x".into()],
            ..RowOptions::default()
        },
    )
    .unwrap();
    let x_pad = straight
        .shapes
        .iter()
        .find(|s| s.layer == "m1" && s.net == "x")
        .unwrap()
        .rect;
    let wide_diff = straight
        .shapes
        .iter()
        .find(|s| s.layer == "diff" && s.net == "x" && s.rect.height() == 1500)
        .unwrap()
        .rect;
    assert!(
        wide_diff.contains(&x_pad),
        "straight 420~1500 untaken pad {x_pad:?} escaped wide rect {wide_diff:?}"
    );
}

/// Ordinary Case A-only `500 ~ 220 ~ 500 nm` row (one finger per group, zero
/// flared pads emitted): `head_contact_top` clamps `220 nm` to `360 nm` and
/// draws cleanly without rejecting `220 < 360`.
#[test]
fn ordinary_case_a_only_500_220_500_clamps_head_contact_top_with_zero_flared_pads() {
    let gf = tech("gf180mcuD");
    let row_groups = [
        gf_nmos("M1", "s", "x1", "g1", 500, 1, false),
        gf_nmos("M2", "x1", "x2", "g2", 220, 1, false),
        gf_nmos("M3", "x2", "d", "g3", 500, 1, false),
    ];
    let opts = RowOptions {
        marks: vec![mos::SHARE.into(), mos::SHARE.into()],
        widths: vec![220, 500],
        ..RowOptions::default()
    };
    let drawn = mos::mos_row(&gf, least_rows(), &row_groups, &opts).unwrap();
    // Zero flared pads emitted: every diff rect has height 220 or 500.
    assert!(
        drawn
            .shapes
            .iter()
            .filter(|s| s.layer == "diff")
            .all(|s| s.rect.height() == 220 || s.rect.height() == 500),
        "unexpected flared pad in Case A-only row"
    );
    // `head_contact_top` equals the 360 nm-clamped equivalent.
    let top_220 = mos::row_head_contact_top(&gf, least_rows(), &row_groups, &opts).unwrap();
    let opts_360 = RowOptions {
        widths: vec![360, 500],
        ..opts
    };
    let top_360 = mos::row_head_contact_top(&gf, least_rows(), &row_groups, &opts_360).unwrap();
    assert_eq!(top_220, top_360);
}

/// The `830 nm` gf180mcuD straight unmatched `butted=true` row keeps the exact
/// straight `head_contact_top` computed from `&d`'s 2-contact sample at
/// `y = 70 nm` (matching the ordinary 830 nm row, unchanged from pre-flaring).
#[test]
fn straight_830nm_gf180mcu_butted_head_contact_top_boundary_preserved() {
    let gf = tech("gf180mcuD");
    let g = gf_nmos("M1", "vss", "d", "g", 830, 2, false);
    let opts_ord = RowOptions {
        butted: false,
        widths: vec![830],
        ..RowOptions::default()
    };
    let opts_butt = RowOptions {
        butted: true,
        widths: vec![830],
        ..RowOptions::default()
    };
    let top_ord =
        mos::row_head_contact_top(&gf, least_rows(), std::slice::from_ref(&g), &opts_ord).unwrap();
    let top_butt =
        mos::row_head_contact_top(&gf, least_rows(), std::slice::from_ref(&g), &opts_butt).unwrap();
    assert_eq!(top_butt, top_ord);
    // The drawn butted 830 nm row itself places 1 centered contact (y = 305..525)
    // in its S/D regions, while its gate head keeps the exact straight `top_ord`.
    let drawn = mos::mos_row(&gf, least_rows(), &[g], &opts_butt).unwrap();
    let d_cuts: Vec<Rect> = drawn
        .shapes
        .iter()
        .filter(|s| s.layer == "contact" && s.net == "d")
        .map(|s| s.rect)
        .collect();
    assert_eq!(d_cuts.len(), 1);
    assert_eq!((d_cuts[0].y0, d_cuts[0].y1), (305, 525));
    let gate_cut_top = drawn
        .shapes
        .iter()
        .filter(|s| s.layer == "contact" && s.net == "g")
        .map(|s| s.rect.y1)
        .max()
        .unwrap();
    assert_eq!(gate_cut_top, top_ord);
}

/// Direct `sky130A` Rust geometry regressions where `limits.tap_contacts`
/// (`410 nm`) exceeds `limits.run` (`290 nm`):
/// - `500 ~ 350 nm` butted: `group_min_widths = [410, 290]`, zero flaring.
/// - Single-group `350 nm` butted: tap-butting outer end & tap flare to
///   `410 nm`, while internal/non-tap regions stay straight at `350 nm`.
#[test]
fn sky130a_direct_geometry_regressions_where_tap_contacts_exceeds_run() {
    let sky = tech("sky130A");
    let mk = |device: &str, s: &str, d: &str, width: i64, fingers: i64| Group {
        device: device.into(),
        d: d.into(),
        g: "g".into(),
        s: s.into(),
        b: "vss".into(),
        cell: "sky130_fd_pr__nfet_01v8".into(),
        device_class: "core".into(),
        polarity: mos::NMOS,
        width,
        length: 150,
        fingers,
        flipped: false,
        dummy: false,
        matched: false,
    };

    // 1. `500 ~ 350 nm` butted: zero flaring (`500 >= 410` and `350 >= 290`).
    let pair = [mk("M1", "vss", "x", 500, 1), mk("M2", "x", "d", 350, 1)];
    let marks = vec![mos::SHARE.into()];
    assert_eq!(
        mos::group_min_widths(&sky, &pair, &marks, true, false).unwrap(),
        vec![410, 290]
    );
    let drawn_pair = mos::mos_row(
        &sky,
        least_rows(),
        &pair,
        &RowOptions {
            marks,
            butted: true,
            widths: vec![350, 500],
            ..RowOptions::default()
        },
    )
    .unwrap();
    assert_eq!(drawn_pair.butts.len(), 1);
    assert_eq!((drawn_pair.butts[0].y0, drawn_pair.butts[0].y1), (0, 500));
    assert!(
        drawn_pair
            .shapes
            .iter()
            .filter(|s| s.layer == "diff")
            .all(|s| s.rect.height() == 350 || s.rect.height() == 500)
    );

    // 2. Single-group `350 nm` butted (3 fingers: left end on `vss` butts tap,
    // internal `d` and `vss` and right end `d` do not butt a tap).
    let single = [mk("M1", "vss", "d", 350, 3)];
    assert_eq!(
        mos::group_min_widths(&sky, &single, &[], true, false).unwrap(),
        vec![410]
    );
    let drawn_single = mos::mos_row(
        &sky,
        least_rows(),
        &single,
        &RowOptions {
            butted: true,
            widths: vec![350],
            ..RowOptions::default()
        },
    )
    .unwrap();
    assert_eq!(drawn_single.butts.len(), 1);
    assert_eq!(
        (drawn_single.butts[0].y0, drawn_single.butts[0].y1),
        (0, 410)
    );
    // Tap-butting outer `vss` end flares to 410 nm; internal `d` and right `d`
    // regions stay straight at 350 nm.
    assert!(
        drawn_single
            .shapes
            .iter()
            .any(|s| s.layer == "diff" && s.net == "vss" && s.rect.height() == 410)
    );
    assert!(
        drawn_single
            .shapes
            .iter()
            .filter(|s| s.layer == "diff" && s.net == "d")
            .all(|s| s.rect.height() == 350),
        "internal/non-tap regions must stay straight at 350 nm"
    );
}

#[test]
fn gate_head_enforces_marker_min_poly_width_and_keeps_diff_clearance() {
    use buffa::MessageField;
    use pdk_rust_proto::ledare::{
        GdsLayer, Layer, MarkerLayer, MarkerSpace, MosClassLayout, MosMarker,
    };

    let mut pdk = descriptor("gf180mcuD");
    let layout = pdk.layout.get_or_insert_default();
    layout.layers.push(Layer {
        name: "mark_wide_poly".into(),
        gds: MessageField::some(GdsLayer {
            layer: 215,
            datatype: 0,
            ..Default::default()
        }),
        min_width_nm: 500,
        min_space_nm: 500,
        ..Default::default()
    });
    layout.mos_markers.push(MosMarker {
        layer: "mark_wide_poly".into(),
        diffusion_enclosure_nm: 200,
        poly_enclosure_nm: 200,
        layers: vec![MarkerLayer {
            name: "poly".into(),
            min_width_nm: 420,
            ..Default::default()
        }],
        outside: ["diff", "poly", "nwell"]
            .into_iter()
            .map(|l| MarkerSpace {
                layer: l.into(),
                space_nm: 240,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    });
    layout.mos_classes = vec![
        MosClassLayout {
            device_class: "core".into(),
            markers: vec![],
            ..Default::default()
        },
        MosClassLayout {
            device_class: "thick_oxide".into(),
            markers: vec!["mark_wide_poly".into()],
            ..Default::default()
        },
    ];
    let base = Tech::new(pdk).expect("valid wide-poly tech");
    let wide = base.under(["mark_wide_poly"]).expect("wide-poly view");
    let grid = wide.grid();
    let poly_diff_space = wide
        .drawn_space("poly", Some("diff"), least_rows())
        .unwrap();

    let mk = |name: &str, d: &str, g: &str, s: &str, length: i64, fingers: i64| Group {
        device: name.into(),
        d: d.into(),
        g: g.into(),
        s: s.into(),
        b: "vss".into(),
        cell: "nfet_06v0".into(),
        device_class: "thick_oxide".into(),
        polarity: mos::NMOS,
        width: 1000,
        length,
        fingers,
        flipped: false,
        dummy: false,
        matched: false,
    };

    for (label, length, fingers) in [
        ("single_finger", 500, 1),
        ("multi_finger", 500, 3),
        ("narrow_single_finger", 300, 1),
    ] {
        let groups = [mk("M1", "d", "g", "vss", length, fingers)];
        let opts = RowOptions {
            widths: vec![1000],
            single: vec!["g".into()],
            ..RowOptions::default()
        };
        let row_base = mos::mos_row(&base, least_rows(), &groups, &opts).unwrap();
        let row_wide = mos::mos_row(&wide, least_rows(), &groups, &opts).unwrap();

        let head_of = |row: &mos::Row| -> Rect {
            row.shapes
                .iter()
                .filter(|s| s.layer == "poly" && s.rect.y1 <= 0)
                .map(|s| s.rect)
                .next()
                .expect("gate head poly")
        };
        let base_head = head_of(&row_base);
        let wide_head = head_of(&row_wide);

        assert!(
            wide_head.width() >= 420 && wide_head.height() >= 420,
            "{label}: gate head {wide_head} must be >= 420 nm in both dimensions"
        );
        assert_eq!(
            (
                wide_head.x0.rem_euclid(grid),
                wide_head.x1.rem_euclid(grid),
                wide_head.y0.rem_euclid(grid),
                wide_head.y1.rem_euclid(grid),
            ),
            (0, 0, 0, 0),
            "{label}: widened gate head {wide_head} must stay on grid"
        );
        assert_eq!(
            wide_head.y1, base_head.y1,
            "{label}: gate head top y1 must stay unchanged to keep diffusion clearance"
        );
        assert!(
            -wide_head.y1 >= poly_diff_space,
            "{label}: diffusion clearance {} < {poly_diff_space}",
            -wide_head.y1
        );
        assert_eq!(
            wide_head.y0,
            wide_head.y1 - 420,
            "{label}: gate head must extend downward to reach 420 nm height"
        );
        // Every gate finger must reach down to `head_bottom` (wide_head.y0) with no notch.
        let fingers_poly: Vec<Rect> = row_wide
            .shapes
            .iter()
            .filter(|s| s.layer == "poly" && s.rect.y1 > 0)
            .map(|s| s.rect)
            .collect();
        assert_eq!(fingers_poly.len(), fingers as usize, "{label}");
        for f in &fingers_poly {
            assert_eq!(
                f.y0, wide_head.y0,
                "{label}: gate finger {f} must track widened head_bottom {}",
                wide_head.y0
            );
        }
    }

    // Two adjacent narrow single-finger groups sharing diffusion keep >= poly space
    // between their widened 420 nm heads (`span_overhang`).
    let pair = [
        mk("M1", "mid", "g1", "d1", 300, 1),
        mk("M2", "vss", "g2", "mid", 300, 1),
    ];
    let row_pair = mos::mos_row(
        &wide,
        least_rows(),
        &pair,
        &RowOptions {
            marks: vec![mos::SHARE.into()],
            widths: vec![1000],
            single: vec!["g1".into(), "g2".into()],
            ..RowOptions::default()
        },
    )
    .unwrap();
    let mut heads: Vec<Rect> = row_pair
        .shapes
        .iter()
        .filter(|s| s.layer == "poly" && s.rect.y1 <= 0)
        .map(|s| s.rect)
        .collect();
    heads.sort_by_key(|r| r.x0);
    assert_eq!(heads.len(), 2);
    assert!(
        heads[1].x0 - heads[0].x1 >= wide.space("poly", None).unwrap(),
        "adjacent widened heads {heads:?} must keep poly min_space"
    );

    // Off-grid marker poly min_width_nm (421 nm on 5 nm grid) snaps head and
    // finger bottoms down onto the grid while keeping diffusion clearance.
    {
        let mut pdk_off = descriptor("gf180mcuD");
        let layout = pdk_off.layout.get_or_insert_default();
        layout.layers.push(Layer {
            name: "mark_off_grid".into(),
            gds: MessageField::some(GdsLayer {
                layer: 216,
                datatype: 0,
                ..Default::default()
            }),
            min_width_nm: 500,
            min_space_nm: 500,
            ..Default::default()
        });
        layout.mos_markers.push(MosMarker {
            layer: "mark_off_grid".into(),
            diffusion_enclosure_nm: 200,
            poly_enclosure_nm: 200,
            layers: vec![MarkerLayer {
                name: "poly".into(),
                min_width_nm: 421,
                ..Default::default()
            }],
            outside: ["diff", "poly", "nwell"]
                .into_iter()
                .map(|l| MarkerSpace {
                    layer: l.into(),
                    space_nm: 240,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        });
        let view = Tech::new(pdk_off)
            .expect("valid off-grid wide-poly tech")
            .under(["mark_off_grid"])
            .unwrap();
        let row = mos::mos_row(
            &view,
            least_rows(),
            &[mk("M1", "d", "g", "vss", 300, 1)],
            &RowOptions {
                widths: vec![1000],
                single: vec!["g".into()],
                ..RowOptions::default()
            },
        )
        .unwrap();
        let head = row
            .shapes
            .iter()
            .find(|s| s.layer == "poly" && s.rect.y1 <= 0)
            .expect("head")
            .rect;
        let finger = row
            .shapes
            .iter()
            .find(|s| s.layer == "poly" && s.rect.y1 > 0)
            .expect("finger")
            .rect;
        assert_eq!(head.y0.rem_euclid(grid), 0);
        assert_eq!(finger.y0, head.y0);
        assert_eq!(head.height(), 425);
        assert!(head.width() >= 421);
        assert!(-head.y1 >= poly_diff_space);
    }

    // Odd-grid-span adjacent heads (305 nm gates, 425 nm poly width, 400 nm
    // poly space): `span_overhang` uses the same snapped head geometry as
    // `draw_head_at`, keeping >= 400 nm between the drawn heads.
    {
        let mut pdk_odd = descriptor("gf180mcuD");
        let layout = pdk_odd.layout.get_or_insert_default();
        layout.layers.push(Layer {
            name: "mark_odd_span".into(),
            gds: MessageField::some(GdsLayer {
                layer: 217,
                datatype: 0,
                ..Default::default()
            }),
            min_width_nm: 500,
            min_space_nm: 500,
            ..Default::default()
        });
        layout.mos_markers.push(MosMarker {
            layer: "mark_odd_span".into(),
            diffusion_enclosure_nm: 200,
            poly_enclosure_nm: 200,
            layers: vec![MarkerLayer {
                name: "poly".into(),
                min_width_nm: 425,
                min_space_nm: 400,
                ..Default::default()
            }],
            outside: ["diff", "poly", "nwell"]
                .into_iter()
                .map(|l| MarkerSpace {
                    layer: l.into(),
                    space_nm: 240,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        });
        let view = Tech::new(pdk_odd)
            .expect("valid odd-span tech")
            .under(["mark_odd_span"])
            .unwrap();
        let odd_pair = [
            mk("M1", "mid", "g1", "d1", 305, 1),
            mk("M2", "vss", "g2", "mid", 305, 1),
        ];
        let row_odd = mos::mos_row(
            &view,
            least_rows(),
            &odd_pair,
            &RowOptions {
                marks: vec![mos::SHARE.into()],
                widths: vec![1000],
                single: vec!["g1".into(), "g2".into()],
                ..RowOptions::default()
            },
        )
        .unwrap();
        let mut odd_heads: Vec<Rect> = row_odd
            .shapes
            .iter()
            .filter(|s| s.layer == "poly" && s.rect.y1 <= 0)
            .map(|s| s.rect)
            .collect();
        odd_heads.sort_by_key(|r| r.x0);
        assert_eq!(odd_heads.len(), 2);
        assert!(
            odd_heads[1].x0 - odd_heads[0].x1 >= 400,
            "odd-span adjacent widened heads {odd_heads:?} must keep >= 400 nm poly space, got {}",
            odd_heads[1].x0 - odd_heads[0].x1
        );
    }

    // Diffusion break (`/`) keeps class-specific gate-head poly spacing across
    // the break (700 nm gates, 825 nm poly width, 1100 nm poly space).
    {
        let mut pdk_brk = descriptor("gf180mcuD");
        let layout = pdk_brk.layout.get_or_insert_default();
        layout.layers.push(Layer {
            name: "mark_break_poly".into(),
            gds: MessageField::some(GdsLayer {
                layer: 218,
                datatype: 0,
                ..Default::default()
            }),
            min_width_nm: 500,
            min_space_nm: 500,
            ..Default::default()
        });
        layout.mos_markers.push(MosMarker {
            layer: "mark_break_poly".into(),
            diffusion_enclosure_nm: 200,
            poly_enclosure_nm: 200,
            layers: vec![MarkerLayer {
                name: "poly".into(),
                min_width_nm: 825,
                min_space_nm: 1100,
                ..Default::default()
            }],
            outside: ["diff", "poly", "nwell"]
                .into_iter()
                .map(|l| MarkerSpace {
                    layer: l.into(),
                    space_nm: 240,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        });
        let view = Tech::new(pdk_brk)
            .expect("valid break-poly tech")
            .under(["mark_break_poly"])
            .unwrap();
        let brk_pair = [
            mk("M1", "d1", "g1", "s1", 700, 1),
            mk("M2", "d2", "g2", "s2", 700, 1),
        ];
        let row_brk = mos::mos_row(
            &view,
            least_rows(),
            &brk_pair,
            &RowOptions {
                marks: vec![mos::BREAK.into()],
                widths: vec![1000],
                single: vec!["g1".into(), "g2".into()],
                ..RowOptions::default()
            },
        )
        .unwrap();
        let mut brk_heads: Vec<Rect> = row_brk
            .shapes
            .iter()
            .filter(|s| s.layer == "poly" && s.rect.y1 <= 0)
            .map(|s| s.rect)
            .collect();
        brk_heads.sort_by_key(|r| r.x0);
        assert_eq!(brk_heads.len(), 2);
        assert!(
            brk_heads[1].x0 - brk_heads[0].x1 >= 1100,
            "widened heads across `/` {brk_heads:?} must keep >= 1100 nm poly space, got {}",
            brk_heads[1].x0 - brk_heads[0].x1
        );

        // Same gate net across `/` still draws two separate heads, so they must
        // keep >= 1100 nm poly space too.
        let same_net_pair = [
            mk("M1", "d1", "g1", "s1", 700, 1),
            mk("M2", "d2", "g1", "s2", 700, 1),
        ];
        let row_same = mos::mos_row(
            &view,
            least_rows(),
            &same_net_pair,
            &RowOptions {
                marks: vec![mos::BREAK.into()],
                widths: vec![1000],
                single: vec!["g1".into()],
                ..RowOptions::default()
            },
        )
        .unwrap();
        let mut same_heads: Vec<Rect> = row_same
            .shapes
            .iter()
            .filter(|s| s.layer == "poly" && s.rect.y1 <= 0)
            .map(|s| s.rect)
            .collect();
        same_heads.sort_by_key(|r| r.x0);
        assert_eq!(same_heads.len(), 2);
        assert!(
            same_heads[1].x0 - same_heads[0].x1 >= 1100,
            "same-net heads across `/` {same_heads:?} must keep >= 1100 nm poly space, got {}",
            same_heads[1].x0 - same_heads[0].x1
        );

        // Mirrored row with `axis == Some("gap")` (`M1 | M2`) keeps >= 1100 nm
        // between the drawn head and its mirror image across the axis.
        let row_gap = mos::mos_row(
            &view,
            least_rows(),
            &[mk("M1", "d1", "g1", "s1", 700, 1)],
            &RowOptions {
                axis: Some("gap".into()),
                widths: vec![1000],
                single: vec!["g1".into()],
                ..RowOptions::default()
            },
        )
        .unwrap();
        let gap_head = row_gap
            .shapes
            .iter()
            .find(|s| s.layer == "poly" && s.rect.y1 <= 0)
            .expect("mirrored gap head")
            .rect;
        let mirrored_gap = 2 * (row_gap.end - gap_head.x1);
        assert!(
            mirrored_gap >= 1100,
            "mirrored `gap` axis head {gap_head} (row end {}) must leave >= 1100 nm to its image, got {mirrored_gap}",
            row_gap.end
        );
    }

    // Class `poly`–`tap` spacing override (1000 nm) governs both the butted end
    // region (gate stem to tap) and the gate head clearance, and a marker's
    // `uncontacted_nm` (700 nm) floors contacted shared regions as well.
    {
        use pdk_rust_proto::ledare::Rule;
        let mut pdk_bt = descriptor("gf180mcuD");
        let layout = pdk_bt.layout.get_or_insert_default();
        layout.layers.push(Layer {
            name: "mark_butt_uncontacted".into(),
            gds: MessageField::some(GdsLayer {
                layer: 219,
                datatype: 0,
                ..Default::default()
            }),
            min_width_nm: 500,
            min_space_nm: 500,
            ..Default::default()
        });
        layout.mos_markers.push(MosMarker {
            layer: "mark_butt_uncontacted".into(),
            diffusion_enclosure_nm: 200,
            poly_enclosure_nm: 200,
            rules: vec![Rule {
                layer: "poly".into(),
                other: "tap".into(),
                space_nm: Some(1000),
                ..Default::default()
            }],
            uncontacted_nm: 700,
            outside: ["diff", "poly", "nwell"]
                .into_iter()
                .map(|l| MarkerSpace {
                    layer: l.into(),
                    space_nm: 240,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        });
        let view = Tech::new(pdk_bt)
            .expect("valid butted+uncontacted tech")
            .under(["mark_butt_uncontacted"])
            .unwrap();
        let poly_tap_drawn = view.drawn_space("poly", Some("tap"), least_rows()).unwrap();
        assert!(poly_tap_drawn >= 1000);

        let row_bt = mos::mos_row(
            &view,
            least_rows(),
            &[mk("M1", "d", "g", "vss", 700, 2)],
            &RowOptions {
                widths: vec![1000],
                butted: true,
                single: vec!["g".into()],
                ..RowOptions::default()
            },
        )
        .unwrap();
        let taps: Vec<Rect> = row_bt
            .shapes
            .iter()
            .filter(|s| s.layer == "tap")
            .map(|s| s.rect)
            .collect();
        assert!(!taps.is_empty(), "butted row must draw tap shapes");
        let mut gates: Vec<Rect> = row_bt
            .shapes
            .iter()
            .filter(|s| s.layer == "poly" && s.rect.y1 > 0)
            .map(|s| s.rect)
            .collect();
        gates.sort_by_key(|r| r.x0);
        assert_eq!(gates.len(), 2);
        // Contacted gate-to-gate spacing meets the 700 nm uncontacted_nm floor.
        assert!(
            gates[1].x0 - gates[0].x1 >= 700,
            "contacted shared region {} < 700 nm uncontacted_nm floor",
            gates[1].x0 - gates[0].x1
        );
        // Every gate stem and gate head clears every butted tap by >= poly_tap_drawn.
        let head = row_bt
            .shapes
            .iter()
            .find(|s| s.layer == "poly" && s.rect.y1 <= 0)
            .expect("butted gate head")
            .rect;
        for tap in &taps {
            assert!(
                tap.y0 - head.y1 >= poly_tap_drawn,
                "butted gate head {head} clears tap {tap} by {} < {poly_tap_drawn}",
                tap.y0 - head.y1
            );
            for gate in &gates {
                let dx = (gate.x0 - tap.x1).max(tap.x0 - gate.x1);
                assert!(
                    dx >= poly_tap_drawn,
                    "gate {gate} clears butted tap {tap} by {dx} < {poly_tap_drawn}"
                );
            }
        }
    }
}
