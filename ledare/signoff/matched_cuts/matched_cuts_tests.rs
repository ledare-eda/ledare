//! The matched cuts' climb, strips and enclosures on shapes made up for
//! them, and the work that many fingers, resistors and cuts cost.
//! matched_cuts_fixtures_test holds the rest, on cells that the rows and the
//! resistors draw.

use super::*;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

fn t(name: &str) -> Text {
    name.as_bytes().to_vec()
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
        b"m1",
    );
    let names: Vec<(&[u8], Rect)> = found.iter().map(|c| (c.layer.as_slice(), c.rect)).collect();
    assert_eq!(
        names,
        [
            (&b"licon"[..], rect(400, 400, 600, 600)),
            (b"mcon", rect(400, 400, 600, 600)),
            (b"via", rect(4000, 400, 4200, 600)),
        ]
    );
    assert!(found.iter().all(|c| c.owners == [0] && c.net == b"s"));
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
        drawn.push((t("rpoly"), rect(x, 0, x + 1000, 4000), Text::new()));
        drawn.push((t("poly"), rect(x, -500, x + 1000, 0), t(&format!("a{i}"))));
        drawn.push((
            t("poly"),
            rect(x, 4000, x + 1000, 4500),
            t(&format!("b{i}")),
        ));
        queries.push((
            0,
            t("rpoly"),
            t("poly"),
            vec![t(&format!("a{i}")), t(&format!("b{i}"))],
        ));
    }
    COUNT.with(|c| c.set(0));
    LOOKED.with(|c| c.set(0));
    let found = strips(&[drawn], &queries);
    let read = COUNT.with(std::cell::Cell::get);
    assert!(
        found
            .iter()
            .enumerate()
            .all(|(i, (strips, heads))| { *strips == 1 && *heads == [3 * i + 1, 3 * i + 2] })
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
            .map(|(cut, net)| asked.enclosure(cut, net, b"m1", touching).unwrap())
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
        let found = asked.enclosure(
            &rect(x, 0, x + 200, 200),
            nets[i as usize].as_bytes(),
            b"m1",
            true,
        );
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
        b"m1",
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
        asked.enclosure(&rect(40, 40, 80, 80), b"a", b"m1", true),
        Some(40)
    );
    // The layer's shapes grouped, the net's one indexed, and the pad read.
    assert_eq!(COUNT.with(std::cell::Cell::get), n as usize + 3);
}
