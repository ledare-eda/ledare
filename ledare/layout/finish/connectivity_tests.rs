// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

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
    // (commit a4f1eeaed): one probe of a set each, where that scan read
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

// The facing-gap checks, `notch_sites`, `narrow` and `unspaced`, on
// sky130A's and gf180mcuD's rules: each case's answers, a refusal's class
// and words, and each question that `least` was asked, in order, as the
// Python gave them on the same shapes before its port (its own index's
// candidates it sorted). `unspaced`'s shapes come with their identities,
// as the Python's `id` told one object from another: one object twice in
// `shapes`, and one of `metal` that `shapes` holds too.

/// A shape of a case: its layer, rectangle and net.
type Drawn = (&'static str, i64, i64, i64, i64, &'static str);

/// A shape of a case with its identity.
type Identified = (usize, &'static str, i64, i64, i64, i64, &'static str);

/// What a check gave, or its refusal's class and words.
type Outcome<T> = Result<T, (&'static str, &'static str)>;

/// A site's words, layer, net, two shapes' indices and two points.
type Site = (
    &'static str,
    &'static str,
    &'static str,
    Option<(usize, usize)>,
    Option<((i64, i64), (i64, i64))>,
);

struct NotchCase {
    name: &'static str,
    pdk: &'static str,
    shapes: &'static [Drawn],
    among: Option<&'static [(&'static str, &'static str)]>,
    sites: Outcome<&'static [Site]>,
}

struct NarrowCase {
    name: &'static str,
    pdk: &'static str,
    shapes: &'static [Drawn],
    metal: &'static [Drawn],
    problems: Outcome<&'static [&'static str]>,
}

struct UnspacedCase {
    name: &'static str,
    pdk: &'static str,
    shapes: &'static [Identified],
    metal: &'static [Identified],
    /// "true", "false", or "a": true where the first net is "a".
    least: Option<&'static str>,
    problems: Outcome<&'static [&'static str]>,
    calls: &'static [(&'static str, &'static str, &'static str)],
}

/// The rules of `pdk`, from its descriptor, whose rlocation path the
/// environment gives by the PDK's name in capitals.
fn rules(pdk: &str) -> Tech {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(pdk.to_uppercase()).expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let pdk = Pdk::decode_from_slice(&std::fs::read(file).expect("the descriptor's bytes"))
        .expect("the descriptor decodes");
    Tech::new(pdk).expect("it has layout rules")
}

fn drawn(shapes: &'static [Drawn]) -> Vec<Shape<'static>> {
    shapes
        .iter()
        .map(|&(layer, x0, y0, x1, y1, net)| s(layer, x0, y0, x1, y1, net))
        .collect()
}

fn identified(shapes: &'static [Identified]) -> Vec<(usize, Shape<'static>)> {
    shapes
        .iter()
        .map(|&(id, layer, x0, y0, x1, y1, net)| (id, s(layer, x0, y0, x1, y1, net)))
        .collect()
}

/// A refusal by the Python's class and words, as the binding raises it.
fn refused<E: std::fmt::Debug>(refusal: Refusal<E>) -> (&'static str, String) {
    match refusal {
        Refusal::KLayout(words) => ("TypeError", words),
        other => panic!("no refusal of the cases': {other:?}"),
    }
}

#[test]
fn notch_sites_in_the_pythons_words() {
    for case in NOTCH_CASES {
        let tech = rules(case.pdk);
        let shapes = drawn(case.shapes);
        let mut asked = |layer: &str, net: &str| -> Result<bool, std::convert::Infallible> {
            Ok(case
                .among
                .is_some_and(|among| among.contains(&(layer, net))))
        };
        let among: Option<Among<'_, std::convert::Infallible>> =
            case.among.map(|_| &mut asked as _);
        let found = notch_sites(&shapes, &tech, among)
            .map(|sites| {
                sites
                    .into_iter()
                    .map(|site| {
                        assert_eq!(site.problem.kind, "notch", "{}", case.name);
                        (
                            site.problem.message,
                            site.layer,
                            site.net,
                            site.shapes,
                            site.points,
                        )
                    })
                    .collect::<Vec<_>>()
            })
            .map_err(refused);
        let expected = case.sites.map(|sites| {
            sites
                .iter()
                .map(|&(message, layer, net, pair, points)| {
                    (message.to_owned(), layer, net, pair, points)
                })
                .collect::<Vec<_>>()
        });
        assert_eq!(
            found,
            expected.map_err(|(kind, words)| (kind, words.to_owned())),
            "{}",
            case.name
        );
    }
}

#[test]
fn narrow_shapes_in_the_pythons_words() {
    for case in NARROW_CASES {
        let tech = rules(case.pdk);
        let found =
            narrow::<std::convert::Infallible>(&drawn(case.shapes), &drawn(case.metal), &tech)
                .map(|problems| {
                    problems
                        .into_iter()
                        .map(|p| {
                            assert_eq!(p.kind, "narrow", "{}", case.name);
                            p.message
                        })
                        .collect::<Vec<_>>()
                })
                .map_err(refused);
        let expected = case
            .problems
            .map(|words| words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>())
            .map_err(|(kind, words)| (kind, words.to_owned()));
        assert_eq!(found, expected, "{}", case.name);
    }
}

#[test]
fn unspaced_shapes_in_the_pythons_words_asking_least_as_it_did() {
    for case in UNSPACED_CASES {
        let tech = rules(case.pdk);
        let mut calls: Vec<(String, String, String)> = Vec::new();
        let mut asked = |a: &str, b: &str, layer: &str| -> Result<bool, std::convert::Infallible> {
            calls.push((a.to_owned(), b.to_owned(), layer.to_owned()));
            Ok(match case.least {
                Some("true") => true,
                Some("false") => false,
                Some("a") => a == "a",
                other => panic!("no least {other:?}"),
            })
        };
        let least: Option<Least<'_, std::convert::Infallible>> =
            case.least.map(|_| &mut asked as _);
        let found = unspaced(
            &identified(case.shapes),
            &identified(case.metal),
            &tech,
            least,
        )
        .map(|problems| {
            problems
                .into_iter()
                .map(|p| {
                    assert_eq!(p.kind, "unspaced", "{}", case.name);
                    p.message
                })
                .collect::<Vec<_>>()
        })
        .map_err(refused);
        let expected = case
            .problems
            .map(|words| words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>())
            .map_err(|(kind, words)| (kind, words.to_owned()));
        assert_eq!(found, expected, "{}", case.name);
        let expected_calls: Vec<(String, String, String)> = case
            .calls
            .iter()
            .map(|&(a, b, layer)| (a.to_owned(), b.to_owned(), layer.to_owned()))
            .collect();
        assert_eq!(calls, expected_calls, "{}", case.name);
    }
}

#[test]
fn a_band_past_64_bits_is_refused_as_pythons_rect_refused_it() {
    // A sliver at the 64 bits' end: the band that `held` reads past them.
    let tech = rules("sky130A");
    let sliver = [s("m1", i64::MIN, 0, i64::MIN + 100, 800, "a")];
    let found = narrow::<std::convert::Infallible>(&sliver, &sliver, &tech);
    // Its band's left edge, x1 less m1's least width, 0.14 um.
    assert!(
        matches!(found, Err(Refusal::Edge(value)) if value == i128::from(i64::MIN) - 40),
        "{found:?}"
    );
}

#[test]
fn a_shape_grown_past_64_bits_is_refused_as_pythons_rect_refused_it() {
    let tech = rules("sky130A");
    let edge = [s("m1", i64::MAX - 100, 0, i64::MAX, 300, "a")];
    assert!(matches!(
        notch_sites::<std::convert::Infallible>(&edge, &tech, None),
        Err(Refusal::Grown)
    ));
}

const NOTCH_CASES: &[NotchCase] = &[
    NotchCase {
        name: "pads_either_side_of_a_bar",
        pdk: "sky130A",
        shapes: &[
            ("m1", 0, 0, 300, 800, "a"),
            ("m1", 100, 300, 600, 500, "a"),
            ("m1", 400, 0, 700, 800, "a"),
        ],
        among: None,
        sites: Ok(&[(
            "a leaves a gap narrower than m1's space, 0.14 um: m1 (0, 0)-(0.3, 0.8) um and m1 (0.4, 0)-(0.7, 0.8) um face each other 0.1 um apart, and the metal between them, (0.3, 0)-(0.4, 0.8) um, isn't all drawn, which DRC finds as a notch or a space",
            "m1",
            "a",
            Some((0, 2)),
            None,
        )]),
    },
    NotchCase {
        name: "pads_filled",
        pdk: "sky130A",
        shapes: &[
            ("m1", 0, 0, 300, 800, "a"),
            ("m1", 100, 300, 600, 500, "a"),
            ("m1", 400, 0, 700, 800, "a"),
            ("m1", 300, 0, 400, 800, "a"),
        ],
        among: None,
        sites: Ok(&[]),
    },
    NotchCase {
        name: "filled_by_a_shape_of_no_net",
        pdk: "sky130A",
        shapes: &[
            ("m1", 0, 0, 300, 800, "a"),
            ("m1", 400, 0, 700, 800, "a"),
            ("m1", 300, 0, 400, 800, ""),
        ],
        among: None,
        sites: Ok(&[]),
    },
    NotchCase {
        name: "sites",
        pdk: "sky130A",
        shapes: &[
            ("m1", 0, 0, 300, 300, "a"),
            ("m1", 100, 400, 200, 700, "a"),
            ("m1", 1000, 0, 1300, 300, "b"),
            ("m1", 1380, 380, 1700, 700, "b"),
        ],
        among: None,
        sites: Ok(&[
            (
                "a leaves a gap narrower than m1's space, 0.14 um: m1 (0, 0)-(0.3, 0.3) um and m1 (0.1, 0.4)-(0.2, 0.7) um face each other 0.1 um apart, and the metal between them, (0.1, 0.3)-(0.2, 0.4) um, isn't all drawn, which DRC finds as a notch or a space",
                "m1",
                "a",
                Some((0, 1)),
                None,
            ),
            (
                "b's m1 meets itself corner to corner 0.113 um apart, under m1's space, 0.14 um, at (1.3, 0.3) and (1.38, 0.38) um, which DRC finds as a space",
                "m1",
                "b",
                None,
                Some(((1300, 300), (1380, 380))),
            ),
        ]),
    },
    NotchCase {
        name: "sites_among_b",
        pdk: "sky130A",
        shapes: &[
            ("m1", 0, 0, 300, 300, "a"),
            ("m1", 100, 400, 200, 700, "a"),
            ("m1", 1000, 0, 1300, 300, "b"),
            ("m1", 1380, 380, 1700, 700, "b"),
        ],
        among: Some(&[("m1", "b")]),
        sites: Ok(&[(
            "b's m1 meets itself corner to corner 0.113 um apart, under m1's space, 0.14 um, at (1.3, 0.3) and (1.38, 0.38) um, which DRC finds as a space",
            "m1",
            "b",
            None,
            Some(((1300, 300), (1380, 380))),
        )]),
    },
    NotchCase {
        name: "sites_among_m2",
        pdk: "sky130A",
        shapes: &[("m1", 0, 0, 300, 300, "a"), ("m1", 100, 400, 200, 700, "a")],
        among: Some(&[("m2", "a")]),
        sites: Ok(&[]),
    },
    NotchCase {
        name: "nothing_faces",
        pdk: "sky130A",
        shapes: &[
            ("m1", 0, 0, 300, 300, "a"),
            ("m1", 440, 0, 700, 300, "a"),
            ("m1", 2000, 0, 2300, 300, "a"),
            ("m1", 2300, 0, 2700, 300, "a"),
            ("m1", 4000, 0, 4300, 300, "a"),
            ("m1", 4400, 0, 4700, 300, "b"),
            ("m1", 6000, 0, 6300, 300, "a"),
            ("m2", 6400, 0, 6700, 300, "a"),
            ("m1", 8000, 0, 8300, 300, "a"),
            ("m1", 8400, 0, 8700, 300, "a"),
            ("m1", 8250, 0, 8450, 150, "a"),
            ("m1", 8250, 150, 8450, 300, "a"),
        ],
        among: None,
        sites: Ok(&[]),
    },
    NotchCase {
        name: "layers_and_nets_in_order",
        pdk: "sky130A",
        shapes: &[
            ("m2", -50000, -50000, -49700, -49700, "z"),
            ("m2", -49600, -50000, -49300, -49700, "z"),
            ("m1", 1000, 0, 1300, 300, "b"),
            ("m1", 1380, 380, 1700, 700, "b"),
            ("m1", 5000, 0, 5300, 300, "a"),
            ("m1", 5380, 380, 5700, 700, "a"),
            ("m1", 0, 0, 300, 300, "a"),
            ("m1", 100, 400, 200, 700, "a"),
            ("li", 0, 0, 300, 300, "c"),
            ("li", 0, 400, 300, 700, "c"),
            ("via1", 0, 0, 100, 100, "a"),
        ],
        among: None,
        sites: Ok(&[
            (
                "c leaves a gap narrower than li's space, 0.17 um: li (0, 0)-(0.3, 0.3) um and li (0, 0.4)-(0.3, 0.7) um face each other 0.1 um apart, and the metal between them, (0, 0.3)-(0.3, 0.4) um, isn't all drawn, which DRC finds as a notch or a space",
                "li",
                "c",
                Some((8, 9)),
                None,
            ),
            (
                "a leaves a gap narrower than m1's space, 0.14 um: m1 (0, 0)-(0.3, 0.3) um and m1 (0.1, 0.4)-(0.2, 0.7) um face each other 0.1 um apart, and the metal between them, (0.1, 0.3)-(0.2, 0.4) um, isn't all drawn, which DRC finds as a notch or a space",
                "m1",
                "a",
                Some((6, 7)),
                None,
            ),
            (
                "a's m1 meets itself corner to corner 0.113 um apart, under m1's space, 0.14 um, at (5.3, 0.3) and (5.38, 0.38) um, which DRC finds as a space",
                "m1",
                "a",
                None,
                Some(((5300, 300), (5380, 380))),
            ),
            (
                "b's m1 meets itself corner to corner 0.113 um apart, under m1's space, 0.14 um, at (1.3, 0.3) and (1.38, 0.38) um, which DRC finds as a space",
                "m1",
                "b",
                None,
                Some(((1300, 300), (1380, 380))),
            ),
            (
                "z leaves a gap narrower than m2's space, 0.14 um: m2 (-50, -50)-(-49.7, -49.7) um and m2 (-49.6, -50)-(-49.3, -49.7) um face each other 0.1 um apart, and the metal between them, (-49.7, -50)-(-49.6, -49.7) um, isn't all drawn, which DRC finds as a notch or a space",
                "m2",
                "z",
                Some((0, 1)),
                None,
            ),
        ]),
    },
    NotchCase {
        name: "corner_corner",
        pdk: "sky130A",
        shapes: &[
            ("m1", 0, 0, 1400, 1400, "a"),
            ("m1", 1470, 1470, 2870, 2870, "a"),
            ("m1", 0, 2870, 2870, 4270, "a"),
            ("m1", -1400, 0, 0, 4270, "a"),
        ],
        among: None,
        sites: Ok(&[(
            "a's m1 meets itself corner to corner 0.099 um apart, under m1's space, 0.14 um, at (1.4, 1.4) and (1.47, 1.47) um, which DRC finds as a space",
            "m1",
            "a",
            None,
            Some(((1400, 1400), (1470, 1470))),
        )]),
    },
    NotchCase {
        name: "corner_corner_covered",
        pdk: "sky130A",
        shapes: &[
            ("m1", 0, 0, 1400, 1400, "a"),
            ("m1", 1470, 1470, 2870, 2870, "a"),
            ("m1", 0, 2870, 2870, 4270, "a"),
            ("m1", -1400, 0, 0, 4270, "a"),
            ("m1", 1260, 1260, 1610, 1610, "a"),
        ],
        among: None,
        sites: Ok(&[]),
    },
    NotchCase {
        name: "corner_corner_in_line",
        pdk: "sky130A",
        shapes: &[
            ("m1", 0, 0, 1400, 1400, "a"),
            ("m1", 1470, 1400, 2870, 2800, "a"),
            ("m1", 0, 2800, 2870, 4200, "a"),
            ("m1", -1400, 0, 0, 4200, "a"),
        ],
        among: None,
        sites: Ok(&[(
            "a's m1 meets itself corner to corner 0.070 um apart, under m1's space, 0.14 um, at (1.4, 1.4) and (1.47, 1.4) um, which DRC finds as a space",
            "m1",
            "a",
            None,
            Some(((1400, 1400), (1470, 1400))),
        )]),
    },
    NotchCase {
        name: "corner_corner_far",
        pdk: "sky130A",
        shapes: &[
            ("m1", 0, 0, 1400, 1400, "a"),
            ("m1", 1505, 1505, 2905, 2905, "a"),
            ("m1", 0, 2905, 2905, 4305, "a"),
            ("m1", -1400, 0, 0, 4305, "a"),
        ],
        among: None,
        sites: Ok(&[]),
    },
    NotchCase {
        name: "corner_corner_touch",
        pdk: "sky130A",
        shapes: &[
            ("m1", 0, 0, 1400, 1400, "a"),
            ("m1", 1400, 1400, 2800, 2800, "a"),
            ("m1", 0, 2800, 2800, 4200, "a"),
            ("m1", -1400, 0, 0, 4200, "a"),
        ],
        among: None,
        sites: Ok(&[
            (
                "a's m1 meets itself corner to corner 0.000 um apart, under m1's space, 0.14 um, at (1.4, 1.4) and (1.4, 1.4) um, which DRC finds as a space",
                "m1",
                "a",
                None,
                Some(((1400, 1400), (1400, 1400))),
            ),
            (
                "a's m1 meets itself corner to corner 0.000 um apart, under m1's least width, 0.14 um, at (1.4, 1.4) and (1.4, 1.4) um, which DRC finds as a width",
                "m1",
                "a",
                None,
                Some(((1400, 1400), (1400, 1400))),
            ),
        ]),
    },
    NotchCase {
        name: "corner_neck",
        pdk: "sky130A",
        shapes: &[
            ("m1", 0, 0, 1400, 1400, "a"),
            ("m1", 1330, 1365, 2730, 2765, "a"),
        ],
        among: None,
        sites: Ok(&[(
            "a's m1 meets itself corner to corner 0.078 um apart, under m1's least width, 0.14 um, at (1.33, 1.4) and (1.4, 1.365) um, which DRC finds as a width",
            "m1",
            "a",
            None,
            Some(((1330, 1400), (1400, 1365))),
        )]),
    },
    NotchCase {
        name: "corner_neck_held",
        pdk: "sky130A",
        shapes: &[
            ("m1", 0, 0, 1400, 1400, "a"),
            ("m1", 1330, 1365, 2730, 2765, "a"),
            ("m1", 1190, 1365, 1330, 1540, "a"),
        ],
        among: None,
        sites: Ok(&[]),
    },
    NotchCase {
        name: "corner_neck_moved",
        pdk: "sky130A",
        shapes: &[
            ("m1", 0, 0, 1400, 1400, "a"),
            ("m1", 1330, 1365, 2730, 2765, "a"),
            ("m1", 1195, 1265, 1335, 1405, "a"),
        ],
        among: None,
        sites: Ok(&[(
            "a's m1 meets itself corner to corner 0.081 um apart, under m1's least width, 0.14 um, at (1.33, 1.405) and (1.4, 1.365) um, which DRC finds as a width",
            "m1",
            "a",
            None,
            Some(((1330, 1405), (1400, 1365))),
        )]),
    },
    NotchCase {
        name: "corner_neck_wide",
        pdk: "sky130A",
        shapes: &[
            ("m1", 0, 0, 1400, 1400, "a"),
            ("m1", 1260, 1260, 2660, 2660, "a"),
        ],
        among: None,
        sites: Ok(&[]),
    },
    NotchCase {
        name: "gf180_m2_gap",
        pdk: "gf180mcuD",
        shapes: &[("m2", 0, 0, 500, 500, "a"), ("m2", 600, 0, 1100, 500, "a")],
        among: None,
        sites: Ok(&[(
            "a leaves a gap narrower than m2's space, 0.28 um: m2 (0, 0)-(0.5, 0.5) um and m2 (0.6, 0)-(1.1, 0.5) um face each other 0.1 um apart, and the metal between them, (0.5, 0)-(0.6, 0.5) um, isn't all drawn, which DRC finds as a notch or a space",
            "m2",
            "a",
            Some((0, 1)),
            None,
        )]),
    },
    NotchCase {
        name: "past_32_bits_right",
        pdk: "sky130A",
        shapes: &[("m1", 0, 0, 2147483648, 300, "a")],
        among: None,
        sites: Err((
            "TypeError",
            "Value out of range: 2147483648, max value is 2147483647 for argument #3 ('right') in Box.__init__",
        )),
    },
    NotchCase {
        name: "past_32_bits_left",
        pdk: "sky130A",
        shapes: &[("m1", -2147483649, 0, 0, 300, "a")],
        among: None,
        sites: Err((
            "TypeError",
            "Value out of range: -2147483649, min value is -2147483648 for argument #1 ('left') in Box.__init__",
        )),
    },
    NotchCase {
        name: "past_32_bits_after_a_gap",
        pdk: "sky130A",
        shapes: &[
            ("m1", 0, 0, 300, 300, "a"),
            ("m1", 100, 400, 200, 700, "a"),
            ("m1", 0, 5000, 2147483653, 5300, "c"),
        ],
        among: None,
        sites: Err((
            "TypeError",
            "Value out of range: 2147483653, max value is 2147483647 for argument #3 ('right') in Box.__init__",
        )),
    },
];

const NARROW_CASES: &[NarrowCase] = &[
    NarrowCase {
        name: "fill_held",
        pdk: "sky130A",
        shapes: &[("m1", 300, 0, 400, 140, "a")],
        metal: &[
            ("m1", 300, 0, 400, 140, "a"),
            ("m1", 0, 0, 300, 800, "a"),
            ("m1", 400, 0, 700, 800, "a"),
        ],
        problems: Ok(&[]),
    },
    NarrowCase {
        name: "fill_narrow",
        pdk: "sky130A",
        shapes: &[("m1", 300, 0, 400, 135, "a")],
        metal: &[
            ("m1", 300, 0, 400, 135, "a"),
            ("m1", 0, 0, 300, 800, "a"),
            ("m1", 400, 0, 700, 800, "a"),
        ],
        problems: Ok(&[
            "a has m1 (0.3, 0)-(0.4, 0.135) um 0.135 um tall, under m1's least width, 0.14 um, and the metal of its net holds it in no band as wide along y, which DRC finds",
        ]),
    },
    NarrowCase {
        name: "stub_0",
        pdk: "sky130A",
        shapes: &[("m1", 300, 0, 400, 800, "a")],
        metal: &[("m1", 300, 0, 400, 800, "a"), ("m1", 0, 0, 300, 800, "a")],
        problems: Ok(&[]),
    },
    NarrowCase {
        name: "stub_1",
        pdk: "sky130A",
        shapes: &[("m1", 300, 0, 400, 800, "a")],
        metal: &[
            ("m1", 300, 0, 400, 800, "a"),
            ("m1", 0, 0, 300, 400, "a"),
            ("m1", 400, 400, 700, 800, "a"),
        ],
        problems: Ok(&[]),
    },
    NarrowCase {
        name: "stub_2",
        pdk: "sky130A",
        shapes: &[("m1", 300, 0, 400, 800, "a")],
        metal: &[
            ("m1", 300, 0, 400, 800, "a"),
            ("m1", 0, 0, 300, 400, "a"),
            ("m1", 0, 400, 300, 800, "a"),
        ],
        problems: Ok(&[]),
    },
    NarrowCase {
        name: "stub_3",
        pdk: "sky130A",
        shapes: &[("m1", 300, 0, 400, 800, "a")],
        metal: &[("m1", 300, 0, 400, 800, "a")],
        problems: Ok(&[
            "a has m1 (0.3, 0)-(0.4, 0.8) um 0.1 um wide, under m1's least width, 0.14 um, and the metal of its net holds it in no band as wide along x, which DRC finds",
        ]),
    },
    NarrowCase {
        name: "stub_4",
        pdk: "sky130A",
        shapes: &[("m1", 300, 0, 400, 800, "a")],
        metal: &[
            ("m1", 300, 0, 400, 800, "a"),
            ("m1", 400, 100, 700, 800, "a"),
        ],
        problems: Ok(&[
            "a has m1 (0.3, 0)-(0.4, 0.8) um 0.1 um wide, under m1's least width, 0.14 um, and the metal of its net holds it in no band as wide along x, which DRC finds",
        ]),
    },
    NarrowCase {
        name: "stub_5",
        pdk: "sky130A",
        shapes: &[("m1", 300, 0, 400, 800, "a")],
        metal: &[("m1", 300, 0, 400, 800, "a"), ("m1", 0, 0, 300, 800, "b")],
        problems: Ok(&[
            "a has m1 (0.3, 0)-(0.4, 0.8) um 0.1 um wide, under m1's least width, 0.14 um, and the metal of its net holds it in no band as wide along x, which DRC finds",
        ]),
    },
    NarrowCase {
        name: "stub_6",
        pdk: "sky130A",
        shapes: &[("m1", 300, 0, 400, 800, "a")],
        metal: &[("m1", 300, 0, 400, 800, "a"), ("m2", 0, 0, 300, 800, "a")],
        problems: Ok(&[
            "a has m1 (0.3, 0)-(0.4, 0.8) um 0.1 um wide, under m1's least width, 0.14 um, and the metal of its net holds it in no band as wide along x, which DRC finds",
        ]),
    },
    NarrowCase {
        name: "wide_enough_or_off_conductors",
        pdk: "sky130A",
        shapes: &[
            ("m1", 0, 0, 140, 140, "a"),
            ("via1", 0, 0, 100, 100, "a"),
            ("poly", 0, 0, 50, 50, "a"),
        ],
        metal: &[("m1", 0, 0, 140, 140, "a")],
        problems: Ok(&[]),
    },
    NarrowCase {
        name: "narrow_both_ways_once",
        pdk: "sky130A",
        shapes: &[
            ("m1", -1000, -1000, -900, -900, "a"),
            ("li", 5000, 0, 5100, 2000, "b"),
        ],
        metal: &[
            ("m1", -1000, -1000, -900, -900, "a"),
            ("li", 5000, 0, 5100, 2000, "b"),
            ("li", 5100, 0, 5200, 1000, "b"),
        ],
        problems: Ok(&[
            "a has m1 (-1, -1)-(-0.9, -0.9) um 0.1 um wide, under m1's least width, 0.14 um, and the metal of its net holds it in no band as wide along x, which DRC finds",
            "b has li (5, 0)-(5.1, 2) um 0.1 um wide, under li's least width, 0.17 um, and the metal of its net holds it in no band as wide along x, which DRC finds",
        ]),
    },
    NarrowCase {
        name: "held_by_other_shapes_on_each_line",
        pdk: "sky130A",
        shapes: &[("m1", 0, 0, 100, 600, "a")],
        metal: &[
            ("m1", 0, 0, 100, 600, "a"),
            ("m1", 100, 0, 300, 300, "a"),
            ("m1", -60, 300, 0, 600, "a"),
        ],
        problems: Ok(&[]),
    },
    NarrowCase {
        name: "held_on_some_lines_only",
        pdk: "sky130A",
        shapes: &[("m1", 0, 0, 100, 600, "a")],
        metal: &[
            ("m1", 0, 0, 100, 600, "a"),
            ("m1", 100, 0, 300, 300, "a"),
            ("m1", -30, 300, 0, 600, "a"),
        ],
        problems: Ok(&[
            "a has m1 (0, 0)-(0.1, 0.6) um 0.1 um wide, under m1's least width, 0.14 um, and the metal of its net holds it in no band as wide along x, which DRC finds",
        ]),
    },
    NarrowCase {
        name: "gf180_m2",
        pdk: "gf180mcuD",
        shapes: &[("m2", 0, 0, 200, 2000, "a")],
        metal: &[("m2", 0, 0, 200, 2000, "a")],
        problems: Ok(&[
            "a has m2 (0, 0)-(0.2, 2) um 0.2 um wide, under m2's least width, 0.28 um, and the metal of its net holds it in no band as wide along x, which DRC finds",
        ]),
    },
];

const UNSPACED_CASES: &[UnspacedCase] = &[
    UnspacedCase {
        name: "relaxed",
        pdk: "gf180mcuD",
        shapes: &[(0, "m2", 0, 0, 1000, 280, "a")],
        metal: &[
            (0, "m2", 0, 0, 1000, 280, "a"),
            (1, "m2", 0, 580, 1000, 860, "b"),
        ],
        least: None,
        problems: Ok(&[
            "a's m2 (0, 0)-(1, 0.28) um and b's m2 (0, 0.58)-(1, 0.86) um stand 0.300 um apart, under the 0.31 um at which the layout draws two nets' metal apart there",
        ]),
        calls: &[],
    },
    UnspacedCase {
        name: "relaxed_least_true",
        pdk: "gf180mcuD",
        shapes: &[(0, "m2", 0, 0, 1000, 280, "a")],
        metal: &[
            (0, "m2", 0, 0, 1000, 280, "a"),
            (1, "m2", 0, 580, 1000, 860, "b"),
        ],
        least: Some("true"),
        problems: Ok(&[]),
        calls: &[("a", "b", "m2")],
    },
    UnspacedCase {
        name: "relaxed_least_false",
        pdk: "gf180mcuD",
        shapes: &[(0, "m2", 0, 0, 1000, 280, "a")],
        metal: &[
            (0, "m2", 0, 0, 1000, 280, "a"),
            (1, "m2", 0, 580, 1000, 860, "b"),
        ],
        least: Some("false"),
        problems: Ok(&[
            "a's m2 (0, 0)-(1, 0.28) um and b's m2 (0, 0.58)-(1, 0.86) um stand 0.300 um apart, under the 0.31 um at which the layout draws two nets' metal apart there",
        ]),
        calls: &[("a", "b", "m2")],
    },
    UnspacedCase {
        name: "relaxed_kept",
        pdk: "gf180mcuD",
        shapes: &[(0, "m2", 0, 0, 1000, 280, "a")],
        metal: &[
            (0, "m2", 0, 0, 1000, 280, "a"),
            (1, "m2", 0, 590, 1000, 870, "b"),
        ],
        least: None,
        problems: Ok(&[]),
        calls: &[],
    },
    UnspacedCase {
        name: "one_net",
        pdk: "gf180mcuD",
        shapes: &[(0, "m2", 0, 0, 1000, 280, "a")],
        metal: &[
            (0, "m2", 0, 0, 1000, 280, "a"),
            (1, "m2", 0, 300, 1000, 580, "a"),
        ],
        least: None,
        problems: Ok(&[]),
        calls: &[],
    },
    UnspacedCase {
        name: "corner_200",
        pdk: "gf180mcuD",
        shapes: &[(0, "m2", 0, 0, 1000, 280, "a")],
        metal: &[
            (0, "m2", 0, 0, 1000, 280, "a"),
            (1, "m2", 1200, 480, 2200, 760, "b"),
        ],
        least: None,
        problems: Ok(&[
            "a's m2 (0, 0)-(1, 0.28) um and b's m2 (1.2, 0.48)-(2.2, 0.76) um stand 0.283 um apart, under the 0.31 um at which the layout draws two nets' metal apart there",
        ]),
        calls: &[],
    },
    UnspacedCase {
        name: "corner_250",
        pdk: "gf180mcuD",
        shapes: &[(0, "m2", 0, 0, 1000, 280, "a")],
        metal: &[
            (0, "m2", 0, 0, 1000, 280, "a"),
            (1, "m2", 1250, 530, 2250, 810, "b"),
        ],
        least: None,
        problems: Ok(&[]),
        calls: &[],
    },
    UnspacedCase {
        name: "wide_near",
        pdk: "gf180mcuD",
        shapes: &[(0, "m1", 0, 0, 10005, 10005, "a")],
        metal: &[
            (0, "m1", 0, 0, 10005, 10005, "a"),
            (1, "m1", 0, 10295, 1000, 10575, "b"),
        ],
        least: Some("true"),
        problems: Ok(&[
            "a's m1 (0, 0)-(10.005, 10.005) um and b's m1 (0, 10.295)-(1, 10.575) um stand 0.290 um apart, under the 0.3 um at which the layout draws two nets' metal apart there",
        ]),
        calls: &[("a", "b", "m1")],
    },
    UnspacedCase {
        name: "wide_far",
        pdk: "gf180mcuD",
        shapes: &[(0, "m1", 0, 0, 10005, 10005, "a")],
        metal: &[
            (0, "m1", 0, 0, 10005, 10005, "a"),
            (1, "m1", 0, 10305, 1000, 10585, "b"),
        ],
        least: Some("true"),
        problems: Ok(&[]),
        calls: &[("a", "b", "m1")],
    },
    UnspacedCase {
        name: "touching",
        pdk: "gf180mcuD",
        shapes: &[(0, "m2", 0, 0, 1000, 280, "a")],
        metal: &[
            (0, "m2", 0, 0, 1000, 280, "a"),
            (1, "m2", 1000, 0, 2000, 280, "b"),
        ],
        least: None,
        problems: Ok(&[]),
        calls: &[],
    },
    UnspacedCase {
        name: "sky_least_kept",
        pdk: "sky130A",
        shapes: &[(0, "m1", 0, 0, 1000, 140, "a")],
        metal: &[
            (0, "m1", 0, 0, 1000, 140, "a"),
            (1, "m1", 0, 280, 1000, 420, "b"),
        ],
        least: None,
        problems: Ok(&[]),
        calls: &[],
    },
    UnspacedCase {
        name: "sky_least_under",
        pdk: "sky130A",
        shapes: &[(0, "m1", 0, 0, 1000, 140, "a")],
        metal: &[
            (0, "m1", 0, 0, 1000, 140, "a"),
            (1, "m1", 0, 275, 1000, 415, "b"),
        ],
        least: Some("true"),
        problems: Ok(&[
            "a's m1 (0, 0)-(1, 0.14) um and b's m1 (0, 0.275)-(1, 0.415) um stand 0.135 um apart, under the 0.14 um at which the layout draws two nets' metal apart there",
        ]),
        calls: &[],
    },
    UnspacedCase {
        name: "li_near",
        pdk: "sky130A",
        shapes: &[(0, "li", 0, 0, 1000, 170, "a")],
        metal: &[
            (0, "li", 0, 0, 1000, 170, "a"),
            (1, "li", 0, 270, 1000, 440, "b"),
        ],
        least: None,
        problems: Ok(&[
            "a's li (0, 0)-(1, 0.17) um and b's li (0, 0.27)-(1, 0.44) um stand 0.100 um apart, under the 0.17 um at which the layout draws two nets' metal apart there",
        ]),
        calls: &[],
    },
    UnspacedCase {
        name: "li_far",
        pdk: "sky130A",
        shapes: &[(0, "li", 0, 0, 1000, 170, "a")],
        metal: &[
            (0, "li", 0, 0, 1000, 170, "a"),
            (1, "li", 0, 340, 1000, 510, "b"),
        ],
        least: None,
        problems: Ok(&[]),
        calls: &[],
    },
    UnspacedCase {
        name: "many",
        pdk: "gf180mcuD",
        shapes: &[
            (0, "m2", -4100, -3000, -2100, -2720, "x"),
            (1, "m2", -3000, -2700, -2000, -2420, "y"),
            (0, "m2", -4100, -3000, -2100, -2720, "x"),
            (2, "m2", -1800, -3000, -800, -2720, "a"),
            (3, "m2", -4100, -3300, -3000, -3020, ""),
        ],
        metal: &[
            (0, "m2", -4100, -3000, -2100, -2720, "x"),
            (4, "m2", -4100, -2700, -3100, -2420, "y"),
            (1, "m2", -3000, -2700, -2000, -2420, "y"),
            (5, "m2", -3000, -2700, -2000, -2420, "z"),
            (2, "m2", -1800, -3000, -800, -2720, "a"),
            (3, "m2", -4100, -3300, -3000, -3020, ""),
            (6, "m2", 9000, 9000, 9500, 9280, "y"),
            (7, "m1", -4100, -2700, -3100, -2420, "y"),
        ],
        least: Some("a"),
        problems: Ok(&[
            "x's m2 (-4.1, -3)-(-2.1, -2.72) um and y's m2 (-4.1, -2.7)-(-3.1, -2.42) um stand 0.020 um apart, under the 0.31 um at which the layout draws two nets' metal apart there",
            "x's m2 (-4.1, -3)-(-2.1, -2.72) um and y's m2 (-3, -2.7)-(-2, -2.42) um stand 0.020 um apart, under the 0.31 um at which the layout draws two nets' metal apart there",
            "x's m2 (-4.1, -3)-(-2.1, -2.72) um and z's m2 (-3, -2.7)-(-2, -2.42) um stand 0.020 um apart, under the 0.31 um at which the layout draws two nets' metal apart there",
            "x's m2 (-4.1, -3)-(-2.1, -2.72) um and a's m2 (-1.8, -3)-(-0.8, -2.72) um stand 0.300 um apart, under the 0.31 um at which the layout draws two nets' metal apart there",
            "y's m2 (-3, -2.7)-(-2, -2.42) um and a's m2 (-1.8, -3)-(-0.8, -2.72) um stand 0.201 um apart, under the 0.31 um at which the layout draws two nets' metal apart there",
            "a's m2 (-1.8, -3)-(-0.8, -2.72) um and z's m2 (-3, -2.7)-(-2, -2.42) um stand 0.201 um apart, under the 0.28 um at which the layout draws two nets' metal apart there",
        ]),
        calls: &[
            ("x", "y", "m2"),
            ("x", "y", "m2"),
            ("x", "z", "m2"),
            ("x", "a", "m2"),
            ("y", "a", "m2"),
            ("a", "y", "m2"),
            ("a", "z", "m2"),
        ],
    },
    UnspacedCase {
        name: "many_least_none",
        pdk: "gf180mcuD",
        shapes: &[
            (0, "m2", -3000, -2700, -2000, -2420, "y"),
            (1, "m2", -4100, -3000, -2100, -2720, "x"),
        ],
        metal: &[
            (1, "m2", -4100, -3000, -2100, -2720, "x"),
            (2, "m2", -4100, -2700, -3100, -2420, "y"),
            (0, "m2", -3000, -2700, -2000, -2420, "y"),
            (3, "m2", -3000, -2700, -2000, -2420, "z"),
            (4, "m2", -1800, -3000, -800, -2720, "a"),
            (5, "m2", -4100, -3300, -3000, -3020, ""),
            (6, "m2", 9000, 9000, 9500, 9280, "y"),
            (7, "m1", -4100, -2700, -3100, -2420, "y"),
        ],
        least: None,
        problems: Ok(&[
            "y's m2 (-3, -2.7)-(-2, -2.42) um and x's m2 (-4.1, -3)-(-2.1, -2.72) um stand 0.020 um apart, under the 0.31 um at which the layout draws two nets' metal apart there",
            "y's m2 (-3, -2.7)-(-2, -2.42) um and a's m2 (-1.8, -3)-(-0.8, -2.72) um stand 0.201 um apart, under the 0.31 um at which the layout draws two nets' metal apart there",
            "x's m2 (-4.1, -3)-(-2.1, -2.72) um and y's m2 (-4.1, -2.7)-(-3.1, -2.42) um stand 0.020 um apart, under the 0.31 um at which the layout draws two nets' metal apart there",
            "x's m2 (-4.1, -3)-(-2.1, -2.72) um and z's m2 (-3, -2.7)-(-2, -2.42) um stand 0.020 um apart, under the 0.31 um at which the layout draws two nets' metal apart there",
            "x's m2 (-4.1, -3)-(-2.1, -2.72) um and a's m2 (-1.8, -3)-(-0.8, -2.72) um stand 0.300 um apart, under the 0.31 um at which the layout draws two nets' metal apart there",
        ]),
        calls: &[],
    },
    UnspacedCase {
        name: "many_least_false",
        pdk: "gf180mcuD",
        shapes: &[
            (0, "m2", -3000, -2700, -2000, -2420, "z"),
            (1, "m2", -4100, -3000, -2100, -2720, "x"),
            (2, "m2", -4100, -2700, -3100, -2420, "y"),
        ],
        metal: &[
            (1, "m2", -4100, -3000, -2100, -2720, "x"),
            (2, "m2", -4100, -2700, -3100, -2420, "y"),
            (3, "m2", -3000, -2700, -2000, -2420, "y"),
            (0, "m2", -3000, -2700, -2000, -2420, "z"),
            (4, "m2", -1800, -3000, -800, -2720, "a"),
            (5, "m2", -4100, -3300, -3000, -3020, ""),
            (6, "m2", 9000, 9000, 9500, 9280, "y"),
            (7, "m1", -4100, -2700, -3100, -2420, "y"),
        ],
        least: Some("false"),
        problems: Ok(&[
            "z's m2 (-3, -2.7)-(-2, -2.42) um and x's m2 (-4.1, -3)-(-2.1, -2.72) um stand 0.020 um apart, under the 0.31 um at which the layout draws two nets' metal apart there",
            "z's m2 (-3, -2.7)-(-2, -2.42) um and y's m2 (-4.1, -2.7)-(-3.1, -2.42) um stand 0.100 um apart, under the 0.31 um at which the layout draws two nets' metal apart there",
            "z's m2 (-3, -2.7)-(-2, -2.42) um and a's m2 (-1.8, -3)-(-0.8, -2.72) um stand 0.201 um apart, under the 0.31 um at which the layout draws two nets' metal apart there",
            "x's m2 (-4.1, -3)-(-2.1, -2.72) um and y's m2 (-4.1, -2.7)-(-3.1, -2.42) um stand 0.020 um apart, under the 0.31 um at which the layout draws two nets' metal apart there",
            "x's m2 (-4.1, -3)-(-2.1, -2.72) um and y's m2 (-3, -2.7)-(-2, -2.42) um stand 0.020 um apart, under the 0.31 um at which the layout draws two nets' metal apart there",
            "x's m2 (-4.1, -3)-(-2.1, -2.72) um and a's m2 (-1.8, -3)-(-0.8, -2.72) um stand 0.300 um apart, under the 0.31 um at which the layout draws two nets' metal apart there",
        ]),
        calls: &[
            ("z", "x", "m2"),
            ("z", "y", "m2"),
            ("z", "a", "m2"),
            ("x", "y", "m2"),
            ("x", "y", "m2"),
            ("x", "a", "m2"),
        ],
    },
    UnspacedCase {
        name: "long_shapes",
        pdk: "gf180mcuD",
        shapes: &[
            (0, "m2", -9000, 0, 9000, 280, "p"),
            (1, "m2", 5000, 560, 6000, 840, "r"),
        ],
        metal: &[
            (0, "m2", -9000, 0, 9000, 280, "p"),
            (2, "m2", -8000, 550, -7000, 830, "q"),
            (3, "m2", 7990, -560, 9000, -275, "s"),
        ],
        least: Some("true"),
        problems: Ok(&[
            "p's m2 (-9, 0)-(9, 0.28) um and q's m2 (-8, 0.55)-(-7, 0.83) um stand 0.270 um apart, under the 0.28 um at which the layout draws two nets' metal apart there",
            "p's m2 (-9, 0)-(9, 0.28) um and s's m2 (7.99, -0.56)-(9, -0.275) um stand 0.275 um apart, under the 0.28 um at which the layout draws two nets' metal apart there",
        ]),
        calls: &[("p", "q", "m2"), ("p", "s", "m2"), ("r", "p", "m2")],
    },
];

// connectivity_test.py's `CheckTest`, ported (F-1a): the checks of shorts
// and opens by net and the n-wells' nets, on sky130A's rules, for its local
// interconnect between contacts and m1.

fn m1(net: &str, x0: i64, y0: i64, x1: i64, y1: i64) -> Shape<'_> {
    s("m1", x0, y0, x1, y1, net)
}

/// connectivity_test.py's `CheckTest._check`: the problems of `shapes`.
fn checked(shapes: &[Shape]) -> Vec<Problem> {
    check(shapes, &sky130(), &[]).expect("an answer")
}

/// connectivity_test.py's `CheckTest._kinds`: their kinds.
fn kinds(shapes: &[Shape]) -> Vec<&'static str> {
    checked(shapes).into_iter().map(|p| p.kind).collect()
}

fn one(kind: &'static str, message: &str) -> Vec<Problem> {
    vec![Problem {
        kind,
        message: message.into(),
        net: String::new(),
    }]
}

#[test]
fn clean_nets() {
    // CheckTest.test_clean_nets: m2 over a, but on another layer; wells
    // and implants join nothing, a well on the net of its taps
    // (`well_nets`) or on none.
    let shapes = [
        m1("a", 0, 0, 100, 100),
        m1("a", 50, 50, 300, 100),
        m1("b", 400, 0, 500, 100),
        s("m2", 0, 0, 100, 100, "c"),
        s("nwell", -1000, -1000, 1000, 1000, ""),
        s("nwell", -1000, -1000, 1000, 1000, "b"),
        s("nplus", -1000, -1000, 1000, 1000, ""),
    ];
    assert_eq!(checked(&shapes), []);
}

#[test]
fn a_short() {
    // CheckTest.test_short.
    let problems = checked(&[m1("a", 0, 0, 100, 100), m1("b", 100, 20, 200, 80)]);
    assert_eq!(
        problems,
        one(
            "short",
            "a and b are shorted: m1 (0, 0)-(0.1, 0.1) um (a) touches \
             m1 (0.1, 0.02)-(0.2, 0.08) um (b)"
        )
    );
}

#[test]
fn a_short_through_other_shapes_is_reported_once() {
    // CheckTest.test_short_through_other_shapes_is_reported_once.
    let problems = checked(&[
        m1("a", 0, 0, 100, 100),
        m1("b", 100, 0, 200, 100),
        m1("b", 200, 0, 300, 100),
        m1("a", 300, 0, 400, 100),
    ]);
    let found: Vec<&str> = problems.iter().map(|p| p.kind).collect();
    assert_eq!(found, ["short"], "{problems:?}");
    assert!(
        problems[0].message.starts_with("a and b are shorted"),
        "{problems:?}"
    );
}

#[test]
fn an_open() {
    // CheckTest.test_open.
    let problems = checked(&[
        m1("a", 0, 0, 100, 100),
        m1("a", 200, 0, 300, 100),
        m1("a", 250, 50, 400, 100),
    ]);
    assert_eq!(
        problems,
        vec![Problem {
            kind: "open",
            message: "a is in 2 unconnected pieces, e.g. at m1 (0, 0)-(0.1, 0.1) um; \
                      m1 (0.2, 0)-(0.3, 0.1) um"
                .into(),
            net: "a".into(),
        }]
    );
    // A net whose name holds the words' own " is in " is the open's net
    // whole, which a drawing's `finish` reads, not the words.
    let problems = checked(&[
        m1("d is in other", 0, 0, 100, 100),
        m1("d is in other", 200, 0, 300, 100),
    ]);
    assert_eq!(
        problems
            .iter()
            .map(|p| (p.kind, p.net.as_str()))
            .collect::<Vec<_>>(),
        [("open", "d is in other")]
    );
}

#[test]
fn layers_join_only_through_cuts() {
    // CheckTest.test_layers_join_only_through_cuts.
    let m1_ = m1("a", 0, 0, 500, 500);
    let m2 = s("m2", 0, 0, 500, 500, "a");
    assert_eq!(kinds(&[m1_, m2]), ["open"]);
    let via = s("via1", 100, 100, 250, 250, "a");
    assert_eq!(checked(&[m1_, m2, via]), []);
}

#[test]
fn contacts_join_diffusion_and_poly_to_li() {
    // CheckTest.test_contacts_join_diffusion_and_poly_to_li.
    let li = s("li", 0, 0, 1000, 300, "a");
    let diff = s("diff", 0, 0, 300, 300, "a");
    let poly = s("poly", 700, 0, 1000, 300, "a");
    let contacts = [
        s("contact", 50, 50, 220, 220, "a"),
        s("contact", 750, 50, 920, 220, "a"),
    ];
    assert_eq!(checked(&[li, diff, poly, contacts[0], contacts[1]]), []);
    assert_eq!(kinds(&[li, diff, poly, contacts[0]]), ["open"]);
}

#[test]
fn a_cut_shorts_the_nets_it_joins() {
    // CheckTest.test_a_cut_shorts_the_nets_it_joins.
    let problems = checked(&[
        m1("a", 0, 0, 500, 500),
        s("m2", 0, 0, 500, 500, "b"),
        s("via1", 100, 100, 250, 250, "a"),
    ]);
    let found: Vec<&str> = problems.iter().map(|p| p.kind).collect();
    assert_eq!(found, ["short"], "{problems:?}");
    // The Python's `^a and b are shorted: via1 .* \(a\) touches m2`: the
    // prefix, and then, after it, " (a) touches m2".
    let words = &problems[0].message;
    let rest =
        (words.strip_prefix("a and b are shorted: via1 ")).unwrap_or_else(|| panic!("{words}"));
    assert!(rest.contains(" (a) touches m2"), "{words}");
}

#[test]
fn a_cut_must_join_two_conductors() {
    // CheckTest.test_a_cut_must_join_two_conductors.
    let alone = s("via1", 0, 0, 150, 150, "a");
    assert_eq!(
        checked(&[alone]),
        one(
            "shape",
            "via1 (0, 0)-(0.15, 0.15) um (a) joins nothing, not two conductors"
        )
    );
    let on_m1 = checked(&[alone, m1("a", 0, 0, 150, 150)]);
    let found: Vec<&str> = on_m1.iter().map(|p| p.kind).collect();
    assert_eq!(found, ["shape"], "{on_m1:?}");
    assert!(
        on_m1[0]
            .message
            .contains("(a) joins m1, not two conductors"),
        "{on_m1:?}"
    );
    // A cut on the wrong conductors joins nothing either.
    let on_li = checked(&[alone, s("li", 0, 0, 150, 150, "a")]);
    assert!(on_li[0].message.contains("joins nothing"), "{on_li:?}");
}

#[test]
fn a_cut_must_overlap_what_it_joins() {
    // CheckTest.test_a_cut_must_overlap_what_it_joins: a cut that only
    // touches a conductor's edge doesn't join it.
    let mut found = kinds(&[
        m1("a", 0, 0, 100, 150),
        s("m2", 100, 0, 250, 150, "a"),
        s("via1", 100, 0, 250, 150, "a"),
    ]);
    found.sort();
    assert_eq!(found, ["open", "shape"]);
}

#[test]
fn channels_dont_join_sources_and_drains() {
    // CheckTest.test_channels_dont_join_sources_and_drains.
    let source = s("diff", 0, 0, 300, 1000, "s");
    let channel = s("diff", 300, 0, 450, 1000, "");
    let drain = s("diff", 450, 0, 750, 1000, "d");
    assert_eq!(checked(&[source, channel, drain]), []);
    // Without the channel between them, they would be shorted.
    let touching = s("diff", 300, 0, 600, 1000, "d");
    assert_eq!(kinds(&[source, touching]), ["short"]);
}

#[test]
fn conductors_and_cuts_need_nets() {
    // CheckTest.test_conductors_and_cuts_need_nets.
    for layer in ["m1", "poly", "li", "tap", "contact", "via1"] {
        assert_eq!(
            checked(&[s(layer, 0, 0, 10, 20, "")]),
            one(
                "shape",
                &format!("{layer} (0, 0)-(0.01, 0.02) um has no net")
            ),
            "{layer}"
        );
    }
    // A cut without a net doesn't short anything to a net "".
    assert_eq!(
        checked(&[m1("a", 0, 0, 1000, 1000), s("via1", 400, 400, 550, 550, "")]),
        one("shape", "via1 (0.4, 0.4)-(0.55, 0.55) um has no net")
    );
}

#[test]
fn touching_edges_join_but_corners_dont() {
    // CheckTest.test_touching_edges_join_but_corners_dont.
    assert_eq!(
        checked(&[m1("a", 0, 0, 100, 100), m1("a", 100, 0, 200, 50)]),
        []
    );
    assert_eq!(
        kinds(&[m1("a", 0, 0, 100, 100), m1("a", 100, 100, 200, 200)]),
        ["open"]
    );
    assert_eq!(
        checked(&[m1("a", 0, 0, 100, 100), m1("b", 100, 100, 200, 200)]),
        []
    );
}

/// connectivity_test.py's `tap`: a tap of `net` at x under its implant.
fn tap<'a>(net: &'a str, x: i64, implant: &'a str) -> [Shape<'a>; 2] {
    [
        s("tap", x, 0, x + 500, 500, net),
        s(implant, x - 100, -100, x + 600, 600, ""),
    ]
}

#[test]
fn taps_tie_their_well_or_the_substrate() {
    // CheckTest.test_taps_tie_their_well_or_the_substrate.
    let well = s("nwell", -1000, -1000, 3000, 2000, "");
    let other_well = s("nwell", 6000, -1000, 9000, 2000, "");
    // Taps in separate wells, and a p-tap outside them.
    let mut shapes = vec![well, other_well];
    shapes.extend(tap("vdd", 0, "nplus"));
    shapes.extend(tap("s2", 7000, "nplus"));
    shapes.extend(tap("vss", 20_000, "pplus"));
    assert_eq!(checked(&shapes), []);
    let mut substrate = tap("vss", 20_000, "pplus").to_vec();
    substrate.extend(tap("gnd", 30_000, "pplus"));
    assert_eq!(
        checked(&substrate),
        one(
            "short",
            "gnd and vss are shorted through the substrate, which taps tie \
             to each: tap (30, 0)-(30.5, 0.5) um (gnd); \
             tap (20, 0)-(20.5, 0.5) um (vss)"
        )
    );
    // Wells that touch are one.
    let joined = s("nwell", 3000, -1000, 6000, 2000, "");
    let mut shapes = vec![well, joined, other_well];
    shapes.extend(tap("vdd", 0, "nplus"));
    shapes.extend(tap("s2", 7000, "nplus"));
    let problems = checked(&shapes);
    let found: Vec<&str> = problems.iter().map(|p| p.kind).collect();
    assert_eq!(found, ["short"], "{problems:?}");
    assert!(
        problems[0]
            .message
            .starts_with("s2 and vdd are shorted through the n-well at (-1, -1)-(3, 2) um"),
        "{problems:?}"
    );
}

#[test]
fn each_n_well_on_the_net_of_its_taps() {
    // CheckTest.test_each_n_well_on_the_net_of_its_taps: the net that
    // `finish` gives each n-well (`well_nets`): that of the n-taps in it,
    // or in the n-wells that touch it in turn; none for an n-well that no
    // tap ties, which a p-tap outside it doesn't, nor for one that taps of
    // two nets tie, a short.
    let well = Rect::new(-1000, -1000, 3000, 2000);
    let joined = Rect::new(3000, -1000, 6000, 2000);
    let untied = Rect::new(10_000, -1000, 12_000, 2000);
    let shorted = Rect::new(20_000, -1000, 26_000, 2000);
    let mut shapes: Vec<Shape> = [well, joined, untied, shorted]
        .into_iter()
        .map(|rect| Shape {
            layer: "nwell",
            rect,
            net: "",
        })
        .collect();
    shapes.extend(tap("vdd", 0, "nplus"));
    shapes.extend(tap("vss", 14_000, "pplus"));
    shapes.extend(tap("a", 21_000, "nplus"));
    shapes.extend(tap("b", 24_000, "nplus"));
    let found: Vec<(Rect, &str)> = (well_nets(&shapes).into_iter())
        .map(|(i, net)| (shapes[i].rect, net))
        .collect();
    assert_eq!(found, [(well, "vdd"), (joined, "vdd")]);
}

#[test]
fn long_shapes_far_from_the_origin() {
    // CheckTest.test_long_shapes_far_from_the_origin: shapes spanning many
    // squares of the index, at negative coordinates, meet where they
    // overlap.
    let found = kinds(&[
        m1("a", -50_000, -30_000, 50_000, -29_800),
        m1("a", 40_000, -60_000, 40_200, -29_900),
        m1("b", -45_000, -29_800, -44_800, 0),
    ]);
    assert_eq!(found, ["short"]);
}

// connectivity_test.py's `FloatingTest`, ported (F-1a): a piece of a net
// floats where it reaches no device's terminal and no pin
// (decisions/signoff.md, "No conductor floats").

/// connectivity_test.py's `FloatingTest.source`: a source's diffusion, and
/// li and m1 over it, joined by cuts.
fn source() -> Vec<Shape<'static>> {
    vec![
        s("diff", 0, 0, 300, 300, "a"),
        s("contact", 50, 50, 220, 220, "a"),
        s("li", 0, 0, 300, 300, "a"),
        s("mcon", 50, 50, 220, 220, "a"),
        m1("a", 0, 0, 2000, 300),
    ]
}

/// connectivity_test.py's `FloatingTest._floating`: the problems' words.
fn floats(tech: &Tech, shapes: &[Shape], pins: &[Shape], placed: &[PlacedPin]) -> Vec<String> {
    (floating(shapes, tech, pins, placed)
        .expect("an answer")
        .into_iter())
    .map(|p| p.message)
    .collect()
}

#[test]
fn a_piece_that_reaches_a_terminal_or_a_pin() {
    // FloatingTest.test_a_piece_that_reaches_a_terminal_or_a_pin.
    let tech = sky130();
    assert_eq!(floats(&tech, &source(), &[], &[]), Vec::<String>::new());
    let pin = s("m1", 0, 0, 100, 100, "b");
    assert_eq!(
        floats(&tech, &[m1("b", 0, 0, 500, 100)], &[pin], &[]),
        Vec::<String>::new()
    );
}

#[test]
fn a_piece_that_reaches_nothing() {
    // FloatingTest.test_a_piece_that_reaches_nothing.
    let tech = sky130();
    let mut shapes = source();
    shapes.push(m1("a", 3000, 0, 4000, 300));
    assert_eq!(
        floats(&tech, &shapes, &[], &[]),
        [
            "a piece of net a floats: m1 (3, 0)-(4, 0.3) um reaches no gate, \
             diffusion, tap, resistor head, capacitor plate or pin"
        ]
    );
    let piece = [
        m1("b", 0, 0, 500, 300),
        s("via1", 100, 100, 250, 250, "b"),
        s("m2", 0, 0, 300, 2000, "b"),
    ];
    assert_eq!(
        floats(&tech, &piece, &[], &[]),
        [
            "a piece of net b floats: 3 shapes on m1, m2 and via1 within \
             (0, 0)-(0.5, 2) um, e.g. m1 (0, 0)-(0.5, 0.3) um, reach no \
             gate, diffusion, tap, resistor head, capacitor plate or pin"
        ]
    );
}

#[test]
fn only_a_pin_of_its_net_and_layer_reaches_a_piece() {
    // FloatingTest.test_only_a_pin_of_its_net_and_layer_reaches_a_piece.
    let tech = sky130();
    let wire = m1("b", 0, 0, 500, 100);
    for pin in [
        s("m1", 0, 0, 100, 100, "c"),
        s("m2", 0, 0, 100, 100, "b"),
        s("m1", 600, 0, 700, 100, "b"),
    ] {
        assert_eq!(floats(&tech, &[wire], &[pin], &[]).len(), 1, "{pin:?}");
    }
}

#[test]
fn only_a_net_joins_its_own_shapes() {
    // FloatingTest.test_only_a_net_joins_its_own_shapes: b's wire touches
    // a's, which reaches a source: a short, which `check` reports, leaves
    // b's piece floating.
    let tech = sky130();
    let mut shapes = source();
    shapes.push(m1("b", 2000, 0, 2500, 300));
    assert_eq!(floats(&tech, &shapes, &[], &[]).len(), 1);
}

#[test]
fn poly_is_a_gate_over_a_channel() {
    // FloatingTest.test_poly_is_a_gate_over_a_channel.
    let tech = sky130();
    let poly = s("poly", 300, -200, 450, 1200, "g");
    let channel = s("diff", 300, 0, 450, 1000, "");
    assert_eq!(
        floats(&tech, &[poly, channel], &[], &[]),
        Vec::<String>::new()
    );
    assert_eq!(floats(&tech, &[poly], &[], &[]).len(), 1);
    // Beside a channel, it is no gate.
    let beside = s("diff", 450, 0, 600, 1000, "");
    assert_eq!(floats(&tech, &[poly, beside], &[], &[]).len(), 1);
}

#[test]
fn taps_heads_and_plates_are_terminals() {
    // FloatingTest.test_taps_heads_and_plates_are_terminals.
    let tech = sky130();
    let layout = &tech.pdk().layout;
    assert_eq!((layout.resistors.len(), layout.capacitors.len()), (1, 1));
    let (resistor, capacitor) = (&layout.resistors[0], &layout.capacitors[0]);
    let body = s(&resistor.body, 0, 0, 350, 2000, "");
    let head = s(&resistor.head, 0, 2000, 350, 4000, "r");
    let plate = s(&capacitor.plate, 0, 0, 2000, 2000, "t");
    let bottom = s(&capacitor.bottom, -500, -500, 2500, 2500, "b");
    let tap = s("tap", 0, 0, 300, 300, "vss");
    assert_eq!(
        floats(&tech, &[tap, body, head, plate, bottom], &[], &[]),
        Vec::<String>::new()
    );
    // A head away from the body, metal under no top plate, or a top plate
    // over no metal of the bottom plate's layer is no terminal.
    assert_eq!(floats(&tech, &[head], &[], &[]).len(), 1);
    assert_eq!(floats(&tech, &[bottom], &[], &[]).len(), 1);
    assert_eq!(
        floats(&tech, &[plate], &[], &[]),
        [format!(
            "a piece of net t floats: {} (0, 0)-(2, 2) um reaches no gate, \
             diffusion, tap, resistor head, capacitor plate or pin",
            capacitor.plate
        )]
    );
    let beside = s(&capacitor.bottom, 2000, 0, 4000, 2000, "b");
    assert_eq!(floats(&tech, &[plate, beside], &[], &[]).len(), 2);
}

#[test]
fn the_terminals_are_those_of_the_rules_tech_was_made_from() {
    // FloatingTest.test_the_terminals_are_those_of_the_rules_tech_was_made_from:
    // `floating` reads the rules of the descriptor that its `Tech` was
    // made from: a resistor's body and its head are a terminal. The
    // Python's other half, that a change to a Python `Tech`'s rules after
    // reached none of them, nor a copy's, was the binding's: a Rust `Tech`
    // owns its descriptor, which nothing changes after it is made.
    let tech = sky130();
    let resistor = &tech.pdk().layout.resistors[0];
    let body = s(&resistor.body, 0, 0, 350, 2000, "");
    let head = s(&resistor.head, 0, 2000, 350, 4000, "r");
    assert_eq!(floats(&tech, &[body, head], &[], &[]), Vec::<String>::new());
}

#[test]
fn a_childs_pin_ends_no_piece_but_one_drawn_elsewhere_does() {
    // FloatingTest.test_a_childs_pin_ends_no_piece_but_one_drawn_elsewhere_does:
    // a piece that only a placed child's pin ends floats, and the problem
    // names the pin; a pin of a cell drawn elsewhere ends it.
    let tech = sky130();
    let wire = m1("n", 0, 0, 500, 100);
    let pin = s("m1", 0, 0, 100, 100, "n");
    let placed = PlacedPin {
        instance: "X1",
        port: "p",
        pin,
        elsewhere: false,
    };
    assert_eq!(
        floats(&tech, &[wire], &[], &[placed]),
        [
            "a piece of net n floats: m1 (0, 0)-(0.5, 0.1) um reaches no \
             gate, diffusion, tap, resistor head, capacitor plate or pin; it \
             holds X1's pin of p, which reaches nothing in X1 and so ends no \
             piece here: connect n to a terminal, or delete the pin"
        ]
    );
    let drawn = PlacedPin {
        elsewhere: true,
        ..placed
    };
    assert_eq!(floats(&tech, &[wire], &[], &[drawn]), Vec::<String>::new());
}

// connectivity_test.py's `NotchesTest`, ported (F-1a): on sky130A's m1,
// whose space is 0.14 um.

type Never = std::convert::Infallible;

/// connectivity_test.py's `NotchesTest._notches`: the notches' words.
fn notch_words(shapes: &[Shape]) -> Vec<String> {
    (notch_sites::<Never>(shapes, &sky130(), None)
        .expect("an answer")
        .into_iter())
    .map(|site| site.problem.message)
    .collect()
}

#[test]
fn two_pads_either_side_of_a_bar_less_tall_than_they_are() {
    // NotchesTest.test_two_pads_either_side_of_a_bar_less_tall_than_they_are:
    // two pads 0.1 um apart over a bar between them, which leaves the gap
    // open above and below it: a notch either side, as DRC finds.
    let (left, right) = (m1("a", 0, 0, 300, 800), m1("a", 400, 0, 700, 800));
    let bar = m1("a", 100, 300, 600, 500);
    assert_eq!(
        notch_words(&[left, bar, right]),
        ["a leaves a gap narrower than m1's space, 0.14 um: m1 (0, \
             0)-(0.3, 0.8) um and m1 (0.4, 0)-(0.7, 0.8) um face each \
             other 0.1 um apart, and the metal between them, (0.3, \
             0)-(0.4, 0.8) um, isn't all drawn, which DRC finds as a \
             notch or a space"]
    );
    // Filled across the pads' height, it is one conductor.
    let fill = m1("a", 300, 0, 400, 800);
    assert_eq!(notch_words(&[left, bar, right, fill]), Vec::<String>::new());
}

#[test]
fn a_gap_along_y_and_one_without_metal_between() {
    // NotchesTest.test_a_gap_along_y_and_one_without_metal_between: one
    // net's two shapes that nothing joins on the layer face each other
    // too: DRC's space rule doesn't read nets.
    let (below, above) = (m1("a", 0, 0, 300, 300), m1("a", 100, 400, 200, 700));
    let found = notch_words(&[below, above]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("face each other 0.1 um apart"),
        "{found:?}"
    );
    assert!(found[0].contains("(0.1, 0.3)-(0.2, 0.4) um"), "{found:?}");
}

#[test]
fn only_what_faces_under_the_space_on_one_net() {
    // NotchesTest.test_only_what_faces_under_the_space_on_one_net.
    let cases: [(&str, Vec<Shape>); 7] = [
        (
            "the space apart",
            vec![m1("a", 0, 0, 300, 300), m1("a", 440, 0, 700, 300)],
        ),
        (
            "touching",
            vec![m1("a", 0, 0, 300, 300), m1("a", 300, 0, 700, 300)],
        ),
        (
            "overlapping",
            vec![m1("a", 0, 0, 300, 300), m1("a", 200, 100, 700, 200)],
        ),
        (
            "corner to corner, which no edges face across",
            vec![m1("a", 0, 0, 300, 300), m1("a", 400, 400, 700, 700)],
        ),
        (
            "two nets, which the routing's proof and DRC hold apart",
            vec![m1("a", 0, 0, 300, 300), m1("b", 400, 0, 700, 300)],
        ),
        (
            "on two layers",
            vec![m1("a", 0, 0, 300, 300), s("m2", 400, 0, 700, 300, "a")],
        ),
        (
            "the gap filled by two shapes together",
            vec![
                m1("a", 0, 0, 300, 300),
                m1("a", 400, 0, 700, 300),
                m1("a", 250, 0, 450, 150),
                m1("a", 250, 150, 450, 300),
            ],
        ),
    ];
    for (name, shapes) in cases {
        assert_eq!(notch_words(&shapes), Vec::<String>::new(), "{name}");
    }
}

// corner_cases.py, as model/cornered_tests.rs draws it, each from the
// layer's least space s and least width w, its shapes 6 w + 4 s across.

fn corner_side(s: i64, w: i64) -> i64 {
    6 * w + 4 * s
}

fn corner_step(n: i64) -> i64 {
    n / 5 * 5
}

fn corner_apart(s: i64, w: i64, dx: i64, dy: i64) -> Vec<Rect> {
    let side = corner_side(s, w);
    vec![
        Rect::new(0, 0, side, side),
        Rect::new(side + dx, side + dy, 2 * side + dx, 2 * side + dy),
        Rect::new(0, 2 * side + dy, 2 * side + dx, 3 * side + dy),
        Rect::new(-side, 0, 0, 3 * side + dy),
    ]
}

fn overlapping(s: i64, w: i64, across: i64, up: i64) -> Vec<Rect> {
    let side = corner_side(s, w);
    vec![
        Rect::new(0, 0, side, side),
        Rect::new(side - across, side - up, 2 * side - across, 2 * side - up),
    ]
}

fn neck(s: i64, w: i64) -> Vec<Rect> {
    overlapping(s, w, corner_step(w / 2), corner_step(w / 4))
}

fn corner_case(name: &str, s: i64, w: i64) -> Vec<Rect> {
    let side = corner_side(s, w);
    match name {
        "corner" => corner_apart(s, w, corner_step(s / 2), corner_step(s / 2)),
        "corner_covered" => {
            let gap = corner_step(s / 2);
            let mut rects = corner_case("corner", s, w);
            rects.push(Rect::new(
                side - w,
                side - w,
                side + gap + w,
                side + gap + w,
            ));
            rects
        }
        "corner_in_line" => corner_apart(s, w, corner_step(s / 2), 0),
        "corner_far" => corner_apart(s, w, corner_step(3 * s / 4), corner_step(3 * s / 4)),
        "corner_touch" => corner_apart(s, w, 0, 0),
        "neck" => neck(s, w),
        "neck_held" => {
            let (across, up) = (corner_step(w / 2), corner_step(w / 4));
            let mut rects = neck(s, w);
            rects.push(Rect::new(
                side - across - w,
                side - up,
                side - across,
                side + w,
            ));
            rects
        }
        "neck_moved" => {
            let (x, y) = (side - corner_step(w / 2), side);
            let mut rects = neck(s, w);
            rects.push(Rect::new(x + 5 - w, y + 5 - w, x + 5, y + 5));
            rects
        }
        "neck_wide" => overlapping(s, w, w, w),
        other => panic!("no case {other}"),
    }
}

/// corner_cases.py's `CASES`: each case and the kinds that DRC finds it
/// under on its layer.
const CORNER_CASES: [(&str, &[cornered::Kind]); 9] = [
    ("corner", &[cornered::Kind::Space]),
    ("corner_covered", &[]),
    ("corner_in_line", &[cornered::Kind::Space]),
    ("corner_far", &[]),
    (
        "corner_touch",
        &[cornered::Kind::Width, cornered::Kind::Space],
    ),
    ("neck", &[cornered::Kind::Width]),
    ("neck_held", &[]),
    ("neck_moved", &[cornered::Kind::Width]),
    ("neck_wide", &[]),
];

/// corner_cases.py's `shapes`: case `name`'s shapes on sky130A's m1, of
/// its net, "a".
fn corner_shapes(name: &str) -> Vec<Shape<'static>> {
    (corner_case(name, 140, 140).into_iter())
        .map(|rect| Shape {
            layer: "m1",
            rect,
            net: "a",
        })
        .collect()
}

#[test]
fn corners_and_necks_as_the_decks_read_them_are_notches() {
    // NotchesTest.test_corners_and_necks_as_the_decks_read_them: each case
    // of corner_cases.py, which corner_check_test holds to the decks: the
    // merged metal's corner gaps, in line or not, its necks, the one that a
    // third shape moves a corner of too, and a corner that it touches at a
    // point, each by its kind, and nothing under the net's metal, past the
    // space or across the width; each a notch of `notch_sites`.
    // model/cornered_tests.rs's `corners_and_necks_as_the_decks_read_them`
    // holds the kinds too.
    for (name, kinds) in CORNER_CASES {
        let rects = corner_case(name, 140, 140);
        let found = cornered::cornered(&rects, 140, 140);
        let mut found_kinds: Vec<cornered::Kind> = found.iter().map(|m| m.kind).collect();
        found_kinds.sort_by_key(|k| *k as u8);
        found_kinds.dedup();
        let mut expected: Vec<cornered::Kind> = kinds.to_vec();
        expected.sort_by_key(|k| *k as u8);
        assert_eq!(found_kinds, expected, "{name}");
        assert_eq!(found.len(), kinds.len(), "{name}");
        assert_eq!(
            notch_words(&corner_shapes(name)).len(),
            kinds.len(),
            "{name}"
        );
    }
}

#[test]
fn a_meeting_named() {
    // NotchesTest.test_a_meeting_named.
    assert_eq!(
        notch_words(&corner_shapes("neck_moved")),
        [
            "a's m1 meets itself corner to corner 0.081 um apart, under m1's \
             least width, 0.14 um, at (1.33, 1.405) and (1.4, 1.365) um, which \
             DRC finds as a width"
        ]
    );
}

/// A notch site's layer, net, shapes and points.
type SiteAt<'a> = (
    &'a str,
    &'a str,
    Option<(usize, usize)>,
    Option<((i64, i64), (i64, i64))>,
);

#[test]
fn each_site_says_where_it_is() {
    // NotchesTest.test_each_site_says_where_it_is: a gap by the two shapes
    // that face across it, a corner meeting by its two corners; `among`
    // keeps the nets that it names, by layer.
    let tech = sky130();
    let shapes = [
        m1("a", 0, 0, 300, 300),
        m1("a", 100, 400, 200, 700),
        m1("b", 1000, 0, 1300, 300),
        m1("b", 1380, 380, 1700, 700),
    ];
    let sites = notch_sites::<Never>(&shapes, &tech, None).expect("an answer");
    let got: Vec<SiteAt> = (sites.iter())
        .map(|s| (s.layer, s.net, s.shapes, s.points))
        .collect();
    assert_eq!(
        got,
        [
            ("m1", "a", Some((0, 1)), None),
            ("m1", "b", None, Some(((1300, 300), (1380, 380))))
        ]
    );
    let mut keep =
        |layer: &str, net: &str| -> Result<bool, Never> { Ok((layer, net) == ("m1", "b")) };
    let only = notch_sites::<Never>(&shapes, &tech, Some(&mut keep)).expect("an answer");
    let nets: Vec<&str> = only.iter().map(|s| s.net).collect();
    assert_eq!(nets, ["b"]);
    let mut m2 =
        |layer: &str, net: &str| -> Result<bool, Never> { Ok((layer, net) == ("m2", "a")) };
    assert_eq!(
        notch_sites::<Never>(&shapes[..2], &tech, Some(&mut m2)).expect("an answer"),
        []
    );
}

// connectivity_test.py's `NarrowTest`, ported (F-1a): on sky130A's m1,
// whose least width is 0.14 um.

/// connectivity_test.py's `NarrowTest._narrow`: the narrow problems' words
/// of `shape` among its net's `metal` and itself.
fn narrow_words(shape: Shape, metal: &[Shape]) -> Vec<String> {
    let mut all = vec![shape];
    all.extend_from_slice(metal);
    (narrow::<Never>(&[shape], &all, &sky130())
        .expect("an answer")
        .into_iter())
    .map(|p| p.message)
    .collect()
}

#[test]
fn a_fill_between_two_shapes_is_held_across_its_gap() {
    // NarrowTest.test_a_fill_between_two_shapes_is_held_across_its_gap: a
    // fill 0.1 um long between two pads: as narrow as its gap along x,
    // which the pads widen, held to the width across; across a grid step
    // under the width, too narrow.
    let pads = [m1("a", 0, 0, 300, 800), m1("a", 400, 0, 700, 800)];
    assert_eq!(
        narrow_words(m1("a", 300, 0, 400, 140), &pads),
        Vec::<String>::new()
    );
    assert_eq!(
        narrow_words(m1("a", 300, 0, 400, 135), &pads),
        [
            "a has m1 (0.3, 0)-(0.4, 0.135) um 0.135 um tall, under m1's least \
             width, 0.14 um, and the metal of its net holds it in no band as \
             wide along y, which DRC finds"
        ]
    );
}

#[test]
fn a_shape_is_as_wide_as_its_nets_union() {
    // NarrowTest.test_a_shape_is_as_wide_as_its_net_s_union: a strip 0.1 um
    // wide beside the rest of a 0.4 um wide rectangle, or beside two
    // shapes, each holding part of its length, of one net: the union is
    // wide enough on every line through it.
    let stub = m1("a", 300, 0, 400, 800);
    for metal in [
        vec![m1("a", 0, 0, 300, 800)],
        vec![m1("a", 0, 0, 300, 400), m1("a", 400, 400, 700, 800)],
        vec![m1("a", 0, 0, 300, 400), m1("a", 0, 400, 300, 800)],
    ] {
        assert_eq!(
            narrow_words(stub, &metal),
            Vec::<String>::new(),
            "{metal:?}"
        );
    }
}

#[test]
fn a_sliver_of_its_net_is_narrow() {
    // NarrowTest.test_a_sliver_of_its_net_is_narrow: the strip alone,
    // beside metal of its net that holds part of its length only, or beside
    // another net's metal or another layer's.
    let stub = m1("a", 300, 0, 400, 800);
    for metal in [
        vec![],
        vec![m1("a", 400, 100, 700, 800)],
        vec![m1("b", 0, 0, 300, 800)],
        vec![s("m2", 0, 0, 300, 800, "a")],
    ] {
        let found = narrow_words(stub, &metal);
        assert_eq!(found.len(), 1, "{metal:?}: {found:?}");
        assert!(found[0].contains("0.1 um wide"), "{found:?}");
    }
}

#[test]
fn shapes_as_wide_as_the_layers_width_or_off_conductors() {
    // NarrowTest.test_shapes_as_wide_as_the_layer_s_width_or_off_conductors.
    assert_eq!(
        narrow_words(m1("a", 0, 0, 140, 140), &[]),
        Vec::<String>::new()
    );
    assert_eq!(
        narrow_words(s("via1", 0, 0, 100, 100, "a"), &[]),
        Vec::<String>::new()
    );
}

// connectivity_test.py's `UnspacedTest`, ported (F-1a): on gf180mcuD's m2,
// whose least space is 0.28 um and Ledare's relaxed space 0.31 um, and
// sky130A's m1, at its least 0.14 um alone.

/// connectivity_test.py's `UnspacedTest._unspaced`: the words of `shape`
/// against `other`, `least` answering every pair true where given.
fn unspaced_words(tech: &Tech, shape: Shape, other: Shape, least: bool) -> Vec<String> {
    let mut yes = |_: &str, _: &str, _: &str| -> Result<bool, Never> { Ok(true) };
    let asked: Option<Least<'_, Never>> = if least { Some(&mut yes) } else { None };
    (unspaced(&[(0, shape)], &[(0, shape), (1, other)], tech, asked)
        .expect("an answer")
        .into_iter())
    .map(|p| p.message)
    .collect()
}

fn gf() -> Tech {
    rules("gf180mcuD")
}

#[test]
fn two_nets_keep_the_drawn_space() {
    // UnspacedTest.test_two_nets_keep_the_drawn_space: 0.30 um apart: the
    // least lets them stand, the relaxed space not, but where a statement
    // lets the two stand at the least; 0.31 um apart, the relaxed space,
    // holds; one net's metal asks nothing.
    let gf = gf();
    let a = s("m2", 0, 0, 1000, 280, "a");
    let near = s("m2", 0, 580, 1000, 860, "b");
    assert_eq!(
        unspaced_words(&gf, a, near, false),
        [
            "a's m2 (0, 0)-(1, 0.28) um and b's m2 (0, 0.58)-(1, 0.86) um \
             stand 0.300 um apart, under the 0.31 um at which the layout \
             draws two nets' metal apart there"
        ]
    );
    assert_eq!(unspaced_words(&gf, a, near, true), Vec::<String>::new());
    let relaxed = s("m2", 0, 590, 1000, 870, "b");
    assert_eq!(unspaced_words(&gf, a, relaxed, false), Vec::<String>::new());
    let own = s("m2", 0, 300, 1000, 580, "a");
    assert_eq!(unspaced_words(&gf, a, own, false), Vec::<String>::new());
}

#[test]
fn a_space_is_measured_corner_to_corner() {
    // UnspacedTest.test_a_space_is_measured_corner_to_corner: corners 0.20
    // um apart both ways, 0.283 um: under the relaxed space; 0.25 um both
    // ways, 0.354 um: past it.
    let gf = gf();
    let a = s("m2", 0, 0, 1000, 280, "a");
    for (gap, found) in [(200, true), (250, false)] {
        let corner = s("m2", 1000 + gap, 280 + gap, 2000 + gap, 560 + gap, "b");
        assert_eq!(
            !unspaced_words(&gf, a, corner, false).is_empty(),
            found,
            "{gap}"
        );
    }
}

#[test]
fn wide_metal_keeps_its_space() {
    // UnspacedTest.test_wide_metal_keeps_its_space: a shape 10.005 um wide
    // both ways keeps m2's wide space, 0.30 um, which the relaxed space
    // covers, and on m1, whose relaxed space is 0.255 um, asks more.
    let gf = gf();
    let wide = s("m1", 0, 0, 10005, 10005, "a");
    let near = s("m1", 0, 10005 + 290, 1000, 10005 + 570, "b");
    assert_eq!(unspaced_words(&gf, wide, near, true).len(), 1);
    let far = s("m1", 0, 10005 + 300, 1000, 10005 + 580, "b");
    assert_eq!(unspaced_words(&gf, wide, far, true), Vec::<String>::new());
}

#[test]
fn touching_is_a_short_not_a_space() {
    // UnspacedTest.test_touching_is_a_short_not_a_space.
    let gf = gf();
    let a = s("m2", 0, 0, 1000, 280, "a");
    let touching = s("m2", 1000, 0, 2000, 280, "b");
    assert_eq!(
        unspaced_words(&gf, a, touching, false),
        Vec::<String>::new()
    );
}

#[test]
fn without_a_relaxed_space_the_least() {
    // UnspacedTest.test_without_a_relaxed_space_the_least.
    let sky = sky130();
    let a = m1("a", 0, 0, 1000, 140);
    assert_eq!(
        unspaced_words(&sky, a, m1("b", 0, 280, 1000, 420), false),
        Vec::<String>::new()
    );
    assert_eq!(
        unspaced_words(&sky, a, m1("b", 0, 275, 1000, 415), false).len(),
        1
    );
}

#[test]
fn li_is_a_routing_conductor() {
    // UnspacedTest.test_li_is_a_routing_conductor: sky130A's li, where its
    // matched devices' first vias' metal stands: two nets' 0.10 um apart,
    // under li's 0.17 um space.
    let sky = sky130();
    let a = s("li", 0, 0, 1000, 170, "a");
    let near = s("li", 0, 270, 1000, 440, "b");
    assert_eq!(unspaced_words(&sky, a, near, false).len(), 1);
    let far = s("li", 0, 340, 1000, 510, "b");
    assert_eq!(unspaced_words(&sky, a, far, false), Vec::<String>::new());
}

// connectivity_test.py's `ExactTypesTest`'s cases of the crate's own, not
// the binding's types (F-1a): the refusals past 32 and 64 bits, the
// questions `among` and `least` as the Python asked them, and a pair told
// apart by its shapes' identities.

#[test]
fn the_facing_gaps_refuse_as_the_python_did() {
    // ExactTypesTest.test_the_facing_gaps_take_shapes_and_refuse_as_the_python_did's
    // refusals past the 32 bits that KLayout read the corners in and the
    // 64 bits of a `Rect`, each by its value, which the bindings and the
    // drawing program word as the Python's TypeError and OverflowErrors;
    // its refusals of the Python's types were the binding's.
    let sky = sky130();
    match notch_sites::<Never>(&[m1("a", 0, 0, 1 << 31, 300)], &sky, None) {
        Err(Refusal::KLayout(words)) => assert_eq!(
            words,
            "Value out of range: 2147483648, max value is 2147483647 for argument \
             #3 ('right') in Box.__init__"
        ),
        other => panic!("{other:?}"),
    }
    let sliver = m1("a", i64::MIN, 0, i64::MIN + 100, 800);
    match narrow::<Never>(&[sliver], &[sliver], &sky) {
        Err(Refusal::Edge(edge)) => assert_eq!(edge, -9223372036854775848),
        other => panic!("{other:?}"),
    }
    match notch_sites::<Never>(&[m1("a", i64::MAX - 100, 0, i64::MAX, 300)], &sky, None) {
        Err(Refusal::Grown) => {}
        other => panic!("{other:?}"),
    }
}

#[test]
fn among_and_least_are_asked_as_the_python_asked_them() {
    // ExactTypesTest.test_among_and_least_are_asked_as_the_python_asked_them:
    // `among`, of each shape of a net as it is met, and `least`, of each
    // pair that doesn't touch on a layer with a relaxed space, before its
    // distance is measured; an error of either is the refusal. (The
    // Python's `among` by `in` and `least` by its truth, and the sites'
    // giving back the shapes themselves, were the binding's.)
    let sky = sky130();
    let shapes = [
        m1("a", 0, 0, 300, 300),
        m1("a", 100, 400, 200, 700),
        m1("b", 1000, 0, 1300, 300),
        m1("b", 1380, 380, 1700, 700),
    ];
    let mut asked: Vec<(String, String)> = Vec::new();
    let mut among = |layer: &str, net: &str| -> Result<bool, Never> {
        asked.push((layer.into(), net.into()));
        Ok((layer, net) == ("m1", "b"))
    };
    let sites = notch_sites::<Never>(&shapes, &sky, Some(&mut among)).expect("an answer");
    let nets: Vec<&str> = sites.iter().map(|s| s.net).collect();
    assert_eq!(nets, ["b"]);
    let asked: Vec<(&str, &str)> = asked
        .iter()
        .map(|(l, n)| (l.as_str(), n.as_str()))
        .collect();
    assert_eq!(asked, [("m1", "a"), ("m1", "a"), ("m1", "b"), ("m1", "b")]);
    let gf = gf();
    let a = s("m2", 0, 0, 1000, 280, "a");
    let questions = |other: Shape| {
        let mut questions: Vec<(String, String, String)> = Vec::new();
        let mut least = |x: &str, y: &str, layer: &str| -> Result<bool, Never> {
            questions.push((x.into(), y.into(), layer.into()));
            Ok(false)
        };
        let found = unspaced(&[(0, a)], &[(0, a), (1, other)], &gf, Some(&mut least))
            .expect("an answer")
            .len();
        (found, questions)
    };
    let asked_once = vec![("a".to_string(), "b".to_string(), "m2".to_string())];
    let near = s("m2", 0, 580, 1000, 860, "b");
    assert_eq!(questions(near), (1, asked_once.clone()));
    // Of a pair 0.4 um apart too, past the relaxed space, 0.31 um, but in a
    // square near: before its distance is measured, as the Python asked it.
    let far = s("m2", 0, 680, 1000, 960, "b");
    assert_eq!(questions(far), (0, asked_once));
    let mut refusing = |_: &str, _: &str, _: &str| -> Result<bool, &'static str> { Err("asked") };
    match unspaced(&[(0, a)], &[(0, a), (1, near)], &gf, Some(&mut refusing)) {
        Err(Refusal::Asked(words)) => assert_eq!(words, "asked"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn unspaced_tells_shapes_apart_by_their_identities() {
    // ExactTypesTest.test_unspaced_tells_shapes_apart_by_their_objects: a
    // pair once by its first shape, of one identity: the same shape twice
    // in `shapes` once, two equal shapes of two identities each (the
    // binding gave each Python object its identity).
    let gf = gf();
    let a = s("m2", 0, 0, 1000, 280, "a");
    let near = s("m2", 0, 580, 1000, 860, "b");
    let metal = [(0, a), (2, near)];
    let count = |shapes: &[(usize, Shape)]| {
        unspaced::<Never>(shapes, &metal, &gf, None)
            .expect("an answer")
            .len()
    };
    assert_eq!(count(&[(0, a), (0, a)]), 1);
    assert_eq!(count(&[(0, a), (1, a)]), 2);
}

#[test]
fn every_routing_conductors_corners_by_the_decks_kinds() {
    // corner_check_test.py's CornerCheckTest.test_finish_finds_what_the_decks_find,
    // its crate's half (F-1a): on each routing conductor of sky130A and
    // gf180mcuD, at the layer's least width and space, `cornered` finds
    // each case of corner_cases.py by the kinds that the PDK's decks find
    // it under (its `CASES`), which the Python held to the decks' own
    // findings through the binding.
    for pdk in ["sky130A", "gf180mcuD"] {
        let tech = rules(pdk);
        for layer in tech.conductors() {
            let width = tech.width(layer).expect("a width");
            let space = tech.space(layer, None).expect("a space");
            for (name, kinds) in CORNER_CASES {
                let found = cornered::cornered(&corner_case(name, space, width), width, space);
                let mut found_kinds: Vec<u8> = found.iter().map(|m| m.kind as u8).collect();
                found_kinds.sort();
                found_kinds.dedup();
                let mut expected: Vec<u8> = kinds.iter().map(|k| *k as u8).collect();
                expected.sort();
                assert_eq!(found_kinds, expected, "{pdk} {layer} {name}");
            }
        }
        // The Python's cell of every routing conductor's shapes, the k-th
        // layer's moved 40 um along x, far from the others': `notches`
        // finds each layer's kinds, exactly.
        let layers = tech.conductors();
        for (name, kinds) in CORNER_CASES {
            let mut cell: Vec<Shape> = Vec::new();
            for (k, layer) in layers.iter().enumerate() {
                let width = tech.width(layer).expect("a width");
                let space = tech.space(layer, None).expect("a space");
                let x = 40_000 * k as i64;
                cell.extend(corner_case(name, space, width).into_iter().map(|q| Shape {
                    layer,
                    rect: Rect::new(q.x0 + x, q.y0, q.x1 + x, q.y1),
                    net: "a",
                }));
            }
            let sites = notch_sites::<Never>(&cell, &tech, None).expect("an answer");
            assert_eq!(sites.len(), layers.len() * kinds.len(), "{pdk} {name}");
        }
    }
}

#[test]
fn klayout_refuses_the_corners_arguments_in_its_order_and_words() {
    // golden/cornered_answers_test.py's
    // CorneredAnswersTest.test_finish_refuses_where_klayout_did, its cases
    // that 64 bits hold (commit 5305e9dc0): each side as KLayout's `Box`
    // takes it, in 32 bits, the first out of range in their order, left,
    // bottom, right, top, and of the rectangles in theirs; then the width
    // and the space, unsigned in 32 bits, an int modulo 2^64; the sides
    // before the distances, whatever their size. Its sides past 64 bits,
    // and its Python values, were the wrapper's reading, which went with it.
    let (low, high) = (i64::from(i32::MIN), i64::from(i32::MAX));
    let square = Rect::new(0, 0, 10, 10);
    let left = "Value out of range: 2147483648, max value is 2147483647 for argument #1 \
                ('left') in Box.__init__";
    let width_all = "Value out of range: 18446744073709551615, max value is 4294967295 for \
                     argument #1 ('d') in Region.width_check";
    let cases: [(Vec<Rect>, i64, i64, Option<&str>); 13] = [
        // Left and right past the most: the left, first.
        (
            vec![Rect::new(high + 1, 0, high + 11, 10)],
            5,
            5,
            Some(left),
        ),
        (
            vec![Rect::new(0, 0, high + 1, 10)],
            5,
            5,
            Some(
                "Value out of range: 2147483648, max value is 2147483647 for argument #3 \
                 ('right') in Box.__init__",
            ),
        ),
        (
            vec![Rect::new(0, low - 1, 10, 10)],
            5,
            5,
            Some(
                "Value out of range: -2147483649, min value is -2147483648 for argument #2 \
                 ('bottom') in Box.__init__",
            ),
        ),
        // The top, before a width that KLayout refuses.
        (
            vec![Rect::new(0, 0, 10, high + 1)],
            -1,
            5,
            Some(
                "Value out of range: 2147483648, max value is 2147483647 for argument #4 \
                 ('top') in Box.__init__",
            ),
        ),
        // The second rectangle's left, past 32 bits by far.
        (
            vec![square, Rect::new(i64::MAX - 10, 0, i64::MAX, 10)],
            5,
            5,
            Some(
                "Value out of range: 9223372036854775797, max value is 2147483647 for \
                 argument #1 ('left') in Box.__init__",
            ),
        ),
        // At the ends of 32 bits: no refusal.
        (vec![Rect::new(high - 10, low, high, low + 10)], 5, 5, None),
        (vec![square], -1, 5, Some(width_all)),
        (
            vec![square],
            5,
            -1,
            Some(
                "Value out of range: 18446744073709551615, max value is 4294967295 for \
                 argument #1 ('d') in Region.space_check",
            ),
        ),
        // No rectangles: the width first.
        (vec![], -1, -1, Some(width_all)),
        (
            vec![square],
            low,
            5,
            Some(
                "Value out of range: 18446744071562067968, max value is 4294967295 for \
                 argument #1 ('d') in Region.width_check",
            ),
        ),
        // The most that 32 bits unsigned hold: no refusal.
        (vec![square], (1 << 32) - 1, 5, None),
        (
            vec![square],
            5,
            1 << 32,
            Some(
                "Value out of range: 4294967296, max value is 4294967295 for argument #1 \
                 ('d') in Region.space_check",
            ),
        ),
        // The sides before the distances, whatever their size: 2^63, read
        // modulo 2^64.
        (
            vec![Rect::new(high + 1, 0, high + 11, 10)],
            i64::MIN,
            5,
            Some(left),
        ),
    ];
    for (rects, width, space, words) in cases {
        assert_eq!(
            klayout_refusal(&rects, width, space).as_deref(),
            words,
            "{rects:?} {width} {space}"
        );
    }
}

#[test]
fn klayout_answers_the_boundaries_that_it_takes_as_the_crate_does() {
    // golden/cornered_answers_test.py's
    // CorneredAnswersTest.test_finish_refuses_where_klayout_did, its two
    // inputs that KLayout takes (F-2a's review): a rectangle at the ends of
    // 32 bits, and a width of the most that 32 bits unsigned hold. That
    // test held `cornered` to KLayout's answer on each, each meeting's
    // kind, distance and two points, as the binding gave them.
    let (low, high) = (i64::from(i32::MIN), i64::from(i32::MAX));
    let meetings = |rects: &[Rect], width: i64, space: i64| {
        assert_eq!(klayout_refusal(rects, width, space), None);
        (cornered::cornered(rects, width, space).into_iter())
            .map(|m| (m.kind, m.distance, m.first, m.second))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        meetings(&[Rect::new(high - 10, low, high, low + 10)], 5, 5),
        []
    );
    assert_eq!(meetings(&[Rect::new(0, 0, 10, 10)], (1 << 32) - 1, 5), []);
}

#[test]
fn components_joins_touching_conductors_and_overlapping_cuts() {
    let tech = sky130();
    let conductors = vec![
        s("m1", 0, 0, 200, 200, "a"),
        s("m1", 200, 0, 400, 200, "a"),   // touches conductor 0
        s("li", 0, 0, 400, 200, "a"),     // joined by mcon cut 0
        s("m1", 5000, 0, 5200, 200, "a"), // separate component
    ];
    let cuts = vec![s("mcon", 50, 50, 150, 150, "a")];
    let comps = components(&conductors, &cuts, &tech).expect("components");
    assert_eq!(comps.root(0), 0);
    assert_eq!(comps.root(1), 0);
    assert_eq!(comps.root(2), 0);
    assert_eq!(comps.root(4), 0); // cut index = conductors.len() + 0
    assert_eq!(comps.root(3), 3);
    assert_eq!(
        comps.roots_overlapping("m1", &Rect::new(0, 0, 50, 50)),
        BTreeSet::from([0])
    );
    assert_eq!(
        comps.roots_overlapping("m1", &Rect::new(5050, 50, 5150, 150)),
        BTreeSet::from([3])
    );
}

#[test]
fn device_terminal_matcher_recognizes_all_terminal_kinds_and_rejects_non_terminals() {
    for pdk in ["sky130A", "gf180mcuD"] {
        let tech = rules(pdk);
        let layout = &tech.pdk().layout;
        let resistor = &layout.resistors[0];
        let capacitor = &layout.capacitors[0];

        let diff = s("diff", 0, 0, 500, 400, "d");
        let channel = s("diff", 500, 0, 700, 400, "");
        let gate_over_channel = s("poly", 500, -100, 700, 500, "g");
        let poly_no_channel = s("poly", 2000, 0, 2200, 500, "g2");
        let poly_over_netted_diff_only = s("poly", 100, 0, 300, 400, "g3");
        let tap = s("tap", 0, 1000, 400, 1400, "vss");
        let res_body = s(&resistor.body, 0, 3000, 350, 5000, "");
        let res_head_touching = s(&resistor.head, 0, 5000, 350, 6000, "r1");
        let res_head_far = s(&resistor.head, 1000, 5000, 1350, 6000, "r2");
        let cap_plate = s(&capacitor.plate, 0, 8000, 2000, 10000, "c_top");
        let cap_bottom = s(&capacitor.bottom, -500, 7500, 2500, 10500, "c_bot");
        let cap_plate_alone = s(&capacitor.plate, 5000, 8000, 7000, 10000, "c_lonely_top");
        let cap_bottom_touching_only = s(&capacitor.bottom, 7000, 8000, 9000, 10000, "c_beside");
        let routing_metal = s("m1", 10000, 0, 11000, 300, "sig");

        let shapes = [
            diff,
            channel,
            gate_over_channel,
            poly_no_channel,
            poly_over_netted_diff_only,
            tap,
            res_body,
            res_head_touching,
            res_head_far,
            cap_plate,
            cap_bottom,
            cap_plate_alone,
            cap_bottom_touching_only,
            routing_metal,
        ];
        let matcher = DeviceTerminalMatcher::new(&shapes, &tech);

        assert_eq!(
            matcher.terminal_kind(diff.layer, &diff.rect),
            Some(DeviceTerminalKind::Diff),
            "{pdk}: diff"
        );
        assert_eq!(
            matcher.terminal_kind(tap.layer, &tap.rect),
            Some(DeviceTerminalKind::Tap),
            "{pdk}: tap"
        );
        assert_eq!(
            matcher.terminal_kind(gate_over_channel.layer, &gate_over_channel.rect),
            Some(DeviceTerminalKind::Gate),
            "{pdk}: gate over channel"
        );
        assert_eq!(
            matcher.terminal_kind(poly_no_channel.layer, &poly_no_channel.rect),
            None,
            "{pdk}: poly away from channel"
        );
        assert_eq!(
            matcher.terminal_kind(
                poly_over_netted_diff_only.layer,
                &poly_over_netted_diff_only.rect
            ),
            None,
            "{pdk}: poly over netted diff only is not a gate"
        );
        assert_eq!(
            matcher.terminal_kind(res_head_touching.layer, &res_head_touching.rect),
            Some(DeviceTerminalKind::ResistorHead),
            "{pdk}: resistor head touching body"
        );
        assert_eq!(
            matcher.terminal_kind(res_head_far.layer, &res_head_far.rect),
            None,
            "{pdk}: resistor head away from body"
        );
        assert_eq!(
            matcher.terminal_kind(cap_plate.layer, &cap_plate.rect),
            Some(DeviceTerminalKind::CapacitorTopPlate),
            "{pdk}: capacitor top plate over bottom"
        );
        assert_eq!(
            matcher.terminal_kind(cap_bottom.layer, &cap_bottom.rect),
            Some(DeviceTerminalKind::CapacitorBottomPlate),
            "{pdk}: capacitor bottom under top plate"
        );
        assert_eq!(
            matcher.terminal_kind(cap_plate_alone.layer, &cap_plate_alone.rect),
            None,
            "{pdk}: capacitor plate without bottom"
        );
        assert_eq!(
            matcher.terminal_kind(
                cap_bottom_touching_only.layer,
                &cap_bottom_touching_only.rect
            ),
            None,
            "{pdk}: capacitor bottom merely touching plate"
        );
        assert!(!matcher.is_device_terminal(routing_metal.layer, &routing_metal.rect));
    }
}

#[test]
fn device_terminal_matcher_excludes_pin_overlap_fallback() {
    let tech = sky130();
    let metal = s("m1", 0, 0, 1000, 300, "out");
    let pin = s("m1", 0, 0, 1000, 300, "out");
    let external_pin = PlacedPin {
        instance: "X1",
        port: "out",
        pin: s("m1", 2000, 0, 3000, 300, "out2"),
        elsewhere: true,
    };
    let metal2 = s("m1", 2000, 0, 3000, 300, "out2");

    // `floating` accepts both pieces via the pin-overlap fallback.
    assert!(
        floating(&[metal, metal2], &tech, &[pin], &[external_pin])
            .unwrap()
            .is_empty()
    );

    // `DeviceTerminalMatcher` strictly excludes pin overlap: neither routing
    // metal shape is a device terminal.
    let matcher = DeviceTerminalMatcher::new(&[metal, metal2], &tech);
    assert!(!matcher.is_device_terminal(metal.layer, &metal.rect));
    assert!(!matcher.is_device_terminal(metal2.layer, &metal2.rect));
    assert_eq!(matcher.terminal_kind(metal.layer, &metal.rect), None);
    assert_eq!(matcher.terminal_kind(metal2.layer, &metal2.rect), None);
}
