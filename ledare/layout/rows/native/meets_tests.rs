// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Rows of cells that meet: the rows edge to edge, their pins touching and
//! their metal joined, and each refusal of a meet.

use tech::LeastRows;

use super::*;
use crate::Error;
use crate::declarations::{Half, Instances, Pins};
use crate::native::fixtures::{
    beside, frame, geometry_of, given_changed, given_in, m3, mos, rect, tap, tech,
};
use crate::native::{Failure, Frame, Placement, Row, StatedGap, place, place_frames};
use crate::text::Value;

/// The DAC's rows: its comparator, XC, over its arrays, XP | XN, XP
/// mirrored.
fn dac_rows() -> Vec<Native> {
    vec![
        Native::Instances(Instances {
            left: vec!["XC".into()],
            right: None,
            name: Value::from("comparator"),
            mirrored: Vec::new(),
            turned: Vec::new(),
            source: Some("dac.stk:3".into()),
        }),
        Native::Instances(Instances {
            left: vec!["XP".into()],
            right: Some(vec!["XN".into()]),
            name: Value::from("arrays"),
            mirrored: vec!["XP".into()],
            turned: Vec::new(),
            source: Some("dac.stk:4".into()),
        }),
    ]
}

/// The DAC's meets: each array's top under the comparator's input of
/// its net.
fn dac_meets() -> Vec<Meet> {
    let pins = |row: &str, half: Half, net: &str| Pins {
        row: row.to_string(),
        half,
        net: net.to_string(),
        filter: None,
    };
    [("topp", Half::Left), ("topn", Half::Right)]
        .into_iter()
        .map(|(net, half)| Meet {
            a: pins("comparator", Half::Whole, net),
            b: pins("arrays", half, net),
            source: Some("dac.stk:9".into()),
        })
        .collect()
}

/// `rows` of the DAC placed on `pdk`, `gaps` between them, with
/// `meets`.
fn dac(pdk: &str, rows: &[Native], gaps: &[StatedGap], meets: &[Meet]) -> Placing<Placement> {
    given_in(pdk, "dac", |given| {
        place(given, rows, gaps, None, &[], meets, &[], &[])
    })
}

#[test]
fn a_meet_that_moves_abutting_halves_by_nothing_keeps_them_edge_to_edge() {
    // The arrays' halves abut at their own left edges, which stand at
    // the axis, their vss rails meeting there; the comparator's inputs
    // stand over the halves' columns, 350 nm either side of the axis,
    // so that the meets move the halves by 0 nm. Moved so, the halves
    // stand where they abut, edge to edge, as the first placement put
    // them, and keep no rule between them there.
    for pdk in ["gf180mcuD", "sky130A"] {
        let found = given_changed(
            pdk,
            "dac",
            |libraries: &mut BTreeMap<String, cell_rust_proto::ledare::Library>| {
                geometry_of(libraries, "half").abutting =
                    vec![circuit_rust_proto::ledare::port::Edge::LEFT.into()];
                let latch = geometry_of(libraries, "latch");
                for (net, by) in [("inp", 200), ("inn", -200)] {
                    let at = latch
                        .shapes
                        .iter_mut()
                        .filter(|s| s.net == net)
                        .map(|s| s.rect.get_or_insert_default())
                        .chain(
                            latch
                                .pins
                                .iter_mut()
                                .filter(|p| p.net == net)
                                .map(|p| p.rect.get_or_insert_default()),
                        );
                    for rect in at {
                        rect.x0 += by;
                        rect.x1 += by;
                    }
                }
            },
            |given| {
                place(
                    given,
                    &dac_rows(),
                    &[StatedGap::Nm(0)],
                    None,
                    &[],
                    &dac_meets(),
                    &[],
                    &[],
                )
            },
        )
        .expect("placed");
        // Each half's box from its own x = 0 out, the left mirrored:
        // both placed at x = 0, their boxes meeting at the axis.
        let at: Vec<(i64, bool)> = found.rows[1]
            .placements
            .iter()
            .map(|p| (p.transform.x, p.transform.mirror))
            .collect();
        assert_eq!(at, [(0, true), (0, false)], "{pdk}");
    }
}

#[test]
fn a_meet_that_joins_its_cells_metal_into_wide_metal_is_refused() {
    // gf180mcuD's m5, wide from 10 um both ways: the comparator's inputs
    // each an m5 plate 11 um across and 5.5 tall at its bottom, a pin,
    // inp's with a narrow stub up and a pad of x 510 nm above it, past
    // MT.2a's 460 from a narrow plate; each array's top an m5 plate 11 um
    // across and 5.5 tall at its top, a pin. The meets join each input's
    // plate to its array's along their long edges, 11 by 11.5 um, wide
    // metal, which neither plate is alone: the stub would stand 510 nm
    // from the pad, under MT.2b's 600, which the comparator's cell never
    // kept. The meet is refused, at its source.
    let shape =
        |layer: &str, net: &str, r: cell_rust_proto::ledare::Rect| cell_rust_proto::ledare::Shape {
            layer: layer.to_string(),
            net: net.to_string(),
            rect: buffa::MessageField::some(r),
            ..Default::default()
        };
    let pin =
        |layer: &str, net: &str, r: cell_rust_proto::ledare::Rect| cell_rust_proto::ledare::Pin {
            layer: layer.to_string(),
            net: net.to_string(),
            rect: buffa::MessageField::some(r),
            ..Default::default()
        };
    // The inputs' plates `inp` and `inn` tall, the arrays' `top`.
    let plated = |inp: i64, inn: i64, top: i64| {
        move |libraries: &mut BTreeMap<String, cell_rust_proto::ledare::Library>| {
            let latch = geometry_of(libraries, "latch");
            latch.shapes.retain(|s| s.layer != "m3");
            latch.pins.retain(|p| p.layer != "m3");
            for (net, x0, x1, tall) in [("inp", -11500, -500, inp), ("inn", 500, 11500, inn)] {
                latch.shapes.push(shape("m5", net, rect(x0, 0, x1, tall)));
                latch.pins.push(pin("m5", net, rect(x0, 0, x1, tall)));
            }
            latch
                .shapes
                .push(shape("m5", "inp", rect(-6250, inp, -5750, inp + 500)));
            latch
                .shapes
                .push(shape("m5", "x", rect(-6250, inp + 1010, -5750, inp + 1500)));
            let half = geometry_of(libraries, "half");
            half.shapes.retain(|s| s.layer != "m3");
            half.pins.retain(|p| p.layer != "m3");
            half.shapes
                .push(shape("m5", "top", rect(0, 300, 11000, 300 + top)));
            half.pins
                .push(pin("m5", "top", rect(0, 300, 11000, 300 + top)));
        }
    };
    let place = |inp: i64, inn: i64, top: i64| {
        given_changed("gf180mcuD", "dac", plated(inp, inn, top), |given| {
            place(
                given,
                &dac_rows(),
                &[StatedGap::Nm(0)],
                None,
                &[],
                &dac_meets(),
                &[],
                &[],
            )
        })
    };
    let refused = |net: &str, half: &str, array: &str| {
        Err(Failure::Error(Error::Rows(format!(
            "dac.stk:9: meet(contact_set(comparator, net(\"{net}\")), contact_set({half}(arrays), \
             net(\"{net}\"))): where rows comparator and arrays meet, the metal of XC and {array} \
             on m5 joins into wide metal, which the pieces of XC and {array} alone aren't: \
             each cell keeps from its other metal only what its own pieces ask, and its \
             margins by its own shapes"
        ))))
    };
    assert_eq!(place(5500, 5500, 5500), refused("topp", "left", "XP"));
    // Only the right-hand input's plate tall enough that its join is
    // wide: the right-hand meet is refused, whose pins are of it, not
    // the left-hand one, which the rows' first meet is.
    assert_eq!(place(3500, 5500, 5500), refused("topn", "right", "XN"));
    // Plates 4.5 um tall join 9.5 um up with the stub, narrow: they meet.
    let found = place(4500, 4500, 4500).expect("placed");
    assert_eq!(found.rows[1].envelope.y1, found.rows[0].envelope.y0);
}

#[test]
fn rows_that_meets_join_into_wide_metal_together_are_refused_by_the_final_check() {
    // gf180mcuD's m5, wide from 10 um both ways: three rows of a cell
    // each, X1, X2 and X3, each an m5 plate of vss 11 um across and
    // 3.5 tall, its pin, and two meets, of the top row's to the middle
    // one's and of the middle's to the bottom's. Each meet joins two
    // plates 7 um tall, narrow, which its own check passes; the three
    // join 10.5 um tall, wide metal, which none of their cells held its
    // plate to. The check of the final geometry refuses it, at the first
    // meet whose pins are of it.
    let plate = |name: &str| cell_rust_proto::ledare::Library {
        cells: vec![cell_rust_proto::ledare::Cell {
            name: name.to_string(),
            body: Some(cell_rust_proto::ledare::cell::Body::from(
                cell_rust_proto::ledare::Geometry {
                    shapes: vec![cell_rust_proto::ledare::Shape {
                        layer: "m5".to_string(),
                        net: "vss".to_string(),
                        rect: buffa::MessageField::some(rect(0, 0, 11000, 3500)),
                        ..Default::default()
                    }],
                    pins: vec![cell_rust_proto::ledare::Pin {
                        layer: "m5".to_string(),
                        net: "vss".to_string(),
                        rect: buffa::MessageField::some(rect(0, 0, 11000, 3500)),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            )),
            ..Default::default()
        }],
        top: name.to_string(),
        pdk: "gf180mcuD".to_string(),
        ..Default::default()
    };
    let row = |name: &str, instance: &str| {
        Native::Instances(Instances {
            left: vec![instance.to_string()],
            right: None,
            name: Value::from(name),
            mirrored: Vec::new(),
            turned: Vec::new(),
            source: Some("plates.stk:2".into()),
        })
    };
    let meet = |a: &str, b: &str, line: usize| Meet {
        a: Pins {
            row: a.to_string(),
            half: Half::Whole,
            net: "vss".to_string(),
            filter: None,
        },
        b: Pins {
            row: b.to_string(),
            half: Half::Whole,
            net: "vss".to_string(),
            filter: None,
        },
        source: Some(format!("plates.stk:{line}")),
    };
    let place = |rows: &[Native], meets: &[Meet]| {
        given_changed(
            "gf180mcuD",
            "top",
            |libraries: &mut BTreeMap<String, cell_rust_proto::ledare::Library>| {
                libraries.insert("unit".to_string(), plate("unit"));
                libraries.insert("double".to_string(), plate("double"));
            },
            |given| {
                let gaps = vec![StatedGap::Nm(0); rows.len() - 1];
                place(given, rows, &gaps, None, &[], meets, &[], &[])
            },
        )
    };
    let three = [row("upper", "X1"), row("middle", "X2"), row("lower", "X3")];
    let meets = [meet("upper", "middle", 5), meet("middle", "lower", 6)];
    assert_eq!(
        place(&three, &meets),
        Err(Failure::Error(Error::Rows(
            "plates.stk:5: meet(contact_set(upper, net(\"vss\")), contact_set(middle, net(\"vss\"))): \
             where rows upper and middle meet, the metal of X1, X2 and X3 on m5 joins into \
             wide metal, which the pieces of X1, X2 and X3 alone aren't: each cell keeps \
             from its other metal only what its own pieces ask, and its margins by its own \
             shapes"
                .to_string()
        )))
    );
    // Two of the rows, one meet: 7 um tall, narrow, edge to edge.
    let found = place(&three[..2], &meets[..1]).expect("placed");
    assert_eq!(found.rows[0].envelope.y0, found.rows[1].envelope.y1);
}

#[test]
fn rows_of_cells_that_meet_stand_edge_to_edge_their_pins_touching() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let found = dac(pdk, &dac_rows(), &[StatedGap::Nm(0)], &dac_meets()).expect("placed");
        let [comparator, arrays] = found.rows.as_slice() else {
            panic!("two rows");
        };
        // The comparator on its own axis, the arrays' top at its bottom.
        assert_eq!(comparator.placements[0].transform.x, 0, "{pdk}");
        assert_eq!(arrays.envelope.y1, comparator.envelope.y0, "{pdk}");
        // The least that the lowering keeps the rows' offsets apart, the
        // arrays' height: no gap.
        assert_eq!(found.least, [arrays.envelope.height()], "{pdk}");
        // Each array's top pin under the comparator's input of its net,
        // touching it.
        let contact = |row: &Row, name: &str| {
            row.contacts
                .iter()
                .find(|c| c.name == name)
                .unwrap_or_else(|| panic!("{name}"))
                .shape
                .rect
        };
        for (input, top) in [
            ("comparator.XC.inp", "arrays.XP.top"),
            ("comparator.XC.inn", "arrays.XN.top"),
        ] {
            let (a, b) = (contact(comparator, input), contact(arrays, top));
            assert!(a.touches(&b), "{pdk} {a} {b}");
            assert_eq!(a.x0 + a.x1, b.x0 + b.x1, "{pdk} {a} {b}");
        }
        // Without the meets, the arrays' columns keep m3's space across
        // a seam from the inputs' facing them, whatever their widths
        // (`seams`: sky130A's m3.3c, 400 nm, and on gf180mcuD the relaxed
        // space at which the layout draws m3, 310): a gap pinned at 0 is
        // then as far as the rules ask.
        let apart = dac(pdk, &dac_rows(), &[StatedGap::Nm(0)], &[]).expect("placed");
        let space = crate::seams::space(
            &tech(pdk),
            LeastRows::default(),
            "m3",
            "m3",
            &["m1", "m2", "m3"].into(),
        )
        .expect("m3's");
        assert_eq!(space, if pdk == "sky130A" { 400 } else { 310 }, "{pdk}");
        assert_eq!(
            apart.rows[0].envelope.y0 - apart.rows[1].envelope.y1,
            space,
            "{pdk}"
        );
    }
}

#[test]
fn a_meet_across_a_gap_not_pinned_between_rows_not_neighbours_or_whose_pins_don_t_touch_is_refused()
{
    let opening = "dac.stk:9: meet(contact_set(comparator, net(\"topp\")), \
                   contact_set(left(arrays), net(\"topp\"))): ";
    let refusal =
        |rows: &[Native], gaps: &[StatedGap]| match dac("sky130A", rows, gaps, &dac_meets()) {
            Err(Failure::Error(Error::Rows(words))) => words,
            found => panic!("{found:?}"),
        };
    assert_eq!(
        refusal(&dac_rows(), &[StatedGap::AtLeast(0)]),
        format!(
            "{opening}the gap between rows comparator and arrays is auto, which a lowering \
             may widen: a meet's pins join by touching, so pin that gap at 0"
        )
    );
    assert_eq!(
        refusal(&dac_rows(), &[StatedGap::Nm(100)]),
        format!(
            "{opening}XC's pin of topp and XP's of topp don't touch: rows comparator and \
             arrays stand 100 nm apart, as the gap stated between them or the rules between \
             their other shapes ask"
        )
    );
    let mut between = dac_rows();
    between.insert(1, tap("ground", "vss"));
    assert_eq!(
        refusal(&between, &[StatedGap::Nm(0), StatedGap::Nm(0)]),
        format!(
            "{opening}rows comparator and arrays aren't neighbours, so their pins can't \
             touch: a meet joins the pins of two neighbouring rows"
        )
    );
    // Frames side by side: a meet joins two rows of one frame, and one
    // whose rows stand in two frames is refused, as the frames stand by
    // the rules between their shapes.
    let [comparator, arrays] = <[Native; 2]>::try_from(dac_rows()).expect("two rows");
    let found = beside(
        "sky130A",
        "dac",
        &[
            frame("upper", vec![comparator]),
            frame("lower", vec![arrays]),
        ],
        &dac_meets(),
    );
    let Err(Failure::Error(Error::Rows(words))) = found else {
        panic!("a meet across frames is refused: {found:?}");
    };
    assert_eq!(
        words,
        format!(
            "{opening}it joins row 'comparator' of frame 'upper' to row 'arrays' of frame \
             'lower', but a meet joins two rows of one frame: frames side by side stand as \
             far apart as the rules between their shapes ask, their cells' among them, so \
             that no cell abuts another frame's; join the two by the routing, or place both \
             rows in one frame"
        )
    );
}

#[test]
fn a_meet_of_one_frame_s_rows_stands_beside_another_frame() {
    // The DAC's comparator over its arrays, their meets' pins touching,
    // as in one frame, in a frame beside one of a tap and a transistor.
    for pdk in ["gf180mcuD", "sky130A"] {
        let alone = dac(pdk, &dac_rows(), &[StatedGap::Nm(0)], &dac_meets())
            .expect("the DAC's rows placed alone");
        let found = given_in(pdk, "dac", |given| {
            place_frames(
                given,
                &[
                    Some(Frame {
                        name: "dac".to_string(),
                        rows: dac_rows(),
                        gaps: vec![StatedGap::Nm(0)],
                        images: Vec::new(),
                    }),
                    frame(
                        "beside",
                        vec![tap("ground", "vss"), mos("nmos", "MN", "up")],
                    ),
                ],
                &[],
                &Value::from("top"),
                &[],
                None,
                None,
                &dac_meets(),
                &[],
            )
        })
        .expect("a meet of one frame's rows placed beside another frame");
        // The DAC's frame stands first, where its rows stand alone, its
        // cells where the meets put them.
        let at = |placed: &Placement| -> Vec<(String, geometry::Transform)> {
            (placed.rows.iter())
                .flat_map(|r| r.placements.iter())
                .map(|p| (p.name.clone(), p.transform))
                .collect()
        };
        let theirs: Vec<_> = at(&found)
            .into_iter()
            .filter(|(name, _)| name != "MN")
            .collect();
        assert_eq!(theirs, at(&alone), "{pdk}");
        assert_eq!(found.frames[0].offset, 0, "{pdk}");
    }
}

#[test]
fn a_meet_of_pins_that_no_metal_backs_is_refused_at_its_source() {
    // The arrays' top pins and the comparator's inputs, their m3
    // columns gone, are pins alone: they touch, but no metal joins
    // them, which the meet's check reads on each of its pins' layers.
    let found = given_changed(
        "gf180mcuD",
        "dac",
        |libraries: &mut BTreeMap<String, cell_rust_proto::ledare::Library>| {
            geometry_of(libraries, "half")
                .shapes
                .retain(|s| s.net != "top");
            geometry_of(libraries, "latch")
                .shapes
                .retain(|s| s.net != "inp" && s.net != "inn");
        },
        |given| {
            place(
                given,
                &dac_rows(),
                &[StatedGap::Nm(0)],
                None,
                &[],
                &dac_meets(),
                &[],
                &[],
            )
        },
    );
    let Err(Failure::Error(Error::Rows(words))) = found else {
        panic!("{found:?}");
    };
    assert_eq!(
        words,
        "dac.stk:9: meet(contact_set(comparator, net(\"topp\")), \
         contact_set(left(arrays), net(\"topp\"))): the metal of topp on m3 at the pins of \
         rows comparator and arrays doesn't join where they meet: neither row's cells draw \
         metal of it at the pins there, and pins join only by their metal"
    );
}

#[test]
fn a_meet_whose_pins_metal_joins_merged_on_each_layer_is_placed() {
    // Each array's column holds a rectangle of its own net within its
    // pin that stops 100 nm short of the seam, which the column covers:
    // merged, the metal joins, and the rectangle adds nothing. Taken
    // alone, it would stand under m3's space from the comparator's.
    let placed = given_changed(
        "gf180mcuD",
        "dac",
        |libraries: &mut BTreeMap<String, cell_rust_proto::ledare::Library>| {
            geometry_of(libraries, "half")
                .shapes
                .push(m3("top", 250, 850, 450, 1100));
        },
        |given| {
            place(
                given,
                &dac_rows(),
                &[StatedGap::Nm(0)],
                None,
                &[],
                &dac_meets(),
                &[],
                &[],
            )
        },
    );
    assert!(placed.is_ok(), "{placed:?}");
}

#[test]
fn a_meet_whose_pins_metal_doesn_t_join_at_the_seam_is_refused() {
    let opening = "dac.stk:9: meet(contact_set(comparator, net(\"topp\")), \
                   contact_set(left(arrays), net(\"topp\"))): ";
    let refusal = |change: &dyn Fn(&mut BTreeMap<String, cell_rust_proto::ledare::Library>)| {
        match given_changed("gf180mcuD", "dac", change, |given| {
            place(
                given,
                &dac_rows(),
                &[StatedGap::Nm(0)],
                None,
                &[],
                &dac_meets(),
                &[],
                &[],
            )
        }) {
            Err(Failure::Error(Error::Rows(words))) => words,
            found => panic!("{found:?}"),
        }
    };
    // Each array's top pin reaches its top edge, but its metal stops
    // 200 nm short of it: the pins touch, their metal doesn't, a gap
    // under m3's space in the net that the meet joins.
    let words = refusal(&|libraries| {
        let half = geometry_of(libraries, "half");
        let column = half
            .shapes
            .iter_mut()
            .find(|s| s.net == "top")
            .expect("the top column");
        column.rect.get_or_insert_default().y1 = 1000;
    });
    let unjoined = format!(
        "{opening}the metal of topp on m3 at the pins of rows comparator and arrays \
         doesn't join where they meet: comparator's at "
    );
    assert!(words.starts_with(&unjoined), "{words}");
    assert!(
        words.contains("stand 200 nm apart, under m3's space of"),
        "{words}"
    );
    // The pins wider, and each array's metal within its pin a column to
    // the seam and a bar across the pin stopping 100 nm short of it,
    // under the comparator's inputs' metal as wide as the pins: the
    // metal joins at the column, but leaves a notch either side of it,
    // 100 nm tall, under m3's space.
    fn widened(libraries: &mut BTreeMap<String, cell_rust_proto::ledare::Library>) {
        let half = geometry_of(libraries, "half");
        half.shapes.push(m3("top", 100, 900, 600, 1100));
        let pin = half
            .pins
            .iter_mut()
            .find(|p| p.net == "top")
            .expect("its pin");
        *pin.rect.get_or_insert_default() = rect(100, 800, 600, 1200);
        let latch = geometry_of(libraries, "latch");
        latch.shapes.push(m3("inp", -800, 0, -300, 400));
        latch.shapes.push(m3("inn", 300, 0, 800, 400));
        for (net, x0, x1) in [("inp", -800, -300), ("inn", 300, 800)] {
            let pin = latch
                .pins
                .iter_mut()
                .find(|p| p.net == net)
                .expect("its pin");
            *pin.rect.get_or_insert_default() = rect(x0, 0, x1, 400);
        }
    }
    let words = refusal(&widened);
    assert!(words.starts_with(&unjoined), "{words}");
    assert!(
        words.contains("stand 100 nm apart, under m3's space of"),
        "{words}"
    );
    // The same with the bar reaching the seam: one piece, which joins.
    let placed = given_changed(
        "gf180mcuD",
        "dac",
        |libraries: &mut BTreeMap<String, cell_rust_proto::ledare::Library>| {
            widened(libraries);
            let half = geometry_of(libraries, "half");
            let bar = half.shapes.last_mut().expect("the bar");
            bar.rect.get_or_insert_default().y1 = 1200;
        },
        |given| {
            place(
                given,
                &dac_rows(),
                &[StatedGap::Nm(0)],
                None,
                &[],
                &dac_meets(),
                &[],
                &[],
            )
        },
    );
    assert!(placed.is_ok(), "{placed:?}");
    // A bar on each array's top stem, within its pin but past it either
    // side, stopping 200 nm short of the seam, under the comparator's
    // inputs' wider metal: the bar is of the pin's conductor, which the
    // meet joins, and the meet's own check finds the notch between it
    // and the comparator's metal, 200 nm under m3's space.
    let words = refusal(&|libraries| {
        geometry_of(libraries, "half")
            .shapes
            .push(m3("top", 0, 900, 700, 1000));
        let latch = geometry_of(libraries, "latch");
        latch.shapes.push(m3("inp", -900, 0, -200, 300));
        latch.shapes.push(m3("inn", 200, 0, 900, 300));
    });
    assert!(words.starts_with(&unjoined), "{words}");
    assert!(
        words.contains("stand 200 nm apart, under m3's space of"),
        "{words}"
    );
}

#[test]
fn a_meet_whose_metal_joins_in_a_neck_is_refused() {
    // gf180mcuD: each input of the comparator an m3 bar 1 um long away
    // from the axis, each array's top an m3 bar 1 um long towards it,
    // their pins the 100 nm where the bars' ends stand one over the
    // other. Each pin is backed by its bar, the pins touch and the
    // bars meet edge to edge with no notch, but over 100 nm: the joined
    // metal crosses the seam in a neck under M3.1's least width, 280 nm.
    let bar = |net: &str, r: cell_rust_proto::ledare::Rect| cell_rust_proto::ledare::Shape {
        layer: "m3".to_string(),
        net: net.to_string(),
        rect: buffa::MessageField::some(r),
        ..Default::default()
    };
    let pin = |net: &str, r: cell_rust_proto::ledare::Rect| cell_rust_proto::ledare::Pin {
        layer: "m3".to_string(),
        net: net.to_string(),
        rect: buffa::MessageField::some(r),
        ..Default::default()
    };
    let found = given_changed(
        "gf180mcuD",
        "dac",
        |libraries: &mut BTreeMap<String, cell_rust_proto::ledare::Library>| {
            let latch = geometry_of(libraries, "latch");
            latch.shapes.retain(|s| s.layer != "m3");
            latch.pins.retain(|p| p.layer != "m3");
            for (net, metal, at) in [
                (
                    "inp",
                    rect(-2450, 0, -1450, 400),
                    rect(-1550, 0, -1450, 400),
                ),
                ("inn", rect(1450, 0, 2450, 400), rect(1450, 0, 1550, 400)),
            ] {
                latch.shapes.push(bar(net, metal));
                latch.pins.push(pin(net, at));
            }
            let half = geometry_of(libraries, "half");
            half.shapes.retain(|s| s.layer != "m3");
            half.pins.retain(|p| p.layer != "m3");
            half.shapes.push(bar("top", rect(200, 800, 1200, 1200)));
            half.pins.push(pin("top", rect(1100, 800, 1200, 1200)));
        },
        |given| {
            place(
                given,
                &dac_rows(),
                &[StatedGap::Nm(0)],
                None,
                &[],
                &dac_meets(),
                &[],
                &[],
            )
        },
    );
    let Err(Failure::Error(Error::Rows(words))) = found else {
        panic!("a neck is refused: {found:?}");
    };
    assert!(
        words.starts_with(
            "dac.stk:9: meet(contact_set(comparator, net(\"topp\")), contact_set(left(arrays), \
             net(\"topp\"))): the metal of topp on m3 at the pins of rows comparator and arrays \
             doesn't join where they meet: comparator's and arrays's meet only from"
        ),
        "{words}"
    );
    assert!(
        words.ends_with("100 nm, under m3's least width of 280 nm, a neck of the joined metal"),
        "{words}"
    );
}

#[test]
fn a_meet_joins_the_metal_merged_with_its_pins_as_theirs() {
    // gf180mcuD: each array's top column with two strips of its net
    // 15 nm wide beside it, outside its pin, from the rail up to its top
    // edge, as the cell's own lowering widens a long line under G13
    // (the CDAC's top-plate column, 280 nm to 310). The strips are of
    // the pin's conductor, merged with its column, so the meet joins
    // them with the comparator's input as its pin's metal: the rows
    // stand edge to edge, the pins touching. Held as other metal, the
    // strips would keep m3's relaxed 310 nm from the comparator's pin of
    // their net, which faces them, and the rows would stand that far
    // apart, the pins not touching.
    let found = given_changed(
        "gf180mcuD",
        "dac",
        |libraries: &mut BTreeMap<String, cell_rust_proto::ledare::Library>| {
            let half = geometry_of(libraries, "half");
            half.shapes.push(m3("top", 185, 300, 200, 1200));
            half.shapes.push(m3("top", 500, 300, 515, 1200));
        },
        |given| {
            place(
                given,
                &dac_rows(),
                &[StatedGap::Nm(0)],
                None,
                &[],
                &dac_meets(),
                &[],
                &[],
            )
        },
    )
    .expect("placed");
    let [comparator, arrays] = found.rows.as_slice() else {
        panic!("two rows");
    };
    assert_eq!(arrays.envelope.y1, comparator.envelope.y0);
}
