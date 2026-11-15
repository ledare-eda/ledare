//! The arrays' rule's selection and the checks of the drawn cuts, each
//! answer the Python's (scratch/step7c/probe.py's `array_cases`): on
//! cluster_cases.py's cases, each cut a via of its own on gf180mcuD's via2,
//! the gaps that the lowering reads (`cluster_gaps`), where the decks read
//! an array under its space (`unspaced_arrays`), the check of the drawn
//! cuts (`check_clusters`) and the rule's selection of the cuts as fixed
//! footprints (`array_rule`); and the square case with its first via's cuts
//! drawn before the routing. And more cases, each reaching a branch that
//! those don't (`MORE`, the probe's `array_more_cases`), sums past 64 bits
//! among them (its `array_wide_cases`); a cluster whose gap a grid step
//! past the reach passes 64 bits, on a small raster (its
//! `array_wide_cluster_case`); and a pass's selection's gap refused past
//! them (`gaps_held`).

#[path = "request_testing.rs"]
mod request_testing;

use super::*;

const LAYER: &str = "via2";
const SIZE: i64 = 260;

/// `columns` x `rows` cuts' corners, `space` apart, from (x, y)
/// (cluster_cases.py's `grid`).
fn grid(x: i64, y: i64, columns: i64, rows: i64, space: i64) -> Vec<(i64, i64)> {
    let mut found = Vec::new();
    for i in 0..columns {
        for j in 0..rows {
            found.push((x + i * (SIZE + space), y + j * (SIZE + space)));
        }
    }
    found
}

/// A via of its own at each of `corners` (`cuts`).
fn cuts(corners: &[(i64, i64)]) -> Vec<(String, Shape)> {
    corners
        .iter()
        .enumerate()
        .map(|(k, &(x, y))| {
            (
                format!("v{k}"),
                Shape::new(LAYER, Rect::new(x, y, x + SIZE, y + SIZE), "a"),
            )
        })
        .collect()
}

fn stagger(dx: i64, dy: i64) -> Vec<(i64, i64)> {
    let pitch = 2 * SIZE + 2 * dx;
    let mut found = Vec::new();
    for i in 0..4 {
        for j in 0..4 {
            found.push((i * pitch + (j % 2) * (SIZE + dx), j * (SIZE + dy)));
        }
    }
    found
}

fn square(gap: i64) -> Vec<(i64, i64)> {
    let side = 2 * SIZE + 260;
    let mut found = Vec::new();
    for (x, y) in [
        (0, 0),
        (side + gap, 0),
        (0, side + gap),
        (side + gap, side + gap),
    ] {
        found.extend(grid(x, y, 2, 2, 260));
    }
    found
}

/// cluster_cases.py's `CASES`, in its order.
fn cases() -> Vec<(&'static str, Vec<(String, Shape)>)> {
    let corner = 4 * (SIZE + 360) - 360;
    let mut checker = Vec::new();
    for i in 0..8 {
        for j in 0..8 {
            if (i + j) % 2 == 0 {
                checker.push((i * (SIZE + 250), j * (SIZE + 250)));
            }
        }
    }
    let joined =
        |a: Vec<(i64, i64)>, b: Vec<(i64, i64)>| a.into_iter().chain(b).collect::<Vec<_>>();
    vec![
        ("stagger", cuts(&stagger(40, 300))),
        ("checker", cuts(&checker)),
        ("square", cuts(&square(400))),
        ("square_apart", cuts(&square(405))),
        (
            "thin",
            cuts(&joined(
                grid(0, 0, 2, 8, 260),
                grid(2 * SIZE + 260 + 300, 0, 6, 2, 260),
            )),
        ),
        (
            "cored",
            cuts(&joined(
                grid(0, 0, 4, 4, 360),
                grid(corner + 300, 0, 8, 2, 260),
            )),
        ),
        (
            "diagonal",
            cuts(&joined(
                grid(0, 0, 4, 4, 360),
                vec![(corner + 250, corner + 255)],
            )),
        ),
        ("spaced", cuts(&grid(0, 0, 4, 4, 300))),
        (
            "few",
            cuts(&joined(
                grid(0, 0, 4, 3, 260),
                vec![(4 * (SIZE + 260) - 260 + 300, 0)],
            )),
        ),
    ]
}

fn gaps_text(found: &Asked) -> String {
    let mut items: Vec<(String, Vec<String>, i128)> = found
        .iter()
        .map(|((layer, pair), gap)| (layer.clone(), pair.iter().cloned().collect(), *gap))
        .collect();
    items.sort();
    items
        .iter()
        .map(|(layer, pair, gap)| format!("{layer} {} {gap}", pair.join(",")))
        .collect::<Vec<_>>()
        .join("; ")
}

fn rule_text(c: &Clusters) -> String {
    let mut pairs: Vec<(String, Vec<String>)> = c
        .pairs
        .iter()
        .map(|(layer, pair)| (layer.clone(), pair.iter().cloned().collect()))
        .collect();
    pairs.sort();
    let pairs: Vec<String> = pairs
        .iter()
        .map(|(layer, pair)| format!("{layer} {}", pair.join(",")))
        .collect();
    let gaps: Vec<String> = c
        .gaps
        .iter()
        .map(|(layer, (a, b))| format!("{layer} {a} {b}"))
        .collect();
    let tight: Vec<String> = c
        .tight
        .iter()
        .map(|(v, layer)| format!("{v} {layer}"))
        .collect();
    let before: Vec<String> = c
        .before
        .iter()
        .map(|((v, layer), b)| {
            let holders: Vec<String> = b.holders.iter().cloned().collect();
            let crowded = if b.crowded { "True" } else { "False" };
            format!("{v} {layer} {} {crowded}", holders.join(","))
        })
        .collect();
    format!(
        "pairs [{}] gaps [{}] tight [{}] before [{}]",
        pairs.join("; "),
        gaps.join("; "),
        tight.join("; "),
        before.join("; ")
    )
}

fn check_text(tech: &Tech, cuts: &[(String, Shape)], before: &[Shape]) -> String {
    match check_clusters(tech, cuts, before) {
        Ok(()) => "ok".into(),
        Err(Error::Metric(metric::Error::Fault(text))) => format!("fault: {text}"),
        Err(error) => panic!("{error:?}"),
    }
}

fn selection(tech: &Tech, cuts: &[(String, Shape)], before: &[Shape]) -> String {
    let footprints: Vec<Footprint> = cuts.iter().map(|(o, s)| placing::fixed(o, s)).collect();
    let before: Vec<(Footprint, Shape)> = before
        .iter()
        .map(|s| (placing::fixed("existing geometry", s), s.clone()))
        .collect();
    let mut c = Constraints::new(tech.grid(), &[], metric::Native);
    rule_text(&array_rule(tech, &mut c, &footprints, &before).expect("a selection"))
}

#[test]
fn the_rule_reads_cuts_as_the_python_reads_them() {
    let tech = Tech::new(request_testing::descriptor("gf180mcuD")).expect("the rules");
    let mut found: Vec<(String, String, String, String, String)> = Vec::new();
    for (name, cuts) in cases() {
        let shapes: Vec<Shape> = cuts.iter().map(|(_, s)| s.clone()).collect();
        found.push((
            name.into(),
            gaps_text(&cluster_gaps(&tech, &cuts, &BTreeSet::new()).expect("the gaps")),
            unspaced_arrays(&tech, &shapes, &[])
                .expect("the decks' reading")
                .join(" | "),
            check_text(&tech, &cuts, &[]),
            selection(&tech, &cuts, &[]),
        ));
    }
    let (_, square) = cases().into_iter().nth(2).expect("the square");
    let before: Vec<Shape> = square[..4].iter().map(|(_, s)| s.clone()).collect();
    let ours = &square[4..];
    let shapes: Vec<Shape> = ours.iter().map(|(_, s)| s.clone()).collect();
    found.push((
        "square before".into(),
        String::new(),
        unspaced_arrays(&tech, &shapes, &before)
            .expect("the decks' reading")
            .join(" | "),
        check_text(&tech, ours, &before),
        selection(&tech, ours, &before),
    ));
    let expected: Vec<(String, String, String, String, String)> = EXPECTED
        .iter()
        .map(|&(a, b, c, d, e)| (a.into(), b.into(), c.into(), d.into(), e.into()))
        .collect();
    assert_eq!(found.len(), expected.len());
    for (f, e) in found.iter().zip(&expected) {
        assert_eq!(f, e, "{}", e.0);
    }
}

#[test]
fn a_selections_gap_past_64_bits_is_refused() {
    // A grid step past the reach at 2^63 - 1 nm, held, and a nm more,
    // refused in the Python's words (the probe's `array_wide_cases`).
    let mut clusters = Clusters::default();
    for (past, expected) in [
        (i128::from(i64::MAX), None),
        (
            i128::from(i64::MAX) + 1,
            Some(
                "the gap a grid step past the arrays' reach on via1: 9223372036854775808 nm, past \
                 the 64 bits in which its message holds it",
            ),
        ),
    ] {
        clusters.gaps.insert("via1".into(), (360, past));
        let found = match gaps_held(&clusters) {
            Ok(()) => None,
            Err(Error::Layout(text)) => Some(text),
            Err(error) => panic!("{error:?}"),
        };
        assert_eq!(found.as_deref(), expected, "{past}");
    }
}

#[test]
fn a_cluster_whose_gap_passes_64_bits_reads_as_the_pythons() {
    // A reach past 63 bits whose closing's raster stays small, as every
    // coordinate is a multiple of h = 2^62 - 1: via2's reach 2h, A sixteen
    // coincident cuts (0, 0, h, h), an array under its space, and B one cut
    // (h, 0, 2h, h) beside them. The gap that they ask, a grid step past the
    // reach, passes 64 bits, and the check compares the cuts with it, each
    // answer the Python's (scratch/step7c/probe.py's
    // `array_wide_cluster_case`).
    let h = (1i64 << 62) - 1;
    let mut descriptor = request_testing::descriptor("gf180mcuD");
    let layout = descriptor.layout.get_or_insert_default();
    for cut in layout.cuts.iter_mut().filter(|c| c.name == "via2") {
        cut.array_reach_nm = 2 * h;
    }
    let tech = Tech::new(descriptor).expect("the rules");
    let mut cuts: Vec<(String, Shape)> = (0..16)
        .map(|_| {
            (
                "A".to_string(),
                Shape::new(LAYER, Rect::new(0, 0, h, h), "a"),
            )
        })
        .collect();
    cuts.push((
        "B".into(),
        Shape::new(LAYER, Rect::new(h, 0, 2 * h, h), "a"),
    ));
    assert_eq!(
        gaps_text(&cluster_gaps(&tech, &cuts, &BTreeSet::new()).expect("the gaps")),
        "via2 A,B 9223372036854775811"
    );
    assert_eq!(
        check_text(&tech, &cuts, &[]),
        "fault: gf180mcuD's decks would read the lowering's cuts as an array under its space, \
         where the arrays' rule held no gap between the vias, a fault of the lowering: [('via2', \
         ['A', 'B'], 9223372036854775811)]"
    );
    assert_eq!(
        selection(&tech, &cuts, &[]),
        "pairs [] gaps [via2 360 9223372036854775811] tight [A via2] before []"
    );
}

#[test]
fn a_closing_past_the_rasters_squares_is_refused() {
    // A 4 x 4 array 520 nm apart on via2 with the arrays' reach at 14,902
    // nm, whose closing by half of it is 31,624 squares of 1 nm both ways,
    // a little past the raster's limit: refused before the raster is built
    // in each reading, the gaps that the lowering reads, its check, the
    // decks' and the rule's selection of a group drawn before, each in the
    // Python's words (scratch/raster_size/probe.py).
    let mut descriptor = request_testing::descriptor("gf180mcuD");
    let layout = descriptor.layout.get_or_insert_default();
    for cut in layout.cuts.iter_mut().filter(|c| c.name == LAYER) {
        cut.array_reach_nm = 14_902;
    }
    let tech = Tech::new(descriptor).expect("the rules");
    let cuts = cuts(&grid(0, 0, 4, 4, 260));
    let shapes: Vec<Shape> = cuts.iter().map(|(_, s)| s.clone()).collect();
    let refused = Error::Layout(
        "via2: 16 cuts closed by half the arrays' reach, 7451 nm, on a grid of 1 nm: 31624 by \
         31624 squares, past the 1000000000 that the arrays' rule's raster takes"
            .into(),
    );
    assert_eq!(
        cluster_gaps(&tech, &cuts, &BTreeSet::new()).map(|_| ()),
        Err(refused.clone())
    );
    assert_eq!(check_clusters(&tech, &cuts, &[]), Err(refused.clone()));
    assert_eq!(
        unspaced_arrays(&tech, &shapes, &[]).map(|_| ()),
        Err(refused.clone())
    );
    let routed = [placing::fixed(
        "w",
        &Shape::new(LAYER, Rect::new(10_000, 0, 10_260, 260), "a"),
    )];
    let before: Vec<(Footprint, Shape)> = shapes
        .iter()
        .map(|s| (placing::fixed("existing geometry", s), s.clone()))
        .collect();
    let mut c = Constraints::new(tech.grid(), &[], metric::Native);
    assert_eq!(
        array_rule(&tech, &mut c, &routed, &before).map(|_| ()),
        Err(refused)
    );
}

#[test]
fn a_reach_below_0_is_refused_where_the_closing_grows_by_it() {
    // cluster_gaps_test.py's `test_a_reach_below_0_is_refused_where_the_
    // closing_grows_by_it`, the Python's words: sky130A's via2, which has
    // no array of its own, with the arrays' reach 1 nm below 0, which halves
    // to 1 nm below 0, as Python's floor division does: two cuts 1,000 nm
    // apart, each a cluster of its own, refused in the gaps that the
    // lowering reads, its check, the decks' reading and the rule's selection
    // of a group drawn before; and of 1 nm, which halves to 0, read.
    for (reach, refused) in [
        (
            -1,
            Some(Error::Layout(
                "via2: 1 cuts closed by half the arrays' reach, -1 nm, below 0, by which the \
                 arrays' rule's raster can't grow them"
                    .into(),
            )),
        ),
        (1, None),
    ] {
        let mut descriptor = request_testing::descriptor("sky130A");
        let layout = descriptor.layout.get_or_insert_default();
        for cut in layout.cuts.iter_mut().filter(|c| c.name == LAYER) {
            cut.array_reach_nm = reach;
        }
        let tech = Tech::new(descriptor).expect("the rules");
        let shapes: Vec<Shape> = [0, 1200]
            .iter()
            .map(|&x| Shape::new(LAYER, Rect::new(x, 0, x + 200, 200), "a"))
            .collect();
        let cuts: Vec<(String, Shape)> = shapes.iter().map(|s| ("v".into(), s.clone())).collect();
        let routed = [placing::fixed(
            "w",
            &Shape::new(LAYER, Rect::new(10_000, 0, 10_200, 200), "a"),
        )];
        let before: Vec<(Footprint, Shape)> = shapes
            .iter()
            .map(|s| (placing::fixed("existing geometry", s), s.clone()))
            .collect();
        let mut c = Constraints::new(tech.grid(), &[], metric::Native);
        let found = [
            cluster_gaps(&tech, &cuts, &BTreeSet::new()).map(|_| ()),
            check_clusters(&tech, &cuts, &[]),
            unspaced_arrays(&tech, &shapes, &[]).map(|_| ()),
            array_rule(&tech, &mut c, &routed, &before).map(|_| ()),
        ];
        for (call, found) in ["gaps", "check", "decks", "selection"].iter().zip(found) {
            assert_eq!(found.err(), refused.clone(), "{reach} {call}");
        }
    }
}

#[test]
fn a_reach_that_cancels_the_cuts_size_is_refused() {
    // cluster_gaps_test.py's `test_a_reach_that_cancels_the_cuts_size_is_
    // refused`, the Python's words: gf180mcuD's via2, 260 nm wide, a 4 x 4
    // array 360 nm apart, with the arrays' reach 260 nm below 0, which
    // leaves the cells in which the rule finds cuts within the reach 0 nm
    // across, where the Python divided by zero: refused in the gaps that the
    // lowering reads, its check, the decks' reading and the rule's selection
    // of a group drawn before; and a nm either side of it, read.
    for (reach, refused) in [
        (
            -260,
            Some(Error::Layout(
                "via2: cuts 260 nm wide with the arrays' reach -260 nm, which leave the cells in \
                 which the arrays' rule finds cuts within the reach 0 nm across"
                    .into(),
            )),
        ),
        (-259, None),
        (-261, None),
    ] {
        let mut descriptor = request_testing::descriptor("gf180mcuD");
        let layout = descriptor.layout.get_or_insert_default();
        for cut in layout.cuts.iter_mut().filter(|c| c.name == LAYER) {
            cut.array_reach_nm = reach;
        }
        let tech = Tech::new(descriptor).expect("the rules");
        let cuts: Vec<(String, Shape)> = cuts(&grid(0, 0, 4, 4, 360))
            .into_iter()
            .map(|(_, s)| ("v".to_string(), s))
            .collect();
        let shapes: Vec<Shape> = cuts.iter().map(|(_, s)| s.clone()).collect();
        let routed = [placing::fixed(
            "w",
            &Shape::new(LAYER, Rect::new(10_000, 0, 10_260, 260), "a"),
        )];
        let before: Vec<(Footprint, Shape)> = shapes
            .iter()
            .map(|s| (placing::fixed("existing geometry", s), s.clone()))
            .collect();
        let mut c = Constraints::new(tech.grid(), &[], metric::Native);
        let found = [
            cluster_gaps(&tech, &cuts, &BTreeSet::new()).map(|_| ()),
            check_clusters(&tech, &cuts, &[]),
            unspaced_arrays(&tech, &shapes, &[]).map(|_| ()),
            array_rule(&tech, &mut c, &routed, &before).map(|_| ()),
        ];
        for (call, found) in ["gaps", "check", "decks", "selection"].iter().zip(found) {
            assert_eq!(found.err(), refused.clone(), "{reach} {call}");
        }
    }
}

#[test]
fn two_cuts_face_each_other_across_their_gaps() {
    let (a, b) = (Rect::new(0, 0, 100, 100), Rect::new(150, 50, 250, 150));
    assert_eq!(cut_gaps(&a, &b), (50, -50));
}

/// The Python's answers (scratch/step7c/probe.py's `array_cases`).
const EXPECTED: &[(&str, &str, &str, &str, &str)] = &[
    (
        "stagger",
        "via2 v0,v1 360; via2 v0,v4 360; via2 v1,v2 360; via2 v1,v4 360; via2 v1,v5 360; via2 v1,v6 360; via2 v10,v11 360; via2 v10,v14 360; via2 v10,v5 360; via2 v10,v6 360; via2 v10,v7 360; via2 v10,v9 360; via2 v11,v14 360; via2 v11,v15 360; via2 v11,v7 360; via2 v12,v13 360; via2 v12,v8 360; via2 v12,v9 360; via2 v13,v14 360; via2 v13,v9 360; via2 v14,v15 360; via2 v14,v9 360; via2 v2,v3 360; via2 v2,v6 360; via2 v3,v6 360; via2 v3,v7 360; via2 v4,v5 360; via2 v4,v8 360; via2 v5,v6 360; via2 v5,v8 360; via2 v5,v9 360; via2 v6,v7 360; via2 v8,v9 360",
        "via2: (0, 0)-(0.26, 0.26) um and (0.3, 0.56)-(0.56, 0.82) um stand 0.303 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 0)-(0.26, 0.26) um and (0.6, 0)-(0.86, 0.26) um stand 0.34 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.12)-(0.26, 1.38) um and (0.3, 1.68)-(0.56, 1.94) um stand 0.303 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.12)-(0.26, 1.38) um and (0.6, 1.12)-(0.86, 1.38) um stand 0.34 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.3, 0.56)-(0.56, 0.82) um and (0, 1.12)-(0.26, 1.38) um stand 0.303 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.3, 0.56)-(0.56, 0.82) um and (0.6, 0)-(0.86, 0.26) um stand 0.303 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.3, 0.56)-(0.56, 0.82) um and (0.6, 1.12)-(0.86, 1.38) um stand 0.303 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.3, 0.56)-(0.56, 0.82) um and (0.9, 0.56)-(1.16, 0.82) um stand 0.34 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.3, 1.68)-(0.56, 1.94) um and (0.6, 1.12)-(0.86, 1.38) um stand 0.303 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.3, 1.68)-(0.56, 1.94) um and (0.9, 1.68)-(1.16, 1.94) um stand 0.34 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.6, 0)-(0.86, 0.26) um and (0.9, 0.56)-(1.16, 0.82) um stand 0.303 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.6, 0)-(0.86, 0.26) um and (1.2, 0)-(1.46, 0.26) um stand 0.34 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.6, 1.12)-(0.86, 1.38) um and (0.9, 1.68)-(1.16, 1.94) um stand 0.303 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.6, 1.12)-(0.86, 1.38) um and (1.2, 1.12)-(1.46, 1.38) um stand 0.34 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.9, 0.56)-(1.16, 0.82) um and (0.6, 1.12)-(0.86, 1.38) um stand 0.303 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.9, 0.56)-(1.16, 0.82) um and (1.2, 0)-(1.46, 0.26) um stand 0.303 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.9, 0.56)-(1.16, 0.82) um and (1.2, 1.12)-(1.46, 1.38) um stand 0.303 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.9, 0.56)-(1.16, 0.82) um and (1.5, 0.56)-(1.76, 0.82) um stand 0.34 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.9, 1.68)-(1.16, 1.94) um and (1.2, 1.12)-(1.46, 1.38) um stand 0.303 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.9, 1.68)-(1.16, 1.94) um and (1.5, 1.68)-(1.76, 1.94) um stand 0.34 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.2, 0)-(1.46, 0.26) um and (1.5, 0.56)-(1.76, 0.82) um stand 0.303 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.2, 0)-(1.46, 0.26) um and (1.8, 0)-(2.06, 0.26) um stand 0.34 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.2, 1.12)-(1.46, 1.38) um and (1.5, 1.68)-(1.76, 1.94) um stand 0.303 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.2, 1.12)-(1.46, 1.38) um and (1.8, 1.12)-(2.06, 1.38) um stand 0.34 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.5, 0.56)-(1.76, 0.82) um and (1.2, 1.12)-(1.46, 1.38) um stand 0.303 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.5, 0.56)-(1.76, 0.82) um and (1.8, 0)-(2.06, 0.26) um stand 0.303 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.5, 0.56)-(1.76, 0.82) um and (1.8, 1.12)-(2.06, 1.38) um stand 0.303 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.5, 0.56)-(1.76, 0.82) um and (2.1, 0.56)-(2.36, 0.82) um stand 0.34 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.5, 1.68)-(1.76, 1.94) um and (1.8, 1.12)-(2.06, 1.38) um stand 0.303 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.5, 1.68)-(1.76, 1.94) um and (2.1, 1.68)-(2.36, 1.94) um stand 0.34 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.8, 0)-(2.06, 0.26) um and (2.1, 0.56)-(2.36, 0.82) um stand 0.303 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.8, 1.12)-(2.06, 1.38) um and (2.1, 1.68)-(2.36, 1.94) um stand 0.303 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (2.1, 0.56)-(2.36, 0.82) um and (1.8, 1.12)-(2.06, 1.38) um stand 0.303 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um",
        "fault: gf180mcuD's decks would read the lowering's cuts as an array under its space, where the arrays' rule held no gap between the vias, a fault of the lowering: [('via2', ['v0', 'v1'], 360), ('via2', ['v0', 'v4'], 360), ('via2', ['v1', 'v2'], 360), ('via2', ['v1', 'v4'], 360), ('via2', ['v1', 'v5'], 360), ('via2', ['v1', 'v6'], 360), ('via2', ['v10', 'v11'], 360), ('via2', ['v10', 'v14'], 360), ('via2', ['v10', 'v5'], 360), ('via2', ['v10', 'v6'], 360), ('via2', ['v10', 'v7'], 360), ('via2', ['v10', 'v9'], 360), ('via2', ['v11', 'v14'], 360), ('via2', ['v11', 'v15'], 360), ('via2', ['v11', 'v7'], 360), ('via2', ['v12', 'v13'], 360), ('via2', ['v12', 'v8'], 360), ('via2', ['v12', 'v9'], 360), ('via2', ['v13', 'v14'], 360), ('via2', ['v13', 'v9'], 360), ('via2', ['v14', 'v15'], 360), ('via2', ['v14', 'v9'], 360), ('via2', ['v2', 'v3'], 360), ('via2', ['v2', 'v6'], 360), ('via2', ['v3', 'v6'], 360), ('via2', ['v3', 'v7'], 360), ('via2', ['v4', 'v5'], 360), ('via2', ['v4', 'v8'], 360), ('via2', ['v5', 'v6'], 360), ('via2', ['v5', 'v8'], 360), ('via2', ['v5', 'v9'], 360), ('via2', ['v6', 'v7'], 360), ('via2', ['v8', 'v9'], 360)]",
        "pairs [] gaps [via2 360 405] tight [] before []",
    ),
    (
        "checker",
        "",
        "",
        "ok",
        "pairs [] gaps [via2 360 405] tight [] before []",
    ),
    (
        "square",
        "via2 v0,v1 360; via2 v0,v2 360; via2 v0,v3 360; via2 v1,v10 360; via2 v1,v2 360; via2 v1,v3 360; via2 v1,v8 360; via2 v10,v11 360; via2 v10,v12 360; via2 v10,v13 360; via2 v10,v3 360; via2 v10,v5 360; via2 v10,v8 360; via2 v10,v9 360; via2 v11,v12 360; via2 v11,v13 360; via2 v11,v8 360; via2 v11,v9 360; via2 v12,v13 360; via2 v12,v14 360; via2 v12,v15 360; via2 v12,v3 360; via2 v12,v5 360; via2 v12,v7 360; via2 v13,v14 360; via2 v13,v15 360; via2 v14,v15 360; via2 v14,v5 360; via2 v14,v7 360; via2 v2,v3 360; via2 v2,v4 360; via2 v2,v5 360; via2 v3,v4 360; via2 v3,v5 360; via2 v3,v8 360; via2 v4,v5 360; via2 v4,v6 360; via2 v4,v7 360; via2 v5,v6 360; via2 v5,v7 360; via2 v6,v7 360; via2 v8,v9 360",
        "via2: (0, 0)-(0.26, 0.26) um and (0, 0.52)-(0.26, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 0)-(0.26, 0.26) um and (0.52, 0)-(0.78, 0.26) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 0.52)-(0.26, 0.78) um and (0.52, 0.52)-(0.78, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.18)-(0.26, 1.44) um and (0, 1.7)-(0.26, 1.96) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.18)-(0.26, 1.44) um and (0.52, 1.18)-(0.78, 1.44) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.7)-(0.26, 1.96) um and (0.52, 1.7)-(0.78, 1.96) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 0)-(0.78, 0.26) um and (0.52, 0.52)-(0.78, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 1.18)-(0.78, 1.44) um and (0.52, 1.7)-(0.78, 1.96) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.18, 0)-(1.44, 0.26) um and (1.18, 0.52)-(1.44, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.18, 0)-(1.44, 0.26) um and (1.7, 0)-(1.96, 0.26) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.18, 0.52)-(1.44, 0.78) um and (1.7, 0.52)-(1.96, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.18, 1.18)-(1.44, 1.44) um and (1.18, 1.7)-(1.44, 1.96) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.18, 1.18)-(1.44, 1.44) um and (1.7, 1.18)-(1.96, 1.44) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.18, 1.7)-(1.44, 1.96) um and (1.7, 1.7)-(1.96, 1.96) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.7, 0)-(1.96, 0.26) um and (1.7, 0.52)-(1.96, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.7, 1.18)-(1.96, 1.44) um and (1.7, 1.7)-(1.96, 1.96) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um",
        "fault: gf180mcuD's decks would read the lowering's cuts as an array under its space, where the arrays' rule held no gap between the vias, a fault of the lowering: [('via2', ['v0', 'v1'], 360), ('via2', ['v0', 'v2'], 360), ('via2', ['v1', 'v3'], 360), ('via2', ['v10', 'v11'], 360), ('via2', ['v10', 'v8'], 360), ('via2', ['v11', 'v9'], 360), ('via2', ['v12', 'v13'], 360), ('via2', ['v12', 'v14'], 360), ('via2', ['v13', 'v15'], 360), ('via2', ['v14', 'v15'], 360), ('via2', ['v2', 'v3'], 360), ('via2', ['v4', 'v5'], 360), ('via2', ['v4', 'v6'], 360), ('via2', ['v5', 'v7'], 360), ('via2', ['v6', 'v7'], 360), ('via2', ['v8', 'v9'], 360)]",
        "pairs [] gaps [via2 360 405] tight [] before []",
    ),
    (
        "square_apart",
        "",
        "",
        "ok",
        "pairs [] gaps [via2 360 405] tight [] before []",
    ),
    (
        "thin",
        "via2 v0,v1 360; via2 v0,v8 360; via2 v0,v9 360; via2 v1,v10 360; via2 v1,v2 360; via2 v1,v8 360; via2 v1,v9 360; via2 v10,v11 360; via2 v10,v17 360; via2 v10,v2 360; via2 v10,v3 360; via2 v10,v9 360; via2 v11,v12 360; via2 v11,v2 360; via2 v11,v3 360; via2 v11,v4 360; via2 v12,v13 360; via2 v12,v3 360; via2 v12,v4 360; via2 v12,v5 360; via2 v13,v14 360; via2 v13,v4 360; via2 v13,v5 360; via2 v13,v6 360; via2 v14,v15 360; via2 v14,v5 360; via2 v14,v6 360; via2 v14,v7 360; via2 v15,v6 360; via2 v15,v7 360; via2 v16,v17 360; via2 v16,v18 360; via2 v16,v19 360; via2 v16,v8 360; via2 v16,v9 360; via2 v17,v18 360; via2 v17,v19 360; via2 v17,v8 360; via2 v17,v9 360; via2 v18,v19 360; via2 v18,v20 360; via2 v18,v21 360; via2 v19,v20 360; via2 v19,v21 360; via2 v2,v3 360; via2 v2,v9 360; via2 v20,v21 360; via2 v20,v22 360; via2 v20,v23 360; via2 v21,v22 360; via2 v21,v23 360; via2 v22,v23 360; via2 v22,v24 360; via2 v22,v25 360; via2 v23,v24 360; via2 v23,v25 360; via2 v24,v25 360; via2 v24,v26 360; via2 v24,v27 360; via2 v25,v26 360; via2 v25,v27 360; via2 v26,v27 360; via2 v3,v4 360; via2 v4,v5 360; via2 v5,v6 360; via2 v6,v7 360; via2 v8,v9 360",
        "",
        "fault: gf180mcuD's decks would read the lowering's cuts as an array under its space, where the arrays' rule held no gap between the vias, a fault of the lowering: [('via2', ['v0', 'v1'], 360), ('via2', ['v0', 'v8'], 360), ('via2', ['v1', 'v2'], 360), ('via2', ['v1', 'v9'], 360), ('via2', ['v10', 'v11'], 360), ('via2', ['v10', 'v2'], 360), ('via2', ['v10', 'v9'], 360), ('via2', ['v11', 'v12'], 360), ('via2', ['v11', 'v3'], 360), ('via2', ['v12', 'v13'], 360), ('via2', ['v12', 'v4'], 360), ('via2', ['v13', 'v14'], 360), ('via2', ['v13', 'v5'], 360), ('via2', ['v14', 'v15'], 360), ('via2', ['v14', 'v6'], 360), ('via2', ['v15', 'v7'], 360), ('via2', ['v16', 'v17'], 360), ('via2', ['v16', 'v18'], 360), ('via2', ['v16', 'v8'], 360), ('via2', ['v17', 'v19'], 360), ('via2', ['v17', 'v9'], 360), ('via2', ['v18', 'v19'], 360), ('via2', ['v18', 'v20'], 360), ('via2', ['v19', 'v21'], 360), ('via2', ['v2', 'v3'], 360), ('via2', ['v20', 'v21'], 360), ('via2', ['v20', 'v22'], 360), ('via2', ['v21', 'v23'], 360), ('via2', ['v22', 'v23'], 360), ('via2', ['v22', 'v24'], 360), ('via2', ['v23', 'v25'], 360), ('via2', ['v24', 'v25'], 360), ('via2', ['v24', 'v26'], 360), ('via2', ['v25', 'v27'], 360), ('via2', ['v26', 'v27'], 360), ('via2', ['v3', 'v4'], 360), ('via2', ['v4', 'v5'], 360), ('via2', ['v5', 'v6'], 360), ('via2', ['v6', 'v7'], 360), ('via2', ['v8', 'v9'], 360)]",
        "pairs [] gaps [via2 360 405] tight [] before []",
    ),
    (
        "cored",
        "via2 v0,v1 360; via2 v0,v4 360; via2 v0,v5 360; via2 v1,v2 360; via2 v1,v4 360; via2 v1,v5 360; via2 v1,v6 360; via2 v10,v11 360; via2 v10,v13 360; via2 v10,v14 360; via2 v10,v15 360; via2 v10,v5 360; via2 v10,v6 360; via2 v10,v7 360; via2 v10,v9 360; via2 v11,v14 360; via2 v11,v15 360; via2 v11,v6 360; via2 v11,v7 360; via2 v12,v13 360; via2 v12,v16 360; via2 v12,v17 360; via2 v12,v8 360; via2 v12,v9 360; via2 v13,v14 360; via2 v13,v16 360; via2 v13,v17 360; via2 v13,v8 360; via2 v13,v9 360; via2 v14,v15 360; via2 v14,v9 360; via2 v16,v17 360; via2 v16,v18 360; via2 v16,v19 360; via2 v17,v18 360; via2 v17,v19 360; via2 v18,v19 360; via2 v18,v20 360; via2 v18,v21 360; via2 v19,v20 360; via2 v19,v21 360; via2 v2,v3 360; via2 v2,v5 360; via2 v2,v6 360; via2 v2,v7 360; via2 v20,v21 360; via2 v20,v22 360; via2 v20,v23 360; via2 v21,v22 360; via2 v21,v23 360; via2 v22,v23 360; via2 v22,v24 360; via2 v22,v25 360; via2 v23,v24 360; via2 v23,v25 360; via2 v24,v25 360; via2 v24,v26 360; via2 v24,v27 360; via2 v25,v26 360; via2 v25,v27 360; via2 v26,v27 360; via2 v26,v28 360; via2 v26,v29 360; via2 v27,v28 360; via2 v27,v29 360; via2 v28,v29 360; via2 v28,v30 360; via2 v28,v31 360; via2 v29,v30 360; via2 v29,v31 360; via2 v3,v6 360; via2 v3,v7 360; via2 v30,v31 360; via2 v4,v5 360; via2 v4,v8 360; via2 v4,v9 360; via2 v5,v6 360; via2 v5,v8 360; via2 v5,v9 360; via2 v6,v7 360; via2 v6,v9 360; via2 v8,v9 360",
        "",
        "fault: gf180mcuD's decks would read the lowering's cuts as an array under its space, where the arrays' rule held no gap between the vias, a fault of the lowering: [('via2', ['v12', 'v16'], 360), ('via2', ['v13', 'v17'], 360), ('via2', ['v16', 'v17'], 360), ('via2', ['v16', 'v18'], 360), ('via2', ['v17', 'v19'], 360), ('via2', ['v18', 'v19'], 360), ('via2', ['v18', 'v20'], 360), ('via2', ['v19', 'v21'], 360), ('via2', ['v20', 'v21'], 360), ('via2', ['v20', 'v22'], 360), ('via2', ['v21', 'v23'], 360), ('via2', ['v22', 'v23'], 360), ('via2', ['v22', 'v24'], 360), ('via2', ['v23', 'v25'], 360), ('via2', ['v24', 'v25'], 360), ('via2', ['v24', 'v26'], 360), ('via2', ['v25', 'v27'], 360), ('via2', ['v26', 'v27'], 360), ('via2', ['v26', 'v28'], 360), ('via2', ['v27', 'v29'], 360), ('via2', ['v28', 'v29'], 360), ('via2', ['v28', 'v30'], 360), ('via2', ['v29', 'v31'], 360), ('via2', ['v30', 'v31'], 360)]",
        "pairs [] gaps [via2 360 405] tight [] before []",
    ),
    (
        "diagonal",
        "via2 v0,v1 360; via2 v0,v4 360; via2 v0,v5 360; via2 v1,v2 360; via2 v1,v4 360; via2 v1,v5 360; via2 v1,v6 360; via2 v10,v11 360; via2 v10,v13 360; via2 v10,v14 360; via2 v10,v15 360; via2 v10,v5 360; via2 v10,v6 360; via2 v10,v7 360; via2 v10,v9 360; via2 v11,v14 360; via2 v11,v15 360; via2 v11,v6 360; via2 v11,v7 360; via2 v12,v13 360; via2 v12,v8 360; via2 v12,v9 360; via2 v13,v14 360; via2 v13,v8 360; via2 v13,v9 360; via2 v14,v15 360; via2 v14,v9 360; via2 v15,v16 360; via2 v2,v3 360; via2 v2,v5 360; via2 v2,v6 360; via2 v2,v7 360; via2 v3,v6 360; via2 v3,v7 360; via2 v4,v5 360; via2 v4,v8 360; via2 v4,v9 360; via2 v5,v6 360; via2 v5,v8 360; via2 v5,v9 360; via2 v6,v7 360; via2 v6,v9 360; via2 v8,v9 360",
        "via2: (1.86, 1.86)-(2.12, 2.12) um and (2.37, 2.375)-(2.63, 2.635) um stand 0.357 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um",
        "fault: gf180mcuD's decks would read the lowering's cuts as an array under its space, where the arrays' rule held no gap between the vias, a fault of the lowering: [('via2', ['v15', 'v16'], 360)]",
        "pairs [] gaps [via2 360 405] tight [] before []",
    ),
    (
        "spaced",
        "via2 v0,v1 360; via2 v0,v4 360; via2 v0,v5 360; via2 v1,v2 360; via2 v1,v4 360; via2 v1,v5 360; via2 v1,v6 360; via2 v10,v11 360; via2 v10,v13 360; via2 v10,v14 360; via2 v10,v15 360; via2 v10,v5 360; via2 v10,v6 360; via2 v10,v7 360; via2 v10,v9 360; via2 v11,v14 360; via2 v11,v15 360; via2 v11,v6 360; via2 v11,v7 360; via2 v12,v13 360; via2 v12,v8 360; via2 v12,v9 360; via2 v13,v14 360; via2 v13,v8 360; via2 v13,v9 360; via2 v14,v15 360; via2 v14,v9 360; via2 v2,v3 360; via2 v2,v5 360; via2 v2,v6 360; via2 v2,v7 360; via2 v3,v6 360; via2 v3,v7 360; via2 v4,v5 360; via2 v4,v8 360; via2 v4,v9 360; via2 v5,v6 360; via2 v5,v8 360; via2 v5,v9 360; via2 v6,v7 360; via2 v6,v9 360; via2 v8,v9 360",
        "via2: (0, 0)-(0.26, 0.26) um and (0, 0.56)-(0.26, 0.82) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 0)-(0.26, 0.26) um and (0.56, 0)-(0.82, 0.26) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 0.56)-(0.26, 0.82) um and (0, 1.12)-(0.26, 1.38) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 0.56)-(0.26, 0.82) um and (0.56, 0.56)-(0.82, 0.82) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.12)-(0.26, 1.38) um and (0, 1.68)-(0.26, 1.94) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.12)-(0.26, 1.38) um and (0.56, 1.12)-(0.82, 1.38) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.68)-(0.26, 1.94) um and (0.56, 1.68)-(0.82, 1.94) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.56, 0)-(0.82, 0.26) um and (0.56, 0.56)-(0.82, 0.82) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.56, 0)-(0.82, 0.26) um and (1.12, 0)-(1.38, 0.26) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.56, 0.56)-(0.82, 0.82) um and (0.56, 1.12)-(0.82, 1.38) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.56, 0.56)-(0.82, 0.82) um and (1.12, 0.56)-(1.38, 0.82) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.56, 1.12)-(0.82, 1.38) um and (0.56, 1.68)-(0.82, 1.94) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.56, 1.12)-(0.82, 1.38) um and (1.12, 1.12)-(1.38, 1.38) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.56, 1.68)-(0.82, 1.94) um and (1.12, 1.68)-(1.38, 1.94) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.12, 0)-(1.38, 0.26) um and (1.12, 0.56)-(1.38, 0.82) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.12, 0)-(1.38, 0.26) um and (1.68, 0)-(1.94, 0.26) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.12, 0.56)-(1.38, 0.82) um and (1.12, 1.12)-(1.38, 1.38) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.12, 0.56)-(1.38, 0.82) um and (1.68, 0.56)-(1.94, 0.82) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.12, 1.12)-(1.38, 1.38) um and (1.12, 1.68)-(1.38, 1.94) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.12, 1.12)-(1.38, 1.38) um and (1.68, 1.12)-(1.94, 1.38) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.12, 1.68)-(1.38, 1.94) um and (1.68, 1.68)-(1.94, 1.94) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.68, 0)-(1.94, 0.26) um and (1.68, 0.56)-(1.94, 0.82) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.68, 0.56)-(1.94, 0.82) um and (1.68, 1.12)-(1.94, 1.38) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.68, 1.12)-(1.94, 1.38) um and (1.68, 1.68)-(1.94, 1.94) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um",
        "fault: gf180mcuD's decks would read the lowering's cuts as an array under its space, where the arrays' rule held no gap between the vias, a fault of the lowering: [('via2', ['v0', 'v1'], 360), ('via2', ['v0', 'v4'], 360), ('via2', ['v1', 'v2'], 360), ('via2', ['v1', 'v5'], 360), ('via2', ['v10', 'v11'], 360), ('via2', ['v10', 'v14'], 360), ('via2', ['v10', 'v6'], 360), ('via2', ['v10', 'v9'], 360), ('via2', ['v11', 'v15'], 360), ('via2', ['v11', 'v7'], 360), ('via2', ['v12', 'v13'], 360), ('via2', ['v12', 'v8'], 360), ('via2', ['v13', 'v14'], 360), ('via2', ['v13', 'v9'], 360), ('via2', ['v14', 'v15'], 360), ('via2', ['v2', 'v3'], 360), ('via2', ['v2', 'v6'], 360), ('via2', ['v3', 'v7'], 360), ('via2', ['v4', 'v5'], 360), ('via2', ['v4', 'v8'], 360), ('via2', ['v5', 'v6'], 360), ('via2', ['v5', 'v9'], 360), ('via2', ['v6', 'v7'], 360), ('via2', ['v8', 'v9'], 360)]",
        "pairs [] gaps [via2 360 405] tight [] before []",
    ),
    (
        "few",
        "",
        "",
        "ok",
        "pairs [] gaps [via2 360 405] tight [] before []",
    ),
    (
        "square before",
        "",
        "via2: (0, 0)-(0.26, 0.26) um and (0, 0.52)-(0.26, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 0)-(0.26, 0.26) um and (0.52, 0)-(0.78, 0.26) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 0.52)-(0.26, 0.78) um and (0.52, 0.52)-(0.78, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.18)-(0.26, 1.44) um and (0, 1.7)-(0.26, 1.96) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.18)-(0.26, 1.44) um and (0.52, 1.18)-(0.78, 1.44) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.7)-(0.26, 1.96) um and (0.52, 1.7)-(0.78, 1.96) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 0)-(0.78, 0.26) um and (0.52, 0.52)-(0.78, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 1.18)-(0.78, 1.44) um and (0.52, 1.7)-(0.78, 1.96) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.18, 0)-(1.44, 0.26) um and (1.18, 0.52)-(1.44, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.18, 0)-(1.44, 0.26) um and (1.7, 0)-(1.96, 0.26) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.18, 0.52)-(1.44, 0.78) um and (1.7, 0.52)-(1.96, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.18, 1.18)-(1.44, 1.44) um and (1.18, 1.7)-(1.44, 1.96) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.18, 1.18)-(1.44, 1.44) um and (1.7, 1.18)-(1.96, 1.44) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.18, 1.7)-(1.44, 1.96) um and (1.7, 1.7)-(1.96, 1.96) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.7, 0)-(1.96, 0.26) um and (1.7, 0.52)-(1.96, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.7, 1.18)-(1.96, 1.44) um and (1.7, 1.7)-(1.96, 1.96) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um",
        "fault: gf180mcuD's decks would read the lowering's cuts as an array under its space, where the arrays' rule held no gap between the vias, a fault of the lowering: [('via2', ['the cuts drawn before at (0, 0) um', 'v10'], 405), ('via2', ['the cuts drawn before at (0, 0) um', 'v12'], 405), ('via2', ['the cuts drawn before at (0, 0) um', 'v4'], 405), ('via2', ['the cuts drawn before at (0, 0) um', 'v5'], 405), ('via2', ['the cuts drawn before at (0, 0) um', 'v8'], 405), ('via2', ['v10', 'v11'], 360), ('via2', ['v10', 'v8'], 360), ('via2', ['v11', 'v9'], 360), ('via2', ['v12', 'v13'], 360), ('via2', ['v12', 'v14'], 360), ('via2', ['v13', 'v15'], 360), ('via2', ['v14', 'v15'], 360), ('via2', ['v4', 'v5'], 360), ('via2', ['v4', 'v6'], 360), ('via2', ['v5', 'v7'], 360), ('via2', ['v6', 'v7'], 360), ('via2', ['v8', 'v9'], 360)]",
        "pairs [] gaps [via2 360 405] tight [] before []",
    ),
];

/// A case of `MORE`, the probe's (scratch/step7c/probe.py's
/// `array_more_cases`): its cuts, each with its via, on gf180mcuD, or on
/// its descriptor edited (`edit`), and the cuts drawn before, with the
/// Python's answers, as `the_rule_reads_cuts_as_the_python_reads_them`
/// reads them.
struct More {
    name: &'static str,
    edit: &'static str,
    cuts: &'static [(&'static str, &'static str, i64, i64, i64, i64)],
    before: &'static [(&'static str, i64, i64, i64, i64)],
    gaps: &'static str,
    unspaced: &'static str,
    check: &'static str,
    selection: &'static str,
}

#[test]
fn each_branch_reads_cuts_as_the_python_reads_them() {
    // Contacts, which the rule leaves to the rows; a via's two cuts within
    // the reach but not under the space, not tight; the diagonal case's
    // cut first; an array drawn before, which the cuts of the routing
    // don't make; an array's space as large as its reach, where a cut
    // diagonally off its corner keeps the space corner to corner but not
    // facing; an L whose arms meet diagonally; two groups drawn before out
    // of their order; a single cut's box grown, and a group drawn before
    // not; two blocks of 16 cuts together; a crowded group drawn before;
    // a via of two cuts at the cuts' space beside one of two apart; and,
    // past 64 bits, as the Python's int computes them, a reach whose grid
    // step past passes them, the selection's gap, and one whose cell of a
    // cut's size does, and a single cut's box grown by half its size and
    // its space.
    for case in MORE {
        let mut descriptor = request_testing::descriptor("gf180mcuD");
        let layout = descriptor.layout.get_or_insert_default();
        for cut in layout.cuts.iter_mut().filter(|c| c.name == "via2") {
            match case.edit {
                "" => {}
                "space at reach" => cut.array_space_nm = cut.array_reach_nm,
                "reach past 64 bits" => cut.array_reach_nm = i64::MAX - 4,
                "reach and size past 64 bits" => cut.array_reach_nm = i64::MAX - 10,
                "grown past 64 bits" => (cut.size_nm, cut.space_nm) = (1 << 62, 1 << 62),
                edit => panic!("an edit of no case: {edit}"),
            }
        }
        let tech = Tech::new(descriptor).expect("the rules");
        let cuts: Vec<(String, Shape)> = case
            .cuts
            .iter()
            .map(|&(owner, layer, x0, y0, x1, y1)| {
                (
                    owner.to_string(),
                    Shape::new(layer, Rect::new(x0, y0, x1, y1), "a"),
                )
            })
            .collect();
        let before: Vec<Shape> = case
            .before
            .iter()
            .map(|&(layer, x0, y0, x1, y1)| Shape::new(layer, Rect::new(x0, y0, x1, y1), "a"))
            .collect();
        let shapes: Vec<Shape> = cuts.iter().map(|(_, s)| s.clone()).collect();
        let found = (
            gaps_text(&cluster_gaps(&tech, &cuts, &BTreeSet::new()).expect("the gaps")),
            unspaced_arrays(&tech, &shapes, &before)
                .expect("the decks' reading")
                .join(" | "),
            check_text(&tech, &cuts, &before),
            selection(&tech, &cuts, &before),
        );
        let expected = (
            case.gaps.to_string(),
            case.unspaced.to_string(),
            case.check.to_string(),
            case.selection.to_string(),
        );
        assert_eq!(found, expected, "{}", case.name);
    }
}

/// The Python's answers (scratch/step7c/probe.py's `array_more_cases`, and
/// its `array_wide_cases` for the last three, past 64 bits).
const MORE: &[More] = &[
    More {
        name: "contacts",
        edit: "",
        cuts: &[
            ("v0", "contact", 0, 0, 220, 220),
            ("v1", "contact", 0, 470, 220, 690),
            ("v2", "contact", 0, 940, 220, 1160),
            ("v3", "contact", 0, 1410, 220, 1630),
            ("v4", "contact", 470, 0, 690, 220),
            ("v5", "contact", 470, 470, 690, 690),
            ("v6", "contact", 470, 940, 690, 1160),
            ("v7", "contact", 470, 1410, 690, 1630),
            ("v8", "contact", 940, 0, 1160, 220),
            ("v9", "contact", 940, 470, 1160, 690),
            ("v10", "contact", 940, 940, 1160, 1160),
            ("v11", "contact", 940, 1410, 1160, 1630),
            ("v12", "contact", 1410, 0, 1630, 220),
            ("v13", "contact", 1410, 470, 1630, 690),
            ("v14", "contact", 1410, 940, 1630, 1160),
            ("v15", "contact", 1410, 1410, 1630, 1630),
        ],
        before: &[],
        gaps: "",
        unspaced: "",
        check: "ok",
        selection: "pairs [] gaps [] tight [] before []",
    },
    More {
        name: "tight apart",
        edit: "",
        cuts: &[
            ("v0", "via2", 0, 0, 260, 260),
            ("v1", "via2", 0, 560, 260, 820),
            ("v2", "via2", 0, 1120, 260, 1380),
            ("v3", "via2", 0, 1680, 260, 1940),
            ("v4", "via2", 560, 0, 820, 260),
            ("v5", "via2", 560, 560, 820, 820),
            ("v6", "via2", 560, 1120, 820, 1380),
            ("v7", "via2", 560, 1680, 820, 1940),
            ("v8", "via2", 1120, 0, 1380, 260),
            ("v9", "via2", 1120, 560, 1380, 820),
            ("v10", "via2", 1120, 1120, 1380, 1380),
            ("v11", "via2", 1120, 1680, 1380, 1940),
            ("v12", "via2", 1680, 0, 1940, 260),
            ("v13", "via2", 1680, 560, 1940, 820),
            ("v14", "via2", 1680, 1120, 1940, 1380),
            ("v15", "via2", 1680, 1680, 1940, 1940),
            ("A", "via2", 2240, 0, 2500, 260),
            ("A", "via2", 2880, 0, 3140, 260),
        ],
        before: &[],
        gaps: "via2 A,v12 360; via2 A,v13 360; via2 v0,v1 360; via2 v0,v4 360; via2 v0,v5 360; via2 v1,v2 360; via2 v1,v4 360; via2 v1,v5 360; via2 v1,v6 360; via2 v10,v11 360; via2 v10,v13 360; via2 v10,v14 360; via2 v10,v15 360; via2 v10,v5 360; via2 v10,v6 360; via2 v10,v7 360; via2 v10,v9 360; via2 v11,v14 360; via2 v11,v15 360; via2 v11,v6 360; via2 v11,v7 360; via2 v12,v13 360; via2 v12,v8 360; via2 v12,v9 360; via2 v13,v14 360; via2 v13,v8 360; via2 v13,v9 360; via2 v14,v15 360; via2 v14,v9 360; via2 v2,v3 360; via2 v2,v5 360; via2 v2,v6 360; via2 v2,v7 360; via2 v3,v6 360; via2 v3,v7 360; via2 v4,v5 360; via2 v4,v8 360; via2 v4,v9 360; via2 v5,v6 360; via2 v5,v8 360; via2 v5,v9 360; via2 v6,v7 360; via2 v6,v9 360; via2 v8,v9 360",
        unspaced: "via2: (0, 0)-(0.26, 0.26) um and (0, 0.56)-(0.26, 0.82) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 0)-(0.26, 0.26) um and (0.56, 0)-(0.82, 0.26) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 0.56)-(0.26, 0.82) um and (0, 1.12)-(0.26, 1.38) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 0.56)-(0.26, 0.82) um and (0.56, 0.56)-(0.82, 0.82) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.12)-(0.26, 1.38) um and (0, 1.68)-(0.26, 1.94) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.12)-(0.26, 1.38) um and (0.56, 1.12)-(0.82, 1.38) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.68)-(0.26, 1.94) um and (0.56, 1.68)-(0.82, 1.94) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.56, 0)-(0.82, 0.26) um and (0.56, 0.56)-(0.82, 0.82) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.56, 0)-(0.82, 0.26) um and (1.12, 0)-(1.38, 0.26) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.56, 0.56)-(0.82, 0.82) um and (0.56, 1.12)-(0.82, 1.38) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.56, 0.56)-(0.82, 0.82) um and (1.12, 0.56)-(1.38, 0.82) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.56, 1.12)-(0.82, 1.38) um and (0.56, 1.68)-(0.82, 1.94) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.56, 1.12)-(0.82, 1.38) um and (1.12, 1.12)-(1.38, 1.38) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.56, 1.68)-(0.82, 1.94) um and (1.12, 1.68)-(1.38, 1.94) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.12, 0)-(1.38, 0.26) um and (1.12, 0.56)-(1.38, 0.82) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.12, 0)-(1.38, 0.26) um and (1.68, 0)-(1.94, 0.26) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.12, 0.56)-(1.38, 0.82) um and (1.12, 1.12)-(1.38, 1.38) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.12, 0.56)-(1.38, 0.82) um and (1.68, 0.56)-(1.94, 0.82) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.12, 1.12)-(1.38, 1.38) um and (1.12, 1.68)-(1.38, 1.94) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.12, 1.12)-(1.38, 1.38) um and (1.68, 1.12)-(1.94, 1.38) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.12, 1.68)-(1.38, 1.94) um and (1.68, 1.68)-(1.94, 1.94) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.68, 0)-(1.94, 0.26) um and (1.68, 0.56)-(1.94, 0.82) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.68, 0)-(1.94, 0.26) um and (2.24, 0)-(2.5, 0.26) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.68, 0.56)-(1.94, 0.82) um and (1.68, 1.12)-(1.94, 1.38) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.68, 1.12)-(1.94, 1.38) um and (1.68, 1.68)-(1.94, 1.94) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um",
        check: "fault: gf180mcuD's decks would read the lowering's cuts as an array under its space, where the arrays' rule held no gap between the vias, a fault of the lowering: [('via2', ['A', 'v12'], 360), ('via2', ['v0', 'v1'], 360), ('via2', ['v0', 'v4'], 360), ('via2', ['v1', 'v2'], 360), ('via2', ['v1', 'v5'], 360), ('via2', ['v10', 'v11'], 360), ('via2', ['v10', 'v14'], 360), ('via2', ['v10', 'v6'], 360), ('via2', ['v10', 'v9'], 360), ('via2', ['v11', 'v15'], 360), ('via2', ['v11', 'v7'], 360), ('via2', ['v12', 'v13'], 360), ('via2', ['v12', 'v8'], 360), ('via2', ['v13', 'v14'], 360), ('via2', ['v13', 'v9'], 360), ('via2', ['v14', 'v15'], 360), ('via2', ['v2', 'v3'], 360), ('via2', ['v2', 'v6'], 360), ('via2', ['v3', 'v7'], 360), ('via2', ['v4', 'v5'], 360), ('via2', ['v4', 'v8'], 360), ('via2', ['v5', 'v6'], 360), ('via2', ['v5', 'v9'], 360), ('via2', ['v6', 'v7'], 360), ('via2', ['v8', 'v9'], 360)]",
        selection: "pairs [] gaps [via2 360 405] tight [] before []",
    },
    More {
        name: "diagonal first",
        edit: "",
        cuts: &[
            ("v0", "via2", 2370, 2375, 2630, 2635),
            ("v1", "via2", 0, 0, 260, 260),
            ("v2", "via2", 0, 620, 260, 880),
            ("v3", "via2", 0, 1240, 260, 1500),
            ("v4", "via2", 0, 1860, 260, 2120),
            ("v5", "via2", 620, 0, 880, 260),
            ("v6", "via2", 620, 620, 880, 880),
            ("v7", "via2", 620, 1240, 880, 1500),
            ("v8", "via2", 620, 1860, 880, 2120),
            ("v9", "via2", 1240, 0, 1500, 260),
            ("v10", "via2", 1240, 620, 1500, 880),
            ("v11", "via2", 1240, 1240, 1500, 1500),
            ("v12", "via2", 1240, 1860, 1500, 2120),
            ("v13", "via2", 1860, 0, 2120, 260),
            ("v14", "via2", 1860, 620, 2120, 880),
            ("v15", "via2", 1860, 1240, 2120, 1500),
            ("v16", "via2", 1860, 1860, 2120, 2120),
        ],
        before: &[],
        gaps: "via2 v0,v16 360; via2 v1,v2 360; via2 v1,v5 360; via2 v1,v6 360; via2 v10,v11 360; via2 v10,v13 360; via2 v10,v14 360; via2 v10,v15 360; via2 v10,v5 360; via2 v10,v6 360; via2 v10,v7 360; via2 v10,v9 360; via2 v11,v12 360; via2 v11,v14 360; via2 v11,v15 360; via2 v11,v16 360; via2 v11,v6 360; via2 v11,v7 360; via2 v11,v8 360; via2 v12,v15 360; via2 v12,v16 360; via2 v12,v7 360; via2 v12,v8 360; via2 v13,v14 360; via2 v13,v9 360; via2 v14,v15 360; via2 v14,v9 360; via2 v15,v16 360; via2 v2,v3 360; via2 v2,v5 360; via2 v2,v6 360; via2 v2,v7 360; via2 v3,v4 360; via2 v3,v6 360; via2 v3,v7 360; via2 v3,v8 360; via2 v4,v7 360; via2 v4,v8 360; via2 v5,v6 360; via2 v5,v9 360; via2 v6,v7 360; via2 v6,v9 360; via2 v7,v8 360",
        unspaced: "via2: (2.37, 2.375)-(2.63, 2.635) um and (1.86, 1.86)-(2.12, 2.12) um stand 0.357 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um",
        check: "fault: gf180mcuD's decks would read the lowering's cuts as an array under its space, where the arrays' rule held no gap between the vias, a fault of the lowering: [('via2', ['v0', 'v16'], 360)]",
        selection: "pairs [] gaps [via2 360 405] tight [] before []",
    },
    More {
        name: "before alone",
        edit: "",
        cuts: &[("v0", "via2", 10000, 0, 10260, 260)],
        before: &[
            ("via2", 0, 0, 260, 260),
            ("via2", 0, 560, 260, 820),
            ("via2", 0, 1120, 260, 1380),
            ("via2", 0, 1680, 260, 1940),
            ("via2", 560, 0, 820, 260),
            ("via2", 560, 560, 820, 820),
            ("via2", 560, 1120, 820, 1380),
            ("via2", 560, 1680, 820, 1940),
            ("via2", 1120, 0, 1380, 260),
            ("via2", 1120, 560, 1380, 820),
            ("via2", 1120, 1120, 1380, 1380),
            ("via2", 1120, 1680, 1380, 1940),
            ("via2", 1680, 0, 1940, 260),
            ("via2", 1680, 560, 1940, 820),
            ("via2", 1680, 1120, 1940, 1380),
            ("via2", 1680, 1680, 1940, 1940),
        ],
        gaps: "",
        unspaced: "",
        check: "ok",
        selection: "pairs [] gaps [via2 360 405] tight [] before []",
    },
    More {
        name: "space at reach",
        edit: "space at reach",
        cuts: &[
            ("v0", "via2", 0, 0, 260, 260),
            ("v1", "via2", 0, 560, 260, 820),
            ("v2", "via2", 0, 1120, 260, 1380),
            ("v3", "via2", 0, 1680, 260, 1940),
            ("v4", "via2", 560, 0, 820, 260),
            ("v5", "via2", 560, 560, 820, 820),
            ("v6", "via2", 560, 1120, 820, 1380),
            ("v7", "via2", 560, 1680, 820, 1940),
            ("v8", "via2", 1120, 0, 1380, 260),
            ("v9", "via2", 1120, 560, 1380, 820),
            ("v10", "via2", 1120, 1120, 1380, 1380),
            ("v11", "via2", 1120, 1680, 1380, 1940),
            ("v12", "via2", 1680, 0, 1940, 260),
            ("v13", "via2", 1680, 560, 1940, 820),
            ("v14", "via2", 1680, 1120, 1940, 1380),
            ("v15", "via2", 1680, 1680, 1940, 1940),
            ("v16", "via2", 2240, 2240, 2500, 2500),
        ],
        before: &[],
        gaps: "via2 v0,v1 400; via2 v0,v4 400; via2 v0,v5 400; via2 v1,v2 400; via2 v1,v4 400; via2 v1,v5 400; via2 v1,v6 400; via2 v10,v11 400; via2 v10,v13 400; via2 v10,v14 400; via2 v10,v15 400; via2 v10,v5 400; via2 v10,v6 400; via2 v10,v7 400; via2 v10,v9 400; via2 v11,v14 400; via2 v11,v15 400; via2 v11,v6 400; via2 v11,v7 400; via2 v12,v13 400; via2 v12,v8 400; via2 v12,v9 400; via2 v13,v14 400; via2 v13,v8 400; via2 v13,v9 400; via2 v14,v15 400; via2 v14,v9 400; via2 v15,v16 400; via2 v2,v3 400; via2 v2,v5 400; via2 v2,v6 400; via2 v2,v7 400; via2 v3,v6 400; via2 v3,v7 400; via2 v4,v5 400; via2 v4,v8 400; via2 v4,v9 400; via2 v5,v6 400; via2 v5,v8 400; via2 v5,v9 400; via2 v6,v7 400; via2 v6,v9 400; via2 v8,v9 400",
        unspaced: "via2: (0, 0)-(0.26, 0.26) um and (0, 0.56)-(0.26, 0.82) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.4 um | via2: (0, 0)-(0.26, 0.26) um and (0.56, 0)-(0.82, 0.26) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.4 um | via2: (0, 0.56)-(0.26, 0.82) um and (0, 1.12)-(0.26, 1.38) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.4 um | via2: (0, 0.56)-(0.26, 0.82) um and (0.56, 0.56)-(0.82, 0.82) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.4 um | via2: (0, 1.12)-(0.26, 1.38) um and (0, 1.68)-(0.26, 1.94) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.4 um | via2: (0, 1.12)-(0.26, 1.38) um and (0.56, 1.12)-(0.82, 1.38) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.4 um | via2: (0, 1.68)-(0.26, 1.94) um and (0.56, 1.68)-(0.82, 1.94) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.4 um | via2: (0.56, 0)-(0.82, 0.26) um and (0.56, 0.56)-(0.82, 0.82) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.4 um | via2: (0.56, 0)-(0.82, 0.26) um and (1.12, 0)-(1.38, 0.26) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.4 um | via2: (0.56, 0.56)-(0.82, 0.82) um and (0.56, 1.12)-(0.82, 1.38) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.4 um | via2: (0.56, 0.56)-(0.82, 0.82) um and (1.12, 0.56)-(1.38, 0.82) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.4 um | via2: (0.56, 1.12)-(0.82, 1.38) um and (0.56, 1.68)-(0.82, 1.94) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.4 um | via2: (0.56, 1.12)-(0.82, 1.38) um and (1.12, 1.12)-(1.38, 1.38) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.4 um | via2: (0.56, 1.68)-(0.82, 1.94) um and (1.12, 1.68)-(1.38, 1.94) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.4 um | via2: (1.12, 0)-(1.38, 0.26) um and (1.12, 0.56)-(1.38, 0.82) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.4 um | via2: (1.12, 0)-(1.38, 0.26) um and (1.68, 0)-(1.94, 0.26) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.4 um | via2: (1.12, 0.56)-(1.38, 0.82) um and (1.12, 1.12)-(1.38, 1.38) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.4 um | via2: (1.12, 0.56)-(1.38, 0.82) um and (1.68, 0.56)-(1.94, 0.82) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.4 um | via2: (1.12, 1.12)-(1.38, 1.38) um and (1.12, 1.68)-(1.38, 1.94) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.4 um | via2: (1.12, 1.12)-(1.38, 1.38) um and (1.68, 1.12)-(1.94, 1.38) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.4 um | via2: (1.12, 1.68)-(1.38, 1.94) um and (1.68, 1.68)-(1.94, 1.94) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.4 um | via2: (1.68, 0)-(1.94, 0.26) um and (1.68, 0.56)-(1.94, 0.82) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.4 um | via2: (1.68, 0.56)-(1.94, 0.82) um and (1.68, 1.12)-(1.94, 1.38) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.4 um | via2: (1.68, 1.12)-(1.94, 1.38) um and (1.68, 1.68)-(1.94, 1.94) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.4 um",
        check: "fault: gf180mcuD's decks would read the lowering's cuts as an array under its space, where the arrays' rule held no gap between the vias, a fault of the lowering: [('via2', ['v0', 'v1'], 400), ('via2', ['v0', 'v4'], 400), ('via2', ['v1', 'v2'], 400), ('via2', ['v1', 'v5'], 400), ('via2', ['v10', 'v11'], 400), ('via2', ['v10', 'v14'], 400), ('via2', ['v10', 'v6'], 400), ('via2', ['v10', 'v9'], 400), ('via2', ['v11', 'v15'], 400), ('via2', ['v11', 'v7'], 400), ('via2', ['v12', 'v13'], 400), ('via2', ['v12', 'v8'], 400), ('via2', ['v13', 'v14'], 400), ('via2', ['v13', 'v9'], 400), ('via2', ['v14', 'v15'], 400), ('via2', ['v2', 'v3'], 400), ('via2', ['v2', 'v6'], 400), ('via2', ['v3', 'v7'], 400), ('via2', ['v4', 'v5'], 400), ('via2', ['v4', 'v8'], 400), ('via2', ['v5', 'v6'], 400), ('via2', ['v5', 'v9'], 400), ('via2', ['v6', 'v7'], 400), ('via2', ['v8', 'v9'], 400)]",
        selection: "pairs [] gaps [via2 400 405] tight [] before []",
    },
    More {
        name: "thin diagonal",
        edit: "",
        cuts: &[
            ("v0", "via2", 0, 0, 260, 260),
            ("v1", "via2", 0, 520, 260, 780),
            ("v2", "via2", 0, 1040, 260, 1300),
            ("v3", "via2", 0, 1560, 260, 1820),
            ("v4", "via2", 0, 2080, 260, 2340),
            ("v5", "via2", 0, 2600, 260, 2860),
            ("v6", "via2", 0, 3120, 260, 3380),
            ("v7", "via2", 0, 3640, 260, 3900),
            ("v8", "via2", 520, 0, 780, 260),
            ("v9", "via2", 520, 520, 780, 780),
            ("v10", "via2", 520, 1040, 780, 1300),
            ("v11", "via2", 520, 1560, 780, 1820),
            ("v12", "via2", 520, 2080, 780, 2340),
            ("v13", "via2", 520, 2600, 780, 2860),
            ("v14", "via2", 520, 3120, 780, 3380),
            ("v15", "via2", 520, 3640, 780, 3900),
            ("v16", "via2", 1080, 4200, 1340, 4460),
            ("v17", "via2", 1080, 4720, 1340, 4980),
            ("v18", "via2", 1600, 4200, 1860, 4460),
            ("v19", "via2", 1600, 4720, 1860, 4980),
            ("v20", "via2", 2120, 4200, 2380, 4460),
            ("v21", "via2", 2120, 4720, 2380, 4980),
            ("v22", "via2", 2640, 4200, 2900, 4460),
            ("v23", "via2", 2640, 4720, 2900, 4980),
            ("v24", "via2", 3160, 4200, 3420, 4460),
            ("v25", "via2", 3160, 4720, 3420, 4980),
            ("v26", "via2", 3680, 4200, 3940, 4460),
            ("v27", "via2", 3680, 4720, 3940, 4980),
            ("v28", "via2", 4200, 4200, 4460, 4460),
            ("v29", "via2", 4200, 4720, 4460, 4980),
            ("v30", "via2", 4720, 4200, 4980, 4460),
            ("v31", "via2", 4720, 4720, 4980, 4980),
        ],
        before: &[],
        gaps: "",
        unspaced: "",
        check: "ok",
        selection: "pairs [] gaps [via2 360 405] tight [] before []",
    },
    More {
        name: "groups in order",
        edit: "",
        cuts: &[
            ("A", "via2", 0, 0, 260, 260),
            ("A", "via2", 0, 520, 260, 780),
            ("A", "via2", 0, 1040, 260, 1300),
            ("A", "via2", 0, 1560, 260, 1820),
            ("A", "via2", 520, 0, 780, 260),
            ("A", "via2", 520, 520, 780, 780),
            ("A", "via2", 520, 1040, 780, 1300),
            ("A", "via2", 520, 1560, 780, 1820),
            ("A", "via2", 1040, 0, 1300, 260),
            ("A", "via2", 1040, 520, 1300, 780),
            ("A", "via2", 1040, 1040, 1300, 1300),
            ("A", "via2", 1040, 1560, 1300, 1820),
            ("A", "via2", 1560, 0, 1820, 260),
            ("A", "via2", 1560, 520, 1820, 780),
            ("A", "via2", 1560, 1040, 1820, 1300),
            ("A", "via2", 1560, 1560, 1820, 1820),
            ("B", "via2", 10000, 0, 10260, 260),
            ("B", "via2", 10000, 520, 10260, 780),
            ("B", "via2", 10000, 1040, 10260, 1300),
            ("B", "via2", 10000, 1560, 10260, 1820),
            ("B", "via2", 10520, 0, 10780, 260),
            ("B", "via2", 10520, 520, 10780, 780),
            ("B", "via2", 10520, 1040, 10780, 1300),
            ("B", "via2", 10520, 1560, 10780, 1820),
            ("B", "via2", 11040, 0, 11300, 260),
            ("B", "via2", 11040, 520, 11300, 780),
            ("B", "via2", 11040, 1040, 11300, 1300),
            ("B", "via2", 11040, 1560, 11300, 1820),
            ("B", "via2", 11560, 0, 11820, 260),
            ("B", "via2", 11560, 520, 11820, 780),
            ("B", "via2", 11560, 1040, 11820, 1300),
            ("B", "via2", 11560, 1560, 11820, 1820),
        ],
        before: &[("via2", 12120, 0, 12380, 260), ("via2", 2120, 0, 2380, 260)],
        gaps: "",
        unspaced: "via2: (0, 0)-(0.26, 0.26) um and (0, 0.52)-(0.26, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 0)-(0.26, 0.26) um and (0.52, 0)-(0.78, 0.26) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 0.52)-(0.26, 0.78) um and (0, 1.04)-(0.26, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 0.52)-(0.26, 0.78) um and (0.52, 0.52)-(0.78, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.04)-(0.26, 1.3) um and (0, 1.56)-(0.26, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.04)-(0.26, 1.3) um and (0.52, 1.04)-(0.78, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.56)-(0.26, 1.82) um and (0.52, 1.56)-(0.78, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 0)-(0.78, 0.26) um and (0.52, 0.52)-(0.78, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 0)-(0.78, 0.26) um and (1.04, 0)-(1.3, 0.26) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 0.52)-(0.78, 0.78) um and (0.52, 1.04)-(0.78, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 0.52)-(0.78, 0.78) um and (1.04, 0.52)-(1.3, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 1.04)-(0.78, 1.3) um and (0.52, 1.56)-(0.78, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 1.04)-(0.78, 1.3) um and (1.04, 1.04)-(1.3, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 1.56)-(0.78, 1.82) um and (1.04, 1.56)-(1.3, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 0)-(1.3, 0.26) um and (1.04, 0.52)-(1.3, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 0)-(1.3, 0.26) um and (1.56, 0)-(1.82, 0.26) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 0.52)-(1.3, 0.78) um and (1.04, 1.04)-(1.3, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 0.52)-(1.3, 0.78) um and (1.56, 0.52)-(1.82, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 1.04)-(1.3, 1.3) um and (1.04, 1.56)-(1.3, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 1.04)-(1.3, 1.3) um and (1.56, 1.04)-(1.82, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 1.56)-(1.3, 1.82) um and (1.56, 1.56)-(1.82, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.56, 0)-(1.82, 0.26) um and (1.56, 0.52)-(1.82, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.56, 0.52)-(1.82, 0.78) um and (1.56, 1.04)-(1.82, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.56, 1.04)-(1.82, 1.3) um and (1.56, 1.56)-(1.82, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (2.12, 0)-(2.38, 0.26) um and (1.56, 0)-(1.82, 0.26) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (10, 0)-(10.26, 0.26) um and (10, 0.52)-(10.26, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (10, 0)-(10.26, 0.26) um and (10.52, 0)-(10.78, 0.26) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (10, 0.52)-(10.26, 0.78) um and (10, 1.04)-(10.26, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (10, 0.52)-(10.26, 0.78) um and (10.52, 0.52)-(10.78, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (10, 1.04)-(10.26, 1.3) um and (10, 1.56)-(10.26, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (10, 1.04)-(10.26, 1.3) um and (10.52, 1.04)-(10.78, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (10, 1.56)-(10.26, 1.82) um and (10.52, 1.56)-(10.78, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (10.52, 0)-(10.78, 0.26) um and (10.52, 0.52)-(10.78, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (10.52, 0)-(10.78, 0.26) um and (11.04, 0)-(11.3, 0.26) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (10.52, 0.52)-(10.78, 0.78) um and (10.52, 1.04)-(10.78, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (10.52, 0.52)-(10.78, 0.78) um and (11.04, 0.52)-(11.3, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (10.52, 1.04)-(10.78, 1.3) um and (10.52, 1.56)-(10.78, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (10.52, 1.04)-(10.78, 1.3) um and (11.04, 1.04)-(11.3, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (10.52, 1.56)-(10.78, 1.82) um and (11.04, 1.56)-(11.3, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (11.04, 0)-(11.3, 0.26) um and (11.04, 0.52)-(11.3, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (11.04, 0)-(11.3, 0.26) um and (11.56, 0)-(11.82, 0.26) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (11.04, 0.52)-(11.3, 0.78) um and (11.04, 1.04)-(11.3, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (11.04, 0.52)-(11.3, 0.78) um and (11.56, 0.52)-(11.82, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (11.04, 1.04)-(11.3, 1.3) um and (11.04, 1.56)-(11.3, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (11.04, 1.04)-(11.3, 1.3) um and (11.56, 1.04)-(11.82, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (11.04, 1.56)-(11.3, 1.82) um and (11.56, 1.56)-(11.82, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (11.56, 0)-(11.82, 0.26) um and (11.56, 0.52)-(11.82, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (11.56, 0.52)-(11.82, 0.78) um and (11.56, 1.04)-(11.82, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (11.56, 1.04)-(11.82, 1.3) um and (11.56, 1.56)-(11.82, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (12.12, 0)-(12.38, 0.26) um and (11.56, 0)-(11.82, 0.26) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um",
        check: "fault: gf180mcuD's decks would read the lowering's cuts as an array under its space, where the arrays' rule held no gap between the vias, a fault of the lowering: [('via2', ['A', 'the cuts drawn before at (2.12, 0) um'], 405), ('via2', ['B', 'the cuts drawn before at (12.12, 0) um'], 405)]",
        selection: "pairs [] gaps [via2 360 405] tight [A via2; B via2] before [A via2 existing geometry False; B via2 existing geometry False]",
    },
    More {
        name: "single grown",
        edit: "",
        cuts: &[
            ("A", "via2", 0, 0, 260, 260),
            ("A", "via2", 0, 520, 260, 780),
            ("A", "via2", 0, 1040, 260, 1300),
            ("A", "via2", 0, 1560, 260, 1820),
            ("A", "via2", 520, 0, 780, 260),
            ("A", "via2", 520, 520, 780, 780),
            ("A", "via2", 520, 1040, 780, 1300),
            ("A", "via2", 520, 1560, 780, 1820),
            ("A", "via2", 1040, 0, 1300, 260),
            ("A", "via2", 1040, 520, 1300, 780),
            ("A", "via2", 1040, 1040, 1300, 1300),
            ("A", "via2", 1040, 1560, 1300, 1820),
            ("A", "via2", 1560, 0, 1820, 260),
            ("A", "via2", 1560, 520, 1820, 780),
            ("A", "via2", 1560, 1040, 1820, 1300),
            ("A", "via2", 1560, 1560, 1820, 1820),
            ("B", "via2", 2320, 0, 2580, 260),
        ],
        before: &[],
        gaps: "",
        unspaced: "via2: (0, 0)-(0.26, 0.26) um and (0, 0.52)-(0.26, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 0)-(0.26, 0.26) um and (0.52, 0)-(0.78, 0.26) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 0.52)-(0.26, 0.78) um and (0, 1.04)-(0.26, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 0.52)-(0.26, 0.78) um and (0.52, 0.52)-(0.78, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.04)-(0.26, 1.3) um and (0, 1.56)-(0.26, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.04)-(0.26, 1.3) um and (0.52, 1.04)-(0.78, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.56)-(0.26, 1.82) um and (0.52, 1.56)-(0.78, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 0)-(0.78, 0.26) um and (0.52, 0.52)-(0.78, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 0)-(0.78, 0.26) um and (1.04, 0)-(1.3, 0.26) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 0.52)-(0.78, 0.78) um and (0.52, 1.04)-(0.78, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 0.52)-(0.78, 0.78) um and (1.04, 0.52)-(1.3, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 1.04)-(0.78, 1.3) um and (0.52, 1.56)-(0.78, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 1.04)-(0.78, 1.3) um and (1.04, 1.04)-(1.3, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 1.56)-(0.78, 1.82) um and (1.04, 1.56)-(1.3, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 0)-(1.3, 0.26) um and (1.04, 0.52)-(1.3, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 0)-(1.3, 0.26) um and (1.56, 0)-(1.82, 0.26) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 0.52)-(1.3, 0.78) um and (1.04, 1.04)-(1.3, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 0.52)-(1.3, 0.78) um and (1.56, 0.52)-(1.82, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 1.04)-(1.3, 1.3) um and (1.04, 1.56)-(1.3, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 1.04)-(1.3, 1.3) um and (1.56, 1.04)-(1.82, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 1.56)-(1.3, 1.82) um and (1.56, 1.56)-(1.82, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.56, 0)-(1.82, 0.26) um and (1.56, 0.52)-(1.82, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.56, 0.52)-(1.82, 0.78) um and (1.56, 1.04)-(1.82, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.56, 1.04)-(1.82, 1.3) um and (1.56, 1.56)-(1.82, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um",
        check: "ok",
        selection: "pairs [via2 A,B] gaps [via2 360 405] tight [A via2] before []",
    },
    More {
        name: "before not grown",
        edit: "",
        cuts: &[
            ("A", "via2", 0, 0, 260, 260),
            ("A", "via2", 0, 520, 260, 780),
            ("A", "via2", 0, 1040, 260, 1300),
            ("A", "via2", 0, 1560, 260, 1820),
            ("A", "via2", 520, 0, 780, 260),
            ("A", "via2", 520, 520, 780, 780),
            ("A", "via2", 520, 1040, 780, 1300),
            ("A", "via2", 520, 1560, 780, 1820),
            ("A", "via2", 1040, 0, 1300, 260),
            ("A", "via2", 1040, 520, 1300, 780),
            ("A", "via2", 1040, 1040, 1300, 1300),
            ("A", "via2", 1040, 1560, 1300, 1820),
            ("A", "via2", 1560, 0, 1820, 260),
            ("A", "via2", 1560, 520, 1820, 780),
            ("A", "via2", 1560, 1040, 1820, 1300),
            ("A", "via2", 1560, 1560, 1820, 1820),
        ],
        before: &[("via2", 2320, 0, 2580, 260)],
        gaps: "",
        unspaced: "via2: (0, 0)-(0.26, 0.26) um and (0, 0.52)-(0.26, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 0)-(0.26, 0.26) um and (0.52, 0)-(0.78, 0.26) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 0.52)-(0.26, 0.78) um and (0, 1.04)-(0.26, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 0.52)-(0.26, 0.78) um and (0.52, 0.52)-(0.78, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.04)-(0.26, 1.3) um and (0, 1.56)-(0.26, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.04)-(0.26, 1.3) um and (0.52, 1.04)-(0.78, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.56)-(0.26, 1.82) um and (0.52, 1.56)-(0.78, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 0)-(0.78, 0.26) um and (0.52, 0.52)-(0.78, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 0)-(0.78, 0.26) um and (1.04, 0)-(1.3, 0.26) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 0.52)-(0.78, 0.78) um and (0.52, 1.04)-(0.78, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 0.52)-(0.78, 0.78) um and (1.04, 0.52)-(1.3, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 1.04)-(0.78, 1.3) um and (0.52, 1.56)-(0.78, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 1.04)-(0.78, 1.3) um and (1.04, 1.04)-(1.3, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 1.56)-(0.78, 1.82) um and (1.04, 1.56)-(1.3, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 0)-(1.3, 0.26) um and (1.04, 0.52)-(1.3, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 0)-(1.3, 0.26) um and (1.56, 0)-(1.82, 0.26) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 0.52)-(1.3, 0.78) um and (1.04, 1.04)-(1.3, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 0.52)-(1.3, 0.78) um and (1.56, 0.52)-(1.82, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 1.04)-(1.3, 1.3) um and (1.04, 1.56)-(1.3, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 1.04)-(1.3, 1.3) um and (1.56, 1.04)-(1.82, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 1.56)-(1.3, 1.82) um and (1.56, 1.56)-(1.82, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.56, 0)-(1.82, 0.26) um and (1.56, 0.52)-(1.82, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.56, 0.52)-(1.82, 0.78) um and (1.56, 1.04)-(1.82, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.56, 1.04)-(1.82, 1.3) um and (1.56, 1.56)-(1.82, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um",
        check: "ok",
        selection: "pairs [] gaps [via2 360 405] tight [A via2] before []",
    },
    More {
        name: "blocks of sixteen",
        edit: "",
        cuts: &[
            ("A", "via2", 0, 0, 260, 260),
            ("A", "via2", 0, 520, 260, 780),
            ("A", "via2", 0, 1040, 260, 1300),
            ("A", "via2", 0, 1560, 260, 1820),
            ("A", "via2", 520, 0, 780, 260),
            ("A", "via2", 520, 520, 780, 780),
            ("A", "via2", 520, 1040, 780, 1300),
            ("A", "via2", 520, 1560, 780, 1820),
            ("B", "via2", 1080, 0, 1340, 260),
            ("B", "via2", 1080, 520, 1340, 780),
            ("B", "via2", 1080, 1040, 1340, 1300),
            ("B", "via2", 1080, 1560, 1340, 1820),
            ("B", "via2", 1600, 0, 1860, 260),
            ("B", "via2", 1600, 520, 1860, 780),
            ("B", "via2", 1600, 1040, 1860, 1300),
            ("B", "via2", 1600, 1560, 1860, 1820),
        ],
        before: &[],
        gaps: "via2 A,B 405",
        unspaced: "via2: (0, 0)-(0.26, 0.26) um and (0, 0.52)-(0.26, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 0)-(0.26, 0.26) um and (0.52, 0)-(0.78, 0.26) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 0.52)-(0.26, 0.78) um and (0, 1.04)-(0.26, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 0.52)-(0.26, 0.78) um and (0.52, 0.52)-(0.78, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.04)-(0.26, 1.3) um and (0, 1.56)-(0.26, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.04)-(0.26, 1.3) um and (0.52, 1.04)-(0.78, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.56)-(0.26, 1.82) um and (0.52, 1.56)-(0.78, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 0)-(0.78, 0.26) um and (0.52, 0.52)-(0.78, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 0)-(0.78, 0.26) um and (1.08, 0)-(1.34, 0.26) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 0.52)-(0.78, 0.78) um and (0.52, 1.04)-(0.78, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 0.52)-(0.78, 0.78) um and (1.08, 0.52)-(1.34, 0.78) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 1.04)-(0.78, 1.3) um and (0.52, 1.56)-(0.78, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 1.04)-(0.78, 1.3) um and (1.08, 1.04)-(1.34, 1.3) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 1.56)-(0.78, 1.82) um and (1.08, 1.56)-(1.34, 1.82) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.08, 0)-(1.34, 0.26) um and (1.08, 0.52)-(1.34, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.08, 0)-(1.34, 0.26) um and (1.6, 0)-(1.86, 0.26) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.08, 0.52)-(1.34, 0.78) um and (1.08, 1.04)-(1.34, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.08, 0.52)-(1.34, 0.78) um and (1.6, 0.52)-(1.86, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.08, 1.04)-(1.34, 1.3) um and (1.08, 1.56)-(1.34, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.08, 1.04)-(1.34, 1.3) um and (1.6, 1.04)-(1.86, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.08, 1.56)-(1.34, 1.82) um and (1.6, 1.56)-(1.86, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.6, 0)-(1.86, 0.26) um and (1.6, 0.52)-(1.86, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.6, 0.52)-(1.86, 0.78) um and (1.6, 1.04)-(1.86, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.6, 1.04)-(1.86, 1.3) um and (1.6, 1.56)-(1.86, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um",
        check: "fault: gf180mcuD's decks would read the lowering's cuts as an array under its space, where the arrays' rule held no gap between the vias, a fault of the lowering: [('via2', ['A', 'B'], 405)]",
        selection: "pairs [via2 A,B] gaps [via2 360 405] tight [A via2; B via2] before []",
    },
    More {
        name: "crowded before",
        edit: "",
        cuts: &[
            ("A", "via2", 0, 0, 260, 260),
            ("A", "via2", 0, 520, 260, 780),
            ("A", "via2", 0, 1040, 260, 1300),
            ("A", "via2", 0, 1560, 260, 1820),
            ("A", "via2", 520, 0, 780, 260),
            ("A", "via2", 520, 520, 780, 780),
            ("A", "via2", 520, 1040, 780, 1300),
            ("A", "via2", 520, 1560, 780, 1820),
            ("A", "via2", 1040, 0, 1300, 260),
            ("A", "via2", 1040, 520, 1300, 780),
            ("A", "via2", 1040, 1040, 1300, 1300),
            ("A", "via2", 1040, 1560, 1300, 1820),
            ("A", "via2", 1560, 0, 1820, 260),
            ("A", "via2", 1560, 520, 1820, 780),
            ("A", "via2", 1560, 1040, 1820, 1300),
            ("A", "via2", 1560, 1560, 1820, 1820),
        ],
        before: &[("via2", 2120, 0, 2380, 260), ("via2", 2640, 0, 2900, 260)],
        gaps: "",
        unspaced: "via2: (0, 0)-(0.26, 0.26) um and (0, 0.52)-(0.26, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 0)-(0.26, 0.26) um and (0.52, 0)-(0.78, 0.26) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 0.52)-(0.26, 0.78) um and (0, 1.04)-(0.26, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 0.52)-(0.26, 0.78) um and (0.52, 0.52)-(0.78, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.04)-(0.26, 1.3) um and (0, 1.56)-(0.26, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.04)-(0.26, 1.3) um and (0.52, 1.04)-(0.78, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0, 1.56)-(0.26, 1.82) um and (0.52, 1.56)-(0.78, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 0)-(0.78, 0.26) um and (0.52, 0.52)-(0.78, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 0)-(0.78, 0.26) um and (1.04, 0)-(1.3, 0.26) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 0.52)-(0.78, 0.78) um and (0.52, 1.04)-(0.78, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 0.52)-(0.78, 0.78) um and (1.04, 0.52)-(1.3, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 1.04)-(0.78, 1.3) um and (0.52, 1.56)-(0.78, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 1.04)-(0.78, 1.3) um and (1.04, 1.04)-(1.3, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (0.52, 1.56)-(0.78, 1.82) um and (1.04, 1.56)-(1.3, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 0)-(1.3, 0.26) um and (1.04, 0.52)-(1.3, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 0)-(1.3, 0.26) um and (1.56, 0)-(1.82, 0.26) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 0.52)-(1.3, 0.78) um and (1.04, 1.04)-(1.3, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 0.52)-(1.3, 0.78) um and (1.56, 0.52)-(1.82, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 1.04)-(1.3, 1.3) um and (1.04, 1.56)-(1.3, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 1.04)-(1.3, 1.3) um and (1.56, 1.04)-(1.82, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.04, 1.56)-(1.3, 1.82) um and (1.56, 1.56)-(1.82, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.56, 0)-(1.82, 0.26) um and (1.56, 0.52)-(1.82, 0.78) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.56, 0.52)-(1.82, 0.78) um and (1.56, 1.04)-(1.82, 1.3) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (1.56, 1.04)-(1.82, 1.3) um and (1.56, 1.56)-(1.82, 1.82) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (2.12, 0)-(2.38, 0.26) um and (1.56, 0)-(1.82, 0.26) um stand 0.3 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um | via2: (2.12, 0)-(2.38, 0.26) um and (2.64, 0)-(2.9, 0.26) um stand 0.26 um apart in an array that gf180mcuD's decks read, under its space of 0.36 um",
        check: "fault: gf180mcuD's decks would read the lowering's cuts as an array under its space, where the arrays' rule held no gap between the vias, a fault of the lowering: [('via2', ['A', 'the cuts drawn before at (2.12, 0) um'], 405)]",
        selection: "pairs [] gaps [via2 360 405] tight [A via2] before [A via2 existing geometry True]",
    },
    More {
        name: "tight and not",
        edit: "",
        cuts: &[
            ("A", "via2", 0, 0, 260, 260),
            ("A", "via2", 520, 0, 780, 260),
            ("B", "via2", 10000, 0, 10260, 260),
            ("B", "via2", 10660, 0, 10920, 260),
        ],
        before: &[],
        gaps: "",
        unspaced: "",
        check: "ok",
        selection: "pairs [] gaps [via2 360 405] tight [A via2] before []",
    },
    More {
        name: "reach past",
        edit: "reach past 64 bits",
        cuts: &[
            ("A", "via2", 0, 0, 260, 260),
            ("A", "via2", 0, 520, 260, 780),
            ("A", "via2", 520, 0, 780, 260),
            ("A", "via2", 520, 520, 780, 780),
            ("B", "via2", 10000, 0, 10260, 260),
        ],
        before: &[("via2", 20000, 0, 20260, 260)],
        gaps: "",
        unspaced: "",
        check: "ok",
        selection: "pairs [] gaps [via2 360 9223372036854775808] tight [A via2] before []",
    },
    More {
        name: "reach and size past",
        edit: "reach and size past 64 bits",
        cuts: &[
            ("A", "via2", 0, 0, 260, 260),
            ("A", "via2", 0, 520, 260, 780),
            ("A", "via2", 520, 0, 780, 260),
            ("A", "via2", 520, 520, 780, 780),
            (
                "B",
                "via2",
                -4611686018427387904,
                0,
                -4611686018427387644,
                260,
            ),
            (
                "C",
                "via2",
                4611686018427387904,
                0,
                4611686018427388164,
                260,
            ),
        ],
        before: &[("via2", 20000, 0, 20260, 260)],
        gaps: "",
        unspaced: "",
        check: "ok",
        selection: "pairs [] gaps [via2 360 9223372036854775802] tight [A via2] before []",
    },
    More {
        name: "grown past",
        edit: "grown past 64 bits",
        cuts: &[
            ("A", "via2", 0, 0, 260, 260),
            ("A", "via2", 0, 620, 260, 880),
            ("A", "via2", 0, 1240, 260, 1500),
            ("A", "via2", 0, 1860, 260, 2120),
            ("A", "via2", 620, 0, 880, 260),
            ("A", "via2", 620, 620, 880, 880),
            ("A", "via2", 620, 1240, 880, 1500),
            ("A", "via2", 620, 1860, 880, 2120),
            ("A", "via2", 1240, 0, 1500, 260),
            ("A", "via2", 1240, 620, 1500, 880),
            ("A", "via2", 1240, 1240, 1500, 1500),
            ("A", "via2", 1240, 1860, 1500, 2120),
            ("A", "via2", 1860, 0, 2120, 260),
            ("A", "via2", 1860, 620, 2120, 880),
            ("A", "via2", 1860, 1240, 2120, 1500),
            ("A", "via2", 1860, 1860, 2120, 2120),
            ("B", "via2", 102240, 0, 102500, 260),
        ],
        before: &[],
        gaps: "",
        unspaced: "",
        check: "ok",
        selection: "pairs [via2 A,B] gaps [via2 360 405] tight [] before []",
    },
];
