//! connectivity.py's checks on sky130A's rules, each answer the words that
//! the Python gave on the same shapes before its port, with its index's
//! candidates sorted, the order that the crate states; connectivity_test.py
//! tests them through `Layout.finish` on drawn cells.

use buffa::Message;
use pdk_rust_proto::ledare::Pdk;

use super::*;

fn sky130() -> Tech {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("SKY130A").expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let pdk = Pdk::decode_from_slice(&std::fs::read(file).expect("the descriptor's bytes"))
        .expect("the descriptor decodes");
    Tech::new(pdk).expect("it has layout rules")
}

fn s<'a>(layer: &'a str, x0: i64, y0: i64, x1: i64, y1: i64, net: &'a str) -> Shape<'a> {
    Shape {
        layer,
        rect: Rect::new(x0, y0, x1, y1),
        net,
    }
}

fn words(found: Vec<Problem>) -> Vec<(&'static str, String)> {
    found.into_iter().map(|p| (p.kind, p.message)).collect()
}

fn expected(answers: &[(&'static str, &str)]) -> Vec<(&'static str, String)> {
    answers.iter().map(|&(k, m)| (k, m.to_owned())).collect()
}

/// A short, an open, a cut joining one conductor and one joining none, a
/// shape without a net, a channel, and a short's pair met again.
fn shorted() -> Vec<Shape<'static>> {
    vec![
        s("m1", 0, 0, 100, 100, "a"),
        s("m1", 100, 0, 200, 100, "b"),
        s("m1", 5000, 0, 5100, 100, "a"),
        s("diff", 0, 0, 50, 50, ""),
        s("m2", 9000, 9000, 9100, 9100, ""),
        s("via1", 0, 0, 50, 50, "a"),
        s("via1", 20000, 0, 20150, 150, "c"),
        s("m1", 200, 0, 300, 100, "a"),
    ]
}

#[test]
fn shorts_opens_and_stray_shapes_in_the_pythons_words() {
    let tech = sky130();
    assert_eq!(
        words(check(&shorted(), &tech, &[]).unwrap()),
        expected(&[
            ("shape", "m2 (9, 9)-(9.1, 9.1) um has no net"),
            (
                "shape",
                "via1 (0, 0)-(0.05, 0.05) um (a) joins m1, not two conductors"
            ),
            (
                "shape",
                "via1 (20, 0)-(20.15, 0.15) um (c) joins nothing, not two conductors"
            ),
            (
                "short",
                "a and b are shorted: m1 (0, 0)-(0.1, 0.1) um (a) touches m1 (0.1, 0)-(0.2, 0.1) um (b)"
            ),
            (
                "open",
                "a is in 2 unconnected pieces, e.g. at m1 (0, 0)-(0.1, 0.1) um; m1 (5, 0)-(5.1, 0.1) um"
            ),
        ])
    );
}

#[test]
fn a_piece_that_an_export_reaches_is_no_open() {
    let tech = sky130();
    let exports = [s("m1", 0, 0, 10, 10, "a"), s("m1", 5000, 0, 5010, 10, "a")];
    assert_eq!(
        words(check(&shorted(), &tech, &exports).unwrap()),
        expected(&[
            ("shape", "m2 (9, 9)-(9.1, 9.1) um has no net"),
            (
                "shape",
                "via1 (0, 0)-(0.05, 0.05) um (a) joins m1, not two conductors"
            ),
            (
                "shape",
                "via1 (20, 0)-(20.15, 0.15) um (c) joins nothing, not two conductors"
            ),
            (
                "short",
                "a and b are shorted: m1 (0, 0)-(0.1, 0.1) um (a) touches m1 (0.1, 0)-(0.2, 0.1) um (b)"
            ),
        ])
    );
}

#[test]
fn a_short_names_the_first_pair_that_touches_in_the_shapes_order() {
    // a touches two shapes of b, the conductors at 2 and 8, in one square of
    // the index: the first of them in the shapes' order, 2. The Python's
    // set of the square's indices, {0, 2, 8}, iterated as [0, 8, 2], and it
    // named 8, (-0.1, 0)-(0, 0.1) um; the others stand far, each of a net
    // of its own.
    let mut shapes = vec![s("m1", 0, 0, 100, 100, "a")];
    let far = ["z1", "z2", "z3", "z4", "z5", "z6", "z7"];
    for (k, net) in (1..8).zip(far) {
        shapes.push(s("m1", 10000 + 3000 * k, 0, 10100 + 3000 * k, 100, net));
    }
    shapes[2] = s("m1", 100, 0, 200, 100, "b");
    shapes.push(s("m1", -100, 0, 0, 100, "b"));
    assert_eq!(shapes.len(), 9);
    assert_eq!(
        words(check(&shapes, &sky130(), &[]).unwrap()),
        expected(&[(
            "short",
            "a and b are shorted: m1 (0, 0)-(0.1, 0.1) um (a) touches m1 (0.1, 0)-(0.2, 0.1) um (b)"
        ),])
    );
}

/// The probes of `first_time` that `found` makes, and what it gives.
fn probes_of<T>(found: impl FnOnce() -> T) -> (usize, T) {
    PROBES.with(|probes| probes.set(0));
    let given = found();
    (PROBES.with(std::cell::Cell::get), given)
}

#[test]
fn a_net_in_many_pieces_is_one_probe_a_shape() {
    // 32,000 isolated m1 squares of one net, which took 268 ms where the
    // Python took 57 when each shape scanned its net's pieces so far
    // (!1180's review): one probe of a set each, where that scan read
    // 32,000 * 31,999 / 2 pieces in all, and none taps, so no well.
    let shapes: Vec<Shape> = (0..32_000)
        .map(|k| s("m1", 1000 * k, 0, 1000 * k + 100, 100, "a"))
        .collect();
    let (probes, found) = probes_of(|| check(&shapes, &sky130(), &[]).unwrap());
    assert_eq!(found.len(), 1, "one open: {found:?}");
    assert_eq!(probes, shapes.len());
}

#[test]
fn a_region_tied_by_many_nets_is_one_probe_a_tap() {
    // 2,000 p-taps of 2,000 nets in the substrate: one probe each of the
    // region's nets, where a scan of them read 2,000 * 1,999 / 2; and one
    // probe a shape of the conductors' pieces, the taps' own.
    let nets: Vec<String> = (0..2000).map(|k| format!("n{k}")).collect();
    let mut shapes = Vec::new();
    for (k, net) in (0..).zip(&nets) {
        shapes.push(s("tap", 1000 * k, 0, 1000 * k + 100, 100, net));
        shapes.push(s("pplus", 1000 * k, 0, 1000 * k + 100, 100, ""));
    }
    let (probes, found) = probes_of(|| check(&shapes, &sky130(), &[]).unwrap());
    assert_eq!(found.len(), 1, "one short through the substrate");
    assert!(
        found[0].message.contains("through the substrate"),
        "{found:?}"
    );
    assert_eq!(probes, 2 * nets.len());
    let (probes, tied) = probes_of(|| well_nets(&shapes));
    assert!(tied.is_empty(), "no n-well");
    assert_eq!(probes, nets.len());
}

/// The time that `check` takes of `count` isolated m1 squares of one net,
/// the best of three.
fn time_of_pieces(tech: &Tech, count: i64) -> std::time::Duration {
    let shapes: Vec<Shape> = (0..count)
        .map(|k| s("m1", 1000 * k, 0, 1000 * k + 100, 100, "a"))
        .collect();
    (0..3)
        .map(|_| {
            let started = std::time::Instant::now();
            let found = check(&shapes, tech, &[]).unwrap();
            let spent = started.elapsed();
            assert_eq!(found.len(), 1, "one open");
            spent
        })
        .min()
        .expect("three runs")
}

/// A benchmark, which no test run includes, as a machine's load moves its
/// times: `bazel test //ledare/layout/finish:connectivity_rust_test
/// --test_arg=--ignored --test_arg=a_net_in_many_pieces_takes_time`.
#[test]
#[ignore = "a benchmark of wall time, which a machine's load moves"]
fn a_net_in_many_pieces_takes_time_in_proportion() {
    // Four times the pieces take about four times the time, sixteen where
    // quadratic: under eight, of the best of three runs each.
    let tech = sky130();
    let (fewer, more) = (time_of_pieces(&tech, 8000), time_of_pieces(&tech, 32000));
    assert!(
        more < fewer * 8,
        "8,000 pieces in {fewer:?}, 32,000 in {more:?}"
    );
}

#[test]
fn taps_of_two_nets_short_them_through_their_well_or_the_substrate() {
    let shapes = [
        s("tap", 20000, 0, 20100, 100, "vss"),
        s("pplus", 20000, 0, 20100, 100, ""),
        s("tap", 20500, 0, 20600, 100, "gnd"),
        s("pplus", 20500, 0, 20600, 100, ""),
        s("nwell", -1000, -1000, 3000, 2000, ""),
        s("nwell", 3000, 0, 4000, 1000, ""),
        s("tap", 1000, 1000, 1100, 1100, "vdd"),
        s("nplus", 1000, 1000, 1100, 1100, ""),
        s("tap", 3500, 500, 3600, 600, "s2"),
        s("nplus", 3500, 500, 3600, 600, ""),
        s("tap", 1500, 1000, 1600, 1100, "avdd"),
        s("nplus", 1500, 1000, 1600, 1100, ""),
        s("nwell", 9000, 9000, 9500, 9500, ""),
    ];
    assert_eq!(
        words(check(&shapes, &sky130(), &[]).unwrap()),
        expected(&[
            (
                "short",
                "gnd and vss are shorted through the substrate, which taps tie to each: tap (20.5, 0)-(20.6, 0.1) um (gnd); tap (20, 0)-(20.1, 0.1) um (vss)"
            ),
            (
                "short",
                "avdd, s2 and vdd are shorted through the n-well at (-1, -1)-(3, 2) um, which taps tie to each: tap (1.5, 1)-(1.6, 1.1) um (avdd); tap (3.5, 0.5)-(3.6, 0.6) um (s2); tap (1, 1)-(1.1, 1.1) um (vdd)"
            ),
        ])
    );
}

#[test]
fn an_n_well_takes_the_net_of_its_regions_taps_where_one_net_ties_it() {
    let shapes = [
        s("nwell", 0, 0, 1000, 1000, ""),
        s("nwell", 1000, 0, 2000, 1000, ""),
        s("tap", 100, 100, 200, 200, "vdd"),
        s("nplus", 100, 100, 200, 200, ""),
        s("nwell", 5000, 0, 6000, 1000, ""),
        s("nwell", 9000, 0, 10000, 1000, ""),
        s("tap", 9100, 100, 9200, 200, "x"),
        s("nplus", 9100, 100, 9200, 200, ""),
        s("tap", 9500, 100, 9600, 200, "y"),
        s("nplus", 9500, 100, 9600, 200, ""),
        s("tap", 7000, 0, 7100, 100, "vss"),
        s("pplus", 7000, 0, 7100, 100, ""),
    ];
    let found: Vec<(String, &str)> = well_nets(&shapes)
        .into_iter()
        .map(|(i, net)| (shapes[i].rect.to_string(), net))
        .collect();
    let python: Vec<(String, &str)> = vec![
        ("(0, 0)-(1, 1) um".to_owned(), "vdd"),
        ("(1, 0)-(2, 1) um".to_owned(), "vdd"),
    ];
    assert_eq!(found, python);
}

#[test]
fn floating_pieces_and_the_placed_pins_that_they_hold() {
    let shapes = [
        s("m1", 3000, 0, 4000, 300, "a"),
        s("m1", 0, 1000, 1000, 1100, "b"),
        s("via1", 900, 1000, 1000, 1100, "b"),
        s("m2", 900, 1000, 1000, 3000, "b"),
        s("diff", 0, 5000, 1000, 6000, ""),
        s("poly", 400, 4800, 500, 6200, "g"),
        s("resistor", 0, 8000, 1000, 9000, ""),
        s("poly", 1000, 8000, 1200, 9000, "r"),
        s("m3", 0, 10000, 2000, 12000, "c0"),
        s("capm", 100, 10100, 1900, 11900, "c1"),
        s("m1", 0, 20000, 500, 20100, "p"),
        s("m1", 0, 30000, 500, 30100, "q"),
        s("m1", 0, 40000, 500, 40100, "e"),
        s("tap", 0, 50000, 100, 50100, "t"),
        s("m1", 0, 50000, 100, 50100, "t"),
    ];
    let pins = [s("m1", 0, 20000, 10, 20010, "p")];
    let placed = [
        PlacedPin {
            instance: "X1",
            port: "y",
            pin: s("m1", 0, 30000, 10, 30010, "q"),
            elsewhere: false,
        },
        PlacedPin {
            instance: "X1/X2",
            port: "a",
            pin: s("m1", 400, 30000, 500, 30100, "q"),
            elsewhere: false,
        },
        PlacedPin {
            instance: "X3",
            port: "b",
            pin: s("m1", 0, 40000, 10, 40010, "e"),
            elsewhere: true,
        },
    ];
    assert_eq!(
        words(floating(&shapes, &sky130(), &pins, &placed).unwrap()),
        expected(&[
            (
                "floating",
                "a piece of net a floats: m1 (3, 0)-(4, 0.3) um reaches no gate, diffusion, tap, resistor head, capacitor plate or pin"
            ),
            (
                "floating",
                "a piece of net b floats: 3 shapes on m1, m2 and via1 within (0, 1)-(1, 3) um, e.g. m1 (0, 1)-(1, 1.1) um, reach no gate, diffusion, tap, resistor head, capacitor plate or pin"
            ),
            (
                "floating",
                "a piece of net q floats: m1 (0, 30)-(0.5, 30.1) um reaches no gate, diffusion, tap, resistor head, capacitor plate or pin; it holds X1's pin of y, which reaches nothing in X1 and so ends no piece here: connect q to a terminal, or delete the pin; it holds X1/X2's pin of a, which reaches nothing in X1/X2 and so ends no piece here: connect q to a terminal, or delete the pin"
            ),
            (
                "floating",
                "a piece of net t floats: m1 (0, 50)-(0.1, 50.1) um reaches no gate, diffusion, tap, resistor head, capacitor plate or pin"
            ),
        ])
    );
}
