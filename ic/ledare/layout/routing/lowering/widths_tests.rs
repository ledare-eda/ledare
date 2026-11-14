//! The widths as widths.py gives them, each value the Python's from a
//! scratch run: the segments that a width sizes, on m2 up or its layers,
//! with the reason that it says; its refusals; the width that names a net;
//! and the regions that a via's cuts fill with arrays, by the stated
//! widths, a layer that the width leaves out, a rail and the matched
//! figure, and a landing's track.

use circuit_rust_proto::ledare::{Netlist, module};

#[path = "graph_testing.rs"]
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
    widths(request, &given, &nets(), &pins, &drawn, &tech)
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
        Err("width w: width(\"a\", 400): blk is finished".into())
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

#[test]
fn a_vias_cuts_fill_arrays_where_stated_widths_meet_it() {
    let tech = tech("sky130A");
    let v = via("v", "m1", "m3", Some("pa"), None);
    let meeting = [
        segment("s0", "m2", "v", "j", 400),
        segment("s2", "m3", "v", "k", 600),
    ];
    let mut terminals = Ordered::new();
    terminals.insert(
        "pa".to_string(),
        Shape::new("m1", Rect::new(-200, -60, 200, 60), "a"),
    );
    let set = |names: &[&str]| {
        names
            .iter()
            .map(|n| n.to_string())
            .collect::<BTreeSet<String>>()
    };
    // A figure's enclosures of via1's cuts: 100 nm, past m1's and m2's own
    // 85 nm end enclosure, grows the array's region along the rail, its
    // height capped at the rail's; 80 nm, short of it, leaves it as it is.
    let enclosed = |nm: i64| -> devices::primitives::Around {
        vec![(
            "via1".to_string(),
            vec![("m1".to_string(), nm), ("m2".to_string(), nm)],
        )]
    };
    let (past, short) = (enclosed(100), enclosed(80));
    for (stated, left, rails, figure, expected) in [
        (
            vec!["s0", "s2"],
            vec![],
            vec![],
            None,
            vec![("via2", (-200, -200, 200, 200))],
        ),
        (vec!["s0"], vec![], vec![], None, vec![]),
        (vec!["s0", "s2"], vec!["m3"], vec![], None, vec![]),
        (
            vec!["s0", "s2"],
            vec![],
            vec!["pa"],
            None,
            vec![
                ("via1", (-200, -60, 200, 60)),
                ("via2", (-200, -200, 200, 200)),
            ],
        ),
        (
            vec!["s0", "s2"],
            vec![],
            vec!["pa"],
            Some(&past),
            vec![
                ("via1", (-215, -60, 215, 60)),
                ("via2", (-200, -200, 200, 200)),
            ],
        ),
        (
            vec!["s0", "s2"],
            vec![],
            vec!["pa"],
            Some(&short),
            vec![
                ("via1", (-200, -60, 200, 60)),
                ("via2", (-200, -200, 200, 200)),
            ],
        ),
    ] {
        let left: Vec<String> = left.iter().map(|l| l.to_string()).collect();
        let found = arrays(
            &tech,
            &v,
            &meeting,
            &set(&stated),
            &BTreeSet::new(),
            &terminals,
            &set(&rails),
            &Ordered::new(),
            &left,
            figure,
        )
        .expect("regions");
        let found: Vec<(String, (i128, i128, i128, i128))> = found
            .iter()
            .map(|(k, r)| (k.clone(), (r.x0, r.y0, r.x1, r.y1)))
            .collect();
        let expected: Vec<(String, (i128, i128, i128, i128))> =
            expected.iter().map(|&(k, r)| (k.to_string(), r)).collect();
        assert_eq!(found, expected, "{stated:?} {left:?} {rails:?}");
    }
}

/// A region's edges, x0, y0, x1 and y1.
type Edges = (i128, i128, i128, i128);

#[test]
fn the_arrays_of_the_widest_wires_are_the_pythons() {
    // Wires 2^63 - 2 nm wide, whose regions' margins pass 64 bits before
    // they are halved: widths.py's regions, from a scratch run of it.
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
        Shape::new("m1", Rect::new(-200, -60, 200, 60), "a"),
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
    let (half, past) = (4_611_686_018_427_387_903, 13_611_686_018_427_387_818);
    for (rails, figure, expected) in [
        (
            vec!["pa"],
            Some(&vast),
            vec![
                ("via1", (-past, -60, past, 60)),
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
fn a_grid_whose_two_steps_pass_64_bits_refuses_a_width_as_the_python_does() {
    // sky130A's rules on a grid of 2^62 nm, whose two steps no 64 bits
    // hold: the width's odd number of steps, in the Python's words, from a
    // scratch run, not an overflow.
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
        widths(request, &given, &nets(), &pins, &drawn, &tech).map(|_| ()),
        Err(Error::Layout(
            "width wide: 0.4 um is an odd number of sky130A's 4611686018427387904 nm grid \
             steps, which a wire centred on its points can't be"
                .into()
        ))
    );
}
