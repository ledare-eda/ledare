// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The widths, against values derived beside each test or recorded: the
//! segments that a width sizes, on m2 up or its layers, with the reason
//! that it says; its refusals; the width that names a net; and the regions
//! that a via's cuts fill with arrays, by the stated widths, a layer that
//! the width leaves out, a rail and the matched figure, and a landing's
//! track.

use circuit_rust_proto::ledare::{Netlist, module};
use geometry::Rect;

#[path = "../testing/graph_testing.rs"]
mod graph_testing;

use graph_testing::{graph, nets, pins_and_drawn, segment, tech, via};

use super::*;

fn width(name: &str, nets: &[&str], nm: i64, layers: &[&str], label: &str) -> Width {
    Width {
        name: name.into(),
        nets: nets.iter().map(|n| n.to_string()).collect(),
        nm,
        layers: layers.iter().map(|l| l.to_string()).collect(),
        label: label.into(),
        ..Default::default()
    }
}

type Found = (Vec<(String, i64)>, Vec<String>, Vec<(String, String)>);

fn sized(
    widths_given: Vec<Width>,
    segments: Option<Vec<Segment>>,
    frozen: bool,
) -> Result<Found, String> {
    let tech = tech("sky130A");
    let module = Module {
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["a".into(), "b".into(), "d".into()],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mut given = Graph {
        widths: widths_given,
        ..graph()
    };
    if let Some(segments) = segments {
        given.segments = segments;
    }
    let (pins, drawn) = pins_and_drawn();
    let request = Asking {
        module: &module,
        name: "blk",
        frozen,
        stated: &[],
    };
    widths(
        request,
        &given,
        &nets(),
        &pins,
        &drawn,
        &Ordered::new(),
        &tech,
    )
    .map(|(g, stated, sized)| {
        (
            g.segments
                .iter()
                .map(|s| (s.name.clone(), s.width))
                .collect(),
            stated.into_iter().collect(),
            sized.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
        )
    })
    .map_err(|e| e.to_string())
}

fn pairs(found: &[(&str, i64)]) -> Vec<(String, i64)> {
    found.iter().map(|&(n, w)| (n.to_string(), w)).collect()
}

#[test]
fn a_width_sizes_its_nets_segments_from_m2_up_or_on_its_layers() {
    assert_eq!(
        sized(vec![width("w", &["a"], 400, &[], "")], None, false),
        Ok((
            pairs(&[("s0", 400), ("s1", 0), ("s2", 0)]),
            vec!["s0".into()],
            vec![("s0".into(), "0.4 um wide by width w".into())]
        ))
    );
    assert_eq!(
        sized(vec![width("w", &["b"], 400, &["m3"], "")], None, false),
        Ok((
            pairs(&[("s0", 0), ("s1", 0), ("s2", 400)]),
            vec!["s2".into()],
            vec![("s2".into(), "0.4 um wide by width w".into())]
        ))
    );
    assert_eq!(
        sized(vec![width("w", &["b"], 400, &[], "wide b")], None, false),
        Ok((
            pairs(&[("s0", 0), ("s1", 0), ("s2", 400)]),
            vec!["s2".into()],
            vec![("s2".into(), "0.4 um wide by wide b".into())]
        ))
    );
    let (_, stated, sized) = sized(Vec::new(), None, true).expect("no widths");
    assert!(stated.is_empty() && sized.is_empty());
}

#[test]
fn the_widths_are_refused_where_they_cant_mean_anything() {
    let one = |w: Width| sized(vec![w], None, false);
    assert_eq!(
        one(width("w", &["a"], 100, &[], "")),
        Err("width w: s0 on m2 would be 0.1 um wide, under m2's least width, 0.14 um".into())
    );
    let own = vec![
        segment("s0", "m2", "pa", "j", 300),
        segment("s1", "m1", "pb", "k", 0),
        segment("s2", "m3", "pb", "k", 0),
    ];
    assert_eq!(
        sized(vec![width("w", &["a"], 400, &[], "")], Some(own), false),
        Err(
            "width w: s0 is 0.3 um wide by its own width, not 0.4 um: a net's wires are one width"
                .into()
        )
    );
    assert_eq!(
        one(width("w", &["b"], 400, &["m4"], "")),
        Err("width w: b has no segment on m4, so it sizes nothing".into())
    );
    assert_eq!(
        one(width("", &["a"], 400, &[], "")),
        Err("width '': widths need unique, nonempty names without a $ prefix".into())
    );
    assert_eq!(
        one(width("w", &["a"], 405, &[], "")),
        Err("width w: 0.405 um is an odd number of sky130A's 5 nm grid steps, which a wire centred on its points can't be".into())
    );
    assert_eq!(
        one(width("w", &["a"], 0, &[], "")),
        Err("width w: 0: a width is a whole number of nm, more than 0".into())
    );
    assert_eq!(
        one(width("w", &["z"], 400, &[], "")),
        Err("width w: z is no net of the graph, its pins or what is drawn before it".into())
    );
    assert_eq!(
        sized(
            vec![
                width("w", &["a"], 400, &[], ""),
                width("x", &["a"], 600, &[], "")
            ],
            None,
            false
        ),
        Err("width x: a is sized by w too: a net's wires are one width".into())
    );
    assert_eq!(
        sized(vec![width("w", &["a"], 400, &[], "")], None, true),
        Err("width w: min_width(\"a\", 400): blk is finished".into())
    );
}

#[test]
fn the_width_that_sizes_a_net_names_it() {
    let given = [
        width("w", &["a"], 400, &[], ""),
        width("x", &["b"], 400, &[], "wide b"),
    ];
    assert_eq!(named(&given, "b"), "wide b");
    assert_eq!(named(&given, "a"), "width w");
}

/// Realize array windows as pads and cuts; assertions inspect the drawing.
fn draw_arrays(
    tech: &Tech,
    top: &str,
    regions: &Ordered<String, Region>,
    around: devices::primitives::Around,
    landed: Vec<String>,
) -> Vec<devices::Shape> {
    let regions = regions
        .iter()
        .map(|(cut, r)| {
            let edges = [r.x0, r.y0, r.x1, r.y1].map(|n| i64::try_from(n).expect("small window"));
            (
                cut.clone(),
                Rect::new(edges[0], edges[1], edges[2], edges[3]),
            )
        })
        .collect();
    devices::primitives::via(
        tech,
        "m1",
        top,
        0,
        0,
        "a",
        &devices::primitives::Stack {
            regions,
            around,
            landed,
            ..Default::default()
        },
    )
    .expect("drawn array")
}

#[test]
fn stated_widths_fill_only_the_cut_layers_whose_wires_are_sized() {
    let tech = tech("sky130A");
    let v = via("v", "m1", "m3", Some("pa"), None);
    let meeting = [
        segment("s0", "m2", "v", "j", 900),
        segment("s2", "m3", "v", "k", 1100),
    ];
    let mut terminals = Ordered::new();
    terminals.insert(
        "pa".into(),
        Shape::new("m1", Rect::new(-200, -60, 200, 60), "a"),
    );
    for (stated, left, count) in [
        (vec!["s0", "s2"], vec![], 4),
        (vec!["s0"], vec![], 1),
        (vec!["s0", "s2"], vec!["m3".into()], 1),
        (vec![], vec![], 1),
    ] {
        let stated: BTreeSet<String> = stated.into_iter().map(String::from).collect();
        let regions = arrays(
            &tech,
            &v,
            &meeting,
            &stated,
            &BTreeSet::new(),
            &terminals,
            &BTreeSet::new(),
            &BTreeSet::new(),
            &Ordered::new(),
            &left,
            None,
        )
        .expect("array windows");
        let out = draw_arrays(&tech, "m3", &regions, vec![], vec![]);
        // A normal terminal admits no via1 array. At via2, the narrower
        // 900 nm wire minus two 85 nm end enclosures leaves 730 nm:
        // 2*200+200=600 fits, 3*200+2*200=1000 does not. Both axes
        // therefore hold two cuts only when both wires' widths are stated.
        assert_eq!(out.iter().filter(|s| s.layer == "via1").count(), 1);
        assert_eq!(out.iter().filter(|s| s.layer == "via2").count(), count);
    }
}

#[test]
fn a_short_rail_pins_array_fits_the_pin_both_ways() {
    // A cell's rail pin on gf180mcuD's m1, 500 nm by 1000 about the via's
    // point, upright and lying, under a stated 1.6 um m2 wire: the region
    // is held within the pin both ways, 500 across it and 1000 along it,
    // not as long as the wire is wide, where three via1 cuts, 1.3 um
    // before their enclosure, would stand past the pin. So it has two cuts
    // along the pin's length, 260 nm square and 260 apart, and its m1 pad
    // stays within the pin.
    let tech = tech("gf180mcuD");
    let v = via("v", "m1", "m2", Some("rail"), None);
    let meeting = [segment("w", "m2", "v", "j", 1600)];
    let stated: BTreeSet<String> = ["w".into()].into();
    let rails: BTreeSet<String> = ["rail".into()].into();
    for (pin, region) in [
        (Rect::new(-250, -500, 250, 500), (-250, -500, 250, 500)),
        (Rect::new(-500, -250, 500, 250), (-500, -250, 500, 250)),
    ] {
        let mut terminals = Ordered::new();
        terminals.insert("rail".into(), Shape::new("m1", pin, "a"));
        let regions = arrays(
            &tech,
            &v,
            &meeting,
            &stated,
            &BTreeSet::new(),
            &terminals,
            &rails,
            &BTreeSet::new(),
            &Ordered::new(),
            &[],
            None,
        )
        .expect("rail window");
        let found: Vec<(&str, Edges)> = regions
            .iter()
            .map(|(k, r)| (k.as_str(), (r.x0, r.y0, r.x1, r.y1)))
            .collect();
        assert_eq!(found, vec![("via1", region)], "{pin:?}");
        let out = draw_arrays(&tech, "m2", &regions, vec![], vec!["m1".into()]);
        let cuts: Vec<Rect> = out
            .iter()
            .filter(|s| s.layer == "via1")
            .map(|s| s.rect)
            .collect();
        assert_eq!(cuts.len(), 2, "{pin:?}: {cuts:?}");
        for cut in &cuts {
            assert_eq!((cut.width(), cut.height()), (260, 260));
        }
        for pad in out.iter().filter(|s| s.layer == "m1") {
            assert!(pin.contains(&pad.rect), "{pin:?}: {:?}", pad.rect);
        }
    }
}

#[test]
fn a_matched_rail_array_preserves_capacity_and_fits_the_rail_height() {
    let tech = tech("gf180mcuD");
    let v = via("v", "m1", "m2", Some("rail"), None);
    let meeting = [segment("w", "m2", "v", "j", 900)];
    let stated: BTreeSet<String> = ["w".into()].into();
    let rails: BTreeSet<String> = ["rail".into()].into();
    // The via1 regions. Along the rail, a region is as wide as the 900 nm
    // wire. Across it, it is as tall as the wire, but no taller than the
    // rail. gf180mcuD's own inset of via1 is 60 nm, the end enclosure by
    // m1 and by m2; the matched figure's is 120 nm. A matched region is
    // therefore wider by 2 * (120 - 60) = 120 nm each way, 1020 nm, and
    // then held to the rail's height across it. A plain region takes none
    // of that widening:
    // - 1020 nm rail, plain: 900 x min(900, 1020) = 900 x 900.
    // - 1020 nm rail, matched: 1020 x min(1020, 1020) = 1020 x 1020.
    // - 500 nm rail, plain: 900 x min(900, 500) = 900 x 500.
    // - 500 nm rail, matched: 1020 x min(500 + 120, 500) = 1020 x 500.
    // Widening the plain region too would make it 1020 x 1020 and 1020 x
    // 500. Not holding the matched region to the rail after widening would
    // make it 620 tall on the 500 nm rail.
    for (height, matched, region) in [
        (1020, false, (-450, -450, 450, 450)),
        (1020, true, (-510, -510, 510, 510)),
        (500, false, (-450, -250, 450, 250)),
        (500, true, (-510, -250, 510, 250)),
    ] {
        let mut terminals = Ordered::new();
        let rail = Rect::new(-5000, -height / 2, 5000, height / 2);
        terminals.insert("rail".into(), Shape::new("m1", rail, "a"));
        let around = if matched {
            vec![("via1".into(), vec![("m1".into(), 120), ("m2".into(), 120)])]
        } else {
            vec![]
        };
        let regions = arrays(
            &tech,
            &v,
            &meeting,
            &stated,
            &BTreeSet::new(),
            &terminals,
            &rails,
            &BTreeSet::new(),
            &Ordered::new(),
            &[],
            Some(&around),
        )
        .expect("rail window");
        let found: Vec<(&str, Edges)> = regions
            .iter()
            .map(|(k, r)| (k.as_str(), (r.x0, r.y0, r.x1, r.y1)))
            .collect();
        assert_eq!(found, vec![("via1", region)], "{height} {matched}");
        // The rail turned a quarter, upright, as a cell's rail pin after a
        // quarter turn: held across it in x, the region's x and y swapped.
        let mut turned = Ordered::new();
        turned.insert(
            "rail".into(),
            Shape::new("m1", Rect::new(-height / 2, -5000, height / 2, 5000), "a"),
        );
        let regions_turned = arrays(
            &tech,
            &v,
            &meeting,
            &stated,
            &BTreeSet::new(),
            &turned,
            &rails,
            &BTreeSet::new(),
            &Ordered::new(),
            &[],
            Some(&around),
        )
        .expect("rail window");
        let swapped: Vec<(&str, Edges)> = regions_turned
            .iter()
            .map(|(k, r)| (k.as_str(), (r.y0, r.x0, r.y1, r.x1)))
            .collect();
        assert_eq!(swapped, vec![("via1", region)], "{height} {matched}");
        let out = draw_arrays(&tech, "m2", &regions, around, vec!["m1".into()]);
        // The ordinary 900 nm region has 60 nm inset. A matched figure
        // adds 2*(120-60), giving 1020; its 120 nm inset leaves the same
        // 780 nm cut room: two 260 nm cuts at pitch 520, centres ±260.
        // Across a 500 nm rail the matched room is 500-240=260: one row.
        let rows = if height == 500 { 1 } else { 2 };
        let ys: Vec<i64> = if rows == 1 { vec![0] } else { vec![-260, 260] };
        let expected: BTreeSet<Rect> = [-260, 260]
            .into_iter()
            .flat_map(|x| {
                ys.iter()
                    .map(move |&y| Rect::new(x - 130, y - 130, x + 130, y + 130))
            })
            .collect();
        let cuts: BTreeSet<Rect> = out
            .iter()
            .filter(|s| s.layer == "via1")
            .map(|s| s.rect)
            .collect();
        assert_eq!(cuts.len(), 2 * rows);
        assert_eq!(cuts, expected);
        for pad in out.iter().filter(|s| s.layer == "m1") {
            assert!(rail.y0 <= pad.rect.y0 && pad.rect.y1 <= rail.y1);
            if matched {
                let half_y = if rows == 1 { 250 } else { 510 };
                assert_eq!(pad.rect, Rect::new(-510, -half_y, 510, half_y));
                for cut in &cuts {
                    assert!(pad.rect.contains(&cut.grown(120, 120).expect("figure")));
                }
            }
        }
    }
}

#[test]
fn a_rails_matched_figure_below_or_above_the_end_enclosure_keeps_cut_capacity() {
    let tech = tech("sky130A");
    let v = via("v", "m1", "m2", Some("rail"), None);
    let rail = Rect::new(-5000, -250, 5000, 250);
    let mut terminals = Ordered::new();
    terminals.insert("rail".into(), Shape::new("m1", rail, "a"));
    let stated = BTreeSet::from(["w".into()]);
    let rails = BTreeSet::from(["rail".into()]);
    for width in [640, 630] {
        for figure in [None, Some(80), Some(85), Some(100)] {
            let around = figure.map_or_else(Vec::new, |nm| {
                vec![("via1".into(), vec![("m1".into(), nm), ("m2".into(), nm)])]
            });
            let meeting = [segment("w", "m2", "v", "j", width)];
            let regions = arrays(
                &tech,
                &v,
                &meeting,
                &stated,
                &BTreeSet::new(),
                &terminals,
                &rails,
                &BTreeSet::new(),
                &Ordered::new(),
                &[],
                Some(&around),
            )
            .expect("rail window");
            let out = draw_arrays(&tech, "m2", &regions, around, vec!["m1".into()]);
            // Via1's 150 nm cuts at pitch 320 span 470. Ordinary end
            // enclosure 85 needs 470+2*85=640 nm: 630 cannot hold two.
            // A figure of 80 must not shrink that window; 85 is equal;
            // 100 expands it by 2*(100-85)=30 to preserve its cut room.
            // The 500 nm rail holds one row, even at the largest figure.
            let centres: &[i64] = if width == 640 { &[-160, 160] } else { &[0] };
            let expected: BTreeSet<Rect> = centres
                .iter()
                .map(|&x| Rect::new(x - 75, -75, x + 75, 75))
                .collect();
            let cuts: BTreeSet<Rect> = out
                .iter()
                .filter(|s| s.layer == "via1")
                .map(|s| s.rect)
                .collect();
            assert_eq!(cuts, expected, "{width} {figure:?}");
            let pad = out
                .iter()
                .find(|s| s.layer == "m1")
                .expect("lower pad")
                .rect;
            assert!(rail.y0 <= pad.y0 && pad.y1 <= rail.y1);
            if let Some(figure) = figure {
                for cut in &cuts {
                    assert!(pad.contains(&cut.grown(figure, figure).expect("figure")));
                }
            }
        }
    }
}

/// A region's edges, x0, y0, x1 and y1.
type Edges = (i128, i128, i128, i128);

#[test]
fn wide_wire_array_regions_keep_margins_past_64_bits() {
    // SKY130 via1: size=150, m1/m2 end enclosure=85, hence inset=85.
    // Both incident wires have W=2^63-2, even, so H=W/2=2^62-1.
    // A stated 100 nm enclosure adds excess 100-85=15 at EACH end;
    // a 9e18 enclosure adds 9e18-85. Thus their half spans are H+15
    // and H+9e18-85. Halving W before adding only one excess catches
    // both an overflowing W+2*excess and doubling the excess.
    // At via1 the native rail clips y to [-60,60], and x to its length,
    // from i64::MIN to i64::MAX, 2^64-1, which H+15 either side stays
    // within and H+9e18-85 passes, so that region stands from -2^63 to
    // 2^63-1, the rail's half rounded down either way; without a rail its
    // pin blocks that region. Via2 has no terminal or excess: [-H,H]^2.
    let tech = tech("sky130A");
    let v = via("v", "m1", "m3", Some("pa"), None);
    let wide = i64::MAX - 1;
    let meeting = [
        segment("s0", "m2", "v", "j", wide),
        segment("s2", "m3", "v", "k", wide),
    ];
    let mut terminals = Ordered::new();
    terminals.insert(
        "pa".to_string(),
        Shape::new("m1", Rect::new(i64::MIN, -60, i64::MAX, 60), "a"),
    );
    let names =
        |items: &[&str]| -> BTreeSet<String> { items.iter().map(|n| n.to_string()).collect() };
    let around: devices::primitives::Around = vec![(
        "via1".to_string(),
        vec![("m1".to_string(), 100), ("m2".to_string(), 100)],
    )];
    // Margins of 9 * 10^18 nm, which take the region's half past 64 bits.
    let vast: devices::primitives::Around = vec![(
        "via1".to_string(),
        vec![
            ("m1".to_string(), 9_000_000_000_000_000_000),
            ("m2".to_string(), 9_000_000_000_000_000_000),
        ],
    )];
    let half = i128::from(wide) / 2;
    let (low, high) = (i128::from(i64::MIN), i128::from(i64::MAX));
    for (rails, figure, expected) in [
        (
            vec!["pa"],
            Some(&vast),
            vec![
                ("via1", (low, -60, high, 60)),
                ("via2", (-half, -half, half, half)),
            ],
        ),
        (vec![], None, vec![("via2", (-half, -half, half, half))]),
        (
            vec!["pa"],
            Some(&around),
            vec![
                ("via1", (-half - 15, -60, half + 15, 60)),
                ("via2", (-half, -half, half, half)),
            ],
        ),
    ] {
        let found = arrays(
            &tech,
            &v,
            &meeting,
            &names(&["s0", "s2"]),
            &BTreeSet::new(),
            &terminals,
            &names(&rails),
            &BTreeSet::new(),
            &Ordered::new(),
            &[],
            figure,
        )
        .expect("regions");
        let found: Vec<(&str, Edges)> = found
            .iter()
            .map(|(k, r)| (k.as_str(), (r.x0, r.y0, r.x1, r.y1)))
            .collect();
        assert_eq!(found, expected, "{rails:?}");
    }
}

#[test]
fn a_landings_track_bounds_its_array_across() {
    let tech = tech("sky130A");
    let landing = via("l", "m2", "m3", None, Some(("t", "u")));
    let run = vec![segment("t0", "m2", "t", "u", 300)];
    let meeting = [segment("s5", "m3", "l", "k", 500), run[0].clone()];
    let stated: BTreeSet<String> = ["s5", "t0"].iter().map(|n| n.to_string()).collect();
    for (track, expected) in [
        (
            Some(run.clone()),
            vec![("via2".to_string(), (-150, -150, 150, 150))],
        ),
        (None, vec![]),
    ] {
        let mut tracks = Ordered::new();
        tracks.insert(
            "l".to_string(),
            Track {
                run: track,
                ends: ("t".into(), "u".into()),
            },
        );
        let found = arrays(
            &tech,
            &landing,
            &meeting,
            &stated,
            &BTreeSet::new(),
            &Ordered::new(),
            &BTreeSet::new(),
            &BTreeSet::new(),
            &tracks,
            &[],
            None,
        )
        .expect("regions");
        let found: Vec<(String, (i128, i128, i128, i128))> = found
            .iter()
            .map(|(k, r)| (k.clone(), (r.x0, r.y0, r.x1, r.y1)))
            .collect();
        assert_eq!(found, expected);
    }
}

#[test]
fn a_grid_whose_two_steps_pass_64_bits_refuses_an_odd_step_width() {
    // sky130A's rules on a grid of 2^62 nm, whose two steps no 64 bits
    // hold: the width's odd number of steps, refused, not an overflow.
    use buffa::Message;
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("SKY130A").expect("an rlocation path");
    let bytes = std::fs::read(runfiles.rlocation(&path).expect("the descriptor")).expect("read");
    let mut pdk = pdk_rust_proto::ledare::Pdk::decode_from_slice(&bytes).expect("decodes");
    pdk.grid_nm = 1 << 62;
    let tech = Tech::new(pdk).expect("rules");
    let module = Module {
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["a".into(), "b".into(), "d".into()],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let given = Graph {
        widths: vec![width("wide", &["a"], 400, &[], "")],
        ..graph()
    };
    let (pins, drawn) = pins_and_drawn();
    let request = Asking {
        module: &module,
        name: "blk",
        frozen: false,
        stated: &[],
    };
    assert_eq!(
        widths(
            request,
            &given,
            &nets(),
            &pins,
            &drawn,
            &Ordered::new(),
            &tech
        )
        .map(|_| ()),
        Err(Error::Layout(
            "width wide: 0.4 um is an odd number of sky130A's 4611686018427387904 nm grid \
             steps, which a wire centred on its points can't be"
                .into()
        ))
    );
}

#[test]
fn width_reasons_use_the_label_else_the_whole_literal_name() {
    for (name, label, reason) in [
        ("wide", "width(a, 1000)", "width(a, 1000)"),
        ("wide", "", "width wide"),
        ("width(a, 1000)", "", "width width(a, 1000)"),
    ] {
        let (segments, stated, reasons) =
            sized(vec![width(name, &["a"], 1000, &[], label)], None, false).expect("legal width");
        // 1000 nm is even in 5 nm grid steps, above m2's least width.
        // Only s0 belongs to a on m2; the reason copies the label or
        // prefixes the complete name, without parsing its spelling.
        assert_eq!(segments, pairs(&[("s0", 1000), ("s1", 0), ("s2", 0)]));
        assert_eq!(stated, ["s0"]);
        assert_eq!(reasons, [("s0".into(), format!("1 um wide by {reason}"))]);
    }
}

#[test]
fn a_wide_non_rail_terminal_pin_holds_a_cut_array_bounded_both_ways() {
    // A child cell's vertical m3 supply column pin under a 2.5 um m4 wire on
    // gf180mcuD: via3 cuts are 260 nm, end enclosure 60 nm (inset 60), space
    // 260 nm, array_space 360 nm at 4x4.
    // - 2.5 x 10 um column: 2.5 x 2.5 um region -> 4x4 = 16 cuts (2120 nm span)
    // - 4.0 x 10 um column: bounded by wire width 2.5 um -> 4x4 = 16 cuts
    // - 1.5 x 10 um column: 1.5 x 2.5 um region -> 3x5 = 15 cuts (< 4x4)
    // - 2.5 x 1.0 um short pin: 2.5 x 1.0 um region -> 5x2 = 10 cuts
    // - 0.38 x 0.90 um pin: exact fit for 1x2 = 2 cuts
    let tech = tech("gf180mcuD");
    let v = via("v", "m3", "m4", Some("col"), None);
    let meeting = [segment("w", "m4", "v", "j", 2500)];
    let stated: BTreeSet<String> = ["w".into()].into();
    let terminal_pins: BTreeSet<String> = ["col".into()].into();
    for (pin, expected_region, expected_cuts) in [
        (
            Rect::new(-1250, -5000, 1250, 5000),
            (-1250, -1250, 1250, 1250),
            16,
        ),
        (
            Rect::new(-2000, -5000, 2000, 5000),
            (-1250, -1250, 1250, 1250),
            16,
        ),
        (
            Rect::new(-750, -5000, 750, 5000),
            (-750, -1250, 750, 1250),
            15,
        ),
        (
            Rect::new(-1250, -500, 1250, 500),
            (-1250, -500, 1250, 500),
            10,
        ),
        (Rect::new(-190, -450, 190, 450), (-190, -450, 190, 450), 2),
    ] {
        let mut terminals = Ordered::new();
        terminals.insert("col".into(), Shape::new("m3", pin, "a"));
        let regions = arrays(
            &tech,
            &v,
            &meeting,
            &stated,
            &BTreeSet::new(),
            &terminals,
            &BTreeSet::new(),
            &terminal_pins,
            &Ordered::new(),
            &[],
            None,
        )
        .expect("terminal pin window");
        let found: Vec<(&str, Edges)> = regions
            .iter()
            .map(|(k, r)| (k.as_str(), (r.x0, r.y0, r.x1, r.y1)))
            .collect();
        assert_eq!(found, vec![("via3", expected_region)], "{pin:?}");
        let drawn_regions = regions
            .iter()
            .map(|(cut, r)| {
                (
                    cut.clone(),
                    Rect::new(
                        i64::try_from(r.x0).expect("i64"),
                        i64::try_from(r.y0).expect("i64"),
                        i64::try_from(r.x1).expect("i64"),
                        i64::try_from(r.y1).expect("i64"),
                    ),
                )
            })
            .collect();
        let out = devices::primitives::via(
            &tech,
            "m3",
            "m4",
            0,
            0,
            "a",
            &devices::primitives::Stack {
                regions: drawn_regions,
                landed: vec!["m3".into(), "m4".into()],
                ..Default::default()
            },
        )
        .expect("drawn array");
        assert_eq!(
            out.iter().filter(|s| s.layer == "via3").count(),
            expected_cuts,
            "{pin:?}"
        );
        for pad in out.iter().filter(|s| s.layer == "m3") {
            assert!(pin.contains(&pad.rect), "{pin:?}: {:?}", pad.rect);
        }
    }
    // Omitting m3 in layers= still skips the via3 array.
    let mut terminals = Ordered::new();
    terminals.insert(
        "col".into(),
        Shape::new("m3", Rect::new(-1250, -5000, 1250, 5000), "a"),
    );
    let left_out = arrays(
        &tech,
        &v,
        &meeting,
        &stated,
        &BTreeSet::new(),
        &terminals,
        &BTreeSet::new(),
        &terminal_pins,
        &Ordered::new(),
        &["m3".into()],
        None,
    )
    .expect("left out");
    assert!(left_out.is_empty());
}

#[test]
fn a_narrow_non_rail_terminal_pin_skips_array_without_crashing() {
    // Narrow non-rail terminal pins cannot hold two cuts (including pins
    // narrower than twice the end enclosure): arrays() omits their region so
    // lowering falls back cleanly to 1-cut or 2-cut choices.
    let gf = tech("gf180mcuD");
    let v_gf = via("v", "m3", "m4", Some("col"), None);
    let meeting_gf = [segment("w", "m4", "v", "j", 2500)];
    let stated: BTreeSet<String> = ["w".into()].into();
    let terminal_pins: BTreeSet<String> = ["col".into()].into();
    for pin in [
        // Narrower than 2 * inset (120 nm).
        Rect::new(-50, -5000, 50, 5000),
        // Least m3 width (280 nm): 280 - 120 = 160 < 260 (cut size).
        Rect::new(-140, -5000, 140, 5000),
        // Wide enough for one cut (380..890 nm), but not two (needs 900 nm).
        Rect::new(-445, -445, 445, 445),
    ] {
        let mut terminals = Ordered::new();
        terminals.insert("col".into(), Shape::new("m3", pin, "a"));
        let regions = arrays(
            &gf,
            &v_gf,
            &meeting_gf,
            &stated,
            &BTreeSet::new(),
            &terminals,
            &BTreeSet::new(),
            &terminal_pins,
            &Ordered::new(),
            &[],
            None,
        )
        .expect("narrow gf180 pin");
        assert!(regions.is_empty(), "{pin:?}: {regions:?}");
    }
    // On sky130A, m2 least width is 140 nm while via2 inset is 85 nm
    // (2 * 85 = 170 > 140): must omit rather than emit an un-insettable region.
    let sky = tech("sky130A");
    let v_sky = via("v", "m2", "m3", Some("col"), None);
    let meeting_sky = [segment("w", "m3", "v", "j", 2000)];
    let mut terminals = Ordered::new();
    terminals.insert(
        "col".into(),
        Shape::new("m2", Rect::new(-70, -1000, 70, 1000), "a"),
    );
    let regions = arrays(
        &sky,
        &v_sky,
        &meeting_sky,
        &stated,
        &BTreeSet::new(),
        &terminals,
        &BTreeSet::new(),
        &terminal_pins,
        &Ordered::new(),
        &[],
        None,
    )
    .expect("narrow sky130 pin");
    assert!(regions.is_empty(), "{regions:?}");
}

#[test]
fn an_unmatched_terminal_pin_with_matched_around_checks_capacity_at_matched_inset() {
    // An unmatched m1 terminal pin whose via1 is joined to a matched device on
    // m1 (around = 120 nm on m1 and m2 on gf180mcuD): inset is 120 nm (not 60).
    // Two cuts need 260 + 2*120 = 500 across and 2*260 + 260 + 2*120 = 1020 along.
    let tech = tech("gf180mcuD");
    let v = via("v", "m1", "m2", Some("pin"), None);
    let meeting = [segment("w", "m2", "v", "j", 900)];
    let stated: BTreeSet<String> = ["w".into()].into();
    let terminal_pins: BTreeSet<String> = ["pin".into()].into();
    let around: devices::primitives::Around =
        vec![("via1".into(), vec![("m1".into(), 120), ("m2".into(), 120)])];
    // 900 x 900 pin: fits 2x2 at ordinary inset (60), but only 1x1 at matched
    // inset (120, needs 1020) -> skipped.
    let mut small = Ordered::new();
    small.insert(
        "pin".into(),
        Shape::new("m1", Rect::new(-450, -450, 450, 450), "a"),
    );
    assert!(
        arrays(
            &tech,
            &v,
            &meeting,
            &stated,
            &BTreeSet::new(),
            &small,
            &BTreeSet::new(),
            &terminal_pins,
            &Ordered::new(),
            &[],
            Some(&around),
        )
        .expect("matched small")
        .is_empty()
    );
    // 1020 x 500 pin: excess expands 900 -> 1020, held clamps to 1020 x 500 ->
    // 2x1 cuts fit at 120 nm inset.
    let mut wide = Ordered::new();
    wide.insert(
        "pin".into(),
        Shape::new("m1", Rect::new(-510, -250, 510, 250), "a"),
    );
    let regions = arrays(
        &tech,
        &v,
        &meeting,
        &stated,
        &BTreeSet::new(),
        &wide,
        &BTreeSet::new(),
        &terminal_pins,
        &Ordered::new(),
        &[],
        Some(&around),
    )
    .expect("matched wide");
    let found: Vec<(&str, Edges)> = regions
        .iter()
        .map(|(k, r)| (k.as_str(), (r.x0, r.y0, r.x1, r.y1)))
        .collect();
    assert_eq!(found, vec![("via1", (-510, -250, 510, 250))]);
}

#[test]
fn stated_width_disagreeing_with_continued_strip_identifies_both_declarations() {
    let mut given = graph();
    given.segments[0].width = 500; // continued strip width = 500 nm
    given
        .widths
        .push(width("wide_a", &["a"], 1000, &[], "width(a, 1000)"));
    let (pins, drawn) = pins_and_drawn();
    let module = Module {
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["a".into(), "b".into(), "d".into()],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let request = Asking {
        module: &module,
        name: "blk",
        frozen: false,
        stated: &[],
    };
    let mut continued = Ordered::new();
    continued.insert("s0".to_string(), vec!["x1_right".to_string()]);
    let err = widths(
        request,
        &given,
        &nets(),
        &pins,
        &drawn,
        &continued,
        &tech("sky130A"),
    )
    .expect_err("stated width disagreeing with continued strip must fail");
    let msg = format!("{err:?}");
    assert!(
        msg.contains("width(a, 1000)") && msg.contains("x1_right") && msg.contains("0.5 um"),
        "{msg}"
    );
}
