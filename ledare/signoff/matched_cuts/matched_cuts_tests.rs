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

fn strip_layers(markers: &[&str]) -> StripLayers {
    StripLayers {
        cell: 0,
        body: t("resistor"),
        head: t("poly"),
        markers: markers.iter().map(|&m| t(m)).collect(),
    }
}

/// `drawn_strips` lists every strip of a cell's layers that `strips` would
/// find, of any nets and size, in the order of their bodies: its ends' nets
/// in the order of its sides, left or bottom first, its size across and
/// along, its heads, whether it overlaps another body, even one that is no
/// strip, and the asked markers that cover its body together; and no body
/// whose heads aren't on two opposite ends, one net each.
#[test]
fn drawn_strips_lists_each_strip_with_what_it_is() {
    let drawn = vec![
        // 0..3: a horizontal (X) strip, 1000 wide x 4000 long, from d to c.
        (t("resistor"), rect(5000, 0, 9000, 1000), String::new()),
        (t("poly"), rect(9000, 0, 9500, 1000), t("c")),
        (t("poly"), rect(4500, 0, 5000, 1000), t("d")),
        // 3..6: a vertical (Y) strip, 1000 x 4000, from a to b, hres covering
        // it in two abutting pieces.
        (t("resistor"), rect(0, 0, 1000, 4000), String::new()),
        (t("poly"), rect(0, -500, 1000, 0), t("a")),
        (t("poly"), rect(0, 4000, 1000, 4500), t("b")),
        (t("hres"), rect(-400, -900, 1400, 2000), String::new()),
        (t("hres"), rect(-400, 2000, 1400, 4900), String::new()),
        // 8..10: a body with a head on one end alone, no strip.
        (t("resistor"), rect(20000, 0, 21000, 4000), String::new()),
        (t("poly"), rect(20000, -500, 21000, 0), t("g")),
        // 10..14: a strip from a to b that a stub of no heads overlaps, and
        // pplus over half of it.
        (t("resistor"), rect(30000, 0, 31000, 4000), String::new()),
        (t("poly"), rect(30000, -500, 31000, 0), t("a")),
        (t("poly"), rect(30000, 4000, 31000, 4500), t("b")),
        (t("resistor"), rect(30500, 1000, 31500, 2000), String::new()),
        (t("pplus"), rect(29600, -900, 31400, 2000), String::new()),
    ];
    let found = drawn_strips(&[drawn], &[strip_layers(&["hres", "pplus"])]);
    let strip =
        |body, nets: [&str; 2], size, overlapping, heads: Vec<usize>, markers: &[&str]| Strip {
            body,
            nets: nets.map(t),
            size,
            overlapping,
            heads,
            markers: markers.iter().map(|&m| t(m)).collect(),
        };
    assert_eq!(
        found,
        [vec![
            strip(
                rect(5000, 0, 9000, 1000),
                ["d", "c"],
                (1000, 4000),
                false,
                vec![1, 2],
                &[]
            ),
            strip(
                rect(0, 0, 1000, 4000),
                ["a", "b"],
                (1000, 4000),
                false,
                vec![4, 5],
                &["hres"]
            ),
            strip(
                rect(30000, 0, 31000, 4000),
                ["a", "b"],
                (1000, 4000),
                true,
                vec![11, 12],
                &[]
            ),
        ]]
    );
}

/// A thousand strips in one cell, each of its own resistor: the cell's
/// strips are found once, where holding each resistor's record to every
/// body would cost millions.
#[test]
fn each_drawn_strip_is_found_once() {
    let n: i64 = 1000;
    let mut drawn = Vec::new();
    for i in 0..n {
        let x = i * 3000;
        drawn.push((t("rpoly"), rect(x, 0, x + 1000, 4000), String::new()));
        drawn.push((t("poly"), rect(x, -500, x + 1000, 0), t("a")));
        drawn.push((t("poly"), rect(x, 4000, x + 1000, 4500), t("b")));
    }
    let layers = StripLayers {
        cell: 0,
        body: t("rpoly"),
        head: t("poly"),
        markers: Vec::new(),
    };
    COUNT.with(|c| c.set(0));
    let found = drawn_strips(&[drawn], &[layers]);
    let read = COUNT.with(std::cell::Cell::get);
    let bodies: Vec<Rect> = found[0].iter().map(|s| s.body).collect();
    let expected: Vec<Rect> = (0..n)
        .map(|i| rect(i * 3000, 0, i * 3000 + 1000, 4000))
        .collect();
    assert_eq!(bodies, expected);
    assert!(
        found[0]
            .iter()
            .enumerate()
            .all(|(i, s)| s.heads == [3 * i + 1, 3 * i + 2] && !s.overlapping)
    );
    assert!(read >= 2 * n as usize, "read {read}");
    assert!(read <= 60 * n as usize, "read {read}");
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

fn gf180_tech() -> tech::Tech {
    use buffa::Message;

    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("GF180MCUD").expect("GF180MCUD rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("descriptor bytes");
    let pdk = pdk_rust_proto::ledare::Pdk::decode_from_slice(&bytes).expect("descriptor decodes");
    tech::Tech::new(pdk).expect("gf180mcuD tech")
}

fn gf_step_row(narrow_w: i64, wide_w: i64, butted: bool, wide_matched: bool) -> devices::mos::Row {
    let tech = gf180_tech();
    let (s_l, d_r) = if butted { ("vss", "vss") } else { ("s", "d") };
    let mk = |device: &str, s: &str, d: &str, width: i64, matched: bool| devices::mos::Group {
        device: device.into(),
        d: d.into(),
        g: "g".into(),
        s: s.into(),
        b: "vss".into(),
        cell: "nfet_03v3".into(),
        device_class: "core".into(),
        polarity: devices::mos::NMOS,
        width,
        length: 280,
        fingers: 1,
        flipped: false,
        dummy: false,
        matched,
    };
    let groups = [
        mk("ML", s_l, "x", narrow_w, true),
        mk("MR", "x", d_r, wide_w, wide_matched),
    ];
    devices::mos::mos_row(
        &tech,
        tech::LeastRows::default(),
        &groups,
        &devices::mos::RowOptions {
            marks: vec![devices::mos::SHARE.into()],
            butted,
            widths: vec![narrow_w, wide_w],
            ..devices::mos::RowOptions::default()
        },
    )
    .expect("mos_row")
}

fn layers_from_row(row: &devices::mos::Row) -> Layers {
    let mut found = Layers::default();
    for s in &row.shapes {
        found
            .by_layer
            .entry(s.layer.clone())
            .or_default()
            .push((s.rect, s.net.clone()));
    }
    found
}

/// Emitted `mos_row` Case A steps (`220 ~ 700 nm` ordinary and `220 ~ 830 nm`
/// butted, 1 x `280 nm` finger per group, shared gate net `"g"`, matched
/// `220 nm` device with unmatched wide neighbor): `cuts(...)` reaches the
/// shared cut on `wide` through same-net `"diff"` connectivity, assigns it to
/// owner 0 alongside the flared outer contact, and `enclosure(...)` reports
/// `120 nm` on the emitted M1 pad and detects deliberate under-enclosure when
/// that pad is shrunk.
#[test]
fn case_a_narrow_matched_finger_owns_shared_wide_cut_and_detects_under_enclosure() {
    for (wide_w, butted, outer_net, expected_cut_y) in [
        (700, false, "s", (240, 460)),
        (830, true, "vss", (305, 525)),
    ] {
        let row = gf_step_row(220, wide_w, butted, false);
        let ch_narrow = row
            .shapes
            .iter()
            .find(|s| s.layer == "diff" && s.net.is_empty() && s.rect.height() == 220)
            .expect("220 nm channel")
            .rect;
        let shared_cut = row
            .shapes
            .iter()
            .find(|s| s.layer == "contact" && s.net == "x")
            .expect("shared Case A cut")
            .rect;
        assert_eq!((shared_cut.y0, shared_cut.y1), expected_cut_y);
        assert!(220 < shared_cut.y0);

        let emitted = layers_from_row(&row);
        let found = cuts(
            &[ch_narrow],
            &[],
            &[0],
            &emitted,
            &gf_cut_layers(),
            &[],
            "m1",
        );
        let shared_found: Vec<&Cut> = found.iter().filter(|c| c.net == "x").collect();
        assert_eq!(shared_found.len(), 1, "wide_w={wide_w}: {shared_found:?}");
        assert_eq!(shared_found[0].rect, shared_cut);
        assert_eq!(shared_found[0].owners, vec![0]);
        assert!(
            found
                .iter()
                .any(|c| c.net == outer_net && c.owners == [0] && c.rect.x1 < ch_narrow.x0),
            "wide_w={wide_w}: expected flared outer contact owned by 0"
        );
        if !butted {
            assert!(
                !found.iter().any(|c| c.net == "d"),
                "unmatched wide neighbor drain must not be owned"
            );
        }

        let mut enc_good = Enclosures::new(emitted.clone());
        assert_eq!(
            enc_good.enclosure(&shared_cut, "x", "m1", true),
            Some(120),
            "wide_w={wide_w}: emitted matched M1 enclosure"
        );

        let mut under = emitted;
        for (r, net) in under.by_layer.get_mut("m1").unwrap() {
            if net == "x" && r.contains(&shared_cut) {
                r.x1 = shared_cut.x1 + 20;
            }
        }
        let mut enc_bad = Enclosures::new(under);
        assert_eq!(
            enc_bad.enclosure(&shared_cut, "x", "m1", true),
            Some(20),
            "wide_w={wide_w}: under-enclosure detected on emitted Case A cut"
        );
    }
}

/// Emitted `mos_row` straight `420 ~ 1500 nm` preservation regression: when
/// `narrow` (`420 nm`) directly overlaps the bottom cut on `"x"`, same-net
/// expansion does NOT fire—both when only `420 nm` is matched (owns bottom
/// cut only) and when both are matched with `420 nm` sorting first (`420 nm`
/// owns bottom cut only; `1500 nm` owns the upper two cuts and shares the
/// bottom cut).
#[test]
fn straight_420_1500_step_preserves_direct_cut_ownership_without_expansion() {
    let row = gf_step_row(420, 1500, false, true);
    let ch_narrow = row
        .shapes
        .iter()
        .find(|s| s.layer == "diff" && s.net.is_empty() && s.rect.height() == 420)
        .expect("420 nm channel")
        .rect;
    let ch_wide = row
        .shapes
        .iter()
        .find(|s| s.layer == "diff" && s.net.is_empty() && s.rect.height() == 1500)
        .expect("1500 nm channel")
        .rect;
    let mut x_cuts: Vec<Rect> = row
        .shapes
        .iter()
        .filter(|s| s.layer == "contact" && s.net == "x")
        .map(|s| s.rect)
        .collect();
    x_cuts.sort_by_key(|r| r.y0);
    assert_eq!(
        x_cuts.len(),
        3,
        "1500 nm wide side holds 3 cuts: {x_cuts:?}"
    );
    let [bot_cut, mid_cut, top_cut] = [x_cuts[0], x_cuts[1], x_cuts[2]];
    let shapes = layers_from_row(&row);

    // 1. Only 420 nm matched: owns ONLY `bot_cut` on `"x"`, never `mid_cut`/`top_cut`.
    let narrow_only: Vec<(Rect, Vec<usize>)> = cuts(
        &[ch_narrow],
        &[],
        &[0],
        &shapes,
        &gf_cut_layers(),
        &[],
        "m1",
    )
    .into_iter()
    .filter(|c| c.net == "x")
    .map(|c| (c.rect, c.owners))
    .collect();
    assert_eq!(narrow_only, vec![(bot_cut, vec![0])]);

    // 2. Both matched with 420 nm (owner 0) sorting first before 1500 nm (owner 1).
    let both: Vec<(Rect, Vec<usize>)> = cuts(
        &[ch_narrow, ch_wide],
        &[],
        &[0, 1],
        &shapes,
        &gf_cut_layers(),
        &[],
        "m1",
    )
    .into_iter()
    .filter(|c| c.net == "x")
    .map(|c| (c.rect, c.owners))
    .collect();
    assert_eq!(
        both,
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

/// Precomputed `(net, holder)` diffusion components separate a child chain from
/// a parent pad at the end (and from a detached child pad across a parent
/// bridge) without repeated per-origin piece scans.
#[test]
fn diff_fallback_holder_components_separate_mixed_chain() {
    let n = 100i64;
    let mut raw: Vec<(&str, Rect, &str)> = Vec::new();
    let mut diff_holders: Vec<Option<usize>> = Vec::new();
    let mut channels: Vec<Rect> = Vec::new();
    let mut devices: Vec<usize> = Vec::new();
    let mut channel_holders: Vec<Option<usize>> = Vec::new();
    // Chain of `n` touching child-0 diff segments (y = 0..200) with a channel
    // touching each segment from below (y = -200..0).
    for i in 0..n {
        let x0 = i * 300;
        let x1 = x0 + 300;
        raw.push(("diff", rect(x0, 0, x1, 200), "n"));
        diff_holders.push(Some(0));
        let ch = rect(x0 + 50, -200, x0 + 250, 0);
        raw.push(("diff", ch, ""));
        diff_holders.push(Some(0));
        channels.push(ch);
        devices.push(i as usize);
        channel_holders.push(Some(0));
    }
    // Contact on child segment `n - 1` (reachable purely inside child 0).
    let child_cut = rect((n - 1) * 300 + 40, 20, (n - 1) * 300 + 260, 180);
    raw.push(("contact", child_cut, "n"));
    // Parent bridge at `x = n*300 .. (n+1)*300` followed by a detached child-0
    // pad at `(n+1)*300 .. (n+2)*300` carrying `bridged_cut`.
    raw.push(("diff", rect(n * 300, 0, (n + 1) * 300, 200), "n"));
    diff_holders.push(None);
    raw.push(("diff", rect((n + 1) * 300, 0, (n + 2) * 300, 200), "n"));
    diff_holders.push(Some(0));
    let bridged_cut = rect((n + 1) * 300 + 40, 20, (n + 1) * 300 + 260, 180);
    raw.push(("contact", bridged_cut, "n"));

    let shapes = layers(raw);
    let mut layer_holders: HashMap<String, Vec<Option<usize>>> = HashMap::new();
    layer_holders.insert("diff".to_string(), diff_holders);
    let found = cuts_with_holders(
        &channels,
        &[],
        &devices,
        &shapes,
        Some(&channel_holders),
        Some(&layer_holders),
        &gf_cut_layers(),
        &[],
        "m1",
    );
    let on_child = found
        .iter()
        .find(|c| c.rect == child_cut)
        .expect("child_cut found");
    let on_bridged = found
        .iter()
        .find(|c| c.rect == bridged_cut)
        .expect("bridged_cut found");
    assert!(!on_child.external_fallback);
    assert!(on_bridged.external_fallback);
}
