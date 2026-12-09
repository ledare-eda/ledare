// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn bounds_between_neighbours_are_their_gaps_and_the_rest_beyond() {
    let bound = |lower, upper, least| Bound {
        lower,
        upper,
        least,
    };
    let (neighbours, beyond) = split(
        vec![
            (bound(0, 1, 300), "a".into()),
            (bound(0, 1, 400), "b".into()),
            (bound(0, 2, 450), "c".into()),
            (bound(0, 2, 420), "d".into()),
            (bound(1, 3, 100), "e".into()),
        ],
        3,
    );
    assert_eq!(neighbours, vec![Some(400), None, None]);
    assert_eq!(
        beyond,
        vec![
            (bound(0, 2, 450), "c".into()),
            (bound(1, 3, 100), "e".into())
        ]
    );
}

use crate::fixtures::{r, row, tech, varied};

/// A row of transistors of `kind`, its diffusion 1 um tall and 1 um wide,
/// its gate's poly `past` it each way.
fn transistors(kind: &str, past: i64) -> mos::Row {
    let active = r(-500, 0, 500, 1000);
    row(
        kind,
        active,
        vec![
            Shape::new("diff", active, ""),
            Shape::new("poly", r(-100, -past, 100, 1000 + past), ""),
        ],
    )
}

/// A row of the substrate's taps, 360 nm tall.
fn substrate_taps() -> mos::Row {
    let active = r(-500, 0, 500, 360);
    row("ptap", active, vec![Shape::new("tap", active, "")])
}

/// How far above the lower row `a` the upper row `b` stands for the top of
/// a band of `marker` past `a`, as a run of `a` alone would draw it, to keep
/// the marker's space to `b`'s shapes on `layer`.
fn band_apart(
    tech: &Tech,
    view: &Tech,
    marker: &str,
    a: &mos::Row,
    b: &mos::Row,
    layer: &str,
) -> i64 {
    let m = tech.mos_marker(marker).expect("the marker");
    let cap = view.extension("poly", "diff").unwrap();
    let growth = view
        .relaxed_end_cap()
        .unwrap()
        .map_or(0, |relaxed| (relaxed - cap).max(0));
    let top = (a.shapes.iter())
        .map(|s| match s.layer.as_str() {
            "poly" => s.rect.y1 + m.poly_enclosure_nm + growth,
            _ => s.rect.y1 + m.diffusion_enclosure_nm,
        })
        .max()
        .expect("shapes");
    let top = tech.snap_up(top).unwrap();
    let y = (b.shapes.iter())
        .filter(|s| s.layer == layer)
        .map(|s| s.rect.y0)
        .min()
        .expect("a shape");
    top + tech.marker_space(marker, layer).unwrap() - y + b.bottom - a.top
}

#[test]
fn a_pairs_least_gap_is_its_rules_at_the_larger_view_or_the_bands_bound() {
    // A thick NMOS row of gf180mcuD under Dualgate, a core row of the
    // substrate's taps above it, nothing else between them: their least gap
    // is the rules between their shapes at the larger of their views', or
    // the band that a run of the thick row alone would draw kept DV.3 from
    // the taps, whichever asks more, which the band does here; exactly what
    // the stacking asks of the two as neighbours.
    let tech = tech("gf180mcuD");
    let thick = tech.under(["dualgate"]).unwrap();
    let (nmos, taps) = (transistors("nmos", 300), substrate_taps());
    let marked = vec!["dualgate".to_string()];
    let found = pair_gap(
        &tech,
        LeastRows::default(),
        (&thick, &marked, &nmos),
        (&tech, &[], &taps),
    )
    .unwrap();
    let mixed = Mixed {
        views: vec![&thick, &tech],
        wells: vec![Vec::new(), Vec::new()],
        neighbours: vec![None],
        beyond: Vec::new(),
        outward: Vec::new(),
    };
    let rules = mixed
        .least_gap(LeastRows::default(), 0, &nmos, &taps)
        .unwrap();
    let band = band_apart(&tech, &thick, "dualgate", &nmos, &taps, "tap");
    assert!(band > rules, "{band} {rules}");
    assert_eq!(found, band.max(rules));
    // Under one set of markers, no band's bound: the rules alone.
    let same = pair_gap(
        &tech,
        LeastRows::default(),
        (&thick, &marked, &nmos),
        (&thick, &marked, &taps),
    )
    .unwrap();
    let one = Mixed {
        views: vec![&thick, &thick],
        ..mixed
    };
    assert_eq!(
        same,
        one.least_gap(LeastRows::default(), 0, &nmos, &taps)
            .unwrap()
    );
}

#[test]
fn a_pairs_least_gap_reads_the_well_by_the_row_that_stands_in_it() {
    // Dualgate's n-well enclosure of diffusion lowered below the base's: a
    // thick PMOS row under it, a core row of the substrate's taps above it,
    // outside the well, its poly short enough that the well's edge binds.
    // The well's enclosure of the PMOS is its own view's, which the taps'
    // base view, larger, never widens.
    let tech = varied("gf180mcuD", |pdk| {
        let marker = (pdk.layout.get_or_insert_default().mos_markers.iter_mut())
            .find(|m| m.layer == "dualgate")
            .expect("Dualgate");
        for rule in &mut marker.rules {
            if rule.layer == "nwell" && rule.other == "diff" {
                rule.enclosure_nm = Some(200);
            }
        }
    });
    let lowered = tech.under(["dualgate"]).unwrap();
    let base = tech.enclosure("nwell", "diff").unwrap().sides;
    assert_eq!(lowered.enclosure("nwell", "diff").unwrap().sides, 200);
    assert!(base > 200, "{base}");
    let (pmos, taps) = (transistors("pmos", 100), substrate_taps());
    let marked = vec!["dualgate".to_string()];
    let found = pair_gap(
        &tech,
        LeastRows::default(),
        (&lowered, &marked, &pmos),
        (&tech, &[], &taps),
    )
    .unwrap();
    let rules_with = |well: &Tech| {
        Mixed {
            views: vec![&lowered, &tech],
            wells: vec![vec![well], Vec::new()],
            neighbours: vec![None],
            beyond: Vec::new(),
            outward: Vec::new(),
        }
        .least_gap(LeastRows::default(), 0, &pmos, &taps)
        .unwrap()
    };
    let (own, wide) = (rules_with(&lowered), rules_with(&tech));
    assert!(
        own < wide,
        "the base's enclosure would widen it: {own} {wide}"
    );
    let band = band_apart(&tech, &lowered, "dualgate", &pmos, &taps, "tap");
    assert_eq!(found, own.max(band));
    assert!(
        found < wide.max(band) || band >= wide,
        "{found} {own} {wide} {band}"
    );
}
