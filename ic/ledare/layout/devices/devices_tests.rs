//! What the devices' Python tests, which test the drawing through
//! primitives.py, mos.py and passives.py, can't reach: Python's arithmetic
//! and words, the private steps that rows/building_test.py once called
//! (`_strip_cuts`, `_matched_dimensions`), and the orders that Python's
//! dicts kept, on each PDK's descriptor.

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
fn divisions_round_down_as_python_s() {
    assert_eq!(floor(7, 2), Ok(3));
    assert_eq!(floor(-7, 2), Ok(-4));
    assert_eq!(floor(-8, 2), Ok(-4));
    assert_eq!(floor(7, -2), Ok(-4));
    assert_eq!(ceil(7, 2), Ok(4));
    assert_eq!(ceil(-7, 2), Ok(-3));
    assert_eq!(floor(1, 0), Err(Error::Tech(tech::Error::NoGrid)));
}

#[test]
fn an_empty_rectangle_is_python_s_error() {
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
fn a_row_of_cuts_stands_in_python_s_odd_region() {
    // `Rect(-w // 2, ...)` floors -w, so an odd region is a nm wider on the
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
fn a_row_s_marks_are_named_as_python_s_tuples() {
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
            "a row of 2 groups has 1 marks between them, each one of ('', '~', '/'), not ('x',)"
                .to_string()
        ))
    );
}

#[test]
fn a_tap_s_strips_without_room_keep_their_cuts() {
    // A tap whose strips hold no more cuts than it has keeps them where they
    // are: filling a tap's strips twice changes nothing.
    for name in PDKS {
        let t = tech(name);
        let d = mos::dimensions(&t, least_rows(), t.width("poly").unwrap()).unwrap();
        for half in [340, 1000, 2210] {
            let row = mos::tap_row(
                &t,
                least_rows(),
                "ptap",
                "vss",
                -half,
                half,
                TapOptions {
                    contact_rows: 1,
                    ..TapOptions::default()
                },
            )
            .unwrap();
            let again = mos::strip_cuts(&t, row.shapes.clone(), &d.straps, "vss").unwrap();
            assert_eq!(again, row.shapes, "{name}, {} nm", 2 * half);
        }
    }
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
fn a_tap_column_s_extents_are_named_as_python_s_dict() {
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
fn python_s_words_for_what_a_drawing_reads_of_its_values() {
    assert_eq!(
        single(Vec::<i64>::new()),
        Err(Error::Value(
            "not enough values to unpack (expected 1, got 0)".to_string()
        ))
    );
    assert_eq!(
        single(vec![1, 2]),
        Err(Error::Value(
            "too many values to unpack (expected 1)".to_string()
        ))
    );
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
        mos::mos_row(&t, least_rows(), &[lead, group], &options),
        Err(Error::KeyInt(0))
    );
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
    let empty = Group {
        fingers: -1,
        ..Group::default()
    };
    assert!(mos::shares(&empty, &empty, "").is_err());
}
