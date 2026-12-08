// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The matched cuts' climb, strips and enclosures on shapes made up for
//! them, and the work that many fingers, resistors and cuts cost.
//! matched_cuts_fixtures_test holds the rest, on cells that the rows and the
//! resistors draw.

use super::*;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

fn t(name: &str) -> String {
    name.to_owned()
}

fn layers(shapes: Vec<(&str, Rect, &str)>) -> Layers {
    let mut found = Layers::default();
    for (layer, r, net) in shapes {
        found
            .by_layer
            .entry(t(layer))
            .or_default()
            .push((r, t(net)));
    }
    found
}

/// sky130A's stack as the climb reads it: licon from diffusion and poly to
/// li, mcon to m1, via to m2.
fn cut_layers() -> Vec<CutLayer> {
    [
        ("licon", vec!["diff", "poly"], "li"),
        ("mcon", vec!["li"], "m1"),
        ("via", vec!["m1"], "m2"),
    ]
    .into_iter()
    .map(|(name, below, above)| CutLayer {
        name: t(name),
        below: below.into_iter().map(t).collect(),
        above: t(above),
    })
    .collect()
}

/// A finger whose source has a contact under li, an mcon on the li, m1 on
/// the mcon that a wire of its net joins, and a via on the wire: the
/// device's cuts up to its first via, and not the via of another net.
#[test]
fn a_fingers_cuts_up_to_its_first_via() {
    let shapes = layers(vec![
        ("diff", rect(0, 0, 1000, 1000), "s"),
        ("diff", rect(1500, 0, 2500, 1000), "d"),
        ("diff", rect(1000, 0, 1500, 1000), ""),
        ("licon", rect(400, 400, 600, 600), "s"),
        ("li", rect(300, 300, 700, 700), "s"),
        ("mcon", rect(400, 400, 600, 600), "s"),
        ("m1", rect(300, 300, 700, 700), "s"),
        ("m1", rect(700, 300, 5000, 700), "s"),
        ("via", rect(4000, 400, 4200, 600), "s"),
        ("via", rect(9000, 400, 9200, 600), "x"),
    ]);
    let found = cuts(
        &[rect(1000, 0, 1500, 1000)],
        &[],
        &[0],
        &shapes,
        &cut_layers(),
        &[t("li")],
        "m1",
    );
    let names: Vec<(&str, Rect)> = found.iter().map(|c| (c.layer.as_str(), c.rect)).collect();
    assert_eq!(
        names,
        [
            ("licon", rect(400, 400, 600, 600)),
            ("mcon", rect(400, 400, 600, 600)),
            ("via", rect(4000, 400, 4200, 600)),
        ]
    );
    assert!(found.iter().all(|c| c.owners == [0] && c.net == "s"));
}

#[test]
fn an_enclosure_on_every_side() {
    let cut = rect(0, 0, 100, 100);
    assert_eq!(enclosure(&cut, &[rect(-50, -30, 140, 120)]), 20);
    assert_eq!(enclosure(&cut, &[rect(0, 0, 50, 100)]), -1);
    assert_eq!(
        enclosure(&cut, &[rect(-50, -50, 50, 150), rect(50, -50, 150, 150)]),
        50
    );
}

/// A thousand fingers in a row, each between its own source and drain,
/// its gate's poly over it: each reads the shapes beside it, where the
/// Python held each finger to every diffusion and poly shape, three million.
/// The least side of one rectangle about a cut.
#[test]
fn the_least_side_of_one_rectangle() {
    let cut = rect(0, 0, 220, 220);
    assert_eq!(enclosure(&cut, &[rect(-20, -60, 240, 280)]), 20);
    assert_eq!(enclosure(&cut, &[rect(-120, -120, 340, 340)]), 120);
}

/// Two shapes that cover a side between them reach as far as both do; one
/// that covers part of a side reaches no further than the other.
#[test]
fn a_union_reaches_as_far_as_it_covers_the_whole_side() {
    let cut = rect(0, 0, 220, 220);
    let whole = [rect(-120, -120, 340, 110), rect(-120, 110, 340, 340)];
    assert_eq!(enclosure(&cut, &whole), 120);
    let part = [rect(-120, -120, 340, 340), rect(-500, -120, 0, 100)];
    assert_eq!(enclosure(&cut, &part), 120);
}

/// A cut that the metal doesn't cover is -1, apart from one that it covers
/// flush with a side, 0.
#[test]
fn a_cut_that_the_metal_doesnt_cover_is_enclosed_by_none() {
    let cut = rect(0, 0, 220, 220);
    assert_eq!(enclosure(&cut, &[rect(10, -60, 240, 280)]), -1);
    assert_eq!(enclosure(&cut, &[]), -1);
    assert_eq!(enclosure(&cut, &[rect(0, -60, 240, 280)]), 0);
}

#[test]
fn each_finger_reads_the_shapes_beside_it() {
    let n: i64 = 1000;
    let mut shapes = Vec::new();
    let mut channels = Vec::new();
    for i in 0..n {
        let x = i * 4000;
        shapes.push(("diff", rect(x, 0, x + 1000, 1000), "s"));
        shapes.push(("diff", rect(x + 1500, 0, x + 2500, 1000), "d"));
        shapes.push(("poly", rect(x + 1000, -500, x + 1500, 1500), "g"));
        channels.push(rect(x + 1000, 0, x + 1500, 1000));
    }
    let shapes = layers(shapes);
    COUNT.with(|c| c.set(0));
    let lands = finger_lands(&channels, &shapes);
    let read = COUNT.with(std::cell::Cell::get);
    assert!(lands.iter().all(|l| l.len() == 3));
    assert!(read >= 3 * n as usize, "read {read}");
    assert!(read <= 60 * n as usize, "read {read}");
}

/// A thousand matched resistors in one cell, each its own strip: each
/// looks its strips up once, by its nets, where the Python held each
/// resistor to every body and each body to every head, millions.
#[test]
fn each_strip_reads_its_own_heads() {
    let n: i64 = 1000;
    let mut drawn = Vec::new();
    let mut queries = Vec::new();
    for i in 0..n {
        let x = i * 3000;
        drawn.push((t("rpoly"), rect(x, 0, x + 1000, 4000), String::new()));
        drawn.push((t("poly"), rect(x, -500, x + 1000, 0), t(&format!("a{i}"))));
        drawn.push((
            t("poly"),
            rect(x, 4000, x + 1000, 4500),
            t(&format!("b{i}")),
        ));
        queries.push(StripQuery {
            cell: 0,
            body: t("rpoly"),
            head: t("poly"),
            nets: [t(&format!("a{i}")), t(&format!("b{i}"))],
            size: (1000, 4000),
            markers: Vec::new(),
        });
    }
    COUNT.with(|c| c.set(0));
    LOOKED.with(|c| c.set(0));
    let found = strips(&[drawn], &queries);
    let read = COUNT.with(std::cell::Cell::get);
    assert!(
        found.iter().enumerate().all(|(i, s)| {
            s.count == 1 && s.overlapping == 0 && s.heads == [3 * i + 1, 3 * i + 2]
        })
    );
    assert_eq!(LOOKED.with(std::cell::Cell::get), n as usize);
    assert!(read >= 2 * n as usize, "read {read}");
    assert!(read <= 60 * n as usize, "read {read}");
}

/// A thousand cuts in a row, each under its own pad of one net: each cut's
/// enclosure reads the metal near it, where the Python's judgements held
/// each cut to every shape of the layer, a million.
#[test]
fn each_cut_reads_the_metal_near_it() {
    let n: i64 = 1000;
    let mut metal = Vec::new();
    let mut held = Vec::new();
    for i in 0..n {
        let x = i * 5000;
        metal.push(("m1", rect(x - 100, -100, x + 300, 300), "s"));
        held.push((rect(x, 0, x + 200, 200), t("s")));
    }
    for touching in [true, false] {
        let mut asked = Enclosures::new(layers(metal.clone()));
        COUNT.with(|c| c.set(0));
        let found: Vec<i64> = held
            .iter()
            .map(|(cut, net)| asked.enclosure(cut, net, "m1", touching).unwrap())
            .collect();
        let read = COUNT.with(std::cell::Cell::get);
        assert!(found.iter().all(|&e| e == 100));
        // The layer grouped once, its net indexed once, and each cut's pad.
        assert_eq!(read, 3 * n as usize, "touching {touching}");
    }
}

/// A thousand cuts, each of its own net, among a thousand nets' wires on
/// the queried layer: the layer is grouped once, and each net's index
/// built where it is first asked for, where a scan of the layer for each
/// query read a million.
#[test]
fn each_query_reads_its_own_net() {
    let n: i64 = 1000;
    let nets: Vec<String> = (0..n).map(|i| format!("n{i}")).collect();
    let metal: Vec<(&str, Rect, &str)> = (0..n)
        .map(|i| {
            (
                "m1",
                rect(i * 5000 - 100, -100, i * 5000 + 300, 300),
                nets[i as usize].as_str(),
            )
        })
        .collect();
    let mut asked = Enclosures::new(layers(metal));
    COUNT.with(|c| c.set(0));
    for i in 0..n {
        let x = i * 5000;
        let found = asked.enclosure(&rect(x, 0, x + 200, 200), &nets[i as usize], "m1", true);
        assert_eq!(found, Some(100));
    }
    let read = COUNT.with(std::cell::Cell::get);
    assert!(read >= 2 * n as usize, "read {read}");
    assert!(read <= 4 * n as usize, "read {read}");
}

/// A device's two fingers on one cut: the cut lists the device once, in
/// the order that its devices first reach it.
#[test]
fn a_shared_cut_lists_each_device_once() {
    let shapes = layers(vec![
        ("diff", rect(0, 0, 1000, 1000), "s"),
        ("licon", rect(400, 400, 600, 600), "s"),
    ]);
    let channels = [
        rect(1000, 0, 1500, 1000),
        rect(-500, 0, 0, 1000),
        rect(200, -10, 800, 0),
    ];
    let found = cuts(
        &channels,
        &[],
        &[0, 0, 1],
        &shapes,
        &cut_layers(),
        &[t("li")],
        "m1",
    );
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].owners, [0, 1]);
}

/// One cut asked of a layer of a thousand unused nets' wires: the layer is
/// grouped once, and only the asked net's shapes indexed, where indexing
/// every net on the layer's first query would index a thousand more.
#[test]
fn a_query_indexes_its_own_net_alone() {
    let n: i64 = 1000;
    let nets: Vec<String> = (0..n).map(|i| format!("unused{i}")).collect();
    let mut metal: Vec<(&str, Rect, &str)> = (0..n)
        .map(|i| {
            (
                "m1",
                rect(0, 2000 * (i + 1), 2_000_000, 2000 * (i + 1) + 400),
                nets[i as usize].as_str(),
            )
        })
        .collect();
    metal.push(("m1", rect(0, 0, 200, 150), "a"));
    let mut asked = Enclosures::new(layers(metal));
    COUNT.with(|c| c.set(0));
    assert_eq!(
        asked.enclosure(&rect(40, 40, 80, 80), "a", "m1", true),
        Some(40)
    );
    // The layer's shapes grouped, the net's one indexed, and the pad read.
    assert_eq!(COUNT.with(std::cell::Cell::get), n as usize + 3);
}

fn found_strips(count: usize, overlapping: usize, heads: Vec<usize>) -> Strips {
    Strips {
        count,
        overlapping,
        heads,
    }
}

fn query(nets: [&str; 2], size: (i128, i128), markers: &[(&str, bool)]) -> StripQuery {
    StripQuery {
        cell: 0,
        body: t("resistor"),
        head: t("poly"),
        nets: [t(nets[0]), t(nets[1])],
        size,
        markers: markers.iter().map(|&(m, on)| (t(m), on)).collect(),
    }
}

/// Only bodies with positive-length edge touches from outside on exactly two
/// opposite ends, each end carrying one net, count as strips; X and Y strips
/// report `(width, length)` along and across their current direction.
#[test]
fn strips_require_opposite_end_touching_and_single_net_per_end() {
    let drawn = vec![
        // 0..3: valid vertical (Y) strip: 1000 wide x 4000 long.
        (t("resistor"), rect(0, 0, 1000, 4000), String::new()),
        (t("poly"), rect(0, -500, 1000, 0), t("a")),
        (t("poly"), rect(0, 4000, 1000, 4500), t("b")),
        // 3..6: valid horizontal (X) strip: 1000 wide x 4000 long.
        (t("resistor"), rect(5000, 0, 9000, 1000), String::new()),
        (t("poly"), rect(4500, 0, 5000, 1000), t("c")),
        (t("poly"), rect(9000, 0, 9500, 1000), t("d")),
        // 6..9: corner-only touches (zero-length overlap) -> rejected.
        (t("resistor"), rect(15000, 0, 16000, 4000), String::new()),
        (t("poly"), rect(14500, -500, 15000, 0), t("e")),
        (t("poly"), rect(16000, 4000, 16500, 4500), t("f")),
        // 9..11: single-side touch -> rejected.
        (t("resistor"), rect(20000, 0, 21000, 4000), String::new()),
        (t("poly"), rect(20000, -500, 21000, 0), t("g")),
        // 11..14: adjacent-side touches (bottom + right) -> rejected.
        (t("resistor"), rect(25000, 0, 26000, 4000), String::new()),
        (t("poly"), rect(25000, -500, 26000, 0), t("h")),
        (t("poly"), rect(26000, 1000, 26500, 2000), t("i")),
        // 14..18: >2-side touches (bottom + top + left) -> rejected.
        (t("resistor"), rect(30000, 0, 31000, 4000), String::new()),
        (t("poly"), rect(30000, -500, 31000, 0), t("j")),
        (t("poly"), rect(30000, 4000, 31000, 4500), t("k")),
        (t("poly"), rect(29500, 1000, 30000, 2000), t("j")),
        // 18..22: two distinct nets on one end (m and n on bottom, n on top) ->
        // rejected even though the whole body's touching heads span {m, n}.
        (t("resistor"), rect(35000, 0, 36000, 4000), String::new()),
        (t("poly"), rect(35000, -500, 35400, 0), t("m")),
        (t("poly"), rect(35600, -500, 36000, 0), t("n")),
        (t("poly"), rect(35000, 4000, 36000, 4500), t("n")),
        // 22..25: heads strictly inside body (not from outside) -> rejected.
        (t("resistor"), rect(40000, 0, 41000, 4000), String::new()),
        (t("poly"), rect(40100, 0, 40900, 500), t("p")),
        (t("poly"), rect(40100, 3500, 40900, 4000), t("q")),
    ];
    let queries = vec![
        query(["a", "b"], (1000, 4000), &[]),
        query(["b", "a"], (1000, 4000), &[]),
        query(["a", "b"], (4000, 1000), &[]),
        query(["c", "d"], (1000, 4000), &[]),
        query(["c", "d"], (4000, 1000), &[]),
        query(["e", "f"], (1000, 4000), &[]),
        query(["g", "g"], (1000, 4000), &[]),
        query(["h", "i"], (1000, 4000), &[]),
        query(["j", "k"], (1000, 4000), &[]),
        query(["m", "n"], (1000, 4000), &[]),
        query(["p", "q"], (1000, 4000), &[]),
    ];
    let found = strips(&[drawn], &queries);
    assert_eq!(found[0], found_strips(1, 0, vec![1, 2]));
    assert_eq!(found[1], found_strips(1, 0, vec![1, 2]));
    assert_eq!(found[2], Strips::default());
    assert_eq!(found[3], found_strips(1, 0, vec![4, 5]));
    assert_eq!(found[4], Strips::default());
    for (i, result) in found[5..].iter().enumerate() {
        assert_eq!(*result, Strips::default(), "rejected case {i}");
    }
}

/// Strips on the same local nets are isolated by `(width, length)` and by
/// distinguishing `BODY`/`STRIP` markers, rejecting contradictory markers and
/// ignoring net-labeled marker shapes.
#[test]
fn strips_filter_by_size_and_distinguishing_markers() {
    let drawn = vec![
        // 0..3: 1000 x 5000 on (a, b) with hres covering body and pplus on heads only.
        (t("resistor"), rect(0, 0, 1000, 5000), String::new()),
        (t("poly"), rect(0, -500, 1000, 0), t("a")),
        (t("poly"), rect(0, 5000, 1000, 5500), t("b")),
        (t("hres"), rect(-400, -900, 1400, 5900), String::new()),
        (t("pplus"), rect(-200, -700, 1200, 0), String::new()),
        (t("pplus"), rect(-200, 5000, 1200, 5700), String::new()),
        // 6..9: 1000 x 3000 on (a, b) with hres (different size).
        (t("resistor"), rect(3000, 0, 4000, 3000), String::new()),
        (t("poly"), rect(3000, -500, 4000, 0), t("a")),
        (t("poly"), rect(3000, 3000, 4000, 3500), t("b")),
        (t("hres"), rect(2600, -900, 4400, 3900), String::new()),
        // 10..13: 1000 x 5000 on (a, b) with pplus covering body in two abutting pieces.
        (t("resistor"), rect(6000, 0, 7000, 5000), String::new()),
        (t("poly"), rect(6000, -500, 7000, 0), t("a")),
        (t("poly"), rect(6000, 5000, 7000, 5500), t("b")),
        (t("pplus"), rect(5700, -800, 7300, 2500), String::new()),
        (t("pplus"), rect(5700, 2500, 7300, 5800), String::new()),
        // 15..20: 1000 x 5000 on (c, d) with BOTH hres and pplus (contradictory).
        (t("resistor"), rect(10000, 0, 11000, 5000), String::new()),
        (t("poly"), rect(10000, -500, 11000, 0), t("c")),
        (t("poly"), rect(10000, 5000, 11000, 5500), t("d")),
        (t("hres"), rect(9600, -900, 11400, 5900), String::new()),
        (t("pplus"), rect(9700, -800, 11300, 5800), String::new()),
        // 20..24: 1000 x 5000 on (e, f) with only a net-labeled hres (must be ignored).
        (t("resistor"), rect(14000, 0, 15000, 5000), String::new()),
        (t("poly"), rect(14000, -500, 15000, 0), t("e")),
        (t("poly"), rect(14000, 5000, 15000, 5500), t("f")),
        (t("hres"), rect(13600, -900, 15400, 5900), t("e")),
    ];
    let queries = vec![
        // hres class, 1000 x 5000: takes only strip 0 (heads 1, 2).
        query(
            ["a", "b"],
            (1000, 5000),
            &[("hres", true), ("pplus", false)],
        ),
        // pplus class, 1000 x 5000: takes only strip 10 (heads 11, 12).
        query(
            ["a", "b"],
            (1000, 5000),
            &[("hres", false), ("pplus", true)],
        ),
        // hres class, 1000 x 3000: takes only strip 6 (heads 7, 8).
        query(
            ["a", "b"],
            (1000, 3000),
            &[("hres", true), ("pplus", false)],
        ),
        // contradictory strip on (c, d): matches neither hres-only nor pplus-only.
        query(
            ["c", "d"],
            (1000, 5000),
            &[("hres", true), ("pplus", false)],
        ),
        query(
            ["c", "d"],
            (1000, 5000),
            &[("hres", false), ("pplus", true)],
        ),
        // net-labeled hres on (e, f) does not count as an unlabeled marker.
        query(
            ["e", "f"],
            (1000, 5000),
            &[("hres", true), ("pplus", false)],
        ),
    ];
    let found = strips(&[drawn], &queries);
    assert_eq!(found[0], found_strips(1, 0, vec![1, 2]));
    assert_eq!(found[1], found_strips(1, 0, vec![11, 12]));
    assert_eq!(found[2], found_strips(1, 0, vec![7, 8]));
    assert_eq!(found[3], Strips::default());
    assert_eq!(found[4], Strips::default());
    assert_eq!(found[5], Strips::default());
}

/// Overlapping unlabeled body rectangles on the same layer — whether
/// identical duplicates, 5 nm sideways-shifted overlapping copies, or a
/// non-strip body fragment overlapping a valid strip — are reported via
/// `Strips::overlapping > 0`, whereas zero-area edge-abutting bodies and
/// unrelated clean strips remain `overlapping == 0`.
#[test]
fn overlapping_body_rects_are_reported() {
    let queries = [query(["a", "b"], (1000, 4000), &[])];

    // Identical duplicate body rectangle on one strip -> overlapping > 0.
    let identical_dup = vec![
        (t("resistor"), rect(0, 0, 1000, 4000), String::new()),
        (t("resistor"), rect(0, 0, 1000, 4000), String::new()),
        (t("poly"), rect(0, -500, 1000, 0), t("a")),
        (t("poly"), rect(0, 4000, 1000, 4500), t("b")),
    ];
    let found = strips(&[identical_dup], &queries);
    assert_eq!(found, vec![found_strips(2, 2, vec![2, 3])]);

    // 5 nm sideways-shifted overlapping copy -> overlapping > 0.
    let shifted_dup = vec![
        (t("resistor"), rect(0, 0, 1000, 4000), String::new()),
        (t("resistor"), rect(5, 0, 1005, 4000), String::new()),
        (t("poly"), rect(0, -500, 1000, 0), t("a")),
        (t("poly"), rect(0, 4000, 1000, 4500), t("b")),
    ];
    let found = strips(&[shifted_dup], &queries);
    assert_eq!(found, vec![found_strips(2, 2, vec![2, 3])]);

    // Two strips where only the second has a 5 nm shifted overlapping copy ->
    // overlapping == 2 (not silently hidden by the clean first strip).
    let second_shifted = vec![
        (t("resistor"), rect(0, 0, 1000, 4000), String::new()),
        (t("poly"), rect(0, -500, 1000, 0), t("a")),
        (t("poly"), rect(0, 4000, 1000, 4500), t("b")),
        (t("resistor"), rect(3000, 0, 4000, 4000), String::new()),
        (t("resistor"), rect(3005, 0, 4005, 4000), String::new()),
        (t("poly"), rect(3000, -500, 4000, 0), t("a")),
        (t("poly"), rect(3000, 4000, 4000, 4500), t("b")),
    ];
    let found = strips(&[second_shifted], &queries);
    assert_eq!(found, vec![found_strips(3, 2, vec![1, 2, 5, 6])]);

    // A valid strip overlapping a non-strip body stub on the same layer ->
    // overlapping == 1.
    let overlapping_stub = vec![
        (t("resistor"), rect(0, 0, 1000, 4000), String::new()),
        (t("resistor"), rect(200, 500, 800, 1500), String::new()),
        (t("poly"), rect(0, -500, 1000, 0), t("a")),
        (t("poly"), rect(0, 4000, 1000, 4500), t("b")),
    ];
    let found = strips(&[overlapping_stub], &queries);
    assert_eq!(found, vec![found_strips(1, 1, vec![2, 3])]);

    // Edge-abutting bodies (zero-area touch) are not overlapping, and an
    // unrelated overlapping pair elsewhere does not taint a clean query.
    let abutting_and_unrelated = vec![
        (t("resistor"), rect(0, 0, 1000, 4000), String::new()),
        (t("poly"), rect(0, -500, 1000, 0), t("a")),
        (t("poly"), rect(0, 4000, 1000, 4500), t("b")),
        (t("resistor"), rect(1000, 0, 2000, 4000), String::new()),
        (t("poly"), rect(1000, -500, 2000, 0), t("a")),
        (t("poly"), rect(1000, 4000, 2000, 4500), t("b")),
        // Unrelated overlapping pair on nets (c, d).
        (t("resistor"), rect(5000, 0, 6000, 4000), String::new()),
        (t("resistor"), rect(5005, 0, 6005, 4000), String::new()),
        (t("poly"), rect(5000, -500, 6000, 0), t("c")),
        (t("poly"), rect(5000, 4000, 6000, 4500), t("d")),
    ];
    let found = strips(
        &[abutting_and_unrelated],
        &[
            query(["a", "b"], (1000, 4000), &[]),
            query(["c", "d"], (1000, 4000), &[]),
        ],
    );
    assert_eq!(found[0], found_strips(2, 0, vec![1, 2, 4, 5]));
    assert_eq!(found[1], found_strips(2, 2, vec![8, 9]));
}

/// A thousand strips across two marker-distinguished classes:
/// - Body–body overlap sweep: `O(B log B + P_b)` where `P_b` is the number of
///   edge-touching or overlapping body–body pairs visited by `meeting::each`.
/// - Head sweep + per-body head sorting:
///   `O((B + H) log(B + H) + P_h + sum_b d_b log d_b)` where `P_h` is the
///   number of edge-touching or overlapping body–head pairs visited by
///   `meeting::each` (including zero-area edge contacts) and `d_b` is the
///   number of touching heads of body `b` (`sum_b d_b log d_b <= P_h log H`).
/// - Per queried distinguishing marker layer:
///   `O(S + (B + M) log(B + M) + P_m + P_m^+ log P_m^+)` where `S` is the
///   cell's total shape count scanned once to collect unlabeled shapes on
///   that marker layer, `P_m <= B * M` is the number of edge-touching or
///   overlapping body–marker pairs visited by `meeting::each` (including
///   zero-area edge contacts before positive-area overlap filtering), and
///   `P_m^+ <= P_m` is the number of positive-area overlapping body–marker
///   pairs passed to the `O(K log K)` segment-tree coverage sweep
///   (`rect_covered_by`).
///
/// On this sparse layout (`S = 4B`, `P_b = B`, `P_h = 2B`, `d_b = 2`,
/// `P_m = P_m^+ = B/2` per marker layer), total work stays
/// `O((S + B + H + M) log(B + H + M))`.
#[test]
fn each_strip_reads_its_own_markers() {
    let n: i64 = 1000;
    let mut drawn = Vec::new();
    let mut queries = Vec::new();
    for i in 0..n {
        let x = i * 3000;
        let is_hres = i % 2 == 0;
        let base = drawn.len();
        drawn.push((t("resistor"), rect(x, 0, x + 1000, 4000), String::new()));
        drawn.push((t("poly"), rect(x, -500, x + 1000, 0), t(&format!("a{i}"))));
        drawn.push((
            t("poly"),
            rect(x, 4000, x + 1000, 4500),
            t(&format!("b{i}")),
        ));
        let marker = if is_hres { "hres" } else { "pplus" };
        drawn.push((
            t(marker),
            rect(x - 300, -700, x + 1300, 4700),
            String::new(),
        ));
        queries.push(StripQuery {
            cell: 0,
            body: t("resistor"),
            head: t("poly"),
            nets: [t(&format!("a{i}")), t(&format!("b{i}"))],
            size: (1000, 4000),
            markers: vec![(t("hres"), is_hres), (t("pplus"), !is_hres)],
        });
        assert_eq!(base, 4 * i as usize);
    }
    COUNT.with(|c| c.set(0));
    LOOKED.with(|c| c.set(0));
    let found = strips(&[drawn], &queries);
    let read = COUNT.with(std::cell::Cell::get);
    assert!(
        found.iter().enumerate().all(|(i, s)| {
            s.count == 1 && s.overlapping == 0 && s.heads == [4 * i + 1, 4 * i + 2]
        })
    );
    assert_eq!(LOOKED.with(std::cell::Cell::get), n as usize);
    assert!(read >= 3 * n as usize, "read {read}");
    assert!(read <= 180 * n as usize, "read {read}");
}

/// One strip covered by `K = 1000` disjoint horizontal marker slats or
/// `K = 1000` disjoint vertical marker slats fed in adversarial even-then-odd
/// order (`0, 2, ..., 998, 1, 3, ..., 999`):
/// - With the old `geometry::covered` rectangle-subtraction loop, even-then-odd
///   order fragments the uncovered remainder into 500 disjoint pieces before
///   the odd slats fill them back in, costing `1 + 499 * 500 / 2 + 500 * 501 / 2
///   = 250_001` overlap comparisons.
/// - With the `O(K log K)` X-sweep and Y-segment-tree coverage check
///   (`rect_covered_by`), per-marker-layer work is
///   `O(S + (B + M) log(B + M) + P_m + P_m^+ log P_m^+)` (here `B = 1`,
///   `M = P_m = P_m^+ = K = 1000`), keeping `COUNT` strictly well below
///   `250_001` regardless of slat order.
/// - Shrinking or removing a single slat by 1 nm leaves a gap and fails the
///   match.
#[test]
fn fragmented_marker_slats_cover_body_in_n_log_n_work() {
    let k: usize = 1000;
    let span: i64 = (k as i64) * 10;
    let order: Vec<i64> = (0..k as i64)
        .step_by(2)
        .chain((1..k as i64).step_by(2))
        .collect();
    let mid_pos = order
        .iter()
        .position(|&i| i == (k / 2) as i64)
        .expect("middle slat");
    assert_eq!(order[0], 0);
    assert_eq!(order[k - 1], (k - 1) as i64);

    // 1000 disjoint horizontal slats in adversarial even-then-odd order
    // covering a vertical strip (1000 x 10000). Aligning the slats' left edge
    // `x0` with the body's left edge (`0`) ties them in `meeting::each`'s
    // `(x, end, set, k)` event sort: the body (`set = 0`) activates first and
    // the slats (`set = 1`) then fire in input index `k` order, preserving the
    // adversarial even-then-odd order through `strips` (instead of activating
    // early and being visited in `y0` order) so `rect_covered_by` (`COUNT <=
    // 50_000`) is separated from `geometry::covered` (`COUNT ~ 268_063`).
    let mut horiz = vec![
        (t("resistor"), rect(0, 0, 1000, span), String::new()),
        (t("poly"), rect(0, -500, 1000, 0), t("a")),
        (t("poly"), rect(0, span, 1000, span + 500), t("b")),
    ];
    let horiz_slats: Vec<Rect> = order
        .iter()
        .map(|&i| rect(0, i * 10, 1100, (i + 1) * 10))
        .collect();
    for &slat in &horiz_slats {
        horiz.push((t("hres"), slat, String::new()));
    }
    COUNT.with(|c| c.set(0));
    assert!(rect_covered_by(&rect(0, 0, 1000, span), &horiz_slats));
    let cover_read = COUNT.with(std::cell::Cell::get);
    assert!(cover_read >= k, "horizontal cover read {cover_read}");
    assert!(cover_read <= 25_000, "horizontal cover read {cover_read}");

    let queries = [query(
        ["a", "b"],
        (1000, i128::from(span)),
        &[("hres", true)],
    )];
    COUNT.with(|c| c.set(0));
    let found = strips(&[horiz.clone()], &queries);
    let read = COUNT.with(std::cell::Cell::get);
    assert_eq!(found, vec![found_strips(1, 0, vec![1, 2])]);
    assert!(read >= k, "horizontal read {read}");
    assert!(read <= 50_000, "horizontal read {read}");

    // Shrinking one horizontal slat by 1 nm opens a gap -> no match.
    let mut horiz_shrunk = horiz.clone();
    horiz_shrunk[3 + mid_pos].1.y1 -= 1;
    assert_eq!(strips(&[horiz_shrunk], &queries), vec![Strips::default()]);

    // Removing one horizontal slat -> no match.
    let mut horiz_removed = horiz;
    horiz_removed.remove(3 + mid_pos);
    assert_eq!(strips(&[horiz_removed], &queries), vec![Strips::default()]);

    // 1000 disjoint vertical slats in adversarial even-then-odd order
    // covering a horizontal strip (1000 x 10000).
    let mut vert = vec![
        (t("resistor"), rect(0, 0, span, 1000), String::new()),
        (t("poly"), rect(-500, 0, 0, 1000), t("a")),
        (t("poly"), rect(span, 0, span + 500, 1000), t("b")),
    ];
    let vert_slats: Vec<Rect> = order
        .iter()
        .map(|&i| rect(i * 10, -100, (i + 1) * 10, 1100))
        .collect();
    for &slat in &vert_slats {
        vert.push((t("hres"), slat, String::new()));
    }
    COUNT.with(|c| c.set(0));
    assert!(rect_covered_by(&rect(0, 0, span, 1000), &vert_slats));
    let cover_read = COUNT.with(std::cell::Cell::get);
    assert!(cover_read >= k, "vertical cover read {cover_read}");
    assert!(cover_read <= 25_000, "vertical cover read {cover_read}");
    COUNT.with(|c| c.set(0));
    let found = strips(&[vert.clone()], &queries);
    let read = COUNT.with(std::cell::Cell::get);
    assert_eq!(found, vec![found_strips(1, 0, vec![1, 2])]);
    assert!(read >= k, "vertical read {read}");
    assert!(read <= 50_000, "vertical read {read}");

    // Shrinking a middle, first, or last vertical slat by 1 nm -> no match.
    let mut vert_mid = vert.clone();
    vert_mid[3 + mid_pos].1.x1 -= 1;
    assert_eq!(strips(&[vert_mid], &queries), vec![Strips::default()]);

    let mut vert_start = vert.clone();
    vert_start[3].1.x0 += 1;
    assert_eq!(strips(&[vert_start], &queries), vec![Strips::default()]);

    let mut vert_end = vert;
    vert_end[3 + k - 1].1.x1 -= 1;
    assert_eq!(strips(&[vert_end], &queries), vec![Strips::default()]);
}

/// `rect_covered_by` handles 2D tiled grids, interior holes, non-overlapping
/// tiles, fast-path enclosing shapes, and full 64-bit coordinate spans without
/// overflow.
#[test]
fn rect_covered_by_handles_grid_tiles_and_wide_64bit_coordinates() {
    let body = rect(0, 0, 1000, 1000);
    assert!(!rect_covered_by(&body, &[]));
    assert!(!rect_covered_by(&body, &[rect(2000, 0, 3000, 1000)]));
    assert!(rect_covered_by(&body, &[rect(-50, -50, 1050, 1050)]));

    // 2x2 grid covering `body`.
    let grid = [
        rect(0, 0, 500, 500),
        rect(500, 0, 1000, 500),
        rect(0, 500, 500, 1000),
        rect(500, 500, 1000, 1000),
    ];
    assert!(rect_covered_by(&body, &grid));

    // A 1 nm gap in one tile fails coverage.
    let mut gapped = grid;
    gapped[3].y0 += 1;
    assert!(!rect_covered_by(&body, &gapped));

    // 4 rects framing a 1x1 nm interior hole fail coverage.
    let hole = [
        rect(0, 0, 499, 1000),
        rect(500, 0, 1000, 1000),
        rect(499, 0, 500, 499),
        rect(499, 500, 500, 1000),
    ];
    assert!(!rect_covered_by(&body, &hole));

    // Full 64-bit span covered by 2x2 tiles around the origin.
    let wide = rect(i64::MIN, i64::MIN, i64::MAX, i64::MAX);
    let wide_grid = [
        rect(i64::MIN, i64::MIN, 0, 0),
        rect(0, i64::MIN, i64::MAX, 0),
        rect(i64::MIN, 0, 0, i64::MAX),
        rect(0, 0, i64::MAX, i64::MAX),
    ];
    assert!(rect_covered_by(&wide, &wide_grid));
    let mut wide_gap = wide_grid;
    wide_gap[3].x0 = 1;
    assert!(!rect_covered_by(&wide, &wide_gap));
}

/// gf180mcuD's cut stack for `matched_cuts::cuts`: contact from diff/poly to m1,
/// via1 from m1 to m2.
fn gf_cut_layers() -> Vec<CutLayer> {
    [
        ("contact", vec!["diff", "poly"], "m1"),
        ("via1", vec!["m1"], "m2"),
    ]
    .into_iter()
    .map(|(name, below, above)| CutLayer {
        name: t(name),
        below: below.into_iter().map(t).collect(),
        above: t(above),
    })
    .collect()
}

/// Case A steps (`220 ~ 700 nm` ordinary and `220 ~ 830 nm` butted) where the
/// matched `220 nm` device's `narrow` diffusion misses the centered cut on its
/// unmatched wider neighbor: `cuts(...)` reaches that shared cut through
/// same-net `"diff"` connectivity, assigns it to owner 0, and `enclosure(...)`
/// detects deliberate under-enclosure on that shared cut.
#[test]
fn case_a_narrow_matched_finger_owns_shared_wide_cut_and_detects_under_enclosure() {
    for (wide_h, step_len, wide_reach, cut_y0, cut_y1) in
        [(700, 595, 485, 240, 460), (830, 630, 520, 305, 525)]
    {
        // 220 nm matched device channel at x = 470..750, outer flared pad at x = 0..360.
        let ch_narrow = rect(470, 0, 750, 220);
        let step_x = 750 + step_len - wide_reach;
        let ch_wide_x0 = 750 + step_len;
        let outer_cut = rect(70, 70, 290, 290);
        // Centered cut on `wide` misses `narrow` (y = 0..220 < cut_y0).
        let shared_cut_x0 = ch_wide_x0 - 225 - 220;
        let shared_cut = rect(shared_cut_x0, cut_y0, shared_cut_x0 + 220, cut_y1);
        let shared_m1_good = rect(
            shared_cut.x0 - 120,
            shared_cut.y0 - 120,
            shared_cut.x1 + 120,
            shared_cut.y1 + 120,
        );
        // Deliberately under-enclosed m1 on the shared cut (only 20 nm on right).
        let shared_m1_short = rect(
            shared_cut.x0 - 120,
            shared_cut.y0 - 120,
            shared_cut.x1 + 20,
            shared_cut.y1 + 120,
        );

        let build_layers = |shared_m1: Rect| {
            layers(vec![
                // Outer flared end (base + pad) and its contact + m1.
                ("diff", rect(0, 0, 470, 220), "s"),
                ("diff", rect(0, 0, 360, 360), "s"),
                ("contact", outer_cut, "s"),
                ("m1", rect(10, 10, 350, 350), "s"),
                // Narrow matched channel.
                ("diff", ch_narrow, ""),
                // Case A `[narrow, wide]` on shared net "x".
                ("diff", rect(750, 0, step_x, 220), "x"),
                ("diff", rect(step_x, 0, ch_wide_x0, wide_h), "x"),
                ("contact", shared_cut, "x"),
                ("m1", shared_m1, "x"),
                // Unmatched wide channel + its drain cut (must NOT be owned).
                ("diff", rect(ch_wide_x0, 0, ch_wide_x0 + 280, wide_h), ""),
                (
                    "diff",
                    rect(ch_wide_x0 + 280, 0, ch_wide_x0 + 720, wide_h),
                    "d",
                ),
                (
                    "contact",
                    rect(ch_wide_x0 + 390, cut_y0, ch_wide_x0 + 610, cut_y1),
                    "d",
                ),
            ])
        };

        let good_shapes = build_layers(shared_m1_good);
        let found = cuts(
            &[ch_narrow],
            &[],
            &[0],
            &good_shapes,
            &gf_cut_layers(),
            &[],
            "m1",
        );
        let rects: Vec<(Rect, &str, &[usize])> = found
            .iter()
            .map(|c| (c.rect, c.net.as_str(), c.owners.as_slice()))
            .collect();
        assert_eq!(
            rects,
            vec![(outer_cut, "s", &[0][..]), (shared_cut, "x", &[0][..]),],
            "wide_h={wide_h}"
        );
        let mut enc_good = Enclosures::new(good_shapes);
        assert_eq!(
            enc_good.enclosure(&shared_cut, "x", "m1", true),
            Some(120),
            "wide_h={wide_h}"
        );

        let mut enc_bad = Enclosures::new(build_layers(shared_m1_short));
        assert_eq!(
            enc_bad.enclosure(&shared_cut, "x", "m1", true),
            Some(20),
            "wide_h={wide_h}: under-enclosure detected on shared Case A cut"
        );
    }
}

/// Straight `420 ~ 1500 nm` preservation regression: when `narrow` (`420 nm`)
/// already directly overlaps a bottom cut on `"x"`, same-net expansion does
/// NOT fire—both when only `420 nm` is matched (owns bottom cut only) and when
/// both are matched with `420 nm` sorting first (`420 nm` owns bottom cut
/// only; `1500 nm` owns the upper cuts and shares the bottom cut).
#[test]
fn straight_420_1500_step_preserves_direct_cut_ownership_without_expansion() {
    let ch_narrow = rect(440, 0, 720, 420);
    let ch_wide = rect(1315, 0, 1595, 1500);
    // `narrow` covers y = 0..420 and overlaps the bottom cut at x = 830..1050,
    // y = 100..320 (as in a straight stepped column); upper cuts sit at
    // y = 570..790 and 1040..1260 inside `wide` (x = 830..1315, y = 0..1500).
    let bot_cut = rect(830, 100, 1050, 320);
    let mid_cut = rect(830, 570, 1050, 790);
    let top_cut = rect(830, 1040, 1050, 1260);
    let shapes = layers(vec![
        ("diff", ch_narrow, ""),
        ("diff", rect(720, 0, 900, 420), "x"),
        ("diff", rect(830, 0, 1315, 1500), "x"),
        ("contact", bot_cut, "x"),
        ("contact", mid_cut, "x"),
        ("contact", top_cut, "x"),
        ("diff", ch_wide, ""),
    ]);

    // 1. Only 420 nm matched: owns ONLY `bot_cut`, never `mid_cut`/`top_cut`.
    let narrow_only = cuts(
        &[ch_narrow],
        &[],
        &[0],
        &shapes,
        &gf_cut_layers(),
        &[],
        "m1",
    );
    assert_eq!(narrow_only.len(), 1);
    assert_eq!(narrow_only[0].rect, bot_cut);
    assert_eq!(narrow_only[0].owners, vec![0]);

    // 2. Both matched with 420 nm (owner 0) sorting first before 1500 nm (owner 1).
    let both = cuts(
        &[ch_narrow, ch_wide],
        &[],
        &[0, 1],
        &shapes,
        &gf_cut_layers(),
        &[],
        "m1",
    );
    let summary: Vec<(Rect, Vec<usize>)> = both.into_iter().map(|c| (c.rect, c.owners)).collect();
    assert_eq!(
        summary,
        vec![
            (bot_cut, vec![0, 1]),
            (mid_cut, vec![1]),
            (top_cut, vec![1]),
        ]
    );
}

/// Bare uncontacted diffusion returns zero cuts, same-net expansion does not
/// cross channels (`net == ""`), and does not pull in `"tap"` shapes on the
/// same net.
#[test]
fn diff_fallback_ignores_bare_joins_channels_and_taps() {
    let ch = rect(500, 0, 780, 220);
    let shapes = layers(vec![
        // Left: bare diffusion abutting a tap on "vss" with a tap contact ->
        // fallback must NOT follow `"tap"`!
        ("tap", rect(-400, 0, 0, 420), "vss"),
        ("contact", rect(-300, 100, -80, 320), "vss"),
        ("diff", rect(0, 0, 500, 220), "vss"),
        // Channel.
        ("diff", ch, ""),
        // Right: bare uncontacted diff on "n", followed by another channel
        // (net = "") and another diff on "n" with a cut -> must NOT cross
        // the channel to claim the far cut!
        ("diff", rect(780, 0, 1060, 220), "n"),
        ("diff", rect(1060, 0, 1340, 220), ""),
        ("diff", rect(1340, 0, 1800, 360), "n"),
        ("contact", rect(1450, 70, 1670, 290), "n"),
    ]);
    let found = cuts(&[ch], &[], &[0], &shapes, &gf_cut_layers(), &[], "m1");
    assert!(
        found.is_empty(),
        "must not claim tap cuts or cuts across another channel: {found:?}"
    );
}
