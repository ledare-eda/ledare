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
